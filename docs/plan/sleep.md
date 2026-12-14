# Telling intentional sleep from idle sleep

The promise: Fidget blocks the sleep that comes from nobody touching the computer. Any other sleep is something the user asked for, and Fidget gets out of the way and stays out of the way until the computer is awake again.

There are two ways to get this wrong.

1. Fidget keeps running through a sleep and sends input during a dark wake, a Power Nap or Windows Modern Standby, which turns the screen on in a bag.
2. Fidget turns off on an event that wasn't the user asking for sleep, such as the display dimming, and the user comes back to a locked machine and an away status.

## The rule

While a session holds its keep-awake requests, idle sleep can't happen. So any sleep that starts while a session is on was not idle sleep: it came from the user, the lid, a low battery or heat. Fidget treats all of those the same way.

The same holds for the display in Classic, Personified and in Virtual with display sleep blocked: if the display turns off while Fidget is asking for it to stay on, someone turned it off on purpose.

When Fidget sees one of these, it:

1. Stops the movement timer and drops any queued move.
2. Releases every keep-awake request it holds.
3. Records why (`slept`, `display_off`, `lid_closed`), so the menu can say "Turned off when the computer went to sleep".
4. Ignores timers and triggers until the system reports a full wake with the user present.

After the wake, "After the computer wakes" decides what happens. The default is "Stay off". "Turn back on" waits for real input from the user after the wake, then 10 s more, before sending anything.

## Events per platform

### macOS

| Event | Source | Meaning |
|---|---|---|
| `kIOMessageCanSystemSleep` | `IORegisterForSystemPower` | Idle sleep is about to start. Shouldn't arrive while our assertion is held; if it does, veto with `IOCancelPowerChange` and log it. |
| `kIOMessageSystemWillSleep` without a `CanSystemSleep` before it | same | Forced sleep: Apple menu, power button, lid, low battery, `pmset sleepnow`. Turn off, then `IOAllowPowerChange` straight away so sleep isn't delayed. |
| `NSWorkspaceScreensDidSleepNotification` while our display assertion is held | NSWorkspace | User turned the display off (Ctrl-Shift-Eject, Ctrl-Shift-Power, hot corner set to "Put display to sleep"). Turn off. |
| `AppleClamshellState` becomes true | `IOPMrootDomain` in the I/O Registry | Lid closed. Turn off unless lid-closed mode is on. |
| `kIOMessageSystemHasPoweredOn` / `NSWorkspaceDidWakeNotification` | both | Full wake. Dark wakes don't send the NSWorkspace notification, which is why Fidget waits for it. |
| `com.apple.screenIsLocked` / `screenIsUnlocked` | distributed notification centre | Lock state, for the "When the screen locks" setting. |

Apple's QA1340 is the reference for the first two rows. Forum reports say the order of sleep messages on battery differs between some MacBook models, so the M0 spike logs every message with a timestamp on at least two machines (Apple silicon and Intel if one is around) before the logic is written.

### Windows

| Event | Source | Meaning |
|---|---|---|
| `PBT_APMSUSPEND` | `WM_POWERBROADCAST` to a hidden window | S3 or hibernate is starting. Turn off. |
| `GUID_CONSOLE_DISPLAY_STATE` = off (0) while we hold `ES_DISPLAY_REQUIRED` | `RegisterPowerSettingNotification` | Display turned off on purpose. On Modern Standby laptops this is the power button or the lid, and it is the only signal before the machine drops into standby. Turn off. |
| `GUID_CONSOLE_DISPLAY_STATE` = dim (2) | same | Lock screen about to time out. Not a sleep request; pause input. |
| `GUID_LIDSWITCH_STATE_CHANGE` = 0 | same | Lid closed. Turn off unless lid-closed mode is on. |
| `WTS_SESSION_LOCK` / `WTS_SESSION_UNLOCK` | `WTSRegisterSessionNotification` | Lock state. |
| `PBT_APMRESUMEAUTOMATIC` then user input | `WM_POWERBROADCAST` | Wake. Wait for real input before treating the user as present. |

Modern Standby needs the most care. The system enters it as soon as the display goes off, and Microsoft lists user input as a source that turns the display back on. A `SendInput` call at the wrong moment would light the screen inside a bag. So on Windows the input path checks the display state before every move as well as on events.

With Virtual and "Let the display sleep" on, display-off is expected and is not a sleep request. In that case Fidget keeps holding `ES_SYSTEM_REQUIRED` and relies on `PBT_APMSUSPEND` and the lid event. Modern Standby with the display off and a system-required request held stays in a low-power "awake with screen off" state, which is what the user asked for.

### Linux

| Event | Source | Meaning |
|---|---|---|
| `PrepareForSleep(true)` | `org.freedesktop.login1.Manager` | Sleep starting from any cause. Our idle inhibitor doesn't block user-requested sleep, so any sleep that reaches this point was asked for. Turn off. |
| `PrepareForSleep(false)` | same | Woke up. |
| `LidClosed` property changes to true | `org.freedesktop.login1.Manager` | Lid closed. |
| `Lock` / `Unlock` signals, `LockedHint` | `org.freedesktop.login1.Session` | Lock state. Also `org.freedesktop.ScreenSaver.ActiveChanged` on desktops that use it. |
| DPMS off | X11 DPMS extension; on Wayland, `org.gnome.Mutter.DisplayConfig` `PowerSaveMode` or KDE's equivalent | Display turned off. Best effort. |

Fidget takes a `sleep` delay inhibitor at start-up and releases it when `PrepareForSleep(true)` arrives, after turning off. Watching the signal without a delay lock is racy, according to systemd's own documentation; the delay lock gives Fidget up to `InhibitDelayMaxSec` (5 s by default) to stop cleanly. It retakes the delay lock on `PrepareForSleep(false)`.

## State machine

```
            turn on / trigger
   Off ─────────────────────────▶ On
    ▲                              │
    │ user turns off, timer,       │ screen locks (pause setting)
    │ battery, schedule            ▼
    │                            Paused ── unlock ──▶ On
    │
    │      sleep, display off,
    │      lid closed
    └──────── Suspended ◀────────── On / Paused
                  │
                  │ full wake + "turn back on" + user input + 10 s
                  └───────────────────────────────────────▶ On
```

`Suspended` looks like `Off` in the menu, with a line saying why. The difference is only that "Turn back on" can bring it back.

## Tests

- Unit tests for the state machine with a fake event source: every row in the tables above, in every state.
- A manual test sheet in `docs/development/sleep-tests.md` (written in M1), run before each release on a MacBook, a Windows laptop with Modern Standby, and a Linux laptop: Sleep from the menu, power button, lid, display-off shortcut, low battery (simulated), lock, and wake with and without "Turn back on". Each run checks that the screen stays dark in a closed bag for 10 minutes: the laptop's own power log (`pmset -g log`, `powercfg /sleepstudy`, `journalctl -b -u systemd-logind`) shows no display-on while closed.
