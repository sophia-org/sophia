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
    take("slot controls short=refused supplied_backing=incomplete charged=0")

    def application(epoch, case):
        claims = 63 if epoch in (4, 6) else 122
        launch = take(f"slot funded epoch={epoch} pid=([0-9]+) resident=7942144 "
                      f"queue=69632 other=refused claims={claims}")
        pid = int(launch[1])
        if pid <= 1 or pid in seen:
            raise ValueError("invalid or reused caller")
        seen.add(pid)
        take(f"slot delivered epoch={epoch} frame=1 serial=1 bytes=3932160 turns=61")
        if epoch in (4, 6):
            take(f"slot prefix epoch={epoch} frame=2 bytes=65536 published=0")
        if epoch == 4:
            take(r"slot sibling epoch=4 before=copying version=9P2000\.L after=copying")
            application(5, "Neighbour")
            take("slot overlap held=4 neighbour=5 retired=5 remaining=7942144")
            take("slot cancelled epoch=4 published=0 late=discarded")
        elif epoch == 6:
            row = take("slot timeout epoch=6 deadline_ms=2000 late_us=([0-9]+) visits=([0-9]+) published=0")
            if int(row[1]) >= 500000 or not 1 <= int(row[2]) <= 256:
                raise ValueError("quiet deadline")
        else:
            serial = 3 if epoch == 2 else 4
            take(f"slot delivered epoch={epoch} frame=2 serial={serial} bytes=3932160 turns=61")
        if epoch in (1, 5):
            take(f"slot reuse epoch={epoch} frame=3 held=1 refused=busy")
        if epoch == 5:
            take("slot shared epoch=5 parent=15884288")
        current = 2 if epoch in (1, 5) else 1
        take(f"slot authority case={case} peer=live previous=held current={current}")
        if epoch == 6:
            take("slot suffix epoch=6 after=closed result=cancelled")
        held = int(epoch == 4)
        ready = 62 if epoch in (4, 6) else 122
        take(f"slot service epoch={epoch} ready={ready} observed={ready} held={held} idle=quiet")
        take(f"slot reader epoch={epoch} retired=1 frame=1 charge=3936256")
        row = take(f"slot receipt epoch={epoch} peak=[4-6] memory=([0-9]+) "
                   "empty=1 alias=blocked retired=1 final=0")
        if not 0 < int(row[1]) <= 32 << 20:
            raise ValueError("launch peak")
    for epoch, case in [(1, "Current"), (2, "Superseded"), (3, "Revoked"),
                        (4, "Interrupted"), (6, "Silent")]:
        application(epoch, case)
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
    print("Verified six authenticated applications and ten complete transfers")
