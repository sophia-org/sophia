# Shell revision 21

**Draft. No host offers this revision and no SDK implements it.**
The [allocation ledger](../protocol/sophia-shell-allocations.md) owns its
numbers.

Revision 21 is [revision 20](sophia-shell-r20.md) with two more optional
extensions. It serves the retained bar with its one popout and no other
role. The launcher keeps its own earlier profile and its own records. Every revision 20 selection keeps its records and rules, and no
revision 21 record is valid at revision 20.

The exact values are in
[`sophia-shell-r21.kdl`](../protocol/sophia-shell-r21.kdl).

## Selection

| Extension | Bit | Mask | Decision |
| --- | --- | --- | --- |
| `TARGET_POINTER` | 30 | `0x40000000` | as at revision 20 |
| `CONTENT_OVERLAY` | 31 | `0x80000000` | as at revision 20 |
| `NAMED_OPENINGS` | 32 | `0x100000000` | [ei8cndcv](notes/decisions/ei8cndcv-let-a-key-or-a-granted-caller-ask-a-component-for-a-named-opening.md) |
| `POPOUT_KEYS` | 33 | `0x200000000` | [207bij6b](notes/decisions/207bij6b-let-a-popout-hold-the-keys-while-the-user-types-in-it.md) |

Let E be any set of these four bits, including the empty set, sixteen in
all. The client offers minimum and maximum revision 21 and requires exactly
`0x30040781 | E`. Session answers with revision 21 and exactly
`0x30040783 | E`. The mask is the existing unsigned 64-bit field. With all
four, the client requires `0x3f0040781` and is welcomed with `0x3f0040783`.

Everything else in revision 20's sections "Selection" and "A bit is not a
grant" holds with 21 for 20: a requested extension is mandatory, an offer
that the host cannot serve in full ends the attach, neither side falls back
on the same connection, and a selected bit permits nothing.

The two new extensions are independent. Either works without the other, with
one exception: a lease that starts from a key-requested opening needs both.

## Limits

At revision 21 the `limits` object is 312 bytes. Its first 296 bytes are
revision 20's, with the same rules. The last 16 are:

| Field | Offset | Zero unless | Otherwise |
| --- | --- | --- | --- |
| `max_named_openings` | 296 | `NAMED_OPENINGS` | 8 |
| `keys_granted` | 298 | `POPOUT_KEYS` | 0 or 1 |
| `opening_claim_ms` | 300 | both, and `keys_granted` is 1 | 100 to 5000. The time from a consumed Opening to the first picture of the popout that claims it |
| `opening_list_interval_ms` | 304 | `NAMED_OPENINGS` | 250 to 10000 |
| reserved | 308 | | 0 |

Advertising openings needs no grant, so `max_named_openings` is a bound and
not a permission. `keys_granted` is the permission for a key lease. The
profile denies it by default, and Session can revoke it later without
changing Limits. A client refuses an object that breaks a rule above and
closes the connection.

## The allocation request

At revision 21 `AllocationRequest` is 136 bytes for all sixteen selections,
the empty one included. The first 128 bytes are unchanged. The last 8 are
`opening_event_id`.

