//! Unified background task queue (SPEC §17, §18).
//!
//! All long-running work goes through one store with two lanes:
//! - `network` (GitHub installs, skill-update scan, skill update, app-update download): serial
//!   (limit 1) with automatic retry/backoff on transient I/O errors.
//! - `local` (agent-directory scan, built-in probe scan, skill rollback): up to 2 tasks in parallel.
//!
//! Every state change emits `task:update`; task snapshots carry phase/progress/error/hint
//! and can be cancelled (queued immediately, running at the next cancellation checkpoint).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use serde_json::json;
use tauri::Emitter;

use crate::error::{codes, AppError, AppResult};
use crate::install::{prepare_install_with, InstallObserver};
use crate::models::{
    BackgroundTask, InstallInput, SkillUpdateCompleteEvent, SkillUpdateProgressEvent,
};
use crate::state::{AppStateInner, CoreState};

pub const EVENT_TASK_UPDATE: &str = "task:update";

pub const LANE_NETWORK: &str = "network";
pub const LANE_LOCAL: &str = "local";

/// External-network tasks (GitHub API / codeload / GitHub Releases) run one at a time.
pub const NETWORK_LANE_LIMIT: usize = 1;
/// Local-only scan/probe tasks can run two at a time.
pub const LOCAL_LANE_LIMIT: usize = 2;

pub const TYPE_INSTALL: &str = "install";
pub const TYPE_SKILL_UPDATE_SCAN: &str = "skill_update_scan";
pub const TYPE_SKILL_UPDATE: &str = "skill_update";
pub const TYPE_SKILL_ROLLBACK: &str = "skill_rollback";
pub const TYPE_APP_UPDATE_DOWNLOAD: &str = "app_update_download";
pub const TYPE_AGENT_SCAN: &str = "agent_scan";
pub const TYPE_PROBE_SCAN: &str = "probe_scan";

/// Unified guidance shown on failed install tasks (SPEC §16.2). SkillManager
/// detects dependencies but never installs them.
pub const FAILURE_HINT: &str = "可打开仓库页面查看 README 的手动安装说明，或把技能下载到本地后用「安装技能 → 本地文件夹 / ZIP」安装；SkillManager 只检测依赖，不会自动安装任何依赖。";

const CANCELLED_HINT: &str = "已清理未完成的临时文件，技能库未被修改。";
const APP_DOWNLOAD_HINT: &str =
    "网络不可达或下载中断时会自动重试；仍失败时可在「设置 → 应用更新」稍后重新下载。";
const SKILL_UPDATE_HINT: &str =
    "更新失败时技能库保持原样（旧版本未被替换）；网络中断会自动重试，也可在「后台任务」中点击重试。";
const SKILL_ROLLBACK_HINT: &str =
    "回滚失败时当前版本保持不变；请确认备份目录存在且未被其它程序占用后重试。";

static TASK_SEQ: AtomicU64 = AtomicU64::new(0);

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

fn new_task_id() -> String {
    let seq = TASK_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    format!("task-{}-{seq}", now_millis())
}

fn retry_backoff_secs(retry_count: u32) -> u64 {
    2u64.saturating_pow(retry_count.min(3))
}

fn is_retryable(lane: &str, error: &AppError) -> bool {
    lane == LANE_NETWORK && error.code == codes::IO
}

fn failure_hint(task_type: &str, error: &AppError) -> &'static str {
    if error.code == codes::CONFLICT {
        "该名称的目录已存在。安装单个链接时可在「安装技能」对话框的「目录名称（可选）」里填写其它名称，或用 /tree/<分支>/<子目录> 链接只安装其中一个技能。"
    } else if task_type == TYPE_APP_UPDATE_DOWNLOAD {
        APP_DOWNLOAD_HINT
    } else if task_type == TYPE_SKILL_UPDATE {
        SKILL_UPDATE_HINT
    } else if task_type == TYPE_SKILL_ROLLBACK {
        SKILL_ROLLBACK_HINT
    } else {
        FAILURE_HINT
    }
}

#[derive(Clone)]
pub enum TaskPayload {
    Install(InstallInput),
    SkillUpdateScan,
    SkillUpdate {
        slug: String,
    },
    SkillRollback {
        slug: String,
        backup: Option<String>,
    },
    AgentScan,
    ProbeScan,
    AppUpdateDownload {
        asset_name: String,
    },
}

struct TaskEntry {
    task: BackgroundTask,
    payload: TaskPayload,
    cancel: Arc<AtomicBool>,
    ready_at: Instant,
}

#[derive(Default)]
pub struct TaskStore {
    entries: Mutex<Vec<TaskEntry>>,
    scheduler_running: AtomicBool,
}

impl TaskStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn list(&self) -> Vec<BackgroundTask> {
        self.entries
            .lock()
            .iter()
            .map(|entry| entry.task.clone())
            .collect()
    }

    pub fn get(&self, id: &str) -> Option<BackgroundTask> {
        self.entries
            .lock()
            .iter()
            .find(|entry| entry.task.id == id)
            .map(|entry| entry.task.clone())
    }
}

fn emit_task(inner: &AppStateInner, task: BackgroundTask) {
    if let Some(app) = &inner.app {
        let _ = app.emit(EVENT_TASK_UPDATE, task);
    }
}

fn emit_app_event<T: serde::Serialize + Clone>(inner: &AppStateInner, event: &str, payload: T) {
    if let Some(app) = &inner.app {
        let _ = app.emit(event, payload);
    }
}

struct NewTask {
    task_type: &'static str,
    lane: &'static str,
    title: String,
    source: String,
    kind: String,
    max_retries: u32,
}

fn enqueue(inner: &Arc<AppStateInner>, spec: NewTask, payload: TaskPayload) -> BackgroundTask {
    let task = BackgroundTask {
        id: new_task_id(),
        task_type: spec.task_type.to_string(),
        lane: spec.lane.to_string(),
        title: spec.title,
        source: spec.source,
        kind: spec.kind,
        status: "queued".to_string(),
        phase: "排队中".to_string(),
        progress: None,
        message: "等待执行".to_string(),
        error: None,
        result: None,
        data: None,
        hint: String::new(),
        retry_count: 0,
        max_retries: spec.max_retries,
        created_at: now_string(),
        started_at: None,
        finished_at: None,
    };
    inner.tasks.entries.lock().push(TaskEntry {
        task: task.clone(),
        payload,
        cancel: Arc::new(AtomicBool::new(false)),
        ready_at: Instant::now(),
    });
    emit_task(inner, task.clone());
    ensure_scheduler(inner.clone());
    task
}

fn has_active(inner: &AppStateInner, task_type: &str) -> bool {
    inner.tasks.entries.lock().iter().any(|entry| {
        entry.task.task_type == task_type
            && matches!(entry.task.status.as_str(), "queued" | "running")
    })
}

fn find_active_task(
    inner: &AppStateInner,
    task_type: &str,
    source: &str,
) -> Option<BackgroundTask> {
    inner
        .tasks
        .entries
        .lock()
        .iter()
        .find(|entry| {
            entry.task.task_type == task_type
                && entry.task.source == source
                && matches!(entry.task.status.as_str(), "queued" | "running")
        })
        .map(|entry| entry.task.clone())
}

