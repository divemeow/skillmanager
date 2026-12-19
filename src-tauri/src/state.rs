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
use crate::paths::{simplify_path, validate_workspace, Workspace};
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
    pub app_start: Instant,
    pub app_data_dir: PathBuf,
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

impl CoreState {
    pub fn initialize(app_data_dir: &Path, exe_dir: Option<&Path>) -> AppResult<CoreState> {
        std::fs::create_dir_all(app_data_dir)?;
        let db_path = app_data_dir.join("skillmanager.db");
        let mut db = db::open_database(&db_path)?;

        let (workspace, source, error) = resolve_workspace(&db, exe_dir);
        let mut agents = load_agents(app_data_dir);
        if agents.is_empty() {
            agents = crate::agents::default_agents();
        }

        if let Some(ws) = &workspace {
            db::meta_set(&db, "workspace", &simplify_path(&ws.root))?;
            if db::is_empty(&db)? {
                if let Some(imported) = import_legacy(&mut db, &ws.root) {
                    eprintln!("[skillmanager] 已从旧版元数据只读导入 {imported} 个包");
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

    pub fn build_bootstrap(&self, version: &str) -> AppResult<Bootstrap> {
        let agents = db::agent_infos(&self.db, &self.agents)?;
        let default_agent = self.agents.first().map(|a| a.id.as_str()).unwrap_or("");
        let stats = db::stats(&self.db, default_agent)?;
        let categories = db::category_counts(&self.db)?;
        Ok(Bootstrap {
            version: version.to_string(),
            workspace: self.workspace_state(),
            agents,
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
