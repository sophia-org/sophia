"""Supplement the stock pressure checks with sampled intake lifetime and shape."""
import re


def intake_samples(log, helper, focus):
    previous = set()
    ticks = ["cold-before", "cold-held", "cold-ready", "warm-before", "warm-held",
             "warm-ready", "final"] + (["refocused"] if focus else [])
    offset = 0
    for tick, count in zip(ticks, [2, 2, 2, 5, 5, 5, 6, 6]):
        marker = f"desktop sample={tick}\n"
        if log.count(marker) != 1 or log.index(marker) < offset:
            raise ValueError(f"{tick} intake sample order")
        offset = log.index(marker) + len(marker)
        block = log[offset:].split("desktop sample=", 1)[0]
        members = re.findall(r"^desktop member=owner/intake pid=([1-9]\d*) exe=(\S*)$", block, re.M)
        lines = [line for line in block.splitlines() if line.startswith("desktop intake ")]
        rows = set()
        for line in lines:
            match = re.fullmatch(r"desktop intake pid=([1-9]\d*) start=([1-9]\d*) argc=(6|8) capacity=([1-9]\d*)", line)
            if not match:
                raise ValueError(f"{tick} malformed intake")
            rows.add(tuple(map(int, match.groups())))
        if (len(lines) != count or len(rows) != count or len(members) != count
                or len({pid for pid, *_ in rows}) != count
                or set(members) != {(str(pid), helper) for pid, *_ in rows}):
            raise ValueError(f"{tick} intake membership")
        paired = [pid for pid, _, argc, _ in rows if argc == 8]
        if len(paired) != 1 or any(size != 4194304 for _, _, _, size in rows if count == 2):
            raise ValueError(f"{tick} intake shape")
        if not previous <= rows:
            raise ValueError(f"{tick} changed intake identity or shape")
        previous = rows
    print("Stable paired intake", paired[0], "argc=8; other helpers argc=6")
