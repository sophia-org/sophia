"""Judge one run of the bar matrix in which output 2 moves, row m15.

Output 2 moves away from output 1, Session then gets the same outputs in the other order, and
output 2 moves back. No bar, binding or allocation may change, and clicks must follow.
"""
from functools import lru_cache
from hashlib import sha256
from pathlib import Path
import json
import re
import sys

from bar_matrix_check import CLIENTS, MATRIX, PROFILES, TEST, whole
from bar_matrix_layout import PALETTES
from named_bar_check import EXITED, THICKNESS, verify

CASES = ["m15"]
AWAY = 40
# So the client never sees another order, and m16 is not covered. What a run shows is that
# another order at Session's input publishes and changes nothing.
GOLDEN_DIFFERS = {"m16": "rows are always published by output id"}
# Each step: whether output 2 is away, the order of the outputs that Session is given, and
# the output of each click. None is the place that output 2 has just left.
STEPS = [
    ("start", False, [1, 2], [1, 2]),
    ("moved", True, [1, 2], [1, 2]),
    ("reversed", True, [2, 1], [1, 2]),
    ("back", False, [2, 1], [None, 1, 2]),
]


@lru_cache
def picture(source, width, tone):
    """The digest of a bar after so many clicks. The guest leaves out the fourth byte."""
    colours = [colour.to_bytes(3, "little") for colour in PALETTES[source]]
    return sha256(b"".join(colours[(x // 32 + y // 8 + tone) % 4]
                           for y in range(THICKNESS) for x in range(width))).hexdigest()


def places(sizes, layout, away):
    (aw, ah), (bw, bh) = sizes
    gap = AWAY * away
    x, y = (aw + gap, gap) if layout == "horizontal" else (gap, ah + gap)
    return {1: (0, 0, aw, ah), 2: (x, y, bw, bh)}


def inside(at, rect):
    x, y, width, height = rect
    return x <= at[0] < x + width and y <= at[1] < y + height


def target(place):
    """Target 1 is the left half of a bar."""
    x, y, width, _ = place
    return (x, y, width // 2, THICKNESS)


def judge(text, client, profile, sizes, layout):
    """One client's measurements. What the first step tells must hold in every other."""
    row = json.loads(text)
    revision, capabilities = PROFILES[profile]
    first = row["steps"][0]
    published, allocations = first["published"], first["allocations"]
    if not (whole(published["facts"], 1) and whole(published["revision"], 1)):
        raise ValueError(f"{client}: nothing was published")
    if (len(allocations) != 2 or not all(whole(n, 1) for pair in allocations for n in pair)
            or [len(pair) for pair in allocations] != [2, 2]
            or allocations[0][0] == allocations[1][0]):
        raise ValueError(f"{client}: a bar has no allocation of its own")
    for key in ("binding", "source"):
        values = [bar[key] for bar in first["bars"]]
        if any(type(value) is not int for value in values) or sorted(values) != [1, 2]:
            raise ValueError(f"{client}: a {key} is missing or shared")
    steps, left = [], None
    for tone, ((name, away, order, wanted), step) in enumerate(zip(STEPS, row["steps"]), 1):
        now = places(sizes, layout, away)
        clicks = []
        for n, click in zip(wanted, step["clicks"]):
            at = click["at"]
            if len(at) != 2 or any(type(value) is not int for value in at):
                raise ValueError(f"{client}: no click point in {name}")
            # The old place is now on output 2 and below its bar.
            if not (inside(at, target(now[n])) if n else
                    inside(at, target(left)) and inside(at, now[2])
                    and at[1] >= now[2][1] + THICKNESS):
                raise ValueError(f"{client}: a click in {name} went to another place")
            clicks.append({"at": at, "actions": [int(n == 1), int(n == 2)]})
        left = now[2]
        bars = []
        for n, bar in zip(now, first["bars"]):
            drawn = picture(bar["source"], now[n][2], tone)
            bars.append({"output": n, "binding": bar["binding"], "source": bar["source"],
                         "width": now[n][2], "height": THICKNESS,
                         "picture": drawn, "presented": drawn})
        steps.append({
            "step": name,
            "outputs": [dict(zip(("id", "x", "y", "width", "height", "scale"), (n, *now[n], 1)))
                        for n in order],
            "published": {"facts": published["facts"], "revision": published["revision"],
                          "rows": [1, 2]},
            "bars": bars,
            "work_areas": [[x, y + THICKNESS, width, height - THICKNESS]
                           for x, y, width, height in now.values()],
            "allocations": allocations,
            "clicks": clicks if len(step["clicks"]) == len(wanted) else None})
    expected = {
        "scenario": "move", "client": client, "launches": 1, "processes": 1,
        "revision": revision, "capabilities": capabilities,
        "steps": steps if len(row["steps"]) == len(STEPS) else None}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout):
    if profile not in ("base", "pointer") or layout not in ("horizontal", "vertical"):
        raise ValueError("no such move run")
    if sizes[0] == sizes[1]:
        raise ValueError("equal outputs would hide a swap")
    rows = [line.rstrip() for line in log.splitlines() if line.startswith("bar-matrix ")]
    if len(rows) != len(CLIENTS):
        raise ValueError(f"expected one receipt from each client, got {len(rows)}")
    try:
        clients = [judge(row.removeprefix("bar-matrix "), client, profile, sizes, layout)
                   for row, client in zip(rows, CLIENTS)]
    except (KeyError, TypeError, AttributeError, IndexError) as error:
        raise ValueError(f"malformed receipt: {error!r}") from error
    # What each client wrote before its own receipt, and nothing after the last.
    parts = re.split(r"(?m)^bar-matrix .*$", log)
    if re.search(r"(?m)^r22 ", parts[-1]):
        raise ValueError("client output after the final receipt")
    for client, part, row in zip(CLIENTS, parts, clients):
        said = re.findall(r"(?m)^r22 (.*?)\s*$", part)
        # Either bar can be ready first.
        ready = sorted(f"ready {bar['output']} {bar['binding']} {bar['source']}"
                       for bar in row["steps"][0]["bars"])
        wanted = ready + ["action 1 1", "action 2 1"] * len(STEPS)
        if sorted(said[:2]) + said[2:] != wanted:
            raise ValueError(f"{client}: said {said}, expected {wanted}")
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
        "scenario": "move", "profile": profile, "layout": layout,
        "golden_differs": GOLDEN_DIFFERS,
        "outputs": [{"id": n, "width": w, "height": h} for n, (w, h) in enumerate(sizes, 1)],
        "clients": clients, "cases": CASES, "held_request": False,
        "not_run": [case for case in MATRIX if case not in CASES]}


if __name__ == "__main__":
    if len(sys.argv) != 7 or sys.argv[2] != "move":
        sys.exit("usage: bar_matrix_move.py LOG move base|pointer WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
