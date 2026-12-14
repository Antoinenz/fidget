# Test sheet

The checks below need a real laptop, so CI can't run them. Run the whole sheet before a release that changes the engine or the platform code, and write the result in the release's pull request or commit message.

Before starting, turn on Fidget's log: it's in the settings folder (`fidget.log`). Each step says what to look for there or on screen.

## Every system

Set Fidget to Virtual, then:

| # | Do this | Expect |
|---|---|---|
| 1 | Turn on, leave the laptop alone past its idle sleep time | It stays awake. The display stays on. |
| 2 | Same, with "Let the display sleep" on | The display turns off, the computer stays awake (music keeps playing). |
| 3 | Turn on, then sleep from the system menu | It sleeps within a few seconds. On wake, Fidget is off ("Turned off when the computer went to sleep"). |
| 4 | Turn on, then press the power button | Same as 3. |
| 5 | Turn on, then close the lid (no external display) | Same as 3, with the lid reason. |
| 6 | Turn on, lock the screen | Menu shows "Paused". Unlock: it's on again. |
| 7 | Set the battery level to 5% above the current one, unplug | It turns off within a minute. |
| 8 | Turn on for 15 minutes | It turns off at the time shown in the menu. |
| 9 | Set "After the computer wakes" to "Turn back on", repeat 3 | It's on again after wake. |
| 10 | Quit Fidget while on | The computer sleeps on its usual idle timer again. |

Then set Classic and Personified in turn and repeat 1, 3 and 5, plus:

| # | Do this | Expect |
|---|---|---|
| 11 | Turn on, watch the pointer | Classic: moves a few pixels and back every interval. Personified: drifts in curves with pauses, never near the screen edges. |
| 12 | Move the mouse while Fidget is moving it | Fidget stops that move straight away and waits until you've been idle again. |
| 13 | Turn on, open Teams or Slack, leave for 15 minutes | Status stays active. |
| 14 | Classic with "Hide the movement" on | The pointer doesn't visibly move; 1 and 13 still pass. |

## macOS

- A new copy asks for Accessibility the first time a moving mode is turned on. Until it's allowed, the menu shows "Allow pointer moves…" and Virtual mode still works.
- Check 3 with each way to sleep: Apple menu, power button, lid, Ctrl-Shift-Eject (display only: Fidget should turn off only if it isn't letting the display sleep), and `pmset sleepnow` in Terminal.
- `pmset -g assertions` lists Fidget's assertions while on, and none after it turns off.

## Windows

- On a Modern Standby laptop (most from 2020 on), check 4 and 5 with the screen turning off first: the screen must stay off.
- `powercfg /requests` lists Fidget under SYSTEM (and DISPLAY unless the display may sleep) while on.
- Run the installer, then the uninstaller: start at login is removed.

## Linux

- GNOME on Wayland and KDE on X11 at least.
- `systemd-inhibit --list` shows Fidget's idle inhibitor while on, and its sleep delay lock all the time.
- On Wayland, the moving modes need `/dev/uinput` access; the menu says so when it's missing.
