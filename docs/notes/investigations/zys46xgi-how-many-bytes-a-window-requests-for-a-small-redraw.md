---
id: zys46xgi
date: 2026-12-29
kind: investigation
status: closed
tags: [investigation, rendering, performance]
---
# How many bytes a window requests for a small redraw

## Result

On 2026-12-29 niltempus approved keeping the private snapshot
for continued development. The [scope decision](../milestones/oqwiva5r-keep-private-snapshots-and-defer-pixel-performance-qualification.md)
defers performance qualification and leaves host admission unchanged.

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

## Two processes and a rendered image, 2026-12-29

On Crunch the producer now allocates three source slots in its own
process. It uses the same reference fill as the other arms. A private
control socket carries offers, requests and releases. The producer
writes the requested rows to a separate nonblocking stream. The
owner receives into two destinations through `private_transfer`.
Engine takes each image from `WindowImageQueue`. The native EGL
renderer draws it. The producer gets no handle to either destination.

The fixture supplies authority, the queue allowance and the backing
receipt. It bypasses ordinary window setup. The earlier Session test
covers the window grant separately. The headless run used
`/dev/dri/renderD128` and a 50 Hz clock. It never took the seat.
These controls give no physical presentation or timing result.

### Readback and repair

Each size had eight cases. Idle drew once. Full redraw, small redraw,
lost baseline, FIFO, supersession and the two paired cases each drew
eight times. All 114 compositions matched the expected pixels.
These totals exclude the separate stall and wake tests.

| Eight small redraws | Transfer payload | Texture upload | Transfer after losing frame 4 | Upload after the loss |
| --- | ---: | ---: | ---: | ---: |
| 1920 × 1080 | 16,687,104 | 8,409,088 | 33,243,136 | 16,687,104 |
| 2560 × 1440 | 29,589,504 | 14,860,288 | 59,047,936 | 29,589,504 |

Counts are bytes. Each accepted image adds a 16-byte stream prefix.
The spare destinations each need a baseline. The texture needs only
one. After the intentional gap, frames 5 and 6 repaired the two
destinations in full. Only frame 5 required a full texture upload.
Frame 7 requested 16 KiB. In a separate build the producer left the
bottom right pixel stale. Readback failed on frame 5 at row 1079
and row 1439 respectively.

The first audit omitted the charge for rounding each destination to
a 4096-byte boundary and adding one page. With the actual accounting
rule the saved receipts reconciled. This says nothing about the
kernel cost of the stream.

### Paired progress

The first runner often submitted as soon as either transfer finished.
Each paired trial retained the other window on six of its eight flips.
The new control grants the steady draw at acquisition. In the middle
of the run it waits at most until half a period after the preceding
flip for both images to be ready. It requires both at the ends.
All four short paired trials then showed two fresh images on every
flip. This scheduling change needs review before scoring.

When the owner withheld acquisitions for the faster window, that
window filled its three slots and kept image 2 on flips 3 through 7.
The steady window showed 1 through 8. The other resumed with image 3.
All loans returned on both sizes.

### Wake and sample checks

The frame experiment kept a 32-entry queue per producer and the
same reply and pixel channels. It published a whole control packet
before signaling. One policy wrote to eventfd for each record. The
other skipped a write while a wake was pending. Both checked every
record through shutdown. The counts include warmup.

The first run matched the fixed workloads in all 20 pairs and reduced
writes from 422 to 298. The first clean replay used 297. Across all
36 pairs, including timed overload, four pairs in the first run and
seven in the replay differed in work or serials. The final build
with sampler startup controls used 298 writes. Five of its 36 pairs
differed in work or serials. Retain those runs.
No saving in CPU or latency follows from a write count.

An early launcher stopped the sampler as it was already exiting.
Another run started with one absent window. The launcher now binds
the server and each child by process ID and start time, checks two
samples and then releases the producers. Both first offers must be
present before a paired warmup flip. The sampler finishes on process
exit. All six short single and paired rehearsals covered 12 intervals
with the same lower and upper anchors per arm. Withholding the start
token prevented presentation.

### Output evidence

The private KMS writer checks route, sequence, submission and kernel
clock. It reads back the output at the first and last completions.
An absent VRR property cannot confirm that VRR is off. Eight synthetic
groups checked the journal join. It rejected 16 clock runs and six
step runs as evidence for a physical display. No physical KMS receipt
was collected.

