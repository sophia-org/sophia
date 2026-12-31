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
fixes the procedure and the pass mark before any run on hardware.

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
| T0, release injected | `click.py` takes the time just before it writes the release | Yes |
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
- Switch 2 waits a chosen time before painting. It is for the control only.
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
2. **Known delay.** Cell A, busy off, 100 clicks each with a wait of 100 ms and
   of 120 ms before painting. The mean must differ by about 20 ms, both from
   client to commit and from click to picture. If not, the timing chain is
   wrong and no cell counts. Do not compare one 20 ms wait with none: Session
   may already be waiting after a click for other reasons, and that hides part
   of a short delay. See the guest result.
3. **Look check.** Capture the clicked target once before and once after a
   click in each cell, to show that the counted frame carries the change.

## Report

For each cell and state give the count, p50, p95 with its interval, maximum,
and the same figures in refresh intervals. `mode_refresh_millihz` in the
binding gives the interval. Report both runs separately as well as together.

Never drop a sample silently. List missing, void and unmatched clicks. A cell
with more than one percent of them is void and is run again after the cause is
known.

niltempus set the pass mark on 2026-12-30, before any run. It applies to T4 - T0
for A and B, idle and busy:

- **p95 within three refresh periods of the display under test passes.** That
  is 50 ms at 60 Hz. The pull path as read takes up to two refreshes, and one
  is margin.
- **Above that there is no automatic fallback.** niltempus tries hover on the
  real machine with the numbers and decides.

State every result in refreshes as well as milliseconds, and record the refresh
rate of each run.

## Where to run

1. **A disposable guest first.** This proves the records, matching and
   controls. Its times do not count, because it renders in software and has
   no real display clock.
2. **Then crunch**, which niltempus chose for the hardware run. Use an isolated
   test session on its own VT, never the daily desktop, at a time they agree
   to. Stop builds and other heavy work first.

## How to run it on hardware

`tools/probes/action_delay/` holds the parts:

| File | Does |
| --- | --- |
| `session.sh` | Runs one short session per cell on the current VT, with the launch scope a pull build needs, and removes the scope after |
| `click.py` | Clicks one point and records T0 |
| `join.py` | Joins the records and prints the report. `tools/tests/action_delay_test.py` checks it against made-up logs |

The kernel input device is niltempus's `tools/probes/uinput_desktop.py`, used
from that repository. It stops when its VT leaves the foreground. The trial
client lives on a branch of the client's repository.

1. Build the trial client from its branch. Take Sophia and the window manager
   from a release built with `native-pixel-popout`. Nothing is installed.
2. Log out of the daily desktop if it is a pull session. A packaged pull build
   starts its copy helper only from the login's fixed control group,
   `/sys/fs/cgroup/sophia-pull/u1000`, so two cannot run at once. Leaving its
   VT is not enough. The runner refuses to start while the group exists, and
   removes it when it ends.

   The login helper creates that group at login and removes it at logout. It
   needs the group to be absent, as the runner does. So check that it is gone
   after the logout, and again before the next login:

   ```sh
   test -e /sys/fs/cgroup/sophia-pull/u1000 && echo still there
   ```

   If it stays, read `cgroup.events` in it. Remove the tree only when that says
   `populated 0`:

   ```sh
   sudo find /sys/fs/cgroup/sophia-pull/u1000 -depth -type d -exec rmdir {} \;
   ```

3. Log in on a free text VT, such as tty3, and note `$XDG_SESSION_ID`.
4. Write a settings file. The header of `session.sh` explains each line.

   ```sh
   VT=tty3
   RUN_AS=ACCOUNT
   PROGRAMS=RELEASE/target/release
   WM=$PROGRAMS/WINDOW-MANAGER
   CLIENT=TRIAL-CLIENT
   CLIENT_CONFIG=TRIAL-CONFIGURATION
   PROBES=NILTEMPUS-CHECKOUT/tools/probes
   CONNECTOR=DP-1
   MODE=1920x1080@60
   BAR_AT=1880,12
   POPOUT_AT=1732,85
   EXTRA_ENV="LIBSEAT_BACKEND=logind XDG_SEAT=seat0 XDG_VTNR=3 XDG_SESSION_ID=ID"
   ```

   The two points fit the trial configuration at 1920x1080 and scale 1. For
   another width W they are `W-40,12` and `W-188,85`.
   `MODE` picks the listed mode nearest to the given rate, within 0.5 Hz. The
   report prints the exact rate that Session recorded.
