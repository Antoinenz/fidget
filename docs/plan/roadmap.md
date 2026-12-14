# Roadmap

Each milestone ends with a release, so installers and the updater exist from the first one.

## Where it stands (2026-12-15)

Released so far: 0.1.0 to 0.1.3, all on 2026-12-15 (see the [changelog](../../CHANGELOG.md)). Built ahead of the milestone order below: the engine with all three modes, sessions, intentional sleep detection, lock and battery handling; the platform layer for macOS, Windows and Linux; the tray menu with Help, the animated tray icon, shortcut, start at login, notifications, command line, settings window and welcome page, and the Mac menu bar while settings is open; the updater, which asks for an administrator on a Mac when it has to; a help page; CI on all three systems; packaging and the release workflow.

Tested on a Mac only: Virtual mode holds the right assertions, the command line drives the app, the settings window works. Not yet tested: pointer moves with the Accessibility permission, sleep and lid events on a real laptop, and anything on Windows or Linux beyond CI. The spikes in M0 are still the way to check those. Not started: the pointer dot, schedule and triggers, lid-closed mode.

## M0: skeleton and spikes

- Workspace, CI (fmt, clippy, test, writing check on all three systems), release workflow, signing key, updater: copied from Tagsort.
- App shell: winit event loop, tray icon with the three states, native menu, a settings window that opens and closes and gives its memory back.
- Spikes, each a small binary in `spikes/` with its results written into this plan:
  - macOS: log every sleep, wake, display and lid message on an Apple silicon MacBook in all the ways sleep can start (menu, power button, lid, Ctrl-Shift-Eject, `pmset sleepnow`), on battery and on power.
  - macOS: does a posted zero-pixel move reset `HIDIdleTime`? Does `IOPMAssertionDeclareUserActivity` keep Teams and Slack active?
  - Windows: on a Modern Standby laptop, check that `GUID_CONSOLE_DISPLAY_STATE` arrives before standby on power button and lid, and that a `SendInput` after it does turn the screen on (so the guard is needed).
  - Windows: zero-pixel `SendInput` resets `GetLastInputInfo` and keeps Teams active.
  - Linux: logind delay lock + `PrepareForSleep`; XTest relative move; RemoteDesktop portal + libei on GNOME and KDE, with and without a restore token.
  - Pointer dot window on all three, plus capture exclusion on macOS 15+ and Windows 11.
- Memory and CPU measured for the shell against the targets in the spec.

## M1: Virtual mode, sessions and sleep (0.1.0)

- Session state machine with durations, "until a time", turn on/off, shortcut.
- Virtual mode on all three systems, with and without display sleep.
- Intentional sleep detection and the "after wake" and "on lock" settings, from [sleep.md](sleep.md).
- Battery floor.
- Settings file; General and Sleep and power pages.
- First-run window, start at login.
- `docs/development/sleep-tests.md` written and run on three laptops.
- Release 0.1.0 with installers and the updater.

## M2: moving modes (0.2.0)

- Classic, with "Hide the movement" where it works.
- Personified with the WindMouse path, edge margins and return to start.
- User idle detection so Fidget never moves the pointer under the user's hand.
- Accessibility permission flow on macOS; portal and uinput on Wayland.
- Modes page.

## M3: pointer dot and polish (0.3.0)

- Pointer dot on macOS, Windows and X11, with all its settings and the live preview.
- Remaining time in the macOS menu bar.
- Notifications.
- Command line and single instance.
- Updates and About pages.

## M4: schedule and triggers (0.4.0)

- Work hours.
- App running / app in front, on mains power, Wi-Fi network, external display.
- Lid-closed mode with the macOS helper, the Windows power plan change, and the Linux inhibitor, plus crash recovery.

## M5: 1.0

- Download/copy trigger.
- Translations: the strings are in one file from M1, so this is mostly adding languages.
- Homebrew cask and winget.
- Signing decided for macOS and Windows (see [release.md](release.md)).
- 1.0 checklist: sleep test sheet passes on three laptops, no known bug where Fidget moves the pointer under the user or wakes a sleeping machine, memory targets met, README screenshots from the real app.
