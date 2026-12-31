"""Synthetic checks only. Never add observations to boot evidence."""
from intake_shape import intake_samples
from pathlib import Path
import subprocess

helper = "/nix/store/stub-sophia-intake/bin/sophia-intake"


def observe(pid, argc):
    # Exercise the actual guest shell function on a synthetic stat and argv.
    prep = Path(__file__).with_name("desktop_prep.sh").read_text()
    body = prep[prep.index("    intake_shape()"):prep.index("    census()")]
    body = body.replace('"/proc/$pid/stat"', '"/dev/stdin"').replace('"/proc/$pid/cmdline"', '"/dev/stdin"')
    stat = f"{pid} (sophia-intake) S " + "0 " * 18 + "123456 0 0\n"
    args = [helper] + [str(i + 3) for i in range(argc - 2)] + ["4194304"]
    proc = subprocess.run(["/usr/bin/busybox.static", "sh", "-ec",
                           body + '\npid=$1; exe=$2; intake_shape', "check", str(pid), helper],
                          input=(stat + "\0".join(args) + "\0").encode(), capture_output=True, check=True)
    expected = f"desktop intake pid={pid} start=123456 argc={argc} capacity=4194304\n"
    if proc.stdout.decode() != expected:
        raise ValueError("synthetic guest parser mismatch")
    return f"desktop member=owner/intake pid={pid} exe={helper}\n" + expected


def main():
    rows = [observe(pid, 8 if pid == 11 else 6) for pid in range(11, 17)]
    log = ""
    for tick, count in (("cold-before", 2), ("cold-held", 2), ("cold-ready", 2),
                        ("warm-before", 5), ("warm-held", 5), ("warm-ready", 5),
                        ("final", 6), ("refocused", 6)):
        log += f"desktop sample={tick}\n" + "".join(rows[:count])
    intake_samples(log, helper, True)
    for label, old, new in [
        ("absent", rows[0], ""), ("duplicate", rows[1], rows[1] * 2),
        ("no four", "argc=8", "argc=6"), ("two four", "argc=6", "argc=8"),
        ("capacity", "4194304", "4194303"), ("path", helper, helper + "-wrong"),
        ("unmatched", "intake pid=11", "intake pid=97"),
        ("replacement", rows[0], rows[0].replace("pid=11", "pid=98")),
        ("PID reuse", "start=123456", "start=654321"),
        ("shape swap", rows[0] + rows[1], rows[0].replace("argc=8", "argc=6") + rows[1].replace("argc=6", "argc=8")),
        ("lost at refocus", rows[5], ""),
    ]:
        left, right = log.rsplit(old, 1) if label == "lost at refocus" else log.split(old, 1)
        try:
            intake_samples(left + new + right, helper, True)
        except ValueError as exc:
            print("Rejected", label, exc)
        else:
            raise ValueError("accepted mutation " + label)


if __name__ == "__main__":
    main()
