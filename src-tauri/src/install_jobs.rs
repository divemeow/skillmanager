//! Background install jobs (SPEC §16.1): GitHub link installs run on a single worker
//! thread so the UI stays responsive; every job exposes phase/progress, can be cancelled
//! while queued or downloading, and emits `install-job:update` snapshots.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;

use crate::error::{codes, AppError, AppResult};
use crate::install::{prepare_install_with, InstallObserver};
use crate::models::{InstallInput, InstallJob};
use crate::state::{AppStateInner, CoreState};

pub const EVENT_INSTALL_JOB: &str = "install-job:update";

/// Unified guidance shown on failed jobs (SPEC §16.2). SkillManager detects
/// dependencies but never installs them.
pub const FAILURE_HINT: &str = "可打开仓库页面查看 README 的手动安装说明，或把技能下载到本地后用「安装技能 → 本地文件夹 / ZIP」安装；SkillManager 只检测依赖，不会自动安装任何依赖。";

const CANCELLED_HINT: &str = "已清理未完成的临时文件，技能库未被修改。";

pub type JobEmitter = Arc<dyn Fn(InstallJob) + Send + Sync>;

static JOB_SEQ: AtomicU64 = AtomicU64::new(0);

fn now_string() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn phase_label(phase: &str) -> (&'static str, &'static str) {
    match phase {
        "resolve" => ("解析仓库", "正在解析 GitHub 链接并探测分支…"),
        "download" => ("下载仓库", "正在下载仓库 ZIP…"),
        "extract" => ("解压与检查", "正在解压并检查 SKILL.md…"),
        _ => ("准备中", "正在准备安装…"),
    }
}

struct JobEntry {
    job: InstallJob,
    input: InstallInput,
    cancel: Arc<AtomicBool>,
}

pub struct InstallJobStore {
    entries: Mutex<Vec<JobEntry>>,
    worker_running: AtomicBool,
}

impl InstallJobStore {
    pub fn new() -> Self {
        Self {
            entries: Mutex::new(Vec::new()),
            worker_running: AtomicBool::new(false),
        }
    }

    pub fn list(&self) -> Vec<InstallJob> {
        self.entries
            .lock()
            .iter()
            .map(|entry| entry.job.clone())
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<InstallJob> {
        self.entries
            .lock()
            .iter()
            .find(|entry| entry.job.id == id)
            .map(|entry| entry.job.clone())
    }
}

impl Default for InstallJobStore {
    fn default() -> Self {
        Self::new()
    }
}

fn new_job_id(millis: u128) -> String {
    let seq = JOB_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    format!("install-{millis}-{seq}")
}

/// Appends queued jobs to the store without starting the worker (used by tests).
pub fn enqueue_jobs(store: &InstallJobStore, inputs: Vec<InstallInput>) -> Vec<InstallJob> {
    let mut entries = store.entries.lock();
    let mut created = Vec::new();
    for input in inputs {
        let job = InstallJob {
            id: new_job_id(now_millis()),
            source: input.path.clone(),
            kind: input.kind.clone(),
            status: "queued".to_string(),
            phase: "排队中".to_string(),
            progress: None,
            message: "等待开始".to_string(),
            error: None,
            result: None,
            hint: String::new(),
            created_at: now_string(),
            started_at: None,
            finished_at: None,
        };
        entries.push(JobEntry {
            job: job.clone(),
            input,
            cancel: Arc::new(AtomicBool::new(false)),
        });
        created.push(job);
    }
    created
}

/// Enqueues one job per input and makes sure the background worker is running.
pub fn start_install_jobs(
    inner: Arc<AppStateInner>,
    inputs: Vec<InstallInput>,
    emit: JobEmitter,
) -> AppResult<Vec<InstallJob>> {
    if inputs.is_empty() {
        return Err(AppError::invalid("请提供至少一个安装来源"));
    }
    {
        let core = inner.core.lock();
        if core.workspace.is_none() {
            return Err(AppError::workspace("尚未配置技能库 workspace"));
        }
    }
    let created = enqueue_jobs(&inner.install_jobs, inputs);
    for job in &created {
        emit(job.clone());
    }
    ensure_worker(inner, emit);
    Ok(created)
}

fn ensure_worker(inner: Arc<AppStateInner>, emit: JobEmitter) {
    if inner
        .install_jobs
        .worker_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        tauri::async_runtime::spawn_blocking(move || worker_loop(inner, emit));
    }
}

