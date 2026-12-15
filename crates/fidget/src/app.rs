//! The tray icon, its menu, the global shortcut, and the glue between the
//! menu, the command line (IPC), the settings window and the engine thread.

use std::process::Child;
use std::str::FromStr;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fidget_core::{Command, Mode, SessionLength, Settings, Status, StopReason};
use global_hotkey::hotkey::HotKey;
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use crate::ipc::{self, Request, Response};
use crate::runtime::{self, Callbacks, Msg};
use crate::{autostart, paths};

pub enum UserEvent {
    Status(Status),
    Notify(StopReason),
    Tray(TrayIconEvent),
    Menu(MenuEvent),
    Hotkey,
    OpenSettings,
    Reload,
    Update(fidget_update::Release),
    /// A check asked for from the menu (`install: false`) or the settings
    /// window (`install: true`) finished.
    Checked(Result<Option<fidget_update::Release>, String>, bool),
    /// The settings window asked to update now.
    UpdateNow,
    UpdateFailed(String),
    /// The new version is in place; quit so it can start.
    Updated,
    /// The next frame of the tray icon's move between off and on.
    IconFrame(u64, &'static str),
    Quit,
}

struct App {
    settings: Arc<Mutex<Settings>>,
    rt: Sender<Msg>,
    tray: Option<TrayIcon>,
    status: Option<Status>,
    update: Option<fidget_update::Release>,
    updating: bool,
    checking: bool,
    /// The update was started from the settings window.
    update_from_settings: bool,
    hotkeys: Option<GlobalHotKeyManager>,
    hotkey: Option<HotKey>,
    settings_window: Option<Child>,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
    /// The state the tray icon shows, or is moving to.
    icon_state: &'static str,
    /// Bumped for each icon change, so a stale animation stops.
    icon_gen: u64,
}

pub fn run(settings: Settings) -> ! {
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }
    let proxy = event_loop.create_proxy();

    let (rt, ev_tx) = {
        let p1 = proxy.clone();
        let p2 = proxy.clone();
        runtime::start(
            settings.clone(),
            Callbacks {
                status: Box::new(move |s| {
                    let _ = p1.send_event(UserEvent::Status(s));
                }),
                notify: Box::new(move |r| {
                    let _ = p2.send_event(UserEvent::Notify(r));
                }),
            },
        )
    };
    let settings = Arc::new(Mutex::new(settings));
    start_ipc(rt.clone(), settings.clone(), proxy.clone());

    {
        let p = proxy.clone();
        TrayIconEvent::set_event_handler(Some(move |e| {
            let _ = p.send_event(UserEvent::Tray(e));
        }));
        let p = proxy.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |e| {
            let _ = p.send_event(UserEvent::Menu(e));
        })));
        let p = proxy.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state == HotKeyState::Pressed {
                let _ = p.send_event(UserEvent::Hotkey);
            }
        }));
    }

    let mut app = App {
        settings,
        rt,
        tray: None,
        status: None,
        update: None,
        updating: false,
        checking: false,
        update_from_settings: false,
        hotkeys: None,
        hotkey: None,
        settings_window: None,
        proxy: proxy.clone(),
        icon_state: "off",
        icon_gen: 0,
    };

    event_loop.run(move |event, _target, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                app.tray = build_tray(&app);
                fidget_platform::watch_main_thread(ev_tx.clone());
                app.hotkeys = GlobalHotKeyManager::new()
                    .map_err(|e| log::warn!("global shortcut unavailable: {e}"))
                    .ok();
                app.apply_settings();
                let first_run = !app.settings.lock().unwrap().welcomed;
                if first_run {
                    app.open_settings(true, None);
                    let mut s = app.settings.lock().unwrap();
                    s.welcomed = true;
                    let _ = s.save(&paths::settings_path());
                } else if std::fs::remove_file(paths::reopen_settings_path()).is_ok() {
                    app.open_settings(false, Some("updates"));
                }
                if !first_run && app.settings.lock().unwrap().start_on_launch {
                    let _ = app.rt.send(Msg::Command(Command::TurnOn(None)));
                }
                start_update_checks(app.settings.clone(), proxy.clone());
            }
            Event::UserEvent(e) => app.on_event(e, control_flow),
            _ => {}
        }
    })
}

