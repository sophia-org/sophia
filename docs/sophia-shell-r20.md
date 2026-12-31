# Shell revision 20

**Draft. No host offers this revision and no SDK implements it.**
The [allocation ledger](../protocol/sophia-shell-allocations.md) owns its
numbers.

Revision 20 is the retained bar with one optional popout from
[revision 19](sophia-shell-pull-v1.md), with two optional extensions and
higher ceilings for two limits. It serves no other role. Every revision 19
profile keeps its masks, records and limits.

The exact values are in
[`sophia-shell-r20.kdl`](../protocol/sophia-shell-r20.kdl).

## Selection

| Extension | Bit | Mask | Decision |
| --- | --- | --- | --- |
| `TARGET_POINTER` | 30 | `0x40000000` | [s41omo34](notes/decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md) |
| `CONTENT_OVERLAY` | 31 | `0x80000000` | [k3v8qd2m](notes/decisions/k3v8qd2m-admit-an-input-transparent-overlay-and-raise-two-component-content-limits.md) |

Let E be any set of these two bits, including the empty set. The client offers
minimum and maximum revision 20 and requires exactly `0x30040781 | E`. Session
answers with revision 20 and exactly `0x30040783 | E`.

| E | Required | Welcome |
| --- | --- | --- |
| none | `0x30040781` | `0x30040783` |
| `TARGET_POINTER` | `0x70040781` | `0x70040783` |
| `CONTENT_OVERLAY` | `0xb0040781` | `0xb0040783` |
| both | `0xf0040781` | `0xf0040783` |

An extension is optional to request. Once requested it is mandatory: Session
selects all of the offer or none of it.

Session ends the attach without a `Refused` event, as for any offer that a
profile cannot serve, when:

- the revision range is not exactly 20 to 20;
- a bit of the base is missing;
- any other bit is set;
- the offer asks for an extension whose records this host does not implement in
  full.

When policy denies content or it is unavailable, Session sends one `Refused`
event with the existing reasons. `denied_capabilities` is the whole mask that
the client required.

Session never adds an extension that the client did not request, removes one
that it did, or answers with another revision. The client closes the
connection when the revision or any bit of the reply differs from the table.
Neither side falls back to revision 19 on the same connection.

## A bit is not a grant

A selected bit means that both sides implement every record of that extension.
It permits nothing. An extension that a host cannot read or write in full is
unsupported, and Session ends the attach. A permission that the profile denies
is a different case: the selection succeeds and Limits states the denial.
Session checks each permission against the profile by itself. Bit 8 in the
base is content input, and it implies none of them.

Session states each permission in Limits:

- hover, press and drag are three permissions. Each also needs content input.
  Whole scroll steps belong to press.
- the overlay is one permission.

All are denied by default. A selected extension with every permission denied is
valid, and the component works as if it had not asked.

Limits states what the connection starts with, and the most it can ever have.
It is not continuing authority. Session can revoke a permission later without
changing Limits or ending the connection, and it checks the current permission
at every use.

### Revoking the overlay

Session can revoke the overlay while the bar stays connected and shown. Then:

1. Session withdraws a live overlay allocation at once, shown or not, without
   waiting for its owner. It sends its `AllocationResult` with status 4
   (Invalidated) and reason 12 (Revoked). The bar, its popout, their targets and the frame stream continue.
2. A frame that still shows the overlay is rejected with `CandidateOutcome`
   kind 3, reason 11 (Cancelled). It is not a renderer failure.
3. Session refuses every further overlay request on this connection with
   `AllocationResult` status 2 (Rejected), reason 4 (Unauthorized). A request
   when Limits never granted an overlay gets the same answer. The component
   stays connected.
4. The permission does not return on this connection, even if the profile
   grants it again. A new connection reads its own Limits.

"Live" includes an overlay that is granted but not presented yet, also while its
loan waits. Session invalidates it once, removes its entry from `SP1D` and
stops its lifetime, so the old deadline sends nothing more. A commit for it
that arrives later is refused as in point 2.

Only a connection with no live overlay allocation gets no notice. The component
then learns of the revocation from the next refusal.

## Limits

At revision 20 the `limits` object is 296 bytes. Its first 264 bytes are the
existing body, with the same fields, offsets and rules, except for two
ceilings:

