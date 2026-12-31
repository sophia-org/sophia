---
id: s41omo34
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, shell, input]
---
# Tell a component about the pointer by target, not by position

## Context

A shell component learns one thing from the pointer. When the primary button is
released inside a target it declared, it receives a coordinate-free `Action`.
It cannot highlight the item under the pointer, show a pressed button, open a
context menu, scroll a list or move a slider. Lom documents the missing hover
and pressed styling, and its next accepted steps need them.
[t535](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535)
asks for a decision before any contract changes.

Most of the design exists. [Target-resolved input](../../target-resolved-input.md#event-classes-pacing-and-failure)
specifies a normalized value for a continuous target, with one stream for each
seat and one replaceable pending value. It specifies local coordinates only
under a separate revocable capability. It specifies hover and pressed feedback
as looks that Engine selects among, committed in advance, so that the client is
told nothing. It lists continuous shell targets as open. None of this reaches a
component today.

Four facts from the current source shape the choice. A reviewer who built
Lom's pull client reported them on 2026-12-30, and I checked the first two.

- The [pull profile](../../sophia-shell-pull-v1.md) carries one full placement
  for each surface. Engine has no second look to select.
- A capture survives a repaint only while the target's identity, generation,
  action, bounds, allocation and scale stay equal.
- Actions share one journal, bounded by `max_pending_actions`, and each expires
  if it is not acknowledged. Motion cannot use that queue.
- A pull commit carries one changed picture after a full repaint, with one loan
  outstanding. Feedback drawn by the client is therefore slower than feedback
  selected by Engine.

`WheelSteps` under t040 is specified for bar indicators at exactly revision 10.
No Sophia crate implements it, and that revision's pixel path is being retired
under t492.

## Decision

Nothing here is built. The text below includes the
corrections from a review on 2026-12-30 by the agent that built Lom's pull
client, read against `7021d8126`.

**1. Tell the client which target, never where.** A component may learn which
of its own presented targets the pointer is on, and that a button went down or
came up on one. Every record names an exact presented target and generation.
None carries a coordinate, a motion history, a device or a seat.

**2. The client draws its own hover and pressed looks.** On the pull path the
component repaints from the records below. The precommitted alternatives stay
specified and unused. They need a second placement that the pull profile does
not have. This choice stands only if the measured delay from motion to picture
is acceptable. See the measurement.

**3. Hover is one replaceable state.** One `Hover` record names a target or
none. Session holds one pending value for each connection and seat. A sweep
across ten targets may deliver only the last, so the client sees the current
state and not the path. While a press is held, hover reports the captured
target or none and nothing else, so that a client can release a button's
pressed look when the pointer is dragged off it. A repaint that keeps a
target's identity and bounds produces no hover change. A client whose hovered
look moves or resizes its target would otherwise loop.

**4. Press and release are ordered records, and hover is flushed first.**
Session flushes the pending hover before any ordered record, so a `Press` on
one target never arrives while the client still believes the pointer is on
another. A press is followed by exactly one of `Release` inside the target,
`Release` outside it, or `Cancel`.

**5. A whole press is admitted or none of it.** A click now produces `Press`,
`Release` and the existing `Action`, and `Action` already owns a possible
`Cancel`. Session admits a press only when room for all of its records is
reserved. With no room it consumes the press and sends nothing. `Press` and
`Release` need no acknowledgement of their own. `Action` keeps its `ActionAck`.
A component without the press grant receives `Action` exactly as it does
today.

**6. A drag carries a normalized value.** A target may declare one or two axes.
During a capture the client receives the pointer's place along each axis as a
fraction of the target's extent, clamped at the ends, at a precision and a
rate that the grant states. The stream follows the existing specification: one
for each seat, one pending value, a flush on the pacing tick, and room
reserved for the final value and the end. The target is the track. A thumb
that moves cannot be the target, because a target whose bounds change ends its
own capture. The client paints the thumb, so it trails the pointer by the
delay in the measurement.

A capture continues across a repaint while the grant, output, output
transform, interaction generation, allocation and its rectangles, scale
generation, and the target's identity, generation, action and bounds all
match, and while the target is present in every presented frame. The picture
inside the target may change freely. Dropping the target for one frame ends
the drag.

**7. Scroll becomes whole steps on any target that asks.** The `WheelSteps`
rules extend from bar indicators to any target that declares it accepts steps,
on the vertical and the horizontal axis. The bound of sixteen steps, the single
unacknowledged event and the absence of raw deltas stay. `IndicatorStep` stays
for indicators, because it ties a step to a WM action and a generic step has
no such reply. With a popout open, steps outside it go nowhere. t535 then owns
scroll, and t040 folds into it and keeps its identity and anchor. The vendored
Rust SDK already has the record and its codec. No Sophia crate uses them.

**8. Three grants, each denied by default.** `hover`, `press` and `drag` are
separate, and each needs `content-input`. Scroll goes with `press`.

**9. Every hover and press ends, in order.** Hover ends, and a press or drag
is cancelled, when:

- the pointer leaves the target;
- the target or its surface is replaced, moved or withdrawn;
- a popout opens, for everything outside it, and when a popout's dismissal is
  issued, at once and without waiting for its owner;
- the launcher takes focus;
- an application or a WM gesture takes the pointer;
- the output policy or topology changes, the WM policy restarts, the seat is
  released, the VT switches or input saturates;
- the output or the device goes away.

A surface that takes no input, such as the overlay under t537, is
treated as absent. Revocation of the endpoint clears the state and sends
nothing, as the specification already says.

**10. A lock ends pointer state before the cover.** The grant stays live under
a lock, so the rule for a revoked endpoint does not apply. Session sends the
ends at lock from room already reserved, as it keeps the `Cancel` credit for
actions today. No reset record is needed. After unlock Session sends the
current hover as a new state.

Unlock restores the same picture with its original receipt, and Session
cancels commits that arrive under the cover. A look drawn before the lock
therefore returns until the first commit after unlock. This record accepts
that. Holding the surface back would leave an empty strip in reserved space,
would need a deadline for a stuck client, and would break the rule that unlock
restores the same candidate without a repaint.

Left out of this version, on purpose:

- local coordinates. The capability mechanism stays specified and unused;
- modifier keys. They would tell a component about the keyboard while an
  application has focus;
- buttons other than the primary, apart from choice A;
- touch and a second seat's pointer;
- a cursor shape chosen by the component.

## What this discloses

A component with `hover` can learn where the pointer is inside its own
surface. Enter and leave follow the presented snapshot, so a client that
shifts its targets a little on each commit can narrow the position to a pixel
while the pointer is still. A minimum target size does not prevent this. The
only bounds are the rate of commits and the limit on targets that the
connection negotiated. A two-axis drag target that covers a surface is local
coordinates for the length of a press, which is why point 6 requires a stated
precision and rate.

The alternative is to send no hover change for a target that moves until the
pointer itself moves. That hides nothing from a client that waits for motion,
and it leaves a stale highlight when a surface changes under a still pointer.
This record takes the plain position: hover is a grant to know the pointer
inside one's own surface, at the grain and rate the contract allows.

The component learns nothing outside its surface, nothing while another
surface covers it, and nothing while locked.

## Alternatives

- **Engine-selected looks, as specified.** The client would be told nothing,
  which is the stronger position, and feedback would not wait for a client
  repaint. It needs the pull profile to carry two or three placements for a
  surface and to budget their memory. It also cannot express feedback that
  depends on client state, such as a tooltip. This is the fallback if the
  measured delay is too high.
- **Local coordinates under a capability.** This is what a widget toolkit
  expects and needs the least client change. It discloses the most and makes
  every component a consumer of a motion stream. It can be added later for one
  target at a time without undoing this decision.
- **A general event stream for the surface.** Refused by the content contract,
  which says an extension cannot become an ambient input feed for a toolkit.
- **Leave it as it is.** Components stay with click-only targets, and Lom's
  accepted steps for hover, wheel and sliders cannot proceed.

## Consequences

- Hover and pressed styling, context menus by choice A, list scrolling
  and sliders become possible for a native component.
- A toolkit that hit-tests its own widgets cannot use this directly. Its
  adapter must declare a target for each interactive item and turn target
  records back into its own events. Free-form pointer use, such as drawing on
  a canvas, stays impossible.
- Engine gains state for hover, for a press that is not yet an activation, and
  for a second button if choice A is taken. Other buttons are suppressed during
  a capture today.
- Session gains a replaceable slot for each connection and seat beside the
  action journal.
- The shell layout, golden records and both SDKs change together, and an
  independent C client and a Rust client must read the same records.

## Measurement, 2026-12-30

The question was whether client-drawn feedback is fast enough on the pull
path. niltempus set the pass mark: a 95th percentile within three refresh
periods of the display under test, with no automatic fallback line.

The run was on crunch, on DP-2 at 1920x1080 and 60.000 Hz, in an isolated
session on its own VT with the daily desktop logged out. It used the installed
release `niltempus-9151749b60886c305c21` (Sophia `089e79ad2`), the trial
client at Lom `e2d2de1`, and the tools at `79096e1a0` on branch
`t535/hover-delay-tools`, which also holds the procedure and the guest proof.
A click stood in for hover, since it takes the same route and no hover record
exists. Each cell is 200 joined clicks after 20 discarded.

| Cell | Click to picture, p95 | In refreshes |
| --- | --- | --- |
| Bar | 19.29 ms | 1.16 |
| Popout | 21.18 ms | 1.27 |
| Bar and popout both change | 37.28 ms | 2.24 |
| Bar, while it repaints | 33.07 ms | 1.98 |
| Popout, while the bar repaints | 32.91 ms | 1.97 |
| Both, while the bar repaints | 49.55, 49.66 and 49.35 ms | 2.97, 2.98 and 2.96 |

Every click was joined and none faulted. No commit happened in a minute
without clicks. A known wait of 100 ms against 120 ms in the client raised the
mean from 111.99 ms to 131.83 ms, a rise of 19.84 ms, so the method sees a
delay of that size.

Every cell is within the mark. The slowest has almost no margin: three runs
agree on 2.96 to 2.98 refreshes, and their slowest clicks took about 50.5 ms.
In that cell the client needs about 24 ms to commit two pictures behind a
frame in flight, and the picture then waits one refresh. It arises around a
popout opening or closing while the bar repaints. Moving inside an open popout
changes one picture.

Limits. The procedure asked for two full passes. niltempus ran one, and then
the slowest cell twice more, so the other cells have one run each. Injected
clicks show the software path only. One display rate was tested. The results
are in `/home/niltempus/hover-1`, `hover-2` and `hover-3` on crunch, and the
settings in `~/.local/state/sophia/development-evidence/t535-hover-delay-01/`.

The two other questions in the first draft are settled above: what is on
screen at unlock, in point 10, and what a repaint may change during a drag, in
point 6.

## Choices for niltempus

A. **A second button.** Deliver a release of the secondary button inside a
   target as an activation of a second kind, with no press record. I recommend
   yes, because context menus on bar items are ordinary. It costs new Engine
   state.

B. **Scroll.** Fold t040 into t535 as described in point 7, or keep t040 as
   the owner of wheel steps and leave scroll out of this record. I recommend
   folding, since t040's text is tied to a revision that is being retired.

C. **A cursor shape for each target.** A target could name one of the existing
   cursor roles in its committed scene, and Engine would draw it. That
   discloses nothing. I recommend leaving it out of this version and recording
   it as a sentence in t535.

D. **The fallback.** If the measurement fails, amend the pull
   profile for Engine-selected looks, or accept slower hover. I recommend
   deciding this after the number exists.

## What the contract draft settled

The [revision 20 draft](../../sophia-shell-r20.md#pointer-records) carries this
decision out. Its review on 2026-12-30 and 2026-12-31 settled points that the
decision left open. None changes a numbered point above.

- **Hover has one source.** A client's hover state is the last hover record
  it received. A press, its end, steps and an action never change it. Point 4
  holds as written. Session makes hover current before a press, before
  steps, before an activation that follows no press, and before the end of
  a press released inside its target. The end of a press released outside or
  cancelled, a dismissal and a cancel need none.
- **Acknowledgement is bounded.** Hover, drag and steps records each carry a
  sequence of their own, and one ack covers every earlier record of its kind.
  Late and repeated acks do nothing. At most five hover records are
  unacknowledged.
- **An admitted click keeps its action.** Session admits a press only when it
  has reserved everything the press can need, so a release inside always gets
  its end and its action, however the pointer moved and whatever the client
  acknowledged. Input that cannot be preceded by a current hover is refused
  before it starts.
- **A target declares activation or drag, never both.** A drag target gets a
  press, values and one end, and no action of any kind. Its action id stays
  nonzero and unused. A flag whose permission is denied makes the commit
  malformed.
- **A press on the popout's own bar survives the opening.** "Everything
  outside it" in point 9 means other components for a press or a drag. For
  hover it includes the owner's bar once that press ends.
- **A consumed outside press.** The target under a popout closed by a press
  gets no press. Hover is worked out again after the button is released and
  the closed surface has left the picture.
- **Queued steps die with their target.** A waiting count is dropped when the
  pointer leaves, the target changes or the session locks.
- **The three grants are independent.** Drag alone is valid and unusable,
  because a drag target also needs press.

**The look at unlock.** A hovered or pressed look drawn before a lock shows
until the first presented commit that changes the bar picture. If the lock
withdrew a popout or an overlay, a cleanup commit comes first, and without
new input the bar can show the old look for up to 1000 ms after the unlock.
niltempus accepted this as a stated limit on 2026-12-31. The delay on this
path has not been measured, and the hardware result above does not cover it.
One measurement of it is part of accepting revision 20.

## Acceptance and connections

niltempus accepted this on 2026-12-30 with the choices as recommended. The basis is one model for the four component records of that day: what a component may learn or cover follows Sophia's accepted contracts, what the user sees follows the conventions that panel shells already follow, and sizes, counts and timeouts are defaults that may change without a successor record. He accepted the disclosure stated above: Hyprland gives every client the pointer's coordinates inside its own surface without a grant, and this gives less. Choices A, B and C are taken as recommended. Acceptance was conditional on the measurement above. It passed on 2026-12-30, so the acceptance is final and choice D, the fallback, is not needed. The contract, layout and SDK work may start. The [plan](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535)
owns the exit and [todo.md](../../../todo.md) the state of t535 and t040. The
[investigation](../investigations/itav5tja-what-native-shell-components-lack-for-a-toolkit-drawn-desktop-shell.md)
holds the evidence that led here. [Content shells](../../content-shell.md#input-and-dismissal)
and [target-resolved input](../../target-resolved-input.md) are the contracts
this would amend. t536, keys and text, follows this record and is not decided
by it.
