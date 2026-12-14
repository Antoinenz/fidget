//! Linux: logind and desktop inhibitors over D-Bus, XTest on X11, uinput on
//! Wayland (when the user can open /dev/uinput), UPower for the battery.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::sync::mpsc::Sender;
use std::time::Duration;

use x11rb::connection::Connection as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::screensaver::ConnectionExt as _;
use x11rb::protocol::xproto::{ConnectionExt as _, Window};
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedFd;

use crate::{Battery, Event, Permission, Platform, Point, Rect, SystemEvent, send_and_wait};

const MOTION_NOTIFY: u8 = 6;

enum DesktopInhibit {
    ScreenSaver(u32),
    Gnome(u32),
    PowerManagement(u32),
}

pub struct LinuxPlatform {
    system: Option<Connection>,
    session: Option<Connection>,
    x11: Option<(RustConnection, Window)>,
    wayland: bool,
    uinput: Option<File>,
    idle_lock: Option<OwnedFd>,
    desktop: Option<DesktopInhibit>,
}

pub fn native() -> Box<dyn Platform> {
    let wayland = std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
        || std::env::var_os("WAYLAND_DISPLAY").is_some();
    let x11 = if wayland {
        None
    } else {
        x11rb::connect(None).ok().map(|(c, n)| {
            let root = c.setup().roots[n].root;
            (c, root)
        })
    };
    let uinput = if wayland { open_uinput().ok() } else { None };
    Box::new(LinuxPlatform {
        system: Connection::system().ok(),
        session: Connection::session().ok(),
        x11,
        wayland,
        uinput,
        idle_lock: None,
        desktop: None,
    })
}

fn logind(conn: &Connection) -> zbus::Result<Proxy<'_>> {
    Proxy::new(
        conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
}

fn inhibit(conn: &Connection, what: &str, why: &str, mode: &str) -> zbus::Result<OwnedFd> {
    logind(conn)?.call("Inhibit", &(what, "Fidget", why, mode))
}

impl LinuxPlatform {
    fn desktop_inhibit(&self, display: bool) -> Option<DesktopInhibit> {
        let s = self.session.as_ref()?;
        let why = "Fidget is on";
        if display {
            for path in ["/org/freedesktop/ScreenSaver", "/ScreenSaver"] {
                if let Ok(p) = Proxy::new(
                    s,
                    "org.freedesktop.ScreenSaver",
                    path,
                    "org.freedesktop.ScreenSaver",
                ) && let Ok(c) = p.call::<_, _, u32>("Inhibit", &("Fidget", why))
                {
                    return Some(DesktopInhibit::ScreenSaver(c));
                }
            }
        }
        // System sleep only (flag 4 = suspend) on GNOME.
        if let Ok(p) = Proxy::new(
            s,
            "org.gnome.SessionManager",
            "/org/gnome/SessionManager",
            "org.gnome.SessionManager",
        ) {
            let flags: u32 = if display { 8 | 4 } else { 4 };
            if let Ok(c) = p.call::<_, _, u32>("Inhibit", &("fidget", 0u32, why, flags)) {
                return Some(DesktopInhibit::Gnome(c));
            }
        }
        if let Ok(p) = Proxy::new(
            s,
            "org.freedesktop.PowerManagement",
            "/org/freedesktop/PowerManagement/Inhibit",
            "org.freedesktop.PowerManagement.Inhibit",
        ) && let Ok(c) = p.call::<_, _, u32>("Inhibit", &("Fidget", why))
        {
            return Some(DesktopInhibit::PowerManagement(c));
        }
        None
    }

