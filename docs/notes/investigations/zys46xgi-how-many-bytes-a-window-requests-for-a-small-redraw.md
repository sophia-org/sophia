---
id: zys46xgi
date: 2026-12-29
kind: investigation
status: investigating
tags: [investigation, rendering, performance]
---
# How many bytes a window requests for a small redraw

## Result

On Crunch, a 64 × 64 BGRA change required 16,384 pixel bytes and five
receiver turns once both destinations held a baseline. The first two
images filled the destinations. Missing frame four in the separate
repair test caused a whole receive on frame five at every size, including
a changed pixel outside the patch.

The five-frame small-change workload gave these totals. A turn is one
call to `transfer_turn`. Framing added 80 bytes per row of the table.

| Window | Whole snapshots, bytes | Revised snapshots, bytes | Transfer payload, bytes | Receiver turns |
| --- | ---: | ---: | ---: | ---: |
| 1920 × 1080 | 41,472,000 | 16,637,952 | 16,637,952 | 269 |
| 2560 × 1440 | 73,728,000 | 29,540,352 | 29,540,352 | 467 |
| 3840 × 2160 | 165,888,000 | 66,404,352 | 66,404,352 | 1,029 |

The C snapshot in `bc63bcfb5` always copied the whole image. The
[revised snapshot](../plans/queue-13-authority-and-lifecycle-hardening.md#t494)
in `4da6257f3` reused each destination once it held a known image. Both
the revised snapshot and the transfer therefore counted two whole images
and three patches in this case. Their byte totals agreed across all 15
workloads. Only the three small-change rows differed from the older C run.

The snapshot counter covers copies into private storage. The direct
reader borrows the producer's pixels and records zero such copies. A
cooperating producer leaves them alone until release. The transfer
counter covers requested payload. These counters omit kernel traffic,
sender work, uploads and presentation. They cannot establish CPU
savings or latency.

## Method

The [private window receiver](btvms1il-when-a-native-window-stops-sending-pixels.md)
replayed the five cases from `tools/probes/t466/check.c` at each size.
The C fixture runs a child producer with the pinned reference fill.
The Rust fixture fills three private slots in process with the same
serial shades. It checks the accepted image, the previous reader and
a software target updated by Engine damage. Flipping the final byte
must fail the pixel comparison.

All 15 transfer cases matched the generated, read and skipped counts
of both C paths. Idle held one image. Fresh and small each drew five.
The two overproduction cases supplied eleven offers in batches of
3, 2, 2, 2 and 2. FIFO kept all eleven. Replacement kept frames 1, 3,
5, 7, 9 and 11. The fixture chose which offers to replace before
asking for bytes. The clock and presentation decisions were supplied.

## Display runner

The retained 19-run DP-2 rehearsal at 2560 × 1440 used the earlier
runner. It has no score. We found no equivalent run for HDMI-A-2 at
1920 × 1080. The two connectors use different graphics cards.

The runner from `da778df05` built in release mode against the current
Sophia crates in an isolated checkout. Both versions of the C fixture
passed all 30 software cases. The revised fixture also checked the copy
after a refusal and a skipped offer. The rebuilt runner has yet to show
those results on a display.

The report used to compare FIFO with niri and score the experimental
upload. A private patch keeps upload observations, compares FIFO only
between the two Sophia paths and pairs replacement with niri's
overproduction run. Both errors reproduced on synthetic records. The
patched report passed its self-test and five regression tests, including
unequal work and a lone block. No recorded trial was rescored.

### Wake control

The Linux check in `tools/probes/t466/check-wake.sh`
at `373762dd4` runs both software paths at all three sizes. Both policies
used the same 32-entry queue to tell the child when to draw, retire or
release an offer and stop. The reply pipe stayed fixed. Every offer,
release, copy count and pixel check matched the earlier pipe run.
Withholding the first wake left a queued record that the child detected
before the outer timeout.

| Run on Crunch | Records per policy | Write every time | Skip while pending |
| --- | ---: | ---: | ---: |
| Standalone build | 624 | 624 | 425 |
| Clean integration build | 624 | 624 | 426 |
| Revised snapshot fixture | 624 | 624 | 426 |

The producer can race a drain, so the coalesced write count can change.
These are eventfd writes in the frame control fixture. The display
runner currently sends packets over a sequenced socket. Those packets
and the software writes are different operations. The seven separate
wake controls also passed, including the expected failure when a
delayed completion from the previous clear was credited.

### Two windows and the reference client

In the private release build, two child processes each owned a separate
three-slot source. A steady producer followed supplied display ticks.
The second offered at twice that rate. With its acquisitions withheld
on flips 3 through 7, the right window kept frame 2 while the left
showed 3 through 7. The right resumed on frame 3. All loans returned.
The 1440p replacement trial kept ten of twenty offers on each path.
These deterministic steps add traffic and supply time. Exclude them
from native measurements.

The release runner passed 13 tests. The reference formatter and parser
passed the C journal check and 16 synthetic groups. They require
120 completed warmup frames including the lower anchor, 2,001 common
hardware timestamps, distinct discard and timeout outcomes, and
application and server samples over the same interval. With the
supplied sequences a 200-flip offset just fit. An offset of 201 failed.
The checks exercised synthetic records only.

### Which offers belong to the measured frames?

The server can drain the sockets after a flip but before it handles
that flip. Reading the queue totals then can count an extra offer.
The private runner keeps the seven-column flip journal. A second
file identifies each offer by producer, serial, slot and generation.
It gives fill and submission times, timer and slot counters, outcome
and copied bytes. The reader checks the whole sequence against the
accepted frames and final totals before selecting an interval.

In the 1440p replacement control the right window showed serial 4 at
the lower end and 20 at the upper end. Both paths accounted for 16
offers over those eight intervals. Eight appeared and eight were
superseded. The two starvation controls rejected the five retained
images as fresh completions.

For a separate synthetic 2,000-interval check, the serials were 100
and 4,100. One offer observed a microsecond after the final flip
raised the count at dispatch to 4,001. The check required 4,000.
Moving the observation just before the flip raised the elapsed
receive count to 4,001 while the same 4,000 offers still led to
the displayed images. Keep these two counts separate.

The CPU analyzer accepted a window shifted by a microsecond at both
ends. The paired check takes both times from the common flips and
uses the same three process identities throughout. Seven synthetic
groups passed, including refusals for shifted endpoints, a changed
process, missing outer samples and a different boot.

## Reproduction

Session replay `df3e5190f` with `crates/` tree
`f839bd72a22e264b2c1381d16d5018035ba65cfd`, Linux 6.18.71_1 x86-64.
Follow `tools/probes/t466/README.md` for the reference fill. On Crunch
the directory `~/.local/state/sophia-mini-crunch/t444-t466-bc63bcfb5/`
holds `reference.log`, `transfers-final.log`, `comparisons.tsv` and
`counts.py` for the original C comparison. For the revised comparison
see `runner466/build.sh`, `runner466/reference.log`, `runner466/aligned.py`
and `runner466/aligned.tsv`. The build overlays only `tools/probes/t466`
from the local `t494-runner` branch at `da778df05`. Apply
`score466/score466.patch` to that overlay for the report tests in
`score466/test_score.py`. See `review466.md` for the retained trial.
The mini has a copy under
`~/.local/state/sophia-mini/t444-t466-bc63bcfb5/linux/`.

The later private builds use `score466/`, `pacing466/`, `plan466/`
and `feedback466/` on Crunch. Run `bash next/assemble.sh` there for an
offline release build from the retained sources. See `next/assembled.log`,
`next/wake-counts.log` and the printed build directory's `SHA256SUMS`.
The runner SHA-256 starts with `42b07b530fca` and the reference client
with `98472ecfdd12`. Neither executable was installed.

See `brackets466/checks.log` and `next/brackets-confirm.log` for the CPU
checks and `anchors466/map.md` for the order of operations. From
`next/cohort466/` on Crunch run `bash replay.sh` to apply `cohort.patch`
to a fresh copy of the retained assembly and repeat the six stepped
cases. See `run.log`, `code.sha256` and `replay.log`. The patched binary
is a separate unscored build. Its step controls use zero for native
observation times.

The replay applied patch `ae563b91af00`. Both builds passed strict
Clippy and the same 13 runner checks. The binaries contain different
build paths. See `binaries.sha256` for both identities. The source
hashes matched. Results after the run directory line were identical.
On the mini, from `next/linux/next/cohort466/` in the private evidence
directory, `python3 -B test_interval.py runs.yaYWFT0j` reproduced the
same counts and refusals from the six saved journals.

## Current resumption

[t466](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t466)
still needs the [matched measurement method](../plans/oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md#frame-method).

1. Give the transfer its own producer and native presentation path.
   Check damage and lost baselines through presentation on each output.
   Compare wake policies on the same queue without step traffic.
2. Place both reference windows side by side. Record their output,
   visibility and geometry through the run. Bind the server and two
   clients to the sampler before warmup. Record Sophia's output identity,
   clock and per-window counters at the same lower and upper anchors.
   Bound launch and shutdown. Whole-run totals include warmup.
3. Rehearse before scoring on Crunch, then on the x13. Measure 1080p
   and 1440p separately. Keep 4K for software correctness. Compare
   sender, receiver and kernel costs, image age, latency, lost work and
   memory. Deliver the results, isolation properties and recommendation
   to niltempus. The [host gates](nifmad90-which-pixel-storage-checks-pass-on-each-host.md)
   apply independently.
