"""Judge one fixed-output run of the bar matrix: both SDK clients, one launch each.

The guest prints what it measured. This works out what each value must be, and
names every row of the matrix that the run did not cover.
"""
from collections import Counter
from pathlib import Path
import json
import re
import sys

from named_bar_check import EXITED, THICKNESS, verify

TEST = ("test live_session::metadata_shell::component_session::reconnect_tests::one_output::"
        "matrix::guest_one_connection_serves_both_outputs ...")
# The revision and the welcomed capabilities. Legacy is the one-output shape, in a build
# with the output bindings, in one without, and in one with the two-output host.
PROFILES = {
    "legacy": (20, "0x70040783"),
    "legacy-off": (20, "0x70040783"),
    "legacy-host": (20, "0x70040783"),
    "base": (22, "0x430040783"),
    "pointer": (22, "0x470040783"),
}
CLIENTS = ("c", "rust")
# Both revision 20 clients are sliders. Their target gets a press and its end inside, and no
# Action. Each client says so itself, once.
SAYS = ["r20 press A", "r20 end 1"]
# What a revision 22 client says, and how often. Each bar is clicked once alone. During the
# held copy bar 1 is clicked once and bar 2 twice. Last, bar 1 opens the popout and a press
# on bar 2 closes it.
SAYS_22 = {"action 1 1": 2, "action 2 1": 3, "action 1 2": 1, "popout 1": 1, "dismiss 1": 1}
MIB = 1 << 20
# One image may take less than its source or destination holds. The older
# revisions keep what a lone bar is granted today.
LIMITS = {
    20: {"resource": 4 * MIB, "staging": 4 * MIB, "resident": 12 * MIB, "retiring": 8 * MIB,
         "places": None, "bar_sources": None, "bar_source_bytes": None},
    22: {"resource": 2 * MIB, "staging": 4 * MIB, "resident": 12 * MIB, "retiring": 12 * MIB,
         "places": 6,
         "bar_sources": 2, "bar_source_bytes": 4 * MIB},
}
MATRIX = [f"m{n:02}" for n in range(1, 34)]


def legacy(profile):
    return profile.startswith("legacy")


def cases(profile, sizes, layout):
    """The matrix rows that one run covers."""
    if legacy(profile):
        return ["m29", "m31"] if layout == "vertical" else ["m29"]
    return (["m01" if sizes[0] == sizes[1] else "m02"]
            + ["m03"] * (layout == "vertical") + ["m21"])


def whole(value, least):
    return type(value) is int and value >= least


