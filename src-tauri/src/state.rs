use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use rusqlite::Connection;
use tauri::{AppHandle, Emitter};

use crate::agents::{load_agents, AgentDef};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::legacy::import_legacy;
use crate::models::{
    Bootstrap, ScanCompleteEvent, ScanErrorEvent, ScanProgressEvent, ScanStartedEvent, ScanStatus,
    StartupReport, WorkspaceState,
};
use crate::mounts::reconcile_mounts;
use crate::paths::{is_under, same_path, simplify_path, validate_workspace, Workspace};
use crate::scanner::{list_disk_packs, scan_packs, ScanOutcome};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanMode {
    Full,
    Incremental,
}

impl ScanMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ScanMode::Full => "full",
            ScanMode::Incremental => "incremental",
        }
    }
}

pub struct CoreState {
    pub db: Connection,
    pub workspace: Option<Workspace>,
    pub workspace_source: Option<String>,
    pub workspace_error: Option<String>,
    pub agents: Vec<AgentDef>,
    pub scan: ScanStatus,
}

pub struct AppStateInner {
    pub core: Mutex<CoreState>,
    pub scan_lock: AtomicBool,
    pub tasks: Arc<crate::tasks::TaskStore>,
    /// Tauri app handle for emitting background task events (None in unit tests).
    pub app: Option<tauri::AppHandle>,
    /// True when launched by Windows autostart with `--hidden` (tray only, no window).
    pub launch_hidden: bool,
    pub app_start: Instant,
    pub data_dir: PathBuf,
    pub trace_file: Option<PathBuf>,
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
}

#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<AppStateInner>,
}

impl AppState {
    pub fn new(inner: Arc<AppStateInner>) -> Self {
        Self { inner }
    }
}

/// Resolves the application data directory: `SKILLMANAGER_DATA_DIR` override for tests,
/// otherwise `<exe_dir>/data` so every generated artifact stays beside the installation.
pub fn resolve_data_dir(exe_dir: Option<&Path>) -> PathBuf {
    if let Ok(value) = std::env::var("SKILLMANAGER_DATA_DIR") {
        if !value.trim().is_empty() {
            return PathBuf::from(value);
        }
    }
    match exe_dir {
        Some(dir) => dir.join("data"),
        None => std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join("data"),
    }
}

pub fn legacy_appdata_candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for dir in [dirs::config_dir(), dirs::data_dir()].into_iter().flatten() {
        let candidate = dir.join("io.skillmanager.desktop");
        if !out.iter().any(|existing| same_path(existing, &candidate)) {
            out.push(candidate);
        }
    }
    out
}

fn copy_file_overwrite(src: &Path, dest: &Path) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if dest.exists() {
        let _ = std::fs::remove_file(dest);
    }
    std::fs::copy(src, dest)?;
    Ok(())
}

fn copy_dir_best_effort(src: &Path, dest: &Path) {
    let Ok(entries) = std::fs::read_dir(src) else {
        return;
    };
    let _ = std::fs::create_dir_all(dest);
    for entry in entries.flatten() {
        let from = entry.path();
        let to = dest.join(entry.file_name());
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            copy_dir_best_effort(&from, &to);
        } else if file_type.is_file() {
            let _ = copy_file_overwrite(&from, &to);
        }
    }
}

/// One-time migration from the V1.0 AppData location into `<data_dir>`.
/// Copies the old directory to `<data_dir>/legacy-appdata` and the SQLite files to
/// `<data_dir>`, then removes the old directory. Never deletes before the copy succeeds.
pub fn migrate_legacy_appdata(
    data_dir: &Path,
    candidates: &[PathBuf],
) -> Result<Option<String>, String> {
    if data_dir.join("skillmanager.db").exists() {
        return Ok(None);
    }
    for candidate in candidates {
        if same_path(data_dir, candidate) || !candidate.join("skillmanager.db").is_file() {
            continue;
        }
        if is_under(data_dir, candidate) {
            continue;
        }
        let backup_dir = data_dir.join("legacy-appdata");
        if backup_dir.exists() {
            let _ = std::fs::remove_dir_all(&backup_dir);
        }
        copy_dir_best_effort(candidate, &backup_dir);
        for name in [
            "skillmanager.db",
            "skillmanager.db-wal",
            "skillmanager.db-shm",
        ] {
            let src = candidate.join(name);
            if src.is_file() {
                copy_file_overwrite(&src, &data_dir.join(name))
                    .map_err(|e| format!("复制 {} 失败：{e}", src.display()))?;
            }
        }
        if !data_dir.join("skillmanager.db").is_file() {
            return Err("旧数据库复制后未在数据目录中找到，已保留旧目录".to_string());
        }
        let removed = std::fs::remove_dir_all(candidate).is_ok();
        let from = simplify_path(candidate);
        return Ok(Some(if removed {
            format!("已把旧数据从 {from} 迁移到 {}", simplify_path(data_dir))
        } else {
            format!(
                "已把旧数据从 {from} 复制到 {}（旧目录未能完全删除，可稍后手动清理）",
                simplify_path(data_dir)
            )
        }));
    }
    Ok(None)
}