    fn release_desktop(&mut self) {
        let (Some(d), Some(s)) = (self.desktop.take(), self.session.as_ref()) else {
            return;
        };
        let r = match d {
            DesktopInhibit::ScreenSaver(c) => Proxy::new(
                s,
                "org.freedesktop.ScreenSaver",
                "/org/freedesktop/ScreenSaver",
                "org.freedesktop.ScreenSaver",
            )
            .and_then(|p| p.call::<_, _, ()>("UnInhibit", &(c,))),
            DesktopInhibit::Gnome(c) => Proxy::new(
                s,
                "org.gnome.SessionManager",
                "/org/gnome/SessionManager",
                "org.gnome.SessionManager",
            )
            .and_then(|p| p.call::<_, _, ()>("Uninhibit", &(c,))),
            DesktopInhibit::PowerManagement(c) => Proxy::new(
                s,
                "org.freedesktop.PowerManagement",
                "/org/freedesktop/PowerManagement/Inhibit",
                "org.freedesktop.PowerManagement.Inhibit",
            )
            .and_then(|p| p.call::<_, _, ()>("UnInhibit", &(c,))),
        };
        if let Err(e) = r {
            log::warn!("releasing the desktop inhibitor: {e}");
        }
    }

    fn x11_move(&self, dx: i32, dy: i32) -> Result<(), String> {
        let (c, root) = self.x11.as_ref().ok_or("no X11 connection")?;
        // detail 1 = relative motion.
        c.xtest_fake_input(MOTION_NOTIFY, 1, 0, *root, dx as i16, dy as i16, 0)
            .map_err(|e| e.to_string())?;
        c.flush().map_err(|e| e.to_string())
    }
}

impl Platform for LinuxPlatform {
    fn hold_awake(&mut self, display: bool) -> Result<(), String> {
        self.release_awake();
        if let Some(sys) = &self.system {
            match inhibit(sys, "idle", "Fidget is keeping the computer awake", "block") {
                Ok(fd) => self.idle_lock = Some(fd),
                Err(e) => log::warn!("logind idle inhibitor: {e}"),
            }
        }
        self.desktop = self.desktop_inhibit(display);
        if self.idle_lock.is_none() && self.desktop.is_none() {
            return Err("No keep-awake service answered on D-Bus".into());
        }
        Ok(())
    }

    fn release_awake(&mut self) {
        self.idle_lock = None; // closing the fd releases it
        self.release_desktop();
    }

    fn move_by(&mut self, dx: i32, dy: i32) -> Result<(), String> {
        if let Some(f) = self.uinput.as_mut() {
            return uinput_move(f, dx, dy);
        }
        self.x11_move(dx, dy)
    }

    fn nudge(&mut self) -> Result<(), String> {
        if self.uinput.is_some() {
            // The kernel drops zero-length moves; one pixel out and back instead.
            self.move_by(1, 0)?;
            std::thread::sleep(Duration::from_millis(16));
            return self.move_by(-1, 0);
        }
        self.x11_move(0, 0)
    }

    fn warp(&mut self, p: Point) -> Result<(), String> {
        let (c, root) = self
            .x11
            .as_ref()
            .ok_or("can't place the pointer on Wayland")?;
        c.warp_pointer(x11rb::NONE, *root, 0, 0, 0, 0, p.x as i16, p.y as i16)
            .map_err(|e| e.to_string())?;
        c.flush().map_err(|e| e.to_string())
    }

    fn pointer(&self) -> Option<Point> {
        let (c, root) = self.x11.as_ref()?;
        let r = c.query_pointer(*root).ok()?.reply().ok()?;
        Some(Point::new(r.root_x as f64, r.root_y as f64))
    }

    fn screen_at(&self, p: Option<Point>) -> Option<Rect> {
        let (c, root) = self.x11.as_ref()?;
        let p = p.or_else(|| self.pointer());
        if let Ok(Ok(r)) = c.randr_get_monitors(*root, true).map(|x| x.reply()) {
            let rects: Vec<Rect> = r
                .monitors
                .iter()
                .map(|m| Rect {
                    x: m.x as f64,
                    y: m.y as f64,
                    w: m.width as f64,
                    h: m.height as f64,
                })
                .collect();
            if let Some(p) = p
                && let Some(r) = rects.iter().find(|r| r.contains(p))
            {
                return Some(*r);
            }
            if let Some(r) = rects.first() {
                return Some(*r);
            }
        }
        let g = c.get_geometry(*root).ok()?.reply().ok()?;
        Some(Rect {
            x: 0.0,
            y: 0.0,
            w: g.width as f64,
            h: g.height as f64,
        })
    }

