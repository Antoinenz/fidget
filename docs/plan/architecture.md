# Architecture

## Workspace

```
Cargo.toml                workspace
crates/
  fidget-core/            sessions, settings, triggers, movement generators, the state machine.
                          No OS calls. Most tests live here.
  fidget-platform/        one trait, three implementations (macos/, windows/, linux/):
                          keep-awake requests, pointer moves, idle time, power and lock
                          events, battery, start at login.
  fidget-update/          release check, download, signature check, install.
                          Copied from Tagsort first, shared later.
  fidget/                 the binary: tray and menus, the settings window, the command
                          line, single instance, start at login.
assets/                   icon (Icon Composer source + compiled outputs), tray icons
packaging/                Info.plist, Inno Setup script, .desktop file, deb/rpm metadata
scripts/                  icon build, mockup render, writing check, release helpers
```

## Threads and events

```
main thread (tao event loop, required on macOS for tray and windows)
  ├─ tray icon, menu and shortcut events ──▶ engine
  ├─ pointer dot window (later)
  └─ receives Status updates and rebuilds the menu and tray icon

settings window: a separate process (`fidget settings-window`) that edits
settings.toml and tells the app to reload it over the local socket

engine thread
  ├─ owns the Session state machine (fidget-core)
  ├─ timers: next move, session end, battery check fallback
  ├─ PlatformEvent stream: sleep, wake, display, lid, lock, power source, user input
  └─ calls fidget-platform to hold/release keep-awake and send moves

platform event threads (per OS: IOKit run loop source, hidden Win32 window, zbus connection)
  └─ send PlatformEvent to the engine

ipc thread
  └─ local socket for the command line and the second-instance check
```

All messages are plain enums over `std::sync::mpsc` (or `crossbeam-channel` if a select is needed). The engine never blocks on the UI.

The engine sleeps until the next timer or event. There is no polling loop, so with the dot hidden Fidget wakes once per move interval and on system events, and nothing else.

## The platform trait

```rust
pub trait Platform: Send {
    fn hold_awake(&mut self, display: bool) -> Result<()>;
    fn release_awake(&mut self);
    fn declare_activity(&mut self);                 // macOS only, no-op elsewhere
    fn move_pointer(&mut self, dx: i32, dy: i32) -> Result<MoveResult>;
    fn pointer_position(&self) -> Option<Point>;    // None on Wayland
    fn idle_time(&self) -> Duration;
    fn display_bounds(&self) -> Vec<Rect>;
    fn can_move_pointer(&self) -> Permission;      // Granted, Needed(how), Unavailable(why)
    fn events(&mut self) -> Receiver<PlatformEvent>;
}
```

A `FakePlatform` implements the same trait for tests: it records calls and lets a test send events.

## UI stack

- Tray and menus: `tray-icon` + `muda`, native on every platform.
- Settings window: `eframe` with the glow renderer, in its own process started by the app. When the window closes the process exits, so the memory its GL context takes is given back in full, and the menu bar app stays at a few megabytes. eframe wants to own the event loop and can't make a window again after closing one, which a separate process sidesteps. The glow renderer is used because the wgpu one drew a blank window on macOS 27 in Tagsort.
- Start at login: the `auto-launch` crate (a LaunchAgent on macOS, the Run key on Windows, an XDG autostart file on Linux), started with `--login` so a second copy doesn't open the settings window.
- The settings window gets its own theme: system font where egui can load it, the system accent colour, light and dark from the OS, 8 px spacing grid, the layout in the mockups. It doesn't try to imitate native controls pixel for pixel.
- Pointer dot: native per platform (see [platforms.md](platforms.md)), drawn with Core Animation, a layered window bitmap, or XRender. No GPU context.

Other stacks considered are in [decisions.md](decisions.md).

## Main crates

| Need | Crate |
|---|---|
| Event loop, windows | `winit` |
| Tray, menus | `tray-icon`, `muda` |
| Settings UI | `egui`, `egui-winit`, `egui_glow` |
| Global shortcut | `global-hotkey` |
| macOS APIs | `objc2`, `objc2-app-kit`, `objc2-foundation`, `objc2-core-graphics`, `objc2-io-kit` |
| Windows APIs | `windows` |
| Linux D-Bus | `zbus` (pure Rust, no libdbus) |
| X11 | `x11rb` (XTest, XInput2, XScreenSaver, DPMS) |
| Wayland input | `ashpd` (portal) + `reis` (libei protocol in Rust); `wayland-client` for idle-notify |
| Battery | `starship-battery` |
| Settings file | `serde`, `toml` |
| Updater | `ureq` (rustls), `ed25519-dalek`, `sha2`, `self-replace`, `flate2`, `tar`, `zip` |
| Random | `rand` with a seeded `SmallRng` for repeatable tests |
| Logs | `log` + a small rotating file logger in the config folder |

## Settings file

```toml
mode = "classic"
default_duration = "indefinite"   # or "2h", "until 17:30"
start_at_login = false
start_on_launch = false
shortcut = "Alt+Cmd+J"

[classic]
distance = 4
interval = "60s"
direction = "horizontal"
hide_movement = false

[personified]
activity = "medium"
area = "near"
return_home = true

[virtual]
display_sleep = false

[power]
after_wake = "stay_off"
on_lock = "pause"
battery_floor = 20
lid_closed_awake = false

[dot]
enabled = false
show = "on_move"
size = 9
corner = "bottom_right"
color_on = "#1FB894"
color_paused = "#F5A524"
hide_while_typing = true
hide_fullscreen = true
hide_from_capture = true

[updates]
check = true
```

Unknown keys are kept when the file is written back, so a newer version's settings survive a downgrade.

## Crash safety

Keep-awake requests on all three systems belong to the process and go away if it dies, so a crash can't leave the computer unable to sleep. The one exception is lid-closed mode on macOS (`pmset disablesleep`) and Windows (power plan lid action). For those Fidget writes a small marker file before changing the setting and removes it after restoring; on launch, a marker left behind means the setting is restored first.
