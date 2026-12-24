//! Windows per-user autostart (HKCU Run key). No extra plugin dependency: the app
//! registers `"<exe>" --hidden` so an autostart launch starts with only the tray icon.

use std::path::Path;

use crate::error::{AppError, AppResult};

pub const AUTOSTART_VALUE_NAME: &str = "SkillManager";
pub const HIDDEN_ARG: &str = "--hidden";

pub fn launch_hidden_requested() -> bool {
    std::env::args().any(|arg| arg.eq_ignore_ascii_case(HIDDEN_ARG))
}

pub fn autostart_command(exe: &Path) -> String {
    format!("\"{}\" {HIDDEN_ARG}", exe.display())
}

#[cfg(windows)]
const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> AppResult<()> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER,
        KEY_SET_VALUE, REG_SZ,
    };
    let exe = std::env::current_exe()
        .map_err(|e| AppError::io(format!("无法确定当前可执行文件：{e}")))?;
    let key_path = wide(RUN_KEY);
    let value_name = wide(AUTOSTART_VALUE_NAME);
    let mut key: HKEY = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            key_path.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut key,
        ) != 0
        {
            return Err(AppError::io("无法打开开机自启注册表项"));
        }
        let result = if enabled {
            let data = wide(&autostart_command(&exe));
            RegSetValueExW(
                key,
                value_name.as_ptr(),
                0,
                REG_SZ,
                data.as_ptr().cast::<u8>(),
                (data.len() * 2) as u32,
            )
        } else {
            RegDeleteValueW(key, value_name.as_ptr())
        };
        RegCloseKey(key);
        // 2 = ERROR_FILE_NOT_FOUND: deleting a value that was never written is a success.
        if result != 0 && !(!enabled && result == 2) {
            return Err(AppError::io(format!(
                "写入开机自启设置失败（错误码 {result}）"
            )));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> AppResult<()> {
    Err(AppError::invalid("当前系统不支持开机自启设置"))
}

#[cfg(windows)]
pub fn is_autostart_enabled() -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    };
    let key_path = wide(RUN_KEY);
    let value_name = wide(AUTOSTART_VALUE_NAME);
    let mut key: HKEY = std::ptr::null_mut();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, key_path.as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return false;
        }
        let mut value_type: u32 = 0;
        let result = RegQueryValueExW(
            key,
            value_name.as_ptr(),
            std::ptr::null(),
            &mut value_type,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        RegCloseKey(key);
        result == 0
    }
}

#[cfg(not(windows))]
pub fn is_autostart_enabled() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_command_quotes_exe_and_passes_hidden_flag() {
        let command = autostart_command(Path::new(
            "C:\\Program Files\\SkillManager\\skillmanager.exe",
        ));
        assert_eq!(
            command,
            "\"C:\\Program Files\\SkillManager\\skillmanager.exe\" --hidden"
        );
        assert!(command.ends_with(" --hidden"));
    }
}