| Field | Revision 19 | Revision 20 |
| --- | --- | --- |
| `max_popout_extent_px` | 1024 | 2048 |
| `max_candidate_targets` | 64 | 128 |

A revision 20 client accepts values up to the new ceilings whatever E is.
Session chooses the values, and it may keep the old ones. Limits on bytes,
residency and coverage do not change and still apply. A target row stays at 48
bytes.

The scene in `FrameCommit` has the same new ceiling: its `target_count` is at
most 128 at revision 20, for every E. Earlier revisions keep 64 in the record
itself, so raising Limits alone would not be enough. A count above 128 is
malformed at decoding. A count up to 128 but above this connection's
`max_candidate_targets` is refused as a count over Limits is today.

The shared envelope's own bounds on rows allow a scene of at most
`72 + 8 * 64 + 32 * 32 + 128 * 48 = 7752` bytes, under the 8144 that a commit
can carry. The decision's figure of 7720 uses an older 40-byte prefix. This
profile never needs that much. Three surfaces with one full placement each and
128 targets take 6504 bytes. The whole record is then 6576 bytes with the
32-byte file header, the 16-byte commit prefix and one 24-byte predecessor.

The last 32 bytes state the permissions and limits of the extensions. Every
pointer field is zero unless `TARGET_POINTER` was selected. Every overlay field
is zero unless `CONTENT_OVERLAY` was selected. A client refuses an object that
breaks either rule or one of these:

- each permission is 0 or 1;
- `drag_axis_steps` and `drag_max_rate_millihz` are both zero when
  `drag_granted` is 0. Otherwise the first is from 16 to 4096, and the second
  is from 1000 to 240000 and a multiple of 1000, so that 60000 means 60
  values a second;
- the three remaining overlay fields are zero when `max_overlays` is 0. When it
  is 1, `max_overlay_extent_px` is 1 to 1024, `max_overlay_bytes` is 1 to
  1048576 and `overlay_lifetime_ms` is 1000 to 10000.

The profile sets the lifetime, 5000 by default. A client that refuses the
object closes the connection. It never clamps a value or drops an extension
and goes on. A Limits object is immutable for its connection, as today.

## Overlay

This section applies only when `CONTENT_OVERLAY` was selected. It carries out
[k3v8qd2m](notes/decisions/k3v8qd2m-admit-an-input-transparent-overlay-and-raise-two-component-content-limits.md).
Without the bit, role 4 and a third discovery entry are malformed.

### Asking for one

An overlay is allocation and surface role 4. Its parent is the bar's current
allocation on the same output.

| `AllocationRequest` field | Acquire (1) and modify (2) | Release (3) |
| --- | --- | --- |
| `role` | 4 | 4 |
| `edge` | The edge asked for | 1 to 4, as today |
| `prior_id`, `prior_generation` | zero to acquire, the live overlay to modify | the live overlay |
| `parent_id`, `parent_generation`, `parent_presentation_epoch` | The presented bar, as for a popout | zero |
| anchor rectangle | zero | zero |
| desired size | nonzero | zero |
| margins | The distances asked for | zero |

A release follows the same rules as for every other role. A request that breaks
a row is malformed.

`AllocationResult` has no role field. The client knows that a result is about
the overlay by `allocation_request_id`, or for status 4, where that id is zero,
by the id and generation of its live allocation. In a granted overlay's result
`acknowledged_anchor` and `allowed_reservation_extent` are zero.

In a commit, the overlay's `ContentSurface` has role 4, `parent_surface_index`
0 for the bar, and a zero anchor and `reservation_extent`.

Session centers the overlay along the edge, inside the area that reservations
leave free on the bar's output. It never clips or shrinks one.

Session refuses a request with `AllocationResult` status 2. The bar, the popout
and the frame stream continue.

| Reason | Cause |
| --- | --- |
| 1 (Stale) | The named presentation epoch of the bar is no longer current |
| 2 (Budget) | The connection already has an overlay, the size is over `max_overlay_extent_px` on an axis or over `max_overlay_bytes`, the overlay does not fit the free area, or it would pass the coverage or resident limit |
| 4 (Unauthorized) | The overlay is not granted, or no longer granted |
| 8 (AllocationLost) | The session is locked, as for a popout, or the named bar or prior overlay is not live |

The byte size is `width * height * 4` in pixels.

