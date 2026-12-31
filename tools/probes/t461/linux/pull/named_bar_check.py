"""Require each bar's receipt and Session's own word on its end, one test and empty groups."""
from pathlib import Path
import re
import sys

TEST = ("test live_session::metadata_shell::component_session::reconnect_tests::one_output::guest::"
        "guest_a_real_pull_bar_stays_on_its_connectors_output ...")
COMPONENT = "sophia_shell_component schema=1 status="
EXITED = COMPONENT + "process_exited slot=0 connection_epoch=1 exit="
# A failure of any kind belongs in the transcript, so an extra one is refused.
ENDS = ("process_exited ", "process_failed ", "service_failed ")
EXPECTED = [
    "launcher guest=6.18.71_1 uid=1000 lock=67108864",
    "running 1 test",
    TEST,
    EXITED + "success",
    "pull-bar displays=supplied name=HDMI-A-2 output=2 width=800 end=logout",
    EXITED + "success",
    "pull-bar displays=supplied name=pci-b/DP-2 output=2 width=800 end=logout",
    EXITED + "success",
    "pull-bar displays=supplied name=unplugged output=1 width=640 end=logout",
    COMPONENT + "service_failed slot=0 connection_epoch=1 content_grant_epoch=1 "
    "source=bar stage=idle cause=layout",
    # The refused client reports an error, or is stopped before it can.
    EXITED + "refused",
    "pull-bar displays=supplied name=DP-2 refused=ambiguous",
    "test result: ok.",
    "launcher guest complete owner=0 p1=empty p2=empty parent=empty",
]


def verify(log):
    if re.search(r"panicked|BUG:|WARNING:|Oops:|Kernel panic|FAILED|launcher init failed", log):
        raise ValueError("guest fault")
    # libtest can put the first uncaptured line after the test name.
    lines = log.replace(TEST + " ", TEST + "\n").splitlines()
    rows = [line.rstrip() for line in lines
            if line.startswith(("launcher ", "running ", "test ", "pull-bar "))
            or line.startswith(tuple(COMPONENT + end for end in ENDS))]
    rows = [re.sub(r"^(test result: ok\.) 1 passed; 0 failed; 0 ignored; .*", r"\1", row)
            for row in rows]
    if len(rows) == len(EXPECTED):
        refused = EXPECTED.index(EXITED + "refused")
        rows[refused] = re.sub(r"exit=(failure|signal)$", "exit=refused", rows[refused])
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
