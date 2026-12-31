# Shell revision 22

**Draft. No host offers this revision and no SDK implements it.**
The [allocation ledger](../protocol/sophia-shell-allocations.md) owns its
numbers. It has reserved revision 22 and bit 34. Every other number, name
and size that this draft introduces is a proposal, marked *proposed*, and
is collected under [proposed identifiers](#proposed-identifiers). None is
allocated.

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

A launch under the second shape that cannot reserve its first source is
refused whole. Nothing is launched, and whatever it had reserved is
released at once, since no process received it.

## Sources and bytes

Every number in this section is *proposed*.

Before the component runs, the trusted launcher reserves for it:

- `max_bar_sources` producer sources of `bar_source_bytes` each. Proposed:
  `bar_source_bytes` is 4194304, as the single source is today, and
  `max_bar_sources` is 3 unless the profile names a lower number from 1
  to 3;
- two Session destinations of the same size for each source, for that
  source's bar;
- one further pair of destinations for the connection's one popout;
- one helper and the bounded outstanding work, as today.

That is `3 * max_bar_sources + 2` extents of 4 MiB: 11 extents, 44 MiB, with
three sources. A bar with a popout takes five today and the launcher three.
With the launcher's 12 MiB a full reservation is 56 MiB of the shared
64 MiB account, before the per-extent overhead that the account also
charges. Four sources would be 68 MiB and do not fit, which is why the
bound is 3. The source count is charged against the component's existing
allowance of 16 sources.

The whole set is charged to the launch from before exec until the release
described above. An output that is absent costs the same as one that is
present. Nothing is added to a running component: no descriptor arrives
later, over 9P or on request.

The component receives its sources as inherited descriptors, in a fixed
order, numbered 1 to `max_bar_sources` (*proposed*: the environment
variable `SOPHIA_PIXEL_SOURCE_FDS`, a comma-separated list in that order,
in place of `SOPHIA_PIXEL_SOURCE_FD`). Each source has the checks the single
source has today: exact extent, and the grow, shrink and seal seals.

**The popout.** One popout may be open on the connection. Its picture is
painted into the source of its parent bar, as the paired profile does
today, so a popout needs no source of its own. Its pair of destinations is
bound to the binding of its parent for as long as the popout lives and is
bound again only after every copy into it has settled. With
`CONTENT_OVERLAY`, the one overlay of the connection is treated the same
way and is funded as revision 20 says.

**One loan for each source.** A source carries at most one outstanding
loan. Loans on different sources are independent: a waiting, cancelled or
refused loan on one does not delay an offer on another. A bar and a popout
on the same output share that output's source and so alternate, as they do
today. Offer numbers stay one increasing series for the connection, and
resource identities stay bound to one target for good.

What stays shared is the connection. One journal, one helper and one peer
serve every bar. A stalled journal, a lost peer or a failure of custody
ends every bar on the connection.

## Limits

At revision 22 the `limits` object is 328 bytes. Its first 312 bytes are
revision 21's, with the same rules. The last 16 are *proposed*:

| Field | Offset | Value |
| --- | --- | --- |
| `max_bar_sources` | 312 | 1 to 3. The most bars this launch can show |
| reserved | 314 | 0 |
| `bar_source_bytes` | 316 | 4194304 |
| reserved | 320 | 0 |

Neither value changes during a connection. `max_panels_per_output` stays 1.
A client refuses an object that breaks a rule above and closes the
connection.

## Outputs and bindings

`Outputs` is unchanged. It lists every logical output, up to 16, in an
order that carries no meaning. A group of mirrored heads is one row. The
client names an output only by `output_id` and `output_generation` and is
told neither a connector name nor a position.

A **binding** joins one source to one output. Session makes bindings; the
component does not ask for one. By default Session binds every eligible
logical output, in an order of its own choosing, until no source is free. The profile may leave an output out
(*proposed* syntax: `skip-output "NAME"` in the entry).

Each binding has a **binding generation**: a nonzero number that rises
within the connection and is never used twice. It replaces
`facts_generation` wherever a record compares the state of one output:

| Record | Field | Carries at revision 22 |
| --- | --- | --- |
| `Candidate` | `facts_generation`, offset 48 | the binding generation of its output |
| `StreamKey` | `facts_generation`, offset 48 | the same |
| `FrameOutcome` | `facts_generation`, offset 100 | the same |
| `SP1O` | `topology` | the same |
| `AllocationRequest` | `binding_generation`, offset 136, *proposed* | the same |
| `AllocationResult` | `binding_generation`, offset 168, *proposed* | the same |

The field keeps its offset and width in the first four, so their layouts
do not change. `Outputs.facts_generation` remains the generation of the
list. At revision 22 a new value of it invalidates nothing by itself: a
record is stale only against its binding.

An allocation belongs to one binding for its whole life, and allocation
identities are not reused on a connection. A record that names an
allocation therefore names its output and its binding. That is how
`Action`, the pointer records of revision 20 and the key lease records of
revision 21 are scoped, with their layouts unchanged.

### The bindings object

Session publishes `OutputBindings` (*proposed* object) after every
`Outputs` and whenever a binding changes. It has one row for each row of
`Outputs`, and one for each binding that is still Retiring after its output
left `Outputs`, in any order: at most 19 rows.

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
| 4 | A source will be free once its earlier use has settled |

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
A request for a popout names its parent bar as today and that bar's binding
generation. Session answers:

| Request | Result |
| --- | --- |
| the output is Bound and the generation matches | judged by the ordinary rules |
| the output is in state 3, whatever generation is named | status 2, reason 2 (Budget) |
| the output is Retiring, or Bound with another generation | status 2, reason 1 (Stale) |
| the output is not in `Outputs` | status 2, reason 7 (OutputLost) |
| `binding_generation` is 0 | malformed |

A granted result repeats the binding generation. A rejected one carries the
value the request named.

The granted pixel size and scale are those of the output. The thickness in
the profile is logical, so two outputs at different scales give bars of
different pixel heights. The component draws the granted pixels and does
not round for itself.

### Discovery

At revision 22 the discovery read on `pixel-pull-v1` returns `SP2D`
(*proposed* record) in place of `SP1D`: a count and one row of 64 bytes for
each live target, the bar of each bound output and the popout if one is
granted. Rows are in no order. A row holds the six values of an `SP1D`
entry and then the binding generation, the source number and the role.
With three sources the record is at most 296 bytes. A connection with no
bar granted reads a record with count 0.

The component reads it on the existing fid after each grant and after each
change of `OutputBindings`. It matches every row to a grant it holds and
never infers a grant from a read. An offer names its target as today; its
`topology` is that target's binding generation, and it must be painted in
the source that the target's row names. An offer on any other source is
refused.

### Streams and credit

Each bound output has its own frame stream, opened with a `StreamKey` that
names the bar's allocation and binding generation. A commit on it carries
the scene of that output alone: the bar, then the popout when the popout's
parent is that bar. Credits, pacing permits and outcomes belong to the
stream and so to the binding. A refused or cancelled commit on one stream
changes nothing on another.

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

**Lost, resized or rescaled.** For that binding alone, in this order:

1. Session revokes input at once. No `Action` or pointer record is issued
   for the binding after this point, and a hover or press held there ends
   as revision 20 says for a lost output. A key lease on a popout there
   ends with reason 1.
2. Session publishes the row as Retiring.
3. Session settles everything pending on the binding exactly once: each
   allocation with `AllocationResult` status 4 and reason 7 (OutputLost),
   each open candidate and commit with its outcome, the stream with
   `FrameStreamClosed`, each loan with its `ResourceStatus` and `SP1R`, an
   unacknowledged `Action` with its cancel.
4. Session retires the binding. The row of an output that is gone is
   removed. The row of one that is still present becomes Bound with a new
   generation when it is eligible, as after a resize, and None otherwise.

The source and its destinations are not refunded, lent or bound again
before step 4 is complete. A copy in flight when the output is unplugged
runs to its own end or its own deadline and is settled once; the unplug
does not settle it early. A timeout, a disconnect and a presentation never
stand for a release.

Anything that still names the retired generation is refused as stale:

| Record | Refusal |
| --- | --- |
| `AllocationRequest` | status 2, reason 1 |
| `FrameStreamOpen`, `FrameCommit` | `FrameRefused`, reason 1 |
| `SP1O` | refused as a stale offer is today |
| `ActionAck`, `PointerAck`, `KeyLeaseAck` | no effect |
| a credit or pacing permit | not honoured |

The same holds after the same `output_id` returns, with or without the same
`output_generation`: the returning output gets a fresh binding generation,
and no earlier record can match it.

The other bindings continue through all of this. Their credit stays valid
and their loans are not cancelled.

**Rolled back.** When a change to the outputs is rolled back before any
binding was retired, every binding stays as it was and nothing is settled.
When a retirement was committed, the retired generation does not return: an
output that is present again gets a fresh binding, and the component asks
again. Nothing is settled twice.

**Paused.** A rebuild may pause scanout on every output. Bindings, pictures
and streams are kept across the pause and are not started again.

**Locked.** A lock covers every bar and revokes input on each. Bindings
stay. After the unlock each bar returns with no input replayed.

## A client on the one-output shape

A bar launched under the first shape is served exactly as today, on one
selected output. The launch has one source, one `SP1D` with one or two
entries, `facts_generation` with its present meaning, and the mask of the
build. Nothing in this revision reaches it.

Session selects the output at launch: the one the profile names for the bar
when it names one and that output is present (*proposed* syntax:
`output "NAME"` in the entry), otherwise the committed primary output.
Pointer focus and the order of rows never decide. The selection is pinned
until that output is lost or the component is launched afresh.

Session projects that one output everywhere. The client's `Outputs` holds
that one row and no other, and allocation, discovery and input use the same
projection. The other outputs have no bar and reserve no space. An output
that is added or lost elsewhere does not change the client's row or its
bar. When the selected output is lost, the bar ends as it does today, and
the next launch selects again.

## Named openings and keys

These are rules of revision 22. They add to revision 21 and change none of
its records.

**An Opening is bound when it is sent.** With several bars presented,
Session chooses one presented bar and sends the `Action` of kind 5 with
that bar's output, allocation and presentation. Session chooses the bar on
the output that holds the focused window, and the selected or primary
output when no window is focused (*proposed*). The Opening belongs to that
binding from then on. It is never moved to another output and never sent
twice.

**Focus.** A change of the focused window, also to another output, clears
the note that the Opening may lead to a key lease, and ends a lease that is
held, as revision 21 says. The Opening itself stays valid on its binding.

**Loss.** When the binding is retired while the Opening is pending, Session
cancels it with `Action` of kind 3 and drops its association. Nothing is
replayed on another output.

**The claim.** A popout request inherits the key claim only when its parent
bar is on the binding the Opening was bound to. A request with that
`opening_event_id` on another binding is an ordinary popout request: it is
judged by the ordinary rules, gets no lease, and uses up the claim.

**One popout.** One popout may be open on the connection, whatever the
number of outputs. A request for a second, on any output, is judged as a
replacement is today: the open one is closed and settled first, a lease on
it ends with reason 1, and only then is the new one granted.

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

Nothing below is allocated. The allocation ledger's owner assigns or
replaces each one.

| Kind | Proposal |
| --- | --- |
| Object | `OutputBindings`, a new object kind, 40-byte prefix and 40-byte rows, at most 1024 bytes |
| Limits fields | `max_bar_sources` (u16, offset 312), `bar_source_bytes` (u32, offset 316); Limits is 328 bytes |
| Request field | `AllocationRequest.binding_generation` (u64, offset 136); 144 bytes |
| Result field | `AllocationResult.binding_generation` (u64, offset 168); 176 bytes |
| Pull record | `SP2D`, 40 bytes and 64 for each row, at most 4 rows |
| Row states | 1 Bound, 2 Retiring, 3 None |
| Row reasons | 1 scale, 2 no source, 3 left out by the profile, 4 source settling |
| Numbers | 3 sources at most, 4194304 bytes each, one shared pair of popout destinations |
| Launch | `SOPHIA_PIXEL_SOURCE_FDS`, the list of inherited sources in order |
| Profile | `outputs "each"`, `sources N`, `skip-output "NAME"`, `output "NAME"` in the bar's entry |
| Rule | an Opening goes to the bar on the output of the focused window |

Existing reason codes are used with their present meanings: 1 Stale, 2
Budget and 7 OutputLost.
