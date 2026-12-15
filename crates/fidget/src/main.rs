//! Fidget: keeps the computer awake and your status active, from the menu bar.
//!
//! With no arguments it starts the menu bar app. With a command it talks to
//! the running app over a local socket.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod autostart;
mod fonts;
mod help;
mod ipc;
#[cfg(target_os = "macos")]
mod mac;
mod notify;
mod paths;
mod runtime;
#[cfg(target_os = "macos")]
mod settings_menu;
mod settings_ui;
mod theme;

use std::process::ExitCode;

use fidget_core::{Mode, Settings};

use crate::ipc::{Request, Response};

const HELP: &str = "\
Fidget keeps your computer awake and your status active.

Usage:
  fidget                     Start Fidget in the menu bar
  fidget on [options]        Turn on
      --for <length>           For a while, like 30m, 1h30m or 2h
      --until <time>           Until a time of day, like 17:30
      --mode <mode>            classic, personified or virtual
  fidget off                 Turn off
  fidget toggle              Turn on or off
  fidget status [--json]     Show whether Fidget is on
  fidget settings            Open the settings window
  fidget quit                Quit the menu bar app
  fidget --update            Install the newest version
  fidget --version           Show the version
  fidget --help              Show this help
";

fn main() -> ExitCode {
    #[cfg(windows)]
    attach_console();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str);
    match first {
        None | Some("--login") => {
            start_app(first == Some("--login"));
            ExitCode::SUCCESS
        }
        Some("-h" | "--help" | "help") => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Some("-V" | "--version" | "version") => {
            println!("fidget {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Some("--update") => update(),
        Some("settings-window") => {
            init_log("settings");
            let welcome = args.iter().any(|a| a == "--welcome");
            let page = args
                .iter()
                .position(|a| a == "--page")
                .and_then(|i| args.get(i + 1))
                .map(String::as_str);
            match settings_ui::run(welcome, page) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(&format!("The settings window couldn't open: {e}")),
            }
        }
        Some(cmd) => match command(cmd, &args[1..]) {
            Ok(code) => code,
            Err(e) => fail(&e),
        },
    }
}

fn fail(msg: &str) -> ExitCode {
    eprintln!("fidget: {msg}");
    ExitCode::FAILURE
}

// ------------------------------------------------------------- the app

fn start_app(at_login: bool) {
    // Only one copy runs. The lock file says whether one is running even
    // when it can't be reached over the socket.
    let after_update = std::env::var_os(paths::AFTER_UPDATE).is_some();
    let _lock = match paths::lock_app() {
        Ok(Some(lock)) => Some(lock),
        Ok(None) if !after_update && ipc::running() => {
            // A second launch from the Finder or Start menu opens the settings window.
            if !at_login {
                let _ = ipc::send(&Request::OpenSettings);
            }
            return;
        }
        Ok(None) => {
            // The other copy is quitting, after an update for example. Give
            // it a few seconds.
            match paths::wait_for_lock(std::time::Duration::from_secs(10)) {
                Some(lock) => Some(lock),
                None => {
                    init_log("fidget");
                    log::error!("another copy of Fidget is running but not answering");
                    return;
                }
            }
        }
        Err(e) => {
            eprintln!("fidget: can't check for another copy: {e}");
            if ipc::running() {
                return;
            }
            None
        }
    };
    init_log("fidget");
    fidget_update::init_tls();
    let (settings, error) = Settings::load(&paths::settings_path());
    if let Some(e) = error {
        log::warn!("{e}");
    }
    log::info!("Fidget {} starting", env!("CARGO_PKG_VERSION"));
    app::run(settings);
}

/// Logs go to a file next to the settings, since the app has no terminal.
fn init_log(name: &str) {
    let mut b = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"));
    let path = paths::log_path(name);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Keep one old log around, so each start begins a fresh file.
    let _ = std::fs::rename(&path, path.with_extension("old.log"));
    if let Ok(file) = std::fs::File::create(&path) {
        b.target(env_logger::Target::Pipe(Box::new(file)));
    }
    let _ = b.try_init();
}

