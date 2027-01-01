"""Judge one run of the bar matrix in which a waiting picture of bar 2 is cancelled once.

Same arguments and rules as bar_matrix_change.py. The pictures are computed here, because
a retry must show the picture that was cancelled and no later one.
"""
from functools import cache
from hashlib import sha256
from pathlib import Path
import json
import sys

from bar_matrix_change import check as check_steps, outputs
from bar_matrix_check import PROFILES, whole
from named_bar_check import THICKNESS

CASES = ["m20"]
# Each step, the clicks that the client took on each output, and the repaints that each
# output shows.
STEPS = [("ready", [0, 0], [0, 0]), ("cancelled", [0, 1], [0, 0]),
         ("other", [1, 0], [1, 0]), ("released", [0, 0], [1, 1])]
# The bars may become ready in either order.
SAYS = ["ready 1 1 1", "ready 2 2 2", "action 2 1", "action 1 1"]
# Since ready, for each source. A cancelled offer never becomes a request, and it settles.
COUNTS = [
    {"cancelled": [0, 1], "requests": [0, 1], "settled": [0, 1], "shown": [0, 0],
     "waiting": [False, True]},
    {"cancelled": [0, 1], "requests": [1, 1], "settled": [1, 1], "shown": [1, 0],
     "waiting": [False, True]},
    {"cancelled": [0, 1], "requests": [1, 1], "settled": [1, 2], "shown": [1, 1],
     "waiting": [False, False]},
]
# Of both trial bars, by source, as 0xRRGGBB.
PALETTES = [[0x102040, 0x2060a0, 0x40a0e0, 0xa0e0ff],
            [0x401020, 0xa02060, 0xe040a0, 0xffa0e0]]


@cache
def drawn(source, width, repaints, height=THICKNESS):
    """The digest of a bar. The guest leaves out the fourth byte of each pixel."""
    colours = [rgb.to_bytes(3, "little") for rgb in PALETTES[source - 1]]
    return sha256(b"".join(colours[(x // 32 + y // 8 + repaints) % 4]
                           for y in range(height) for x in range(width))).hexdigest()


def judge(text, client, profile, sizes, layout):
    row = json.loads(text)
    revision, capabilities = PROFILES[profile]
    present = outputs(sizes, layout, 2, 1)
    before = row["allocations"]["before"]
    if (len(before) != 2 or before[0] == before[1]
            or not all(len(a) == 2 and all(whole(n, 1) for n in a) for a in before)):
        raise ValueError(f"{client}: a bar has no allocation of its own")
    expected = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities,
        "steps": [{
            "step": name, "outputs": present,
            "bars": [{
                "output": out["id"], "binding": out["id"], "source": out["id"],
                "width": out["width"], "height": THICKNESS,
                "picture": drawn(out["id"], out["width"], repaints),
                "presented": drawn(out["id"], out["width"], repaints)}
                for out, repaints in zip(present, both)],
            "work_areas": [[o["x"], o["y"] + THICKNESS, o["width"], o["height"] - THICKNESS]
                           for o in present],
            "allocation": before[0], "actions": actions} for name, actions, both in STEPS],
        "allocations": {"before": before, "after": before},
        "pressure": {"output": 2, "source": 2, "counts": COUNTS}}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout):
    return check_steps(log, profile, sizes, layout, "pressure", judge, SAYS, CASES, unordered=2)


if __name__ == "__main__":
    if (len(sys.argv) != 7 or sys.argv[2] != "pressure"
            or sys.argv[3] not in ("base", "pointer")
            or sys.argv[6] not in ("horizontal", "vertical")):
        sys.exit("usage: bar_matrix_pressure.py LOG pressure base|pointer "
                 "WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
