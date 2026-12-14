#!/usr/bin/env python3
"""Writes assets/tray/*.svg: the off, on and paused icons, plus the frames
of the move between off and on. Off has the pointer alone in the middle; on
moves it up and to the right and grows the waves out of its tip.

Run scripts/build-tray-icons.sh afterwards to render the PNGs."""

import math
import pathlib

OUT = pathlib.Path(__file__).resolve().parent.parent / "assets" / "tray"
STEPS = 5  # frames between off and on

# The pointer outline, relative to its tip.
POINTER = [(0, 0), (0, 10.2), (2.53, 7.8), (4.33, 11.76), (5.76, 11.16), (3.96, 7.33), (7.2, 7.33)]
ON_TIP = (10.2, 7.4)
# Off: the pointer's box centred in the 22 x 22 icon.
OFF_TIP = ((22 - 7.2) / 2, (22 - 11.76) / 2)
WAVE_AXIS = -22.2  # degrees; at right angles to the pointer
WAVE_SPAN = 30.0
WAVE_RADII = (3.1, 5.6)


def head(body: str) -> str:
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 22 22" '
        f'width="22" height="22">{body}</svg>'
    )


def pointer(tip, fill: str, extra: str = "") -> str:
    pts = " L".join(f"{tip[0] + x:.2f},{tip[1] + y:.2f}" for x, y in POINTER)
    width = "1.3" if fill == "none" else "1"
    return (
        f'<path d="M{pts} Z" fill="{fill}"{extra} stroke="#000" '
        f'stroke-width="{width}" stroke-linejoin="round"/>'
    )


def arc(c, r, mid) -> str:
    a0 = math.radians(mid - WAVE_SPAN)
    a1 = math.radians(mid + WAVE_SPAN)
    x0, y0 = c[0] + r * math.cos(a0), c[1] + r * math.sin(a0)
    x1, y1 = c[0] + r * math.cos(a1), c[1] + r * math.sin(a1)
    return f'<path d="M{x0:.2f},{y0:.2f} A{r:.2f},{r:.2f} 0 0 1 {x1:.2f},{y1:.2f}"/>'


def waves(tip, grow: float) -> str:
    """grow runs from 0 (no waves) to 1 (full waves)."""
    if grow <= 0:
        return ""
    paths = []
    for i, r in enumerate(WAVE_RADII):
        # The outer wave starts a little later than the inner one.
        g = min(1.0, max(0.0, (grow - 0.25 * i) / (1 - 0.25 * i)))
        if g <= 0:
            continue
        for mid in (WAVE_AXIS, WAVE_AXIS + 180):
            paths.append((g, arc(tip, r * (0.55 + 0.45 * g), mid)))
    return "".join(
        f'<g fill="none" stroke="#000" stroke-width="1.4" stroke-linecap="round" '
        f'stroke-opacity="{g:.2f}">{p}</g>'
        for g, p in paths
    )


def ease(t: float) -> float:
    return 1 - (1 - t) ** 3


def frame(t: float) -> str:
    """t = 0 is off, t = 1 is on."""
    e = ease(t)
    tip = (OFF_TIP[0] + (ON_TIP[0] - OFF_TIP[0]) * e, OFF_TIP[1] + (ON_TIP[1] - OFF_TIP[1]) * e)
    fill = "none" if t == 0 else "#000"
    extra = "" if t in (0, 1) else f' fill-opacity="{t:.2f}"'
    return head(pointer(tip, fill, extra) + waves(tip, max(0.0, (t - 0.3) / 0.7)))


def main() -> None:
    (OUT / "off.svg").write_text(frame(0))
    (OUT / "on.svg").write_text(frame(1))
    for i in range(1, STEPS + 1):
        (OUT / f"step-{i}.svg").write_text(frame(i / (STEPS + 1)))
    bars = (
        '<g fill="#000"><rect x="2.6" y="6.4" width="1.8" height="6" rx="0.6"/>'
        '<rect x="5.4" y="6.4" width="1.8" height="6" rx="0.6"/></g>'
    )
    (OUT / "paused.svg").write_text(head(pointer(ON_TIP, "#000", ' fill-opacity="0.45"') + bars))
    print(f"wrote {STEPS + 3} tray svgs")


if __name__ == "__main__":
    main()
