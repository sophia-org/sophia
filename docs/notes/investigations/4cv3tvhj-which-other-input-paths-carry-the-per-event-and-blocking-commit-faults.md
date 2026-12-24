---
id: 4cv3tvhj
date: 2026-09-19
kind: investigation
status: investigating
tags: [investigation, input, rendering, kms]
---
# Which other input paths carry the per-event and blocking-commit faults

## Question

Two faults cost a client frames under pointer motion: **per-event routing** to
the X frontend ([[c4x3drli-pointer-motion-reaches-the-x-frontend-one-event-at-a-time]])
and a **blocking cursor-only KMS commit**
([[0lamaqyi-a-blocking-cursor-only-commit-spends-the-vblank-the-next-frame-needed]]).
Both were repaired for the pointer. Does either shape exist anywhere else in
the input surface?

## Evidence

### The input surface is four kinds

`sophia_protocol::InputEventKind` (`packets/input.rs:25-39`) is the whole of
it: `PointerMotion`, `PointerButton { button, pressed }`,
`PointerAxis { horizontal_v120, vertical_v120 }`, `Key { keycode, pressed }`.
Nothing else reaches a client.

### Keyboard: not exposed, and must not be

Keys route one packet per event (`live_session/input.rs`, the `keys_routed`
sites), which is correct and cannot change: a keystroke is not superseded by
the next one the way a pointer position is, so latest-wins would drop input.
Rate is human, and synthetic repeat is bounded by the configured interval --
25 ms by default (`sophia-config/src/types.rs:229-230`), about 40 a second
against a 120 Hz frame. There is no pressure here to relieve.

### Scroll: the same shape, an order of magnitude smaller, and not fixable the same way

`PointerAxis` is routed per event and is **deliberately excluded** from the
coalescer: `coalescible_motion_key` (`sophia-engine/src/input/routed.rs`)
matches `PointerMotion` only, so an axis packet flushes as state-changing
input. That is the same per-event delivery the pointer had.

Two things bound the concern. Device rate is the report rate of a wheel or
touchpad -- on the order of 100-125 a second, against the 1000 a second a
gaming mouse produces -- so it sits near parity with a 120 Hz frame rather
than eight times over it. And the repair cannot be copied: each axis packet
carries a **delta**, so latest-wins would lose scroll distance. Collapsing
them means *summing* within a frame, which is a different operation with its
own semantics -- discrete notches versus continuous motion, and `v120`
fractions that clients accumulate themselves.

