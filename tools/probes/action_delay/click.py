#!/usr/bin/env python3
"""Click one point repeatedly in a test session and record each release.

This makes a real kernel input device. Use it only in a disposable guest, or
in an isolated test session on a VT of its own, never on a personal desktop, a
greeter or an authentication prompt. It refuses to run outside a guest booted
with a sophia.*=disposable argument unless --isolated-session says otherwise,
and it stops when the named VT leaves the foreground.

The device comes from niltempus's tools/probes/uinput_desktop.py; put that
directory on PYTHONPATH. Session needs a flat pointer profile and scale 1.
Start this before Session.
"""

import argparse
from pathlib import Path
import random
import re
import time


def point(text):
    x, y = map(int, text.split(","))
    return x, y


def record(fields, usec):
    print(f"action_delay {fields} monotonic_usec={usec}", flush=True)


def usec():
    return time.monotonic_ns() // 1000


def go(desktop, size, target):
    """Park in the nearest corner, then take steps too small to accelerate."""
    left = []
    for place, extent in zip(target, size):
        far = place * 2 > extent
        left.append(place - (extent - 1) if far else place)
    for _ in range(3):
        desktop.move(*(3000 if part < 0 else -3000 for part in left))
    while any(left):
        step = [max(-4, min(4, part)) for part in left]
        desktop.move(*step)
        left = [part - done for part, done in zip(left, step)]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--vt", required=True)
    parser.add_argument("--size", type=point, required=True, help="output size, W,H")
    parser.add_argument("--at", type=point, required=True, help="the point to measure, X,Y")
    parser.add_argument("--open", type=point, help="click here once first, X,Y")
    parser.add_argument("--clicks", type=int, required=True)
    parser.add_argument("--gap", type=float, nargs=2, required=True, metavar=("LOW", "HIGH"))
    parser.add_argument("--settle", type=float, default=12, help="seconds Session needs to start")
    parser.add_argument("--quiet", type=float, default=0, help="seconds to watch without clicking")
    parser.add_argument("--isolated-session", action="store_true",
                        help="the VT holds a test session and nobody's own desktop")
    options = parser.parse_args()
    if not options.isolated_session and not re.search(r"\bsophia\.\w+=disposable\b", Path("/proc/cmdline").read_text()):
        parser.error("this is not a disposable guest")
    import uinput_desktop
    with uinput_desktop.Desktop(options.vt, interval=0.004) as desktop:
        left = uinput_desktop.BUTTONS["left"]
        record("event=device", usec())
        time.sleep(options.settle)
        if options.open:
            go(desktop, options.size, options.open)
            desktop.click()
            time.sleep(2)
        go(desktop, options.size, options.at)
        time.sleep(1)
        if options.quiet:
            record("event=quiet_start", usec())
            time.sleep(options.quiet)
            record("event=quiet_end", usec())
        for number in range(1, options.clicks + 1):
            desktop.press(left)
            time.sleep(0.03)
            before = usec()
            desktop.release(left)
            record(f"event=release number={number}", before)
            time.sleep(random.uniform(*options.gap))
        record("event=finished", usec())


if __name__ == "__main__":
    main()
