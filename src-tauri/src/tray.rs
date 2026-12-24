//! System tray (V1.3.2 §17): optional tray icon kept alive after the main window closes.
//! Left click shows the main window; the right-click menu can show or quit the app.

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager};

use crate::error::{AppError, AppResult};

pub const TRAY_ID: &str = "skillmanager-tray";
const MENU_SHOW: &str = "tray-show";
const MENU_QUIT: &str = "tray-quit";

pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Creates or removes the tray icon so its presence matches the desired visibility.
/// `visible` is true when the user enabled “关闭后保留系统托盘图标” or the app was
/// launched hidden by autostart.
pub fn sync_tray(app: &AppHandle, visible: bool) -> AppResult<()> {
    if !visible {
        if app.tray_by_id(TRAY_ID).is_some() {
            app.remove_tray_by_id(TRAY_ID);
        }
        return Ok(());
    }
    if app.tray_by_id(TRAY_ID).is_some() {
        return Ok(());
    }
    let show_item = MenuItem::with_id(app, MENU_SHOW, "显示主界面", true, None::<&str>)
        .map_err(|e| AppError::internal(format!("创建托盘菜单失败：{e}")))?;
    let quit_item = MenuItem::with_id(app, MENU_QUIT, "退出 SkillManager", true, None::<&str>)
        .map_err(|e| AppError::internal(format!("创建托盘菜单失败：{e}")))?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])
        .map_err(|e| AppError::internal(format!("创建托盘菜单失败：{e}")))?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("SkillManager")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            MENU_SHOW => show_main_window(app),
            MENU_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    builder
        .build(app)
        .map_err(|e| AppError::internal(format!("创建系统托盘图标失败：{e}")))?;
    Ok(())
}
