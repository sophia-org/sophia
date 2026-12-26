"""Compare direct and staged fill. Runs one process pair at a time, without dependencies."""
import argparse
import itertools
import json
import math
from pathlib import Path
import statistics
import subprocess


def interval(values):
    """Two-sided paired 95% Student interval for twelve independent pairs."""
    assert len(values) == 12
    mean = statistics.mean(values)
    width = 2.20098516 * statistics.stdev(values) / math.sqrt(len(values))
    return [mean - width, mean, mean + width]


def summarize(pairs):
    def cpu(record, who):
        return sum(record[who][:2]) / record["frames"]

    def total(record):
        return cpu(record, "producer") + cpu(record, "consumer")

    def change(who):
        return interval([(cpu(d, who) / cpu(s, who) - 1) * 100 for s, d in pairs])

    saving = interval([total(s) - total(d) for s, d in pairs])
    producer, consumer = change("producer"), change("consumer")
    latency = interval([(d["p99_ns"] - s["p99_ns"]) / 1000 for s, d in pairs])
    return dict(staged_us=statistics.mean(total(s) for s, _ in pairs),
                direct_us=statistics.mean(total(d) for _, d in pairs),
                saved_us=saving, producer_pct=producer, consumer_pct=consumer,
                p99_change_us=latency, timing_pass=(saving[0] > 0 and producer[2] <= 1
                                                   and consumer[2] <= 1 and latency[2] <= 50))


def measure(binary, out, cell, smoke, verifier="scalar"):
    size, slots, keep, workload = cell
    pairs = []
    frames = 16 if smoke else 2000
    for i in range(1 if smoke else 12):
        pair = {}
        for arm in (("direct", "staged") if i % 2 else ("staged", "direct")):
            args = [binary, arm, str(size), str(slots), str(keep), str(frames), workload]
            if verifier != "scalar":
                args.append(verifier)
            result = json.loads(subprocess.check_output(args, timeout=90))
            # The original scalar-only probe has no verifier field.
            if result.get("verifier", "scalar") != verifier:
                raise ValueError("unexpected verifier")
            if (result["arm"], result["bytes"], result["slots"], result["keep"],
                result["frames"], result["workload"]) != (arm, size, slots, keep, frames, workload):
                raise ValueError("probe and requested arguments differ")
            pair[arm] = result
            print(json.dumps(dict(pair=i, **result)), file=out, flush=True)
        pairs.append((pair["staged"], pair["direct"]))
    if not smoke:
        print(json.dumps(dict(cell=cell, verifier=verifier, **summarize(pairs))), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("mode", choices=["smoke", "primary", "matrix"])
    parser.add_argument("--verifier", choices=["scalar", "reduce"], default="scalar")
    args = parser.parse_args()
    cells = itertools.product((1920*24*4, 640*360*4, 1024*1024*4), range(1, 5),
                              (1, 4), ("burst", "slow"))
    if args.mode == "primary":
        cells = [(640*360*4, 2, 1, "burst")]
    with args.output.open("x") as out:
        for cell in cells:
            measure(args.binary.resolve(strict=True), out, cell, args.mode == "smoke", args.verifier)


if __name__ == "__main__":
    main()
