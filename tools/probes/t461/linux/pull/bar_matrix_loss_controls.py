"""Controls for bar_matrix_loss.py on made-up transcripts. Nothing here is evidence.

With PROFILE WxH WxH LAYOUT it prints the result of a made-up good run instead.
"""
import copy
import json
import sys

from bar_matrix_check import CLIENTS, PROFILES, TEST
from bar_matrix_controls import leaves, put
from bar_matrix_loss import EXITED, EXITED_AGAIN, LOST, STEPS, check, outputs, says, told


def step(name, present, bar, picture):
    areas = [[o["x"], o["y"] + 24 * (o is bar), o["width"], o["height"] - 24 * (o is bar)]
             for o in present]
    return {"step": name, "outputs": present,
            "bar": {"output": bar["id"], "allocation": [3, 1], "width": bar["width"],
                    "height": 24, "picture": picture * 64, "presented": picture * 64},
            "work_areas": areas,
            "click": [bar["x"] + bar["width"] // 4 + bar["width"] // 4, bar["y"] + 12]}


def receipt(client, profile, sizes, layout):
    revision, capabilities = PROFILES[profile]
    steps = []
    for name, over in STEPS:
        present = outputs(sizes, layout, over)
        steps.append(step(name, present, present[0], "a"))
    width, height = sizes[1]
    other = {"id": 2, "x": 0, "y": 0, "width": width, "height": height, "scale": 1}
    row = {
        "client": client, "launches": 1, "processes": 1, "revision": revision,
        "capabilities": capabilities, "told": told(1), "steps": steps,
        "ended": {"revoked": True, "retry": True, "shown": True, "pictures": 0,
                  "work_areas": [[0, 0, width, height]]},
        "next": {"launches": 1, "processes": 1, "welcome_kept": True, "told": told(2),
                 "step": step("again", [other], other, "b")}}
    # A list that two fields share would change in both.
    return json.loads(json.dumps(row))


def transcript(receipts, sizes, first_end="failure"):
    lines = ["launcher guest=6.18.71_1 uid=1000 lock=67108864", "running 1 test", TEST + " "]
    for row in receipts:
        for line in says(sizes):
            lines.append(line.replace("exit=stopped", f"exit={first_end}"))
            if line.endswith("final"):
                lines.append("r20 ack 2 1")
        lines += ["bar-matrix " + json.dumps(row), EXITED_AGAIN + "success"]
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
                for profile in ("legacy", "legacy-off", "legacy-host")
                for layout in ("horizontal", "vertical")]
    count = 0
    for request in requests:
        sizes = request[1]
        good = [receipt(client, *request) for client in CLIENTS]
        log = transcript(good, sizes)
        result = check(log, *request)
        assert sorted(result["cases"] + result["not_run"]) == [f"m{n:02}" for n in range(1, 34)]
        for end in ("success", "signal"):
            check(transcript(good, sizes, end), *request)
        bad_logs = [transcript(good, sizes, "refused")]
        for path, value in leaves(good):
            wrong = ([not value, int(value), None] if type(value) is bool else
                     [None, -1, value + 1] if type(value) is int else [None, -1, "x"])
            # The next launch may have any allocation.
            if path[1:-1] == ("next", "step", "bar", "allocation"):
                wrong.remove(value + 1)
            bad_logs += [transcript(put(good, path, bad), sizes) for bad in wrong]
        for n in range(len(STEPS)):
            fewer, twice, redrawn, moved = (copy.deepcopy(good) for _ in range(4))
            del fewer[0]["steps"][n]
            twice[0]["steps"].insert(n, copy.deepcopy(twice[0]["steps"][n]))
            # A bar that was drawn or placed anew when only its neighbour changed.
            bar = redrawn[0]["steps"][n]["bar"]
            bar["picture"] = bar["presented"] = "c" * 64
            moved[0]["steps"][n]["bar"]["allocation"] = [4, 1]
            bad_logs += [transcript(bad, sizes) for bad in (fewer, twice, redrawn, moved)]
        # A second row, an empty file, a further file and none.
        for other in (["facts_generation=1 outputs=2 connection_epoch=1 content_grant_epoch=1"],
                      told(1) + ["facts_generation=2 outputs=0 connection_epoch=1 "
                                 "content_grant_epoch=1"], told(1) * 2, []):
            bad_logs.append(transcript(put(good, (0, "told"), other), sizes))
        same = copy.deepcopy(good)
        bar = same[0]["next"]["step"]["bar"]
        bar["picture"] = bar["presented"] = "a" * 64
        bad_logs.append(transcript(same, sizes))
        # Every line that a client wrote: missing, twice, wrong, or before its neighbour.
        lines = log.splitlines()
        wrong = {"r20 slider": ("axis 256", "axis 255"), "r20 press": ("A", "B"),
                 "r20 drag": ("128", "127"), "r20 end": ("1", "2"),
                 "loss-step": ("done", "gone")}
        for n, line in enumerate(lines):
            change = next((w for start, w in wrong.items() if line.startswith(start)), None)
            if change is None:
                continue
            assert change[0] in line
            edits = [[], [line] * 2, [line.replace(*change)]]
            if line.startswith("r20 drag"):
                edits += [[line.replace("128", value)] for value in ("0", "256", "129")]
                # The first value is not final, and the last one is.
                edits.append([line.removesuffix(" final") if line.endswith("final")
                              else line + " final"])
            for new in edits:
                bad_logs.append("\n".join(lines[:n] + new + lines[n + 1:]) + "\n")
            after = next(k for k in range(n + 1, len(lines)) if lines[k] != "r20 ack 2 1")
            swapped = lines.copy()
            swapped[n], swapped[after] = swapped[after], swapped[n]
            bad_logs.append("\n".join(swapped) + "\n")
        for line in (LOST, EXITED + "failure", EXITED_AGAIN + "success"):
            bad_logs += [log.replace(line + "\n", "", 1), log.replace(line, f"{line}\n{line}", 1)]
        bad_logs += [
            log.replace("cause=output_removed", "cause=layout", 1),
            log.replace(EXITED_AGAIN + "success", EXITED_AGAIN + "failure", 1),
            log.replace("r20 ack 2 1", "r20 ack 3 1", 1), log.replace("r20 ack 2 1", "r20 steps 1,0", 1),
            transcript(good[:1], sizes), transcript(good[::-1], sizes), log + "r20 press A\n",
            log.replace("p2=empty", "p2=busy"), log + "thread 'main' panicked at\n"]
        for n, bad in enumerate(bad_logs):
            assert bad != log and refused(bad, request), (request, n)
        count += len(bad_logs)
        for other in requests:
            # All three profiles negotiate the same. Only the build of Session differs.
            if other[2] != request[2]:
                assert refused(log, other), (request, other)
                count += 1
    print(f"Refused {count} altered transcripts of {len(requests)} requests")


if __name__ == "__main__":
    if len(sys.argv) == 5:
        request = (sys.argv[1], [tuple(map(int, s.split("x"))) for s in sys.argv[2:4]],
                   sys.argv[4])
        log = transcript([receipt(client, *request) for client in CLIENTS], request[1])
        print("SOPHIA_AGENT_RESULT", json.dumps(check(log, *request), separators=(",", ":")))
    else:
        controls()
