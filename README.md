<div align="center">

<img src="assets/icon-256.png" width="112" height="112" alt="Fidget icon" />

# Fidget

**Keeps your computer awake and your status active, from the menu bar. macOS, Windows and Linux.**

Fidget is new and has only been tested on a Mac so far. Windows and Linux builds pass CI but haven't been run on real machines yet.

<br>

<img src="docs/screenshots/settings-modes.png" width="440" alt="Fidget settings window, Modes page" /> &nbsp; <img src="docs/screenshots/settings-general.png" width="440" alt="Fidget settings window, General page" />

</div>

## What it does

- Three modes. Classic moves the pointer a few pixels and back. Personified moves it in curves and pauses, like a hand. Virtual doesn't touch the pointer and asks the system to stay awake.
- Turns off when you put the computer to sleep yourself, with the menu, the power button or the lid, and doesn't wake it.
- Stays on for 15 minutes to 8 hours, until a time, or until you turn it off.
- Turns off below a battery level, pauses while the screen is locked, and can let the display sleep.
- A global shortcut and a command line (`fidget on --for 2h`).
- One small binary, with installers for each system and built-in updates.

The icon in the menu bar shows the state at a glance: an empty pointer when Fidget is off, a filled one with waves when it's on, and pause bars while the screen is locked. Click it for the menu.

Still to come: a dot next to the pointer that shows Fidget is on, work hours, and triggers (while an app is running, on mains power, on a Wi-Fi network).

## Install

Download the file for your system from [Releases](https://github.com/Antoinenz/fidget/releases):

- macOS: `Fidget-macos-universal.dmg`. The app isn't signed by Apple yet, so the first time, right-click it and choose Open. Classic and Personified need Fidget turned on in System Settings > Privacy & Security > Accessibility.
- Windows: `fidget-setup-windows-x86_64.exe`. It installs for your user only, with no administrator prompt.
- Linux: the `.deb`, or the tarball for other distributions. The tray needs an AppIndicator extension on GNOME.

Fidget checks for updates every few hours. Install one from the menu or from Settings > Updates. `fidget --update` does the same from a terminal. On a Mac, if your account can't write to Applications, macOS asks for an administrator first.

## Command line

```
fidget on --for 2h          turn on for two hours
fidget on --until 17:30     turn on until half past five
fidget on --mode virtual    turn on in Virtual mode
fidget off
fidget status --json
```

The menu bar app must be running. `fidget --help` lists everything.

## Help

[The help page](docs/help.md) covers the modes, what to do when the mouse doesn't move, sleep, updates and where the files are. It's also under Help in Fidget's menu.

Something wrong? [Open an issue](https://github.com/Antoinenz/fidget/issues/new) and attach the log (Settings > About > Show the log).

## Plan

- [Spec](docs/plan/spec.md)
- [UX and UI](docs/plan/ux.md)
- [Sleep detection](docs/plan/sleep.md)
- [Pointer movement](docs/plan/movement.md)
- [Platform APIs](docs/plan/platforms.md)
- [Architecture](docs/plan/architecture.md)
- [Versions, installers and updates](docs/plan/release.md)
- [Roadmap](docs/plan/roadmap.md)
- [Decisions](docs/plan/decisions.md)
- [Test sheet for real laptops](docs/development/sleep-tests.md)
- [Changelog](CHANGELOG.md)

## License

[MIT](LICENSE)
