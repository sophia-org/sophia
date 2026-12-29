"""Validate one disposable Linux launch matrix. Reject partial output."""
import itertools
import re
import sys
from pathlib import Path


def verify(text, *, require_streams=False, require_listener=False, crunch=False):
    def need(ok, detail):
        if not ok:
            raise ValueError(detail)

    need("guest failure" not in text and "FAILED" not in text, "guest failure")
    head, *cases = re.split(r"(?m)^case suite=", text)
    need(head.count("control task_peak=4 fifth=EAGAIN depth=2 drained=32768 populated=0") == 1,
         "missing task limit control")
    need(len(cases) == 8, "wrong case count")
    need(text.count("guest complete SDK launches=16 cases=8") == 1 and
         "guest complete SDK launches=16 cases=8" in cases[-1], "missing shutdown")
    sample = r" current=\d+ peak=\d+ kernel=\d+ sock=\d+ swap=0$"
    for stage, tasks in (("full", "[1-4]"), ("end", "0")):
        need(len(re.findall(rf"(?m)^sample control-{stage} tasks={tasks}" + sample, head)) == 1,
             "incomplete task control")
    require_listener |= crunch
    streams = [line for line in head.splitlines()
               if line.startswith(("stream ", "sample stream-"))]
    if require_streams or require_listener or streams:
        need(len(streams) == 14, "incomplete writer controls")
        pids = set()
        options = set()
        for index, chunk in enumerate((1, 8192)):
            start, *rows, end = streams[7 * index:7 * (index + 1)]
            pair = re.fullmatch(rf"stream chunk={chunk} first=(\d+) copy=(\d+)", start)
            need(pair and min(map(int, pair.groups())) > 1, "wrong stream identity")
            pids.update(map(int, pair.groups()))
            stages = (("ready", 1), ("full", 1), ("first-end", 0), ("eof", 1), ("copy-end", 0))
            for row, (stage, tasks) in zip(rows, stages):
                need(re.fullmatch(rf"sample stream-{stage} tasks={tasks}" + sample, row),
                     "wrong stream sample")
            result = re.fullmatch(
                r"stream done rcvbuf=(\d+) sndbuf=(\d+) queued=(\d+) drained=(\d+) marker=1 eof_live=1",
                end)
            need(result, "missing writer outcome")
            receive, send, queued, drained = map(int, result.groups())
            need(min(receive, send, queued) > 0 and queued == drained, "wrong stream accounting")
            options.add((receive, send))
        need(len(pids) == 4 and len(options) == 1, "mismatched stream controls")
    listeners = [line for line in text.splitlines()
                 if line.startswith(("listener ", "sample listener-"))]
    if require_listener or listeners:
        need(streams and len(listeners) == 18 and all(line in head for line in listeners),
             "incomplete listener controls")
        observed = {}
        for i, (phase, chunk) in enumerate(itertools.product(("pending", "accepted"),
                                                            (1, 8192, 32768))):
            full, end, receipt = listeners[3 * i:3 * i + 3]
            need(re.fullmatch("sample listener-full tasks=1" + sample, full) and
                 re.fullmatch("sample listener-end tasks=0" + sample, end),
                 "wrong listener population")
            match = re.fullmatch(
                rf"listener phase={phase} chunk={chunk} pid=(\d+) rcvbuf=(\d+) sndbuf=(\d+) "
                r"queued=(\d+) outq=(\d+) unread=(\d+) drained=(\d+) rights=0 peak_tasks=1 eof=1",
                receipt)
            need(match, "missing listener observation")
            pid, receive, send, queued, outq, unread, drained = map(int, match.groups())
            need(pid > 1 and pid not in pids, "repeated writer")
            pids.add(pid)
            need(min(receive, send, queued) > 0 and queued == unread == drained
                 and outq >= max(queued, send), "wrong listener accounting")
            values = (receive, send, queued, outq)
            need(observed.setdefault(chunk, values) == values, "listener phase mismatch")
        need(len({v[:2] for v in observed.values()}) == 1, "changed socket settings")
        if crunch:
            # Pinned x86-64 image. Check the independent sender-accounting
            # prediction, even if two identically altered phases agree.
            image = "23b880aa693264acd9d81c4858982803c36650eb3ad06471bc9d95c6e20aba2d"
            need(head.startswith(image + "  "), "wrong Crunch guest kernel")
            default = 212992
            for size, cost in ((1, 768), (8192, 8960), (32768, 33536)):
                writes = (default + cost - 1) // cost
                need(observed[size] == (default, default, writes * size, writes * cost),
                     "unexpected Crunch listener result")
    expected = itertools.product(("supplied", "resident"), ("c", "rust"), (0, 1))
    serial = 0
    seen = set()
    for case, (suite, sdk, frames) in zip(cases, expected):
        label = f"/{suite} sdk=/{sdk} frames={frames}"
        need(case.splitlines()[0] == label, label)
        name = "sdk_retained_frames" if frames else "sdk_panel_with_window_and_neighbours"
        need(case.count("::peers::" + name + " ...") == 1, "missing test")
        need(case.count("test result: ok. 1 passed; 0 failed; 0 ignored;") == 1,
             "missing passing result")
        need(case.count("case complete") == 1, "incomplete case")
        rows = re.findall(r"(?:start|exec|end) leaf=[^\n]+", case)
        need(len(rows) == (3 if frames else 9), "wrong number of launches")
        stages = re.findall(r"(?m)^(?:sample (\S+) |(start|exec|end) leaf=)", case)
        order = ["peer-ready", "start", "exec", "peer-exec", "peer-end", "end"]
        need([a or b for a, b in stages] == order * (len(rows) // 3) + ["session-end", "parent-end"],
             "missing or misplaced sample")
        session = None
        for i in range(0, len(rows), 3):
            serial += 1
            found = re.fullmatch(
                rf"start leaf={serial} pid=(\d+) owner=(\d+) tasks=4 memory=33554432",
                rows[i])
            need(found, "invalid admission")
            pid, owner = found.groups()
            need(pid != owner and pid not in seen, "repeated identity")
            seen.add(pid)
            need(session in (None, owner), "Session changed during a case")
            session = owner
            need(rows[i + 1] == f"exec leaf={serial} pid={pid} sdk=/{sdk}-sdk", "wrong exec")
            need(re.fullmatch(rf"end leaf={serial} pid={pid} task_peak=[1-4] populated=0",
                              rows[i + 2]), "incomplete retirement")
        for stage, count in (("peer-ready", len(rows) // 3), ("peer-exec", len(rows) // 3),
                             ("peer-end", len(rows) // 3),
                             ("session-end", 1), ("parent-end", 1)):
            samples = re.findall(
                rf"(?m)^sample {stage} tasks=(\d+)" + sample,
                case)
            need(len(samples) == count, f"missing {stage}")
            expected_tasks = {"peer-ready": range(1, 2), "peer-exec": range(1, 5)}
            need(all(int(n) in expected_tasks.get(stage, (0,)) for n in samples),
                 "unexpected population")


if __name__ == "__main__":
    mode = sys.argv[2] if len(sys.argv) == 3 else None
    if len(sys.argv) != 2 and mode not in ("--writers", "--listener", "--crunch"):
        raise SystemExit("usage: check.py LOG [--writers|--listener|--crunch]")
    listener = mode in ("--listener", "--crunch")
    verify(Path(sys.argv[1]).read_text(), require_streams=len(sys.argv) == 3,
           require_listener=listener, crunch=mode == "--crunch")
    if listener:
        print("verified six single-writer listener controls")
    if len(sys.argv) == 3:
        print("verified two stream controls with four writer processes")
    print("verified 8 cases, 16 SDK launches and the separate four-task control")
