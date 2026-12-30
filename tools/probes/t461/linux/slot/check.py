"""Validate one complete serial transcript of the private Linux guest."""

import re
import sys
from pathlib import Path


def verify(log):
    lines = [line for line in log.splitlines() if line.startswith("slot ")]
    if re.search(r"panicked|BUG:|WARNING:|Oops:|Kernel panic|status=failed", log):
        raise ValueError("guest fault")
    seen = set()

    def take(pattern):
        line = lines.pop(0) if lines else "<missing>"
        match = re.fullmatch("slot " + pattern, line)
        if not match:
            raise ValueError(f"expected {pattern!r}, saw {line!r}")
        return match

    def launch(epoch):
        role = "MetadataShell" if epoch == 2 else "NamespaceClient"
        pid = int(take(f"launch epoch={epoch} pid=([0-9]+) role={role} gated=1 unbound=1")[1])
        if pid <= 1 or pid in seen:
            raise ValueError("invalid or reused peer")
        seen.add(pid)
        if epoch != 4:
            take(f"bound epoch={epoch} unarmed=11")

    def frame(epoch):
        size = 2560 * 24 * 4 if epoch == 2 else 1920 * 512 * 4
        turns = (size + 16 + 65535) // 65536
        take(f"frame epoch={epoch} pixels={size} turns={turns} invalid=6 full=11 stale=116 empty=22")

    def reap(epoch):
        lower = 3 if epoch == 1 else 2
        row = take(f"reaped epoch={epoch} peak=[{lower}-6] memory=([0-9]+) empty=1 events=0")
        if not 0 < int(row[1]) <= 32 << 20:
            raise ValueError("invalid launch peak")

    take(r"guest=6\.18\.71_1 uid=1000 lock=16777216")
    take("admission window=7942144 panel=569344 queue=69632 short=refused")
    launch(1)
    launch(2)
    frame(1)
    frame(2)
    take("stalled concurrent=11 sibling=complete deadline=expired cancelling=1 late=125")
    reap(1)
    take("alias blocked=1 last_release=1 held=3936256")
    launch(3)
    frame(3)
    reap(3)
    take("replacement preserved=1 final=0")
    take("repair positions=60016,65536,96016 cancelled_tail=5520")
    reap(2)
    take("lost_receipt permanent=69632")
    launch(4)
    reap(4)
    take("setup cancelled=4 unbound=1 final=0")
    for epoch, size in [(5, 0), (6, 65536)]:
        launch(epoch)
        reap(epoch)
        take(f"early_exit epoch={epoch} consumed={size} incomplete=1 final=0")
    take("attempts=6 excess=22")
    peaks = take("peaks owner=([0-9]+) parent=([0-9]+) events=0")
    if not (0 < int(peaks[1]) <= 256 << 20 and 0 < int(peaks[2]) <= 512 << 20):
        raise ValueError("invalid group peak")
    take("owner complete")
    take("guest complete")
    if lines:
        raise ValueError("extra rows")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: check.py LOG")
    try:
        verify(Path(sys.argv[1]).read_text())
    except ValueError as err:
        sys.exit(str(err))
    print("Verified six protected fixture launches in one disposable guest")
