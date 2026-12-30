"""Check one complete launch and accounting transcript from the diskless guest."""

import re
import sys
from pathlib import Path


def verify(log):
    if re.search(r"panicked|BUG:|WARNING:|Oops:|Kernel panic|FAILED|slot init failed", log):
        raise ValueError("guest fault")
    lines = [line.rstrip() for line in log.splitlines()
             if line.startswith(("slot ", "test ", "running "))]
    seen = set()

    def take(pattern):
        line = lines.pop(0) if lines else "<missing>"
        match = re.fullmatch(pattern, line)
        if not match:
            raise ValueError(f"expected {pattern!r}, saw {line!r}")
        return match

    take(r"slot guest=6\.18\.71_1 uid=1000 lock=16777216")
    take("running 1 test")
    take(r"test namespace_launch::tests::window_dispatch::guest_fixed_slot_publication \.\.\.")
    take("slot dispatch pool=139264 attempts=6")
    for epoch, case in enumerate(("Current", "Superseded", "Revoked", "Interrupted"), 1):
        claims = 62 if epoch == 4 else 122
        launch = take(f"slot funded epoch={epoch} pid=([0-9]+) resident=7942144 "
                      f"queue=69632 other=refused claims={claims}")
        pid = int(launch[1])
        if pid <= 1 or pid in seen:
            raise ValueError("invalid or reused caller")
        seen.add(pid)
        take(f"slot delivered epoch={epoch} frame=1 serial=1 bytes=3932160 turns=61")
        if epoch == 4:
            take("slot cancelled epoch=4 delivered=0 late=discarded")
        else:
            serial = 3 if epoch == 2 else 4
            take(f"slot delivered epoch={epoch} frame=2 serial={serial} bytes=3932160 turns=61")
        current = 2 if epoch == 1 else 1
        take(f"slot authority case={case} peer=live previous=held current={current}")
        row = take(f"slot receipt epoch={epoch} peak=[4-6] memory=([0-9]+) "
                   "empty=1 alias=blocked retired=1 final=0")
        if not 0 < int(row[1]) <= 32 << 20:
            raise ValueError("launch peak")
    take("slot attempts=6 excess=22")
    peaks = take("slot peaks owner=([0-9]+) parent=([0-9]+) events=0")
    if not (0 < int(peaks[1]) <= 256 << 20 and int(peaks[1]) <= int(peaks[2]) <= 512 << 20):
        raise ValueError("group peak")
    take(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
         r"[0-9]+ filtered out; finished in [0-9.]+s")
    take("slot guest complete")
    if lines:
        raise ValueError("extra rows")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: check_dispatch.py LOG")
    try:
        verify(Path(sys.argv[1]).read_text())
    except ValueError as err:
        sys.exit(str(err))
    print("Verified four authenticated applications and seven complete transfers")
