"""Controls for bar_matrix_capacity.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead.
"""
import copy
import json
import sys

from bar_matrix_capacity import PROFILES, SAYS, arrange, check, drawn, state
from bar_matrix_change_controls import transcript as with_steps
from bar_matrix_controls import leaves, put

CLIENTS = ("c", "rust")
SIZES = [(640, 360), (800, 600)]
# Written out, so that the checker's own arithmetic is not its only judge.
PLACES = {
    "horizontal": [[0, 0, 640, 360], [640, 0, 400, 300], [1040, 0, 800, 600],
                   [1840, 0, 640, 360]],
    "vertical": [[0, 0, 640, 360], [0, 360, 400, 300], [0, 660, 800, 600],
                 [0, 1260, 640, 360]],
}


def transcript(receipts):
    return with_steps(receipts, SAYS, [])


def receipt(client, profile, sizes, layout):
    revision, capabilities = PROFILES[profile]
    outputs = arrange(sizes, layout)
    clicks = []
    for n, out in enumerate(outputs):
        actions = [0] * 4
        actions[n] = int(n in (0, 2))
        clicks.append({"output": n + 1, "at": [out["x"] + out["width"] // 4, out["y"] + 12],
                       "actions": actions})
    held = [[1, 1, 1], [3, 2, 1]]
    return {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "outputs": outputs, "ready": state(outputs, held, 0),
        "clicks": clicks, "clicked": state(outputs, held, 1)}


def refused(log, request):
    try:
        check(log, *request)
    except ValueError:
        return True
    return False


def controls():
    requests = [(profile, SIZES, layout)
                for profile in ("base", "pointer") for layout in ("horizontal", "vertical")]
    count = 0
    for request in requests:
        profile, sizes, layout = request
        # Through text, so that no two places share a list.
        good = json.loads(json.dumps([receipt(client, *request) for client in CLIENTS]))
        for row in good:
            assert [[o[k] for k in ("x", "y", "width", "height")]
                    for o in row["outputs"]] == PLACES[layout]
            assert row["outputs"][1]["pixels"] == [801, 600]
            assert row["ready"]["work_areas"] == [
                [x, y + 24 * (n in (0, 2)), w, h - 24 * (n in (0, 2))]
                for n, (x, y, w, h) in enumerate(PLACES[layout])]
        log = transcript(good)
        result = check(log, *request)
        assert result["held_request"] is False and list(result["golden_differs"]) == ["m10"]
        assert sorted(result["cases"] + result["not_run"]) == [f"m{n:02}" for n in range(1, 34)]
        lines = [f"r22 {line}\n" for line in SAYS]
        said = "".join(lines)
        check(log.replace(said, "".join([lines[1], lines[0], *lines[2:]])), *request)
        bad_logs = []
        for path, value in leaves(good):
            wrong = [None, -1, value + 1] if type(value) is int else [None, -1, "x"]
            bad_logs += [transcript(put(good, path, bad)) for bad in wrong]
        for when, repaints in (("ready", 0), ("clicked", 1)):
            for n, size in ((2, 400), (4, 640)):
                # Its bar, its allocation, its reservation and its smaller work area.
                bar, held, kept, area = (copy.deepcopy(good) for _ in range(4))
                picture = drawn(2, size, repaints)
                bar[0][when]["bars"].append({"output": n, "width": size, "height": 24,
                                             "picture": picture, "presented": picture})
                held[0][when]["allocations"].append([n, 9, 1])
                kept[0][when]["reserved"] = sorted([1, 3, n])
                place = area[0][when]["work_areas"][n - 1]
                place[1] += 24
                place[3] -= 24
                bad_logs += [transcript(bad) for bad in (bar, held, kept, area)]
            for reasons in ((2, 1), (1, 1), (2, 2), (1, 4)):
                bad = copy.deepcopy(good)
                rows = bad[0][when]["rows"]
                rows[1]["reason"], rows[3]["reason"] = reasons
                bad_logs.append(transcript(bad))
            # The output without a whole size took the source that output 3 needs.
            bad = copy.deepcopy(good)
            bad[0][when]["rows"][1:3] = [{"output": 2, "binding": 2, "source": 2},
                                         {"output": 3, "reason": 2}]
            bad_logs.append(transcript(bad))
            for n in (0, 1):
                fewer, still = copy.deepcopy(good), copy.deepcopy(good)
                fewer[0][when]["bars"].pop(n)
                still[0][when]["bars"][n] = good[0][
                    "clicked" if when == "ready" else "ready"]["bars"][n]
                bad_logs += [transcript(fewer), transcript(still)]
        for n in (1, 3):
            for other in range(4):
                bad_logs.append(transcript(put(good, (0, "clicks", n, "actions", other), 1)))
        bad_logs += [log.replace(said, said + line, 1)
                     for line in ("r22 ready 2 2 2\n", "r22 ready 4 3 3\n", "r22 action 2 1\n",
                                  "r22 action 4 1\n")]
        for n in range(len(lines)):
            bad_logs += [log.replace(said, "".join(lines[:n] + lines[n + 1:]), 1),
                         log.replace(said, "".join(lines[:n + 1] + lines[n:]), 1)]
        bad_logs += [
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
