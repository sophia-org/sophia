"""Controls for bar_matrix_unplug.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead.
"""
import copy
import json
import sys

from bar_matrix_change_controls import transcript as with_steps
from bar_matrix_controls import leaves, put
from bar_matrix_unplug import COUNTS, PROFILES, SAYS, STEPS, arranged, bar_picture, check

CLIENTS = ("c", "rust")
POPOUT = "5" * 64


def transcript(receipts):
    return with_steps(receipts, SAYS, STEPS)


def receipt(client, profile, sizes, layout):
    revision, capabilities = PROFILES[profile]
    steps, both = [], arranged(sizes, layout, True)
    scale = both[1]["scale"]
    for name, there, second, actions, repaints in STEPS:
        present = both if there else both[:1]
        bars, areas = [], []
        for o, binding, count in zip(present, [1, second], repaints):
            top = 24 if binding else 0
            areas.append([o["x"], o["y"] + top, o["width"], o["height"] - top])
            if binding:
                picture = bar_picture(o, count)
                bars.append({"output": o["id"], "binding": binding, "source": o["id"],
                             "width": o["width"] * o["scale"], "height": 24 * o["scale"],
                             "picture": picture, "presented": picture})
        steps.append({"step": name, "outputs": present, "bars": bars, "work_areas": areas,
                      "allocation": [3, 1], "actions": actions})
    return {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "steps": steps, "allocations": [[3, 1], [4, 1]],
        "unplug": {
            "binding": 2, "source": 2,
            "popout": {"output": 2, "shown": 1, "width": 200 * scale, "height": 120 * scale,
                       "picture": POPOUT, "presented": POPOUT, "copy_held": True},
            "retiring": [True, True], "counts": copy.deepcopy(COUNTS),
            "supplied_cancellations": [0, 0],
            "returned_pictures": [bar_picture(both[1], 0)],
            "injected": {"old_targets": 2, "old": [0, 0, 0], "current": 1}}}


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
        bad_logs = [log.replace(said, "".join([lines[1], lines[0], *lines[2:]]), 1)]
        for path, value in leaves(good):
            # Output 2 may have any allocation that output 1 has not, if it keeps it.
            free = path[1:3] == ("allocations", 1)
            if type(value) is bool:
                wrong = [None, not value, int(value)]
            else:
                wrong = [None, -1, value + 1 if type(value) is int else "x"]
            bad_logs += [transcript(put(good, path, bad)) for bad in wrong[:2 if free else 3]]
        for n in range(len(STEPS)):
            fewer, twice, one = (copy.deepcopy(good) for _ in range(3))
            del fewer[0]["steps"][n]
            twice[0]["steps"].insert(n, twice[0]["steps"][n])
            one[0]["steps"][n]["bars"].pop()
            bad_logs += [transcript(bad) for bad in (fewer, twice, one)]
        both = arranged(*request[1:], True)

        def bar(step, output, repaints):
            place = (0, "steps", step, "bars", output - 1)
            return [(place + (key,), bar_picture(both[output - 1], repaints))
                    for key in ("picture", "presented")]

        def at(*path):
            return (0, "unplug", *path)
        fresh, late = (bar_picture(both[1], n) for n in (0, 1))
        rebound = copy.deepcopy(good)
        rebound[0]["steps"][4]["bars"].append(rebound[0]["steps"][5]["bars"][1])
        bad_logs += [
            # The popout was not on screen, or no copy was held, when output 2 went.
            altered(good, (at("popout", "shown"), 0)),
            altered(good, (at("popout", "copy_held"), False), (at("counts", 0), [0, 0])),
            altered(good, (at("counts"), [[1, 1]] * 4 + [[2, 2]])),
            # Output 1 stood still while the old binding was there.
            altered(good, *(change for n in range(3, 8) for change in bar(n, 1, 0))),
            # Bar 1 did not keep its binding, or its picture, when output 2 joined.
            altered(good, ((0, "steps", 1, "bars", 0, "binding"), 3)),
            altered(good, *bar(1, 1, 1)),
            # Output 1 took no click when it was alone again.
            altered(good, ((0, "steps", 8, "actions"), [0, 0]), *bar(8, 1, 1)),
            # The output had a bar again too early.
            transcript(rebound), altered(good, (at("retiring"), [True, False])),
            # The late copy settled twice, or never.
            altered(good, (at("counts", 3), [1, 2]), (at("counts", 4), [2, 3])),
            altered(good, (at("counts", 3), [1, 0]), (at("counts", 4), [2, 1])),
            # The late picture came through, in the end or only for a moment.
            altered(good, *bar(5, 2, 1), (at("returned_pictures"), [late])),
            altered(good, (at("returned_pictures"), [late, fresh])),
            altered(good, (at("returned_pictures"), [])),
            # An old target was taken at one of the three times, or no current one.
            *(altered(good, (at("injected", "old", n), 1)) for n in range(3)),
            altered(good, (at("injected", "current"), 0)),
            # The returned bar never took a click.
            altered(good, ((0, "steps", 7, "actions"), [0, 0]), *bar(7, 2, 1)),
            # Both outputs have one allocation.
            altered(good, ((0, "allocations", 1), [3, 1])),
            # The binding that came back is the old one.
            altered(good, *(((0, "steps", n, "bars", 1, "binding"), 2) for n in range(5, 8))),
            # The popout was shown before the second click was taken.
            log.replace(said, "".join([*lines[:3], lines[4], lines[3], *lines[5:]]), 1)]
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
