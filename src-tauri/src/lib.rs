pub mod agents;
pub mod audit;
pub mod autostart;
pub mod classify;
pub mod commands;
pub mod db;
pub mod deps;
pub mod error;
pub mod frontmatter;
pub mod install;
pub mod legacy;
pub mod models;
pub mod mounts;
pub mod paths;
pub mod probe;
pub mod runtime_deps;
pub mod scanner;
pub mod sources;
pub mod state;
pub mod tasks;
pub mod tray;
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
            let keep_tray = crate::db::load_prefs(&core.db, &core.agents)
                .map(|prefs| prefs.keep_tray)
                .unwrap_or(false);
            // Autostart launches with `--hidden`: only the tray icon appears, no window.
            let launch_hidden = crate::autostart::launch_hidden_requested();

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
                    .visible(!launch_hidden)
                    .data_directory(webview_dir)
                    .build()?;
            if !launch_hidden {
                let _ = window.show();
            }

            let inner = Arc::new(AppStateInner {
                core: Mutex::new(core),
                scan_lock: AtomicBool::new(false),
                tasks: Arc::new(crate::tasks::TaskStore::new()),
                app: Some(app.handle().clone()),
                launch_hidden,
                app_start,
                data_dir,
                trace_file: builder_trace,
                watcher: Mutex::new(None),
            });

            // "关闭后保留系统托盘图标": when enabled, closing the main window hides it to tray.
            let close_window = window.clone();
            let close_inner = inner.clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    let keep = {
                        let core = close_inner.core.lock();
                        crate::db::load_prefs(&core.db, &core.agents)
                            .map(|prefs| prefs.keep_tray)
                            .unwrap_or(false)
                    };
                    if keep {
                        api.prevent_close();
                        let _ = close_window.hide();
                    }
                }
            });

            app.manage(AppState::new(inner.clone()));

            if keep_tray || launch_hidden {
                if let Err(err) = crate::tray::sync_tray(app.handle(), true) {
                    eprintln!("[skillmanager] 创建系统托盘图标失败：{err}");
                }
            }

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
            commands::list_tasks,
            commands::cancel_task,
            commands::clear_finished_tasks,
            commands::retry_task,
            commands::start_agent_scan,
            commands::start_probe_scan,
            commands::start_app_update_download,
            commands::add_agent_target,
            commands::add_category,
            commands::rename_category,
            commands::delete_category,
            commands::update_skill_summary,
            commands::import_skill_summaries,
            commands::probe_source_metadata,
            commands::import_skill_metadata,
            commands::read_metadata_file,
            commands::probe_agents,
            commands::get_probed_skill_document,
            commands::check_skill_update,
            commands::start_skill_update,
            commands::start_skill_updates,
            commands::start_skill_rollback,
            commands::list_skill_backups,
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
