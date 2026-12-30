"""Require the selected native clients and the single Session test in one guest."""
from pathlib import Path
import re
import sys


def verify(log, bar=False):
    if re.search(r"panicked|BUG:|WARNING:|Oops:|Kernel panic|FAILED|teardown orphan|applications init failed", log):
        raise ValueError("guest fault")
    test = "test namespace_launch::tests::window_dispatch::native_colour_clients ..."
    if bar:
        test = ("test shell_component_processes::authentication::tests::"
                "native_bar_guest::authenticated_bar ...")
    # libtest can put the first uncaptured application line after the test name.
    lines = log.replace(test + " ", test + "\n").splitlines()
    rows = [line.rstrip() for line in lines if line.startswith(
        ("applications ", "running ", "test ", "native-colour client=", "native-bar "))]
    expected = [
        "applications guest=6.18.71_1 uid=1000 lock=67108864",
        "running 1 test",
        test,
        "native-colour client=colour-c frames=2 retired=1 source=765952",
        "native-colour client=colour-rs frames=2 retired=1 source=765952",
        "native-colour client=focus frames=2 retired=1 source=765952",
    ]
    if bar:
        picture = [
            "native-bar revision=19 protected=1",
            "native-bar allocation=1920x24",
            "native-bar generation=1 bytes=184320 prepared=1 presented=1",
            "native-bar generation=2 bytes=184320 prepared=1 presented=1",
        ]
        expected[3:] = (picture + ["native-bar graceful=1"] + picture
                        + ["native-bar revoked=1", "native-bar reaped=1"])
        if log.count("lom_shell_shutdown schema=1 reason=signal") != 1:
            raise ValueError("missing or duplicate signal exit")
    if len(rows) != len(expected) + 2:
        raise ValueError(f"missing or extra receipts: {rows!r}")
    if rows[:-2] != expected:
        raise ValueError(f"unexpected application receipts: {rows[:-2]!r}")
    if not re.fullmatch(r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
                        r"[0-9]+ filtered out; finished in [0-9.]+s", rows[-2]):
        raise ValueError(f"unexpected Session result: {rows[-2]!r}")
    if rows[-1] != "applications guest complete owner=0 p1=empty p2=empty p3=empty parent=empty":
        raise ValueError("missing wait or cgroup retirement")


if __name__ == "__main__":
    bar = sys.argv[1:2] == ["--bar"]
    if len(sys.argv) != (3 if bar else 2):
        sys.exit("usage: applications_check.py [--bar] LOG")
    try:
        verify(Path(sys.argv[-1]).read_text(), bar)
    except ValueError as error:
        sys.exit(str(error))
    print("Verified the selected native clients, the Session result and empty groups")
