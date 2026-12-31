"""Require one pull bar per connector case, the single Session test and empty groups."""
from pathlib import Path
import re
import sys

TEST = ("test live_session::metadata_shell::component_session::reconnect_tests::one_output::guest::"
        "guest_a_real_pull_bar_stays_on_its_connectors_output ...")
EXPECTED = [
    "launcher guest=6.18.71_1 uid=1000 lock=67108864",
    "running 1 test",
    TEST,
    "pull-bar displays=supplied name=HDMI-A-2 output=2 width=800 end=logout",
    "pull-bar displays=supplied name=pci-b/DP-2 output=2 width=800 end=logout",
    "pull-bar displays=supplied name=unplugged output=1 width=640 end=logout",
    "pull-bar displays=supplied name=DP-2 refused=ambiguous end=logout",
    "test result: ok.",
    "launcher guest complete owner=0 p1=empty p2=empty parent=empty",
]


def verify(log):
    if re.search(r"panicked|BUG:|WARNING:|Oops:|Kernel panic|FAILED|launcher init failed", log):
        raise ValueError("guest fault")
    # libtest can put the first uncaptured line after the test name.
    lines = log.replace(TEST + " ", TEST + "\n").splitlines()
    rows = [line.rstrip() for line in lines
            if line.startswith(("launcher ", "running ", "test ", "pull-bar "))]
    rows = [re.sub(r"^(test result: ok\.) 1 passed; 0 failed; 0 ignored; .*", r"\1", row)
            for row in rows]
    if rows != EXPECTED:
        raise ValueError(f"unexpected receipts: {rows!r}")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("usage: named_bar_check.py LOG")
    try:
        verify(Path(sys.argv[1]).read_text())
    except ValueError as error:
        sys.exit(str(error))
    print("Verified four pull bar launches on supplied displays, the Session result and empty groups")
