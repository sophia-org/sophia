#!/usr/bin/env python3
"""Check only the ordinary Linux path. Exit zero never qualifies a host."""

import argparse
import os
from pathlib import Path
import platform
import subprocess
import sys
import tempfile

SIZES = {8294400: 50_000_000, 33177600: 100_000_000}
FRAMES = 64
TESTS = ("size-fixed", "pages-fixed", "read-no-fault", "peer-cannot-block",
         "reader-cannot-write", "release")


def check(text, route):
    """Require every copy, in order, and both post-exit comparisons."""
    lines = iter(text.splitlines())
    if next(lines, "") != "route " + route:
        raise ValueError("missing or wrong route")
    peaks = {}
    for size, limit in SIZES.items():
        times = []
        for number in range(1, FRAMES + 1):
            row = next(lines, "").split()
            if len(row) != 5 or row[:3] != ["copy", str(size), str(number)]:
                raise ValueError(f"expected {size} frame {number}")
            wall, cpu = map(int, row[3:])
            if wall <= 0 or cpu < 0 or wall > limit:
                raise ValueError(f"{size} frame {number} wall={wall} cpu={cpu} limit={limit} ns")
            times.append(wall)
        if next(lines, "") != f"complete {size}":
            raise ValueError(f"missing final comparison for {size}")
        peaks[size] = max(times)
    if next(lines, None) is not None:
        raise ValueError("unexpected extra output")
    return peaks


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("route", choices=("fixture", "dmabuf"))
    args = parser.parse_args()
    print(platform.platform(), flush=True)
    try:
        with tempfile.TemporaryDirectory() as directory:
            exe = Path(directory) / "copy"
            subprocess.run([os.environ.get("CC", "cc"), "-O2", "-std=c11", "-Wall",
                            "-Wextra", "-Werror", Path(__file__).with_name("copy.c"),
                            "-o", exe], check=True, timeout=30)
            with tempfile.TemporaryFile(mode="w+") as output:
                try:
                    subprocess.run([exe, args.route], stdout=output, check=True, timeout=60)
                finally:
                    output.seek(0)
                    text = output.read()
                    print(text, end="", flush=True)
            peaks = check(text, args.route)
            for size, peak in peaks.items():
                print(f"ordinary {args.route} bytes={size} copies={FRAMES} max_ns={peak}")
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"ordinary {args.route} FAILED {error}", file=sys.stderr)
        return 1
    finally:
        for name in TESTS:
            print(f"storage-{name} qualification NOT RUN")
        print("Linux NOT QUALIFIED")
    print(f"ordinary {args.route} OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
