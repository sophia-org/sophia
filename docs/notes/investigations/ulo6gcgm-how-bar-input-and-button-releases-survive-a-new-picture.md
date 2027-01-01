---
id: ulo6gcgm
date: 2026-12-31
kind: investigation
status: awaiting-physical-acceptance
tags: [investigation, shell, input, sdk]
---
# How bar input and button releases survive a new picture

## Question

Can a slider use both the wheel and a drag while the bar repaints? If a
launcher, a switcher or a display change interrupts the press, who takes
the release? The next click must work and the covered target must stay idle.

## Evidence

On 2026-12-31 a disposable Linux guest ran Sophia `7bfe3576b` with native
scanout and the revision 20 bar option on one virtual output. The bar had
press and drag permission. It used Quickshell `adb4e780`, C SDK `eb74b371e`
and Konche `f9cb2eb` with the private slider change. The launcher stayed at
revision 19.

| Run | Observation |
| --- | --- |
| 155805 | All 14 slider checks passed. Five volume changes arrived 70 to 190 ms after the press. The driver sent the release at 730 ms. |
| 155856 | Holding a launcher row for 0.1, 0.5 or 2 seconds started exactly one application each time, on release. |
| 160219 and 160247 | C and Rust matched the expected trace with the release inside the track, outcome 1. |
| 155949 and 160021 | The driver overshot the left edge. The two clients agreed on outcome 2, outside. |
| 160315 and 160340 | The slider refused a grant without drag. Without the Session option, negotiation failed with `UnsupportedRevision`. |

Crunch holds all 16 attempts, including the earlier failures, under
`~/.local/state/sophia/development-evidence/t535-slider-guests-20261231`.
The 164 entries verified. The SHA-256 of `SHA256SUMS` is
`b9c80b5aa096e0d2cdd1c458e16b8afce5819c5df25d5af28bef1c65e6f6a6e8`.

## Finding and resolution

On the first build the Rust client negotiated successfully and then
rejected the limits. Its example and lifecycle constructor applied the
revision 19 ceilings to a revision 20 grant of 128 targets and a 2048-pixel
popout limit. Rust SDK `141d86edf` validates those values against the
selected revision. The earlier C driver waited for the wrong log text.
The first slider run sampled too slowly to show the level during the
drag. The repeat timestamped each level change before release.

A repaint can advance the picture epoch while the same target still owns
a press. Engine checks target continuity. Session uses the current picture
when it sends waiting wheel steps. A whole step from another device replaces
the previous device's unsent count. A fraction alone does not.

A switcher can cover a button before the release arrives. At `854c2f0d9`
the indicator consumed the release by geometry, leaving the original
button down in content. The regression in
[two_output_pointer.rs](../../../crates/sophia-session/tests/support/two_output_pointer.rs)
failed on that path. At `2103dd887` the old press ends and its release
settles before the cover can consume it. The test checks the next press
with and without an intervening cancellation, including when input is
restricted during a topology change.

## Checking a trace

Run from the Sophia root.

```sh
python3 -IB tools/check_shell_r20_pointer.py
python3 -IB tools/check_shell_r20_pointer.py scenarios
python3 -IB tools/check_shell_r20_pointer.py trace trace.jsonl
```

The independent model checked six layouts, 142 byte vectors, 58 original
and 22 additional ordered cases, 21 refusals and 15 further cases. It ran
4,000 random sequences and caught 36 deliberately broken rules. The
`scenarios` command prints model inputs and expected events. Give `trace`
a JSON object per line, in order, starting with limits and targets. Include
each presentation change, send and acknowledgement. The trace checker
cannot see reserved queue space or the identity of the underlying picture.
Session tests must check both.

## Linux workspace check

On 2026-12-31 the offline `cargo xtask check` on Bean passed on
`2103dd88708a39f962599f87d1da2ad02f02284e`. The clean checkout used
C `eb74b371e` and Rust `141d86edf`. The 1,032 groups reported 12,382
tests passed, 419 ignored and zero failures. Bean had no graphics device
for the buffer age, GLX or EGL pixel checks. The Mini copy of the log at
`~/.local/state/sophia/t535-p5.8yCdWWik/gate.log` has SHA-256
`32974bb222beca4dc0057f230b8351f3236bb49241c2d2159c06d2369f0bc557`.

The later switcher fix `12fe20898` has separate focused checks. Releasing
a switcher button during a focus handoff left the switcher holding the
press on both `68da4a561` and `2103dd887`. The new regression and 15 other
focused checks passed in a Linux guest after the fix. The public merge
`facd70285` adds only documentation and task tracking to that fix.

## Motion to picture in a disposable guest

