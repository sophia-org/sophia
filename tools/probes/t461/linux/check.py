"""Validate one disposable Linux launch matrix. Reject partial output."""
import itertools
import re
import sys
from pathlib import Path


def verify(text, *, require_streams=False):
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
    streams = [line for line in head.splitlines()
               if line.startswith(("stream ", "sample stream-"))]
    if require_streams or streams:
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
    if len(sys.argv) != 2 and not (len(sys.argv) == 3 and sys.argv[2] == "--writers"):
        raise SystemExit("usage: check.py LOG [--writers]")
    verify(Path(sys.argv[1]).read_text(), require_streams=len(sys.argv) == 3)
    if len(sys.argv) == 3:
        print("verified two stream controls with four writer processes")
    print("verified 8 cases, 16 SDK launches and the separate four-task control")