The [December comparison](#t121) measures axis delivery separately from motion.

### Touch and tablet: not routed at all

The libinput poller counts touch devices (`policy.touch_devices`,
`input/libinput/native.rs:182`) and nothing routes a touch event, because the
event surface above has no variant for one. This is not a performance question
but a missing capability: a touchscreen is inert under Sophia today. Tracked
as t122, on a Lenovo X13 that has one.

Worth noting for whoever implements it: touch motion has the pointer's shape,
not the keyboard's -- a contact position is superseded by the next one, at
device rate. It should arrive with per-contact latest-wins coalescing on the
frame boundary from the start, rather than repeating this repair later.

### The blocking commit has no sibling at pointer rate

Every `.blocking()` atomic commit in the backend:

| site | path |
| --- | --- |
| `native_primary_plane/request.rs:404` | the cursor-only commit, now gated |
| `native_primary_plane/multi_head_submit.rs:90,129` | topology change (modeset) |
| `native_scanout/prepare.rs:439` | applies a policy; blocking only for `blocking_modeset` |
| `hardware_validation/mirror_probe.rs:354` | startup probe |

Modesets and probes are rare and expected to block. The cursor-only commit was
the only one reachable at the rate a hand moves a mouse, which is why it was
the only one that cost frames.

## Finding and resolution

**Answered.** The keyboard is not exposed. The blocking-commit fault has no
sibling: every other blocking commit is a modeset or a probe. Scroll deltas keep their original order
after the [guest comparison](#t121).
Touch is not routed at all, which is a capability gap rather than a
performance one (t122), and should be built with frame-boundary coalescing
rather than acquiring it later.

## t121

**Keep individual scroll deltas.** The measured wheel rate reached
Session without a backlog of expired input waits. Combining notches
could erase direction changes. This trial gives no reason to change
that behavior.

One normal-mode guest on Crunch ran Hagia with i3 and one xterm on
2026-12-24. The pointer stayed over the terminal. After idle, QMP sent
alternating relative motion and then alternating wheel notches, 3,750
commands in about 30 seconds per active phase. The guest had a seat
and a 13.33 ms frame interval. Six periodic samples bracketed about
25 seconds within each phase.

| Phase | Routed events | Input waits selected | Input waits expired | Owner CPU, one core |
| --- | ---: | ---: | ---: | ---: |
| Idle | 0 | 0 | 0 | 0.23% |
| Motion | 1,557 | 20,453 | 18,893 | 3.24% |
| Wheel | 3,127 | 0 | 0 | 1.34% |

Each five-second wheel interval counted 625 or 626 axis events. Motion
had 311 to 313 routed events per interval. The totals count routes
accepted by Session. They do not confirm delivery to the application.
Input receipt waits are separate. None expired. No cadence repaints
were counted in these windows, so the comparison cannot establish frame
cost, physical device performance or a cost per wake.

The signed bundle `~/.local/state/t331/t121-guest.erS1hkVo` on Crunch
has manifest prefix `bc2924463f26`. Its analysis reproduced byte for
byte. One predeclared boot completed with clean teardown. The plan
names `cc3cb12f7`, which added the sender to the actual Session build
`7962a29e9`. A development image failure, a missed readiness marker
and a successful rehearsal are separate. The original sender skipped
the lateness check after sleeping. Disregard its zero lateness claim.
The counts and elapsed times still give about 125 Hz on average.
`5e6b3868e` fixes timing for future runs and includes three clock
tests. The guest was not repeated.


The integrated workspace check of `a73535021` passed on Crunch.
The [t157 record](4m65c17q-primary-selection-does-not-reach-another-client-from-xterm.md#pointer-routing-under-verbose-logging-on-2026-12-24)
identifies the shared gate and its limits. [t389](#t389) owns the
excess motion waits.

## t122

### One contact on the X13 internal panel

On 2026-12-24 the owner chose to defer the mouse press. Session places
the pointer on contact down. A lift within the movement threshold sends
a left press and release at the starting point. Crossing the threshold
sends the press at the starting point before the first drag motion.
Returning inside the threshold keeps the drag active. Coalesce motion
at frame boundaries and flush the last motion before release.

Cancellation before a press reaches its recipient discards the pending
gesture. During an active drag with a valid route, cancellation sends
one ordinary release at the last position. **That release can activate a
control.** This is Sophia's choice for mouse clients. The client receives
ordinary pointer events only. Long press has no separate action.

### Trial settings and checks

Start with a distance greater than eight logical pixels from the down
point, measured in a straight line. Check just below, at and above the
threshold. The value still needs evaluation on the panel. Track one
device and contact per seat. Ignore other contacts and never promote a
finger already down. Pin the internal panel and drop a pending gesture
if its mapping or target disappears. Check that relative mouse motion
continues from the placed point and that touch cannot take over a mouse
drag.

At `889f4c7fe` on `t122-touch-backend`, contacts reach Session and
are dropped there. For the Session work, check cancellation during
capture, focus handoff and delayed lease activation. Exercise a full
queue and room for just one edge. A refused press must leave no release
to send. A delivered press must never release on a different client.
Check lock, device removal, seat loss and output loss for stale clicks
after recovery. Forced seat release and output loss revoke the route
immediately without a synthetic release, as [t390](#t390) records.

### Panel mapping review on 2026-12-24

The unmerged helpers at `2183441e4` track a primary contact and decline
rotated or mirrored panels. The placement test uses matching aspect
ratios. An unrotated single head alone does not guarantee that a fraction
of the glass maps to the same fraction of the logical output.
[Scene projection](../../../crates/sophia-engine/src/composition_plan/projection_geometry.rs)
can add margins with Fit or crop content with Cover. Before connecting
touch to input, require the projected image to fill the head exactly
or account for its offset and extent. Test both mismatched modes and
retain matching Fit as a control. This is a source finding. No touch
event from this trial has driven a window.

## t389

On 2026-12-24, four five-second windows on Crunch with no presented
frames used about 2–3% of one CPU on the owner thread. Session attributed
1,829–2,228 waits to input per window, including 1,605–1,984 expirations.
The observation in `~/.local/state/t331/t121-live-scroll.wr5ka5mR` mixed
wheel use and scrollbar drags. Its initial interpretation of the counts
as packet wakes, and the resulting cost per wake, do not hold.

With a physical seat, the [wait plan](../../../crates/sophia-session/src/live_session/owner_loop/wait_plan.rs)
caps the wait at 1 ms for pending work. Input wins ties. `selected_input`
counts turns assigned that cap, and `expired_input` counts waits that ran
to the deadline. Any ring can end a wait early. The [held work](../../../crates/sophia-session/src/live_session/owner_loop/owner_held_work.rs)
could be repeat, pending keys, buffered motion, a focus handoff, input
held for a lease, policy work, a floating gesture or cursor enlargement.
The retained records do not identify which.

Use t121's normal-session guest as the baseline. Proof sessions with a
physical seat impose their own 1 ms cap even when idle. Compare idle,
motion and wheel separately at matched rates and duration. Record admitted
events, selected and expired waits, owner CPU and frame timing. Identify
the outstanding work before changing scheduling. Retain aggregate counts
only.

Show fewer unnecessary expirations for the identified case with the same
workload. Verify prompt delivery, repeat, release, focus handoff and
frame deadlines, including a held event with no subsequent input. Check
for lost events and spinning. If a safe reduction cannot be demonstrated,
keep the current wait and record the limiting case.

### Motion deadline comparison on 2026-12-24

`7b51f876a` lets buffered motion wait for the remaining frame interval.
Another holder, earlier frame deadline or wake can shorten that wait.
The motion cap has a 1 ms floor so that an overdue timestamp cannot
spin while routing is suppressed. With no physical poller, motion
adds no cap. A due flush clears the timestamp even if the coalescer
is empty. Other holders and proof sessions retain their short waits.

The [baseline](#t121) and one predeclared follow-up used identical
guest profiles, driver, analysis and image builder. Both sent alternating
motion at an average of 125 Hz. The sender's lateness accounting was
corrected between runs. The signed follow-up is in
`~/.local/state/t331/t389-guest.yLj7EeKl` on Crunch, manifest prefix
`85f5984c3edd`. Both analyses reproduced byte for byte.

| Motion phase | Baseline, 25.00 s | Deadline, 25.01 s |
| --- | ---: | ---: |
| Motion events routed | 1,557 | 1,555 |
| Input waits selected | 20,453 | 3,111 |
| Input waits expired | 18,893 | 1,551 |
| Receipt waits selected | 3,125 | 3,125 |
| Receipt waits expired | 0 | 0 |
| Owner CPU, one core | 3.24% | 1.66% |

Expired input waits fell about 92%. Each of the five follow-up intervals
had 309–311 expirations and 311 motion routes. The prediction of about
62 selected waits per second was low. About 62 expired and about 124
were selected each second, as data can arrive before the deadline.
Idle and wheel CPU stayed at 0.23% and 1.34% respectively. Neither
phase had an expired input wait.

This is a comparison of two guest windows with no cadence repaints.
It does not establish frame cost, physical response time or a guaranteed
CPU saving. Routed motion approximates flushes. There is no separate
counter for motion as the only holder. Suppression across a change of
owner was not exercised.

`eb3bf797c` retained the debug budget check when motion overlaps
other work. The wait tests cover mixed holders, earlier deadlines,
overdue motion, proof mode and no poller. A real notification before
the wait recorded one selected input wait and zero expirations.

The integrated `cargo xtask check` on Bean passed on `eb3bf797c` with
893 successful test summaries. That includes the motion deadline,
repeat cadence, lease release and focus handoff tests. See
`~/.local/state/sophia/integrated-eb3bf797c.112nTJJ2/full.log` on
bean-void, SHA-256
`b0c546341f1c1e3c2d14e4daeda90d4e4ef58ade709d9411d4ffff660342a102`.
The guest measurement and these checks close t389 for buffered motion.
The other reasons for short waits have no comparable measurement.

## t390

### A pointer disappears during a press

At `eb3bf797c`, [Session input routing](../../../crates/sophia-session/src/live_session/input/routing.rs)
released departed keys but could leave a pointer button down. On
2026-12-24 the owner chose an ordinary release at the last pointer
position for the initiating button. It can activate a control.
[Touch cancellation](#t122) follows this rule once a drag starts.

The final scope covers device removal and a requested VT switch.
Route the release once to the original lease target, after buffered
motion. For a requested switch include it in the existing delivery
barrier before the epoch changes. Check the state on the next motion,
a late button up, loss of another device and a change of target.
Keep existing drag behavior when a pointer simply leaves the lease
scope. Record the limit for simultaneous buttons and run the
workspace gate.

### Delivery before a change of authority

At `668ba7046` on `pointer-press-abandoned`, the proposed device removal
and requested VT switch paths flush buffered motion before the release.
The switch helper tracks both deliveries and adds the release to the
barrier. The [seat loop](../../../crates/sophia-session/src/live_session/owner_loop/lifecycle/seat.rs)
drains pending deliveries before advancing the epoch on a requested switch.
The helper test stops at the barrier. It does not exercise that drain.

At `4064f14d5` the three physical delivery paths share
[lease accounting](../../../crates/sophia-session/src/live_session/input.rs).
An accepted initiating release settles the lease even if it waited for
focus. A refused initial press rolls back its provisional lease.
[Session tests](../../../crates/sophia-session/tests/support/held_pointer_button.rs)
check both sequences with device removal. They also check a second
output, buffered motion, a late release, an intervening different button
and device ID reuse. The synthetic release goes into the delivery
barrier and leaves the physical button count unchanged.
[X11 socket checks](../../../crates/sophia-x-authority/tests/x11_wire/pointer_press_abandoned.rs)
observe one release and a clear button mask on the next motion.

On Crunch the routing module passed 63 tests with ten ignored.
Clippy with warnings denied passed for Engine, Session and the X
authority across all targets and features. The checks cover the
initiating button only. A second simultaneously held button and
a physical VT handoff remain unverified.

The signed merge `cfe6fc46b` passed the offline workspace check on Bean
with devices hidden. The log includes all six Session release tests,
both X11 controls and the existing drag test. The directory is
`~/.local/state/sophia/gate-cfe6fc46b.bKh9Yt7x` on Bean. The SHA-256 of
`full.log` is
`5ea3132ca27db4796f124468723bc524da7d17d84cb0ace3ddf0c7479865ce5f`.
The separate [default-feature test fix](faon4eja-native-component-ownership-audit-and-reusable-c-wire-boundary.md#work-per-round-and-component-loss-december-24)
followed this run.

### Known limit on forced loss

On 2026-12-24 the owner excluded forced seat release and output loss
from the release requirement. Both keep immediate revocation with no
synthetic button release. The broker checks the current epoch before
taking a queued event, so revocation could overtake a release queued
just beforehand. A client can miss the end of the gesture.

The software checks above close t390 for the agreed scope. Revisit
forced loss only if a problem appears in ordinary use. In that case
evaluate having the authority emit the release while applying the new
epoch, without delaying revocation.

## t391

### Wait for the next key repeat

On 2026-12-24 the owner placed this work after touch (t122) and held
pointer buttons (t390). On Crunch release `niltempus-e0c40c629c30`,
two five-second windows after scrolling recorded 1,703 and 1,394
`expired_input` waits. The overlapping interval from 1,991 to 2,006
seconds of uptime included 74 observed key events. Several kinds of
pending input share that counter. The observations cannot attribute
the waits to key repeat alone. Typing CPU cost was not measured.

[Engine](../../../crates/sophia-engine/src/input/repeat.rs) tracks the
next repeat time per seat. [Session](../../../crates/sophia-session/src/live_session/owner_loop/owner_held_work.rs)
counts any armed repeat as pending input. With a physical input poller
the [wait plan](../../../crates/sophia-session/src/live_session/owner_loop/wait_plan.rs)
then caps each wait at 1 ms. Follow [t389](#t389) for repeat alone.
Use the earliest armed deadline across seats and keep every shorter
wait, including the maintenance limit and other pending input.

Check the first delay, subsequent intervals, overdue repeats without
spinning, and release or cancellation before the deadline. Verify that
new input wakes the owner promptly and that proof sessions keep their
existing wait. Compare idle, typing and a sustained repeat on matched
builds before and after. Show fewer input timeouts during the hold,
unchanged repeat timing and no repeats after release. Report owner
CPU and wake counts without recording key values or text.

## Validation and remaining work

- [x] Measure wheel delivery and decide whether to sum axis deltas (t121).
- [ ] Route one touch contact as the pointer. Keep the last motion per
  contact at each frame boundary. Check release, cancellation and device
  removal without transferring a press to another contact (t122).

## Connections

- [Pointer motion reaches the X frontend one event at a time](c4x3drli-pointer-motion-reaches-the-x-frontend-one-event-at-a-time.md) —
  the per-event fault, repaired for motion.
- [A blocking cursor-only commit spends the vblank the next frame needed](0lamaqyi-a-blocking-cursor-only-commit-spends-the-vblank-the-next-frame-needed.md) —
  the blocking-commit fault, which this audit finds has no sibling.
