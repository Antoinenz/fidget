//! Which tray icon colour fits the taskbar or panel.

/// True when the taskbar or panel is light, so the icon should be dark.
#[cfg(windows)]
pub fn light_taskbar() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::w;
    let mut value: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    r.is_ok() && value == 1
}

/// macOS draws template icons itself, so the answer only matters for the fallback.
#[cfg(target_os = "macos")]
pub fn light_taskbar() -> bool {
    true
}

/// Most Linux panels are dark. There is no portable way to ask.
#[cfg(all(unix, not(target_os = "macos")))]
pub fn light_taskbar() -> bool {
    false
}
