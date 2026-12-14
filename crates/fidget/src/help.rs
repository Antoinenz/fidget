//! Where Help goes: the help page, the issue tracker, the log and the repo.

use crate::paths;

const REPO: &str = "https://github.com/Antoinenz/fidget";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpLink {
    Guide,
    Report,
    Log,
    Website,
}

pub fn open(link: HelpLink) {
    match link {
        HelpLink::Guide => crate::open_url(&format!("{REPO}/blob/main/docs/help.md")),
        HelpLink::Report => crate::open_url(&format!("{REPO}/issues/new")),
        HelpLink::Website => crate::open_url(REPO),
        HelpLink::Log => show_log(),
    }
}

/// Shows the log file in the file manager, or its folder where that isn't possible.
fn show_log() {
    let log = paths::log_path("fidget");
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(&log)
            .spawn();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", log.display()))
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    if let Some(dir) = log.parent() {
        crate::open_url(&dir.to_string_lossy());
    }
}