def judge(text, client, profile, sizes, layout):
    """One client's measurements. A value is fixed by the request or checked by a rule."""
    row = json.loads(text)
    (aw, ah), (bw, bh) = sizes
    bx, by = (aw, 0) if layout == "horizontal" else (0, ah)
    full = {1: (0, 0, aw, ah), 2: (bx, by, bw, bh)}
    primary = 2 if layout == "vertical" else 1
    served = [primary] if legacy(profile) else [1, 2]
    sources = [1] if legacy(profile) else [1, 2]
    revision, capabilities = PROFILES[profile]
    bars = row["bars"]
    # The first binding of a connection is 1, with no gap. A legacy bar has none.
    bindings = [0] if legacy(profile) else [1, 2]
    numbers = [bar[key] for bar in bars for key in ("binding", "source")]
    if (not all(whole(n, 0) for n in numbers)
            or sorted(numbers[::2]) != bindings or sorted(numbers[1::2]) != sources):
        raise ValueError(f"{client}: bindings or sources are missing or shared")
    for bar in bars:
        if not re.fullmatch("[0-9a-f]{64}", bar["picture"]):
            raise ValueError(f"{client}: no picture digest")
    if len({bar["picture"] for bar in bars}) != len(bars):
        raise ValueError(f"{client}: both bars have one picture, so a swap would not show")
    for click, n in zip(row["clicks"], served):
        x, y = click["at"]
        left, top, width, _ = full[n]
        if not (whole(x, left) and whole(y, top)
                and x < left + width and y < top + THICKNESS):
            raise ValueError(f"{client}: a click missed the bar on output {n}")
    popout = row["popout"]
    if popout is not None and not re.fullmatch("[0-9a-f]{64}", popout["picture"]):
        raise ValueError(f"{client}: no popout digest")
    discovery = row["discovery"]
    if discovery is not None and not whole(discovery["grant"], 1):
        raise ValueError(f"{client}: discovery names no grant")
    expected = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "output_rows": len(served), "sources": len(served),
        "bars": [{
            "output": n, "binding": bar["binding"], "source": bar["source"],
            "width": full[n][2], "height": THICKNESS, "picture": bar["picture"],
            # What the output showed where the bar is.
            "presented": bar["picture"]} for n, bar in zip(served, bars)],
        "work_areas": [
            [x, y + THICKNESS, w, h - THICKNESS] if n in served else [x, y, w, h]
            for n, (x, y, w, h) in full.items()],
        "clicks": [{"at": click["at"], "output": n,
                    "actions": 0 if legacy(profile) else 1, "other_actions": 0}
                   for n, click in zip(served, row["clicks"])],
        "limits": LIMITS[revision],
        # Mapped sizes: a source and a pair of destinations each for bar and popout.
        "extents": {"sources": [4 * MIB] * len(served),
                    "destinations": [4 * MIB] * 4 * len(served)},
        "discovery": None, "popout": None, "held": None}
    if not legacy(profile):
        # A read of the longest SP2D before any bar is granted: the prefix and no rows.
        expected["discovery"] = {"asked": 360, "bytes": 40, "rows": 0,
                                 "grant": discovery["grant"], "channel": discovery["grant"]}
        # A press on the other bar closes the popout and does nothing else.
        expected["popout"] = {"parent": 1, "pressed": 2, "dismissed": 1, "actions": 0,
                              "width": 200, "height": 120, "picture": popout["picture"],
                              "presented": popout["picture"]}
        # One copy request for output 1 waits while output 2 goes on.
        other = row["held"]["other_shown"]
        if not whole(other, 2):
            raise ValueError(f"{client}: output 2 did not go on during the held copy")
        expected["held"] = {"output": 1, "requests": 1, "shown": 0, "other_shown": other,
                            "settled": 1, "shown_after": 1}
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
    except (KeyError, TypeError, AttributeError) as error:
        raise ValueError(f"malformed receipt: {error!r}") from error
    # What each client wrote before its own receipt.
    parts = re.split(r"(?m)^bar-matrix .*$", log)
    for client, part, row in zip(CLIENTS, parts, clients):
        if legacy(profile):
            said = [part.count(line) for line in SAYS]
            if said != [1] * len(SAYS):
                raise ValueError(f"{client}: the client did not answer one click: {said}")
            continue
        said = Counter(re.findall(r"(?m)^r22 (.*?)\s*$", part))
        wanted = Counter(SAYS_22)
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
    ran = cases(profile, sizes, layout)
    return {
        "op": "bar-matrix", "desktop": "disposable", "stopped": True, "groups_empty": True,
        "scenario": "fixed", "profile": profile, "layout": layout,
        "outputs": [{"id": n, "width": w, "height": h} for n, (w, h) in enumerate(sizes, 1)],
        "clients": clients, "cases": ran,
        "held_request": not legacy(profile),
        "not_run": [case for case in MATRIX if case not in ran]}


if __name__ == "__main__":
    if (len(sys.argv) != 7 or sys.argv[2] != "fixed" or sys.argv[3] not in PROFILES
            or sys.argv[6] not in ("horizontal", "vertical")):
        sys.exit("usage: bar_matrix_check.py LOG fixed legacy|legacy-off|legacy-host|base|pointer "
                 "WxH WxH horizontal|vertical")
    try:
        sizes = [tuple(map(int, size.split("x"))) for size in sys.argv[4:6]]
        result = check(Path(sys.argv[1]).read_text(), sys.argv[3], sizes, sys.argv[6])
    except ValueError as error:
        sys.exit(str(error))
    print("SOPHIA_AGENT_RESULT", json.dumps(result, separators=(",", ":")))