### What it is

- One for the component. It may be shown together with the popout.
- It counts toward the coverage limit and reserves no space.
- It is drawn above the bar and its popout. The dock, an edge provider, the
  launcher, Session notices and the lock cover are drawn above it. An opening
  launcher or popout does not withdraw it.
- It takes no input. Pointer events and the cursor resolve as if it were
  absent, and it cannot hold focus. A press does not dismiss it. Opening or
  closing one does not end a held press or a hover. A target on an overlay
  makes the commit malformed.

### How it ends

The component may close it as it closes a popout. Session also withdraws it at
once, without an `Action` and without waiting for its owner:

| Cause | Reason in `AllocationResult` status 4 |
| --- | --- |
| `overlay_lifetime_ms` has passed since the last presented change to its picture | 8 (AllocationLost) |
| the session locks, or the bar's allocation ends | 8 (AllocationLost) |
| the output is lost | 7 (OutputLost) |
| the permission is revoked | 12 (Revoked) |

One monotonic clock measures the time. It starts at the grant. The first
presented picture restarts it, and after that it restarts only when a presented
commit replaces the overlay's picture, that is, when its placement
names another resource id or generation. A commit that leaves the picture in
place does not restart it. Session never compares pixels, so a new picture with
identical bytes counts as a change.

Nothing else restarts it: not a modify, a queued commit or a loan. A commit
that is queued or completes after the withdrawal cannot bring the allocation
back.

**Added by this contract.** The decision counts only from the last presented
change. Here a granted overlay whose first picture is never presented also ends,
after the same time from the grant. Otherwise an owner that hangs could hold it
for as long as it stays connected.

Unlock does not bring an overlay back.

