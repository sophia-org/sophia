"""Controls for bar_matrix_layout.py on made-up transcripts. Nothing here is evidence."""
import copy
import json

from bar_matrix_check import CLIENTS, EXITED, TEST
from bar_matrix_controls import leaves, put
from bar_matrix_layout import SAYS, check, picture

SIZES = [(640, 360), (800, 600)]
# Written out by hand for 640x360 at scale 1 and 800x600 at scale 2.
PLACES = {"horizontal": ([-680, -40], [680, 40, 400, 300], [680, 64, 400, 276]),
          "vertical": ([-40, -400], [40, 400, 400, 300], [40, 424, 400, 276])}
# The pictures do not change between requests.
ONE, TWO = picture(1, 640, 24), picture(2, 800, 48)
POPOUT = picture(2, 400, 240, popout=True)


def receipt(client, profile, layout):
    asked, bounds, work = PLACES[layout]
    return {
        "scenario": "layout", "client": client, "launches": 1, "processes": 1, "revision": 22,
        "capabilities": "0x430040783" if profile == "base" else "0x470040783",
        "thickness": 24,
        "outputs": [
            {"output": 1, "scale": 1, "pixels": [640, 360], "asked": asked,
             "bounds": [0, 0, 640, 360]},
            {"output": 2, "scale": 2, "pixels": [800, 600], "asked": [0, 0],
             "bounds": bounds}],
        "bars": [{"output": 1, "binding": 1, "source": 1, "width": 640, "height": 24,
                  "picture": ONE, "presented": ONE},
                 {"output": 2, "binding": 2, "source": 2, "width": 800, "height": 48,
                  "picture": TWO, "presented": TWO}],
        "work_areas": [[0, 24, 640, 336], work],
        "clicks": [{"at": at, "output": n, "target": target, "actions": 1, "other_actions": 0}
                   for at, n, target in (
                       ([160, 12], 1, 1), ([bounds[0] + 100, bounds[1] + 12], 2, 1),
                       ([bounds[0] + 300, bounds[1] + 12], 2, 2))],
        "popout": {"parent": 2, "pressed": 1, "dismissed": 1, "actions": 0, "width": 400,
                   "height": 240, "picture": POPOUT, "presented": POPOUT}}


def transcript(receipts):
    lines = ["launcher guest=6.18.71_1 uid=1000 lock=67108864", "running 1 test", TEST + " "]
    for row in receipts:
        lines += ["r22 ready 1 1 1", "r22 ready 2 2 2", *(f"r22 {line}" for line in SAYS),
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


def controls():
    count = 0
    requests = [(profile, SIZES, layout) for profile in ("base", "pointer") for layout in PLACES]
    for request in requests:
        profile, _, layout = request
        good = [receipt(client, profile, layout) for client in CLIENTS]
        log = transcript(good)
        result = check(log, *request)
        assert result["cases"] == ["m04", "m05", "m06", "m07"] and len(result["not_run"]) == 29
        assert result["clients"] == good
        # No field can go unchecked. A click may take another point, but none of these.
        for path, value in leaves(good):
            wrong = [None, -1, True, "1"]
            if type(value) is int and path[-2] != "at":
                wrong.append(value + 1)
            for bad in wrong:
                assert refused(transcript(put(good, path, bad)), *request), (path, bad)
                count += 1
        assert result["thickness"] == 24 and list(result["golden_differs"]) == ["m07"]
        x, y = good[0]["clicks"][0]["at"]
        far = PLACES[layout][1]
        bars = copy.deepcopy(good)
        bars[0]["bars"][0], bars[0]["bars"][1] = bars[0]["bars"][1], bars[0]["bars"][0]
        small = put(put(good, (0, "bars", 1, "height"), 24), (0, "bars", 1, "picture"),
                    picture(2, 800, 24))
        bad_logs = [
            "", transcript([]), transcript(good[:1]), transcript(good[::-1]),
            transcript([good[0]] * 2), transcript(good + good[:1]), transcript(bars),
            transcript(small),
            # The right half, below the bar, and the same point on the other output. Then the
            # place of target 2 if somebody takes its pixels for logical units.
            transcript(put(good, (0, "clicks", 0, "at"), [x + 320, y])),
            transcript(put(good, (0, "clicks", 2, "at"), [far[0] + 600, far[1] + 12])),
            transcript(put(good, (0, "clicks", 0, "at"), [x, y + 24])),
            transcript(put(good, (0, "clicks", 1, "at"), [x, y])),
            *(log.replace(line + "\n", new, 1)
              for line in ("r22 ready 1 1 1", "r22 ready 2 2 2", *(f"r22 {s}" for s in SAYS))
              for new in ("", f"{line}\n{line}\n", "r22 popout 1\n")),
            log + "r22 action 1 1\n",
            log.replace("exit=success", "exit=failure", 1),
            log.replace("1 passed", "0 passed"), log.replace("p2=empty", "p2=busy"),
            log.replace("launcher guest complete", "launcher stopped"),
            log + "thread 'main' panicked at\n",
            log.replace("bar-matrix {", "bar-matrix [", 1)]
        for n, bad in enumerate(bad_logs):
            assert refused(bad, *request), (request, n)
            count += 1
        for other in requests:
            assert other == request or refused(log, *other), (request, other)
        for other in (("legacy", SIZES, layout), (profile, SIZES[::-1], layout),
                      (profile, [(640, 360), (801, 600)], layout),
                      (profile, [(640, 360), (800, 286)], layout), (profile, SIZES, "diagonal")):
            assert refused(log, *other), other
            count += 1
    print(f"Refused {count} altered transcripts of {len(requests)} layout requests")


if __name__ == "__main__":
    controls()
