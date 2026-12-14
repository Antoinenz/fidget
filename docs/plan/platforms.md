# Platform APIs

What Fidget calls on each system, and what needs a permission. Rows marked "spike" get a small test program in M0 before any app code depends on them.

## Keeping the computer awake

| | macOS | Windows | Linux |
|---|---|---|---|
| Block idle system sleep | `IOPMAssertionCreateWithName(kIOPMAssertionTypePreventUserIdleSystemSleep)` | `SetThreadExecutionState(ES_CONTINUOUS \| ES_SYSTEM_REQUIRED)` | logind `Inhibit("idle:sleep", ..., "block")` |
| Block display sleep | `kIOPMAssertionTypePreventUserIdleDisplaySleep` | add `ES_DISPLAY_REQUIRED` | `org.freedesktop.ScreenSaver.Inhibit`, or `org.gnome.SessionManager.Inhibit` with flags 8 (idle) on GNOME |
| Tell the system the user is active | `IOPMAssertionDeclareUserActivity` every 30 s (Virtual only) | none | none |
| Shows up in | `pmset -g assertions` | `powercfg /requests` | `systemd-inhibit --list` |

The assertions are named "Fidget: <mode>" so they are easy to recognise in those lists.

## Moving the pointer

| | macOS | Windows | Linux X11 | Linux Wayland |
|---|---|---|---|---|
| API | `CGEventCreateMouseEvent` + `CGEventPost` to the HID tap | `SendInput` with `MOUSEEVENTF_MOVE` | XTest `XTestFakeRelativeMotionEvent` | RemoteDesktop portal + libei (`NotifyPointerMotion`), or `/dev/uinput` |
| Permission | Accessibility ("control your computer") | none | none | portal: a consent dialog per session, kept with a restore token where the portal supports it; uinput: user in the `input` group or a udev rule |
| Zero-pixel move resets idle | spike | yes | spike | spike |
| Notes | `CGWarpMouseCursorPosition` moves the pointer without an event and doesn't reset the idle timer, so it's only used to put the pointer back at the end of a session. | `SendInput` is blocked by UIPI for elevated windows in front; the move is then skipped and logged. | | KDE has had portal problems in some setups (a "No such interface" error reported in early 2026). Fidget tries the portal first, with uinput as an advanced fallback that comes with instructions. |

Only Classic and Personified need these. Virtual uses none of them.

## Sleep, display, lid and lock events

See [sleep.md](sleep.md) for the event tables and how each is used.

## Pointer dot

| | macOS | Windows | Linux X11 | Linux Wayland |
|---|---|---|---|---|
| Window | borderless `NSPanel`, `ignoresMouseEvents`, level `.screenSaver`, `canJoinAllSpaces` + `fullScreenAuxiliary` | layered window, `WS_EX_LAYERED \| WS_EX_TRANSPARENT \| WS_EX_TOPMOST \| WS_EX_TOOLWINDOW \| WS_EX_NOACTIVATE` | override-redirect ARGB window with an empty input shape | not possible: no client can position a window at the pointer |
| Follow the pointer | `NSEvent.addGlobalMonitorForEvents(.mouseMoved)` (no permission for mouse events) | `WH_MOUSE_LL` hook | XInput2 raw motion | |
| Hide from capture | `sharingType = .none` (spike: ScreenCaptureKit on recent macOS may ignore it) | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` | not available | |
| Detect full-screen app in front | `NSWorkspace` front app + `CGWindowListCopyWindowInfo` bounds | `SHQueryUserNotificationState` (`QUNS_BUSY`, `QUNS_PRESENTATION_MODE`) | `_NET_WM_STATE_FULLSCREEN` on the active window | |

The dot is drawn once into the window's layer (a filled circle with a 2 px white ring and a soft shadow) and the window is only moved, never redrawn, while the pointer moves.

## Tray and menus

`tray-icon` and `muda` (the crates Tauri uses) give a native `NSStatusItem` and `NSMenu` on macOS, a `Shell_NotifyIcon` icon with a native popup menu on Windows, and a StatusNotifierItem through libappindicator on Linux.

- macOS: the icons are template images, so the system tints them for light and dark menu bars.
- Windows: no template images. Fidget picks a light or dark icon from `SystemUsesLightTheme` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize` and switches when it changes (`WM_SETTINGCHANGE`).
- Linux: StatusNotifierItem needs an extension on GNOME (AppIndicator support). If no tray is available, Fidget opens the settings window at launch and says how to get a tray icon.

## Start at login

| macOS | Windows | Linux |
|---|---|---|
| `SMAppService.mainApp.register()` (macOS 13+) | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` | `~/.config/autostart/fidget.desktop` |

## Global shortcut

`global-hotkey` crate: Carbon `RegisterEventHotKey` on macOS (no permission), `RegisterHotKey` on Windows, `XGrabKey` on X11. On Wayland the GlobalShortcuts portal, where available; otherwise the user binds `fidget toggle` in their desktop's own shortcut settings, and the Settings page shows the command to copy.

## Battery and power source

`starship-battery` crate for level and charging state on all three, plus power-source change notifications (`IOPSNotificationCreateRunLoopSource`, `GUID_ACDC_POWER_SOURCE`, UPower `OnBattery`) so the battery stop doesn't need polling.

## Minimum versions

| macOS | Windows | Linux |
|---|---|---|
| 13 Ventura (for `SMAppService`) | 10 1903 and 11 | systemd-logind, X11 or Wayland; tested on Ubuntu 24.04 GNOME, Fedora KDE, and one wlroots compositor |