// ---------------------------------------------------------------------------
// Public enqueue / query / control API
// ---------------------------------------------------------------------------

pub fn start_install_jobs(
    inner: &Arc<AppStateInner>,
    inputs: Vec<InstallInput>,
) -> AppResult<Vec<BackgroundTask>> {
    if inputs.is_empty() {
        return Err(AppError::invalid("请提供至少一个安装来源"));
    }
    {
        let core = inner.core.lock();
        if core.workspace.is_none() {
            return Err(AppError::workspace("尚未配置技能库 workspace"));
        }
    }
    let mut created = Vec::new();
    for input in inputs {
        let source = input.path.clone();
        let kind = input.kind.clone();
        created.push(enqueue(
            inner,
            NewTask {
                task_type: TYPE_INSTALL,
                lane: LANE_NETWORK,
                title: "安装技能 / 技能包".to_string(),
                source,
                kind,
                max_retries: 2,
            },
            TaskPayload::Install(input),
        ));
    }
    Ok(created)
}

/// Enqueues the skill-update scan. Returns `None` when one is already queued/running.
pub fn start_skill_update_scan(inner: &Arc<AppStateInner>) -> AppResult<Option<BackgroundTask>> {
    if has_active(inner, TYPE_SKILL_UPDATE_SCAN) {
        return Ok(None);
    }
    Ok(Some(enqueue(
        inner,
        NewTask {
            task_type: TYPE_SKILL_UPDATE_SCAN,
            lane: LANE_NETWORK,
            title: "扫描技能更新".to_string(),
            source: String::new(),
            kind: String::new(),
            max_retries: 1,
        },
        TaskPayload::SkillUpdateScan,
    )))
}

/// Enqueues a single-skill update on the network lane (V1.3.3 §18.1). Reuses the active task
/// when the same slug is already queued/running.
pub fn start_skill_update(inner: &Arc<AppStateInner>, slug: &str) -> AppResult<BackgroundTask> {
    let slug = slug.trim().to_string();
    {
        let core = inner.core.lock();
        if core.workspace.is_none() {
            return Err(AppError::workspace("尚未配置技能库 workspace"));
        }
        let source = crate::db::get_pack_source(&core.db, &slug)?
            .ok_or_else(|| AppError::not_found(format!("未找到技能：{slug}")))?;
        if source.owner.trim().is_empty() || source.repo_slug.trim().is_empty() {
            return Err(AppError::invalid("该技能没有登记官方来源仓库，无法更新"));
        }
    }
    if let Some(existing) = find_active_task(inner, TYPE_SKILL_UPDATE, &slug) {
        return Ok(existing);
    }
    Ok(enqueue(
        inner,
        NewTask {
            task_type: TYPE_SKILL_UPDATE,
            lane: LANE_NETWORK,
            title: "更新技能".to_string(),
            source: slug.clone(),
            kind: "skill_update".to_string(),
            max_retries: 2,
        },
        TaskPayload::SkillUpdate { slug },
    ))
}

/// Enqueues one `skill_update` task per updatable skill (V1.3.3 §18.2). Active tasks for the
/// same slug are reused and returned alongside the newly created ones.
pub fn start_skill_updates(inner: &Arc<AppStateInner>) -> AppResult<Vec<BackgroundTask>> {
    let slugs = {
        let core = inner.core.lock();
        if core.workspace.is_none() {
            return Err(AppError::workspace("尚未配置技能库 workspace"));
        }
        crate::db::list_updatable_slugs(&core.db)?
    };
    if slugs.is_empty() {
        return Err(AppError::invalid("当前没有可更新的技能，请先扫描技能更新"));
    }
    let mut tasks = Vec::new();
    for slug in slugs {
        if let Some(existing) = find_active_task(inner, TYPE_SKILL_UPDATE, &slug) {
            tasks.push(existing);
            continue;
        }
        let has_source = {
            let core = inner.core.lock();
            crate::db::get_pack_source(&core.db, &slug)?
                .map(|source| {
                    !source.owner.trim().is_empty() && !source.repo_slug.trim().is_empty()
                })
                .unwrap_or(false)
        };
        if !has_source {
            continue;
        }
        tasks.push(enqueue(
            inner,
            NewTask {
                task_type: TYPE_SKILL_UPDATE,
                lane: LANE_NETWORK,
                title: "更新技能".to_string(),
                source: slug.clone(),
                kind: "skill_update".to_string(),
                max_retries: 2,
            },
            TaskPayload::SkillUpdate { slug },
        ));
    }
    if tasks.is_empty() {
        return Err(AppError::invalid("当前没有可更新的技能，请先扫描技能更新"));
    }
    Ok(tasks)
}

/// Enqueues a rollback of `slug` to `backup` (or the newest backup) on the local lane
/// (V1.3.3 §18.3). Validates that the backup exists before queueing.
pub fn start_skill_rollback(
    inner: &Arc<AppStateInner>,
    slug: &str,
    backup: Option<&str>,
) -> AppResult<BackgroundTask> {
    let slug = slug.trim().to_string();
    let resolved = {
        let core = inner.core.lock();
        let Some(workspace) = core.workspace.as_ref() else {
            return Err(AppError::workspace("尚未配置技能库 workspace"));
        };
        crate::updates::resolve_skill_backup(workspace, &slug, backup)?.1
    };
    if let Some(existing) = find_active_task(inner, TYPE_SKILL_ROLLBACK, &slug) {
        return Ok(existing);
    }
    Ok(enqueue(
        inner,
        NewTask {
            task_type: TYPE_SKILL_ROLLBACK,
            lane: LANE_LOCAL,
            title: "回滚技能版本".to_string(),
            source: slug.clone(),
            kind: "skill_rollback".to_string(),
            max_retries: 0,
        },
        TaskPayload::SkillRollback {
            slug,
            backup: Some(resolved.name),
        },
    ))
}

pub fn start_agent_scan(inner: &Arc<AppStateInner>) -> AppResult<BackgroundTask> {
    Ok(enqueue(
        inner,
        NewTask {
            task_type: TYPE_AGENT_SCAN,
            lane: LANE_LOCAL,
            title: "扫描挂载目标目录".to_string(),
            source: String::new(),
            kind: String::new(),
            max_retries: 0,
        },
        TaskPayload::AgentScan,
    ))
}

pub fn start_probe_scan(inner: &Arc<AppStateInner>) -> AppResult<BackgroundTask> {
    Ok(enqueue(
        inner,
        NewTask {
            task_type: TYPE_PROBE_SCAN,
            lane: LANE_LOCAL,
            title: "扫描内置与已有技能".to_string(),
            source: String::new(),
            kind: String::new(),
            max_retries: 0,
        },
        TaskPayload::ProbeScan,
    ))
}

