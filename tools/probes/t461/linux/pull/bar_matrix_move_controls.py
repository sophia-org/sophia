"""Controls for bar_matrix_move.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead.
"""
import json
import sys

from bar_matrix_check import CLIENTS, EXITED, TEST
from bar_matrix_controls import leaves, put
from bar_matrix_move import check, picture

SIZES = [(640, 360), (800, 600)]
# Written out by hand for 640x360 and 800x600: output 2 at first and away, and target 1 there.
PLACES = {"horizontal": ([640, 0], [680, 40]), "vertical": ([0, 360], [40, 400])}


def receipt(client, profile, sizes, layout):
    (aw, ah), (bw, bh) = sizes
    near, far = (([aw, 0], [aw + 40, 40]) if layout == "horizontal"
                 else ([0, ah], [40, ah + 40]))
    steps = []
    for tone, (name, at, order) in enumerate([
            ("start", near, [1, 2]), ("moved", far, [1, 2]),
            ("reversed", far, [2, 1]), ("back", near, [2, 1])], 1):
        rows = {1: {"id": 1, "x": 0, "y": 0, "width": aw, "height": ah, "scale": 1},
                2: {"id": 2, "x": at[0], "y": at[1], "width": bw, "height": bh, "scale": 1}}
        one, two = picture(1, aw, tone), picture(2, bw, tone)
        old = [{"at": [far[0] + bw // 4, far[1] + 12], "actions": [0, 0]}]
        steps.append({
            "step": name, "outputs": [rows[n] for n in order],
            "published": {"facts": 1, "revision": 3, "rows": [1, 2]},
            "bars": [{"output": 1, "binding": 1, "source": 1, "width": aw, "height": 24,
                      "picture": one, "presented": one},
                     {"output": 2, "binding": 2, "source": 2, "width": bw, "height": 24,
                      "picture": two, "presented": two}],
            "work_areas": [[0, 24, aw, ah - 24], [at[0], at[1] + 24, bw, bh - 24]],
            "allocations": [[3, 1], [4, 1]],
            "clicks": old * (name == "back") + [
                {"at": [aw // 4, 12], "actions": [1, 0]},
                {"at": [at[0] + bw // 4, at[1] + 12], "actions": [0, 1]}]})
    return {"scenario": "move", "client": client, "launches": 1, "processes": 1, "revision": 22,
            "capabilities": "0x430040783" if profile == "base" else "0x470040783",
            "steps": steps}


def transcript(receipts):
    lines = ["launcher guest=6.18.71_1 uid=1000 lock=67108864", "running 1 test", TEST + " "]
    for row in receipts:
        lines += ["r22 ready 1 1 1", "r22 ready 2 2 2", *["r22 action 1 1", "r22 action 2 1"] * 4,
                  "bar-matrix " + json.dumps(row), EXITED + "success"]
    return "\n".join(lines + [
        "test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; "
        "finished in 1.00s",
        "launcher guest complete owner=0 p1=empty p2=empty parent=empty"]) + "\n"


def refused(log, *request):
    try:
        check(log, *request)
    except ValueError:
        return True
    return False


def everywhere(receipts, key, value):
    """One wrong value in every step, which no comparison between steps can find."""
    for n in range(4):
        receipts = put(receipts, (0, "steps", n, *key), value)
    return receipts


def controls():
    count = 0
    requests = [(profile, SIZES, layout) for profile in ("base", "pointer") for layout in PLACES]
    for request in requests:
        profile, _, layout = request
        near, far = PLACES[layout]
        good = [receipt(client, *request) for client in CLIENTS]
        for n, at in enumerate((near, far, far, near)):
            two = next(o for o in good[0]["steps"][n]["outputs"] if o["id"] == 2)
            assert [two["x"], two["y"]] == at
        log = transcript(good)
        result = check(log, *request)
        assert result["cases"] == ["m15"] and "m16" in result["not_run"]
        assert len(result["not_run"]) == 32 and list(result["golden_differs"]) == ["m16"]
        # Either bar can be ready first.
        pair = "r22 ready 1 1 1\nr22 ready 2 2 2\n"
        assert check(log.replace(pair, "r22 ready 2 2 2\nr22 ready 1 1 1\n", 1), *request)
        # No field can go unchecked. A click may take another point, but none of these.
        for path, value in leaves(good):
            wrong = [None, -1, True, "1"]
            if type(value) is int and path[-2] != "at":
                wrong.append(value + 1)
            for bad in wrong:
                assert refused(transcript(put(good, path, bad)), *request), (path, bad)
                count += 1
        step = (0, "steps")
        changed = [
            everywhere(good, ("allocations", 1), [3, 1]),
            everywhere(good, ("bars", 1, "source"), 1),
            everywhere(good, ("published", "rows"), [2, 1]),
            put(good, (*step, 1, "allocations", 1), [5, 1]),
            put(good, (*step, 2, "outputs"), good[0]["steps"][1]["outputs"]),
            # The bar kept its old place, or the click did.
            put(good, (*step, 1, "work_areas"), good[0]["steps"][0]["work_areas"]),
            put(good, (*step, 1, "clicks", 1, "at"), [near[0] + 200, near[1] + 12]),
            # The old place still acts, was not tried, or is the place of today.
            put(good, (*step, 3, "clicks", 0, "actions"), [0, 1]),
            put(good, (*step, 3, "clicks"), good[0]["steps"][3]["clicks"][1:]),
            put(good, (*step, 3, "clicks", 0, "at"), [near[0] + 200, near[1] + 12]),
            put(good, (0, "steps"), good[0]["steps"][:3])]
        bad_logs = [transcript(row) for row in changed] + [
            "", transcript([]), transcript(good[:1]), transcript(good[::-1]),
            transcript([good[0]] * 2), transcript(good + good[:1]),
            log.replace("r22 action 1 1\n", "", 1), log.replace("r22 ready 2 2 2\n", "", 1),
            log.replace("r22 action 2 1\n", "r22 action 2 1\nr22 action 2 1\n", 1),
            log.replace("r22 action 2 1\n", "r22 action 2 2\nr22 popout 2\n", 1),
            log.replace("r22 action 1 1\nr22 action 2 1\n", "r22 action 2 1\nr22 action 1 1\n", 1),
            log + "r22 action 1 1\n",
            log.replace("exit=success", "exit=failure", 1),
            log.replace("1 passed", "0 passed"), log.replace("p2=empty", "p2=busy"),
            log.replace("launcher guest complete", "launcher stopped"),
            log + "thread 'main' panicked at\n",
            log.replace("bar-matrix {", "bar-matrix [", 1)]
        for n, bad in enumerate(bad_logs):
            assert refused(bad, *request), (request, n)
            count += 1
        others = [other for other in requests if other != request] + [
            ("legacy", SIZES, layout), (profile, SIZES[::-1], layout),
            (profile, [SIZES[0]] * 2, layout), (profile, SIZES, "diagonal")]
        for other in others:
            assert refused(log, *other), (request, other)
            count += 1
    print(f"Refused {count} altered transcripts of {len(requests)} move requests")


if __name__ == "__main__":
    if len(sys.argv) == 5:
        request = (sys.argv[1], [tuple(map(int, s.split("x"))) for s in sys.argv[2:4]],
                   sys.argv[4])
        log = transcript([receipt(client, *request) for client in CLIENTS])
        print("SOPHIA_AGENT_RESULT", json.dumps(check(log, *request), separators=(",", ":")))
    else:
        controls()