impl CoreState {
    pub fn initialize(data_dir: &Path, exe_dir: Option<&Path>) -> AppResult<CoreState> {
        std::fs::create_dir_all(data_dir)?;
        let db_path = data_dir.join("skillmanager.db");
        let mut db = db::open_database(&db_path)?;

        let (workspace, source, error) = resolve_workspace(&db, exe_dir);
        let mut agents = load_agents(data_dir);
        if agents.is_empty() {
            agents = crate::agents::default_agents();
        }

        if let Some(ws) = &workspace {
            db::meta_set(&db, "workspace", &simplify_path(&ws.root))?;
            if db::is_empty(&db)? {
                if let Some(imported) = import_legacy(&mut db, &ws.root) {
                    eprintln!("[skillmanager] 已从旧版元数据只读导入 {imported} 个技能");
                    db::rebuild_fts_all(&db)?;
                }
            }
            if let Err(err) = reconcile_mounts(&mut db, &agents, &ws.packs_dir) {
                eprintln!("[skillmanager] 挂载状态校准失败：{err}");
            }
        }

        let last_scan_at = db::meta_get(&db, "last_scan_at").unwrap_or(None);
        let scan = ScanStatus {
            last_scan_at,
            ..Default::default()
        };
        Ok(CoreState {
            db,
            workspace,
            workspace_source: source,
            workspace_error: error,
            agents,
            scan,
        })
    }

    pub fn workspace_state(&self) -> WorkspaceState {
        match &self.workspace {
            Some(ws) => WorkspaceState {
                configured: true,
                root: Some(simplify_path(&ws.root)),
                packs_dir: Some(simplify_path(&ws.packs_dir)),
                source: self.workspace_source.clone(),
                error: self.workspace_error.clone(),
            },
            None => WorkspaceState {
                configured: false,
                root: None,
                packs_dir: None,
                source: self.workspace_source.clone(),
                error: self.workspace_error.clone(),
            },
        }
    }

    pub fn build_bootstrap(&self, version: &str, data_dir: &Path) -> AppResult<Bootstrap> {
        let agents = db::agent_infos(&self.db, &self.agents)?;
        let prefs = db::load_prefs(&self.db, &self.agents)?;
        let stats = db::stats(&self.db, &prefs.selected_agents)?;
        let categories = db::category_counts(&self.db)?;
        Ok(Bootstrap {
            version: version.to_string(),
            workspace: self.workspace_state(),
            data_dir: simplify_path(data_dir),
            agents,
            prefs,
            stats,
            categories,
            scan: self.scan.clone(),
        })
    }
}

fn try_workspace(path: &Path) -> Option<Workspace> {
    validate_workspace(&path.to_string_lossy()).ok()
}