fn worker_loop(inner: Arc<AppStateInner>, emit: JobEmitter) {
    loop {
        run_queued_jobs(&inner, &emit);
        inner
            .install_jobs
            .worker_running
            .store(false, Ordering::SeqCst);
        // A job may have been enqueued while we were exiting; re-arm if so.
        let has_queued = inner
            .install_jobs
            .entries
            .lock()
            .iter()
            .any(|entry| entry.job.status == "queued");
        if !has_queued {
            break;
        }
        if inner
            .install_jobs
            .worker_running
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            break;
        }
    }
}

/// Processes queued jobs sequentially until none remain.
pub fn run_queued_jobs(inner: &Arc<AppStateInner>, emit: &JobEmitter) {
    loop {
        enum Pick {
            Cancelled(InstallJob),
            Run(String, InstallInput, Arc<AtomicBool>, InstallJob),
        }
        let pick = {
            let mut entries = inner.install_jobs.entries.lock();
            let Some(index) = entries
                .iter()
                .position(|entry| entry.job.status == "queued")
            else {
                return;
            };
            let entry = &mut entries[index];
            if entry.cancel.load(Ordering::SeqCst) {
                entry.job.status = "cancelled".to_string();
                entry.job.phase = "已取消".to_string();
                entry.job.progress = None;
                entry.job.message = "任务在开始前已取消".to_string();
                entry.job.hint = CANCELLED_HINT.to_string();
                entry.job.finished_at = Some(now_string());
                Pick::Cancelled(entry.job.clone())
            } else {
                entry.job.status = "running".to_string();
                entry.job.phase = "准备中".to_string();
                entry.job.message = "正在准备安装…".to_string();
                entry.job.started_at = Some(now_string());
                Pick::Run(
                    entry.job.id.clone(),
                    entry.input.clone(),
                    entry.cancel.clone(),
                    entry.job.clone(),
                )
            }
        };
        match pick {
            Pick::Cancelled(job) => emit(job),
            Pick::Run(id, input, cancel, job) => {
                emit(job);
                run_one(inner, emit, &id, &input, &cancel);
            }
        }
    }
}

fn update_job(
    store: &InstallJobStore,
    emit: &JobEmitter,
    id: &str,
    mutate: impl FnOnce(&mut InstallJob),
) {
    let updated = {
        let mut entries = store.entries.lock();
        let Some(entry) = entries.iter_mut().find(|entry| entry.job.id == id) else {
            return;
        };
        mutate(&mut entry.job);
        entry.job.clone()
    };
    emit(updated);
}

fn mark_failed(store: &InstallJobStore, emit: &JobEmitter, id: &str, error: AppError) {
    let message = error.message.clone();
    let hint = if error.code == codes::CONFLICT {
        "该名称的目录已存在。安装单个链接时可在「安装技能」对话框的「目录名称（可选）」里填写其它名称，或用 /tree/<分支>/<子目录> 链接只安装其中一个技能。"
    } else {
        FAILURE_HINT
    };
    update_job(store, emit, id, |job| {
        job.status = "failed".to_string();
        job.phase = "失败".to_string();
        job.progress = None;
        job.message = message;
        job.error = Some(error.clone());
        job.hint = hint.to_string();
        job.result = None;
        job.finished_at = Some(now_string());
    });
}

fn mark_cancelled(store: &InstallJobStore, emit: &JobEmitter, id: &str) {
    update_job(store, emit, id, |job| {
        job.status = "cancelled".to_string();
        job.phase = "已取消".to_string();
        job.progress = None;
        job.message = "安装任务已取消".to_string();
        job.error = None;
        job.result = None;
        job.hint = CANCELLED_HINT.to_string();
        job.finished_at = Some(now_string());
    });
}