For niri 26.04, tiled windows supply a column position and no absolute
position in the workspace view. Keep the original refusal. A separate
experiment uses two fixed floating windows with distinct titles.
The installed parser accepted both configurations. The offline collector
passed 27 checks including a one-pixel overlap that was subsequently
undone. The event stream does not report mode or layer changes. Polls
can miss changes between samples. Floating placement can also change
composition cost. Keep this experiment separate and unscored.

### Reproduce the headless run

On the mini the archive is
`~/.local/state/sophia-mini/t444-t466-bc63bcfb5/next/t466-readback.tar.gz`.
On Crunch replace `sophia-mini` with `sophia-mini-crunch`. Its SHA-256 is
`2f3cccff55b150d66cd9eae6aef94660a9c855ef793a7edadc36d892ed52d393`.
Extract in an empty directory. Run `python3 -B recount.py` there.
Both machines reproduced the same report. See `README.md` for the
original, failed and corrected runs and `binaries.sha256` for the
different build identities.

On Crunch, `bash kit/rebuild.sh /home/niltempus/dev/sophia --headless`
starts with `373762dd4` in a fresh directory and adds the private
probe sources. It uses the cached toolchain, pinned fill and local
CPU sampler. The final runner SHA-256 starts `150c9435c6d9`. Release
Clippy with warnings denied, six Rust controls, 13 runner checks
and 30 C cases passed. `final/` contains the resulting short runs.
The assembler does not install the probe or acquire a display.

## One Dell on Crunch, 2026-12-29

These are unscored rehearsals. The runner used the crates at
`a476170e8` and the private probe in the archive below. The active
login was on tty3. The one monitor was a Dell P2319H on DP-2 at
1920 × 1080, 60 Hz. The earlier 1440p trial used the same connector
name on another setup. Keep the two series separate.

A read-only DRM query before launch fixed the card (226:0),
connector (103), CRTC (80) and mode. Each Sophia run bound the
boot, server and producer identities before releasing the children.
It checked the selected route, one active CRTC and disabled variable
refresh at the first and last completions. The receipt includes the
kernel sequence and time for every flip. The fixture has one
outstanding submission. It cannot trace a per-commit kernel cookie.

### Why the first run stopped

The original probe required the timestamp to fall between submission
and the callback observation. It stopped in the first transfer.
The diagnostic build retained all 544 events across eight short runs.
In 543, the timestamp followed the observation by up to 605,188 ns.
All eight original timing exclusions stand.

The running Linux 6.18.71_1 headers explain this ordering in
`include/drm/drm_crtc.h`, lines 885–898. The driver can report the
start of the next active scanline while still in vertical blanking.
For this progressive mode the 45 blank lines each span 2,200 pixel
clocks at 148.5 MHz. The new check allows a lead of at most
666,666 ns, rounding down. Both the event and its observation must
follow submission. The check keeps the kernel time unchanged and
rejects a lead one nanosecond over the bound. The runner and the
offline reader derive the limit separately from the selected mode.

### Draw and repair

The five single-window pixel checks each verified 68 images with the
native EGL renderer. This checks the composition before display. It
does not establish what a person saw. With a 64 × 64 patch and two
destinations, transfer requested 17,670,144 bytes in all and the GPU
uploaded 9,392,128. In the lost-frame control the producer also
changed the last pixel of frame 4. The receiver skipped that frame,
requested full images for 5 and 6 and resumed patches on 7. The GPU
needed one full repair on 5. Totals rose to 34,226,176 and 17,670,144
bytes respectively, excluding 16 bytes of framing per received image.

After warmup, snapshot copied and uploaded 983,040 bytes in 60 small
redraws. Direct skipped the copy and uploaded the same amount.
The separate upload experiment sent 497,664,000 bytes to the GPU.
It checked the private texture after overwriting the released slot.
Pixel verification adds work. These runs cannot rank the paths.

### The sampler lost time

The first longer run overlapped workspace checks. The largest gaps
between CPU samples were 85.0 ms for transfer, 205.0 ms for snapshot
and 85.0 ms for niri. Reject those CPU readings under the 20 ms
limit. Keep the 2,001 shared hardware timestamps from niri and the
unmodified Sophia journals. The three direct slots limited the
overproducer to 2,000 offers while the other paths took 4,000.

Two samplers then watched the same three sleeping processes for
38 seconds, twice, reversing launch order. Logs on the checkout
filesystem had seven and nine gaps over 20 ms. Logs in the private
runtime directory on tmpfs had none. The longest gaps there were
6.905 and 7.207 ms. This control isolates the log destination for
that load. It cannot attribute every lost sample in the frame runs
to disk writes.

