"""Judge one run of the bar matrix in which an older one-output bar loses its output.

Same arguments as bar_matrix_check.py, with a legacy profile. The neighbour of the bar
comes, changes its mode, goes and returns first, and the bar must not notice.
"""
from pathlib import Path
import json
import re
import sys

from bar_matrix_check import CLIENTS, MATRIX, PROFILES, TEST, legacy, whole
from named_bar_check import COMPONENT, EXITED, THICKNESS, verify

CASES = ["m32", "m33"]
# Each step of the first launch, and what output 2 is then: absent, its mode over 1 or over 2.
STEPS = [("alone", None), ("added", 1), ("resized", 2), ("removed", None), ("returned", 1)]
# Values of a drag run from 0 to this, as Session grants it.
AXIS = 256
LOST = (COMPONENT + "service_failed slot=0 connection_epoch=1 content_grant_epoch=1 "
        "source=bar stage=idle cause=output_removed")
EXITED_AGAIN = EXITED.replace("connection_epoch=1", "connection_epoch=2")


def slider(width):
    """Where a click is on the slider, which is the middle half of the bar, and its width."""
    return width // 2 // 2, width // 2


def says(sizes):
    """What either client writes, in this order, with the harness's line after each click
    and Session's two lines for the end of the first launch.

    Both print every pointer record. A press on a slider brings the value under the
    pointer, then the release brings that value again as the final one, then the end.
    """
    lines = []
    for name, width in [*((name, sizes[0][0]) for name, _ in STEPS), ("again", sizes[1][0])]:
        offset, span = slider(width)
        # Session rounds a half up.
        value = int(offset / span * AXIS + 0.5)
        if name in ("alone", "again"):
            # One picture in each launch, and a line for it.
            lines.append(f"r20 slider at {width // 4} width {span} of bar, axis {AXIS}")
        lines += ["r20 press A", f"r20 drag {value}", f"r20 drag {value} final", "r20 end 1",
                  f"loss-step {name} done"]
        if name == "returned":
            # Then its output goes.
            lines += [LOST, EXITED + "stopped"]
    return lines


def told(epoch):
    """The one row that a launch is told, and only once."""
    return [f"facts_generation=1 outputs=1 connection_epoch={epoch} content_grant_epoch={epoch}"]


def outputs(sizes, layout, over):
    (aw, ah), (bw, bh) = sizes
    bx, by = (aw, 0) if layout == "horizontal" else (0, ah)
    first = {"id": 1, "x": 0, "y": 0, "width": aw, "height": ah, "scale": 1}
    if over is None:
        return [first]
    return [first, {"id": 2, "x": bx, "y": by, "width": bw // over, "height": bh // over,
                    "scale": 1}]


def expect(step, name, present, bar):
    """The step as it must be. `bar` is the output with the bar."""
    row = step["bar"]
    allocation, picture = row["allocation"], row["picture"]
    if len(allocation) != 2 or not all(whole(n, 1) for n in allocation):
        raise ValueError(f"no allocation in {name}")
    if not re.fullmatch("[0-9a-f]{64}", picture):
        raise ValueError(f"no picture digest in {name}")
    return {
        "step": name, "outputs": present,
        "bar": {"output": bar["id"], "allocation": allocation, "width": bar["width"],
                "height": THICKNESS, "picture": picture, "presented": picture},
        "work_areas": [[o["x"], o["y"] + THICKNESS, o["width"], o["height"] - THICKNESS]
                       if o is bar else [o["x"], o["y"], o["width"], o["height"]]
                       for o in present],
        # The middle of the slider, which is the middle half of the bar.
        "click": [bar["x"] + bar["width"] // 4 + slider(bar["width"])[0],
                  bar["y"] + THICKNESS // 2]}


def judge(text, client, profile, sizes, layout):
    row = json.loads(text)
    revision, capabilities = PROFILES[profile]
    if len(row["steps"]) != len(STEPS):
        raise ValueError(f"{client}: expected {len(STEPS)} steps")
    steps = []
    for (name, over), step in zip(STEPS, row["steps"]):
        present = outputs(sizes, layout, over)
        steps.append(expect(step, name, present, present[0]))
    bars = [step["bar"] for step in steps]
    if any(bar != bars[0] for bar in bars):
        raise ValueError(f"{client}: the bar changed with its neighbour")
    # Alone, output 2 begins at zero.
    width, height = sizes[1]
    alone = {"id": 2, "x": 0, "y": 0, "width": width, "height": height, "scale": 1}
    again = expect(row["next"]["step"], "again", [alone], alone)
    if again["bar"]["picture"] == bars[0]["picture"]:
        raise ValueError(f"{client}: both launches have one picture")
    expected = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "told": told(1), "steps": steps,
        "ended": {"revoked": True, "retry": True, "shown": True, "pictures": 0,
                  "work_areas": [[0, 0, width, height]]},
        "next": {"launches": 1, "processes": 1, "welcome_kept": True, "told": told(2),
                 "step": again}}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout):
    rows = [line.rstrip() for line in log.splitlines() if line.startswith("bar-matrix ")]
    if len(rows) != len(CLIENTS):
        raise ValueError(f"expected one receipt from each client, got {len(rows)}")
    try:
        clients = [judge(row.removeprefix("bar-matrix "), client, profile, sizes, layout)
                   for row, client in zip(rows, CLIENTS)]
    except (KeyError, TypeError, AttributeError, IndexError) as error:
        raise ValueError(f"malformed receipt: {error!r}") from error
    # Session closes the connection, then sends SIGTERM. Either can reach a client first.
    log = re.sub(rf"(?m)^{re.escape(EXITED)}(success|failure|signal)\s*$",
                 EXITED + "stopped", log)
    parts = re.split(r"(?m)^bar-matrix .*$", log)
    for client, part in zip([*CLIENTS, "nobody"], parts):
        # An acknowledgement may come after the next record. Only a drag value gets one.
        said = re.findall(r"(?m)^(r20 (?!ack 2 [1-9][0-9]*\s*$).*?|loss-step .*?|"
                          rf"{re.escape(LOST)}|{re.escape(EXITED)}stopped)\s*$", part)
        wanted = [] if client == "nobody" else says(sizes)
        if said != wanted:
            raise ValueError(f"{client}: said {said}, expected {wanted}")
    verify(log, TEST, [
        "launcher guest=6.18.71_1 uid=1000 lock=67108864",
        "running 1 test",
        TEST,
        *(line for row in rows for line in (
            LOST, EXITED + "stopped", row, EXITED_AGAIN + "success")),
        "test result: ok.",
        "launcher guest complete owner=0 p1=empty p2=empty parent=empty",
    ])
    return {
        "op": "bar-matrix", "desktop": "disposable", "stopped": True, "groups_empty": True,
        "scenario": "loss", "profile": profile, "layout": layout,
        "outputs": [{"id": n, "width": w, "height": h} for n, (w, h) in enumerate(sizes, 1)],
        "clients": clients, "cases": CASES, "held_request": False,
        "not_run": [case for case in MATRIX if case not in CASES]}


if __name__ == "__main__":
    if (len(sys.argv) != 7 or sys.argv[2] != "loss" or not legacy(sys.argv[3])
            or sys.argv[3] not in PROFILES or sys.argv[6] not in ("horizontal", "vertical")):
        sys.exit("usage: bar_matrix_loss.py LOG loss legacy|legacy-off|legacy-host "
                 "WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
