"""Controls for bar_matrix_pressure.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead.
"""
import copy
import json
import sys

from bar_matrix_change_controls import transcript as with_steps
from bar_matrix_controls import leaves, put
from bar_matrix_pressure import COUNTS, PROFILES, SAYS, STEPS, check, drawn, outputs

CLIENTS = ("c", "rust")
# Pictures that both SDKs' bars showed in the guest of the lock scenario.
SEEN = {
    (1, 640, 0): "aec8b2cf9822dad75b0ed4f50dbd3c9be0600e3d06ed788099d167d62337076d",
    (2, 800, 0): "0fcd346a9920c621d45c293436a3084e3309ac1086f76d46cc37fbc7c2667dcf",
    (1, 640, 1): "1f852234bdc6e1552a97a0e00b5dd119d84f0590f080e2afc546b66a7f2956ab",
    (2, 800, 1): "dcf1a9287aff685928f9d7fd27d8e567285a695a0c83c1b69153879bf1e7ef63",
}


def transcript(receipts):
    return with_steps(receipts, SAYS, STEPS)


def receipt(client, profile, sizes, layout):
    revision, capabilities = PROFILES[profile]
    present = outputs(sizes, layout, 2, 1)
    steps = []
    for name, actions, repaints in STEPS:
        pictures = [drawn(o["id"], o["width"], n) for o, n in zip(present, repaints)]
        steps.append({
            "step": name, "outputs": present,
            "bars": [{"output": o["id"], "binding": o["id"], "source": o["id"],
                      "width": o["width"], "height": 24, "picture": picture,
                      "presented": picture} for o, picture in zip(present, pictures)],
            "work_areas": [[o["x"], o["y"] + 24, o["width"], o["height"] - 24]
                           for o in present],
            "allocation": [3, 1], "actions": actions})
    return {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "steps": steps,
        "allocations": {"before": [[3, 1], [4, 1]], "after": [[3, 1], [4, 1]]},
        "pressure": {"output": 2, "source": 2, "counts": copy.deepcopy(COUNTS)}}


def refused(log, request):
    try:
        check(log, *request)
    except ValueError:
        return True
    return False


def altered(good, *changes):
    for path, value in changes:
        good = put(good, path, value)
    return transcript(good)


def controls():
    for picture, digest in SEEN.items():
        assert drawn(*picture) == digest, picture
    requests = [(profile, [(640, 360), (800, 600)], layout)
                for profile in ("base", "pointer") for layout in ("horizontal", "vertical")]
    count = 0
    for request in requests:
        good = [receipt(client, *request) for client in CLIENTS]
        log = transcript(good)
        result = check(log, *request)
        assert result["held_request"] is True
        assert sorted(result["cases"] + result["not_run"]) == [f"m{n:02}" for n in range(1, 34)]
        lines = [f"r22 {line}\n" for line in SAYS]
        said = "".join(lines)
        check(log.replace(said, "".join([lines[1], lines[0], *lines[2:]])), *request)
        bad_logs = []
        for path, value in leaves(good):
            if type(value) is bool:
                wrong = [None, not value, int(value)]
            else:
                wrong = [None, -1, value + 1 if type(value) is int else "x"]
            bad_logs += [transcript(put(good, path, bad)) for bad in wrong]
        for n in range(len(STEPS)):
            fewer, twice, one = (copy.deepcopy(good) for _ in range(3))
            del fewer[0]["steps"][n]
            twice[0]["steps"].insert(n, twice[0]["steps"][n])
            one[0]["steps"][n]["bars"].pop()
            bad_logs += [transcript(bad) for bad in (fewer, twice, one)]

        def bar(step, output, repaints):
            place = (0, "steps", step, "bars", output - 1)
            picture = drawn(output, request[1][output - 1][0], repaints)
            return [(place + (key,), picture) for key in ("picture", "presented")]

        def counted(step, key, value):
            return (0, "pressure", "counts", step, key), value
        bad_logs += [
            # The cancelled picture came through, or a later one did in its place.
            altered(good, *bar(1, 2, 1)), altered(good, *bar(2, 2, 1)),
            altered(good, *bar(3, 2, 2)), altered(good, *bar(3, 2, 0)),
            # Bar 1 stood still while the copy for bar 2 was held.
            altered(good, *bar(2, 1, 0), counted(1, "shown", [0, 0])),
            # No cancellation, one on the wrong source, and a second one.
            altered(good, *(counted(n, "cancelled", [0, 0]) for n in range(3))),
            altered(good, *(counted(n, "cancelled", [1, 0]) for n in range(3))),
            altered(good, *(counted(n, "cancelled", [0, 2]) for n in range(3))),
            # A second retry, before and after the copy was let go.
            altered(good, counted(0, "requests", [0, 2])),
            altered(good, counted(2, "requests", [1, 2]), counted(2, "settled", [1, 3])),
            # A second click, as if the retry had needed it.
            altered(good, ((0, "steps", 3, "actions"), [0, 1])),
            log.replace("r22 action 1 1\n", "r22 action 1 1\nr22 action 2 1\n", 1)]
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
