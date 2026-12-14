# Fidget: spec

Fidget keeps a computer awake and looking active, from the menu bar on macOS and the notification area on Windows and Linux. It is one small Rust binary with no runtime to install.

This is the plan for 1.0. The milestones in [roadmap.md](roadmap.md) say what comes first.

## Who it is for

People whose computer, screen or chat status goes idle while they are still at the desk: reading a long document, watching a build, following a meeting on another screen, or leaving a download running. Some of them want the screen to stay on. Some only want the machine not to sleep. Some want their status in Teams or Slack to stay green. The three modes cover those cases.

## Modes

Every mode holds the operating system's "don't idle-sleep" request while it is on. The modes differ in what else they do.

### Classic

Moves the pointer a few pixels and back on a fixed beat.

| Setting | Default | Range |
|---|---|---|
| Distance | 4 px | 1-50 px |
| Every | 60 s | 5 s - 10 min |
| Direction | Left and right | Left and right, up and down, small square |
| Hide the movement | Off | On sends a relative move of 0 px, which resets the idle timer without the pointer moving. Windows and X11 only; see [platforms.md](platforms.md). |

The move and the return happen within one frame (about 16 ms), so the pointer doesn't appear to jump.

### Personified

Moves the pointer the way a hand would: a curved path with speed that rises and falls, a small overshoot and correction now and then, and pauses of uneven length between moves. Details are in [movement.md](movement.md).

| Setting | Default | Range |
|---|---|---|
| How busy | Medium | Calm, medium, busy (average gap of 90 s, 40 s, 15 s) |
| Area | Near the pointer | Near the pointer (a 200 px box around where it was), anywhere on the current screen |
| Return to where it was | On | Off lets the pointer drift |

Personified never clicks, scrolls or presses keys. It keeps away from screen edges and corners, so it can't trigger hot corners, show the Dock or taskbar, or start a window snap.

### Virtual

Doesn't touch the pointer. It holds the system's keep-awake requests (system sleep and, unless the user lets it sleep, display sleep) and on macOS also tells the system the user is active every 30 s. Virtual needs no permissions on any platform, so it is the mode Fidget starts in on first run.

Whether Virtual keeps a chat app's status active depends on how that app measures idle time. macOS: to be tested against Teams and Slack in the M0 spike. Windows: it won't, because those apps read the last-input time and Virtual sends no input. The Modes page says so in one line under Virtual.

### Rules shared by Classic and Personified

- Fidget only moves the pointer after the user has been idle for at least the interval. If the user moves the mouse or types, Fidget waits. It never fights the user's hand.
- No input is sent while the screen is locked, while the display is off, or in the 10 s after the computer wakes.
- If the pointer is on a different screen from the last move, the next move happens on that screen.
- The interval gets a small random spread (plus or minus 10% in Classic), so the beat doesn't line up exactly with other timers.

## Sessions

A session is one stretch of time Fidget is on.

Starting a session:

- Click the tray icon on Windows, or pick "Turn on" from the menu on macOS and Linux.
- The global shortcut (default Option-Command-J on macOS, Ctrl+Alt+J elsewhere).
- "Keep on for" with a duration: 15 min, 30 min, 1 h, 2 h, 4 h, 8 h, until a time of day, or until turned off.
- `fidget on --for 2h --mode virtual` from a terminal.
- A schedule or a trigger (see below).

Ending a session happens when the duration runs out, when the user turns it off, or on one of the stop conditions below. When a session ends on its own (timer, battery, schedule), Fidget shows a notification saying why, if notifications are on. When the user ends it, there is no notification.

## Sleep and power

This is the part that has to be right every time. The full design is in [sleep.md](sleep.md).

Fidget only blocks sleep that comes from the computer being idle. When the user asks for sleep (the Sleep menu item, the power button, closing the lid, a sleep shortcut, or turning the display off with a shortcut), Fidget turns off at once, releases every keep-awake request, sends no further input, and doesn't wake the computer. This behaviour can't be turned off.

| Setting | Default | Options |
|---|---|---|
| After the computer wakes | Stay off | Stay off, turn back on |
| When the screen locks | Pause until unlocked | Pause until unlocked, turn off, keep going (Virtual only) |
| Turn off below this battery level | 20% | Off, 5-50%. Only while on battery. |
| Let the display sleep | Off | Virtual only. The other modes move the pointer, which wakes the display. |
| Stay awake with the lid closed | Off | See below |

