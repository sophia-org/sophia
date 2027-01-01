"""Controls for bar_matrix_check.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead, which
the agent-kit tests start from.
"""
import copy
import json
import sys

from bar_matrix_check import (CLIENTS, EXITED, LIMITS, MIB, PROFILES, SAYS, SAYS_22, TEST,
                              check, legacy as is_legacy)


def receipt(client, profile, sizes, layout):
    (aw, ah), (bw, bh) = sizes
    bx, by = (aw, 0) if layout == "horizontal" else (0, ah)
    legacy = is_legacy(profile)
    one = {"output": 1, "binding": 0 if legacy else 1, "source": 1, "width": aw, "height": 24,
           "picture": "a" * 64, "presented": "a" * 64}
    two = {"output": 2, "binding": 2, "source": 2, "width": bw, "height": 24,
           "picture": "b" * 64, "presented": "b" * 64}
    clicks = [{"at": [20, 4], "output": 1, "actions": 0 if legacy else 1,
               "other_actions": 0},
              {"at": [bx + 20, by + 4], "output": 2, "actions": 1, "other_actions": 0}]
    revision, capabilities = PROFILES[profile]
    count = 1 if legacy else 2
    areas = [[0, 24, aw, ah - 24],
             [bx, by, bw, bh] if legacy else [bx, by + 24, bw, bh - 24]]
    if legacy and layout == "vertical":
        one.update(output=2, width=bw)
        clicks[0].update(at=[bx + 20, by + 4], output=2)
        areas = [[0, 0, aw, ah], [bx, by + 24, bw, bh - 24]]
    return {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "output_rows": count, "sources": count,
        "bars": [one, two][:count],
        "work_areas": areas,
        "clicks": clicks[:count],
        "limits": dict(LIMITS[revision]),
        "extents": {"sources": [4 * MIB] * count, "destinations": [4 * MIB] * 4 * count},
        "discovery": None if legacy else {"asked": 360, "bytes": 40, "rows": 0,
                                          "grant": 1, "channel": 1},
        "popout": None if legacy else {"parent": 1, "pressed": 2, "dismissed": 1, "actions": 0,
                                       "width": 200, "height": 120, "picture": "c" * 64,
                                       "presented": "c" * 64},
        "held": None if legacy else {"output": 1, "requests": 1, "shown": 0, "other_shown": 3,
                                     "settled": 1, "shown_after": 1}}


def transcript(receipts, legacy):
    lines = ["launcher guest=6.18.71_1 uid=1000 lock=67108864", "running 1 test", TEST + " "]
    for row in receipts:
        lines += SAYS if legacy else [
            "r22 ready 1 1 1", "r22 ready 2 2 2",
        ] + [f"r22 {line}" for line, count in SAYS_22.items() for _ in range(count)]
        lines += ["bar-matrix " + json.dumps(row), EXITED + "success"]
    return "\n".join(lines + [
        "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; "
        "finished in 1.00s",
        "launcher guest complete owner=0 p1=empty p2=empty parent=empty"]) + "\n"


def refused(log, request):
    try:
        check(log, *request)
    except ValueError:
        return True
    return False


def leaves(value, path=()):
    """Every value in a receipt, so that no field can go unchecked."""
    if isinstance(value, (dict, list)) and value:
        items = value.items() if isinstance(value, dict) else enumerate(value)
        for key, child in items:
            yield from leaves(child, path + (key,))
    else:
        yield path, value


def put(receipts, path, value):
    changed = copy.deepcopy(receipts)
    place = changed
    for key in path[:-1]:
        place = place[key]
    if value is None:
        del place[path[-1]]
    else:
        place[path[-1]] = value
    return changed


