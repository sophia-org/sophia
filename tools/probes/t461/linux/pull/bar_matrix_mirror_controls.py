"""Controls for bar_matrix_mirror.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead.
"""
import copy
import json
import sys

from bar_matrix_change_controls import transcript as with_steps
from bar_matrix_controls import leaves, put
from bar_matrix_mirror import MIB, PROFILES, SAYS, STEPS, check, outputs

CLIENTS = ("c", "rust")


def transcript(receipts):
    return with_steps(receipts, SAYS, STEPS)


def receipt(client, profile, sizes, layout):
    revision, capabilities = PROFILES[profile]
    present = outputs(sizes, layout, 2, 1)
    # The digit of each output's bar in each step. The whole output has the next one.
    tones = [(1, 5), (3, 5), (3, 7)]

    def head(number, tone):
        return {"head": number, "bar": str(tone) * 64, "whole": str(tone + 1) * 64}

    return {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities,
        "steps": [{
            "step": name, "outputs": present,
            "bars": [{
                "output": o["id"], "binding": o["id"], "source": o["id"], "width": o["width"],
                "height": 24, "picture": str(tone) * 64, "presented": str(tone) * 64}
                for o, tone in zip(present, both)],
            "work_areas": [[o["x"], o["y"] + 24, o["width"], o["height"] - 24]
                           for o in present],
            "allocation": [3, 1], "actions": actions}
            for (name, actions), both in zip(STEPS, tones)],
        "allocations": {"before": [[3, 1], [4, 1]], "after": [[3, 1], [4, 1]]},
        "mirror": {
            "sources": [4 * MIB, 4 * MIB],
            "heads": [[[head(1, a), head(2, a)], [head(3, b)]] for a, b in tones],
            "flips": [[head(1, 3), head(2, 1)], [head(1, 3), head(2, 3)]]}}


def refused(log, request):
    try:
        check(log, *request)
    except ValueError:
        return True
    return False


def altered(good):
    """A wrong run that still has every field, for the group and for the other output."""
    def change(edit):
        bad = copy.deepcopy(good)
        edit(bad[0], bad[0]["mirror"])
        return bad

    def third(row, mirror):
        """A bar of its own for the second head."""
        mirror["sources"].append(4 * MIB)
        for key in ("before", "after"):
            row["allocations"][key].append([5, 1])

    def behind(row, mirror):
        mirror["heads"][1][0][1] = mirror["heads"][0][0][1]
        mirror["heads"][2][0][1] = mirror["heads"][0][0][1]

    def together(row, mirror):
        mirror["flips"][0][1] = mirror["flips"][1][1]

    def swapped(row, mirror):
        mirror["flips"][0] = [dict(mirror["heads"][0][0][0]), dict(mirror["heads"][1][0][1])]

    def still(row, mirror):
        """A click on output 2 that changed nothing."""
        mirror["heads"][2][1] = mirror["heads"][1][1]
        for key in ("picture", "presented"):
            row["steps"][2]["bars"][1][key] = row["steps"][1]["bars"][1][key]

    def alike(row, mirror):
        """One picture for both outputs."""
        for n, step in enumerate(mirror["heads"]):
            step[1][0].update(bar=step[0][0]["bar"], whole=step[0][0]["whole"])
            for key in ("picture", "presented"):
                row["steps"][n]["bars"][1][key] = step[0][0]["bar"]

    def one_head(row, mirror):
        for step in mirror["heads"]:
            step[0].pop()

    return [change(edit)
            for edit in (third, behind, together, swapped, still, alike, one_head)]


def controls():
    requests = [(profile, [(640, 360), (801, 601)], layout)
                for profile in ("base", "pointer") for layout in ("horizontal", "vertical")]
    count = 0
    for request in requests:
        good = [receipt(client, *request) for client in CLIENTS]
        log = transcript(good)
        result = check(log, *request)
        assert result["cases"] == ["m09"] and not result["held_request"]
        assert sorted(result["cases"] + result["not_run"]) == [f"m{n:02}" for n in range(1, 34)]
        lines = [f"r22 {line}\n" for line in SAYS]
        said = "".join(lines)
        check(log.replace(said, "".join([lines[1], lines[0], *lines[2:]])), *request)
        bad_logs = [transcript(bad) for bad in altered(good)]
        for path, value in leaves(good):
            wrong = [None, -1, value + 1] if type(value) is int else [None, -1, "x", "9" * 64]
            # Nothing else in a receipt says what the whole of output 2 shows at the end.
            if path[1:] == ("mirror", "heads", 2, 1, 0, "whole"):
                wrong.pop()
            bad_logs += [transcript(put(good, path, bad)) for bad in wrong]
        for n in range(len(STEPS)):
            fewer, twice = copy.deepcopy(good), copy.deepcopy(good)
            del fewer[0]["steps"][n], fewer[0]["mirror"]["heads"][n]
            twice[0]["steps"].insert(n, twice[0]["steps"][n])
            bad_logs += [transcript(fewer), transcript(twice)]
        for n in range(len(lines)):
            bad_logs += [log.replace(said, "".join(lines[:n] + lines[n + 1:]), 1),
                         log.replace(said, "".join(lines[:n + 1] + lines[n:]), 1)]
        bad_logs += [
            log.replace(said, "".join([*lines[:2], lines[3], lines[2]]), 1),
            transcript(good[:1]), transcript(good[::-1]), log + "r22 action 1 1\n",
            log.replace("exit=success", "exit=failure", 1),
            log.replace("p2=empty", "p2=busy"), log + "thread 'main' panicked at\n"]
        for n, bad in enumerate(bad_logs):
            assert bad != log and refused(bad, request), (request, n)
        count += len(bad_logs)
        for other in requests:
            assert other == request or refused(log, other), (request, other)
            count += other != request
    print(f"Refused {count} altered transcripts of {len(requests)} requests")


if __name__ == "__main__":
    if len(sys.argv) == 5:
        request = (sys.argv[1], [tuple(map(int, s.split("x"))) for s in sys.argv[2:4]],
                   sys.argv[4])
        log = transcript([receipt(client, *request) for client in CLIENTS])
        print("SOPHIA_AGENT_RESULT", json.dumps(check(log, *request), separators=(",", ":")))
    else:
        controls()