impl App {
    fn on_event(&mut self, e: UserEvent, control_flow: &mut ControlFlow) {
        match e {
            UserEvent::Status(s) => {
                self.status = Some(s);
                self.refresh();
            }
            UserEvent::Notify(reason) => {
                if self.settings.lock().unwrap().notifications {
                    crate::notify::show(reason.sentence());
                }
            }
            UserEvent::Tray(TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }) if cfg!(windows) => {
                let _ = self.rt.send(Msg::Command(Command::Toggle));
            }
            UserEvent::Tray(_) => {}
            UserEvent::Menu(m) => self.on_menu(m.id.0.as_str(), control_flow),
            UserEvent::Hotkey => {
                let _ = self.rt.send(Msg::Command(Command::Toggle));
            }
            UserEvent::OpenSettings => self.open_settings(false, None),
            UserEvent::Reload => self.apply_settings(),
            UserEvent::Update(rel) => {
                self.update = Some(rel);
                self.refresh();
            }
            UserEvent::Checked(result, install) => {
                self.checking = false;
                match result {
                    Ok(Some(rel)) => {
                        let version = rel.version.clone();
                        self.update = Some(rel);
                        if install {
                            self.install_update();
                        } else {
                            crate::notify::show(&format!(
                                "Version {version} is out. Choose Update to {version} in the menu."
                            ));
                        }
                    }
                    Ok(None) => {
                        if install {
                            self.update_from_settings = false;
                        }
                        crate::notify::show(&format!(
                            "You have the latest version ({}).",
                            env!("CARGO_PKG_VERSION")
                        ));
                    }
                    Err(e) => {
                        self.update_from_settings = false;
                        crate::notify::show(&format!("Couldn't check for updates. {e}"));
                    }
                }
                self.refresh();
            }
            UserEvent::UpdateNow => {
                self.update_from_settings = true;
                if self.update.is_some() {
                    self.install_update();
                } else {
                    self.check_update(true);
                }
            }
            UserEvent::UpdateFailed(e) => {
                self.updating = false;
                self.update_from_settings = false;
                crate::notify::show(&format!("The update didn't install. {e}"));
                self.refresh();
            }
            UserEvent::Updated => {
                if self.update_from_settings {
                    let _ = std::fs::write(paths::reopen_settings_path(), b"");
                }
                if let Some(mut child) = self.settings_window.take() {
                    let _ = child.kill();
                }
                *control_flow = ControlFlow::Exit;
            }
            UserEvent::IconFrame(generation, frame) => {
                if generation == self.icon_gen {
                    self.show_icon(frame);
                }
            }
            UserEvent::Quit => *control_flow = ControlFlow::Exit,
        }
    }

    fn on_menu(&mut self, id: &str, control_flow: &mut ControlFlow) {
        let on = self.status.as_ref().is_some_and(|s| s.is_on());
        match id {
            "toggle" => {
                let c = if on {
                    Command::TurnOff
                } else {
                    Command::TurnOn(None)
                };
                let _ = self.rt.send(Msg::Command(c));
            }
            "settings" => self.open_settings(false, None),
            "help" => crate::help::open(crate::help::HelpLink::Guide),
            "permission" => {
                let _ = self.rt.send(Msg::AskPermission);
            }
            "update" => self.install_update(),
            "check_update" => self.check_update(false),
            "quit" => *control_flow = ControlFlow::Exit,
            "display_sleep" => {
                self.change(|s| s.virtual_mode.display_sleep = !s.virtual_mode.display_sleep)
            }
            id if id.starts_with("len:") => {
                if let Ok(len) = SessionLength::from_str(&id[4..]) {
                    let _ = self.rt.send(Msg::Command(Command::TurnOn(Some(len))));
                }
            }
            id if id.starts_with("mode:") => {
                if let Ok(mode) = Mode::from_str(&id[5..]) {
                    self.change(|s| s.mode = mode);
                }
            }
            _ => {}
        }
    }

    /// Changes a setting from the menu: saves it and tells the engine.
    fn change(&mut self, f: impl FnOnce(&mut Settings)) {
        let s = {
            let mut s = self.settings.lock().unwrap();
            f(&mut s);
            if let Err(e) = s.save(&paths::settings_path()) {
                log::error!("saving settings: {e}");
            }
            s.clone()
        };
        let _ = self.rt.send(Msg::Settings(Box::new(s)));
        self.refresh();
    }

    /// After the settings file changed: shortcut, login item, menu.
    fn apply_settings(&mut self) {
        let s = self.settings.lock().unwrap().clone();
        if let Some(m) = &self.hotkeys {
            if let Some(old) = self.hotkey.take() {
                let _ = m.unregister(old);
            }
            match HotKey::from_str(&s.shortcut) {
                Ok(hk) => match m.register(hk) {
                    Ok(()) => self.hotkey = Some(hk),
                    Err(e) => log::warn!("couldn't register {}: {e}", s.shortcut),
                },
                Err(e) => log::warn!("bad shortcut {}: {e}", s.shortcut),
            }
        }
        autostart::set(s.start_at_login);
        self.refresh();
    }

    fn open_settings(&mut self, welcome: bool, page: Option<&str>) {
        if let Some(child) = self.settings_window.as_mut()
            && matches!(child.try_wait(), Ok(None))
        {
            return; // already open
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut cmd = std::process::Command::new(exe);
        cmd.arg("settings-window");
        if welcome {
            cmd.arg("--welcome");
        }
        if let Some(page) = page {
            cmd.args(["--page", page]);
        }
        match cmd.spawn() {
            Ok(child) => self.settings_window = Some(child),
            Err(e) => log::error!("couldn't open settings: {e}"),
        }
    }

    fn install_update(&mut self) {
        let Some(rel) = self.update.clone() else {
            return;
        };
        if self.updating {
            return;
        }
        self.updating = true;
        self.refresh();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let method = fidget_update::method();
            let progress = fidget_update::Progress::new();
            match fidget_update::install(&rel, &method, &progress, true) {
                Ok(()) => {
                    let _ = proxy.send_event(UserEvent::Updated);
                }
                Err(e) => {
                    log::error!("update failed: {e}");
                    let _ = proxy.send_event(UserEvent::UpdateFailed(e));
                    crate::open_url(&rel.page);
                }
            }
        });
    }

    /// Asks GitHub for a newer version now, and installs it if `install`.
    fn check_update(&mut self, install: bool) {
        if self.checking || self.updating {
            return;
        }
        self.checking = true;
        self.refresh();
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            let _ = proxy.send_event(UserEvent::Checked(fidget_update::check(), install));
        });
    }

    /// Changes the tray icon, moving through the in-between frames when it
    /// goes from off to on or back.
    fn set_icon_state(&mut self, state: &'static str) {
        if state == self.icon_state {
            return;
        }
        let from = std::mem::replace(&mut self.icon_state, state);
        self.icon_gen += 1;
        let frames: Vec<&'static str> = match (from, state) {
            ("off", "on") => ICON_STEPS.iter().copied().chain(["on"]).collect(),
            ("on", "off") => ICON_STEPS.iter().rev().copied().chain(["off"]).collect(),
            _ => {
                self.show_icon(state);
                return;
            }
        };
        let generation = self.icon_gen;
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            for f in frames {
                if proxy
                    .send_event(UserEvent::IconFrame(generation, f))
                    .is_err()
                {
                    return;
                }
                std::thread::sleep(Duration::from_millis(35));
            }
        });
    }

    fn show_icon(&self, frame: &str) {
        let Some(tray) = &self.tray else { return };
        #[cfg(target_os = "macos")]
        tray.set_icon_templated(Some(icon(frame))).ok();
        #[cfg(not(target_os = "macos"))]
        tray.set_icon(Some(icon(frame))).ok();
    }

    fn refresh(&mut self) {
        if self.tray.is_none() {
            return;
        }
        let state = match self.status.as_ref().map(|s| s.state.as_str()) {
            Some("on") => "on",
            Some("paused") => "paused",
            _ => "off",
        };
        self.set_icon_state(state);
        let Some(tray) = &self.tray else { return };
        let s = self.settings.lock().unwrap().clone();
        let status = self.status.clone();
        let tip = status
            .as_ref()
            .map(|st| {
                if st.detail.is_empty() {
                    format!("Fidget: {}", st.headline)
                } else {
                    format!("Fidget: {}. {}", st.headline, st.detail)
                }
            })
            .unwrap_or_else(|| "Fidget".into());
        let _ = tray.set_tooltip(Some(tip));
        #[cfg(target_os = "macos")]
        {
            let title = status
                .as_ref()
                .filter(|_| s.show_time_in_menu_bar)
                .and_then(|st| {
                    let end = st.ends_at?;
                    let left = (end - chrono::Local::now()).to_std().ok()?;
                    Some(fidget_core::duration::format_remaining(left))
                });
            tray.set_title(title);
        }
        let menu = build_menu(
            &s,
            status.as_ref(),
            self.update.as_ref(),
            self.updating,
            self.checking,
        );
        tray.set_menu(Some(Box::new(menu)));
    }
}

