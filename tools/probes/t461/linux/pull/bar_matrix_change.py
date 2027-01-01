"""Judge one run of the bar matrix in which output 2 comes, goes, returns and is rescaled.

Same arguments and same rules as bar_matrix_check.py. Output 1 must keep its binding, its
source and its allocation in every step.
"""
from pathlib import Path
import json
import re
import sys

from bar_matrix_check import CLIENTS, MATRIX, MIB, PROFILES, TEST, whole
from named_bar_check import EXITED, THICKNESS, verify

CASES = ["m11", "m12", "m13", "m14", "m17", "m25"]
# Each step: the binding of bar 2, or None without one, its scale, and the clicks that
# the client took on each output.
STEPS = [
    ("alone", None, 1, [0, 0]),
    ("added", 2, 1, [0, 0]),
    ("popout-removed", None, 1, [0, 1]),
    ("popout-dismissed", None, 1, [1, 0]),
    ("replugged", 3, 1, [0, 0]),
    ("held-removed", None, 1, [1, 1]),
    ("settled", None, 1, [1, 0]),
    ("replugged-again", 4, 1, [0, 1]),
    ("rescaled", 5, 2, [0, 0]),
    ("last-click", 5, 2, [1, 0]),
]
# All that a client says, in order.
SAYS = [
    "ready 1 1 1", "ready 2 2 2",
    "action 2 2", "popout 2",
    "action 1 2", "popout 1", "dismiss 1",
    "ready 2 3 2",
    "action 2 1", "action 1 1",
    "action 1 1",
    "ready 2 4 2",
    "action 2 1",
    "ready 2 5 2",
    "action 1 1",
]


def outputs(sizes, layout, second, scale):
    """Each output in desktop units."""
    (aw, ah), (bw, bh) = sizes
    x, y = (aw, 0) if layout == "horizontal" else (0, ah)
    rows = [{"id": 1, "x": 0, "y": 0, "width": aw, "height": ah, "scale": 1}]
    if second is not None:
        rows.append({"id": 2, "x": x, "y": y, "width": bw // scale, "height": bh // scale,
                     "scale": scale})
    return rows


def judge(text, client, profile, sizes, layout):
    row = json.loads(text)
    revision, capabilities = PROFILES[profile]
    first = row["steps"][0]["allocation"]
    if len(first) != 2 or not all(whole(n, 1) for n in first):
        raise ValueError(f"{client}: bar 1 has no allocation")
    steps = []
    for (name, second, scale, actions), step in zip(STEPS, row["steps"]):
        present = outputs(sizes, layout, second, scale)
        if len(step["bars"]) != len(present):
            raise ValueError(f"{client}: expected one bar per output in {name}")
        for bar in step["bars"]:
            if not re.fullmatch("[0-9a-f]{64}", bar["picture"]):
                raise ValueError(f"{client}: no picture digest in {name}")
        pictures = [bar["picture"] for bar in step["bars"]]
        if len(set(pictures)) != len(pictures):
            raise ValueError(f"{client}: both bars have one picture in {name}")
        steps.append({
            "step": name, "outputs": present,
            "bars": [{
                "output": out["id"], "binding": 1 if out["id"] == 1 else second,
                "source": out["id"], "width": out["width"] * out["scale"],
                "height": THICKNESS * out["scale"], "picture": picture, "presented": picture}
                for out, picture in zip(present, pictures)],
            "work_areas": [[o["x"], o["y"] + THICKNESS, o["width"], o["height"] - THICKNESS]
                           for o in present],
            "allocation": first, "actions": actions})
    # Every taken click on target 1 of bar 1 changes its picture, and nothing else does.
    ones = [step["bars"][0]["picture"] for step in row["steps"]]
    for n in range(1, len(ones)):
        clicked = STEPS[n][0] in ("held-removed", "settled", "last-click")
        if (ones[n] != ones[n - 1]) != clicked:
            raise ValueError(f"{client}: bar 1 has the wrong picture in {STEPS[n][0]}")
    # A fresh target of the same number on the replacement must repaint.
    if row["steps"][4]["bars"][1]["picture"] == row["steps"][7]["bars"][1]["picture"]:
        raise ValueError(f"{client}: the replacement bar did not repaint")
    expected = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities,
        # Both sources are there at launch, before the second output is.
        "reserved": {"outputs": 1, "sources": [4 * MIB] * 2},
        "targets": {"absent": 0, "returned": 0, "retiring": 0,
                    "replaced": 0, "current": 1, "rescaled": 0},
        "steps": steps if len(row["steps"]) == len(STEPS) else None,
        "popouts": [{"output": 2, "binding": 2, "end": "removed", "dismissed": 0},
                    {"output": 1, "binding": 1, "end": "dismissed", "dismissed": 1}],
        # Output 2 goes while its copy is held, and its binding outlives it.
        "held": {"output": 2, "binding": 3, "requests": 1, "retiring": True, "other_shown": 1,
                 "settled_while_held": 0, "settled": 1}}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout, scenario="change", judge=judge, says=SAYS, cases=CASES,
          unordered=0):
    """The rules for any run with steps. The first `unordered` lines may come in any order."""
    rows = [line.rstrip() for line in log.splitlines() if line.startswith("bar-matrix ")]
    if len(rows) != len(CLIENTS):
        raise ValueError(f"expected one receipt from each client, got {len(rows)}")
    try:
        clients = [judge(row.removeprefix("bar-matrix "), client, profile, sizes, layout)
                   for row, client in zip(rows, CLIENTS)]
    except (KeyError, TypeError, AttributeError, IndexError) as error:
        raise ValueError(f"malformed receipt: {error!r}") from error
    # What each client wrote before its own receipt.
    parts = re.split(r"(?m)^bar-matrix .*$", log)
    if re.search(r"(?m)^r22 ", parts[-1]):
        raise ValueError("client output after the final receipt")
    for client, part in zip(CLIENTS, parts):
        said = re.findall(r"(?m)^r22 (.*?)\s*$", part)
        said[:unordered] = sorted(said[:unordered])
        if said != says:
            raise ValueError(f"{client}: said {said}, expected {says}")
    verify(log, TEST, [
        "launcher guest=6.18.71_1 uid=1000 lock=67108864",
        "running 1 test",
        TEST,
        rows[0],
        EXITED + "success",
        rows[1],
        EXITED + "success",
        "test result: ok.",
        "launcher guest complete owner=0 p1=empty p2=empty parent=empty",
    ])
    return {
        "op": "bar-matrix", "desktop": "disposable", "stopped": True, "groups_empty": True,
        "scenario": scenario, "profile": profile, "layout": layout,
        "outputs": [{"id": n, "width": w, "height": h} for n, (w, h) in enumerate(sizes, 1)],
        "clients": clients, "cases": cases,
        "held_request": scenario in ("change", "pressure", "unplug"),
        "not_run": [case for case in MATRIX if case not in cases]}


if __name__ == "__main__":
    if (len(sys.argv) != 7 or sys.argv[2] != "change" or sys.argv[3] not in ("base", "pointer")
            or sys.argv[6] not in ("horizontal", "vertical")):
        sys.exit("usage: bar_matrix_change.py LOG change base|pointer "
                 "WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
