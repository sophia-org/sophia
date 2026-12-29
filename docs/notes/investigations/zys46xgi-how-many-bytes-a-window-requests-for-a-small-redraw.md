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

## Current resumption

[t466](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t466)
still needs the [matched measurement method](../plans/oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md#frame-method).
Check damage and baseline loss through presentation on each output.
Record timer phase and waits for a free slot. Give the transfer its own
producer, use native completion timestamps and separate sender, receiver
and kernel costs. Compare wake policies with a fixed queue and run two
independently paced windows. Keep 4K for software correctness only.
[Host qualification](nifmad90-which-pixel-storage-checks-pass-on-each-host.md)
is independent of the timing result.
