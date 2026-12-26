"""Check the paced diagnostic without assuming identical host and VM timings."""
import json
import subprocess
import sys


def check(row, seconds, slow):
    frames = seconds * 60
    if row["path"] not in ("reference", "staged", "direct"):
        raise ValueError("invalid producer path")
    if "profile_cpu_us" in row:
        sample = row["profile_cpu_us"]
        prod = sum(sample[key] for key in ("draw", "publish", "producer_other"))
        owner = sum(sample[key] for key in ("auth_before", "private_copy", "probe",
                                            "auth_after", "session_other"))
        if (prod != row["producer_cpu_us"] or owner != row["consumer_cpu_us"]
                or min(sample.values()) < 0):
            raise ValueError("CPU breakdown does not reconcile")
    if (row["case"] != "stream" or row["frames"] != frames or row["warmup"] != 30
            or row["bytes_per_frame"] != 640 * 360 * 4 or row["inflight_limit"] != 1
            or row["target_hz"] != 60 or not all(row[key] is True for key in
                ("reset_denied", "stale_denied", "revoked", "reaped"))):
        raise ValueError("incomplete stream lifecycle")
    if (not 0 < row["ack_span_us"] <= row["elapsed_us"]
            or abs(row["fps"] - (frames - 1) * 1e6 / row["ack_span_us"]) > .001
            or not 0 <= row["late"] <= frames or row["skipped"] < 0):
        raise ValueError("incorrect cadence")
    for role in ("producer", "consumer"):
        cpu = row[role + "_cpu_us"]
        start, end, peak = row[role + "_rss_bytes"]
        if (cpu <= 0 or abs(row[role + "_us_per_frame"] - cpu / frames) > .001
                or min(start, end) <= 0 or max(start, end) > peak):
            raise ValueError(f"invalid {role} resource sample")
    for key in ("render_ack_us", "publish_ack_us", "capture_us", "ack_gap_us"):
        samples = row[key]
        if len(samples) != 4 or sorted(samples) != samples or samples[0] < 0:
            raise ValueError(f"invalid percentiles for {key}")
    if row["stalls"] != (frames // 30 if slow else 0):
        raise ValueError("incorrect delay count")
    if slow and (row["publish_ack_us"][3] < 50000 or row["skipped"] < row["stalls"]):
        raise ValueError("consumer delay did not backpressure the producer")


def check_pair(rows, seconds=3, slow_seconds=3):
    if len(rows) != 2:
        raise ValueError("expected a baseline and a slow consumer")
    for row, slow in zip(rows, [False, True]):
        check(row, slow_seconds if slow else seconds, slow)
        print(json.dumps(row, sort_keys=True))


if __name__ == "__main__":
    binary = sys.argv[1]
    for args in (["0"], ["121"], ["1", "--unknown"], ["abc"], ["1", "--direct", "--staged"],
                 ["1", "--profile", "--profile"], ["1", "--direct:--slow"]):
        result = subprocess.run([binary, "--stream", *args], capture_output=True, timeout=5)
        if result.returncode != 1 or result.stdout:
            raise ValueError(f"unexpected result for {args}")
    for arm in ["reference", "staged", "direct"]:
        result = subprocess.check_output([binary, "--stream", "1", "--" + arm, "--profile"], timeout=10)
        row = json.loads(result)
        if row["path"] != arm or "profile_cpu_us" not in row:
            raise ValueError("incorrect producer profile")
        check(row, 1, False)
    check_pair([json.loads(subprocess.check_output([binary, "--stream", "3", *extra], timeout=15))
                for extra in ([], ["--slow"])])
