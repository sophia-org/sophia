"""Require two openings in one Bemenu process, one in a fresh process, the single Session test and empty groups."""
from pathlib import Path
import re
import sys


def verify(log):
    if re.search(r"panicked|BUG:|WARNING:|Oops:|Kernel panic|FAILED|launcher init failed", log):
        raise ValueError("guest fault")
    test = ("test live_session::metadata_shell::content::native_service::native_launcher_guest::"
            "guest_bemenu_opens_draws_and_exits ...")
    # libtest can put the first uncaptured line after the test name.
    lines = log.replace(test + " ", test + "\n").splitlines()
    rows = [line.rstrip() for line in lines if line.startswith(
        ("launcher ", "running ", "test ", "native-launcher leaf="))]
    if len(rows) != 10:
        raise ValueError(f"missing or extra receipts: {rows!r}")
    if rows[:3] != ["launcher guest=6.18.71_1 uid=1000 lock=67108864", "running 1 test", test]:
        raise ValueError(f"unexpected start: {rows[:3]!r}")
    pictures = set()
    for row, (leaf, opening) in zip(rows[3:5] + rows[6:7], (("p1", 1), ("p1", 2), ("p2", 1))):
        shown = re.fullmatch(rf"native-launcher leaf={leaf} opening={opening} "
                             r"first=([0-9a-f]{16}) second=([0-9a-f]{16})", row)
        if not shown:
            raise ValueError(f"unexpected opening: {row!r}")
        pictures.add(shown.groups())
    if len(pictures) != 1:
        raise ValueError(f"openings differ: {pictures!r}")
    # Logout must reap the client without waking it with a wire error.
    if rows[5] != "native-launcher leaf=p1 end=logout orphan=false":
        raise ValueError(f"unexpected end: {rows[5]!r}")
    if not re.fullmatch(r"native-launcher leaf=p2 end=stopped orphan=(true|false)", rows[7]):
        raise ValueError(f"unexpected end: {rows[7]!r}")
    if "bemenu_native status=stopped result=0" not in lines[:lines.index(rows[5])]:
        raise ValueError("no clean Bemenu exit")
    if not re.fullmatch(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
                        r"[0-9]+ filtered out; finished in [0-9.]+s", rows[8]):
        raise ValueError(f"unexpected Session result: {rows[8]!r}")
    if rows[9] != "launcher guest complete owner=0 p1=empty p2=empty parent=empty":
        raise ValueError("missing wait or cgroup retirement")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: launcher_check.py LOG")
    try:
        verify(Path(sys.argv[1]).read_text())
    except ValueError as error:
        sys.exit(str(error))
    print("Verified three Bemenu openings in two processes, the Session result and empty groups")
