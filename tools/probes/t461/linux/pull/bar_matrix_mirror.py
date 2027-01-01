"""Judge one run of the bar matrix in which output 1 is a mirror of two heads.

Same arguments and rules as bar_matrix_change.py. The size of output 1 is that of both of its
heads. The guest is given the group; that Session forms one is not measured here.
"""
from pathlib import Path
import json
import re
import sys

from bar_matrix_change import check as check_steps, outputs
from bar_matrix_check import MIB, PROFILES, whole
from named_bar_check import THICKNESS

CASES = ["m09"]
# Each step, and the clicks that the client took on each output.
STEPS = [("ready", [0, 0]), ("group", [1, 0]), ("single", [0, 1])]
# The heads of each output.
HEADS = [[1, 2], [3]]
# The bars may become ready in either order.
SAYS = ["ready 1 1 1", "ready 2 2 2", "action 1 1", "action 2 1"]


def judge(text, client, profile, sizes, layout):
    row = json.loads(text)
    revision, capabilities = PROFILES[profile]
    present = outputs(sizes, layout, 2, 1)
    before = row["allocations"]["before"]
    if (len(before) != 2 or before[0] == before[1]
            or not all(len(a) == 2 and all(whole(n, 1) for n in a) for a in before)):
        raise ValueError(f"{client}: a bar has no allocation of its own")
    measured = row["mirror"]["heads"]
    # One head of each output, whose picture every head of that output must show.
    bars = [[heads[0]["bar"] for heads in step] for step in measured]
    wholes = [[heads[0]["whole"] for heads in step] for step in measured]
    if [len(step) for step in bars] != [2] * len(STEPS):
        raise ValueError(f"{client}: expected {len(STEPS)} steps with two outputs")
    if not all(re.fullmatch("[0-9a-f]{64}", one) for step in bars + wholes for one in step):
        raise ValueError(f"{client}: no picture digest")
    if bars[0][0] == bars[0][1]:
        raise ValueError(f"{client}: both bars have one picture, so a swap would not show")
    for seen in (bars, wholes):
        for n, (_, actions) in enumerate(STEPS[1:], 1):
            # A click changes the picture of its own output, and nothing else does.
            if [seen[n][k] != seen[n - 1][k] for k in (0, 1)] != [count == 1 for count in actions]:
                raise ValueError(f"{client}: an output has the wrong picture in {STEPS[n][0]}")

    def heads(n, k):
        return [{"head": head, "bar": bars[n][k], "whole": wholes[n][k]} for head in HEADS[k]]

    expected = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities,
        "steps": [{
            "step": name, "outputs": present,
            "bars": [{
                "output": out["id"], "binding": out["id"], "source": out["id"],
                "width": out["width"], "height": THICKNESS, "picture": picture,
                "presented": picture} for out, picture in zip(present, bars[n])],
            "work_areas": [[o["x"], o["y"] + THICKNESS, o["width"], o["height"] - THICKNESS]
                           for o in present],
            "allocation": before[0], "actions": actions}
            for n, (name, actions) in enumerate(STEPS)],
        "allocations": {"before": before, "after": before},
        "mirror": {
            # A third source would be one for the second head.
            "sources": [4 * MIB] * 2,
            "heads": [[heads(n, k) for k in (0, 1)] for n in range(len(STEPS))],
            # Each head of the group has its own flip: first one is new, then both.
            "flips": [[heads(1, 0)[0], heads(0, 0)[1]], heads(1, 0)]}}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout):
    return check_steps(log, profile, sizes, layout, "mirror", judge, SAYS, CASES, unordered=2)


if __name__ == "__main__":
    if (len(sys.argv) != 7 or sys.argv[2] != "mirror" or sys.argv[3] not in ("base", "pointer")
            or sys.argv[6] not in ("horizontal", "vertical")):
        sys.exit("usage: bar_matrix_mirror.py LOG mirror base|pointer "
                 "WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
