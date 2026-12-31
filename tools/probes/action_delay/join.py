#!/usr/bin/env python3
"""Join click, client and Session records into click-to-picture delays.

Each file is one run and holds every record of that run, all timed by one
machine's CLOCK_MONOTONIC. click.py and a trial client write these lines:

  action_delay event=release number=N monotonic_usec=T
  action_delay event=quiet_start|quiet_end monotonic_usec=T
  hover_trial event=action event_id=E monotonic_usec=T
  hover_trial event=commit connection_epoch=C candidate_generation=G
      stream=S surface=NAME shows=E monotonic_usec=T

shows= is the newest event the named surface's new picture includes. Session
writes sophia_shell_action_receipt, sophia_shell_native_binding and
sophia_shell_native_completion. docs/notes/investigations/h4t9m2vd-*.md has
the method.
"""

import argparse
import math
from pathlib import Path
import re
import sys

PASS_REFRESHES = 3
STAGES = ("click to action", "client to commit", "commit to picture", "click to picture")


def records(text):
    for line in re.sub(r"\x1b\[[0-9;]*m", "", text).splitlines():
        found = re.search(r"\b(action_delay|hover_trial|sophia_shell_\w+) (.*)", line)
        if found:
            yield found[1], dict(re.findall(r"(\w+)=(\S+)", found[2]))


def join(text, surfaces):
    """Return samples as (number, stage times, refresh, stream) and faults."""
    releases, issued, seen, commits, frames, done = [], [], {}, [], {}, {}
    quiet, quiet_from = None, None
    for kind, row in records(text):
        usec = int(row.get("monotonic_usec", 0))
        event = row.get("event")
        if kind == "action_delay" and event == "release":
            releases.append((usec, int(row["number"])))
        elif kind == "action_delay" and event == "quiet_start":
            quiet_from = usec
        elif kind == "action_delay" and event == "quiet_end":
            quiet = (quiet_from, usec)
        elif kind == "hover_trial" and event == "action":
            seen[int(row["event_id"])] = usec
        elif kind == "hover_trial" and event == "commit":
            commits.append((row["connection_epoch"], int(row["candidate_generation"]),
                            row["surface"], int(row["shows"]), row["stream"], usec))
        elif kind == "sophia_shell_action_receipt" and row["status"] == "issued":
            issued.append((usec, row))
        elif kind == "sophia_shell_native_binding":
            key = tuple(row[name] for name in (
                "connection_epoch", "content_grant_epoch", "output", "candidate_generation"))
            frames.setdefault(key, []).append(
                (int(row["native_owner"]), int(row["native_frame"]),
                 int(row["mode_refresh_millihz"])))
        elif kind == "sophia_shell_native_completion":
            done[row["output"], int(row["native_owner"]), int(row["native_frame"])] = row

    samples, faults, used = [], [], 0
    for index, (start, number) in enumerate(releases):
        end = releases[index + 1][0] if index + 1 < len(releases) else math.inf
        receipts = [row for usec, row in issued if start <= usec < end]
        used += len(receipts)
        if len(receipts) != 1:
            faults.append((number, f"{len(receipts)} actions issued"))
            continue
        receipt = receipts[0]
        event = int(receipt["event_id"])
        if event not in seen:
            faults.append((number, "the client did not record the action"))
            continue
        last = None
        for surface in surfaces:
            shown = [(owner, frame, refresh, usec, stream)
                     for epoch, generation, name, shows, stream, usec in commits
                     if epoch == receipt["connection_epoch"] and name == surface
                     and shows >= event
                     for owner, frame, refresh in frames.get(
                         (epoch, receipt["content_grant_epoch"], receipt["output"],
                          str(generation)), [])]
            if not shown:
                faults.append((number, f"no {surface} frame shows event {event}"))
                break
            first = min(shown)
            # Never pass over a bad completion for a later frame's good one.
            row = done.get((receipt["output"], *first[:2]))
            if row is None:
                faults.append((number, f"native frame {first[1]} has no completion"))
                break
            if (row["timestamp_source"], row["missing_kernel_timestamp"],
                    row["drm_timestamp_monotonic"]) != ("kernel", "0", "1"):
                faults.append((number, f"native frame {first[1]} has no kernel timestamp"))
                break
            found = (int(row["monotonic_usec"]), first[3], first[2], first[4])
            last = found if last is None else max(last, found)
        else:
            shown_at, sent, refresh, stream = last
            times = (start, int(receipt["monotonic_usec"]), seen[event], sent, shown_at)
            if list(times) != sorted(times):
                faults.append((number, f"times are out of order: {times}"))
                continue
            stages = (times[1] - start, sent - times[2], shown_at - sent, shown_at - start)
            samples.append((number, stages, refresh, stream))
    stray = sum(usec >= releases[0][0] for usec, _ in issued) - used if releases else 0
    if stray:
        faults.append((0, f"{stray} actions belong to no click"))
    idle = None
    if quiet:
        idle = sum(quiet[0] <= commit[5] <= quiet[1] for commit in commits)
    return samples, faults, len(releases), idle


