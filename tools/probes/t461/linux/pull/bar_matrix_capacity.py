"""Judge one run of the bar matrix with four outputs and two sources: rows m08 and m10.

Same arguments and rules as bar_matrix_change.py. The two sizes make four outputs:
  1  the first size                                         a bar on source 1
  2  the second size, made an odd width, at scale 2         no bar, reason 1
  3  the second size                                        a bar on source 2
  4  the first size                                         no bar, reason 2
"""
from pathlib import Path
import json
import sys

from bar_matrix_change import check as check_steps
from bar_matrix_check import PROFILES, whole
from bar_matrix_pressure import drawn
from named_bar_check import THICKNESS

CASES = ["m08", "m10"]
ROWS = [{"output": 1, "binding": 1, "source": 1}, {"output": 2, "reason": 1},
        {"output": 3, "binding": 2, "source": 2}, {"output": 4, "reason": 2}]
SOURCES = {row["output"]: row["source"] for row in ROWS if "source" in row}
# The bars may become ready in either order.
SAYS = ["ready 1 1 1", "ready 3 2 2", "action 1 1", "action 3 1"]
# The golden row has these numbers, and this host reserves two sources. What a run shows is
# the rule: an eligible output without a source gets reason 2 and takes nothing from a bar.
GOLDEN_DIFFERS = {"m10": {"eligible": 4, "sources": 3}}


def arrange(sizes, layout):
    """The four outputs in desktop units, with their pixels."""
    first, second = sizes
    rows, x, y = [], 0, 0
    for n, (width, height), scale in ((1, first, 1), (2, (second[0] | 1, second[1]), 2),
                                      (3, second, 1), (4, first, 1)):
        rows.append({"id": n, "x": x, "y": y, "width": width // scale,
                     "height": height // scale, "scale": scale, "pixels": [width, height]})
        if layout == "horizontal":
            x += width // scale
        else:
            y += height // scale
    return rows


def state(outputs, allocations, repaints):
    """What Session must publish, hold and show after that many clicks on each bar."""
    bars = []
    for out in outputs:
        if out["id"] in SOURCES:
            picture = drawn(SOURCES[out["id"]], out["width"], repaints)
            bars.append({"output": out["id"], "width": out["width"], "height": THICKNESS,
                         "picture": picture, "presented": picture})
    tops = [THICKNESS if out["id"] in SOURCES else 0 for out in outputs]
    return {"rows": ROWS, "allocations": allocations, "reserved": list(SOURCES), "bars": bars,
            "work_areas": [[out["x"], out["y"] + top, out["width"], out["height"] - top]
                           for out, top in zip(outputs, tops)]}


def judge(text, client, profile, sizes, layout):
    row = json.loads(text)
    revision, capabilities = PROFILES[profile]
    allocations = row["ready"]["allocations"]
    if (len(allocations) != 2 or [a[0] for a in allocations] != list(SOURCES)
            or not all(len(a) == 3 and all(whole(n, 1) for n in a) for a in allocations)
            or allocations[0][1] == allocations[1][1]):
        raise ValueError(f"{client}: expected one allocation for each bar and no other")
    outputs = arrange(sizes, layout)
    expected = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "outputs": outputs,
        "ready": state(outputs, allocations, 0),
        # The middle of the left half of each bar, or of where a bar would be.
        "clicks": [{"output": out["id"],
                    "at": [out["x"] + out["width"] // 2 // 2, out["y"] + THICKNESS // 2],
                    "actions": [int(other["id"] == out["id"] and out["id"] in SOURCES)
                                for other in outputs]} for out in outputs],
        "clicked": state(outputs, allocations, 1)}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout):
    result = check_steps(log, profile, sizes, layout, "capacity", judge, SAYS, CASES,
                         unordered=2)
    return result | {"golden_differs": GOLDEN_DIFFERS}


if __name__ == "__main__":
    if (len(sys.argv) != 7 or sys.argv[2] != "capacity"
            or sys.argv[3] not in ("base", "pointer")
            or sys.argv[6] not in ("horizontal", "vertical")):
        sys.exit("usage: bar_matrix_capacity.py LOG capacity base|pointer "
                 "WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