fn run_one(
    inner: &Arc<AppStateInner>,
    emit: &JobEmitter,
    id: &str,
    input: &InstallInput,
    cancel: &Arc<AtomicBool>,
) {
    let store = &inner.install_jobs;
    let Some(workspace) = ({ inner.core.lock().workspace.clone() }) else {
        mark_failed(
            store,
            emit,
            id,
            AppError::workspace("尚未配置技能库 workspace"),
        );
        return;
    };

    let started = Instant::now();
    let last_emit_ms = AtomicU64::new(0);
    let on_phase = |phase: &str| {
        let (label, message) = phase_label(phase);
        update_job(store, emit, id, |job| {
            if job.status == "running" {
                job.phase = label.to_string();
                job.message = message.to_string();
                if phase != "download" {
                    job.progress = None;
                }
            }
        });
    };
    let on_download = |done: u64, total: Option<u64>| {
        let elapsed = started.elapsed().as_millis() as u64;
        let last = last_emit_ms.load(Ordering::Relaxed);
        let finished = total.map(|size| done >= size).unwrap_or(false);
        if !finished && last != 0 && elapsed.saturating_sub(last) < 150 {
            return;
        }
        last_emit_ms.store(elapsed.max(1), Ordering::Relaxed);
        let progress = total
            .filter(|size| *size > 0)
            .map(|size| (done as f64 / size as f64).clamp(0.0, 1.0));
        let message = match total {
            Some(size) if size > 0 => format!(
                "正在下载仓库 ZIP：{} / {}",
                format_bytes(done),
                format_bytes(size)
            ),
            _ => format!("正在下载仓库 ZIP：已接收 {}", format_bytes(done)),
        };
        update_job(store, emit, id, |job| {
            if job.status == "running" {
                job.phase = "下载仓库".to_string();
                job.progress = progress;
                job.message = message;
            }
        });
    };
    let is_cancelled = || cancel.load(Ordering::SeqCst);
    let observer = InstallObserver {
        on_phase: &on_phase,
        on_download: &on_download,
        is_cancelled: &is_cancelled,
    };

    let prepared = match prepare_install_with(&workspace, input, Some(&observer)) {
        Ok(prepared) => prepared,
        Err(error) => {
            if error.code == codes::CANCELLED || cancel.load(Ordering::SeqCst) {
                mark_cancelled(store, emit, id);
            } else {
                mark_failed(store, emit, id, error);
            }
            return;
        }
    };
    if cancel.load(Ordering::SeqCst) {
        prepared.cleanup();
        mark_cancelled(store, emit, id);
        return;
    }
    update_job(store, emit, id, |job| {
        if job.status == "running" {
            job.phase = "安装并扫描".to_string();
            job.progress = None;
            job.message = "正在写入 vault/_packs 并更新索引…".to_string();
        }
    });
    let result = {
        let mut core = inner.core.lock();
        let CoreState { db, agents, .. } = &mut *core;
        crate::install::install_prepared_single(db, &workspace, agents, prepared)
    };
    match result {
        Ok(result) => {
            let label = if result.kind == "skill" {
                "技能"
            } else {
                "技能包"
            };
            let message = format!(
                "已安装{label} {}（vault/_packs/{}）",
                result.name, result.slug
            );
            update_job(store, emit, id, |job| {
                job.status = "succeeded".to_string();
                job.phase = "已完成".to_string();
                job.progress = Some(1.0);
                job.message = message;
                job.error = None;
                job.hint = String::new();
                job.result = Some(result.clone());
                job.finished_at = Some(now_string());
            });
        }
        Err(error) => mark_failed(store, emit, id, error),
    }
}

pub fn cancel_install_job(
    store: &InstallJobStore,
    emit: &JobEmitter,
    id: &str,
) -> AppResult<InstallJob> {
    let changed = {
        let mut entries = store.entries.lock();
        let Some(entry) = entries.iter_mut().find(|entry| entry.job.id == id) else {
            return Err(AppError::not_found(format!("未找到安装任务：{id}")));
        };
        match entry.job.status.as_str() {
            "queued" => {
                entry.cancel.store(true, Ordering::SeqCst);
                entry.job.status = "cancelled".to_string();
                entry.job.phase = "已取消".to_string();
                entry.job.progress = None;
                entry.job.message = "任务在开始前已取消".to_string();
                entry.job.hint = CANCELLED_HINT.to_string();
                entry.job.finished_at = Some(now_string());
                Some(entry.job.clone())
            }
            "running" => {
                entry.cancel.store(true, Ordering::SeqCst);
                entry.job.message = "正在取消…".to_string();
                Some(entry.job.clone())
            }
            _ => None,
        }
    };
    if let Some(job) = &changed {
        emit(job.clone());
    }
    store
        .get(id)
        .ok_or_else(|| AppError::not_found(format!("未找到安装任务：{id}")))
}