On 2026-12-31 the measurement clients used the published C and Rust
revisions from the workspace check above. They kept the examples'
retry timing. Each run joined 200 motions per cell to displayed frames
on a 75 Hz virtual output, then measured five unlocks per case after a
popout was withdrawn. The table shows motion p95 and the slowest first
correct picture for each unlock case, in milliseconds.

| Client | Bar hover | Popout hover | Drag | Moved onto bar | Resting on bar | Away from bar |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| C, idle | 2.80 | 3.28 | 3.08 | 1008.7 | 1004.8 | 886.8 |
| Rust, idle | 2.93 | 3.36 | 2.87 | 1007.2 | 1177.5 | 1223.0 |
| C, eight busy loops | 4.54 | 6.01 | 4.34 | 1018.17 | 1203.44 | 1137.87 |
| Rust, eight busy loops | 5.42 | 6.45 | 5.00 | 1014.95 | 1193.55 | 824.50 |

Three refreshes took 40 ms. The guest motion figures and both loaded
runs are for comparison only. Every idle unlock had to fit within one
second plus six refreshes (1080 ms). Rust missed that mark with the
pointer resting on the bar and away from it. C met it in the full
idle run. An earlier short C run took 1128.2 ms after motion. The
client received that motion in 1.5 ms and woke about 259 ms after
the retry deadline. A client that waits a full second after each
unrelated wake can sleep past a pending retry.

The first reader timed unlock from observing the log line. Three fast
pictures preceded that observation. For those cases the corrected
reader uses the earlier unlocking key timestamp, keeping the original
logs and marks. The deliberately delayed client missed all three motion
marks and one unlock mark. The first C load run cannot count because
the driver required two lock messages in a fixed order.

Crunch holds the original consoles under
`~/dev/tmp-p6-m2p-published-2/kit/out/published-1231-1651-*/`.
The C repeat under load used the corrected ordering check. Its record
is `load-1231-1738-c`. Both loaded clients exceeded 1080 ms at rest.
C also exceeded it away from the bar.

### Waiting only until the retry deadline

Private measurement clients on the same Sophia revision limited
sleep to the remaining retry interval. Their test patches also let
hover, press and wheel input end a pause early. That happened nine
times in C and ten times in Rust. The moved and resting figures in
this table therefore do not measure the ordinary SDK retry policy.

| Idle client and binary prefix | Bar hover | Popout hover | Drag | Moved onto bar | Resting on bar | Away from bar |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| C `85dd64286`, `fa82f5ef` | 2.82 | 3.21 | 2.89 | 7.42 | 11.81 | 948.53 |
| Rust `817856c58`, `df0977ca` | 2.98 | 3.32 | 2.93 | 7.18 | 13.08 | 986.95 |

All times are milliseconds. Each counted run linked 600 motions and 15
unlocks to pictures. Both sets passed the three image checks and drained
on exit. The deliberately late client missed the same four marks in
each set. The corrected reader gave the same figures on Crunch and on
copies verified by checksum. Only the last column isolates the change
to the sleep interval. Neither modified client was run under load.
Crunch retains these runs under `~/dev/tmp-p6-m2p-held/kit/out/`.