def controls():
    sizes = [(640, 360), (800, 600)]
    requests = [(profile, pair, layout) for profile in PROFILES
                for pair in (sizes, [sizes[0]] * 2) for layout in ("horizontal", "vertical")]
    count = 0
    for request in requests:
        good = [receipt(client, *request) for client in CLIENTS]
        legacy = is_legacy(request[0])
        log = transcript(good, legacy)
        result = check(log, *request)
        assert set(result["cases"]).isdisjoint(result["not_run"])
        assert len(result["cases"]) + len(result["not_run"]) == 33
        assert {"m22", "m23", "m24"} <= set(result["not_run"])
        if legacy and request[2] == "vertical":
            # A coherent bar on the first row with an otherwise correct
            # picture, work area and click still fails the primary rule.
            assert result["cases"] == ["m29", "m31"]
            wrong = copy.deepcopy(good)
            (aw, ah), (bw, bh) = request[1]
            for client in wrong:
                client["bars"][0].update(output=1, width=aw)
                client["work_areas"] = [[0, 24, aw, ah - 24], [0, ah, bw, bh]]
                client["clicks"][0].update(at=[20, 4], output=1)
            assert refused(transcript(wrong, True), request)
            count += 1
        for path, value in leaves(good):
            # A point or a count may take another sound value, but not these.
            wrong = [None, -1, True] + ([value + 1] if type(value) is int else [])
            if path[-2:-1] == ("at",) or path[-1] == "other_shown":
                wrong = [None, -1, 1.5, True, "1"] + ([1] if path[-1] == "other_shown" else [])
            for bad in wrong:
                if bad is None and value is None:
                    continue
                changed = transcript(put(good, path, bad), legacy)
                assert refused(changed, request), (request, path, bad)
                count += 1
        swapped = []
        if legacy:
            # Missing, twice, or ended outside the target, for the first client alone.
            swapped = [log.replace(line + "\n", new, 1) for line in SAYS
                       for new in ("", f"{line}\n{line}\n", "r20 end 2\n")]
        else:
            shared = put(good, (0, "bars", 1, "source"), 1)
            crossed = put(good, (0, "clicks", 1, "at"), good[0]["clicks"][0]["at"])
            single = copy.deepcopy(good)
            for row in single:
                row["bars"].pop()
            alike = copy.deepcopy(good)
            for key in ("picture", "presented"):
                alike[0]["bars"][1][key] = alike[0]["bars"][0][key]
            swapped = [transcript(r, legacy) for r in (shared, crossed, single, alike)]
            # A line missing, twice, or for the other bar, for the first client alone.
            swapped += [log.replace(f"r22 {line}\n", new, 1)
                        for line in [*SAYS_22, "ready 1 1 1", "ready 2 2 2"]
                        for new in ("", f"r22 {line}\n" * 2, "r22 action 2 2\n")]
        bad_logs = swapped + [
            "",
            transcript([], legacy),
            transcript(good[:1], legacy),
            transcript(good[::-1], legacy),
            transcript([good[0], good[0]], legacy),
            transcript(good + good[:1], legacy),
            log.replace("exit=success", "exit=failure", 1),
            log.replace("1 passed", "0 passed"),
            log.replace("p2=empty", "p2=busy"),
            log.replace("launcher guest complete", "launcher stopped"),
            log.replace("running 1 test", "running 0 tests"),
            log.replace("matrix::guest_one", "guest_an_agent"),
            log + "thread 'main' panicked at\n",
            log + EXITED.replace("process_exited", "service_failed") + "x\n",
            log.replace("bar-matrix {", "bar-matrix [", 1),
            log.replace("bar-matrix {", "bar-matrix 1 {", 1),
        ]
        for n, bad in enumerate(bad_logs):
            assert refused(bad, request), (request, n)
            count += 1
        for other in requests:
            # The two legacy builds must measure the same. Only the request tells them apart.
            same = (other[0][:6], *other[1:]) == (request[0][:6], *request[1:])
            assert same or refused(log, other), (request, other)
            count += not same
    print(f"Refused {count} altered transcripts of {len(requests)} requests")


if __name__ == "__main__":
    if len(sys.argv) == 5:
        request = (sys.argv[1], [tuple(map(int, s.split("x"))) for s in sys.argv[2:4]],
                   sys.argv[4])
        log = transcript([receipt(client, *request) for client in CLIENTS], is_legacy(request[0]))
        print("SOPHIA_AGENT_RESULT", json.dumps(check(log, *request), separators=(",", ":")))
    else:
        controls()