/// Enqueues an app-update installer download on the network lane. Reuses the active
/// download task when the same asset is already queued/running.
pub fn start_app_update_download(
    inner: &Arc<AppStateInner>,
    asset_name: &str,
) -> AppResult<BackgroundTask> {
    let safe_name = crate::updates::validate_asset_filename(asset_name)?;
    {
        let entries = inner.tasks.entries.lock();
        if let Some(existing) = entries.iter().find(|entry| {
            entry.task.task_type == TYPE_APP_UPDATE_DOWNLOAD
                && entry.task.source == safe_name
                && matches!(entry.task.status.as_str(), "queued" | "running")
        }) {
            return Ok(existing.task.clone());
        }
    }
    Ok(enqueue(
        inner,
        NewTask {
            task_type: TYPE_APP_UPDATE_DOWNLOAD,
            lane: LANE_NETWORK,
            title: "下载应用更新".to_string(),
            source: safe_name.clone(),
            kind: "app_update".to_string(),
            max_retries: 2,
        },
        TaskPayload::AppUpdateDownload {
            asset_name: safe_name,
        },
    ))
}

pub fn list_tasks(inner: &AppStateInner) -> Vec<BackgroundTask> {
    inner.tasks.list()
}

pub fn cancel_task(inner: &AppStateInner, id: &str) -> AppResult<BackgroundTask> {
    let changed = {
        let mut entries = inner.tasks.entries.lock();
        let Some(entry) = entries.iter_mut().find(|entry| entry.task.id == id) else {
            return Err(AppError::not_found(format!("未找到后台任务：{id}")));
        };
        match entry.task.status.as_str() {
            "queued" => {
                entry.cancel.store(true, Ordering::SeqCst);
                entry.task.status = "cancelled".to_string();
                entry.task.phase = "已取消".to_string();
                entry.task.progress = None;
                entry.task.message = "任务在开始前已取消".to_string();
                entry.task.hint = CANCELLED_HINT.to_string();
                entry.task.finished_at = Some(now_string());
                Some(entry.task.clone())
            }
            "running" => {
                entry.cancel.store(true, Ordering::SeqCst);
                entry.task.message = "正在取消…".to_string();
                Some(entry.task.clone())
            }
            _ => None,
        }
    };
    if let Some(task) = &changed {
        emit_task(inner, task.clone());
    }
    inner
        .tasks
        .get(id)
        .ok_or_else(|| AppError::not_found(format!("未找到后台任务：{id}")))
}

pub fn retry_task(inner: &Arc<AppStateInner>, id: &str) -> AppResult<BackgroundTask> {
    let updated = {
        let mut entries = inner.tasks.entries.lock();
        let Some(entry) = entries.iter_mut().find(|entry| entry.task.id == id) else {
            return Err(AppError::not_found(format!("未找到后台任务：{id}")));
        };
        if !matches!(entry.task.status.as_str(), "failed" | "cancelled") {
            return Err(AppError::invalid("只有失败或已取消的任务可以重试"));
        }
        entry.cancel.store(false, Ordering::SeqCst);
        entry.ready_at = Instant::now();
        entry.task.status = "queued".to_string();
        entry.task.phase = "等待重试".to_string();
        entry.task.progress = None;
        entry.task.message = "已重新加入后台任务队列".to_string();
        entry.task.error = None;
        entry.task.hint = String::new();
        entry.task.result = None;
        entry.task.data = None;
        entry.task.retry_count = 0;
        entry.task.started_at = None;
        entry.task.finished_at = None;
        entry.task.clone()
    };
    emit_task(inner, updated.clone());
    ensure_scheduler(inner.clone());
    Ok(updated)
}

/// Removes finished (succeeded / failed / cancelled) tasks and returns what remains.
pub fn clear_finished_tasks(inner: &AppStateInner) -> Vec<BackgroundTask> {
    let mut entries = inner.tasks.entries.lock();
    entries.retain(|entry| {
        !matches!(
            entry.task.status.as_str(),
            "succeeded" | "failed" | "cancelled"
        )
    });
    entries.iter().map(|entry| entry.task.clone()).collect()
}

// ---------------------------------------------------------------------------
// Scheduler (two lanes, bounded concurrency)
// ---------------------------------------------------------------------------

pub fn ensure_scheduler(inner: Arc<AppStateInner>) {
    if inner
        .tasks
        .scheduler_running
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let _ = std::thread::Builder::new()
            .name("skillmanager-tasks".to_string())
            .spawn(move || scheduler_loop(inner));
    }
}

fn scheduler_loop(inner: Arc<AppStateInner>) {
    loop {
        dispatch_ready(&inner);
        let pending = {
            let entries = inner.tasks.entries.lock();
            entries
                .iter()
                .any(|entry| matches!(entry.task.status.as_str(), "queued" | "running"))
        };
        if !pending {
            inner.tasks.scheduler_running.store(false, Ordering::SeqCst);
            // A task may have been enqueued while we were exiting; re-arm if so.
            let again = inner
                .tasks
                .entries
                .lock()
                .iter()
                .any(|entry| matches!(entry.task.status.as_str(), "queued" | "running"));
            if !again {
                break;
            }
            if inner
                .tasks
                .scheduler_running
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                break;
            }
            continue;
        }
        std::thread::sleep(Duration::from_millis(60));
    }
}

struct Dispatch {
    id: String,
    payload: TaskPayload,
    cancel: Arc<AtomicBool>,
    snapshot: BackgroundTask,
}

fn dispatch_ready(inner: &Arc<AppStateInner>) {
    let now = Instant::now();
    let mut to_start: Vec<Dispatch> = Vec::new();
    let mut newly_cancelled: Vec<BackgroundTask> = Vec::new();
    {
        let mut entries = inner.tasks.entries.lock();
        let mut network_running = entries
            .iter()
            .filter(|entry| entry.task.status == "running" && entry.task.lane == LANE_NETWORK)
            .count();
        let mut local_running = entries
            .iter()
            .filter(|entry| entry.task.status == "running" && entry.task.lane == LANE_LOCAL)
            .count();
        for entry in entries.iter_mut() {
            if entry.task.status != "queued" || entry.ready_at > now {
                continue;
            }
            if entry.task.lane == LANE_NETWORK {
                if network_running >= NETWORK_LANE_LIMIT {
                    continue;
                }
            } else if local_running >= LOCAL_LANE_LIMIT {
                continue;
            }
            if entry.cancel.load(Ordering::SeqCst) {
                entry.task.status = "cancelled".to_string();
                entry.task.phase = "已取消".to_string();
                entry.task.progress = None;
                entry.task.message = "任务在启动前已取消".to_string();
                entry.task.hint = CANCELLED_HINT.to_string();
                entry.task.finished_at = Some(now_string());
                newly_cancelled.push(entry.task.clone());
                continue;
            }
            if entry.task.lane == LANE_NETWORK {
                network_running += 1;
            } else {
                local_running += 1;
            }
            entry.task.status = "running".to_string();
            entry.task.phase = "准备中".to_string();
            entry.task.message = "正在准备任务…".to_string();
            if entry.task.started_at.is_none() {
                entry.task.started_at = Some(now_string());
            }
            to_start.push(Dispatch {
                id: entry.task.id.clone(),
                payload: entry.payload.clone(),
                cancel: entry.cancel.clone(),
                snapshot: entry.task.clone(),
            });
        }
    }
    for task in newly_cancelled {
        emit_task(inner, task);
    }
    for dispatch in to_start {
        emit_task(inner, dispatch.snapshot);
        let worker_inner = inner.clone();
        let id = dispatch.id.clone();
        let _ = std::thread::Builder::new()
            .name(format!("sm-task-{}", id))
            .spawn(move || {
                execute_task(&worker_inner, &id, dispatch.payload, dispatch.cancel);
            });
    }
}

