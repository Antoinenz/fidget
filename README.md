<div align="center">

<img src="assets/icon-256.png" width="112" height="112" alt="Fidget icon" />

# Fidget

**Keeps your computer awake and your status active, from the menu bar. macOS, Windows and Linux.**

Fidget is in the planning stage. Nothing is released yet. The images below are mockups.

<br>

<img src="docs/screenshots/menu-mockup.png" width="420" alt="Fidget menu on macOS (mockup)" /> &nbsp; <img src="docs/screenshots/settings-mockup.png" width="360" alt="Fidget settings window (mockup)" />

</div>

## What it will do

- Three modes. Classic moves the pointer a few pixels and back. Personified moves it in curves and pauses, like a hand. Virtual doesn't touch the pointer and asks the system to stay awake.
- Turns off when you put the computer to sleep yourself, with the menu, the power button or the lid, and doesn't wake it.
- Stays on for 15 minutes to 8 hours, until a time, or until you turn it off.
- Turns off below a battery level, pauses while the screen is locked, and can let the display sleep.
- An optional dot next to the pointer shows that it's on.
- Work hours and triggers: while an app is running, on mains power, on a Wi-Fi network.
- A global shortcut and a command line (`fidget on --for 2h`).
- One small native binary, with installers for each system and built-in updates.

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

## License

[MIT](LICENSE)
