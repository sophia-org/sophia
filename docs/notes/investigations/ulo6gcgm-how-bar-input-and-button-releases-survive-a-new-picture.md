---
id: ulo6gcgm
date: 2026-12-31
kind: investigation
status: investigating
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

Private measurement clients on the same Sophia revision limited their
sleep to the remaining retry interval. They also made one early attempt
on a new bar hover. That second change was specific to the measurement
clients. The ordinary SDK examples do not combine the popout and hover
targets in this way.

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
checks the selected desktop separately. The [t535 exit](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535)
still needs measurements on the release clients and physical hardware.

## Connections

The [target input decision](../decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md)
sets the disclosure boundary. [Revision 20](../../sophia-shell-r20.md)
specifies the records. The [build guide](../../building-on-sophia.md#pointer-input-for-a-bar-and-its-popout)
describes the opt-in host and the default revision 19 profile.
