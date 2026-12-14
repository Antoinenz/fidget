//! Where Fidget keeps its files.

use std::path::PathBuf;

/// `~/Library/Application Support/Fidget`, `%APPDATA%\Fidget`, `~/.config/fidget`.
pub fn config_dir() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(std::env::temp_dir);
    if cfg!(target_os = "linux") {
        base.join("fidget")
    } else {
        base.join("Fidget")
    }
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.toml")
}

/// The log file for one process: "fidget" for the app, "settings" for the window.
pub fn log_path(name: &str) -> PathBuf {
    config_dir().join(format!("{name}.log"))
}

/// The local socket the running app listens on; one per user.
pub fn socket_name() -> String {
    let user = std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "user".into());
    let user: String = user.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    format!("fidget-{user}.sock")
}
