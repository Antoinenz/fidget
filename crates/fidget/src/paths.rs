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

/// Set on the copy an update starts, so it waits for the old one to quit
/// instead of handing over to it.
pub const AFTER_UPDATE: &str = "FIDGET_AFTER_UPDATE";

/// Takes the lock that only the running app holds, for as long as the
/// returned file is open. `None` if another copy has it.
pub fn lock_app() -> std::io::Result<Option<std::fs::File>> {
    let dir = config_dir();
    std::fs::create_dir_all(&dir)?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("fidget.lock"))?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// Tries for the lock until `limit` runs out.
pub fn wait_for_lock(limit: std::time::Duration) -> Option<std::fs::File> {
    let until = std::time::Instant::now() + limit;
    while std::time::Instant::now() < until {
        if let Ok(Some(lock)) = lock_app() {
            return Some(lock);
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    None
}

/// Left by an update started from the settings window, so the new copy
/// opens settings again once it is running.
pub fn reopen_settings_path() -> PathBuf {
    config_dir().join("open-settings-after-update")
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
