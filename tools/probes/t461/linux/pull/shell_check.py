"""Require one independent, complete libtest transcript per SDK in the guest."""
import re
import sys
from pathlib import Path

TEST = "shell_component_connections::panel::tests::progress::peers::sdk_pull_frames"


def verify(console):
    if re.search(r"panicked|FAILED|BUG:|WARNING:|Oops:|Kernel panic|pull shell failed", console):
        raise ValueError("guest failure")
    # With --nocapture, libtest may leave the first output on its test-name line.
    prefix = f"test {TEST} ... "
    lines = []
    for line in console.splitlines():
        if line.startswith(prefix):
            lines.append(prefix.rstrip())
            line = line[len(prefix):]
        if line.startswith(("pull shell", "pull sdk", "pull protected", "test ", "running ", "ok")):
            lines.append(line.rstrip())
    rows = iter(lines)

    def take(pattern):
        row = next(rows, "<missing>")
        match = re.fullmatch(pattern, row)
        if not match:
            raise ValueError(f"expected {pattern!r}, got {row!r}")
        return match

    take(r"pull shell guest=6\.18\.71_1")
    for sdk in ("c", "rs"):
        take(f"pull shell start={sdk} uid=1000 gid=1000 peer=/usr/bin/pull-{sdk}")
        take("running 1 test")
        take(re.escape(prefix.rstrip()))
        take("pull sdk sources=16 total=32 bytes=67108864 unarmed=refunded")
        for index, frames in enumerate((120, 200, 50, 2), 1):
            take(f"pull protected leaf=s{index} waited=1 empty=1 custody=withdrawn")
            retained = "true" if frames == 2 else "false"
            take(f"pull sdk frames={frames} retained={retained}")
        take("pull protected leaf=s5 waited=1 empty=1 custody=withdrawn")
        take("pull sdk killed=9 held=20 source=charged retired=0")
        take("ok")
        result = take(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
                      r"([0-9]+) filtered out; finished in [0-9.]+s")
        if sdk == "c":
            filtered = result[1]
        elif filtered != result[1]:
            raise ValueError("different libtest inventories")
        end = take(f"pull shell done={sdk} tasks=([0-9]+) bytes=([0-9]+) empty=1 events=0")
        if not (3 <= int(end[1]) <= 32 and 0 < int(end[2]) <= 256 << 20):
            raise ValueError(f"{sdk} guest budget")
    take("pull shell complete")
    if next(rows, None) is not None:
        raise ValueError("extra guest records")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: shell_check.py CONSOLE")
    try:
        verify(Path(sys.argv[1]).read_text())
    except ValueError as error:
        sys.exit(str(error))
    print("Verified C and Rust pull guests, one test and four frame receipts and one producer death each")
