"""Judge one layout run of the bar matrix: rows m04 to m07 in one arrangement.

The profile puts output 1 before output 2 in X and Y, so its position is negative. They do
not touch or line up, and output 2 has scale 2. The guest prints what it measured, and this
works out what each value must be.
"""
from collections import Counter
from functools import lru_cache
from hashlib import sha256
from pathlib import Path
import json
import re
import sys

from bar_matrix_check import CLIENTS, MATRIX, PROFILES, TEST
from named_bar_check import EXITED, THICKNESS, verify

CASES = ["m04", "m05", "m06", "m07"]
SCALES = {1: 1, 2: 2}
# The output and the target of each click. Target 1 is the left half of a bar and repaints it.
# Target 2 opens the popout. At scale 2 it is where target 1 would be in pixels.
CLICKS = [(1, 1), (2, 1), (2, 2)]
SAYS = ["action 1 1", "action 2 1", "action 2 2", "popout 2", "dismiss 2"]
GAP = OFFSET = 40
POPOUT = (200, 120)
# The bars of the trial clients are 24 thick, and the golden row has other numbers. What a
# run shows is its rule: one thickness, scaled for each output.
GOLDEN_DIFFERS = {"m07": {"thickness": 26, "heights": [26, 52]}}
# The colours of the trial clients on each source, as RRGGBB.
PALETTES = {1: (0x102040, 0x2060A0, 0x40A0E0, 0xA0E0FF),
            2: (0x401020, 0xA02060, 0xE040A0, 0xFFA0E0)}


@lru_cache
def picture(source, width, height, popout=False):
    """The digest of a first bar or a popout. The guest leaves out each pixel's fourth byte."""
    colours = [colour.to_bytes(3, "little") for colour in PALETTES[source]]
    return sha256(b"".join(
        colours[(x // 20 + y // 20) % 2 * 3 if popout else (x // 32 + y // 8) % 4]
        for y in range(height) for x in range(width))).hexdigest()


def arrange(sizes, layout):
    """Where the profile puts each output, and its logical bounds once none is negative."""
    logical = {}
    for (n, scale), (width, height) in zip(SCALES.items(), sizes):
        if width % scale or height % scale:
            raise ValueError(f"output {n} has no whole size at scale {scale}")
        logical[n] = (width // scale, height // scale)
    if logical[2][0] < POPOUT[0] or logical[2][1] < THICKNESS + POPOUT[1]:
        raise ValueError("output 2 has no room for the popout below its bar")
    width, height = logical[1]
    far = (width + GAP, OFFSET) if layout == "horizontal" else (OFFSET, height + GAP)
    return ({1: [-far[0], -far[1]], 2: [0, 0]},
            {1: [0, 0, *logical[1]], 2: [*far, *logical[2]]})


def judge(text, client, profile, sizes, layout):
    """One client's measurements. Only bindings, sources and click points may vary."""
    row = json.loads(text)
    asked, bounds = arrange(sizes, layout)
    revision, capabilities = PROFILES[profile]
    for key in ("binding", "source"):
        values = [bar[key] for bar in row["bars"]]
        if any(type(value) is not int for value in values) or sorted(values) != [1, 2]:
            raise ValueError(f"{client}: a {key} is missing or shared")
    for click, (n, target) in zip(row["clicks"], CLICKS):
        at, (x, y, width, _) = click["at"], bounds[n]
        half = width // 2
        x += half * (target - 1)
        if not (all(type(value) is int for value in at) and len(at) == 2
                and x <= at[0] < x + half and y <= at[1] < y + THICKNESS):
            raise ValueError(f"{client}: a click missed target {target} on output {n}")
    bars = []
    for (n, scale), (width, _), bar in zip(SCALES.items(), sizes, row["bars"]):
        drawn = picture(bar["source"], width, THICKNESS * scale)
        bars.append({"output": n, "binding": bar["binding"], "source": bar["source"],
                     "width": width, "height": THICKNESS * scale,
                     "picture": drawn, "presented": drawn})
    width, height = (extent * SCALES[2] for extent in POPOUT)
    drawn = picture(row["bars"][1]["source"], width, height, popout=True)
    expected = {
        "scenario": "layout", "client": client, "launches": 1, "processes": 1,
        "revision": revision, "capabilities": capabilities, "thickness": THICKNESS,
        "outputs": [{"output": n, "scale": scale, "pixels": list(size), "asked": asked[n],
                     "bounds": bounds[n]} for (n, scale), size in zip(SCALES.items(), sizes)],
        "bars": bars,
        "work_areas": [[x, y + THICKNESS, width, height - THICKNESS]
                       for x, y, width, height in bounds.values()],
        "clicks": [{"at": click["at"], "output": n, "target": target, "actions": 1,
                    "other_actions": 0} for (n, target), click in zip(CLICKS, row["clicks"])],
        # A press on the other bar closes the popout and does nothing else.
        "popout": {"parent": 2, "pressed": 1, "dismissed": 1, "actions": 0,
                   "width": width, "height": height, "picture": drawn, "presented": drawn}}
    # Text, because Python takes True for 1.
    if json.dumps(row, sort_keys=True) != json.dumps(expected, sort_keys=True):
        raise ValueError(f"{client}: measured {row!r}, expected {expected!r}")
    return row


def check(log, profile, sizes, layout):
    if profile not in ("base", "pointer") or layout not in ("horizontal", "vertical"):
        raise ValueError("no such layout run")
    rows = [line.rstrip() for line in log.splitlines() if line.startswith("bar-matrix ")]
    if len(rows) != len(CLIENTS):
        raise ValueError(f"expected one receipt from each client, got {len(rows)}")
    try:
        clients = [judge(row.removeprefix("bar-matrix "), client, profile, sizes, layout)
                   for row, client in zip(rows, CLIENTS)]
    except (KeyError, TypeError, AttributeError) as error:
        raise ValueError(f"malformed receipt: {error!r}") from error
    # What each client wrote before its own receipt, and nothing after the last.
    parts = re.split(r"(?m)^bar-matrix .*$", log)
    for client, part, row in zip((*CLIENTS, "nobody"), parts, (*clients, None)):
        said = Counter(re.findall(r"(?m)^r22 (.*?)\s*$", part))
        wanted = Counter()
        if row:
            wanted.update(SAYS)
            wanted.update(f"ready {bar['output']} {bar['binding']} {bar['source']}"
                          for bar in row["bars"])
        if said != wanted:
            raise ValueError(f"{client}: said {dict(said)}, expected {dict(wanted)}")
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
        "scenario": "layout", "profile": profile, "layout": layout, "thickness": THICKNESS,
        "golden_differs": GOLDEN_DIFFERS,
        "outputs": [{"id": n, "width": width, "height": height, "scale": scale}
                    for (n, scale), (width, height) in zip(SCALES.items(), sizes)],
        "clients": clients, "cases": CASES, "held_request": False,
        "not_run": [case for case in MATRIX if case not in CASES]}


if __name__ == "__main__":
    if len(sys.argv) != 7 or sys.argv[2] != "layout":
        sys.exit("usage: bar_matrix_layout.py LOG layout base|pointer WxH WxH "
                 "horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