    fn idle_time(&self) -> Option<Duration> {
        if let Some((c, root)) = &self.x11 {
            let r = c.screensaver_query_info(*root).ok()?.reply().ok()?;
            return Some(Duration::from_millis(r.ms_since_user_input.into()));
        }
        // GNOME on Wayland.
        let s = self.session.as_ref()?;
        let p = Proxy::new(
            s,
            "org.gnome.Mutter.IdleMonitor",
            "/org/gnome/Mutter/IdleMonitor/Core",
            "org.gnome.Mutter.IdleMonitor",
        )
        .ok()?;
        let ms: u64 = p.call("GetIdletime", &()).ok()?;
        Some(Duration::from_millis(ms))
    }

    fn move_permission(&self) -> Permission {
        if self.uinput.is_some() || self.x11.is_some() {
            Permission::Granted
        } else if self.wayland {
            Permission::Needed(
                "On Wayland, Fidget moves the pointer through /dev/uinput. Add yourself to the input group \
                 (sudo usermod -aG input $USER), then log out and back in."
                    .into(),
            )
        } else {
            Permission::Unavailable("No X11 display to send pointer moves to.".into())
        }
    }

    fn battery(&self) -> Option<Battery> {
        let sys = self.system.as_ref()?;
        let up = Proxy::new(
            sys,
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower",
            "org.freedesktop.UPower",
        )
        .ok()?;
        let on_battery: bool = up.get_property("OnBattery").ok()?;
        let dev = Proxy::new(
            sys,
            "org.freedesktop.UPower",
            "/org/freedesktop/UPower/devices/DisplayDevice",
            "org.freedesktop.UPower.Device",
        )
        .ok()?;
        let present: bool = dev.get_property("IsPresent").unwrap_or(false);
        if !present {
            return None;
        }
        let pct: f64 = dev.get_property("Percentage").ok()?;
        Some(Battery {
            on_battery,
            percent: Some(pct.round().clamp(0.0, 100.0) as u8),
        })
    }

    fn supports_nudge(&self) -> bool {
        self.uinput.is_none()
    }
}

impl Drop for LinuxPlatform {
    fn drop(&mut self) {
        self.release_awake();
    }
}

pub fn open_permission_settings() {}

pub fn lid_closed() -> bool {
    Connection::system()
        .ok()
        .and_then(|c| logind(&c).ok()?.get_property::<bool>("LidClosed").ok())
        .unwrap_or(false)
}

pub fn watch_main_thread(_tx: Sender<Event>) {}

// ---------------------------------------------------------------- uinput

const UI_SET_EVBIT: libc::c_ulong = 0x4004_5564;
const UI_SET_KEYBIT: libc::c_ulong = 0x4004_5565;
const UI_SET_RELBIT: libc::c_ulong = 0x4004_5566;
const UI_DEV_SETUP: libc::c_ulong = 0x405c_5503;
const UI_DEV_CREATE: libc::c_ulong = 0x5501;
const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const REL_X: u16 = 0;
const REL_Y: u16 = 1;
const BTN_LEFT: libc::c_int = 0x110;

#[repr(C)]
struct UinputSetup {
    bustype: u16,
    vendor: u16,
    product: u16,
    version: u16,
    name: [u8; 80],
    ff_effects_max: u32,
}