### One longer rehearsal with memory logging

After the workspace checks finished, the launcher staged the same
5 ms samples on tmpfs and checked the saved copies byte for byte.
It changed the log destination in both arms. This is a new
rehearsal. Do not pool it with the earlier runs.

The steady window and the faster window each occupied 960 × 1080
pixels. Each lane showed 2,000 images after the anchor. Count the
offers after the image shown at the lower anchor through the one
shown at the upper anchor. A count of timer deadlines is different.
The direct producer found all three slots busy on 4,000 deadlines
but still issued 2,000 offers as slots returned. It advanced one
serial per flip. The other paths advanced two. The direct path
holds the current source until its replacement completes. Giving
it another slot would start a different experiment.

All 7,108 Sophia completions passed the new check. In 7,068 the
callback preceded the timestamp. The largest lead was 597,657 ns.
The five pixel cases verified 340 compositions. The three paired
runs each supplied 120 warmup frames and 2,000 intervals. Neither
Sophia nor niri had a late flip in those intervals. All four CPU
traces stayed below the 20 ms gap limit. The largest gap was
7.770 ms.

The table gives milliseconds per output frame, including both
applications and the server. The ranges bound the sampler's tick
resolution for a single run. They do not measure variation across
blocks. The p99 columns measure elapsed time from the start of fill
to presentation in milliseconds.

| Path | Faster window offers | Combined CPU | Steady p99 | Faster p99 |
| --- | ---: | ---: | ---: | ---: |
| niri 26.04 | 4,000 | 1.675–1.735 | 33.171 | 19.658 |
| Snapshot | 4,000 | 2.125–2.185 | 33.695 | 21.640 |
| Transfer | 4,000 | 3.760–3.820 | 32.608 | 22.654 |
| Direct, unequal work | 2,000 | 1.390–1.450 | 33.820 | 33.816 |

The niri reference used two real `wl_shm` clients. Its tiled IPC
omits absolute positions. The separate floating setup reported
the intended layout across 181 observations. Both clients had
2,001 common hardware timestamps. The poller cannot prove
continuous visibility. Its overhead, the timer rounding and
Sophia's paired scheduling still need review. niri warned twice
about DRM master and twice reported permission denied while
restoring state. The processes returned zero. A separate check
found tty3 active, the Dell on and the original route intact.
This check does not prove complete restoration on both cards.

In three short physical wake comparisons each policy delivered all
682 notices. Snapshot used 205 writes or 136 with coalescing,
direct 205 or 137 and transfer 272 or 204. The total fell from
682 to 477. These counts include startup and shutdown. No CPU or
latency verdict follows.

The private snapshot remains required. The cooperative direct
producer can still change its loan while Engine reads. Transfer
keeps the destination private, with kernel queue costs and lifetime
still unresolved. These measurements grant no host permission.

### Recount the physical trials

On Mini the archive is
`~/.local/state/sophia-mini/t444-t466-bc63bcfb5/dp2-t466.tar.gz`.
On Crunch use `sophia-mini-crunch` in that path. SHA-256 is
`b5dec3b982f06ed980c2e469671beb536541e62711973cdf71f1600589dd5991`.
Extract in an empty directory. Run `python3 -I -B replay.py` and
`python3 -B metrics.py`. Both machines reproduced the same reports.
See `README.md` for the original failure, display logs, offline
controls and source overlays. The reports include per-process
CPU bounds and fill and submission latency percentiles.

## Current resumption

The [t466 decision](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t466)
is complete. If the performance study resumes, retain the
[matched measurement method](../plans/oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md#frame-method)
and address these remaining limits.

1. Resolve the niri restoration errors and review the fixed floating
   placement, continuous visibility, pacing and observer cost. Keep
   the three-slot overload result as unequal work. Keep timing and
   release evidence separate from counts of eventually settled loans.
2. Complete the missing single-window and wake comparisons. Check
   lost-baseline repair on the remaining paths. Repeat the corrected
   instrumentation on the 1440p setup before scoring that display.
3. Run the balanced blocks on Crunch, then the x13. Keep 1080p and
   1440p separate and 4K software only. Report sender, receiver and
   kernel costs, image age, latency, lost work and memory. Deliver the
   results, isolation properties and recommendation to niltempus.
   The [host gates](nifmad90-which-pixel-storage-checks-pass-on-each-host.md) apply independently.