fn resolve_workspace(
    db: &Connection,
    exe_dir: Option<&Path>,
) -> (Option<Workspace>, Option<String>, Option<String>) {
    if let Ok(env_value) = std::env::var("SKILLMANAGER_HOME") {
        if !env_value.trim().is_empty() {
            return match validate_workspace(&env_value) {
                Ok(ws) => (Some(ws), Some("env".to_string()), None),
                Err(err) => (
                    None,
                    Some("env".to_string()),
                    Some(format!("SKILLMANAGER_HOME 无效：{}", err.message)),
                ),
            };
        }
    }
    if let Ok(Some(saved)) = db::meta_get(db, "workspace") {
        if !saved.trim().is_empty() {
            return match validate_workspace(&saved) {
                Ok(ws) => (Some(ws), Some("saved".to_string()), None),
                Err(err) => (
                    None,
                    Some("saved".to_string()),
                    Some(format!("上次使用的 workspace 已不可用：{}", err.message)),
                ),
            };
        }
    }
    if let Some(dir) = exe_dir {
        let candidate = dir.join("vault").join("_packs");
        if candidate.is_dir() {
            if let Some(ws) = try_workspace(dir) {
                return (Some(ws), Some("portable".to_string()), None);
            }
        }
    }
    if let Some(home) = dirs::home_dir() {
        let candidate = home.join("SkillManager");
        if candidate.join("vault").join("_packs").is_dir() {
            if let Some(ws) = try_workspace(&candidate) {
                return (Some(ws), Some("home".to_string()), None);
            }
        }
    }
    (None, None, None)
}

pub fn start_scan(app: AppHandle, inner: Arc<AppStateInner>, mode: ScanMode) -> AppResult<bool> {
    if inner
        .scan_lock
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Ok(false);
    }

    let (packs_dir, total_packs) = {
        let mut core = inner.core.lock();
        let Some(ws) = core.workspace.clone() else {
            drop(core);
            inner.scan_lock.store(false, Ordering::SeqCst);
            return Err(AppError::workspace("尚未配置技能库 workspace"));
        };
        let total = list_disk_packs(&ws.packs_dir).map(|v| v.len()).unwrap_or(0);
        core.scan = ScanStatus {
            state: "scanning".to_string(),
            mode: Some(mode.as_str().to_string()),
            done: 0,
            total,
            current: None,
            updated_packs: Some(0),
            last_scan_at: core.scan.last_scan_at.clone(),
            message: None,
            duration_ms: None,
        };
        (ws.packs_dir, total)
    };

    let _ = app.emit(
        "scan:started",
        ScanStartedEvent {
            mode: mode.as_str().to_string(),
            total_packs,
        },
    );

    let _scan_handle = tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let fingerprints = {
            let core = inner.core.lock();
            if core.workspace.is_some() {
                db::get_fingerprints(&core.db).unwrap_or_default()
            } else {
                Default::default()
            }
        };
        let progress_inner = inner.clone();
        let progress_app = app.clone();
        let outcome = scan_packs(
            &packs_dir,
            &fingerprints,
            mode == ScanMode::Full,
            move |p| {
                {
                    let mut core = progress_inner.core.lock();
                    if core.scan.state == "scanning" {
                        core.scan.done = p.done;
                        core.scan.total = p.total;
                        core.scan.current = Some(p.current.clone());
                        core.scan.updated_packs = Some(p.updated_packs);
                    }
                }
                let _ = progress_app.emit(
                    "scan:progress",
                    ScanProgressEvent {
                        mode: mode.as_str().to_string(),
                        done: p.done,
                        total: p.total,
                        current: p.current,
                        updated_packs: p.updated_packs,
                    },
                );
            },
        );

        match outcome {
            Ok(outcome) => {
                let duration_ms = started.elapsed().as_millis() as u64;
                let result = finalize_scan(&inner, &outcome, mode, duration_ms);
                match result {
                    Ok(event) => {
                        let _ = app.emit("scan:complete", event);
                    }
                    Err(err) => {
                        {
                            let mut core = inner.core.lock();
                            core.scan.state = "error".to_string();
                            core.scan.message = Some(err.message.clone());
                        }
                        let _ = app.emit(
                            "scan:error",
                            ScanErrorEvent {
                                message: err.message,
                            },
                        );
                    }
                }
            }
            Err(err) => {
                {
                    let mut core = inner.core.lock();
                    core.scan.state = "error".to_string();
                    core.scan.message = Some(err.message.clone());
                }
                let _ = app.emit(
                    "scan:error",
                    ScanErrorEvent {
                        message: err.message,
                    },
                );
            }
        }
        inner.scan_lock.store(false, Ordering::SeqCst);
    });

    Ok(true)
}

