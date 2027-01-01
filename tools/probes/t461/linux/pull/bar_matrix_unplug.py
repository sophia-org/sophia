"""Judge one run of the bar matrix in which output 2 joins output 1, goes with its popout on
screen and a copy for it outstanding, and returns before that copy ends.

Same arguments and rules as bar_matrix_change.py. The pictures are computed here: the late
copy holds bar 2 after one repaint, and the returned bar must start with none.
"""
from pathlib import Path
import json
import re
import sys

from bar_matrix_change import check as check_steps, outputs
from bar_matrix_check import PROFILES, whole
from bar_matrix_pressure import drawn
from named_bar_check import THICKNESS

CASES = ["m11", "m12", "m13", "m14"]
# Each step: if output 2 is there, the binding of its bar, or None without one, the clicks
# that the client took on each output, and the repaints that each bar shows.
STEPS = [
    ("alone", False, None, [0, 0], [0, None]),
    ("added", True, 2, [0, 0], [0, 0]),
    ("removed", False, None, [0, 2], [0, None]),
    ("used", False, None, [1, 0], [1, None]),
    ("returned", True, None, [0, 0], [1, None]),
    ("settled", True, 3, [0, 0], [1, 0]),
    ("activated", True, 3, [0, 1], [1, 1]),
    ("clicked", True, 3, [0, 1], [1, 2]),
    ("single", False, None, [1, 0], [2, None]),
]
# The second click on output 2 is taken before the popout is on screen.
SAYS = ["ready 1 1 1", "ready 2 2 2", "action 2 2", "action 2 1", "popout 2", "action 1 1",
        "ready 2 3 2", "action 2 1", "action 2 1", "action 1 1"]
# Copies asked for and settled on source 2, since the popout's own: before the removal,
# after the use of output 1, after the return, when the old binding ends, with the new bar.
COUNTS = [[1, 0], [1, 0], [1, 0], [1, 1], [2, 2]]
POPOUT = (200, 120)
# Side by side both outputs are at scale 1. Stacked, output 2 is at scale 2 and offset.
SCALES = {"horizontal": 1, "vertical": 2}
OFFSET = 40


def arranged(sizes, layout, there):
    """Each output in desktop units."""
    rows = outputs(sizes, layout, 2 if there else None, SCALES[layout])
    if there and layout == "vertical":
        rows[1]["x"] += OFFSET
    return rows


def bar_picture(out, repaints):
    scale = out["scale"]
    return drawn(out["id"], out["width"] * scale, repaints, THICKNESS * scale)


def judge(text, client, profile, sizes, layout):
    row = json.loads(text)
    revision, capabilities = PROFILES[profile]
    allocations = row["allocations"]
    if (len(allocations) != 2 or allocations[0] == allocations[1]
            or not all(len(a) == 2 and all(whole(n, 1) for n in a) for a in allocations)):
        raise ValueError(f"{client}: a bar has no allocation of its own")
    popout = row["unplug"]["popout"]["picture"]
    if not re.fullmatch("[0-9a-f]{64}", popout):
        raise ValueError(f"{client}: no popout digest")
    steps = []
    for name, there, second, actions, repaints in STEPS:
        present = arranged(sizes, layout, there)
        bars = [(out, binding, bar_picture(out, count))
                for out, binding, count in zip(present, [1, second], repaints)
                if binding is not None]
        # An output without a bar keeps its whole space for windows.
        tops = [THICKNESS, THICKNESS if second else 0]
        steps.append({
            "step": name, "outputs": present,
            "bars": [{
                "output": out["id"], "binding": binding, "source": out["id"],
                "width": out["width"] * out["scale"], "height": THICKNESS * out["scale"],
                "picture": picture,
                "presented": picture} for out, binding, picture in bars],
            "work_areas": [[o["x"], o["y"] + top, o["width"], o["height"] - top]
                           for o, top in zip(present, tops)],
            "allocation": allocations[0], "actions": actions})
    scale = SCALES[layout]
    second = arranged(sizes, layout, True)[1]
    expected = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "steps": steps, "allocations": allocations,
        "unplug": {
            "binding": 2, "source": 2,
            "popout": {"output": 2, "shown": 1, "width": POPOUT[0] * scale,
                       "height": POPOUT[1] * scale, "picture": popout, "presented": popout, "copy_held": True},
            "retiring": [True, True], "counts": COUNTS, "supplied_cancellations": [0, 0],
            "returned_pictures": [bar_picture(second, 0)],
            "injected": {"old_targets": 2, "old": [0, 0, 0], "current": 1}}}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout):
    return check_steps(log, profile, sizes, layout, "unplug", judge, SAYS, CASES)


if __name__ == "__main__":
    if (len(sys.argv) != 7 or sys.argv[2] != "unplug"
            or sys.argv[3] not in ("base", "pointer")
            or sys.argv[6] not in ("horizontal", "vertical")):
        sys.exit("usage: bar_matrix_unplug.py LOG unplug base|pointer "
                 "WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