The [Konche retry comparison](c6z62h49-native-launcher-sdk-audit-exposes-timing-and-generation-assumptions.md#retrying-a-cancelled-bar-frame)
checks the selected desktop separately.

### Candidate SDKs with the ordinary retry policy

On 2026-12-31, the revision 20 guest on Crunch ran Sophia `2103dd887`
with one 1280×800 virtual output at 75 Hz. It used the same idle
conditions and the same two deliberate delays in the C control.
The C example at `39aac0e0b` and the Rust example at `1dd6c8cd0` kept
their retry, sleep and output handling. The measurement patches added
targets, repainting and logging. They also changed how the example
answers clicks. They did not let hover, press, wheel or secondary click
shorten a pause. The two programs have SHA-256 prefixes `5d756aa63116`
and `2e2ef3b54423`. The C build used Zig in place of GCC.

The first three timing columns give motion-to-picture p95 in milliseconds.
The last four give the slowest picture in five trials per pointer
position. For the moved case, the original reader starts at the motion.
The next column includes the wait from observing unlock to that motion.
Use the latter for the 1080 ms recovery check. The resting and away
measurements already start at unlock. Each unlock withdrew a popout.

| Client | Bar hover | Popout hover | Drag | From motion | From unlock, moved | Resting on bar | Away from bar |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Delayed C | 62.85 | 63.24 | 62.92 | 1068.52 | 1179.46 | 1064.13 | 1481.74 |
| C | 2.84 | 3.30 | 2.95 | 585.12 | 732.95 | 865.49 | 972.35 |
| Rust | 2.71 | 3.15 | 2.86 | 790.54 | 924.64 | 804.82 | 712.65 |

Both clients met the 40 ms motion and 1080 ms recovery marks. Each
linked 600 motions and 15 unlocks to kernel-timed presentations. All
three pixel probes passed for each client. Neither sent a commit in
either quiet interval. Both guests shut down cleanly. The delayed
control slept 60 ms after each change and retried after 2500 ms.
It missed all three motion marks and the away case as required.

The first kit allowed Session and a client to interleave writes
within a line. The first control lost part of a timestamp. The first
Rust run lost a hover record. In the Rust repeat, the last popout
closure lacked a timestamp. The reader assigned it time zero and
attributed it to earlier unlocks. Its apparent 86-second delay
crossed four lock cycles. Those traces cannot measure recovery.

For the second kit the clients formatted each line before writing it.
The reader refused all three damaged consoles before timing them and
reproduced both intact first-kit reports byte for byte. It checked
the record forms and required the expected event numbers. A separate
check matched each unlock with the first displayed frame showing
its change in that same lock cycle. The two kits' measurements stay
separate.

The counted runs on Crunch are `v2-1231-2213-{late,c,rs}` under
`~/dev/tmp-p7-m2p-v2/out/`. The Mini copy and independent checks are
in `~/.local/state/sophia/t535-session.yDl66RYf/portable/motion-pair/v2`.
The SHA-256 of `evidence.sha256` is
`c1c51fa4257dd584fb0e5376798ac4dc4c4555ecbaf8a608cf81acb179cd77ca`.
The local verifier initially read the fault count before computing
it. Moving that check after the calculation let the verifier finish
on the unchanged logs.

Bean tested both unmodified SDK revisions on Linux. C passed its
default checks and the target-pointer checks. Rust passed its locked
offline workspace tests with default and all features, plus format
and strict Clippy for both builds. One Rust test was ignored in each.
The manifest for these runs at
`~/.local/state/sophia/t535-pair-p5.j7oclSGe/receipt.sha256`
on the Mini has SHA-256
`88afbf1897f38ed217cf7f387c6eae07ee09f05d33c79d2045a9f03e5c69a707`.

The two SDK revisions remain private. This comparison covers one
virtual output without load. The [release visit](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#held-for-release-acceptance)
still needs hover after a lock withdraws a popout on real hardware.
The [t535 development exit](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535)
calls for a disposable desktop for the two SDK measurements.

## Retry timing in the ordinary panel examples

A separate test on Crunch ran the four unmodified revision 19 panel
examples against one scripted peer. It measured the time from sending
a cleanup cancellation with reason 11 to receiving the next stream
open. The commit followed in under half a millisecond. Each cell below
gives the range in milliseconds across ten runs. The timed retry had to
fall between 1000 and 1100 ms.

- In the first case the peer published indicators after 500 ms.
- In the second case a click on the bar after 100 ms triggered one
  early retry. Every client responded within a millisecond. The peer
  cancelled the retry and sent a second click 100 ms later. The last
  column measures from the second cancellation. This click should
  leave the timer running.

| Example | Indicator update | After a second cancellation |
| --- | ---: | ---: |
| C `eb74b371e` | 1501.05–1501.43 | 100.24–100.43 |
| C `85dd64286` | 999.87–1000.93 | 999.61–1001.35 |
| Rust `141d86edf` | 1000.09–1000.13 | 100.21–100.43 |
| Rust `817856c58` | 1000.10–1000.13 | 1001.02–1001.08 |

The C example at `85dd64286` rounded its starting time down to whole
milliseconds. Five of its 20 retries started early. Both Rust examples
met the indicator deadline while consuming almost a full CPU core. A
separate one-second sample after publication measured 990 and 980 ms
of CPU time respectively, compared with zero for both C examples at
the sample resolution of about 10 ms. A fetch could finish after the
event handler returned and leave unread indicators ready on every wait.

The Mini holds the 80 results in
`~/.local/state/sophia/w3p6-t535-timing/results.jsonl`, SHA-256
`028705c3e512300aca81234e6116808dac91576792e5b10b6f02743f7ef48323`.
These are client loop timings. The peer supplied the events and
outcomes without a real Session or display.

### Exact pause and idle CPU use

The repeat on Crunch added a late picture release without an indicator
update and two delayed indicator fetches. Each of the six builds ran
four cases ten times. Keeping the release separate from the indicator
fetch exposed the late wake in both published examples. Both retried
after about 1501 ms when the peer released the picture at 500 ms.

The C example at `24ed8a9d4` keeps the deadline in nanoseconds and
rounds the remaining poll interval up. The Rust example at `087191f22`
drains completed indicator reads before waiting. Both passed all 40
checks each. The timed stream opens took 1000.42–1001.38 ms in C and
1000.41–1001.06 ms in Rust. The Rust process used at most 0.17 ms of
CPU in a 600 ms indicator sample. The previous two Rust builds used
545–549 ms. The Mini holds the 240 results in `retest/counted.jsonl`
beside the first run, SHA-256
`edc6d1a2f71b91e866201e0b03c63bc61027c2ad689fda96abdf3e006a6f6d36`.

Two separate checks of the outputs object exposed another busy loop.
When the output changed, the C client exited and requested a restart.
When the peer republished identical facts, the client stayed idle.
The Rust client at `087191f22` stayed alive in both cases and used
2991 and 2987 ms of CPU respectively in about three seconds each.
These observations are separate from the 240 timing results.

### Consuming an outputs publication

The Rust example at `1dd6c8cd0` now takes each completed outputs
object. The C example already did this at `24ed8a9d4`. Its follow-up
`39aac0e0b` adds tests only. Both examples passed the four preceding
cases ten times each. On three changed publications each printed a
restart request and exited with status one. On three identical
republications each kept running and used at most 0.15 ms of CPU in
the first second. The published Rust control at `141d86edf` failed
both output checks on every repetition.

The 138 results including controls are in `final/counted.jsonl`
beside the first run, SHA-256
`d10f9d4275ae4f82ad92e71ce94ca8788c32f5e58d9e14debebff9e799f8d017`.
This test used private example revisions. It did not change the
selected SDKs or measure the time to a displayed frame.

## Interruption and backpressure

The private test join `36efda03a4b892ddfaaa1621d820c762fe50a9e7`
adds tests to `4cfc1cb9b`. It changes no runtime behavior.

- The [interruption tests](../../../crates/sophia-session/tests/support/pointer_interruption.rs)
  drive Engine state through Session admission and the SDK's client
  state. Lock ends hover and a held button or drag with reason 8.
  A topology notice ends them with 6 before the rescan identifies
  the removed output. A picture withdrawn on its own ends them with 2.
  The fixture supplies the picture, journal and owner-loop call order.
  It cannot prove that the owner loop issued those calls.
- The [Session flood](../../../crates/sophia-session/tests/support/pointer_flood_admission.rs)
  uses a stand-in client. With acknowledgements withheld, 10,000
  motions and wheel events leave bounded work. After acknowledgement,
  Session sends the latest target and drag value and at most 16 wheel
  steps. The final drag value precedes the release.
- The [Runtime flood](../../../crates/sophia-runtime/tests/support/pointer_flood.rs)
  drives two connections sharing one registry. Of 10,000 attempts at
  the unread bar, 256 records fill its journal and 12 fill its queue.
  Each of 101 actions reaches the other client in the same service
  pass. Its charges return to baseline. When the bar starts reading,
  it receives the admitted records once in order and can send again.

These checks establish service progress and record bounds. They do
not measure physical latency or the duration of an owner-loop pass.

Five cases failed when the test binaries were built on the Mini and run
on Crunch, including two C peer checks that need the build source path.
The Linux checkout on Bean ran the all-feature Runtime library tests
(473 passed, 37 ignored) and the Session library tests filtered to
`pointer` (81 passed, two ignored). Those five cases and the four new
tests all passed. This was a focused run. The SHA-256 of `focused.log`
under `~/.local/state/sophia/t535-p5.8yCdWWik/t049/pointer.cViaiFmz`
on the Mini is
`da1c9f4b40035770a9402c7b79f2252e8e6cf32858791c5310a6422f432377fd`.

### Device removal and a moving slider

At `142dd279d`, the interruption fixture also follows a departing
device and a slider whose bounds change during capture. Both cases
exercise Engine, Session admission and the Rust SDK's record handling.
A held drag delivers its last value and one cancelled end. The next
press works. The fixture supplies the owner-loop calls, including
reason 7 for the departing device. A physical mouse can deliver events
in a different order.

The first interruption determines the reason. A topology notice
ends the press with 6 before the rescan identifies a missing output.
A withdrawn picture ends it with 2. The contract's reason 7 covers
a known loss while a target is still active. The later rescan has no
second end to send.

All four interruption tests passed in an emulated Linux guest.
The wider selection failed one test that needed a C compiler absent
from that guest. On Bean, the all-feature Session pointer selection
passed 83 tests, including the C helper and all four interruption
tests, with two ignored. Its log has SHA-256
`24a2d0354b1e36eb168c03548c4aaeeefc28899fd78f0f4f1fa75fefaf65572c`.

## Connections

The [target input decision](../decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md)
sets the disclosure boundary. [Revision 20](../../sophia-shell-r20.md)
specifies the records. The [build guide](../../building-on-sophia.md#pointer-input-for-a-bar-and-its-popout)
describes the opt-in host and the default revision 19 profile.
