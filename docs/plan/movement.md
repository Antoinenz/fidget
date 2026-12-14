# Pointer movement

Both moving modes live in `fidget-core` as pure generators. A generator takes the current pointer position, the screen bounds and a random seed, and returns a list of `(delay, dx, dy)` steps. The platform layer only knows how to send one relative move. That split keeps the movement testable without a screen: the tests check paths for edge hits, speed limits and return-to-start.

## Classic

```
every interval ± 10%:
    if user idle < interval: skip
    move (+d, 0); wait one frame (16 ms); move (-d, 0)
```

The "Hide the movement" option sends a single relative move of (0, 0). On Windows `SendInput` with `MOUSEEVENTF_MOVE` and zero deltas resets the idle timer without moving the pointer; the Windows tool Mouse Jiggler calls this "zen jiggle". On X11 `XTestFakeRelativeMotionEvent(0, 0)` should do the same; the M0 spike confirms it. On macOS a posted mouse-moved event at the current position may or may not reset the HID idle time: the spike measures it with `ioreg -c IOHIDSystem | grep HIDIdleTime` before and after. If it doesn't, the option is hidden on macOS.

## Personified

The aim is movement that looks like a person nudging the mouse while reading: not a straight line at constant speed, and not a pattern that repeats.

### When to move

Gaps between moves come from a log-normal distribution with its median set by "How busy" (90 s, 40 s or 15 s) and a spread that gives occasional short gaps and occasional long ones. A gap is cut off at the user's idle threshold so the machine never idles out between moves. About one move in five is a "fidget": two or three tiny moves of 2-10 px in quick succession, the way a hand shifts on a mouse.

### Where to move

- Near the pointer: a target in a box of 200 px around the starting point, at least 30 px away from the current position.
- Anywhere on the screen: a target anywhere on the current screen.
- In both cases the target stays at least 80 px from every screen edge and 150 px from every corner. Hot corners on macOS, the Dock, the Windows taskbar, the top edge used for snap layouts and GNOME's activities corner all sit in those margins.
- With "Return to where it was" on, every third or fourth move heads back to near the starting point, and when the session ends the pointer is put back exactly where it was if the user hasn't touched it since.

### How to move

The path uses the WindMouse model (Benjamin Land's algorithm, also used in several open-source libraries): the pointer is pulled toward the target by a "gravity" force and pushed sideways by a "wind" force that changes randomly, with damping near the target. It gives curved paths that speed up and slow down without needing recorded human data.

Starting values, tuned during M2:

| Parameter | Value |
|---|---|
| Gravity | 9 |
| Wind | 3 |
| Max step | 10-15 px per 8 ms tick, scaled with distance |
| Damping distance | 12 px |

On top of that:

- 15% of moves overshoot the target by 3-8 px and correct back, the way a hand does on longer moves.
- Moves are sent at 125 Hz (every 8 ms), the rate of a typical mouse.
- Total move time follows Fitts's law roughly: longer moves take longer, but not in proportion. 150-600 ms for distances of 30-400 px.
- Sub-pixel positions are accumulated and only whole pixels are sent.

### What it never does

- Click, scroll, drag or press a key.
- Move while the user is moving. If the platform reports user input partway through a move, the move stops where it is.
- Leave the current screen.

## Telling the user's input from Fidget's own

Fidget needs to know when the user last touched the mouse or keyboard, but the system's idle timer also counts the input Fidget sends. The same trick works everywhere: Fidget notes the time of its own last move. Right after that move the system idle time is close to zero and then grows. If the idle time is ever shorter than the time since Fidget's last move, something else made input, which means the user.

| Platform | Idle time from |
|---|---|
| macOS | `HIDIdleTime` on `IOHIDSystem`, or `CGEventSourceSecondsSinceLastEventType` with the HID system state. Neither needs a permission. |
| Windows | `GetLastInputInfo` |
| Linux X11 | the XScreenSaver extension (`XScreenSaverQueryInfo`) |
| Linux Wayland | `ext-idle-notify-v1` where the compositor has it (KDE, wlroots compositors), `org.gnome.Mutter.IdleMonitor` on GNOME |

This avoids an event tap, which on macOS would add an Input Monitoring prompt.
