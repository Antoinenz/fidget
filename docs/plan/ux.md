# UX and UI

## What other apps do

| App | Platform | What works | What doesn't |
|---|---|---|---|
| Amphetamine | macOS | Every option a power user could want: durations, "until a time", triggers (app running, power, Wi-Fi, IP, battery level), closed-display mode, Drive Alive, cursor movement, end-of-session actions, a remaining-time readout in the menu bar. | The menu is long and nested, and most people only ever use two items in it. Triggers are hard to find and harder to understand. Closed-display mode on Apple silicon needs a helper script and an admin password, and reviews say it doesn't always hold. |
| KeepingYouAwake | macOS | One click toggles. Right-click or Option-click for durations. Small, open source, nothing to learn. | No mouse movement, so chat status still goes idle. Few options. |
| PowerToys Awake | Windows | A clear model: keep using the power plan, keep awake indefinitely, for a time, or until a time. Option to keep the screen on. | Comes inside PowerToys, a large install, to get a small tool. Settings live in the PowerToys window, not near the tray icon. |
| Mouse Jiggler (arkane-systems) | Windows | "Zen jiggle": a zero-pixel move that resets idle without visible movement. Tiny. | Looks dated; needs the .NET runtime; one window with a checkbox and little else. |
| Caffeine (Zhorn) | Windows | Old, small, trusted. | Presses F15 to keep awake, which some apps react to. |
| App Store "Mouse Jiggler" apps | macOS | Some have schedules and a "battery saver". | They charge for a few lines of code and say little about permissions. Several advertise themselves as "undetectable", which Fidget doesn't aim to be. |

What Fidget takes from them:

- One click (or one shortcut) to turn on and off, from KeepingYouAwake.
- Durations, "until a time" and triggers, from Amphetamine, but with triggers kept in Settings and out of the main menu.
- The "how long" model from PowerToys Awake.
- Zen jiggle, as "Hide the movement".
- No key presses, unlike Caffeine.

## Principles

1. The menu is for the things people do every day: turn on, turn off, for how long, which mode. Everything else is in Settings.
2. State should be visible without opening anything: tray icon, remaining time (optional), the pointer dot (optional).
3. Fidget never surprises the user. It never moves the pointer while they're using it, never wakes a computer they put to sleep, and says why when it turns itself off.
4. Ask for a permission only when the user picks something that needs it, and explain it in one sentence first.
5. Native where the user touches the system: tray, menus, notifications, permission prompts. A custom but calm window for Settings.

## Main menu

macOS (light), mid-session, with the "Keep on for" submenu open:

![macOS menu](mockups/menu-mac.png)

Windows (dark), Virtual mode with display sleep allowed:

![Windows menu](mockups/menu-windows.png)

```
● On: Classic                          status, not clickable
  Turns off at 17:30, in 4 h 14 min    or "Until you turn it off", or why it turned off
─────────────────────────────
Turn off / Turn on            ⌥⌘J
Keep on for                    ›     15 min ... 8 h, Until 17:30, Until a time..., Until I turn it off
Mode                           ›     Classic, Personified, Virtual
─────────────────────────────
Let the display sleep                Virtual only; greyed out in the other modes
Show dot by the pointer
─────────────────────────────
Update to 0.1.3                      when an update is out, else "Check for updates…"
Settings...                   ⌘,
Help                                 opens the help page
Quit Fidget                   ⌘Q
```

The version number isn't in the menu; it's in Settings > Updates and About.

- When off, the status line reads "Off" and, if it turned itself off, why: "Turned off when the computer went to sleep", "Turned off at 20% battery".
- Picking a duration while off turns Fidget on for that long. Picking one while on changes the end time.
- Picking a mode while on switches straight away; the session's end time stays.
- If Classic or Personified is picked on macOS without the Accessibility permission, the menu item still switches mode, Fidget stays in Virtual for now, and the status line says "Classic needs permission: open Settings". Settings shows the explanation and a button.
- The remaining time in the macOS menu bar next to the icon is off by default (it takes space); one switch in General.

## Tray icon

