---
id: h4t9m2vd
date: 2026-12-30
kind: investigation
status: investigating
tags: [investigation, shell, input, performance]
---
# How to measure pointer-to-picture delay on the pull path

## Question

[The t535 proposal](../decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md)
lets a component draw its own hover look. It stands only if the delay from
pointer to changed picture is acceptable on the
[pull path](../../sophia-shell-pull-v1.md). No measurement exists. This note
fixes the procedure before any run. Nothing has been run yet.

## A click can stand in for hover

No hover record exists, and none may be built before the decision. A click on
a declared target already takes the same route: Engine finds the target,
Session writes one record, the client wakes, repaints the whole surface, lends
it, commits, and Engine presents. The trial client changes the look of the
clicked target when it receives the `Action`.

Two differences remain. A real hover change starts from motion instead of a
button release. It also passes through a replaceable slot, which can only
merge changes. The result is an estimate for hover and a direct measurement
for a pressed look. Repeat the main cells once a hover record exists.

## What is recorded

All times come from `CLOCK_MONOTONIC` on one machine.

| Point | Source | Exists |
| --- | --- | --- |
| T0, release injected | The uinput injector takes the time just before it writes the release | Needs adding |
| T1, action issued | `sophia_shell_action_receipt status=issued`: `event_id`, `monotonic_usec` | Yes |
| T2, client has it | Trial client: `event_id`, time | Trial patch |
| T3, commit sent | Trial client: `candidate_generation`, the newest `event_id` it shows, stream id, time | Trial patch |
| T4, picture on screen | `sophia_shell_native_binding` gives the native frame for a `candidate_generation`. `sophia_shell_native_completion` gives its `monotonic_usec` | Yes |

The result is T4 - T0. Report T1 - T0, T3 - T2 and T4 - T3 too, so a slow
stage can be named.

Match presses to actions by order, and require equal counts. T4 is the first
completion of a frame whose commit shows this `event_id` or a later one. Match
bindings on connection, grant and output as well as on generation.

A completion counts only with `timestamp_source=kernel`,
`missing_kernel_timestamp=0` and `drm_timestamp_monotonic=1`. Anything else
makes the cell void. T4 is the page flip, not light from the panel. Panel scan
and pixel response come on top.

## Build and client

- Release build with `native-pixel-popout`. Run with `--frame-history=full`;
  the other modes omit or defer the frame records.
- The client is a bar with one popout on the pull profile. Its trial patch
  lives in the client's repository or in a private tree, never in Sophia. It
  adds T2 and T3, the changed look, a fixed test layout, and the two switches
  below. The layout has no clock and no service data.
- Switch 1 keeps the frame stream busy: after each presentation the bar
  repaints one small block and commits again.
- Switch 2 waits 20 ms before painting. It is for the control only.
- Record source revisions, build features, binary hashes, output mode, scale
  and both surface sizes.

## Cells

One output, one head, at its normal refresh rate and scale.

| Cell | Surfaces | Pictures changed by one click |
| --- | --- | --- |
| A | Bar alone | The bar |
| B | Bar and open popout, click inside the popout | The popout |
| C | Bar and open popout, click inside the popout | Both. T4 is the later one |

Run each cell **idle** and **busy**:

- **Idle:** no commit between clicks. The gap is random from 1.0 to 1.5
  seconds. Frame credit lasts at most 250 ms, so each click should find the
  stream closed. Count the stream openings to confirm this.
- **Busy:** switch 1 on. The gap is random from 0.3 to 0.5 seconds.

Random gaps keep clicks from locking to the refresh. In B and C every click
must land inside the popout, because a click outside dismisses it.

C is an upper bound rather than a common case. Under the t535 proposal an open
popout ends hover on the bar, so moving within the popout changes one picture.
Both change together only around opening and closing. The decision should rest
on A and B.

Take 400 clicks for each cell after 20 that are discarded. Do it as two runs of
200 in fresh sessions, with the order of cells reversed in the second. With 400
samples, the 371st and 389th sorted values give about a 95 percent interval for
the 95th percentile. At these gaps the clicks take about 33 minutes in
total, plus startup.

## Controls

1. **No clicks, idle, one minute.** No commit may appear. Otherwise the cell is
   not idle.
2. **Known delay.** Cell A, busy off, switch 2 on, 100 clicks. The mean must
   rise by about 20 ms against cell A idle. If not, the timing chain is wrong
   and no cell counts.
3. **Look check.** Capture the clicked target once before and once after a
   click in each cell, to show that the counted frame carries the change.

## Report

For each cell and state give the count, p50, p95 with its interval, maximum,
and the same figures in refresh intervals. `mode_refresh_millihz` in the
binding gives the interval. Report both runs separately as well as together.

Never drop a sample silently. List missing, void and unmatched clicks. A cell
with more than one percent of them is void and is run again after the cause is
known.

Agree on the pass mark before the run. I propose p95 of T4 - T0 for A and B,
idle and busy:

| Worst of the four | Meaning |
| --- | --- |
| At most 50 ms | Client-drawn hover stands |
| Over 50 and up to 100 ms | niltempus decides after trying it |
| Over 100 ms | Use the fallback in the t535 record |

These marks are a judgment. 50 ms is three refreshes at 60 Hz.

## Where to run

1. **A disposable guest first.** This proves the records, matching and
   controls. Its times do not count, because it renders in software and has
   no real display clock.
2. **Then real hardware.** Use the machine and display that niltempus names.
   This takes over the display and needs a pull build there, so it needs their
   explicit permission. Stop builds and other heavy work first.

A [virtual device](wq3n8fkz-which-physical-acceptance-rows-a-virtual-device-could-drive.md)
must exist before Session opens its seat.

## Preparation still needed

- The injector must move the pointer to a point, send a release, and print T0.
  Sophia's own injector left the tree in `2d69924a9`, with the desktop
  assembly tools. Its last version here already recorded an injection time
  from the monotonic clock, but had no option for a click or vertical motion.
  Check the copy that replaced it before writing anything.
- The trial patch to the client.
- A small script that joins the two logs and prints the report. Test it on a
  made-up log with a known answer, one missing completion and one fallback
  timestamp.

## Connections

The measurement belongs to
[t535](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535).
Its result goes in this note, and the decision stays in the t535 record.
