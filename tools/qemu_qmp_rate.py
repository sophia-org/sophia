#!/usr/bin/env python3
"""Send pointer motion or wheel notches at a fixed rate through QMP.

Prints what was actually sent, so a comparison never assumes the rate it
asked for. Deadlines are absolute: a late send does not shift the later ones.
"""

import sys
import time

sys.dont_write_bytecode = True

from qemu_qmp_type import QmpClient, fail


def event(kind: str, index: int):
    """One device frame. Both kinds alternate direction, so neither drifts."""
    if kind == "motion":
        value = 3 if index % 2 == 0 else -3
        return [{"type": "rel", "data": {"axis": "x", "value": value}}]
    name = "wheel-up" if index % 2 == 0 else "wheel-down"
    return [
        {"type": "btn", "data": {"down": down, "button": name}}
        for down in (True, False)
    ]


def send(socket_path: str, kind: str, hertz: int, seconds: int):
    count = hertz * seconds
    late = 0.0
    with QmpClient(socket_path) as qmp:
        start = time.monotonic()
        for index in range(count):
            due = start + index / hertz
            now = time.monotonic()
            if now < due:
                time.sleep(due - now)
            else:
                late = max(late, now - due)
            qmp.execute("input-send-event", {"events": event(kind, index)})
        elapsed = time.monotonic() - start
    return (
        f"qemu_qmp_rate kind={kind} requested_hz={hertz} sent={count} "
        f"elapsed_ms={elapsed * 1000:.0f} achieved_hz={count / elapsed:.1f} "
        f"max_late_ms={late * 1000:.1f}"
    )


def main():
    if len(sys.argv) != 5 or sys.argv[2] not in ("motion", "wheel"):
        fail("usage: qemu_qmp_rate.py QMP_SOCKET motion|wheel HERTZ SECONDS")
    try:
        hertz, seconds = int(sys.argv[3]), int(sys.argv[4])
    except ValueError:
        fail("HERTZ and SECONDS must be integers")
    if not 1 <= hertz <= 1000 or not 1 <= seconds <= 120:
        fail("HERTZ must be 1-1000 and SECONDS 1-120")
    print(send(sys.argv[1], sys.argv[2], hertz, seconds))


if __name__ == "__main__":
    main()
