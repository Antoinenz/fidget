//! A plain system notification, sent without blocking the caller.

use std::process::Command;

pub fn show(body: &str) {
    let body = body.to_string();
    std::thread::spawn(move || {
        if let Err(e) = send(&body) {
            log::info!("notification not shown: {e}");
        }
    });
}

#[cfg(target_os = "macos")]
fn send(body: &str) -> std::io::Result<()> {
    let quoted = body.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!("display notification \"{quoted}\" with title \"Fidget\"");
    Command::new("osascript")
        .arg("-e")
        .arg(script)
        .status()
        .map(|_| ())
}

#[cfg(windows)]
fn send(body: &str) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let quoted = body.replace('\'', "''");
    let script = format!(
        "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null; \
         $t = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); \
         $x = $t.GetElementsByTagName('text'); $x.Item(0).InnerText = 'Fidget'; $x.Item(1).InnerText = '{quoted}'; \
         $n = [Windows.UI.Notifications.ToastNotification]::new($t); \
         [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('Fidget').Show($n)"
    );
    Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map(|_| ())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn send(body: &str) -> std::io::Result<()> {
    Command::new("notify-send")
        .args(["--app-name=Fidget", "--icon=fidget", "Fidget", body])
        .status()
        .map(|_| ())
}
