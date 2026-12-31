# Shell revision 20

**Private draft. No host offers this revision and no SDK implements it.**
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

1. Session withdraws a shown overlay at once, without waiting for its owner,
   and sends its `AllocationResult` with status 4 (Invalidated) and reason
   12 (Revoked). The bar, its popout, their targets and the frame stream continue.
2. A frame that still shows the overlay is rejected with `CandidateOutcome`
   kind 3, reason 11 (Cancelled). It is not a renderer failure.
3. Session refuses every further overlay request on this connection with
   `AllocationResult` status 2 (Rejected), reason 4 (Unauthorized). A request
   when Limits never granted an overlay gets the same answer. The component
   stays connected.
4. The permission does not return on this connection, even if the profile
   grants it again. A new connection reads its own Limits.

A revocation while no overlay is shown sends nothing. The component learns of
it from the next refusal.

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
bytes. The largest scene is
`40 + 8 * 64 + 32 * 32 + 128 * 48 = 7720` bytes, within the 8192-byte record.

The last 32 bytes state the permissions and limits of the extensions. Every
pointer field is zero unless `TARGET_POINTER` was selected. Every overlay field
is zero unless `CONTENT_OVERLAY` was selected. A client refuses an object that
breaks either rule or one of these:

- each permission is 0 or 1;
- `drag_granted` is 1 only when `press_granted` is 1;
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

## A press held when a popout opens

A popout that is presented ends a press or drag held in every other component,
wherever that component is stacked. It holds even if the popout closes before
the next pointer event. A press held on a target of the popout's own component
continues while that target stays unchanged. This is the rule in
[p7n4xw9c](notes/decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md).

[s41omo34](notes/decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md)
point 9 says that hover ends, and a press or drag is cancelled, when a popout
opens, "for everything outside it". For hover that includes the owner's own
bar. For a press or drag it means other components only.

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
not ignore it. A row sets step flags or drag flags, not both.

A row with a drag flag is a drag target. It receives a press, values and one
end, and no `Action` of any kind, including kind 4 for the secondary button.
Its `action_id` stays nonzero and unused. Every other
target still receives `Action` of kind 1 on a primary release inside it, as at
revision 19. A component without `press_granted` receives exactly what it
receives today.

### Order

All of these records and `Action` take their `event_id` from one counter, so a
client can order them. A `PointerPress`, a `PointerSteps` and an `Action` each
name their target, and each also says that the pointer is on it. A client that
receives one takes that target as hovered, if the target has `HOVER`, and
ignores any `PointerHover` with a lower `event_id`. Session drops a hover
value for the same target that was still waiting. No hover record has to be
sent first, so a press never waits for an acknowledgement.

### Acknowledgement

`PointerHover`, `PointerDrag` and `PointerSteps` are acknowledged with
`PointerAck`. Each kind is counted apart.

- **Ordinary records.** At most one of a kind is unacknowledged. A newer value
  replaces the one waiting in Session.
- **Ends, from standing room.** One hover end, which is state none with a
  reason from 2 to 8, and one final drag value may be sent while an ordinary
  record of that kind is still unacknowledged. Session keeps that room free
  at all times, outside `max_pending_actions`.
- **After an end.** While a hover end is unacknowledged Session sends no
  `PointerHover` at all. A later end changes nothing for the client, which
  already holds none, so it is not sent. Never more than two hover records
  are outstanding, and the last one sent is none. A client that stops
  acknowledging is therefore left holding no target, and never a stale one.
- **What an ack covers.** A `PointerAck` names one `event_id` and
  acknowledges that record and every earlier one of the same kind. An id at
  or below one already acknowledged is accepted and changes nothing, so a
  late or a repeated ack does no harm. An id that Session never sent as one
  of these kinds is fatal.
- **Nothing waits for an ack.** A lock, a withdrawal and a revocation
  proceed whether or not the client has acknowledged anything.

### Hover

`PointerHover` gives the current state: over one target, or over none. It is
not a stream. A sweep across many targets may deliver only the last.

- A repaint that keeps a target's id, generation and bounds sends nothing. A
  client matches by target id and generation, not by candidate generation.
- While a press is held, hover names the pressed target or none. The client
  can then drop a pressed look when the pointer is dragged off.
- Hover follows the presented picture. When a surface appears, moves or
  leaves under a still pointer, Session works the state out again and sends
  it without motion.
- A surface that takes no input, such as an overlay, is treated as absent.

### Press

`PointerPress` says that the primary button went down on a target with
`PRESS`. Exactly one `PointerPressEnd` follows it, with the same `press_id`
and one outcome: released inside the target, released outside it, or
cancelled with a reason.

Neither record is acknowledged, and neither takes a place in the action
ledger. A button can be held for longer than `action_ack_timeout_ms`. When
the release is inside a target that is not a drag target, one `Action` of
kind 1 follows the end, and its deadline starts then.

Session admits a press only when it has room for the press, its end, the
`Action` and that action's possible `Cancel`. A press on a drag target also
needs every earlier `PointerDrag` to be acknowledged. Otherwise Session
consumes the press and sends none of them.

A release of the secondary button inside a target with `PRESS` that is not a
drag target sends one `Action` of kind 4, with no press record. It is acknowledged with `ActionAck`
as kind 1 is. Only one button is tracked at a
time.

### Drag

During a press on a drag target, `PointerDrag` gives the pointer's place along
each declared axis. A value runs from 0 to `drag_axis_steps`, clamped at both
ends, and an undeclared axis is 0. Session sends no more than
`drag_max_rate_millihz / 1000` values in a second.

The last value of a press has `final` set. It comes from standing room and is
outside the rate, so it is sent at once, before the `PointerPressEnd`, even
when a value was sent a moment earlier or is still unacknowledged.

The target is the track. A press continues across a repaint while the grant,
output, output transform, interaction generation, allocation and its
rectangles, scale generation, and the target's id, generation, action and
bounds all match, and while the target is in every presented frame. The
picture inside the target may change freely. A target missing from one frame
ends the press as cancelled.

### Steps

`PointerSteps` gives whole wheel steps over a target with a step flag: a
vertical and a horizontal count, each from -16 to 16, not both zero. It
carries no raw delta. Movement while one is unacknowledged stays in a count
bounded at 16 for each axis. While a popout is open, steps
outside it go nowhere.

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
| 8 | the session locked |

Session keeps standing room for one hover end, one `PointerPressEnd` and one
final `PointerDrag`, outside `max_pending_actions`, so that these ends can
always be sent.

A transient is judged when it is presented, not at the next pointer event.
A presented popout ends hover on everything outside it, in every component,
and cancels a press held in another component. A press held on an unchanged
target of the popout's own component continues, as
[the transient rule](notes/decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md)
says, and hover for that component then names the pressed target or none. A
presented launcher ends hover and cancels a held press in every other
component. A dismissal ends hover inside the popout at once, without waiting
for its owner. A press that closes another component's transient is consumed: the
target under it receives no press. After the button is released and the
closed surface has left the presented picture, Session works hover out again,
and it may then name that target.

Under a lock the grant stays live. Session sends the ends before the cover,
from the standing room. It sends no pointer record while locked. After unlock
it sends the current hover as a new state. Unlock restores the last presented
picture, so a hovered or pressed look drawn before the lock shows until the
client's first commit after unlock.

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
