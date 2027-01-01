"""Judge one run of the bar matrix in which two idle bars are locked and return.

Same arguments and rules as bar_matrix_change.py.
"""
from hashlib import sha256
from pathlib import Path
import json
import re
import sys

from bar_matrix_change import check as check_steps, outputs
from bar_matrix_check import PROFILES, whole
from named_bar_check import THICKNESS

CASES = ["m19"]
# Each step, and the clicks that the client took on each output.
STEPS = [("ready", [0, 0]), ("covered", [0, 0]), ("returned", [0, 0]), ("clicked", [1, 1])]
# The bars may become ready in either order.
SAYS = ["ready 1 1 1", "ready 2 2 2", "action 1 1", "action 2 1"]


def black(width, height):
    """The digest of the cover, which has no colour. The guest leaves out the fourth byte."""
    return sha256(bytes(3 * width * height)).hexdigest()


def judge(text, client, profile, sizes, layout):
    row = json.loads(text)
    revision, capabilities = PROFILES[profile]
    present = outputs(sizes, layout, 2, 1)
    before = row["allocations"]["before"]
    if (len(before) != 2 or before[0] == before[1]
            or not all(len(a) == 2 and all(whole(n, 1) for n in a) for a in before)):
        raise ValueError(f"{client}: a bar has no allocation of its own")
    pictures = [[bar["picture"] for bar in step["bars"]] for step in row["steps"]]
    if len(pictures) != len(STEPS) or any(len(both) != 2 for both in pictures):
        raise ValueError(f"{client}: expected {len(STEPS)} steps with two bars")
    if not all(re.fullmatch("[0-9a-f]{64}", one) for both in pictures for one in both):
        raise ValueError(f"{client}: no picture digest")
    blank = {black(out["width"], THICKNESS) for out in present}
    first, last = pictures[0], pictures[-1]
    # A black or a shared picture would not show whether a bar was covered or swapped.
    if (first[0] == first[1] or last[0] == last[1] or blank & {*first, *last}
            or first[0] == last[0] or first[1] == last[1]):
        raise ValueError(f"{client}: a bar has the wrong picture")
    steps = []
    for (name, actions), step in zip(STEPS, row["steps"]):
        drawn = last if name == "clicked" else first
        steps.append({
            "step": name, "outputs": present,
            "bars": [{
                "output": out["id"], "binding": out["id"], "source": out["id"],
                "width": out["width"], "height": THICKNESS, "picture": picture,
                "presented": black(out["width"], THICKNESS) if name == "covered" else picture}
                for out, picture in zip(present, drawn)],
            "work_areas": [[o["x"], o["y"] + THICKNESS, o["width"], o["height"] - THICKNESS]
                           for o in present],
            "allocation": before[0], "actions": actions})
    expected = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "steps": steps,
        "allocations": {"before": before, "after": before},
        "lock": {
            "epoch": 1, "outputs": 2, "heads": 2,
            # The whole of each output, not only the bar.
            "cover": [black(out["width"], out["height"]) for out in present],
            # The middle of target 1, which is the left half of each bar.
            "clicks": [[o["x"] + o["width"] // 2 // 2, o["y"] + THICKNESS // 2]
                       for o in present],
            "dismissed": 0,
            "replayed": {"covering": 0, "covered": 0, "returned": 0}}}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout):
    return check_steps(log, profile, sizes, layout, "lock", judge, SAYS, CASES, unordered=2)


if __name__ == "__main__":
    if (len(sys.argv) != 7 or sys.argv[2] != "lock" or sys.argv[3] not in ("base", "pointer")
            or sys.argv[6] not in ("horizontal", "vertical")):
        sys.exit("usage: bar_matrix_lock.py LOG lock base|pointer "
                 "WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
