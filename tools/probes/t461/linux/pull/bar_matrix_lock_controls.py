"""Controls for bar_matrix_lock.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead.
"""
import copy
import json
import sys

from bar_matrix_change_controls import transcript as with_steps
from bar_matrix_controls import leaves, put
from bar_matrix_lock import PROFILES, SAYS, STEPS, black, check, outputs

CLIENTS = ("c", "rust")


def transcript(receipts):
    return with_steps(receipts, SAYS, STEPS)


def receipt(client, profile, sizes, layout):
    revision, capabilities = PROFILES[profile]
    present = outputs(sizes, layout, 2, 1)
    steps = []
    for name, actions in STEPS:
        bars = []
        for o in present:
            picture = str(o["id"] + 4 * (name == "clicked")) * 64
            bars.append({
                "output": o["id"], "binding": o["id"], "source": o["id"], "width": o["width"],
                "height": 24, "picture": picture,
                "presented": black(o["width"], 24) if name == "covered" else picture})
        steps.append({
            "step": name, "outputs": present, "bars": bars,
            "work_areas": [[o["x"], o["y"] + 24, o["width"], o["height"] - 24]
                           for o in present],
            "allocation": [3, 1], "actions": actions})
    return {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "steps": steps,
        "allocations": {"before": [[3, 1], [4, 1]], "after": [[3, 1], [4, 1]]},
        "lock": {
            "epoch": 1, "outputs": 2, "heads": 2,
            "cover": [black(o["width"], o["height"]) for o in present],
            "clicks": [[o["x"] + o["width"] // 4, o["y"] + 12] for o in present],
            "dismissed": 0, "replayed": {"covering": 0, "covered": 0, "returned": 0}}}


def refused(log, request):
    try:
        check(log, *request)
    except ValueError:
        return True
    return False


def controls():
    requests = [(profile, [(640, 360), (801, 601)], layout)
                for profile in ("base", "pointer") for layout in ("horizontal", "vertical")]
    count = 0
    for request in requests:
        good = [receipt(client, *request) for client in CLIENTS]
        log = transcript(good)
        result = check(log, *request)
        assert sorted(result["cases"] + result["not_run"]) == [f"m{n:02}" for n in range(1, 34)]
        lines = [f"r22 {line}\n" for line in SAYS]
        said = "".join(lines)
        check(log.replace(said, "".join([lines[1], lines[0], *lines[2:]])), *request)
        bad_logs = []
        for path, value in leaves(good):
            wrong = [None, -1, value + 1] if type(value) is int else [None, -1, "x"]
            bad_logs += [transcript(put(good, path, bad)) for bad in wrong]
        for n in range(len(STEPS)):
            fewer, twice, one = (copy.deepcopy(good) for _ in range(3))
            del fewer[0]["steps"][n]
            twice[0]["steps"].insert(n, twice[0]["steps"][n])
            one[0]["steps"][n]["bars"].pop()
            bad_logs += [transcript(bad) for bad in (fewer, twice, one)]
        for n in (0, 1):
            # A bar that stayed in sight, and one that did not answer its click.
            seen, dead, blank = (copy.deepcopy(good) for _ in range(3))
            bar = seen[0]["steps"][1]["bars"][n]
            bar["presented"] = bar["picture"]
            bar = dead[0]["steps"][3]["bars"][n]
            bar["picture"] = bar["presented"] = dead[0]["steps"][0]["bars"][n]["picture"]
            for step in blank[0]["steps"][:3]:
                bar = step["bars"][n]
                bar["picture"] = bar["presented"] = black(bar["width"], 24)
            bad_logs += [transcript(bad) for bad in (seen, dead, blank)]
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
