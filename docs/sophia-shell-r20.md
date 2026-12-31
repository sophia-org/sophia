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
- `drag_axis_steps` and `drag_max_rate_millihz` are both nonzero when
  `drag_granted` is 1 and both zero otherwise;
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