fn open_uinput() -> Result<File, String> {
    use std::os::fd::AsRawFd;
    let f = OpenOptions::new()
        .write(true)
        .open("/dev/uinput")
        .map_err(|e| e.to_string())?;
    let fd = f.as_raw_fd();
    let mut name = [0u8; 80];
    name[..14].copy_from_slice(b"Fidget pointer");
    let setup = UinputSetup {
        bustype: 0x06, // BUS_VIRTUAL
        vendor: 0x1d6b,
        product: 0xf1d6,
        version: 1,
        name,
        ff_effects_max: 0,
    };
    unsafe {
        let ok = libc::ioctl(fd, UI_SET_EVBIT, EV_KEY as libc::c_int) >= 0
            && libc::ioctl(fd, UI_SET_KEYBIT, BTN_LEFT) >= 0
            && libc::ioctl(fd, UI_SET_EVBIT, EV_REL as libc::c_int) >= 0
            && libc::ioctl(fd, UI_SET_RELBIT, REL_X as libc::c_int) >= 0
            && libc::ioctl(fd, UI_SET_RELBIT, REL_Y as libc::c_int) >= 0
            && libc::ioctl(fd, UI_DEV_SETUP, &setup as *const UinputSetup) >= 0
            && libc::ioctl(fd, UI_DEV_CREATE) >= 0;
        if !ok {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    Ok(f)
}

fn uinput_event(f: &mut File, kind: u16, code: u16, value: i32) -> std::io::Result<()> {
    let ev = libc::input_event {
        time: libc::timeval {
            tv_sec: 0,
            tv_usec: 0,
        },
        type_: kind,
        code,
        value,
    };
    let bytes = unsafe {
        std::slice::from_raw_parts(
            &ev as *const libc::input_event as *const u8,
            std::mem::size_of::<libc::input_event>(),
        )
    };
    f.write_all(bytes)
}

fn uinput_move(f: &mut File, dx: i32, dy: i32) -> Result<(), String> {
    let r = (|| {
        if dx != 0 {
            uinput_event(f, EV_REL, REL_X, dx)?;
        }
        if dy != 0 {
            uinput_event(f, EV_REL, REL_Y, dy)?;
        }
        uinput_event(f, EV_SYN, 0, 0)
    })();
    r.map_err(|e| e.to_string())
}

// ---------------------------------------------------------------- events

/// Starts threads that watch logind for sleep, lid and lock changes.
pub fn watch(tx: Sender<Event>) -> Result<(), String> {
    let conn = Connection::system().map_err(|e| e.to_string())?;

    // Sleep, with a delay lock so Fidget stops before the system goes down.
    {
        let conn = conn.clone();
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("logind-sleep".into())
            .spawn(move || {
                let Ok(proxy) = logind(&conn) else { return };
                let take =
                    || inhibit(&conn, "sleep", "Fidget turns off before sleep", "delay").ok();
                let mut lock = take();
                let Ok(signals) = proxy.receive_signal("PrepareForSleep") else {
                    return;
                };
                for msg in signals {
                    let Ok(going) = msg.body().deserialize::<bool>() else {
                        continue;
                    };
                    if going {
                        log::info!("PrepareForSleep(true)");
                        send_and_wait(&tx, SystemEvent::WillSleep, Duration::from_secs(2));
                        lock = None;
                    } else {
                        log::info!("PrepareForSleep(false)");
                        let _ = tx.send(Event::new(SystemEvent::DidWake));
                        if lock.is_none() {
                            lock = take();
                        }
                    }
                }
                drop(lock);
            })
            .map_err(|e| e.to_string())?;
    }

    // Lid.
    {
        let conn = conn.clone();
        let tx = tx.clone();
        std::thread::Builder::new()
            .name("logind-lid".into())
            .spawn(move || {
                let Ok(proxy) = logind(&conn) else { return };
                for change in proxy.receive_property_changed::<bool>("LidClosed") {
                    let Ok(closed) = change.get() else { continue };
                    log::info!("lid closed: {closed}");
                    if closed {
                        send_and_wait(&tx, SystemEvent::LidClosed, Duration::from_secs(1));
                    } else {
                        let _ = tx.send(Event::new(SystemEvent::LidOpened));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
    }

    // Lock state: the session's LockedHint, which desktops set when they lock.
    {
        let conn = conn.clone();
        std::thread::Builder::new()
            .name("logind-lock".into())
            .spawn(move || {
                let Ok(proxy) = Proxy::new(
                    &conn,
                    "org.freedesktop.login1",
                    "/org/freedesktop/login1/session/auto",
                    "org.freedesktop.login1.Session",
                ) else {
                    return;
                };
                for change in proxy.receive_property_changed::<bool>("LockedHint") {
                    let Ok(locked) = change.get() else { continue };
                    let e = if locked {
                        SystemEvent::Locked
                    } else {
                        SystemEvent::Unlocked
                    };
                    let _ = tx.send(Event::new(e));
                }
            })
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}
