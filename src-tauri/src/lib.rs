pub mod agents;
pub mod audit;
pub mod classify;
pub mod commands;
pub mod db;
pub mod deps;
pub mod error;
pub mod frontmatter;
pub mod install;
pub mod install_jobs;
pub mod legacy;
pub mod models;
pub mod mounts;
pub mod paths;
pub mod probe;
pub mod runtime_deps;
pub mod scanner;
pub mod sources;
pub mod state;
pub mod updates;
pub mod watcher;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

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
            let exe_dir = std::env::current_exe()
                .ok()
                .and_then(|path| path.parent().map(PathBuf::from));
            let env_override = std::env::var("SKILLMANAGER_DATA_DIR")
                .ok()
                .filter(|value| !value.trim().is_empty());
            let data_dir = state::resolve_data_dir(exe_dir.as_deref());
            std::fs::create_dir_all(&data_dir)?;
            let migration_disabled = std::env::var("SKILLMANAGER_DISABLE_LEGACY_MIGRATION")
                .map(|value| value == "1")
                .unwrap_or(false);
            if env_override.is_none() && !migration_disabled {
                match state::migrate_legacy_appdata(&data_dir, &state::legacy_appdata_candidates())
                {
                    Ok(Some(message)) => eprintln!("[skillmanager] {message}"),
                    Ok(None) => {}
                    Err(err) => {
                        eprintln!("[skillmanager] 迁移旧 AppData 数据失败（未删除旧数据）：{err}")
                    }
                }
            }
            let core = CoreState::initialize(&data_dir, exe_dir.as_deref())?;
            let workspace = core.workspace.clone();
            let packs_dir = workspace.as_ref().map(|ws| ws.packs_dir.clone());

            let webview_dir = data_dir.join("webview");
            std::fs::create_dir_all(&webview_dir)?;
            let window =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("SkillManager")
                    .inner_size(1360.0, 860.0)
                    .min_inner_size(1080.0, 680.0)
                    .center()
                    .resizable(true)
                    .decorations(false)
                    .shadow(true)
                    .data_directory(webview_dir)
                    .build()?;
            let _ = window.show();

            let inner = Arc::new(AppStateInner {
                core: Mutex::new(core),
                scan_lock: AtomicBool::new(false),
                skill_scan_lock: AtomicBool::new(false),
                install_jobs: Arc::new(crate::install_jobs::InstallJobStore::new()),
                app_start,
                data_dir,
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
            commands::update_skill_profile,
            commands::reclassify_all,
            commands::update_prefs,
            commands::install_skill,
            commands::install_skills_batch,
            commands::start_install_jobs,
            commands::list_install_jobs,
            commands::cancel_install_job,
            commands::clear_finished_install_jobs,
            commands::probe_source_metadata,
            commands::import_skill_metadata,
            commands::read_metadata_file,
            commands::probe_agents,
            commands::get_probed_skill_document,
            commands::check_skill_update,
            commands::update_skill,
            commands::scan_skill_updates,
            commands::get_app_update_latest,
            commands::check_app_update,
            commands::maybe_auto_update,
            commands::download_app_update,
            commands::install_app_update,
            commands::open_external,
            commands::report_ui_ready,
        ])
        .run(tauri::generate_context!())
        .expect("error while running SkillManager");
}