### Lid closed

By default closing the lid counts as asking for sleep. "Stay awake with the lid closed" changes that for the length of a session, for people who run a laptop shut on a desk or in a bag during a download. It needs:

- macOS: `pmset disablesleep 1` through a small privileged helper, which asks for an administrator password once. Fidget turns the built-in display off when the lid closes and restores the setting when the session ends or the app quits, and on next launch if it crashed.
- Windows: the lid action of the active power plan set to "Do nothing" for the session and put back afterwards.
- Linux: a `handle-lid-switch` block inhibitor through logind, which most desktops allow without a password.

It always turns off below the battery threshold, and the setting shows a short warning about heat when the laptop is in a bag.

## Pointer dot

A small dot next to the pointer, so the user can tell at a glance that Fidget is on without looking at the menu bar.

| Setting | Default | Options |
|---|---|---|
| Show the dot | Off | On, off. Also in the main menu. |
| Show it | When the pointer moves | Always, when the pointer moves (fades out 2 s after it stops) |
| Colour | Green when on, amber when paused | Any colour for each state |
| Size | 9 px | 6-16 px |
| Position | Bottom right of the pointer | Any corner |
| Hide while typing | On | |
| Hide in full-screen apps | On | |
| Hide from screen sharing and recordings | On | Where the system allows it |

The dot is a small click-through window that never takes focus. It isn't available on Wayland, because Wayland doesn't let an app place a window at the pointer (the setting says so and is disabled there).

## Schedule and triggers

These start and stop sessions without a click. Each can be on or off, and they combine: Fidget is on while any active trigger says so, unless a stop condition applies.

- Work hours: days of the week and a time range, for example Mon-Fri 08:30-17:30.
- While a chosen app is running, or only while it is in front.
- While on mains power.
- While connected to a chosen Wi-Fi network.
- While an external display is connected.
- While a download or copy is running: any process writing to disk or network above a threshold for more than a minute. This one comes last; see the roadmap.

A manual "Turn off" wins over triggers until the trigger's condition next changes. That stops a trigger from switching Fidget straight back on.

## App behaviour

- Runs as a menu bar or tray app with no Dock or taskbar entry. The settings window does appear in the Dock and taskbar while it is open, so it can be found.
- Start at login: off by default, asked on first run.
- Start a session when the app opens: off by default.
- Only one copy runs. Opening it again opens the settings window of the running copy.
- The tray icon has three states: off (outline), on (filled with motion marks) and paused (dimmed). Optionally the remaining time is shown next to it on macOS.
- On Windows a left click turns Fidget on or off and a right click opens the menu, which is the convention there. On macOS any click opens the menu. On Linux most trays only support a menu, so it opens the menu.
- All settings live in one TOML file: `~/Library/Application Support/Fidget/settings.toml`, `%APPDATA%\Fidget\settings.toml`, `~/.config/fidget/settings.toml`.

## Command line

The same binary takes commands. If the app is running, they are sent to it over a local socket; if not, `on` starts it.

```
fidget on [--for 2h | --until 17:30] [--mode classic|personified|virtual]
fidget off
fidget status            # one line, or --json
fidget toggle
fidget --version
fidget --update          # check and install the latest release
```

## Updates and versions

- Version numbers follow SemVer (`0.y.z` until 1.0). The version is in the menu footer, the About page and `fidget --version`.
- Fidget checks GitHub Releases once a day (can be turned off), downloads a new version in the background, checks its signature, and shows "Restart to update" in the menu. It never restarts on its own while a session is running.
- Installs from a package manager (deb, rpm, Homebrew, winget) leave updating to that package manager and hide the update settings.

Details in [release.md](release.md).

## Size and resource targets

| Measure | Target |
|---|---|
| Download | under 6 MB per platform |
| Memory, settings window closed | under 20 MB |
| Memory, settings window open | under 70 MB, given back when it closes |
| CPU while on | no measurable use between moves; timers, not polling |
| Wake-ups | one per interval, plus pointer events only while the dot is shown |

## Not in 1.0

- Clicking, scrolling or key presses of any kind.
- Hiding Fidget from other software, or anything aimed at defeating employer monitoring tools. Fidget sends ordinary input through the normal system APIs.
- A hardware dongle mode.
- Mobile apps.
