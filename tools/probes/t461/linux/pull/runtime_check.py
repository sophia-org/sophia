"""Check the private runtime receipt in order. CPU is descriptive, never a threshold."""
import re
import sys
from pathlib import Path


def expected(height=None):
    yield "pull guest=6.18.71_1 uid=1000 lock=16777216"
    if height is None:
        yield from controls()
    else:
        yield from timing(height)
    for name in ("owner", "helpers"):
        yield f"pull group name={name} peak=[0-9]+ events=0"
    yield "pull guest complete"


def timing(height):
    if height not in (24,512):
        raise ValueError("unexpected height")
    for i, hz in enumerate((0,60),11):
        yield (f"pull timing h={height} hz={hz} target=component warm=120 measured=2000 jobs=2000 "
               f"complete=2000 bytes={height*7680*2000} reads={2000 if height == 24 else 8000} "
               r"wall_us=[1-9][0-9]* owner_ns=[1-9][0-9]* helper_us=[1-9][0-9]* "
               r"combined_ns=[1-9][0-9]* late_start=[0-9]+ missed=[0-9]+ late_check=[0-9]+")
        yield (f"pull idle h={height} hz={hz} polls=4 wakes=0 "
               r"wall_us=[1-9][0-9]* owner_ns=[0-9]+ helper_us=0")
        yield reap(i,height)


def controls():
    yield "pull backing short=refused unregistered=refused"
    for index, height in enumerate((24, 512), 1):
        size = height * 7680
        rows = min(height, 64)
        reads = 2 * ((size + 1048575) // 1048576) + rows
        yield f"pull repair h={height} short=refused held=busy jobs=3 bytes={2*size+rows*256} reads={reads}"
        yield reap(index, height)
    yield reap(3, 512)
    yield "pull hostile rewrite=1 punch=1 immutable=2"
    for height in (24, 512):
        yield (f"pull pressure h={height} high=[1-9][0-9]* bytes=[1-9][0-9]* "
               f"stopped=1 images=2 held={height * 7680 + 4096} final=0")
    yield reap(4, 512)
    yield reap(5, 24)
    yield "pull stopped sibling=1 timeout=1 published=0"
    yield reap(6, 24)
    yield "pull cancelled inflight=1"
    for index, (height, hz) in enumerate(((24, 0), (512, 0), (24, 60), (512, 60)), 7):
        size = height * 7680
        reads = 24 * ((size + 1048575) // 1048576)
        yield (f"pull work h={height} hz={hz} frames=24 jobs=24 bytes={24*size} reads={reads}"
               r" wall_us=[1-9][0-9]* owner_us=[0-9]+ helper_us=[0-9]+")
        yield reap(index, height)
def reap(index, height):
    return f"pull reap id={index} reader={height*7680+4096} final=0"


def check(log, height=None):
    if re.search(r"panicked|panic|Oops:|BUG:|WARNING:|failed|out of memory", log, re.I):
        raise ValueError("guest failure")
    lines = [s for s in log.splitlines() if s.startswith("pull ")]
    for pattern, line in zip(expected(height), lines, strict=True):
        if not re.fullmatch(pattern, line):
            raise ValueError(f"wanted {pattern!r}, got {line!r}")


        if line.startswith("pull pressure "):
            values = dict(word.split("=") for word in line.split()[2:])
            if not (8 << 20) < int(values["bytes"]) <= (32 << 20):
                raise ValueError("pressure outside expected range")
        if line.startswith(("pull timing ", "pull idle ")):
            values = dict(word.split("=") for word in line.split()[2:])
            if line.startswith("pull idle "):
                if int(values["wall_us"]) < 1_000_000:
                    raise ValueError("short idle")
                continue
            if int(values["combined_ns"]) != int(values["owner_ns"]) + 1000 * int(values["helper_us"]):
                raise ValueError("CPU sum")
            start, missed, checked = (int(values[k]) for k in ("late_start","missed","late_check"))
            if not start <= missed <= checked <= 2000:
                raise ValueError("cadence counts")
            if values["hz"] == "0" and checked:
                raise ValueError("burst cadence")
            if values["hz"] == "60" and int(values["wall_us"]) < 1999*1_000_000//60:
                raise ValueError("short paced sample")


if __name__ == "__main__":
    height = int(sys.argv[2]) if len(sys.argv) == 3 else None
    check(Path(sys.argv[1]).read_text(), height)
    if height is None:
        print("Verified twelve intake retirements, two repairs, mutation, pressure, stop, cancellation and four work samples")
    else:
        print(f"Verified Component 1920x{height} receiver timing and settlement")