/// Removes finished (succeeded / failed / cancelled) jobs and returns what remains.
pub fn clear_finished_install_jobs(store: &InstallJobStore) -> Vec<InstallJob> {
    let mut entries = store.entries.lock();
    entries.retain(|entry| {
        !matches!(
            entry.job.status.as_str(),
            "succeeded" | "failed" | "cancelled"
        )
    });
    entries.iter().map(|entry| entry.job.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::InstallInput;
    use crate::state::CoreState;
    use parking_lot::Mutex as ParkingMutex;
    use rusqlite::Connection;
    use std::path::Path;

    fn write_skill(dir: &Path, name: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: test skill\n---\n\n# {name}\n"),
        )
        .unwrap();
    }

    fn fixture(tmp: &Path) -> (Arc<AppStateInner>, JobEmitter) {
        let root = std::fs::canonicalize(tmp).unwrap();
        let packs_dir = root.join("vault").join("_packs");
        std::fs::create_dir_all(&packs_dir).unwrap();
        let workspace = crate::paths::Workspace {
            root: root.clone(),
            packs_dir: std::fs::canonicalize(&packs_dir).unwrap(),
        };
        let db = Connection::open_in_memory().unwrap();
        crate::db::init_schema(&db).unwrap();
        let core = CoreState {
            db,
            workspace: Some(workspace),
            workspace_source: Some("test".into()),
            workspace_error: None,
            agents: vec![],
            scan: crate::models::ScanStatus::default(),
        };
        let data_dir = root.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let inner = Arc::new(AppStateInner {
            core: ParkingMutex::new(core),
            scan_lock: AtomicBool::new(false),
            skill_scan_lock: AtomicBool::new(false),
            install_jobs: Arc::new(InstallJobStore::new()),
            app_start: Instant::now(),
            data_dir,
            trace_file: None,
            watcher: Mutex::new(None),
        });
        let emitter: JobEmitter = Arc::new(|_| {});
        (inner, emitter)
    }

    fn folder_input(path: &Path) -> InstallInput {
        InstallInput {
            kind: "folder".into(),
            path: path.to_string_lossy().to_string(),
            slug: None,
            category: None,
        }
    }

    #[test]
    fn queued_jobs_run_succeed_fail_cancel_and_clear() {
        let tmp = tempfile::tempdir().unwrap();
        let (inner, emit) = fixture(tmp.path());
        let good = tmp.path().join("good-skill");
        write_skill(&good, "good-skill");
        let empty = tmp.path().join("empty-folder");
        std::fs::create_dir_all(&empty).unwrap();

        let jobs = enqueue_jobs(
            &inner.install_jobs,
            vec![
                folder_input(&good),
                folder_input(&empty),
                folder_input(&good),
            ],
        );
        assert_eq!(jobs.len(), 3);
        assert!(jobs.iter().all(|job| job.status == "queued"));

        // Cancel the third job while it is still queued: the worker must skip it.
        let cancelled = cancel_install_job(&inner.install_jobs, &emit, &jobs[2].id).unwrap();
        assert_eq!(cancelled.status, "cancelled");
        assert!(cancelled.finished_at.is_some());

        run_queued_jobs(&inner, &emit);

        let listed = inner.install_jobs.list();
        assert_eq!(listed[0].status, "succeeded");
        let result = listed[0].result.as_ref().expect("install result");
        assert_eq!(result.slug, "good-skill");
        assert_eq!(result.kind, "skill");
        assert_eq!(listed[0].progress, Some(1.0));
        assert!(listed[0].hint.is_empty());

        assert_eq!(listed[1].status, "failed");
        let error = listed[1].error.as_ref().expect("job error");
        assert_eq!(error.code, codes::INVALID_ARGUMENT);
        assert!(error.message.contains("SKILL.md"));
        assert!(listed[1].hint.contains("不会自动安装任何依赖"));

        assert_eq!(listed[2].status, "cancelled");
        assert!(listed[2].hint.contains("技能库未被修改"));
        // The cancelled duplicate never installed a conflicting second copy.
        assert_eq!(
            inner
                .core
                .lock()
                .db
                .query_row("SELECT COUNT(*) FROM packs", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            1
        );

        // A fresh queued job survives clearing finished ones.
        let still_queued = enqueue_jobs(&inner.install_jobs, vec![folder_input(&good)]);
        let remaining = clear_finished_install_jobs(&inner.install_jobs);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, still_queued[0].id);
        assert_eq!(remaining[0].status, "queued");
    }

    #[test]
    fn start_jobs_requires_inputs_and_reports_missing_task() {
        let tmp = tempfile::tempdir().unwrap();
        let (inner, emit) = fixture(tmp.path());
        let err = start_install_jobs(inner.clone(), vec![], emit.clone()).unwrap_err();
        assert_eq!(err.code, codes::INVALID_ARGUMENT);
        let missing = cancel_install_job(&inner.install_jobs, &emit, "nope").unwrap_err();
        assert_eq!(missing.code, codes::NOT_FOUND);
        // File-level observer hooks: cancellation before any network access aborts early.
        let ws = inner.core.lock().workspace.clone().unwrap();
        let always_cancelled = || true;
        let noop_phase = |_: &str| {};
        let noop_progress = |_: u64, _: Option<u64>| {};
        let observer = InstallObserver {
            on_phase: &noop_phase,
            on_download: &noop_progress,
            is_cancelled: &always_cancelled,
        };
        let err = prepare_install_with(
            &ws,
            &InstallInput {
                kind: "github".into(),
                path: "https://github.com/acme/skills".into(),
                slug: None,
                category: None,
            },
            Some(&observer),
        )
        .unwrap_err();
        assert_eq!(err.code, codes::CANCELLED);
    }
}
