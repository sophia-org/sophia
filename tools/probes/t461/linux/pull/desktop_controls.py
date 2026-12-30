"""Replay immutable boot results and independently break the pressure ordering."""
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path
import re
import sys

from desktop_check import pressure, require, samples, verify, verify_log


def rejected(log, role, marker):
    fake = f"sophia_pixel_pressure role={role} state=normal headroom_bytes=1\n"
    bad = log.replace(marker, fake + marker, 1)
    try:
        with redirect_stdout(StringIO()):
            pressure(bad, "boot", "session", samples(bad))
    except ValueError as error:
        require(str(error) == "boot premature normal", f"unexpected refusal {error}")
        print("Rejected", role, "premature normal before", marker)
        return
    raise ValueError("premature normal passed")


def focus_controls(folder):
    with redirect_stdout(StringIO()):
        verify(folder, "focus")
    log = folder / "console"
    first, rest = log.read_text().split("desktop refocus first\n")
    frame = re.search(r"COLOUR frame frame=(\d+) .* colour=2", rest)[1]
    for label, pattern, change in [
        ("offscreen", r"x=9 y=33 width=626 height=758 focused=true", "x=-1263 y=33 width=626 height=758 focused=true"),
        ("wrong lease", r"(COLOUR input serial=\d+ lease=)\d+ colour=2", r"\g<1>999 colour=2"),
        ("wrong release", rf"(COLOUR released frame={frame} slot=1 generation=)\d+", r"\g<1>999"),
        ("no presentation", r"sophia_live_session_present schema=4 status=retired", "removed"),
        ("late", r"COLOUR input serial=", "sophia_window_allocation_publisher schema=1 status=stopped\nCOLOUR input serial="),
        ("lost client", r"desktop member=native/p1 ", "removed "),
    ]:
        bad, count = re.subn(pattern, change, rest)
        require(count, f"missing control {label}")
        changed = first + "desktop refocus first\n" + bad
        try:
            with redirect_stdout(StringIO()):
                verify_log(folder, "focus", changed)
        except ValueError as error:
            print("Rejected", label, error)
        else:
            raise ValueError(f"accepted {label}")


if __name__ == "__main__":
    series = Path(sys.argv[1])
    original = (series/"4-boot-session/console").read_text()
    with redirect_stdout(StringIO()):
        pressure(original, "boot", "session", samples(original))
    for role in ["shell", "native"]:
        for marker in ["desktop boot handshake observed", "desktop pressure boot lifted"]:
            rejected(original, role, marker)
    logs = sorted(series.glob("*/console"))
    require(len(logs) == 6, "incomplete series")
    for file in logs:
        mode = file.parent.name.split("-", 1)[1]
        with redirect_stdout(StringIO()):
            verify(file.parent, mode)
        print("Verified", file.parent.name)
    if len(sys.argv) == 3:
        focus_controls(Path(sys.argv[2]))