fn shortcut_label(s: &str) -> Option<tray_icon::menu::accelerator::Accelerator> {
    tray_icon::menu::accelerator::Accelerator::from_str(s).ok()
}

fn build_menu(
    s: &Settings,
    st: Option<&Status>,
    update: Option<&fidget_update::Release>,
    updating: bool,
    checking: bool,
) -> Menu {
    let menu = Menu::new();
    let on = st.is_some_and(|x| x.is_on());
    let headline = st
        .map(|x| x.headline.clone())
        .unwrap_or_else(|| "Off".into());
    let _ = menu.append(&MenuItem::with_id("headline", headline, false, None));
    if let Some(detail) = st.map(|x| x.detail.clone()).filter(|d| !d.is_empty()) {
        let _ = menu.append(&MenuItem::with_id("detail", detail, false, None));
    }
    if st.is_some_and(|x| x.needs_permission) {
        let _ = menu.append(&MenuItem::with_id(
            "permission",
            "Allow mouse movement…",
            true,
            None,
        ));
    }
    let _ = menu.append(&PredefinedMenuItem::separator());
    let toggle = if on { "Turn off" } else { "Turn on" };
    let _ = menu.append(&MenuItem::with_id(
        "toggle",
        toggle,
        true,
        shortcut_label(&s.shortcut),
    ));

    let lengths = Submenu::new("Keep on for", true);
    for len in SessionLength::menu_choices() {
        let _ = lengths.append(&MenuItem::with_id(
            format!("len:{len}"),
            len.label(),
            true,
            None,
        ));
    }
    let _ = lengths.append(&PredefinedMenuItem::separator());
    if let Some(end) = st.and_then(|x| x.ends_at).filter(|_| on) {
        let label = format!("Until {}", end.format("%H:%M"));
        let _ = lengths.append(&CheckMenuItem::with_id(
            "len:current",
            label,
            false,
            true,
            None,
        ));
    }
    let _ = lengths.append(&MenuItem::with_id(
        "len:indefinite",
        "Until I turn it off",
        true,
        None,
    ));
    let _ = menu.append(&lengths);

    let modes = Submenu::new("Mode", true);
    for m in Mode::ALL {
        let id = format!("mode:{}", m.name().to_lowercase());
        let _ = modes.append(&CheckMenuItem::with_id(
            id,
            m.name(),
            true,
            s.mode == m,
            None,
        ));
    }
    let _ = menu.append(&modes);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&CheckMenuItem::with_id(
        "display_sleep",
        "Let the display sleep",
        s.mode == Mode::Virtual,
        s.mode == Mode::Virtual && s.virtual_mode.display_sleep,
        None,
    ));
    let _ = menu.append(&PredefinedMenuItem::separator());
    if let Some(rel) = update {
        let text = if updating {
            format!("Updating to {}…", rel.version)
        } else {
            format!("Update to {}", rel.version)
        };
        let _ = menu.append(&MenuItem::with_id("update", text, !updating, None));
    } else if fidget_update::method().automatic() {
        let text = if checking {
            "Checking for updates…"
        } else {
            "Check for updates…"
        };
        let _ = menu.append(&MenuItem::with_id("check_update", text, !checking, None));
    }
    let settings_label = if cfg!(target_os = "macos") {
        "Settings…"
    } else {
        "Settings"
    };
    let accel = if cfg!(target_os = "macos") {
        shortcut_label("Super+Comma")
    } else {
        None
    };
    let _ = menu.append(&MenuItem::with_id("settings", settings_label, true, accel));
    let _ = menu.append(&MenuItem::with_id("help", "Help", true, None));
    let quit_accel = if cfg!(target_os = "macos") {
        shortcut_label("Super+KeyQ")
    } else {
        None
    };
    let _ = menu.append(&MenuItem::with_id("quit", "Quit Fidget", true, quit_accel));
    menu
}