After a withdrawal, a pending loan, a racing offer and a racing commit settle as
for a [dismissed popout](sophia-shell-pull-v1.md#a-bar-with-one-popout). The
popout and the overlay each keep their own most recent withdrawal for this.
When both are withdrawn, see
[Both withdrawn at once](#both-withdrawn-at-once).

### Discovery and commits

The source, the outstanding loan and the frame credit stay one each. Session
reserves the overlay's two private destinations of `max_overlay_bytes` before
launch, and only when the profile grants the overlay.

`SP1D` has one 48-byte entry for each live allocation: the bar, then the popout
if there is one, then the overlay if there is one. It is 88, 136 or 184 bytes.
Read up to 184 bytes at offset zero after each grant.

**Tell the entries apart by allocation id and generation, never by position.**
A second entry is the popout or the overlay. The client matches each entry to
the `AllocationResult` that it received. An entry is never a grant.

The client ignores an entry whose result it has not read yet, and one for an
allocation that has ended. Such an entry excuses nothing else. The header, the
bar's entry and every entry that the client does know must match in full:
allocation, output and size.

A resource id belongs to one role for the whole connection, and each accepted
picture to one allocation. Neither follows the position of an entry in `SP1D`,
which changes for the overlay when a popout opens or closes.

A commit names its surfaces in the same order: bar, popout, overlay. It still
changes at most one picture and retires at most one predecessor. When several
surfaces need a new picture, the client takes turns, starting with the one that
opened last. An overlay can therefore wait for one popout picture, and the
reverse.

### Both withdrawn at once

A lock can withdraw a presented popout and a presented overlay before the next
commit. A commit that still names either one is refused, and one commit has
room for one predecessor. This profile therefore permits one exception.

**The bar-only commit.** When Session has already withdrawn both allocations,
one commit may leave out both. It names the bar alone with its presented
picture unchanged. Its predecessor is the picture of the popout or of the
overlay, whichever the client chooses. A commit without a predecessor, with a
new bar picture, or with a predecessor that is neither of the two is refused.

Session checks this against its own withdrawals, not the client's claim. If
Session withdrew only one of them, leaving out both stays refused. A client
that closes both itself uses two commits, as for any two changes.

**The second picture.** The commit does not retire it. It stays accepted and
charged. The client retires it in this order:

1. read `Presented` for the bar-only commit;
2. read `ResourceReleased` for the predecessor;
3. send `ResourceRetire` for the second picture;
4. read its `ResourceReleased`.

Waiting for the first release keeps both pictures from needing the retiring
budget together. Any other accepted picture of the two roles that was never
presented is retired the same way, one at a time, after these.

**If the commit is not presented.** A refused, failed or cancelled commit
retires nothing. A commit that the lock cover overtakes ends as
`CandidateOutcome` kind 3, reason 11 (Cancelled). A terminal outcome returns the
credit under the stream's usual rules. Both pictures stay the presented
predecessors in the accounts of both peers, and neither is shown. The client
tries again with a new candidate generation and new transaction ids, and may
name either picture. An admitted commit owes a terminal outcome, and the client
waits for it first. A `FrameRefused` before admission is not an outcome: no
terminal follows, and it neither spends nor renews the credit.

**A loan still held.** An offer or a copy for either allocation settles as
cancelled, with `ResourceStatus` 4 and then `SP1R`, both with reason 11. It
never becomes a picture of a later allocation. The bar-only commit does not
wait for it, because it needs no loan.

Neither allocation returns, whatever arrives late. Each picture is released
exactly once. The client asks for a new popout or overlay after both releases
and receives a fresh allocation. An earlier request may be refused with
reason 2 (Budget).

### Retrying a cancelled cleanup

A cleanup commit leaves out one or both withdrawn children and changes nothing
else. While the lock cover is installed, every such commit is cancelled, and
no record tells the client about the unlock. The client therefore paces itself.
This holds for every E, also without extensions.

When a cleanup commit ends as `CandidateOutcome` kind 3, reason 11, the client
starts one monotonic timer of 1000 ms from the receipt of that outcome.

- Until the next attempt, the client sends no commit and opens no stream.
  Redraws of the bar and every other wake are combined and wait. After the
  cleanup is presented, the next commit may carry the newest bar picture.
- When the timer is due, the client makes one fresh attempt, even without
  motion or new data. If that is cancelled too, the timer starts again.
- One input record may bring the attempt forward, as set out below.
- Throughout, the client keeps reading events and settles releases, loans and
  every other obligation.
- The credit can expire before the timer. The stream then closes as it does
  today. The client does not keep or reuse that credit. For the next attempt,
  timed or early, it opens a stream and commits with the new credit.
- The client retries only while the same bar allocation and grant live. If
  either ends, it drops the timer and the attempt.

**An early attempt.** The first record that meets all of these conditions uses
up the timer, and the client makes its one attempt at once:

- it is a `PointerHover` that says over, a `PointerPress`, a `PointerSteps`, or
  an `Action` of kind 1 or 4;
- its journal sequence is higher than that of the `FrameOutcome` that cancelled
  the cleanup, and the client has not handled it before;
- it names a target that is still live on the same bar allocation.

Nothing else counts: not a `PointerHover` that says none, a `PointerPressEnd`, a
`PointerDrag`, an `Action` of kind 2 or 3, or input for a withdrawn child.

Such a record is only a hint about when to try. It does not prove that the
session is unlocked, because the journal can deliver older records and a lock
sends records of its own. If the early attempt is cancelled, the client waits
the full 1000 ms from that cancellation, and no record shortens that wait. The
timed attempt that follows ends this restriction.

**Known delay.** The cleanup leaves the bar picture unchanged. Without an
eligible record, the bar can therefore show an old picture for up to 1000 ms
after an unlock, and until one more commit is presented. With one, two commits
are still needed before the bar can show a new look. How long hover feedback
takes on this path has not been measured.

Session does not hold back the terminal outcome, its credit or a retirement for
the unlock. They stay one step, as at revision 19.

### Risk

A component could draw a false label over an application, because clicks pass
through. The permission, the size and the coverage limit reduce that risk and do
not remove it. The profile documentation must say so.

## A press held when a popout opens

A popout that is presented ends a press or drag held in every other component,
wherever that component is stacked. It holds even if the popout closes before
the next pointer event. A press held on a target of the popout's own component
continues while that target stays unchanged. This is the rule in
[p7n4xw9c](notes/decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md).

[s41omo34](notes/decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md)
point 9 says that hover ends, and a press or drag is cancelled, when a popout
opens, "for everything outside it". For a press or drag that means other
components only. For hover it includes the owner's own bar, with one exception:
while a press on the bar continues, hover may still name the pressed target.
After the release, hover outside the popout is none.

## Pointer records

This section applies only when `TARGET_POINTER` was selected. It carries out
[s41omo34](notes/decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md).
Every record names a presented target. None carries a coordinate, a motion
history, a device or a seat. The allocation owner assigned the record
kinds in the layout.

### What a target asks for

The reserved word at offset 44 of a target row becomes `pointer_flags`.

| Flag | Permission in Limits | The target receives |
| --- | --- | --- |
| `HOVER` | `hover_granted` | `PointerHover` |
| `PRESS` | `press_granted` | `PointerPress`, `PointerPressEnd`, and `Action` of kind 4 for the secondary button |
| `STEPS_VERTICAL`, `STEPS_HORIZONTAL` | `press_granted` | `PointerSteps` |
| `DRAG_X`, `DRAG_Y` | `drag_granted`, and `PRESS` on the same row | `PointerDrag` |

A flag whose permission is denied makes the commit malformed. Session does
not ignore it. A row may set both step and drag flags. It still needs
`PRESS`, `press_granted` and `drag_granted`. The axes are independent.
For example, a horizontal track can accept vertical wheel steps.

A row with a drag flag is a drag target. It receives a press, values and one
end, and no `Action` of any kind, including kind 4 for the secondary button.
Its `action_id` stays nonzero and unused. Every other
target still receives `Action` of kind 1 on a primary release inside it, as at
revision 19. A component without `press_granted` receives exactly what it
receives today.

### Order

Session assigns each new pointer event and each new action an `event_id`
from one increasing counter. An `Action` of kind 3 cancels an earlier
action. It repeats that action's `event_id` and every identity field,
requires no acknowledgement and leaves the counter unchanged. A
cancellation that crosses the matching acknowledgement needs no response.

A client's hover state is the last `PointerHover` it received, and nothing
else. `PointerPress`, `PointerPressEnd`, `PointerSteps` and `Action` never
change it.

Before a `PointerPress`, a `PointerSteps`, an `Action` of kind 4, or an
`Action` of kind 1 that follows no press record, Session makes that state
current, as
[s41omo34](notes/decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md)
point 4 requires: the record's target if it has `HOVER`, and none otherwise.
The same holds before the `PointerPressEnd` of a release inside the target.
If the last `PointerHover` sent says something else, Session sends one first.

`Action` of kind 2 and 3 are not about the pointer's place. They neither
need nor change hover. A dismissal is preceded by the end of hover inside
the popout, with reason 3.

A component without `hover_granted` has no hover state and receives its
actions as at revision 19.

### Acknowledgement

`PointerHover`, `PointerDrag` and `PointerSteps` each carry a `sequence` that
counts records of that kind from 1 in the order sent. `PointerAck` names a
kind and a sequence and acknowledges every record of that kind up to and
including it. The kind is a number of its own: 1 hover, 2 drag, 3 steps. A
record is outstanding from the time it is sent until it is acknowledged.

Session keeps two numbers for each kind: the highest sequence sent and the
highest acknowledged. They belong to the connection and start again at 1 on
a new one. A sequence is never 0, in a record or in an ack, and never wraps:
Session closes the connection before it would, as it does for `event_id`.
Session checks the grant and the kind before the sequence. An ack at or
below the highest acknowledged is late or repeated and is accepted with no
effect. A lock keeps the grant, so an ack that arrives after one is an
ordinary ack. An ack above the highest sent is fatal, and so is a wrong
grant. A kind other than 1, 2 or 3 is a malformed record.

A lock, a withdrawal and a revocation wait for no ack.

### How many hover records may be outstanding

| A `PointerHover` that says | Is sent when |
| --- | --- |
| over, after motion or a presented change, also during a held press | none is outstanding. A newer value replaces the one waiting in Session |
| over, required before a press, steps or an activation | at most one is outstanding. Otherwise the input is refused before it is admitted: a press or an activation is consumed whole, and steps stay in their count |
| over, required before the end of an admitted press released inside | always, from the place reserved at admission. At most three are outstanding then |
| none | always, when the last one sent said over, from the place reserved with that one |

A press on a target with `HOVER` is admitted only when at most two hover
records are outstanding after its required one, and this also holds when no
record was required. At most five are then ever outstanding: two at
admission, a none when the pointer leaves, the over at release and the none
that follows it. An admitted press always gets its end, and a release inside
a target that is not a drag target always gets its `Action`.
A further press on a target with `HOVER` is refused while three or more
hover records are outstanding.

This limit applies only to a target with `HOVER`. Before a press on a
target without it, Session clears any reported over with the reserved
none. The press needs no credit for over. All other admission checks
still apply.

A change that could not be sent is not lost. Session works the state out
again, with no new motion, whenever an ack makes progress, at unlock and when
a press ends, and sends it as soon as there is room. A still pointer over a
target is therefore reported once the client catches up.

### Room

Each record above waits in Session's queue under a control credit until the
journal takes it. Session reserves credits when the obligation starts, as
`Action` reserves its `Cancel` today.

Every `PointerHover` that says over reserves one credit for the none that
clears it. That credit stands for as long as the client is told of a target.

A press on a target with `HOVER` takes seven more at admission:

1. the required over, if one is needed. None is taken when hover already
   matches;
2. the `PointerPress`;
3. the over that a release inside may need;
4. the none that clears it;
5. the `PointerPressEnd`;
6. the `Action`;
7. its possible `Cancel`.

With the standing credit that is eight obligations at the most. If the
client is told of no target when the press begins, the required over
reserves that credit, and it is counted then. A drag target takes the final
`PointerDrag` in place of the `Action` and the `Cancel`, and no
pending-action place. A target without
`HOVER` takes no credit for over.

Motion during a held press spends none of the seven. A none when the pointer
leaves the pressed target uses the standing credit of the over it clears. An
over when it comes back is an ordinary change, sent only when none is
outstanding. It takes a new credit and a new one for its none, and is not
sent when there is no room. Credits 3 and 4 are spent only at
the release, and are returned unused when the last record sent already says
what the release needs.

A press also takes one place among `max_pending_actions` at admission, for
the `Action` it may end in. That place is apart from the queue credits. It
counts with live actions and dismissals, so neither can take it while the
button is held. It is returned if the press ends outside or is cancelled.

A credit guarantees that Session can queue a record. It is not journal room.
If the journal is full, records keep their credits and wait, and Session
closes a component whose client makes no progress within the journal
progress timeout, as at revision 19. Pointer records never use the journal's
held reservation.

The three permissions are independent in Limits. Drag alone is a valid
grant that no row can use, because a drag row needs `PRESS`.

### Hover

`PointerHover` gives the current state: over one target that has `HOVER`, or
over none. It is not a stream. A sweep across many targets may deliver only
the last.

- An over has reason 0. A none has a reason from 1 through 8.
- When the reported target is replaced, moves, changes bounds or loses
  `HOVER`, send none with reason 2 first, even if the generation stays
  the same. Recompute hover under a still pointer. An ordinary over waits
  until all outstanding hover records, including the none, are acknowledged.
- A repaint that keeps the target's id, generation, bounds and `HOVER`
  produces no hover change by itself. This includes a change to other
  pointer flags. The client matches by target id and generation.
- While a press is held, hover names the pressed target or none, so that a
  client can drop a pressed look when the pointer is dragged off. These are
  ordinary changes and may be skipped while one is outstanding. Before a
  release inside, Session sends the over that is then required.
- Hover follows the presented picture. When a surface appears, moves or
  leaves under a still pointer, Session works the state out again and sends
  it without motion.
- A surface that takes no input, such as an overlay, is treated as absent.

### Press

`PointerPress` says that the primary button went down on a target with
`PRESS`. Exactly one `PointerPressEnd` follows it, with the same `press_id`
and one outcome: released inside the target, released outside it, or
cancelled with a reason. Releases inside and outside require reason 0.
Cancellation requires reason 2 through 8. Reason 1 ends hover only.

Neither record is acknowledged, and neither takes a place in the action
ledger. A button can be held for longer than `action_ack_timeout_ms`. When
the release is inside a target that is not a drag target, one `Action` of
kind 1 follows the end, and its deadline starts then.

Session admits a press only when it has the credits and the pending-action
place that [Room](#room) lists. A press on a drag target also
needs every earlier `PointerDrag` to be acknowledged, and any press needs the
hover state to be current. Otherwise Session consumes the press and sends
none of them.

A release of the secondary button inside a target with `PRESS` that is not a
drag target sends one `Action` of kind 4, with no press record. It is acknowledged with `ActionAck`
as kind 1 is. Only one button is tracked at a
time.

### Drag

During a press on a drag target, `PointerDrag` gives the pointer's place along
each declared axis. A value runs from 0 to `drag_axis_steps`, clamped at both
ends, and an undeclared axis is 0. Session sends no more than
`drag_max_rate_millihz / 1000` values in a second.

The last value of a press has `final` set. It comes from its reservation and
is outside the rate, so it is sent at once, before the `PointerPressEnd`, even
when a value was sent a moment earlier or is still unacknowledged.
If release inside requires a new over, Session sends the over first,
then the final drag value, then the end.

The target is the track. A press continues across a repaint while the grant,
output, output transform, interaction generation, allocation and its
rectangles, scale generation, and the target's id, generation, action,
bounds and `pointer_flags` all match, and while the target is in every
presented frame. The picture inside the target may change freely.
For any held press, a missing target or a change to any pointer flag
cancels the press with reason 2. A drag still gets its final value on
the original axes before the end. No activation follows.

### Steps

`PointerSteps` gives whole wheel steps over a target with a step flag: a
vertical and a horizontal count, each from -16 to 16, not both zero. It
carries no raw delta. Movement while one is outstanding stays in a count
bounded at 16 for each axis.

During a press on a target without a drag flag, only steps on that
target are eligible, subject to the usual checks. Drop steps over any
other target immediately. They never accumulate or move to the pressed
target.

On admission of a drag press, discard the unsent step count. Drop all
wheel input during the drag, including steps over its own track. Never
replay those steps. A refused press leaves the count alone.

A step record already sent still needs its own acknowledgement. It
cannot block a drag. Its acknowledgement during capture cannot flush any
steps. After the drag ends, count only fresh wheel input. If the earlier
record is still outstanding, the fresh count waits for its acknowledgement
as usual.

The count belongs to one target and its presentation. Session discards
it when the pointer leaves the target, when the target changes (including
any change of `pointer_flags`) and on every end below. It is never sent
for another target, and never after an unlock. While a popout is open,
steps outside it go nowhere.

The existing `WheelSteps` record keeps its meaning for bar indicators at
revisions 10 and 14, with `IndicatorStep`, which ties a step to a WM action. This
record has no such reply.

### Ends

Hover goes to none, and a held press ends as cancelled, when:

| Reason | Cause |
| --- | --- |
| 1 | the pointer left the target (hover only; a press ends by its release) |
| 2 | the target or its surface was replaced, moved or withdrawn |
| 3 | a popout or the launcher was presented, or a popout's dismissal was issued, as set out below |
| 4 | the launcher took focus |
| 5 | an application or a WM gesture took the pointer |
| 6 | the output policy or topology changed, the WM policy restarted, the seat was released, the VT switched or input saturated |
| 7 | the output or the device went away |
| 8 | the session locked, or asked the question that precedes its end |

A transient is judged when it is presented, not at the next pointer event.
A presented popout ends hover on everything outside it, in every component,
and cancels a press held in another component. A press held on an unchanged
target of the popout's own component continues, as
[the transient rule](notes/decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md)
says. Until that press ends, hover may still name the pressed target, and
afterwards it is none outside the popout. A
presented launcher ends hover and cancels a held press in every other
component. A dismissal ends hover inside the popout at once, without waiting
for its owner. A press that closes another component's transient is consumed: the
target under it receives no press. After the button is released and the
closed surface has left the presented picture, Session works hover out again,
and it may then name that target.

Under a lock the grant stays live. Session sends the ends before the cover,
from their reservations. It sends no pointer record while locked. After unlock
it sends the current hover as a new state. Unlock restores the last presented
picture, so a hovered or pressed look drawn before the lock shows until the
first presented commit that changes the bar picture. If the lock withdrew a
popout or an overlay, a cleanup commit comes first. See
[Retrying a cancelled cleanup](#retrying-a-cancelled-cleanup).

Revoking the endpoint clears all of this state and sends nothing.

### What a component can learn

A component with `hover_granted` can learn where the pointer is inside its
own surface, by moving its targets between commits. A drag target that covers
a surface gives a position for the length of a press, at the precision and
rate that Limits states. The component learns nothing outside its surface,
nothing where another surface covers it, and nothing while locked.

### Not in this revision

Local coordinates, modifier keys, a press record for any button but the
primary, touch, a second seat and a cursor shape chosen by the component.
