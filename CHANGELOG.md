# Changelog

## 0.1.6

- On a Mac, **Allow mouse movement…** now works when System Settings already shows Fidget switched on but the entry is for an older build. Fidget clears the old entry and asks again, so you only switch it on once more. Switching the old entry off and on didn't help.
- The scroll bar in Settings runs down the edge of the window instead of over the page.

## 0.1.5

- Settings > Updates checks when you open it and has an **Update to…** button. Before, it told you to update from the menu even when the menu had nothing to offer.
- The menu has **Check for updates…**, and Fidget looks for updates every six hours instead of once a day.
- If an update fails to install, Fidget says so instead of showing "Updating…" forever.

## 0.1.4

- On a Mac, the Accessibility permission now carries over to later updates. Earlier versions lost it on every update, while System Settings still showed Fidget switched on. After installing 0.1.4, remove Fidget from the Accessibility list and allow it once more; that's the last time.
- Only one copy of Fidget runs at a time, even if the first one can't be reached.
- After an update on Windows, the new copy waits for the old one to quit instead of handing over to it.

## 0.1.3

- The menu bar icon sits in the middle when Fidget is off, and moves into place with its waves when it turns on.
- No version number in the tray menu. It's still on the About page.
- On a Mac, the settings window runs right up under the title bar.
- The mode cards are all the same height, scroll bars are thinner and only show when you scroll, and the text is easier to read.

## 0.1.2

- On a Mac, updates work from an account that can't write to Applications: macOS asks for an administrator, with Touch ID where it can.
- While the settings window is open, the Mac menu bar has Controls (turn on or off, pick a length or a mode) and Help.
- Help in the tray menu and on the About page, with a new [help page](docs/help.md).

## 0.1.1

- The first move comes a few seconds after you turn Fidget on, so you can see it working. After that, moves keep their usual gaps.
- The settings window uses the system font.
- New icon: the waves now come off the tip of the pointer.
- Shorter wording all round.
- The log says why a move stopped, which helps when Personified seems to do nothing.

## 0.1.0

First version. Untested on Windows and Linux beyond building, so reports are welcome.

- Three modes. Classic moves the pointer a few pixels and back on a fixed beat. Personified drifts it in curves with pauses. Virtual leaves the pointer alone and asks the system to stay awake.
- Turn on for a set time, until a time of day, or until you turn it off, from the menu, a shortcut or the command line.
- Turns off when you put the computer to sleep yourself, and doesn't wake it.
- Pauses while the screen is locked, and turns off below a battery level you choose.
- Settings window with a welcome page, start at login, notifications, and updates checked once a day.
- `fidget on`, `off`, `toggle`, `status`, `settings` and `quit` from a terminal.