fn finalize_scan(
    inner: &Arc<AppStateInner>,
    outcome: &ScanOutcome,
    mode: ScanMode,
    duration_ms: u64,
) -> AppResult<ScanCompleteEvent> {
    let mut core = inner.core.lock();
    let Some(ws) = core.workspace.clone() else {
        return Err(AppError::workspace("扫描完成时 workspace 已失效"));
    };
    let (total_skills, warnings) = {
        let CoreState { db, agents, .. } = &mut *core;
        let total = db::apply_scan(db, outcome, mode == ScanMode::Full)?;
        let mut warnings = outcome.warnings.clone();
        match reconcile_mounts(db, agents, &ws.packs_dir) {
            Ok(mut more) => warnings.append(&mut more),
            Err(err) => warnings.push(format!("挂载状态同步失败：{}", err.message)),
        }
        (total, warnings)
    };
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    core.scan = ScanStatus {
        state: "done".to_string(),
        mode: Some(mode.as_str().to_string()),
        done: outcome.total_packs,
        total: outcome.total_packs,
        current: None,
        updated_packs: Some(outcome.updated_packs),
        last_scan_at: Some(now),
        message: if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("；"))
        },
        duration_ms: Some(duration_ms),
    };
    Ok(ScanCompleteEvent {
        mode: mode.as_str().to_string(),
        total_packs: outcome.total_packs,
        updated_packs: outcome.updated_packs,
        total_skills,
        duration_ms,
    })
}

pub fn report_ui_ready(
    inner: &AppStateInner,
    bootstrap_ms: f64,
    first_frame_ms: f64,
) -> StartupReport {
    let ready_ms = inner.app_start.elapsed().as_secs_f64() * 1000.0;
    if let Some(path) = &inner.trace_file {
        let line = serde_json::json!({
            "event": "ui_ready",
            "ready_ms": ready_ms,
            "bootstrap_ms": bootstrap_ms,
            "first_frame_ms": first_frame_ms,
            "pid": std::process::id(),
            "timestamp": chrono::Local::now().to_rfc3339(),
        });
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            use std::io::Write;
            let _ = writeln!(file, "{line}");
        }
    }
    StartupReport { ready_ms }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_appdata_is_copied_backed_up_and_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let legacy = tmp.path().join("appdata").join("io.skillmanager.desktop");
        std::fs::create_dir_all(legacy.join("webview")).unwrap();
        std::fs::write(legacy.join("skillmanager.db"), b"legacy-db").unwrap();
        std::fs::write(legacy.join("skillmanager.db-wal"), b"wal").unwrap();
        std::fs::write(legacy.join("webview").join("cache.bin"), b"cache").unwrap();
        let data_dir = tmp.path().join("install").join("data");
        std::fs::create_dir_all(&data_dir).unwrap();

        let message = migrate_legacy_appdata(&data_dir, std::slice::from_ref(&legacy))
            .unwrap()
            .expect("migration should run");
        assert!(message.contains("迁移"));
        assert_eq!(
            std::fs::read(data_dir.join("skillmanager.db")).unwrap(),
            b"legacy-db"
        );
        assert_eq!(
            std::fs::read(data_dir.join("skillmanager.db-wal")).unwrap(),
            b"wal"
        );
        assert!(data_dir
            .join("legacy-appdata")
            .join("skillmanager.db")
            .is_file());
        assert!(data_dir
            .join("legacy-appdata")
            .join("webview")
            .join("cache.bin")
            .is_file());
        assert!(!legacy.exists());

        // Second run is a no-op because the target DB now exists.
        assert!(migrate_legacy_appdata(&data_dir, &[legacy])
            .unwrap()
            .is_none());
    }

    #[test]
    fn migration_skips_when_target_db_exists_or_no_legacy() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(data_dir.join("skillmanager.db"), b"new").unwrap();
        let legacy = tmp.path().join("legacy");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::write(legacy.join("skillmanager.db"), b"old").unwrap();
        assert!(
            migrate_legacy_appdata(&data_dir, std::slice::from_ref(&legacy))
                .unwrap()
                .is_none()
        );
        assert!(legacy.is_dir());

        let empty_dir = tmp.path().join("empty");
        std::fs::create_dir_all(&empty_dir).unwrap();
        assert!(
            migrate_legacy_appdata(&empty_dir, &[tmp.path().join("missing")])
                .unwrap()
                .is_none()
        );
        // Data dir equal to the candidate must never be "migrated" onto itself.
        assert!(
            migrate_legacy_appdata(&legacy, std::slice::from_ref(&legacy))
                .unwrap()
                .is_none()
        );
        assert!(legacy.join("skillmanager.db").is_file());
    }
}
