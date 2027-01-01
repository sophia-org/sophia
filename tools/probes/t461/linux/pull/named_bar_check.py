"""Require each bar's receipt and Session's own word on its end, one test and empty groups."""
from pathlib import Path
import json
import re
import sys

TESTS = "test live_session::metadata_shell::component_session::reconnect_tests::one_output::guest::"
TEST = TESTS + "guest_a_real_pull_bar_stays_on_its_connectors_output ..."
AGENT_TEST = TESTS + "guest_an_agent_asks_for_a_bar_on_two_outputs ..."
COMPONENT = "sophia_shell_component schema=1 status="
EXITED = COMPONENT + "process_exited slot=0 connection_epoch=1 exit="
# A failure of any kind belongs in the transcript, so an extra one is refused.
END = re.compile(re.escape(COMPONENT) + r"(process_exited|start_refused|\w+_failed)\b")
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


THICKNESS = 24


def agent_bar(sizes, layout):
    """The receipts that a desktop of these sizes must give, and the JSON for its caller."""
    (aw, ah), (bw, bh) = sizes
    bx, by = (aw, 0) if layout == "horizontal" else (0, ah)
    full = {1: (0, 0, aw, ah), 2: (bx, by, bw, bh)}
    less = {n: (x, y + THICKNESS, w, h - THICKNESS) for n, (x, y, w, h) in full.items()}
    text = lambda rect: ",".join(map(str, rect))
    fields = lambda rect: dict(zip(("x", "y", "width", "height"), rect))
    bars, placements = {}, []
    for requested, connector, n in (("HDMI-A-2", "HDMI-A-2", 2), ("unplugged", "DP-2", 1)):
        other = 3 - n
        width = full[n][2]
        bars[n] = (f"agent-bar requested={requested} output={n} primary=1 revision=20 "
                   f"bar={width}x{THICKNESS} work_area={text(less[n])} "
                   f"other_work_area={text(full[other])} flips=1")
        placements.append({
            "output": n, "width": width, "reserved": THICKNESS, "requested": requested,
            "connector": connector, "primary": 1, "work_area": fields(less[n]), "supplied_flips": 1,
            "other": {"output": other, "reserved": 0, "work_area": fields(full[other])}})
    expected = [
        "launcher guest=6.18.71_1 uid=1000 lock=67108864",
        "running 1 test",
        AGENT_TEST,
        bars[2],
        EXITED + "success",
        bars[1],
        "agent-bar lost=2 bar_on=1 kept",
        EXITED + "success",
        COMPONENT + "service_failed slot=0 connection_epoch=1 content_grant_epoch=1 "
        "source=bar stage=idle cause=output_removed",
        # Session closes the connection, then sends SIGTERM. Either can reach it first.
        EXITED + "stopped",
        "agent-bar lost=2 bar_on=2 disconnected",
        "test result: ok.",
        "launcher guest complete owner=0 p1=empty p2=empty parent=empty",
    ]
    result = {
        "op": "bar", "desktop": "disposable", "stopped": True, "groups_empty": True,
        "layout": layout,
        "outputs": [{"id": n, "width": w, "height": h} for n, (w, h) in enumerate(sizes, 1)],
        "revision": 20, "output_bindings": "unavailable", "placements": placements,
        "loss": {"output": 2, "bar_on_1": "kept", "bar_on_2": "disconnected"}}
    return expected, result


def verify(log, test=TEST, expected=EXPECTED):
    if re.search(r"panicked|BUG:|WARNING:|Oops:|Kernel panic|FAILED|launcher init failed", log):
        raise ValueError("guest fault")
    # libtest can put the first uncaptured line after the test name.
    lines = log.replace(test + " ", test + "\n").splitlines()
    rows = [line.rstrip() for line in lines
            if line.startswith(("launcher ", "running ", "test ", "pull-bar ", "agent-bar ",
                                "bar-matrix "))
            or END.match(line)]
    rows = [re.sub(r"^(test result: ok\.) 1 passed; 0 failed; 0 ignored; .*", r"\1", row)
            for row in rows]
    if len(rows) == len(expected):
        for end, allowed in (("refused", "failure|signal"), ("stopped", "success|failure|signal")):
            if EXITED + end in expected:
                at = expected.index(EXITED + end)
                rows[at] = re.sub(rf"exit=({allowed})$", f"exit={end}", rows[at])
    if rows != expected:
        raise ValueError(f"unexpected receipts: {rows!r}")


if __name__ == "__main__":
    agent = len(sys.argv) == 6 and sys.argv[2] == "--agent-bar"
    if len(sys.argv) != 2 and not agent:
        sys.exit("usage: named_bar_check.py LOG [--agent-bar WxH WxH horizontal|vertical]")
    try:
        log = Path(sys.argv[1]).read_text()
        if agent:
            sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[3:5]]
            expected, result = agent_bar(sizes, sys.argv[5])
            verify(log, AGENT_TEST, expected)
        else:
            verify(log)
    except ValueError as error:
        sys.exit(str(error))
    if agent:
        print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
    else:
        print("Verified four pull bar launches on supplied displays, the Session result and empty groups")