It may be nonzero only in a request that acquires a popout, and only when
both `NAMED_OPENINGS` and `POPOUT_KEYS` were selected. Anywhere else a
nonzero value is malformed. What it does is under
[how a lease starts](#how-a-lease-starts).

## Named openings

This section applies only when `NAMED_OPENINGS` was selected.

### The list

The component sends `NamedOpenings`, a candidate record of 416 bytes: a count
from 0 to 8 and eight places of 48 bytes. A place holds a number that the
component chooses and a name. Places from the count on are all zero.

A record is malformed, and ends the connection as any malformed record does,
when the count is above 8, a number is zero, a name is empty, longer than 32
bytes or outside ASCII letters, digits, `-` and `_`, two entries share a name
or a number, or a place past the count is not zero.

Each accepted record replaces the whole list. A count of 0 withdraws every
name. A component may send one at any time after selection, also before its
bar is presented. Session sends no reply beyond the ordinary receipt. A new
connection starts with no list, and its first list is taken at once.

**A number means one name for the whole connection.** Session keeps the
highest number that the connection has ever sent. Each record is compared
with the well-formed record before it, whether or not that one took effect.
The order of entries inside a record does not matter. An
entry whose name and number were both in that record survives and keeps its
number. Every other entry is new, and its number must be higher than every
number sent before. A name that was dropped and returns is new and needs a
fresh number. A record that breaks this is malformed. Numbers need not be
consecutive.

A record that waited and was replaced still counts: the numbers it
introduced are spent. An `Action` that arrives after the component changed
its list therefore never names another opening. Its number is either still
the component's own entry, or one it has dropped, which it acknowledges
with disposition 2.

**How often.** Session takes a new list at most once in
`opening_list_interval_ms`. A record that arrives sooner waits, and a newer
one replaces the one waiting. Two lists are equal when they hold the same set of pairs of name and
number, whatever the order and the transaction. A record equal to the list in force
changes nothing, gives the list no new version and discards a record that is
waiting. Each list that takes effect and differs has a new version, which is what the
[admin files](sophia-admin-files-v2.md) check a caller's request against.

### The request

Session asks with an `Action` of kind 5, Opening. It is event 37 and is
acknowledged with `ActionAck`, as an activation is.

- It names the bar's live presentation: output, candidate generation,
  presentation epoch, interaction generation and the bar's allocation, all
  real and nonzero. A bar with nothing presented is not asked.
- `target_id` and `target_generation` are 0. `action_id` is the entry's
  number. This is the one case where `action_id` is nonzero with no target,
  and `ActionAck` echoes it so.
- `reason` is 0.

It takes one place among `max_pending_actions` and has the deadline
`action_ack_timeout_ms`. At most one Opening is pending for a component.
While one is pending, or while no place or queue credit is free, a further
request is refused as overloaded and nothing queues.

The component acknowledges with disposition 1 when it takes the request and
2 when it does not, for instance because its list no longer holds the
number. It then does what it would do for a click: it asks for its popout,
or closes the one that is open. Session opens nothing, chooses no placement
and passes no text. A client receives the same record whether a key or a
caller asked.

Session cancels an Opening that is not yet acknowledged when its deadline
passes, when the session locks and when the bar's allocation ends. It sends
`Action` of kind 3 with the same `event_id`, target 0 0 and the same
`action_id`, and that record needs no acknowledgement. Its queue credit is
reserved when the Opening is sent. An acknowledgement that arrives after the
cancel does nothing. A repaint of the bar alone does not cancel an Opening,
since it names no target.

With `TARGET_POINTER`, an Opening neither needs nor changes hover.

### What a request does to other transients

| State | Result |
| --- | --- |
| Nothing open, or this component's own popout open | The request is sent. |
| Another component's popout open | That popout is withdrawn, then the request is sent. |
| Launcher open | Not sent. The launcher stays. |
| Locked | Not sent. Nothing is kept for the unlock. |
| Component not connected, bar not presented, or name not in the list in force | Not sent. |

After the acknowledgement the component's popout request is judged by the
ordinary rule. Session reserves nothing for it.

A key bound to `component:ID/NAME` in the profile and a caller on the
[admin files](sophia-admin-files-v2.md) are the two sources of a request.
That document has the order of checks and the outcomes a caller reads. A key
whose name is not advertised does nothing, and Session logs it.

## Keys in a popout

This section applies only when `POPOUT_KEYS` was selected. It carries out
[207bij6b](notes/decisions/207bij6b-let-a-popout-hold-the-keys-while-the-user-types-in-it.md),
which has the reasons. At most one lease exists on the desktop, and the
launcher's counts as that one and comes first.

### A target that takes keys

Bit 6 of the word at offset 44 of a target row is `TAKES_KEYS`, whether or
not `TARGET_POINTER` was selected. A commit is malformed when the flag is set
on a target of the bar or of an overlay, on a drag target, or when
`keys_granted` in Limits is 0. Limits does not change, so a revocation never
makes a commit malformed, whether it was sent before or after: the flag is
then accepted and does nothing, a click on that target gives only its
ordinary `Action`, and no new lease starts on that connection. It combines freely with the
other pointer flags.

### How a lease starts

Only the user starts one, in one of two ways.

**A click.** The user activates a key-taking target in the presented popout.
Session sends the `Action` of kind 1 as usual and then `KeyLeaseBegin` with
that target's id and generation. The lease does not wait for the `ActionAck`.

**A key-requested opening.** This needs `NAMED_OPENINGS` as well. When a key
causes an Opening, Session notes at the send that it may lead to a lease.
That note is cleared, and never restored, by anything that would drop an
association below, also before the acknowledgement: a release or any other
popout request by the component, a focus change, a key capture, a newer
Opening. The Opening itself stays valid. A consumed acknowledgement inside
its deadline turns a note that still stands into the one private
association. Disposition 2 creates none. A
component that answers an Opening sets `opening_event_id` in the
[request](#the-allocation-request) that acquires its popout to the
`event_id` of that `Action`.

There is one window. It opens when the Opening is acknowledged as consumed
and lasts `opening_claim_ms` on the monotonic clock. The request, its grant
and the first picture of the popout must all fall inside it. Nothing renews
it: not the grant, not a retry and not a repaint. An acknowledgement that
comes after the Opening was cancelled creates no association.

Session accepts the claim once, when the id is that of the association it
holds and the request comes from the same component and connection. The
first presented picture of that allocation decides. If it comes inside the
window, has a key-taking target and no key capture is active at that
moment, the lease starts and Session sends
`KeyLeaseBegin` with target 0 0. If it has none, or a capture is active, the claim is gone and a
later picture starts nothing. Keys typed before the lease go to the
application, and no key is captured later on the strength of a claim.

Session drops the association, used or not, at the first of these:

- the window ends;
- the component makes any other popout request, a release included. A bar
  that closes one popout to answer with another opens it normally, and the
  user clicks to type;
- the claiming request is refused or its admission fails;
- there is no room for `KeyLeaseBegin` when the first picture is presented;
- a newer Opening is sent to the component, whichever source asked;
- the focused window changes, or the launcher, the switcher, the reference
  sheet or a WM capture takes the keys;
- the session locks, the grant is revoked, the popout closes or the
  component is lost.

A claim that fails is not an error. The popout is judged as any other and
gets no lease until a click. That covers a stale id, a used one, a caller's
request, a late one, and a component whose `keys_granted` is 0.

A lease that starts with no click tells the component that a key asked. The
`Action` itself stays blind to its source, and no record has a field for
it. This inference cannot be avoided once the component holds the key grant.

### What the component receives

`KeyLeaseBegin` names the lease, a nonzero number that rises within the
connection, and the popout's allocation and presentation. Every later record
of the lease carries that number. A repaint does not change it.

`KeyLeaseInput` carries a sequence, a kind and at most 256 bytes of text in
the launcher's text layout. Sequences count from 1 within the connection,
across leases, and never wrap.

| Kind | Meaning | Repeats |
| --- | --- | --- |
| 1 | Text | yes |
| 2 to 7 | Left, Right, Home, End, Backspace, Delete | yes |
| 8 to 11 | Previous, Next, PagePrevious, PageNext | yes |
| 12, 13 | Not sent at this revision | |
| 14 to 16 | DeleteToStart, DeleteToEnd, DeleteWord | yes |
| 17 | Accept | no |
| 18, 19 | FieldNext, FieldPrevious | no |

The numbers 1 to 17 are the launcher's. Text is nonempty for kind 1 and
empty for every other. No record carries a keycode, a keysym or a modifier.
The decision's table says which keys give which kind.

`repeat` is 1 on a record that a held key produced after its first. At most
one such record is unacknowledged. Session makes the next only after that
acknowledgement, and repeats that fell due meanwhile are skipped.

`KeyLeaseAck` names a lease and a sequence and settles every input up to it.
A sequence at or below the highest acknowledged does nothing, and neither
does an acknowledgement for a lease that has ended or one that arrives
while no lease is held. While a lease is held, one above the highest sent,
or one that names another lease that never existed, ends the lease with
reason 11. It does not end the connection. When a lease ends, every input
up to its `last_sequence` counts as acknowledged, so the next lease starts
clean.

The three events take their `event_id` from the counter that `Action` and
the pointer records use.

`KeyLeaseEnd` carries the reason and the highest sequence sent. Nothing of
that lease follows it, and inputs still unacknowledged need no
acknowledgement.

### Room

Input records are counted apart from `max_pending_actions`. At most 32 are
unacknowledged. A lease starts only if Session can reserve two queue
credits, for `KeyLeaseBegin` and for the `KeyLeaseEnd` that will follow.
Without them the click is delivered as an `Action` and no lease starts. Each
input takes one credit, so a lease holds at most 34.

A `KeyLeaseInput` is 352 bytes with its header, more than one control
credit covers today, so an input is charged for its full size. Inputs never
use the room that the end record, a click or a dismissal needs: Session
keeps that capacity apart. When 32 inputs are unacknowledged or there is no
room for an input, a repeat that falls due is dropped. A real key that
would have been delivered is consumed, the lease ends with reason 10 and
Session withdraws the popout.

The deadline for an input is `action_ack_timeout_ms` from its issue. A
repaint does not renew it.

### Shortcuts and Escape

A key goes through the protected chords and the profile's bindings first, as
with no lease. Only a key that this path has finished with and not claimed
reaches the lease, and nothing is replayed.

While a lease is held, a fresh press of bare Escape closes the popout, with
one exception: a sequence that is already pending takes the Escape to abort
itself, and the popout stays. An undecided hold is aborted without firing
its binding, and the popout closes all the same. The close needs no
ordinary chord credit. Without a lease Escape is routed
as today. The lease ends at once: Session sends `KeyLeaseEnd` with reason 2,
then the `PointerHover` that ends hover in the popout where one is owed,
then the dismissal, the `Action` of kind 2 that an outside press gives, when
there is room for it. Without room Session withdraws the popout at the usual
deadline, as for an outside press today. Nothing here extends a deadline. No input record carries Escape.

### How a lease ends

| Reason | Cause | The popout |
| --- | --- | --- |
| 1 | The popout was withdrawn or replaced, or its owner ended | gone |
| 2 | Escape or a press outside | dismissed |
| 3 | The launcher or another Session opening | withdrawn |
| 4 | The session locked. Sent before the cover | as a lock leaves it |
| 5 | The switcher, the reference sheet or a WM capture took the keys | stays |
| 6 | The focused window changed | stays |
| 7 | A presented picture has no key-taking target | stays |
| 8 | The grant was revoked | stays |
| 9 | An input passed its deadline | withdrawn by Session |
| 10 | A real key arrived with 32 inputs unacknowledged or with no credit free | withdrawn by Session |
| 11 | A fault in the acknowledgements | stays |

The lease ends when Session decides, not when the popout is gone. After
reasons 2 to 8 and 11 the next fresh key is routed as usual at once. After 9
and 10, ordinary typing reaches no application until the withdrawal is
complete and every key other than a modifier is released. Shortcuts, the
switcher, the sheet and the lock are never held back.

Engine finishes each key that was pressed during a lease. The application
receives neither its repeats nor its release. Session clears text it still
holds at each acknowledgement and when the lease ends, and never logs it.

### What a component can learn

The text and the named kinds typed while it holds a lease, and, by
inference, that a key asked for an opening when a lease starts with no click. It learns no key that a
shortcut claimed, no modifier, no key typed before or after, and nothing of
the focused window.

### Not in this revision

An input method, raw keys, selection, copy and paste, a secret-entry mode, a
lease for the bar, a dock, an edge provider or an overlay, and openings for
any role but the bar.
