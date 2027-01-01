# Shell revision 22

**Draft with a private Linux x86-64 trial.** The opt-in Session build
and both SDKs implement the two selections below. The ordinary build
keeps its earlier negotiation. See the
[trial results](notes/investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md#two-source-bar-trial-on-2027-01-01)
for the exact client and host revisions and the cases still open.

The [allocation ledger](../protocol/sophia-shell-allocations.md) owns its
numbers. It reserves revision 22, bit 34 and object kind 9 for this draft.
The other [identifiers and layouts](#proposed-identifiers) remain proposed.

Revision 22 is [revision 21](sophia-shell-r21.md) with one required
extension, `MULTI_OUTPUT_BAR`. It lets one bar connection hold a bar on
every eligible logical output. It carries out
[xy78yqjg](notes/decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md),
which has the reasons. It serves the bar and no other role. The launcher
keeps its own profile and records. Every earlier selection keeps its records
and rules, and no revision 22 record is valid at an earlier revision.

The exact values are in
[`sophia-shell-r22.kdl`](../protocol/sophia-shell-r22.kdl).

## Selection

| Extension | Bit | Mask | Required |
| --- | --- | --- | --- |
| `TARGET_POINTER` | 30 | `0x40000000` | optional, as at revision 21 |
| `CONTENT_OVERLAY` | 31 | `0x80000000` | optional, as at revision 21 |
| `NAMED_OPENINGS` | 32 | `0x100000000` | optional, as at revision 21 |
| `POPOUT_KEYS` | 33 | `0x200000000` | optional, as at revision 21 |
| `MULTI_OUTPUT_BAR` | 34 | `0x400000000` | always |

Let E be any set of bits 30 to 33, including the empty set, sixteen in all.
The client offers minimum and maximum revision 22 and requires exactly
`0x430040781 | E`. Session answers with revision 22 and exactly
`0x430040783 | E`. With all four, the client requires `0x7f0040781` and is
welcomed with `0x7f0040783`. The mask is the existing unsigned 64-bit field.

Bit 34 is required at revision 22 even when one output is attached, and it
is valid at no other revision. A requested extension is mandatory, an offer
that the host cannot serve in full ends the attach, neither side falls back
on the same connection, and a selected bit permits nothing. Bit 34 promises
no particular number of bars.

The Linux trial (`experimental-output-host`) serves two selections. It accepts the
required multi-output mask alone or with `TARGET_POINTER`. It refuses
every selection containing an unsupported bit. Inherited fields for
absent extensions keep their prescribed zero values. A client tests the
actual welcome and limits before it commits a picture.

## The launch selection

Session decides the launch shape of the bar from its trusted desktop
profile, before it plans the launch and before the component runs. There
are two shapes.

- **One output.** The entry as it exists today. Session reserves one source
  and accepts exactly the bar mask of its build at that build's revision.
- **Several outputs.** The entry carries the explicit selection
  (*proposed* syntax: a child node `outputs "each"` in the bar's
  `shell-component`). Session reserves the set of sources described under
  [sources](#sources-and-bytes) and accepts exactly revision 22 with the
  masks above.

The first Linux host accepts at most one of `output "NAME"` and
`outputs "each"` on a bar. Both together are a profile error. It has no
setting for a source count or for skipping individual connectors.

Nothing else decides the shape: not the name or path of the executable, not
configuration the component owns, not the number of outputs attached, and
not the first offer. One output attached under the second shape is still
the second shape, with the whole set reserved.

A client's offer either matches the shape of its launch or is refused.

| Launch shape | Offer | Result |
| --- | --- | --- |
| One output | the build's bar mask at its revision | attached as today |
| One output | revision 22 | attach ends |
| Several outputs | revision 22, `0x430040781 \| E` | attached |
| Several outputs | any earlier revision or mask | attach ends |

After either refusal Session does not answer with the other shape, does not
change the reservation of the running attempt and does not launch the
component again in the other shape. The refusal is the ordinary end of an
attach: the connection closes and the component's exit is collected.

**Release of the attempt.** The sources were handed to the process before it
ran, and it may hold aliases to them. Session therefore releases the
attempt's sources, destinations and bytes only when the launch's custody
shows that the process is gone and every loan and copy of the attempt has
settled. Until then they stay charged to that launch and are bound to
nothing else. A later attempt is a fresh launch with a fresh reservation
under the shape the profile names at that moment. The ordinary retry
interval applies.

A change of the selection in the profile takes effect at the next launch of
the component. It does not end a running one.

Before launching a bar on several outputs, Session must reserve the whole
chosen set of sources and destinations. If any reservation fails, Session
refuses the launch before exec and releases each partial reservation once.
No process received a source.

## Sources and bytes

In the Linux trial, `Limits` allows 2 MiB per picture, 4 MiB for staging,
12 MiB for resident images and 12 MiB for retiring images. The picture
must fit its byte limit as well as the granted dimensions. The size of a
mapped source stays independent of the picture limit.

The wire allows one to three sources, each 4 MiB. Session chooses the
funded count before launch. A client reads the count from `Limits`. It
cannot change the count, even if the display configuration changes.

The Linux trial reserves two sources. Each has a separate copy
helper and two pairs of destinations, one pair for the bar and one pair
for its popout. At most one popout exists across the connection. Reserving
two pairs lets the helpers work independently without passing destination
descriptors between helpers. If this host cannot fund the selected launch,
it releases its reservations and refuses the attempt. Once both sources
are bound, an additional eligible output has no bar and reports reason 2.

The account rounds each extent up to 4096 bytes and adds 4096 bytes. An
extent of 4 MiB costs 4,198,400 bytes. The account has 67,108,864 bytes.

| First Linux host | Extents | Bytes |
| --- | --- | --- |
| One source, two bar destinations, two popout destinations | 5 | 20,992,000 |
| Both sources with their destinations | 10 | 41,984,000 |
| Both plus the launcher's three extents | 13 | 54,579,200 |
| Remaining after the launcher | | 12,529,664 |

A replacement cannot start while the previous attempt still holds both
sets. If Session cannot confirm custody of an exposed source, the source
stays charged until Session ends. With the launcher present and the other
charges settled, one such loss of two sources leaves 46,116,864 bytes,
enough for a fresh pair of sets. A second loss leaves 37,720,064 bytes,
so Session must refuse the next attempt.

A third independent set of five extents would exceed this account. The
wire ceiling allows a host with other resources to fund three. A host
that can safely rebind a shared pair of popout destinations after every
reader finishes can fund three sources with eleven extents. With the
launcher that costs 58,777,600 bytes. Two more 1 MiB overlay destinations
would bring that total to 60,882,944 bytes. This is a sizing example.
The first host refuses the overlay extension.

The whole set is charged to the launch from before exec until the release
described above. An output that is absent costs the same as one that is
present. Nothing is added to a running component: no descriptor arrives
later, over 9P or on request.

The component receives its sources as inherited descriptors, in a fixed
order, numbered 1 to `max_bar_sources` (*proposed*: the environment
variable `SOPHIA_PIXEL_SOURCE_FDS`, a comma-separated list in that order,
in place of `SOPHIA_PIXEL_SOURCE_FD`). Each source has the checks the single
source has today: exact extent, and the grow, shrink and seal seals.

**The popout.** One popout may be open on the connection. The next
popout must wait for the last release of its predecessor, even when
its new parent has a separate pair of destinations. Its picture is
painted into the source of its parent bar, as the paired profile does
today, so a popout needs no source of its own. Its pair of destinations is
bound to the binding of its parent for as long as the popout lives. The
pair is bound again only after every copy into it has settled, every reader
of it has finished and each of its pictures has had its `ResourceReleased`.

**The overlay.** With `CONTENT_OVERLAY` the connection has one overlay, as
revision 20 says, and it may be shown together with the popout. Its parent
is one bar. Its picture is painted into the source of the binding it is
presented on, that of its parent. Its two destinations of
`max_overlay_bytes` are reserved before launch, only when the profile
grants the overlay, and are bound and bound again by the rule for the
popout's pair. The popout and the overlay may have different parents and so
be on different bindings.

**One loan for each source.** A source carries at most one outstanding
loan. Loans on different sources are independent: a waiting, cancelled or
refused loan on one does not delay an offer on another. A bar, a popout
and an overlay on the same binding share its source and so take turns, as
they do today. Offer numbers stay one increasing series for the connection, and
resource identities stay bound to one target for good.

The journal and peer are shared. A stalled journal, a lost peer or
uncertain custody ends every bar on that connection. A refused picture
on one source leaves the others running.

## Limits

The revision 22 `limits` file has a 32-byte envelope and a 328-byte
body, 360 bytes in all. The first 312 body bytes inherit the revision
21 layout. Revision 22 requires exactly one panel per output in the
prefix limit (`max_panels_per_output`, body offset 120). Zero is invalid.
The envelope's `connection_epoch` must equal `grant_connection_epoch`
at body offset 0. The last 16 body bytes describe the source limits.

| Field | Offset | Value |
| --- | --- | --- |
| `max_bar_sources` | 312 | 1 to 3. The most bars this launch can show |
| reserved | 314 | 0 |
| `bar_source_bytes` | 316 | 4194304 |
| reserved | 320 | 0 |

Neither source limit changes during a connection.
A client refuses an object that breaks a rule above and closes the
connection.

## Outputs and bindings

`Outputs` is unchanged. It lists every logical output, up to 16, in an
order that carries no meaning. A group of mirrored heads is one row. The
client names an output only by `output_id` and `output_generation` and is
told neither a connector name nor a position.

A **binding** joins one source to one output. Session makes bindings; the
component does not ask for one. By default Session binds every eligible
logical output, in an order of its own choosing, until no source is free.
A host with additional policy may exclude an output with reason 3. The
first Linux host has no such policy.

Each binding has a **binding generation**. On a connection the first is 1
and each later one is the last plus one, with no gap, so that one
high-water mark tells a generation Session never issued from one it has
retired. A generation is issued when its row is first published as Bound
and at no other time: a grant that is rolled back before publication uses
none. The number never wraps. When the next would pass the largest u64,
Session issues no more on that connection, and an output that would have
been bound is None with reason 5 (*proposed*). It replaces
`facts_generation` wherever a record compares the state of one output:

| Record | Field | Carries at revision 22 |
| --- | --- | --- |
| `Candidate` | `facts_generation`, offset 48 | the binding generation of its output |
| `StreamKey` | `facts_generation`, offset 48 | the same |
| `FrameOutcome` | `facts_generation`, offset 100 | the same |
| `SP1O` | `topology` | the same |
| `AllocationRequest` | `binding_generation`, offset 136, *proposed* | the same |
| `AllocationResult` | `binding_generation`, offset 168, *proposed* | the same |

The `Candidate` offset is for a standalone body. In a bar's
`FrameCommit` the scene begins at body offset 16. The binding generation
is at offset 40 in the scene and 56 in the body. Body offset 48 holds
`output_generation`.

The field keeps its offset and width in the first four, so their layouts
do not change. `Outputs.facts_generation` remains the generation of the
list. At revision 22 a new value of it invalidates nothing by itself: a
record is stale only against its binding. A row of `Outputs` holds an
identity, a size and a scale and no position, and Session publishes the
list only when a row differs
(`crates/sophia-session/src/live_session/metadata_shell/content.rs:753-755,907-937`),
so a move alone does not give it a new value.

An allocation belongs to one binding for its whole life. A successful
change (operation 2) keeps the allocation id and raises its generation by
one. If the generation cannot rise, Session refuses the change with
status 2, reason 2 (Budget) and keeps the allocation.

Session never reuses allocation ids on a connection. It issues them from
one counter that only rises
(`crates/sophia-session/src/live_session/metadata_shell/content.rs:877-882`),
and the runtime accepts a new one only above the last
(`crates/sophia-runtime/src/shell_content/allocations.rs:625-630`). A record that names an
allocation therefore names its output and its binding. That is how
`Action`, the pointer records of revision 20 and the key lease records of
revision 21 are scoped, with their layouts unchanged.

### The bindings object

`OutputBindings` is shell object kind 9. At revision 22 the
`object_kind` field of `ObjectPublished` can name 9 for a bar with
`MULTI_OUTPUT_BAR`. This extends the value set at offset 0 only.
Other roles and earlier revisions refuse that value.

After negotiation the bar sees a read-only root file
`output-bindings` exactly when it selected revision 22 with
`MULTI_OUTPUT_BAR`. Other connections cannot list or walk it. It follows
the [snapshot rules](sophia-shell-files.md) for `outputs`. Opening pins
the current bytes. A second open on that attach returns `EBUSY` until
the first pin is released. Each publication gets a fresh qid. A pinned
fid continues to read its own version.

The 1,024-byte cap adds 2,048 bytes to the bar's snapshot bound for the
current object and one older pin. For this revision size the journal
from the largest framed event in the selected profile. Round the space
for 256 events up to a power of two. Within that space reserve 64 slots
of the same size for terminal responses.

| Selection | Largest event including the header | Journal bytes | Reserved bytes |
| --- | --- | ---: | ---: |
| Without `POPOUT_KEYS` (both first-host selections) | `AllocationResult`, 208 bytes | 65,536 | 13,312 |
| With `POPOUT_KEYS` | `KeyLeaseInput`, 352 bytes | 131,072 | 22,528 |

Session publishes `OutputBindings` after every `Outputs` and whenever
a binding changes. Include one row for each output in `Outputs` and
one for each binding still Retiring after its output left `Outputs`.
Rows may appear in any order. Refuse an object with more than 19 rows
in total or more than 16 rows outside the Retiring state. Each
`output_id`, nonzero source number and nonzero `binding_generation`
must be unique across the rows. Rows in state None can repeat the
zero source and generation.

The bindings can change while `Outputs` does not, so the object has a
count of its own. `bindings_revision` (*proposed*) is 1 in the first
`OutputBindings` of a connection and one more in each later one.
`facts_generation` is that of the `Outputs` it was built from, and its
`ObjectPublished` announcement carries the same value. Session publishes
`Outputs` first and the `OutputBindings` built from it second, as the
[shell contract](sophia-shell-files.md#native-launcher-lifecycle-and-clocks-normative) orders the image formats
and `Outputs`, and never announces an `OutputBindings` for facts it has
not announced.

`bindings_revision` does not wrap. When the next value would pass the
largest one, Session ends the connection (*proposed*), as the shell contract
does when a connection runs out of indicator set numbers ("Exhaustion ends
the connection"). It publishes no further `OutputBindings` first, and the
bindings are settled as for any connection that ends.

Neither object is a journal record. Each is announced by one
`ObjectPublished` event, which is an ordinary record, and the shell contract
checks an announcement's journal room before a qid is spent. For the pair,
Session checks before it spends either qid that both announcements fit:
two more records within the 192 ordinary places, and their bytes within the
ordinary byte limit. The two objects and the two announcements then commit
together, `Outputs` first. With room for one only, it publishes neither and
tries again on a later pass, so a client never reads an `Outputs` whose
bindings cannot follow. The journal progress timeout covers the owed pair.
When only a binding changes under the same facts, Session waits for
room for one announcement. The journal holds the announcement. The
file contains a 32-byte envelope, a 48-byte body prefix and 40 bytes
per row. With 19 rows the body is 808 bytes and the file is 840 bytes,
within the 1,024-byte limit. With zero rows the file still contains 80 bytes.

A kind 9 announcement can repeat the previous `ObjectPublished.generation`.
The client must still refresh the file. It uses the new qid and
`bindings_revision` to distinguish publications under the same facts.

A client uses the `OutputBindings` with the highest revision and the
`Outputs` of the same `facts_generation`. An `OutputBindings` that names
newer facts than the client has read means the `Outputs` announcement is
already earlier in the journal. An `Outputs` newer than the bindings means
the matching `OutputBindings` follows. Until the two agree the client
sends no new request for a bar; work on bindings it already holds goes on.
As with `Outputs` alone, this lessens stale work and does not end the race:
a record built on an older pair is judged by the order below.

An output that returns while its earlier binding is still Retiring keeps
that one row. The row stays Retiring, with the output generation, binding
generation and source of the binding that is being retired, until the
retirement is complete. Only then does it show the generation that
`Outputs` now gives the output, and become Bound or None. The output waits
for that even when another source is free.

| State | Meaning | `binding_generation`, `source` |
| --- | --- | --- |
| 1 Bound | a bar may be allocated here | nonzero, 1 to `max_bar_sources` |
| 2 Retiring | lost or changed; work is being settled | the retiring values |
| 3 None | no bar here | 0, 0 |

For state 3 the row gives the reason (*proposed* codes):

| Reason | Cause |
| --- | --- |
| 1 | The output's scale is one that placement refuses |
| 2 | Every source is bound |
| 3 | The profile leaves this output out |
| 4 | A source will be free once the binding of a lost output has settled |
| 5 | The connection has no binding generation left |

An output in state 3 has no bar and reserves no space. Its row is the
readable reason; the component need not make a request to learn it. An
output never loses its bar or its work area so that another may have one:
Session does not rebind a source that is in use.

When a source becomes free and an eligible output is waiting with reason 2
or 4, Session binds it and publishes the row as Bound with a new generation.

### Allocation

At revision 22 `AllocationRequest` is 144 bytes and `AllocationResult` is
176. The added field of each is `binding_generation`.

A request for a bar names an output in state 1 and its binding generation.
A request for a popout or an overlay names its parent bar as today and that
bar's binding generation. Session judges the binding in this order and
stops at the first line that applies. The same order is used wherever this
contract judges a record against a binding.

| Order | The request names | Result |
| --- | --- | --- |
| 1 | zero or a generation above the last issued on this connection | malformed, with the response below |
| 2 | a generation that is not Bound now: Retiring or retired | status 2, reason 1 (Stale) |
| 3 | a Bound generation, with an output that is not in `Outputs` | status 2, reason 7 (OutputLost) |
| 4 | a Bound generation, with an output whose row is None | status 2, reason 2 (Budget) |
| 5 | a Bound generation, with an output or output generation other than that binding's | status 2, reason 1 (Stale) |
| 6 | a Bound generation and its own output | judged by the ordinary rules |

Lines 3 and 4 look up the output by `output_id` alone. Line 5 compares its
generation. This order applies only to revision 22 bars.

After decoding, check the connection, grant and channel. An offer from an
old connection remains stale. For an `AllocationRequest`, Session next
checks that `allocation_request_id` exceeds the last id it took. Otherwise
it returns status 2, reason 1 (Stale) and keeps the previous id. A rising
id is taken at this point, whatever lines 1 to 6 or the ordinary rules
then decide. A request that fails decoding consumes no id.

Line 1 distinguishes two cases.

- A zero binding generation fails decoding. The submit returns `EINVAL`
  and produces no result event.
- A nonzero generation above the last issued passes decoding. Session
  rejects an `AllocationRequest` with `AllocationResult` status 2,
  reason 3 (Malformed), echoing the request id and generation.
  `FrameStreamOpen`, `FrameStreamClose` and `FrameCommit` receive
  `FrameRefused` reason 3 for the submitted kind. No stream changes
  state and no commit is admitted.

Both refusals keep the connection open. The separate pull write
`SP1O` returns `EINVAL` for either value before any copy.

Line 2 comes before the state of the output. An old generation is Stale
whether its output is absent, is None, is still Retiring, or has returned
and is waiting or Bound again, with the same output generation or another.
A generation stops being Bound for this table when its row is published as
Retiring ([below](#changes-to-the-outputs)), and not before.

A granted result repeats the binding generation. A rejected one carries the
value the request named.

The granted pixel size and scale are those of the output. The thickness in
the profile is logical, so two outputs at different scales give bars of
different pixel heights. The component draws the granted pixels and does
not round for itself.

### Discovery

The Linux trial uses `content_grant_epoch` from `Limits` as the channel.
Check the connection, grant and channel independently on every read.
The trial clients open `pixel-pull-v1` once and request 360 bytes at offset
zero on that fid. Even before the first grant the host answers with a
complete record, 40 bytes with zero rows.

At revision 22 the discovery read on `pixel-pull-v1` returns `SP2D`
(*proposed* record) in place of `SP1D`. Reject a zero connection, grant or
channel in the 32-byte prefix, even if the target count is zero. The count
is followed by one 64-byte row for each live target.
The targets are the bar of each bound output, the popout
if one is granted and, with `CONTENT_OVERLAY`, the overlay if one is
granted. Rows are in no order. A row holds the six values of an `SP1D`
entry and then the binding generation, the source number and the role: 1
bar, 2 popout or 4 overlay. Role 3 never appears. A popout or overlay row
has the binding and source of its parent. The count is at most 5, so the
record is at most 360 bytes: three bars, one popout and one overlay.
Without `CONTENT_OVERLAY` a row of role 4 is malformed and the count is at
most 4. A connection with no bar granted reads a record with count 0.

The component reads it on the existing fid after each grant and after each
change of `OutputBindings`. It matches every row to a grant it holds and
never infers a grant from a read.

An `SP1O` names an allocation, its output and their generations.
Its `topology` is the binding generation. Apply the [allocation](#allocation)
precedence before requesting any copy. First reject zero or a generation
above the last issued on this connection as malformed (`EINVAL`). A Retiring
or retired generation, or a generation that names a different binding for
this allocation and output, gives `ESTALE`. Session copies only from the
source bound to the matching current row.

There is no source field in `SP1O`. A client must paint in the source
identified by discovery. Session can check the offer's identities and
which source it reads. It cannot tell which source the client painted.

### Streams and credit

Each bound output has its own frame stream, opened with a `StreamKey` that
names the bar's allocation and binding generation. A commit on it carries
the scene of that binding alone, at most three surfaces in revision 20's
order: the bar, then the popout when the popout's parent is that bar, then
the overlay when the overlay's parent is that bar. With the popout on one
binding and the overlay on another, each stream carries two surfaces. A
commit still changes at most one picture and retires at most one
predecessor. A surface of another binding makes the commit malformed.

Credits, pacing permits and outcomes belong to the stream and so to the
binding. A refused or cancelled commit on one stream changes nothing on
another.

**Pointer acknowledgement.** `PointerAck` names no allocation and no
binding. Its sequences stay as revision 20 defines them: one series for
each kind on the connection, counted across every output, with one highest
sent and one highest acknowledged. An ack covers every record of its kind
up to its sequence, whichever bars they were sent for. An ack that arrives
after one binding has retired is judged by the same two numbers. It is
valid when it is at or below the highest sent, and it advances the
acknowledged number even when every record it covers was for the retired
binding. An ack above the highest sent is fatal, as before.

## Changes to the outputs

**Added.** `Outputs` and `OutputBindings` are published again. Bars already
shown keep their allocations, pictures, streams, credits and loans. If a
source is free the new output is Bound and the component may ask for a bar
there. No new launch is needed.

**Moved.** A new position changes nothing the component can see. Its
allocations stay. Session applies the bar's reservation and hit testing at
the new position. This covers side-by-side, stacked and offset
arrangements, a gap, and profile positions below zero, which Session
normalises before it publishes anything.

**Reordered.** A new order of the same rows changes nothing.

**Lost, resized or rescaled.** A resize or a rescale changes the output's
row and not its `output_generation`
(`crates/sophia-session/src/live_session/metadata_shell/content.rs:780-790,935`).
What changes is the row and the binding. For that binding alone, in this
order:

1. Session revokes input at once. No fresh input begins on the binding: no
   activation, hover, press, step or key lease. New work that names the
   binding is still judged by the ordinary rules until step 3, so a change
   that is rolled back leaves no client holding a refusal that nothing
   corrects. An Opening pending on the binding, or acknowledged as consumed
   there with no popout yet requested, loses its association now, so an
   ack that arrives later creates none.
2. Session still sends what it owes for input already begun, each once: the
   end of a hover, the cancel of a held press or drag, the cancel of an
   unacknowledged `Action`, and `KeyLeaseEnd` with reason 1 for a lease on
   a popout there. Hover and press on a lost output end with revision 20's
   reason 7. On a resized or rescaled one they end with reason 6, and at
   revision 22 reason 6 for a change to an output applies to the bars of
   that binding only. A press held on another output's bar continues.
3. Session publishes the row as Retiring. This is the point at which the
   retirement is committed. From here Session refuses every
   `AllocationRequest`, `FrameStreamOpen`, `FrameCommit` and `SP1O` that
   names the binding, as the table below says.
4. Session settles everything pending on the binding exactly once. First
   it answers each request admitted and not yet granted, once, with status
   2, reason 1 and that request's `allocation_request_id`. Such a request
   has no allocation, status 4 carries request id 0, and the runtime will
   not end an allocation that a pending request names as its prior or its
   parent (`crates/sophia-runtime/src/shell_content/allocations.rs:417-420`).
   Then come the allocations, children before their parent: the overlay,
   then the popout, then the bar. The runtime refuses to end a bar that has a live child
   (`crates/sophia-runtime/src/shell_content/allocations.rs:416`). For
   each allocation Session sends `AllocationResult` with status 4. The
   reason is 7 (OutputLost) only when the output has left `Outputs`. It is
   8 (AllocationLost) when the output is still there with another size or
   scale, as it is today. Each open candidate and commit gets its outcome,
   and the stream its `FrameStreamClosed`.
5. Session settles each loan on the binding as the pull profile settles
   one for a dismissed popout. A waiting offer is cancelled before `SP1Q`.
   A copy already requested keeps its own deadline, and a copy confirmed
   complete is discarded. Either way Session sends `ResourceStatus` 4 with
   reason 11 and then `SP1R` with reason 11, once. A copy whose completion
   is uncertain is never released: it ends the connection, as it does
   today, and nothing of the launch is used again until the process and
   all its helpers are gone. A deadline, a timeout, a disconnect and a
   presentation never stand for a release.
6. Session retires each accepted picture of the binding itself, without
   waiting for the component, and sends `ResourceReleased` once for each
   after the last reader of its destination has finished. The display read
   and the retirement of a resource stay separate, as the pull profile
   says. The component cannot retire these pictures in a commit, since
   commits on the binding are refused. It need send nothing. A retire
   record that it sends for such a picture is accepted and has no effect.
7. Session retires the binding when steps 4 to 6 are complete for the bar,
   for the popout's pair and for the overlay's pair if either was bound
   there. The row of an output that is gone is removed. An output that is
   still present keeps its source: its row becomes Bound with a new
   generation when it is eligible, and None otherwise. While it stays
   eligible it frees no source, and an output waiting with reason 2 stays
   waiting. When the new scale is one that placement refuses, its row
   becomes None with reason 1 and the source goes to a waiting output.

The source and its destinations are not refunded, lent or bound again
before step 7.

Anything that still names the binding after step 3 is refused as stale:

| Record | Refusal |
| --- | --- |
| `AllocationRequest` | status 2, reason 1, by line 2 of [the order](#allocation) |
| `FrameStreamOpen`, `FrameStreamClose`, `FrameCommit` | `FrameRefused`, reason 1 |
| `SP1O` | `ESTALE` (`crates/sophia-runtime/src/private_transfer/wire.rs:150`) |
| a record with a credit or pacing permit of that binding | refused with reason 1 for that record alone |
| `ActionAck`, `KeyLeaseAck` | no effect |
| `PointerAck` | judged by its sequence, as [above](#streams-and-credit) |

Today a candidate whose pacing permit is not current revokes the whole
component. At revision 22 that rule does not reach a permit of a binding
that is Retiring or retired (*proposed*): the record is refused and the
component keeps its authority, so a race on one output cannot end the bar
on another. A permit that is not current on a Bound binding keeps today's
rule.

A revision 22 bar paces by the credit of its streams and sends no
`FrameDemand`; in the pull profile the demand belongs to the launcher
(`docs/sophia-shell-pull-v1.md:131`). The rule that a stale
`FrameDemandCancel` revokes the component therefore has nothing of a
binding to reach, and this revision leaves it as it is (*proposed*: a
`FrameDemand` from a revision 22 bar is refused as unsupported).

The same holds after the same `output_id` returns, with or without the same
`output_generation`: the returning output gets a fresh binding generation,
and no earlier record can match it.

The other bindings continue through all of this. Their credit stays valid
and their loans are not cancelled.

**Rolled back.** The retirement of a binding is committed when its row is
published as Retiring. When a change to the outputs is rolled back before
that, the binding keeps its generation and stays Bound, fresh input is
admitted again, and no allocation, frame, loan or picture is settled. What
steps 1 and 2 already did is not undone: an end or a cancel that was sent
stands, and an Opening that lost its association does not regain it. After it, the retired generation never returns: the retirement
runs to its end, an output that is present again gets a fresh binding
generation, and the component asks again. Nothing is settled twice.

**Paused.** A rebuild may pause scanout on every output. Bindings, pictures
and streams are kept across the pause and are not started again.

**Locked.** A lock covers every bar and revokes input on each. Bindings
stay. An overlay ends with reason 8 and a revoked permission ends one with
reason 12, as revision 20 says; neither is an output loss and neither uses
reason 7. After the unlock each bar returns with no input replayed.

## A client on the one-output shape

A bar launched under the first shape keeps today's launch and wire, on one
selected output. The launch has one source, one `SP1D` with one or two
entries, `facts_generation` with its present meaning, and the mask of the
build. What changes for it is the projection described below, and nothing
else.

Session selects the bar output once per launch. A preferred connector
(`output "NAME"`) selects the committed logical output containing that
head. An absent name falls back to the committed primary. Matches in
one mirror group count once. Matches in different logical outputs fail
the attempt. A missing committed selection can wait up to five seconds.
A connector arriving later can change the choice only at the next
launch. Neither row order nor pointer focus chooses the output.

The bar sees one row in `Outputs`. Allocation, discovery and input use
that same projection. Other outputs reserve no space for this bar.

An output that is added, changed or lost elsewhere does not change the
client's row, and Session publishes no new `Outputs` to it. Its
`facts_generation` therefore keeps its value. That matters, because a bar
on this shape stops on any new value
(`crates/sophia-runtime/src/shell_transport/files/panel.rs:155`).

When the selected output is lost, the bar ends as it does today and the
next launch selects again. Session does not first publish an `Outputs` with
no rows (*proposed*).

## Named openings and keys

These are rules of revision 22. They add to revision 21 and change none of
its records.

**An Opening is bound when it is sent.** With several bars presented,
Session chooses one presented bar and sends the `Action` of kind 5 with
that bar's output, allocation and presentation. The order is: the
presented bar on the output that holds the focused window; if there is
no focused window or no bar is presented there, the presented bar on the
committed primary output; otherwise the opening is unavailable and no
request is sent, as revision 21 says for a bar that is not presented.
The Opening belongs to that binding
from then on. It is never moved to another output and never sent twice.

**Focus.** A change of the focused window, also to another output, clears
the note that the Opening may lead to a key lease, and ends a lease that is
held, as revision 21 says. The Opening itself stays valid on its binding.

**Loss.** When input is revoked on the binding while the Opening is
pending, Session cancels it with `Action` of kind 3 and drops its
association. An Opening that was acknowledged as consumed, with no popout
request yet, loses its association at the same moment, and an ack that
arrives while the binding is Retiring creates none. Nothing is replayed on
another output.

**The claim.** A popout request inherits the key claim only when its parent
bar is on the binding the Opening was bound to. A request with that
`opening_event_id` on another binding is an ordinary popout request: it is
judged by the ordinary rules, gets no lease, and uses up the claim.

**One popout.** One popout may be open on the connection, whatever the
number of outputs. This is the present refusal at a
wider scope: today the limit is counted for each output. While a popout is
live, a request to acquire another, on any output, is refused with status
2 and reason 2 (Budget). Nothing waits and nothing queues. The component
closes the open popout with its own release and asks again once that
release is settled. The refusal lasts until the pair is free, however the
popout ended: after a dismissal, a lock or the loss of its output the
allocation is gone while the pair may still be draining, and a request in
that time is also refused with Budget. The component knows the pair is
free when it has the last `ResourceReleased` for the popout's pictures. Session closes nothing on the strength of the second
request, so a slow owner delays only itself. `opening_claim_ms` keeps
running throughout and is not extended. The release is another popout
request, so by revision 21 it drops the association: a bar that closes one
popout to answer with another opens it normally, and the user clicks to
type.

**A press on another bar.** While a popout is open, a press on a bar of
another output is a press outside the popout. It dismisses the popout and
is not also delivered as an activation to the bar that was pressed.

Hover, press and drag under `TARGET_POINTER` are scoped to the allocation
they arrive on. A pointer that crosses from one output's bar to another's
ends hover on the first with reason 1 before it begins on the second.

## Not in this revision

A second bar on one output, a surface that spans outputs, a different
component on each output, a popout for each output, more than three
sources, a source added to a running component, a position or connector
name for the client, and any role but the bar.

## Proposed identifiers

The ledger reserves object kind 9. The field offsets, record layouts and
profile syntax below remain proposals pending review.

| Kind | Proposal |
| --- | --- |
| Object | `OutputBindings` in `output-bindings`, kind 9, 48-byte prefix with `bindings_revision` (u64, offset 40) and 40-byte rows, at most 1024 bytes |
| Limits fields | `max_bar_sources` (u16, offset 312), `bar_source_bytes` (u32, offset 316); Limits is 328 bytes |
| Request field | `AllocationRequest.binding_generation` (u64, offset 136); 144 bytes |
| Result field | `AllocationResult.binding_generation` (u64, offset 168); 176 bytes |
| Pull record | `SP2D`, 40 bytes and 64 for each row, roles 1, 2 and 4, at most 5 rows (360 bytes) |
| Row states | 1 Bound, 2 Retiring, 3 None |
| Row reasons | 1 scale, 2 no source, 3 left out by the profile, 4 source settling, 5 no generation left |
| Generations | binding generations start at 1, rise by one with no gap, and never wrap |
| Numbers | 1 to 3 sources of 4194304 bytes on the wire. The first host reserves two paired sources and the launcher for 54,579,200 bytes. |
| Order | the six-line order that judges a record against a binding |
| Exception | a pacing permit of a Retiring or retired binding is refused without revoking the component |
| Projection | one `Outputs` row for a client on the one-output shape, and no zero-row `Outputs` at its end |
| Launch | `SOPHIA_PIXEL_SOURCE_FDS`, the list of inherited sources in order |
| Profile | Either `outputs "each"` or `output "NAME"` in the bar's entry |

Existing reason codes are used with their present meanings: 1 Stale, 2
Budget, 3 Malformed, 7 OutputLost, 8 AllocationLost, 11 for a cancelled loan and 12
Revoked.