// ---------------------------------------------------------------------------
// Task execution
// ---------------------------------------------------------------------------

fn update_task(
    inner: &AppStateInner,
    id: &str,
    mutate: impl FnOnce(&mut BackgroundTask),
) -> Option<BackgroundTask> {
    let updated = {
        let mut entries = inner.tasks.entries.lock();
        let entry = entries.iter_mut().find(|entry| entry.task.id == id)?;
        mutate(&mut entry.task);
        entry.task.clone()
    };
    emit_task(inner, updated.clone());
    Some(updated)
}

/// Applies a failure to a task. Returns the backoff duration when the error is retryable
/// and retries remain (the task goes back to `queued`), or `None` when it becomes `failed`.
fn apply_failure(task: &mut BackgroundTask, error: AppError, now: Instant) -> Option<Duration> {
    if is_retryable(&task.lane, &error) && task.retry_count < task.max_retries {
        task.retry_count += 1;
        let backoff = Duration::from_secs(retry_backoff_secs(task.retry_count));
        task.status = "queued".to_string();
        task.phase = "等待重试".to_string();
        task.progress = None;
        task.message = format!(
            "{}；{} 秒后自动重试（第 {}/{} 次）",
            error.message,
            backoff.as_secs(),
            task.retry_count,
            task.max_retries
        );
        task.error = None;
        task.hint = String::new();
        let _ = now;
        return Some(backoff);
    }
    let hint = failure_hint(&task.task_type, &error).to_string();
    task.status = "failed".to_string();
    task.phase = "失败".to_string();
    task.progress = None;
    task.message = error.message.clone();
    task.error = Some(error);
    task.hint = hint;
    task.result = None;
    task.finished_at = Some(now_string());
    None
}

fn finish_failure(inner: &Arc<AppStateInner>, id: &str, error: AppError) {
    let now = Instant::now();
    let mut backoff: Option<Duration> = None;
    let mut updated: Option<BackgroundTask> = None;
    {
        let mut entries = inner.tasks.entries.lock();
        if let Some(entry) = entries.iter_mut().find(|entry| entry.task.id == id) {
            backoff = apply_failure(&mut entry.task, error, now);
            if let Some(delay) = backoff {
                entry.ready_at = now + delay;
            }
            updated = Some(entry.task.clone());
        }
    }
    if let Some(task) = updated {
        emit_task(inner, task);
    }
    if backoff.is_some() {
        ensure_scheduler(inner.clone());
    }
}

fn mark_cancelled(inner: &AppStateInner, id: &str) {
    update_task(inner, id, |task| {
        task.status = "cancelled".to_string();
        task.phase = "已取消".to_string();
        task.progress = None;
        task.message = "任务已取消".to_string();
        task.error = None;
        task.result = None;
        task.hint = CANCELLED_HINT.to_string();
        task.finished_at = Some(now_string());
    });
}

fn execute_task(
    inner: &Arc<AppStateInner>,
    id: &str,
    payload: TaskPayload,
    cancel: Arc<AtomicBool>,
) {
    match payload {
        TaskPayload::Install(input) => run_install_task(inner, id, &input, &cancel),
        TaskPayload::SkillUpdateScan => run_skill_scan_task(inner, id, &cancel),
        TaskPayload::SkillUpdate { slug } => run_skill_update_task(inner, id, &slug, &cancel),
        TaskPayload::SkillRollback { slug, backup } => {
            run_skill_rollback_task(inner, id, &slug, backup.as_deref(), &cancel)
        }
        TaskPayload::AgentScan => run_agent_scan_task(inner, id),
        TaskPayload::ProbeScan => run_probe_scan_task(inner, id),
        TaskPayload::AppUpdateDownload { asset_name } => {
            run_app_download_task(inner, id, &asset_name, &cancel)
        }
    }
}

fn install_phase_label(phase: &str) -> (&'static str, &'static str) {
    match phase {
        "resolve" => ("解析仓库", "正在解析 GitHub 链接并探测分支…"),
        "download" => ("下载仓库", "正在下载仓库 ZIP…"),
        "extract" => ("解压与检查", "正在解压并检查 SKILL.md…"),
        _ => ("准备中", "正在准备安装…"),
    }
}