def rank(count, share):
    return max(1, math.ceil(count * share))


def report(name, samples, faults, clicks, idle):
    """Print one run. Return whether it counts."""
    print(f"{name}: clicks={clicks} joined={len(samples)} faults={len(faults)}")
    for number, reason in faults:
        print(f"  click {number}: {reason}")
    if idle is not None:
        print(f"  commits while nothing was clicked: {idle}")
    if not samples:
        return False
    rates = {sample[2] for sample in samples}
    if len(rates) != 1:
        print(f"  VOID: the refresh rate changed: {sorted(rates)} mHz")
        return False
    period = 1e6 / rates.pop()  # milliseconds
    print(f"  refresh={1000 / period:.3f} Hz period={period:.2f} ms "
          f"frame streams={len({sample[3] for sample in samples})}")
    count = len(samples)
    for stage, title in enumerate(STAGES):
        values = sorted(sample[1][stage] / 1000 for sample in samples)
        spread = 1.96 * math.sqrt(count * 0.95 * 0.05)
        low = values[max(1, math.floor(count * 0.95 - spread)) - 1]
        high = values[min(count, math.ceil(count * 0.95 + spread)) - 1]
        p50, p95 = values[rank(count, 0.5) - 1], values[rank(count, 0.95) - 1]
        print(f"  {title:18} mean {sum(values) / count:6.2f}  p50 {p50:6.2f}  p95 {p95:6.2f} "
              f"({low:.2f} to {high:.2f})  max {values[-1]:6.2f} ms; in refreshes "
              f"p50 {p50 / period:.2f}  p95 {p95 / period:.2f}  max {values[-1] / period:.2f}")
    if len(faults) * 100 > clicks:
        print("  VOID: more than one percent of clicks have no result")
        return False
    within = p95 <= PASS_REFRESHES * period
    print(f"  p95 is {'within' if within else 'above'} {PASS_REFRESHES} refreshes")
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("runs", nargs="+", type=Path)
    parser.add_argument("--surfaces", required=True,
                        help="comma-separated surfaces a click changes; the last one counts")
    parser.add_argument("--discard", type=int, default=20, help="first clicks of each run to ignore")
    options = parser.parse_args()
    total, valid = [[], [], 0], True
    for path in options.runs:
        samples, faults, clicks, idle = join(
            path.read_text(errors="replace"), options.surfaces.split(","))
        # Fault 0 is about the run as a whole.
        samples = [sample for sample in samples if sample[0] > options.discard]
        faults = [fault for fault in faults if not 0 < fault[0] <= options.discard]
        clicks = max(0, clicks - options.discard)
        valid &= report(path, samples, faults, clicks, idle)
        for whole, part in zip(total, (samples, faults)):
            whole.extend(part)
        total[2] += clicks
    if len(options.runs) > 1:
        valid &= report("all runs", *total, None)
    return 0 if valid else 1


if __name__ == "__main__":
    sys.exit(main())