fn build_tray(app: &App) -> Option<TrayIcon> {
    let b = TrayIconBuilder::new()
        .with_id("fidget")
        .with_tooltip("Fidget")
        .with_menu(Box::new(build_menu(
            &app.settings.lock().unwrap(),
            None,
            None,
            false,
            false,
        )))
        .with_menu_on_left_click(!cfg!(windows));
    #[cfg(target_os = "macos")]
    let b = b.with_icon_templated(icon("off"));
    #[cfg(not(target_os = "macos"))]
    let b = b.with_icon(icon("off"));
    match b.build() {
        Ok(t) => Some(t),
        Err(e) => {
            log::error!("no tray icon: {e}");
            None
        }
    }
}

fn decode(png_bytes: &[u8]) -> Icon {
    let decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    let mut reader = decoder.read_info().expect("tray icon png");
    let mut buf = vec![0; reader.output_buffer_size().unwrap_or(44 * 44 * 4)];
    let info = reader.next_frame(&mut buf).expect("tray icon frame");
    buf.truncate(info.buffer_size());
    Icon::from_rgba(buf, info.width, info.height).expect("tray icon rgba")
}

/// The frames between off and on, in order.
const ICON_STEPS: [&str; 5] = ["step-1", "step-2", "step-3", "step-4", "step-5"];

