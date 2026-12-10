use std::path::PathBuf;

use crate::{AppError, AppResult};

/// Env var that overrides the data directory (tests, portable setups).
pub const DATA_ENV: &str = "RAM_NEXT_DATA";

/// Portable data directory: `$RAM_NEXT_DATA`, else `<exe_dir>/data`.
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os(DATA_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let exe = std::env::current_exe().expect("current_exe is always available on Windows");
    exe.parent().map_or_else(|| PathBuf::from("data"), |p| p.join("data"))
}

pub fn settings_path() -> PathBuf {
    data_dir().join("settings.toml")
}

pub fn store_path() -> PathBuf {
    data_dir().join("accounts.dat")
}

/// Per-window WebView2 profiles (login, browser); each is deleted when its window closes.
pub fn webview_dir() -> PathBuf {
    data_dir().join("webview")
}

pub fn headshot_dir() -> PathBuf {
    data_dir().join("cache").join("headshots")
}

pub fn recent_path() -> PathBuf {
    data_dir().join("recent.json")
}

pub fn favorites_path() -> PathBuf {
    data_dir().join("favorites.json")
}

/// The Web API password, DPAPI-encrypted (`webapi::password`).
pub fn webapi_password_path() -> PathBuf {
    data_dir().join("webapi.key")
}

/// Account Control list (upstream `AccountControlData.json` format).
pub fn account_control_path() -> PathBuf {
    data_dir().join("account_control.json")
}

/// `[account_control] save_output`: one text file of script output per account.
pub fn nexus_logs_dir() -> PathBuf {
    data_dir().join("nexus-logs")
}

/// `%LOCALAPPDATA%`, where Roblox and the bootstrappers install and log.
pub fn local_app_data() -> AppResult<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| AppError::new("io", "LOCALAPPDATA is not set"))
}