fn run_install_task(
    inner: &Arc<AppStateInner>,
    id: &str,
    input: &InstallInput,
    cancel: &Arc<AtomicBool>,
) {
    let Some(workspace) = ({ inner.core.lock().workspace.clone() }) else {
        finish_failure(inner, id, AppError::workspace("尚未配置技能库 workspace"));
        return;
    };

    let started = Instant::now();
    let last_emit_ms = AtomicU64::new(0);
    let on_phase = |phase: &str| {
        let (label, message) = install_phase_label(phase);
        update_task(inner, id, |task| {
            if task.status == "running" {
                task.phase = label.to_string();
                task.message = message.to_string();
                if phase != "download" {
                    task.progress = None;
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
        update_task(inner, id, |task| {
            if task.status == "running" {
                task.phase = "下载仓库".to_string();
                task.progress = progress;
                task.message = message;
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
                mark_cancelled(inner, id);
            } else {
                finish_failure(inner, id, error);
            }
            return;
        }
    };
    if cancel.load(Ordering::SeqCst) {
        prepared.cleanup();
        mark_cancelled(inner, id);
        return;
    }
    update_task(inner, id, |task| {
        if task.status == "running" {
            task.phase = "安装并扫描".to_string();
            task.progress = None;
            task.message = "正在写入 vault/_packs 并更新索引…".to_string();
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
            update_task(inner, id, |task| {
                task.status = "succeeded".to_string();
                task.phase = "已完成".to_string();
                task.progress = Some(1.0);
                task.message = message;
                task.error = None;
                task.hint = String::new();
                task.result = Some(result.clone());
                task.finished_at = Some(now_string());
            });
        }
        Err(error) => finish_failure(inner, id, error),
    }
}

fn run_skill_scan_task(inner: &Arc<AppStateInner>, id: &str, cancel: &Arc<AtomicBool>) {
    let (sources, stored) = {
        let core = inner.core.lock();
        let sources = match crate::db::list_pack_sources(&core.db) {
            Ok(sources) => sources,
            Err(error) => {
                drop(core);
                finish_failure(inner, id, error);
                return;
            }
        };
        let mut stored = std::collections::HashMap::new();
        for source in &sources {
            if let Ok((_, sha)) = crate::db::remote_head(&core.db, &source.slug) {
                if !sha.is_empty() {
                    stored.insert(source.slug.clone(), sha);
                }
            }
        }
        (sources, stored)
    };
    let total = sources.len();
    let mut checked = 0usize;
    let mut available = 0usize;
    let mut failed = 0usize;
    let mut available_slugs: Vec<String> = Vec::new();
    update_task(inner, id, |task| {
        task.phase = "扫描更新".to_string();
        task.progress = if total == 0 { Some(1.0) } else { Some(0.0) };
        task.message = format!("正在检查 0/{total} 个技能来源…");
    });
    for source in &sources {
        if cancel.load(Ordering::SeqCst) {
            record_skill_scan_time(inner);
            mark_cancelled(inner, id);
            return;
        }
        let info = crate::updates::check_skill_update_remote(
            source,
            stored.get(&source.slug).map(String::as_str),
        );
        {
            let core = inner.core.lock();
            let _ = crate::db::save_pack_update(&core.db, &info);
        }
        checked += 1;
        match info.status.as_str() {
            "update_available" => {
                available += 1;
                available_slugs.push(source.slug.clone());
            }
            "error" => failed += 1,
            _ => {}
        }
        let progress = if total > 0 {
            Some(checked as f64 / total as f64)
        } else {
            Some(1.0)
        };
        emit_app_event(
            inner,
            "skill-update:progress",
            SkillUpdateProgressEvent {
                done: checked,
                total,
                current: source.name.clone(),
                available,
                failed,
            },
        );
        update_task(inner, id, |task| {
            task.phase = "扫描更新".to_string();
            task.progress = progress;
            task.message = format!(
                "正在检查 {checked}/{total} 个技能来源 · 可更新 {available} · 失败 {failed}"
            );
            task.data = Some(json!({
                "done": checked,
                "total": total,
                "current": source.name,
                "available": available,
                "failed": failed,
            }));
        });
    }
    let complete = SkillUpdateCompleteEvent {
        checked,
        available,
        failed,
        available_slugs,
    };
    emit_app_event(inner, "skill-update:complete", complete.clone());
    record_skill_scan_time(inner);
    let message = format!(
        "检查 {checked} 个 · 可更新 {available} 个{}",
        if failed > 0 {
            format!(" · 网络失败 {failed} 个")
        } else {
            String::new()
        }
    );
    let data = serde_json::to_value(&complete).ok();
    update_task(inner, id, |task| {
        task.status = "succeeded".to_string();
        task.phase = "已完成".to_string();
        task.progress = Some(1.0);
        task.message = message;
        task.error = None;
        task.hint = String::new();
        task.data = data;
        task.finished_at = Some(now_string());
    });
}

fn record_skill_scan_time(inner: &AppStateInner) {
    let core = inner.core.lock();
    let _ = crate::db::set_last_skill_scan_at(&core.db, &now_string());
}

fn skill_update_phase_label(phase: &str) -> (&'static str, &'static str) {
    match phase {
        "check" => ("检查远端", "正在检查远端最新提交…"),
        "download" => ("下载更新", "正在下载最新版本 ZIP…"),
        "extract" => ("解压与检查", "正在解压并检查 SKILL.md…"),
        _ => ("准备中", "正在准备更新…"),
    }
}

fn mark_skill_task_succeeded(
    inner: &AppStateInner,
    id: &str,
    result: &crate::models::SkillUpdateResult,
) {
    let data = serde_json::to_value(result).ok();
    let message = result.message.clone();
    update_task(inner, id, |task| {
        task.status = "succeeded".to_string();
        task.phase = "已完成".to_string();
        task.progress = Some(1.0);
        task.message = message;
        task.error = None;
        task.hint = String::new();
        task.data = data;
        task.finished_at = Some(now_string());
    });
}

fn run_skill_update_task(
    inner: &Arc<AppStateInner>,
    id: &str,
    slug: &str,
    cancel: &Arc<AtomicBool>,
) {
    let Some(workspace) = ({ inner.core.lock().workspace.clone() }) else {
        finish_failure(inner, id, AppError::workspace("尚未配置技能库 workspace"));
        return;
    };
    let source = {
        let core = inner.core.lock();
        match crate::db::get_pack_source(&core.db, slug) {
            Ok(Some(source)) => source,
            Ok(None) => {
                drop(core);
                finish_failure(
                    inner,
                    id,
                    AppError::not_found(format!("未找到技能：{slug}")),
                );
                return;
            }
            Err(error) => {
                drop(core);
                finish_failure(inner, id, error);
                return;
            }
        }
    };
    let started = Instant::now();
    let last_emit_ms = AtomicU64::new(0);
    let on_phase = |phase: &str| {
        let (label, message) = skill_update_phase_label(phase);
        update_task(inner, id, |task| {
            if task.status == "running" {
                task.phase = label.to_string();
                task.message = format!("{slug}：{message}");
                if phase != "download" {
                    task.progress = None;
                }
            }
        });
    };
    let on_download = |done: u64, total: Option<u64>| -> bool {
        let elapsed = started.elapsed().as_millis() as u64;
        let last = last_emit_ms.load(Ordering::Relaxed);
        let finished = total.map(|size| done >= size).unwrap_or(false);
        if !finished && last != 0 && elapsed.saturating_sub(last) < 150 {
            return true;
        }
        last_emit_ms.store(elapsed.max(1), Ordering::Relaxed);
        let progress = total
            .filter(|size| *size > 0)
            .map(|size| (done as f64 / size as f64).clamp(0.0, 1.0));
        let message = match total {
            Some(size) if size > 0 => format!(
                "{slug}：正在下载最新版本 {} / {}",
                format_bytes(done),
                format_bytes(size)
            ),
            _ => format!("{slug}：正在下载最新版本，已接收 {}", format_bytes(done)),
        };
        update_task(inner, id, |task| {
            if task.status == "running" {
                task.phase = "下载更新".to_string();
                task.progress = progress;
                task.message = message;
            }
        });
        true
    };
    let is_cancelled = || cancel.load(Ordering::SeqCst);

    let prepared = match crate::updates::prepare_skill_update_with(
        &workspace,
        &source,
        &on_phase,
        &on_download,
        &is_cancelled,
    ) {
        Ok(prepared) => prepared,
        Err(error) => {
            if error.code == codes::CANCELLED || cancel.load(Ordering::SeqCst) {
                mark_cancelled(inner, id);
            } else {
                finish_failure(inner, id, error);
            }
            return;
        }
    };
    if cancel.load(Ordering::SeqCst) {
        prepared.cleanup();
        mark_cancelled(inner, id);
        return;
    }
    update_task(inner, id, |task| {
        if task.status == "running" {
            task.phase = "备份并替换".to_string();
            task.progress = None;
            task.message = format!("{slug}：正在备份旧版本并替换为最新内容…");
        }
    });
    let result = {
        let mut core = inner.core.lock();
        let CoreState { db, agents, .. } = &mut *core;
        crate::updates::apply_skill_update(db, &workspace, agents, slug, &prepared)
    };
    match result {
        Ok(result) => mark_skill_task_succeeded(inner, id, &result),
        Err(error) => {
            prepared.cleanup();
            finish_failure(inner, id, error);
        }
    }
}

fn run_skill_rollback_task(
    inner: &Arc<AppStateInner>,
    id: &str,
    slug: &str,
    backup: Option<&str>,
    cancel: &Arc<AtomicBool>,
) {
    let Some(workspace) = ({ inner.core.lock().workspace.clone() }) else {
        finish_failure(inner, id, AppError::workspace("尚未配置技能库 workspace"));
        return;
    };
    update_task(inner, id, |task| {
        task.phase = "准备回滚".to_string();
        task.message = format!("正在准备回滚 {slug}…");
    });
    if cancel.load(Ordering::SeqCst) {
        mark_cancelled(inner, id);
        return;
    }
    update_task(inner, id, |task| {
        if task.status == "running" {
            task.phase = "替换并扫描".to_string();
            task.progress = None;
            task.message = format!("{slug}：正在用备份替换当前版本并重新索引…");
        }
    });
    let result = {
        let mut core = inner.core.lock();
        let CoreState { db, agents, .. } = &mut *core;
        crate::updates::apply_skill_rollback(db, &workspace, agents, slug, backup)
    };
    match result {
        Ok(result) => mark_skill_task_succeeded(inner, id, &result),
        Err(error) => finish_failure(inner, id, error),
    }
}

fn run_agent_scan_task(inner: &Arc<AppStateInner>, id: &str) {
    update_task(inner, id, |task| {
        task.phase = "扫描目录".to_string();
        task.message = "正在扫描用户目录下的智能体框架目录…".to_string();
    });
    let candidates = {
        let core = inner.core.lock();
        crate::agents::scan_agent_candidates(&core.agents)
    };
    let count = candidates.len();
    let data = json!({ "candidates": candidates });
    update_task(inner, id, |task| {
        task.status = "succeeded".to_string();
        task.phase = "已完成".to_string();
        task.progress = Some(1.0);
        task.message =
            format!("扫描完成：发现 {count} 个可添加的挂载目标，请在设置中选择需要添加的目录");
        task.data = Some(data);
        task.finished_at = Some(now_string());
    });
}

fn run_probe_scan_task(inner: &Arc<AppStateInner>, id: &str) {
    update_task(inner, id, |task| {
        task.phase = "只读探查".to_string();
        task.message = "正在只读扫描各智能体目录中的已有技能…".to_string();
    });
    let probes = {
        let core = inner.core.lock();
        let packs = core.workspace.as_ref().map(|ws| ws.packs_dir.clone());
        crate::probe::probe_agents(&core.db, &core.agents, packs.as_deref())
    };
    let skill_total: usize = probes.iter().map(|probe| probe.skills.len()).sum();
    let message = format!(
        "扫描完成：{} 个智能体目录 · {} 个技能",
        probes.len(),
        skill_total
    );
    let data = serde_json::to_value(&probes)
        .ok()
        .map(|value| json!({ "probes": value }));
    update_task(inner, id, |task| {
        task.status = "succeeded".to_string();
        task.phase = "已完成".to_string();
        task.progress = Some(1.0);
        task.message = message;
        task.data = data;
        task.finished_at = Some(now_string());
    });
}

fn run_app_download_task(
    inner: &Arc<AppStateInner>,
    id: &str,
    asset_name: &str,
    cancel: &Arc<AtomicBool>,
) {
    update_task(inner, id, |task| {
        task.phase = "下载更新".to_string();
        task.message = format!("正在下载 {asset_name}…");
    });
    let started = Instant::now();
    let last_emit_ms = AtomicU64::new(0);
    let result =
        crate::updates::download_app_update_asset_with(inner, asset_name, |done, total| {
            let elapsed = started.elapsed().as_millis() as u64;
            let last = last_emit_ms.load(Ordering::Relaxed);
            let finished = total.map(|size| done >= size).unwrap_or(false);
            if !finished && last != 0 && elapsed.saturating_sub(last) < 150 {
                return !cancel.load(Ordering::SeqCst);
            }
            last_emit_ms.store(elapsed.max(1), Ordering::Relaxed);
            let progress = total
                .filter(|size| *size > 0)
                .map(|size| (done as f64 / size as f64).clamp(0.0, 1.0));
            let message = match total {
                Some(size) if size > 0 => format!(
                    "正在下载应用更新：{} / {}",
                    format_bytes(done),
                    format_bytes(size)
                ),
                _ => format!("正在下载应用更新：已接收 {}", format_bytes(done)),
            };
            update_task(inner, id, |task| {
                if task.status == "running" {
                    task.phase = "下载更新".to_string();
                    task.progress = progress;
                    task.message = message;
                }
            });
            !cancel.load(Ordering::SeqCst)
        });
    match result {
        Ok(info) => {
            let message = format!("新版本 v{} 安装包已下载", info.latest_version);
            let data = json!({
                "downloadedPath": info.downloaded_path,
                "latestVersion": info.latest_version,
            });
            update_task(inner, id, |task| {
                task.status = "succeeded".to_string();
                task.phase = "已完成".to_string();
                task.progress = Some(1.0);
                task.message = message;
                task.error = None;
                task.hint = String::new();
                task.data = Some(data);
                task.finished_at = Some(now_string());
            });
        }
        Err(error) => {
            if error.code == codes::CANCELLED || cancel.load(Ordering::SeqCst) {
                mark_cancelled(inner, id);
            } else {
                finish_failure(inner, id, error);
            }
        }
    }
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

    fn fixture(tmp: &Path, agents: Vec<crate::agents::AgentDef>) -> Arc<AppStateInner> {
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
            agents,
            scan: crate::models::ScanStatus::default(),
        };
        let data_dir = root.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        Arc::new(AppStateInner {
            core: ParkingMutex::new(core),
            scan_lock: AtomicBool::new(false),
            tasks: Arc::new(TaskStore::new()),
            app: None,
            launch_hidden: false,
            app_start: Instant::now(),
            data_dir,
            trace_file: None,
            watcher: Mutex::new(None),
        })
    }

    fn folder_input(path: &Path) -> InstallInput {
        InstallInput {
            kind: "folder".into(),
            path: path.to_string_lossy().to_string(),
            slug: None,
            category: None,
        }
    }

    fn wait_terminal(inner: &AppStateInner, id: &str, timeout_ms: u64) -> BackgroundTask {
        let started = Instant::now();
        loop {
            let task = inner.tasks.get(id).expect("task exists");
            if matches!(task.status.as_str(), "succeeded" | "failed" | "cancelled") {
                return task;
            }
            if started.elapsed().as_millis() as u64 > timeout_ms {
                panic!("task {id} did not finish: {task:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn install_tasks_run_via_scheduler_with_failure_guidance() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = fixture(tmp.path(), vec![]);
        let good = tmp.path().join("good-skill");
        write_skill(&good, "good-skill");
        let empty = tmp.path().join("empty-folder");
        std::fs::create_dir_all(&empty).unwrap();

        let jobs =
            start_install_jobs(&inner, vec![folder_input(&good), folder_input(&empty)]).unwrap();
        assert_eq!(jobs.len(), 2);
        assert!(jobs.iter().all(|job| job.status == "queued"));
        assert!(jobs
            .iter()
            .all(|job| job.task_type == TYPE_INSTALL && job.lane == LANE_NETWORK));

        let good_done = wait_terminal(&inner, &jobs[0].id, 5000);
        assert_eq!(good_done.status, "succeeded");
        assert_eq!(good_done.result.as_ref().unwrap().slug, "good-skill");
        assert_eq!(good_done.result.as_ref().unwrap().kind, "skill");
        assert_eq!(good_done.progress, Some(1.0));

        let bad_done = wait_terminal(&inner, &jobs[1].id, 5000);
        assert_eq!(bad_done.status, "failed");
        assert_eq!(
            bad_done.error.as_ref().unwrap().code,
            codes::INVALID_ARGUMENT
        );
        assert!(bad_done.hint.contains("不会自动安装任何依赖"));

        // Retrying re-queues the failed task and it fails again deterministically.
        let retried = retry_task(&inner, &jobs[1].id).unwrap();
        assert_eq!(retried.status, "queued");
        assert_eq!(retried.retry_count, 0);
        let bad_again = wait_terminal(&inner, &jobs[1].id, 5000);
        assert_eq!(bad_again.status, "failed");

        let remaining = clear_finished_tasks(&inner);
        assert!(remaining.is_empty());
    }

    #[test]
    fn queued_cancel_and_success_only_clear_wait_for_slot() {
        let tmp = tempfile::tempdir().unwrap();
        let inner = fixture(tmp.path(), vec![]);
        // Occupy the single network slot with a fake running task so new network tasks stay queued.
        inner.tasks.entries.lock().push(TaskEntry {
            task: BackgroundTask {
                id: "busy".into(),
                task_type: TYPE_INSTALL.into(),
                lane: LANE_NETWORK.into(),
                title: "busy".into(),
                source: String::new(),
                kind: String::new(),
                status: "running".into(),
                phase: "下载仓库".into(),
                progress: Some(0.1),
                message: "busy".into(),
                error: None,
                result: None,
                data: None,
                hint: String::new(),
                retry_count: 0,
                max_retries: 0,
                created_at: now_string(),
                started_at: Some(now_string()),
                finished_at: None,
            },
            payload: TaskPayload::AgentScan,
            cancel: Arc::new(AtomicBool::new(false)),
            ready_at: Instant::now(),
        });
        let scan = start_skill_update_scan(&inner)
            .unwrap()
            .expect("queued scan");
        assert_eq!(scan.status, "queued");
        assert!(start_skill_update_scan(&inner).unwrap().is_none());

        let cancelled = cancel_task(&inner, &scan.id).unwrap();
        assert_eq!(cancelled.status, "cancelled");
        assert!(cancelled.hint.contains("技能库未被修改"));

        assert_eq!(
            cancel_task(&inner, "missing").unwrap_err().code,
            codes::NOT_FOUND
        );
        let remaining = clear_finished_tasks(&inner);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, "busy");
        assert_eq!(
            retry_task(&inner, "busy").unwrap_err().code,
            codes::INVALID_ARGUMENT
        );
        // Release the slot so the scheduler thread can exit.
        inner.tasks.entries.lock().clear();
    }

    #[test]
    fn network_failures_back_off_and_retry_before_failing() {
        let mut task = BackgroundTask {
            id: "t".into(),
            task_type: TYPE_APP_UPDATE_DOWNLOAD.into(),
            lane: LANE_NETWORK.into(),
            title: "download".into(),
            source: "SkillManager_1.3.2_x64-setup.exe".into(),
            kind: "app_update".into(),
            status: "running".into(),
            phase: "下载更新".into(),
            progress: None,
            message: String::new(),
            error: None,
            result: None,
            data: None,
            hint: String::new(),
            retry_count: 0,
            max_retries: 2,
            created_at: now_string(),
            started_at: None,
            finished_at: None,
        };
        let now = Instant::now();
        let first = apply_failure(&mut task, AppError::io("网络不可达"), now);
        assert_eq!(first, Some(Duration::from_secs(2)));
        assert_eq!(task.status, "queued");
        assert_eq!(task.retry_count, 1);
        assert!(task.message.contains("第 1/2 次"));
        let second = apply_failure(&mut task, AppError::io("网络不可达"), now);
        assert_eq!(second, Some(Duration::from_secs(4)));
        assert_eq!(task.retry_count, 2);
        let third = apply_failure(&mut task, AppError::io("网络不可达"), now);
        assert_eq!(third, None);
        assert_eq!(task.status, "failed");
        assert!(task.hint.contains("重新下载"));

        // Validation errors are never retried, even on the network lane.
        let mut other = task.clone();
        other.status = "running".into();
        other.retry_count = 0;
        other.max_retries = 2;
        assert_eq!(
            apply_failure(
                &mut other,
                AppError::invalid("仅允许下载 .exe 或 .zip 更新包"),
                now
            ),
            None
        );
        assert_eq!(other.status, "failed");

        // Local-lane failures are not retried automatically.
        let mut local = task.clone();
        local.lane = LANE_LOCAL.into();
        local.status = "running".into();
        local.retry_count = 0;
        assert_eq!(
            apply_failure(&mut local, AppError::io("local io"), now),
            None
        );
        assert_eq!(local.status, "failed");
    }

    #[test]
    fn local_scan_tasks_run_and_store_results() {
        let tmp = tempfile::tempdir().unwrap();
        let agent_dir = tmp.path().join("agents").join("claude").join("skills");
        write_skill(&agent_dir.join("existing-skill"), "existing-skill");
        let agent = crate::agents::AgentDef {
            id: "claude".into(),
            label: "Claude Code".into(),
            path: agent_dir.to_string_lossy().to_string(),
        };
        let inner = fixture(tmp.path(), vec![agent]);

        let probe = start_probe_scan(&inner).unwrap();
        assert_eq!(probe.task_type, TYPE_PROBE_SCAN);
        assert_eq!(probe.lane, LANE_LOCAL);
        let done = wait_terminal(&inner, &probe.id, 5000);
        assert_eq!(done.status, "succeeded");
        let data = done.data.expect("probe data");
        assert!(data["probes"].as_array().unwrap().len() == 1);

        let scan = start_agent_scan(&inner).unwrap();
        let done = wait_terminal(&inner, &scan.id, 5000);
        assert_eq!(done.status, "succeeded");
        assert!(done.data.expect("agent scan data")["candidates"].is_array());
    }

    fn write_versioned_skill(dir: &Path, name: &str, version: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!(
                "---\nname: {name}\ndescription: test skill\nversion: {version}\nlicense: MIT\n---\n\n# {name} {version}\n"
            ),
        )
        .unwrap();
    }

    fn scan_fixture(inner: &AppStateInner) {
        let mut core = inner.core.lock();
        let workspace = core.workspace.clone().unwrap();
        let outcome = crate::scanner::scan_packs(
            &workspace.packs_dir,
            &std::collections::HashMap::new(),
            true,
            |_| {},
        )
        .unwrap();
        crate::db::apply_scan(&mut core.db, &outcome, true).unwrap();
    }

    fn pack_update_info(slug: &str, status: &str) -> crate::models::SkillUpdateInfo {
        crate::models::SkillUpdateInfo {
            slug: slug.into(),
            status: status.into(),
            local_version: String::new(),
            remote_sha: "abcdef1234567890abcdef1234567890abcdef12".into(),
            remote_ref: "main".into(),
            checked_at: now_string(),
            message: String::new(),
            official_url: "https://github.com/owner/repo".into(),
        }
    }

    #[test]
    fn skill_rollback_task_restores_backup_and_keeps_safety_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let inner = fixture(&root, vec![]);
        let packs = {
            inner
                .core
                .lock()
                .workspace
                .as_ref()
                .unwrap()
                .packs_dir
                .clone()
        };
        write_versioned_skill(&packs.join("demo"), "demo", "3.0.0");
        scan_fixture(&inner);
        {
            let core = inner.core.lock();
            assert_eq!(
                crate::db::get_pack_version(&core.db, "demo").unwrap(),
                "3.0.0"
            );
            crate::db::save_pack_update(&core.db, &pack_update_info("demo", "up_to_date")).unwrap();
        }
        let backups = root.join("_archive").join("pack-backups");
        // Legacy backup (no sidecar): version falls back to the root SKILL.md.
        write_versioned_skill(&backups.join("demo-20260101-120000"), "demo", "2.0.0");
        // Newer backup with a sidecar recording the exact packs.version.
        write_versioned_skill(&backups.join("demo-20260102-120000"), "demo", "1.5.0");
        std::fs::write(
            backups.join("demo-20260102-120000.json"),
            r#"{"slug":"demo","version":"main@1111111","reason":"update","createdAt":"2026-01-02 12:00:00"}"#,
        )
        .unwrap();

        let listed = crate::updates::list_skill_backups(
            &{ inner.core.lock().workspace.clone().unwrap() },
            "demo",
        )
        .unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].name, "demo-20260102-120000");

        // Latest backup restored: the sidecar version wins.
        let task = start_skill_rollback(&inner, "demo", None).unwrap();
        assert_eq!(task.task_type, TYPE_SKILL_ROLLBACK);
        assert_eq!(task.lane, LANE_LOCAL);
        let done = wait_terminal(&inner, &task.id, 5000);
        assert_eq!(done.status, "succeeded");
        let data = done.data.expect("rollback data");
        assert!(data["backupPath"]
            .as_str()
            .unwrap()
            .contains("pack-backups"));
        assert!(std::fs::read_to_string(packs.join("demo").join("SKILL.md"))
            .unwrap()
            .contains("1.5.0"));
        {
            let core = inner.core.lock();
            assert_eq!(
                crate::db::get_pack_version(&core.db, "demo").unwrap(),
                "main@1111111"
            );
            let info = crate::db::get_pack_update(&core.db, "demo")
                .unwrap()
                .unwrap();
            assert_eq!(info.status, "update_available");
            assert!(info.message.contains("已回滚"));
        }
        let listed = crate::updates::list_skill_backups(
            &{ inner.core.lock().workspace.clone().unwrap() },
            "demo",
        )
        .unwrap();
        // Safety backup of the replaced 3.0.0 version + the older legacy backup remain.
        assert_eq!(listed.len(), 2);
        let safety = listed
            .iter()
            .find(|item| item.reason == "rollback")
            .unwrap();
        assert_eq!(safety.version, "3.0.0");
        assert!(listed
            .iter()
            .any(|item| item.name == "demo-20260101-120000"));

        // Explicit legacy backup: no sidecar → falls back to the restored root SKILL.md version.
        let legacy = start_skill_rollback(&inner, "demo", Some("demo-20260101-120000")).unwrap();
        let done = wait_terminal(&inner, &legacy.id, 5000);
        assert_eq!(done.status, "succeeded");
        {
            let core = inner.core.lock();
            assert_eq!(
                crate::db::get_pack_version(&core.db, "demo").unwrap(),
                "2.0.0"
            );
        }
        assert!(std::fs::read_to_string(packs.join("demo").join("SKILL.md"))
            .unwrap()
            .contains("2.0.0"));
    }

    #[test]
    fn skill_update_tasks_validate_dedupe_and_batch_enqueue() {
        let tmp = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(tmp.path()).unwrap();
        let inner = fixture(&root, vec![]);
        let packs = {
            inner
                .core
                .lock()
                .workspace
                .as_ref()
                .unwrap()
                .packs_dir
                .clone()
        };
        write_versioned_skill(&packs.join("local-only"), "local-only", "1.0.0");
        write_versioned_skill(&packs.join("github-skill"), "github-skill", "1.0.0");
        scan_fixture(&inner);
        {
            let core = inner.core.lock();
            core.db
                .execute(
                    "UPDATE packs SET owner='owner', repo_slug='repo', repo='owner/repo', url='https://github.com/owner/repo' WHERE slug='github-skill'",
                    [],
                )
                .unwrap();
            assert!(crate::db::list_updatable_slugs(&core.db)
                .unwrap()
                .is_empty());
            crate::db::save_pack_update(
                &core.db,
                &pack_update_info("github-skill", "update_available"),
            )
            .unwrap();
            assert_eq!(
                crate::db::list_updatable_slugs(&core.db).unwrap(),
                vec!["github-skill".to_string()]
            );
        }
        assert_eq!(
            start_skill_update(&inner, "missing").unwrap_err().code,
            codes::NOT_FOUND
        );
        assert_eq!(
            start_skill_update(&inner, "local-only").unwrap_err().code,
            codes::INVALID_ARGUMENT
        );

        // Occupy the network lane with a running skill_update task for `github-skill`.
        inner.tasks.entries.lock().push(TaskEntry {
            task: BackgroundTask {
                id: "busy".into(),
                task_type: TYPE_SKILL_UPDATE.into(),
                lane: LANE_NETWORK.into(),
                title: "更新技能".into(),
                source: "github-skill".into(),
                kind: "skill_update".into(),
                status: "running".into(),
                phase: "下载更新".into(),
                progress: Some(0.2),
                message: "busy".into(),
                error: None,
                result: None,
                data: None,
                hint: String::new(),
                retry_count: 0,
                max_retries: 2,
                created_at: now_string(),
                started_at: Some(now_string()),
                finished_at: None,
            },
            payload: TaskPayload::SkillUpdate {
                slug: "github-skill".into(),
            },
            cancel: Arc::new(AtomicBool::new(false)),
            ready_at: Instant::now(),
        });
        assert_eq!(
            start_skill_update(&inner, "github-skill").unwrap().id,
            "busy"
        );
        let all = start_skill_updates(&inner).unwrap();
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].id, "busy");
        assert_eq!(
            start_skill_rollback(&inner, "local-only", None)
                .unwrap_err()
                .code,
            codes::NOT_FOUND
        );
        inner.tasks.entries.lock().clear();
        {
            let core = inner.core.lock();
            core.db.execute("DELETE FROM pack_updates", []).unwrap();
        }
        assert_eq!(
            start_skill_updates(&inner).unwrap_err().code,
            codes::INVALID_ARGUMENT
        );
    }
}