/// The tray icon for a state or frame, in the colour the taskbar needs.
fn icon(state: &str) -> Icon {
    let dark_bar = !crate::theme::light_taskbar();
    let bytes: &[u8] = match (state, dark_bar) {
        ("step-1", false) => include_bytes!("../../../assets/tray/step-1-black.png"),
        ("step-1", true) => include_bytes!("../../../assets/tray/step-1-white.png"),
        ("step-2", false) => include_bytes!("../../../assets/tray/step-2-black.png"),
        ("step-2", true) => include_bytes!("../../../assets/tray/step-2-white.png"),
        ("step-3", false) => include_bytes!("../../../assets/tray/step-3-black.png"),
        ("step-3", true) => include_bytes!("../../../assets/tray/step-3-white.png"),
        ("step-4", false) => include_bytes!("../../../assets/tray/step-4-black.png"),
        ("step-4", true) => include_bytes!("../../../assets/tray/step-4-white.png"),
        ("step-5", false) => include_bytes!("../../../assets/tray/step-5-black.png"),
        ("step-5", true) => include_bytes!("../../../assets/tray/step-5-white.png"),
        ("on", false) => include_bytes!("../../../assets/tray/on-black.png"),
        ("on", true) => include_bytes!("../../../assets/tray/on-white.png"),
        ("paused", false) => include_bytes!("../../../assets/tray/paused-black.png"),
        ("paused", true) => include_bytes!("../../../assets/tray/paused-white.png"),
        (_, false) => include_bytes!("../../../assets/tray/off-black.png"),
        (_, true) => include_bytes!("../../../assets/tray/off-white.png"),
    };
    decode(bytes)
}

