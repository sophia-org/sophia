"""Check the throttled-helper receipt in order. Times are descriptive."""
import re
import sys
from pathlib import Path

N = "[0-9]+"
reap = lambda i, h=512: f"pull reap id={i} reader={h * 7680 + 4096} final=0"
wanted = [
    "pull guest=6.18.71_1 uid=1000 lock=16777216",
    # Id 21 is reused by the lane that proves the old account recovered.
    reap(23), reap(21), reap(22, 24),
    f"pull pressed expired=1 sibling=24 worst_us={N} turn_us={N} reap_us={N} recovery_us={N} alias=1 final=0",
    reap(25), f"pull pressed resumed=1 waited_us={N}",
    reap(26), "pull pressed late=1 published=0",
    reap(27), reap(28), "pull pressed killed=1 idle=1 seen=link",
    f"pull group name=owner peak={N} events=0",
    f"pull group name=helpers peak={N} events=0",
    "pull guest complete",
]
log = Path(sys.argv[1]).read_text()
if re.search(r"panicked|panic|Oops:|BUG:|WARNING:|failed|out of memory", log, re.I):
    sys.exit("guest failure")
lines = [s for s in log.splitlines() if s.startswith("pull ")]
# A helper throttled only on its report was not stalled. Its lane still retires.
while (i := next((i for i, s in enumerate(lines) if s.startswith("pull press after_report=1 ")), None)) is not None:
    if not re.fullmatch("pull reap id=(21|25|26|27) reader=3936256 final=0", lines[i + 1]):
        sys.exit("unretired attempt")
    del lines[i:i + 2]
for pattern, line in zip(wanted, lines, strict=True):
    if not re.fullmatch(pattern, line):
        sys.exit(f"wanted {pattern!r}, got {line!r}")
print("Verified throttled expiry, sibling, alias custody, recovery, late report and killed helper")