/// Opens a web page in the default browser.
pub fn open_url(url: &str) {
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(windows)]
    let r = {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(0x0800_0000)
            .spawn()
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    if let Err(e) = r {
        log::warn!("couldn't open {url}: {e}");
    }
}

// ---------------------------------------------------------- commands

fn command(cmd: &str, rest: &[String]) -> Result<ExitCode, String> {
    let req = match cmd {
        "on" => parse_on(rest)?,
        "off" => Request::Off,
        "toggle" => Request::Toggle,
        "status" => Request::Status,
        "settings" => Request::OpenSettings,
        "quit" => Request::Quit,
        other => return Err(format!("unknown command \"{other}\". Try fidget --help.")),
    };
    let json = rest.iter().any(|a| a == "--json");
    let r = match ipc::send(&req) {
        Ok(r) => r,
        Err(_) if matches!(req, Request::Status) => {
            if json {
                println!("{{\"running\":false}}");
            } else {
                println!("Fidget isn't running.");
            }
            return Ok(ExitCode::from(3));
        }
        Err(_) if matches!(req, Request::Quit | Request::Off) => return Ok(ExitCode::SUCCESS),
        Err(_) => return Err("Fidget isn't running. Start it first, then try again.".into()),
    };
    if !r.ok {
        return Err(r.error.unwrap_or_else(|| "something went wrong".into()));
    }
    print_response(&req, &r, json);
    Ok(ExitCode::SUCCESS)
}

fn parse_on(rest: &[String]) -> Result<Request, String> {
    let mut length = None;
    let mut mode = None;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--for" | "--until" => {
                let v = it.next().ok_or(format!("{a} needs a value"))?;
                length = Some(v.clone());
            }
            "--mode" => {
                let v = it.next().ok_or("--mode needs a value")?;
                mode = Some(match v.to_ascii_lowercase().as_str() {
                    "classic" => Mode::Classic,
                    "personified" => Mode::Personified,
                    "virtual" => Mode::Virtual,
                    _ => {
                        return Err(format!(
                            "unknown mode \"{v}\": use classic, personified or virtual"
                        ));
                    }
                });
            }
            "--json" => {}
            other => return Err(format!("unknown option \"{other}\"")),
        }
    }
    Ok(Request::On { length, mode })
}

fn print_response(req: &Request, r: &Response, json: bool) {
    if json {
        let mut v = serde_json::to_value(r).unwrap_or_default();
        if let Some(o) = v.as_object_mut() {
            o.insert("running".into(), true.into());
        }
        println!("{v}");
        return;
    }
    match (req, &r.status) {
        (Request::Quit, _) => println!("Fidget has quit."),
        (_, Some(s)) => {
            if s.detail.is_empty() {
                println!("{}", s.headline);
            } else {
                println!("{} ({})", s.headline, s.detail);
            }
            if s.needs_permission
                && s.state != "off"
                && let Some(p) = &r.permission
            {
                println!("{p}");
            }
        }
        _ => {}
    }
}

// ----------------------------------------------------------- updating

fn update() -> ExitCode {
    fidget_update::init_tls();
    let method = fidget_update::method();
    if let fidget_update::Method::Manual(why) = &method {
        println!("{why}");
        return ExitCode::SUCCESS;
    }
    println!("Checking for updates…");
    let rel = match fidget_update::check() {
        Ok(Some(rel)) => rel,
        Ok(None) => {
            println!(
                "Fidget {} is the newest version.",
                env!("CARGO_PKG_VERSION")
            );
            return ExitCode::SUCCESS;
        }
        Err(e) => return fail(&e),
    };
    println!("Installing Fidget {}…", rel.version);
    let was_running = ipc::running();
    if was_running {
        let _ = ipc::send(&Request::Quit);
    }
    let progress = fidget_update::Progress::new();
    match fidget_update::install(&rel, &method, &progress, was_running) {
        Ok(()) => {
            println!("Fidget {} is installed.", rel.version);
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e),
    }
}

/// A GUI-subsystem binary has no console. When run from a terminal, borrow
/// the parent's, so the commands can print.
#[cfg(windows)]
fn attach_console() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}