fn start_ipc(
    rt: Sender<Msg>,
    settings: Arc<Mutex<Settings>>,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) {
    let handler = move |req: Request| -> Response {
        match req {
            Request::On { length, mode } => {
                if let Some(mode) = mode {
                    let s = {
                        let mut s = settings.lock().unwrap();
                        s.mode = mode;
                        let _ = s.save(&paths::settings_path());
                        s.clone()
                    };
                    let _ = rt.send(Msg::Settings(Box::new(s)));
                    let _ = proxy.send_event(UserEvent::Reload);
                }
                let length = match length.map(|l| SessionLength::from_str(&l)).transpose() {
                    Ok(l) => l,
                    Err(e) => return Response::error(e),
                };
                let _ = rt.send(Msg::Command(Command::TurnOn(length)));
                status_response(&rt)
            }
            Request::Off => {
                let _ = rt.send(Msg::Command(Command::TurnOff));
                status_response(&rt)
            }
            Request::Toggle => {
                let _ = rt.send(Msg::Command(Command::Toggle));
                status_response(&rt)
            }
            Request::Status => status_response(&rt),
            Request::Reload => {
                let (s, err) = Settings::load(&paths::settings_path());
                *settings.lock().unwrap() = s.clone();
                let _ = rt.send(Msg::Settings(Box::new(s)));
                let _ = proxy.send_event(UserEvent::Reload);
                match err {
                    Some(e) => Response::error(e),
                    None => status_response(&rt),
                }
            }
            Request::OpenSettings => {
                let _ = proxy.send_event(UserEvent::OpenSettings);
                Response::ok()
            }
            Request::AskPermission => {
                let _ = rt.send(Msg::AskPermission);
                Response::ok()
            }
            Request::Update => {
                if !fidget_update::method().automatic() {
                    return Response::error("This copy of Fidget can't update itself.");
                }
                let _ = proxy.send_event(UserEvent::UpdateNow);
                Response::ok()
            }
            Request::Quit => {
                let _ = proxy.send_event(UserEvent::Quit);
                Response::ok()
            }
        }
    };
    if let Err(e) = ipc::serve(handler) {
        log::error!("command line and settings window won't reach the app: {e}");
    }
}

fn status_response(rt: &Sender<Msg>) -> Response {
    // Give the engine a moment to apply a command sent just before.
    std::thread::sleep(Duration::from_millis(30));
    let (tx, rx) = mpsc::channel();
    let _ = rt.send(Msg::Status(tx));
    let (ptx, prx) = mpsc::channel();
    let _ = rt.send(Msg::Permission(ptx));
    let mut r = Response::ok();
    r.status = rx.recv_timeout(Duration::from_secs(2)).ok();
    r.permission = match prx.recv_timeout(Duration::from_secs(2)) {
        Ok(fidget_platform::Permission::Granted) | Err(_) => None,
        Ok(fidget_platform::Permission::Needed(t))
        | Ok(fidget_platform::Permission::Unavailable(t)) => Some(t),
    };
    r
}

/// Checks GitHub shortly after launch and then every six hours.
fn start_update_checks(
    settings: Arc<Mutex<Settings>>,
    proxy: tao::event_loop::EventLoopProxy<UserEvent>,
) {
    if !fidget_update::method().automatic() {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(30));
        loop {
            if settings.lock().unwrap().updates.check {
                match fidget_update::check() {
                    Ok(Some(rel)) => {
                        let _ = proxy.send_event(UserEvent::Update(rel));
                    }
                    Ok(None) => {}
                    Err(e) => log::info!("update check: {e}"),
                }
            }
            std::thread::sleep(Duration::from_secs(6 * 3600));
        }
    });
}