Three template icons, drawn on a 22 pt grid to match the weight of system icons:

| Off | On | Paused |
|---|---|---|
| pointer outline, centred | filled pointer up and to the right, with waves off the tip | dimmed pointer with pause bars |

Between off and on, the pointer slides into place and the waves grow out of the tip over five frames, about 200 ms; turning off plays them backwards. Other changes swap the icon straight away.

`scripts/tray-svgs.py` writes the SVGs in `assets/tray/`, and `scripts/build-tray-icons.sh` renders black and white PNGs of each. Windows and Linux pick the colour from the taskbar theme; macOS uses the black ones as template images.

## Settings window

Sidebar with seven pages, five of them built so far (Pointer dot and Schedule come with those features). Fixed size, 720 x 520 pt, not resizable. On macOS the window draws under a see-through title bar, with the traffic lights over the sidebar, and the top strip drags the window. While it's open, the Mac menu bar has Controls (turn on or off, length, mode) and Help menus.

| Page | Contents |
|---|---|
| General | Start at login, start a session when Fidget opens, default duration, shortcut, show remaining time in the menu bar (macOS) |
| Modes | Three cards to pick the mode, with the selected mode's settings underneath |
| Sleep and power | The fixed promise about intentional sleep, after wake, on lock, battery floor, display sleep, lid closed |
| Pointer dot | On/off, show always or on move, colours, size, corner, hide while typing, in full screen, from screen sharing. A live preview. |
| Schedule | Work hours and triggers, each a row with a switch |
| Updates | Check automatically, checks on opening, check now, update button, current version |
| About | Icon, version, licence, link to the repo, the permissions Fidget has |

![Modes page](mockups/settings-modes.png)

![Sleep and power page](mockups/settings-sleep.png)

Settings apply as soon as they change. There is no Save button.

## Pointer dot

![Pointer dot](mockups/pointer-dot.png)

- 9 px circle, 2 px white ring, soft shadow, so it shows up on light and dark backgrounds.
- Sits 14 px right and 14 px below the pointer's hot spot by default, clear of the pointer's own shape and of the text caret.
- A green dot when on, an amber ring when paused, nothing when off.
- By default it shows while the pointer moves and fades out over 300 ms, 2 s after the pointer stops. People notice it when they reach for the mouse, and it doesn't sit on top of what they're reading.
- A short pulse when Fidget moves the pointer itself, only in Personified, so a move the user didn't make has an explanation.

## First run

1. Fidget opens a small welcome window, the only time it shows one unasked:
   - "Fidget lives in the menu bar." with an arrow-style illustration toward the icon (Windows: "in the notification area" plus how to pin it out of the overflow).
   - Mode picker (the three cards), with Virtual selected.
   - "Start Fidget when you log in" switch.
   - "Done".
2. If the user picks Classic or Personified on macOS: one sentence, "To move the pointer, macOS needs you to allow Fidget in Privacy & Security > Accessibility.", and an "Open Accessibility settings" button. Fidget watches for the permission and moves on by itself when it's granted.
3. On Wayland, picking a moving mode shows the portal's own consent dialog the first time a session starts.

## Notifications

Off by default, except for one: the first time Fidget turns itself off for a reason other than a timer (sleep, battery), it posts a notification explaining it and offering to turn such notifications on. After that they follow the setting.

## Accessibility of Fidget itself

- Every control in Settings has a label for screen readers (egui's AccessKit support).
- Full keyboard navigation in Settings.
- The dot's colours are settings, and the state also shows in its shape (solid when on, a ring when paused) for people who can't tell green from amber.
- Respect "reduce motion": no fade or pulse on the dot.

## Visual style

- Accent: teal green, `#12857A` in light mode and `#3CC9A9` in dark mode, the same family as the app icon.
- Type: the system font at the system's default size (13 pt on macOS, 14 px Segoe UI on Windows).
- Corners 10 px on groups, 6 px on controls. Hairline borders, no heavy shadows inside the window.
- Copy follows [the writing guide](../development/writing.md).

The mockups are HTML in `docs/plan/mockups/`, rendered with `scripts/render-mockups.sh`.
