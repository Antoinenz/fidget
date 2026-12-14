//! Start at login, through the auto-launch crate: a LaunchAgent on macOS,
//! the Run registry key on Windows and an XDG autostart file on Linux.

use auto_launch::{AutoLaunch, AutoLaunchBuilder};

fn launcher() -> Result<AutoLaunch, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut b = AutoLaunchBuilder::new();
    b.set_app_name("Fidget")
        .set_app_path(&exe.to_string_lossy())
        .set_args(&["--login"]);
    #[cfg(target_os = "macos")]
    b.set_macos_launch_mode(auto_launch::MacOSLaunchMode::LaunchAgent);
    b.build().map_err(|e| e.to_string())
}

/// Turns start at login on or off. Does nothing when it already matches.
pub fn set(enabled: bool) {
    let result = launcher().and_then(|l| {
        let now = l.is_enabled().unwrap_or(false);
        match (now, enabled) {
            (false, true) => l.enable().map_err(|e| e.to_string()),
            (true, false) => l.disable().map_err(|e| e.to_string()),
            _ => Ok(()),
        }
    });
    if let Err(e) = result {
        log::warn!("start at login: {e}");
    }
}
