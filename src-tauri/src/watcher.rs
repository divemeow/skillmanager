use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use notify::{RecursiveMode, Watcher};
use tauri::AppHandle;

use crate::error::{AppError, AppResult};
use crate::state::{start_scan, AppStateInner, ScanMode};

/// Watches `vault/_packs` recursively and triggers a debounced incremental scan.
/// The watcher handle is stored in AppStateInner so it stays alive for the app lifetime.
pub fn start_watcher(
    app: AppHandle,
    inner: Arc<AppStateInner>,
    packs_dir: PathBuf,
) -> AppResult<()> {
    let (tx, rx) = mpsc::channel();
    let mut watcher = notify::recommended_watcher(move |result| {
        let _ = tx.send(result);
    })
    .map_err(|e| AppError::io(format!("无法创建文件监听器：{e}")))?;
    watcher
        .watch(&packs_dir, RecursiveMode::Recursive)
        .map_err(|e| AppError::io(format!("无法监听目录 {}：{e}", packs_dir.display())))?;

    *inner.watcher.lock() = Some(watcher);

    std::thread::Builder::new()
        .name("skillmanager-watcher".to_string())
        .spawn(move || {
            while rx.recv().is_ok() {
                while rx.recv_timeout(Duration::from_millis(500)).is_ok() {}
                let _ = start_scan(app.clone(), inner.clone(), ScanMode::Incremental);
            }
        })
        .map_err(|e| AppError::io(format!("无法启动监听线程：{e}")))?;
    Ok(())
}

pub fn stop_watcher(inner: &AppStateInner) {
    *inner.watcher.lock() = None;
}
