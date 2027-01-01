"""Controls for bar_matrix_change.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead.
"""
import copy
import json
import sys

from bar_matrix_change import CLIENTS, EXITED, MIB, PROFILES, SAYS, STEPS, TEST, check
from bar_matrix_change import outputs
from bar_matrix_controls import leaves, put


def receipt(client, profile, sizes, layout):
    revision, capabilities = PROFILES[profile]
    steps, tone = [], 0
    for name, second, scale, actions in STEPS:
        tone += name in ("held-removed", "settled", "last-click")
        present = outputs(sizes, layout, second, scale)
        right = 8 if name == "replugged-again" else 9
        bars = [{"output": o["id"], "binding": [1, second][o["id"] - 1], "source": o["id"],
                 "width": o["width"] * o["scale"], "height": 24 * o["scale"],
                 "picture": str(tone if o["id"] == 1 else right) * 64,
                 "presented": str(tone if o["id"] == 1 else right) * 64} for o in present]
        steps.append({
            "step": name, "outputs": present, "bars": bars,
            "work_areas": [[o["x"], o["y"] + 24, o["width"], o["height"] - 24]
                           for o in present],
            "allocation": [3, 1], "actions": actions})
    return {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities,
        "reserved": {"outputs": 1, "sources": [4 * MIB, 4 * MIB]}, "steps": steps,
        "targets": {"absent": 0, "returned": 0, "retiring": 0,
                    "replaced": 0, "current": 1, "rescaled": 0},
        "popouts": [{"output": 2, "binding": 2, "end": "removed", "dismissed": 0},
                    {"output": 1, "binding": 1, "end": "dismissed", "dismissed": 1}],
        "held": {"output": 2, "binding": 3, "requests": 1, "retiring": True, "other_shown": 1,
                 "settled_while_held": 0, "settled": 1}}


def transcript(receipts, says=SAYS, steps=STEPS):
    lines = ["launcher guest=6.18.71_1 uid=1000 lock=67108864", "running 1 test", TEST + " "]
    for row in receipts:
        lines += [f"r22 {line}" for line in says]
        lines += [f"change-step {step[0]} done" for step in steps]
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


def controls():
    requests = [(profile, [(640, 360), (800, 600)], layout)
                for profile in ("base", "pointer") for layout in ("horizontal", "vertical")]
    count = 0
    for request in requests:
        good = [receipt(client, *request) for client in CLIENTS]
        log = transcript(good)
        result = check(log, *request)
        assert sorted(result["cases"] + result["not_run"]) == [f"m{n:02}" for n in range(1, 34)]
        bad_logs = []
        for path, value in leaves(good):
            # The allocation of bar 1 may have any number, if it keeps it.
            wrong = [None, -1, value + 1] if type(value) is int else [None, -1, "x"]
            bad_logs += [transcript(put(good, path, bad)) for bad in wrong]
        for n in range(len(STEPS)):
            fewer, twice = copy.deepcopy(good), copy.deepcopy(good)
            del fewer[0]["steps"][n]
            twice[0]["steps"].insert(n, twice[0]["steps"][n])
            bad_logs += [transcript(fewer), transcript(twice)]
        missing = copy.deepcopy(good)
        missing[0]["steps"][1]["bars"].pop()
        bad_logs += [transcript(missing), log + "r22 action 1 1\n"]
        frozen = copy.deepcopy(good)
        for field in ("picture", "presented"):
            frozen[0]["steps"][7]["bars"][1][field] = good[0]["steps"][4]["bars"][1][field]
        bad_logs.append(transcript(frozen))
        # Bar 1 repainted without a click, and not repainted by one.
        for n in range(1, len(STEPS)):
            other = copy.deepcopy(good)
            bar = other[0]["steps"][n]["bars"][0]
            clicked = bar["picture"] != good[0]["steps"][n - 1]["bars"][0]["picture"]
            bar["picture"] = bar["presented"] = (
                good[0]["steps"][n - 1]["bars"][0]["picture"] if clicked else "e" * 64)
            bad_logs.append(transcript(other))
        lines = [f"r22 {line}\n" for line in SAYS]
        said = "".join(lines)
        for n in range(len(lines)):
            bad_logs += [log.replace(said, "".join(lines[:n] + lines[n + 1:]), 1),
                         log.replace(said, "".join(lines[:n + 1] + lines[n:]), 1)]
        # An answer for the popout whose output went.
        bad_logs += [
            log.replace("r22 popout 2\n", "r22 popout 2\nr22 dismiss 2\n", 1),
            "", transcript([]), transcript(good[:1]), transcript(good[::-1]),
            transcript([good[0], good[0]]), transcript(good + good[:1]),
            log.replace("exit=success", "exit=failure", 1),
            log.replace("1 passed", "0 passed"),
            log.replace("p2=empty", "p2=busy"),
            log.replace("launcher guest complete", "launcher stopped"),
            log + "thread 'main' panicked at\n",
            log.replace("bar-matrix {", "bar-matrix [", 1),
        ]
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
