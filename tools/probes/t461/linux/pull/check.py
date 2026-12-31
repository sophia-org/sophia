"""Check one complete launch and accounting transcript from the diskless guest."""

import re
import sys
from pathlib import Path


def verify(log, peers=False):
    if re.search(r"panicked|BUG:|WARNING:|Oops:|Kernel panic|FAILED|pull init failed", log):
        raise ValueError("guest fault")
    lines = [line.rstrip() for line in log.splitlines()
             if line.startswith(("pull ", "slot ", "limit ", "test ", "running "))]
    seen = set()

    def take(pattern):
        line = lines.pop(0) if lines else "<missing>"
        match = re.fullmatch(pattern, line)
        if not match:
            raise ValueError(f"expected {pattern!r}, saw {line!r}")
        return match

    take(r"pull guest=6\.18\.71_1 uid=1000 lock=67108864")
    take("running 1 test")
    take(r"test namespace_launch::tests::window_dispatch::guest_pull_publication \.\.\.")
    take("pull dispatch attempts=6")

    def application(epoch, case):
        launch = take(f"pull funded epoch={epoch} pid=([0-9]+) helper=([0-9]+) "
                      "resident=11808768 queue=3936256")
        for pid in map(int, launch.groups()):
            if pid <= 1 or pid in seen:
                raise ValueError("invalid or reused caller")
            seen.add(pid)
        take(f"pull delivered epoch={epoch} frame=1 serial=1 bytes=3932160")
        take(f"pull settled epoch={epoch} frame=1 sequence=3 reason=None")
        if epoch in (4, 6):
            take(f"pull stopped epoch={epoch} frame=2 dispatched=1 published=0")
        if epoch == 4:
            take(r"pull sibling epoch=4 before=stopped version=9P2000\.L after=stopped")
            if peers:
                for index, peer in enumerate(("pull-c", "pull-rs"), 1):
                    take(f"pull protected leaf=s{index} waited=1 empty=1 custody=withdrawn")
                    take("pull sdk frames=2 retained=false")
                    take(f"pull overlap held=4 peer=/usr/bin/{peer} frames=2 refunded=1")
            application(5, "Neighbour")
            take("slot overlap held=4 neighbour=5 retired=5 remaining=11808768")
            take("pull cancelled epoch=4 published=0")
        elif epoch == 6:
            row = take("pull timeout epoch=6 deadline_ms=2000 late_us=([0-9]+) visits=([0-9]+) published=0")
            if int(row[1]) >= 500000 or not 1 <= int(row[2]) <= 256:
                raise ValueError("quiet deadline")
        else:
            serial = 3 if epoch == 2 else 4
            take(f"pull delivered epoch={epoch} frame=2 serial={serial} bytes=3932160")
        if epoch == 2:
            take("pull settled epoch=2 frame=2 sequence=6 reason=Cancelled")
        if epoch in (1, 5):
            take(f"pull settled epoch={epoch} frame=2 sequence=6 reason=None")
            take(f"slot reuse epoch={epoch} frame=3 held=1 refused=busy")
        if epoch == 5:
            take("slot shared epoch=5 parent=23617536")
        current = 2 if epoch in (1, 5) else 1
        take(f"slot authority case={case} peer=live previous=held current={current}")
        take(f"limit launch group=/cg/lab/p{epoch} peer={launch[1]} waited=1 empty=1")
        take(f"pull reader epoch={epoch} reaped=1 frame=1 charge=3936256")
        # Monitor, application and libtest thread. No slot writer thread.
        row = take(f"pull receipt epoch={epoch} peak=[3-6] memory=([0-9]+) empty=1 final=0")
        if not 0 < int(row[1]) <= 32 << 20:
            raise ValueError("launch peak")
    for epoch, case in [(1, "Current"), (2, "Superseded"), (3, "Revoked"),
                        (4, "Interrupted"), (6, "Silent")]:
        application(epoch, case)
    peaks = take("slot peaks owner=([0-9]+) parent=([0-9]+) events=0")
    if not (0 < int(peaks[1]) <= 256 << 20 and int(peaks[1]) <= int(peaks[2]) <= 512 << 20):
        raise ValueError("group peak")
    take(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
         r"[0-9]+ filtered out; finished in [0-9.]+s")
    take("pull guest complete")
    if lines:
        raise ValueError("extra rows")


if __name__ == "__main__":
    if len(sys.argv) < 2 or sys.argv[2:] not in ([], ["--peers"]):
        sys.exit("usage: check.py LOG [--peers]")
    try:
        verify(Path(sys.argv[1]).read_text(), bool(sys.argv[2:]))
    except ValueError as err:
        sys.exit(str(err))
    print("Verified six authenticated applications and ten complete transfers")