5. Try the chain with one short cell, about a minute:

   ```sh
   sudo sh tools/probes/action_delay/session.sh SETTINGS ~/hover-try bar:25:0
   ```

6. Run both passes, with the order of cells reversed in the second. A pass
   takes up to 36 minutes, and each count includes the 20 clicks that
   `join.py` discards:

   ```sh
   sudo sh tools/probes/action_delay/session.sh SETTINGS ~/hover-1 \
       bar:220:60 bar-delay100:120:0 bar-delay120:120:0 \
       popout:220:0 both:220:0 \
       bar-busy:220:0 popout-busy:220:0 both-busy:220:0
   sudo sh tools/probes/action_delay/session.sh SETTINGS ~/hover-2 \
       both-busy:220:0 popout-busy:220:0 bar-busy:220:0 \
       both:220:0 popout:220:0 bar:220:0
   ```

7. Report each cell over both passes:

   ```sh
   python3 tools/probes/action_delay/join.py --surfaces bar \
       ~/hover-1/bar/console ~/hover-2/bar/console
   ```

   Use `--surfaces popout` for the popout cells and `--surfaces bar,popout` for
   the cells where both change.

Each session ends by itself, and the runner stops at the first one that fails.
Ctrl+Alt+Backspace ends a session early. Switching away from the VT stops the clicks, and
the cell then reports missing clicks and is void. On its own VT the click
script runs as:

```sh
PYTHONPATH=NILTEMPUS-CHECKOUT/tools/probes python3 \
    tools/probes/action_delay/click.py --isolated-session --vt tty3 \
    --size 1920,1080 --at 1880,12 --clicks 220 --gap 1.0 1.5
```

`session.sh` does this itself. The virtual device proves the software path
only and is no physical input acceptance.

## Guest result, 2026-12-30

The method works in the guest. **The times below do not count** and say nothing
about the pass mark: the guest renders in software and has no real display
clock.

Installed Sophia release `niltempus-9151749b60886c305c21`, trial client
`e2d2de1`, 1920x1080 at 60 Hz, one boot per cell. The first five clicks of
each cell are discarded.

| Cell | Joined | Frame streams | Click to picture p50 | p95 | p95 in refreshes |
| --- | --- | --- | --- | --- | --- |
| bar | 100 of 100 | 100 | 37.9 ms | 41.6 ms | 2.49 |
| popout | 40 of 40 | 40 | 43.9 ms | 58.2 ms | 3.49 |
| both | 40 of 40 | 40 | 76.8 ms | 80.0 ms | 4.80 |
| bar-busy | 40 of 40 | 1 | 55.0 ms | 86.6 ms | 5.20 |
| popout-busy | 40 of 40 | 1 | 78.8 ms | 94.7 ms | 5.68 |
| both-busy | 40 of 40 | 1 | 95.6 ms | 138.1 ms | 8.28 |

- **No clicks:** no commit in the quiet minute.
- **Known delay:** from 100 ms to 120 ms the mean rose 23.7 ms (±1.1, two
  standard errors) from client to commit and 22.7 ms (±2.5) from click to
  picture. The medians rose 21.6 ms and 20.2 ms. The whole rise is in the stage
  that holds the wait, and it reaches the total. The mean is 3 to 4 ms above 20
  because the client stage itself ran long in the 120 ms cell; the cause is
  not known. A unit test run on the same host overlapped the series.
- **Look check:** only the surfaces a cell names changed. The busy popout cell
  also changed 111 pixels in the bar, which is its small repainting block.

An earlier series failed in two ways, both now fixed. The calendar button moved
with the month name, so a click closed the popout and later clicks met nothing;
the trial client now keeps one layout. One 20 ms wait against none raised the
client stage by 19.9 ms but the total by only 13.8 ms, so the control became a
pair of long waits.

Another agent reported three probes of 20 to 80 ms on one processor of the host
during the series. Two fell between cells. One overlapped clicks 8 to 15 of the
bar cell, which look like the rest. No sample was dropped.

Not shown here: taking the seat on real hardware, because the guest runs
without a login manager.

## Connections

The measurement belongs to
[t535](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535).
Its result goes in this note, and the decision stays in the t535 record.
