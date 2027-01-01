"""Require the selected native clients and the single Session test in one guest."""
from pathlib import Path
import json
import re
import sys


FAULT = r"panicked|BUG:|WARNING:|Oops:|Kernel panic|FAILED|teardown orphan|applications init failed"
RESULT = (r"test result: ok\. 1 passed; 0 failed; 0 ignored; 0 measured; "
          r"[0-9]+ filtered out; finished in [0-9.]+s")
SLOT = 4194304
OVERSIZED = [1266, 1396]
DRAWN = [[540, 352], [540, 352], [480, 300]]


def launch(part, name, first, frames, charged):
    """One client. What it was told comes from its own lines, not from the test."""
    start, *own, end = part
    size = "x".join(map(str, first))
    if (start != f"native-size start client={name} first={size}"
            or end != f"native-size end client={name} slot={SLOT} frames={len(frames)} charged={charged}"):
        raise ValueError(f"unexpected launch: {start!r} to {end!r}")
    own = "\n".join(own) + "\n"
    drew = [[int(n) for n in row] for row in re.findall(
        r"^COLOUR frame frame=(\d+) configure=\d+ width=(\d+) height=(\d+) colour=(\d+)$", own, re.M)]
    expected = [[i + 1, *size, min(i, 1)] for i, size in enumerate(frames)]
    if drew != expected or own.count("COLOUR frame ") != len(drew):
        raise ValueError(f"{name} reports the frames {drew}")
    told = [[int(n) for n in row] for row in re.findall(
        r"^COLOUR configure serial=\d+ width=(\d+) height=(\d+) scale=120$", own, re.M)]
    if told != ([frames[0], frames[-1]] if frames else []) or own.count("COLOUR configure ") != len(told):
        raise ValueError(f"{name} was given the sizes {told}")
    # 4 is Budget, and 1 is the answer to the client's own Retire.
    terminal = [line for line in own.splitlines()
                if line.startswith(("COLOUR close", "COLOUR retired"))]
    # The Rust pull client prints just the serial for a requested close.
    reason = " reason=End cause=4"
    if frames:
        reason = " reason=CloseRequested" if name == "colour-c" else ""
    cause = 1 if frames else 4
    if (len(terminal) != 2 or "COLOUR failed" in own
            or not re.fullmatch(rf"COLOUR close serial=\d+{reason}", terminal[0])
            or not re.fullmatch(rf"COLOUR retired window=\d+ cause={cause}", terminal[1])):
        raise ValueError(f"{name} ended with {terminal!r}")


def windows(log):
    if re.search(FAULT, log):
        raise ValueError("guest fault")
    test = "test namespace_launch::tests::window_dispatch::native_size_clients ..."
    lines = [line.rstrip() for line in log.replace(test + " ", test + "\n").splitlines()]
    lines = [line for line in lines if line.startswith(
        ("applications ", "running ", "test ", "native-size ", "COLOUR "))]
    head, tail = lines[:3], lines[-2:]
    if (head != ["applications guest=6.18.71_1 uid=1000 lock=67108864", "running 1 test", test]
            or not re.fullmatch(RESULT, tail[0])
            or tail[1] != "applications guest complete owner=0 "
                          "p1=empty p2=empty p3=empty p4=empty parent=empty"):
        raise ValueError(f"unexpected guest receipts: {head + tail!r}")
    parts = []
    for line in lines[3:-2]:
        if line.startswith("native-size start "):
            parts.append([])
        if not parts:
            raise ValueError(f"line outside a launch: {line!r}")
        parts[-1].append(line)
    names = ["colour-c", "colour-rs"]
    if len(parts) != 4:
        raise ValueError(f"{len(parts)} launches")
    for name, part in zip(names, parts[:2]):
        launch(part, name, DRAWN[0], DRAWN, 765952)
    for name, part in zip(names, parts[2:]):
        launch(part, name, OVERSIZED, [], 0)
    return {"op": "native-windows", "desktop": "disposable", "stopped": True,
            "groups_empty": True, "max_slot_bytes": SLOT, "clients": [
                {"name": name, "initial": "budget", "resize": "preserved", "shrunk": True,
                 "refused_size": OVERSIZED, "frames": DRAWN,
                 "outstanding_bytes": {"initial": 0, "resize": 765952}} for name in names]}


def verify(log, bar=False):
    if re.search(FAULT, log):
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
    if not re.fullmatch(RESULT, rows[-2]):
        raise ValueError(f"unexpected Session result: {rows[-2]!r}")
    if rows[-1] != "applications guest complete owner=0 p1=empty p2=empty p3=empty parent=empty":
        raise ValueError("missing wait or cgroup retirement")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--agent-windows":
        try:
            result = windows(Path(sys.argv[2]).read_text())
        except ValueError as error:
            sys.exit(str(error))
        print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
        sys.exit()
    bar = sys.argv[1:2] == ["--bar"]
    if len(sys.argv) != (3 if bar else 2):
        sys.exit("usage: applications_check.py [--bar|--agent-windows] LOG")
    try:
        verify(Path(sys.argv[-1]).read_text(), bar)
    except ValueError as error:
        sys.exit(str(error))
    print("Verified the selected native clients, the Session result and empty groups")
