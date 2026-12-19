pub mod agents;
pub mod audit;
pub mod commands;
pub mod db;
pub mod deps;
pub mod error;
pub mod frontmatter;
pub mod legacy;
pub mod models;
pub mod mounts;
pub mod paths;
pub mod scanner;
pub mod state;
pub mod watcher;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use tauri::Manager;

use crate::state::{start_scan, AppState, AppStateInner, CoreState, ScanMode};

pub fn run() {
    let app_start = Instant::now();
    let trace_file = std::env::var_os("SKILLMANAGER_TRACE_FILE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let builder_trace = trace_file.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let app_data_dir = match std::env::var("SKILLMANAGER_DATA_DIR") {
                Ok(value) if !value.trim().is_empty() => PathBuf::from(value),
                _ => app.path().app_data_dir()?,
            };
            std::fs::create_dir_all(&app_data_dir)?;
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(PathBuf::from));
            let core = CoreState::initialize(&app_data_dir, exe_dir.as_deref())?;
            let workspace = core.workspace.clone();
            let packs_dir = workspace.as_ref().map(|ws| ws.packs_dir.clone());

            let inner = Arc::new(AppStateInner {
                core: Mutex::new(core),
                scan_lock: AtomicBool::new(false),
                app_start,
                app_data_dir,
                trace_file: builder_trace,
                watcher: Mutex::new(None),
            });
            app.manage(AppState::new(inner.clone()));

            if let Some(packs_dir) = packs_dir {
                if let Err(err) =
                    watcher::start_watcher(app.handle().clone(), inner.clone(), packs_dir)
                {
                    eprintln!("[skillmanager] 文件监听启动失败：{err}");
                }
                let _ = start_scan(app.handle().clone(), inner, ScanMode::Incremental);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::list_packs,
            commands::list_skills,
            commands::get_pack_detail,
            commands::get_skill_document,
            commands::set_pack_enabled,
            commands::batch_set_enabled,
            commands::clear_agent,
            commands::rescan_vault,
            commands::set_workspace,
            commands::update_summary,
            commands::open_external,
            commands::report_ui_ready,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SkillManager");
}
