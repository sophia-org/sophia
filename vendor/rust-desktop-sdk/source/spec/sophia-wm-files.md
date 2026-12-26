# WM files over 9P2000.L

Status: implementation contract for the t249 and Hagia h006 development
candidates; latency qualification remains open. Session uses only the WM file
transport. This document specifies the WM role only;
output control uses the separately admitted [output file role](sophia-output-files.md).
The first checkpoint is a direct Unix socket, not a kernel mount.

## Explicit Session selection

Session selects the WM transport with
`--wm-transport=9p2000.L`. Omission selects 9P2000.L; `current-ipc` is refused. An
explicit selection requires a configured WM using the existing
`sophia_wm_v1` semantic interface. The interface name does not select the wire.
The profile schema is unchanged. Output uses 9P2000.L under its own assignment.

A protected launch receives `SOPHIA_WM_9P_SOCKET`. The cleared launch environment
removes the retired `SOPHIA_WM_SOCKET` and inherited alternatives. The
staged policy candidate and checkpoint keep their existing grants. The WM
receives no output endpoint or output-authority grant. It must not sniff the
protocol or fall back to another socket;
ambiguous client selection refuses.

The selected transport is retained through automatic restart, control restart
and profile rollback. Each replacement receives a fresh admitted epoch. One
checked qid allocator belongs to the logical Session WM filesystem and continues
across those replacements; recreating a socket never resets it. Exhaustion
refuses allocation. Output supervision has its own epoch and lifetime; a WM
restart does not replace the output assignee or cancel its work.

Rollback selects a previously verified complete release with its compatible WM
and profile for a subsequent login. It does not select an IPC backend in this
build. A failed file negotiation or profile activation closes the attempt;
diagnostics identify `sophia_wm_fs_v1`. See the accepted
[source-retirement decision](notes/decisions/twkn9fsp-retire-wm-and-shell-ipc-with-release-rollback-while-latency-qualification-remains-open.md).
The latency budgets and failed qualification campaign remain unchanged.

The Session production entrypoints have focused protected-child checks. The
independent production Hagia loop, combined output restart and real Session/
Engine settlement joins remain separate acceptance evidence. See the
[typed driver investigation](notes/investigations/uf2wya88-typed-wm-driver-preserves-current-ipc-phase-and-shutdown-ownership.md)
for exact checkpoints and limits.

## Ownership and negotiation

Session creates the endpoint for one supervised, protected WM launch. The
existing admission owner binds the accepted peer and connection epoch before
the export becomes accessible. There is one WM writer. The endpoint cannot be
used alongside another WM writer or acquire authority from `uname`,
`aname`, a numeric UID, a fid or a qid. An unauthorized second attach refuses;
cloning the admitted root does not create another role or epoch.

Normal Session startup requires its configured Factotum service. Before
spawning the WM, Session registers a private SpatialPolicy launch and gives
the child its generation-scoped launch channel. The WM authenticates an afid
through the [launch authentication protocol](factotum-launch-authentication.md)
and attaches with `uname=wm` and `aname=spatial-policy`. These names must match
Session policy; they select no authority. The first successful attach pins
the principal and private namespace to the connection. An attach without a
verified afid is refused. Clients must continue WM file negotiation on that
admitted root, without resetting the connection or attaching anonymously.

Automatic restart, control-requested restart and launch-spec replacement
register a new protected launch. They retain the endpoint's authentication
budget and logical file-qid allocator, but never reuse the predecessor's
launch verdict. Registration, protected spawn and activation are polled by
Session; pending layout settlement is still aborted before replacement can
advance the WM epoch. Expected-peer credential checks remain an accept filter,
separate from authenticated authority. Supplied-admission fixtures exercise
file semantics separately and do not establish normal-launch authentication.

9P negotiates the base version `9P2000.L` and its message-size limit. WM API
negotiation is separate: the file family is `sophia_wm_fs_v1`, API version 1.
The server publishes its admitted epoch, API range, capability ceiling and
object limits. A client submits disjoint required and optional capability masks
before profile handoff. The existing admission owner intersects their union
with the supported set and Session ceiling, then removes presentation actions
without surface instances, output launch context without launch origin, and
action lifecycle without both actions and configuration, chord actions
without action lifecycle, actions and configuration, and held capture without
both surface instances and presentation actions.
If any required bit is absent after these reductions, including an unknown
required bit, admission fails and closes the endpoint without a Negotiated
event. A malformed offer is refused before submission custody. Native presentation
capabilities remain absent without native retirement; files supply no software
completion owner. Negotiation does not admit configuration or an application.

Exactly one successful capability selection occurs per admitted epoch. Its
Negotiated event carries the immutable selected set and therefore needs no
second negotiation correlation ID. Replaying an accepted Negotiate submission
only replays its retained Submitted custody result. It cannot negotiate again.
The file Negotiated event precedes optional profile handoff; the internal
driver's Negotiated notification still follows successful profile admission.
Failure or timeout during handoff closes the admission without configuration.

ProfilePrepare, ProfileActivate and ProfileRollback require, respectively,
ProfilePrepared, ProfileActive and ProfileRolledBack with the exact server
transaction, epoch, generation and digest. The existing profile handoff reducer
owns this pairing and its terminal outcome; a codec-valid completion alone
cannot activate a profile.

When Limits sets `profile_required`, its capability ceiling must include
`profile_activation` (bit 9). The [complete example records](../protocol/golden/sophia-wm-files-v1.records)
give bytes for Limits, Negotiate, submit, Negotiated and ack. Each line
names an independent codec example. The candidate and submit agree on
epoch 3, submission 101 and length 48. The ack covers sequence 203.
Row field offsets start at zero in each row, including extension rows.

API-1 Limits publishes fixed file custody bounds. Role maxima remain the
compile-time record contract: 16 outputs, 1024 surfaces/placements and 256
actions or presentation bindings. The remaining per-kind maxima and row layouts
are the `row-layouts` in [the WM file schema](../protocol/sophia-wm-files-v1.kdl), enforced
by the neutral `policy_record_layout` owner and `POLICY_MAX_*` constants. Limits
does not renegotiate those maxima or change active connection bounds.

The file schema owns these complete row layouts, their extension capability
gates and their scalar constants. Ordinary row disclosure and additional
capability dependencies remain enforced by the typed file validators described
below; the row declarations do not replace those checks.
The generated `wm_rows` codec has no socket framing
dependency. While the frozen socket adapter remains, generation checks that
its historical rows agree with this contract; the socket schema does not
define the file codec's rows.

Revocation invalidates every operation through retained fids immediately.
Clunk and disconnect still release their local resources. Reconnect creates a
fresh admitted epoch and new qids; no retained fid, event offset, submission ID
or presentation authority crosses that boundary.

## Files

The root enumerates this fixed vocabulary through bounded `TREADDIR`. Cookies
resume after the last complete entry; listing neither opens files nor pins or
allocates an object. Listed qids are advisory metadata. Unsupported filesystem
mutations refuse; `Tread` on the root remains `EISDIR`.

| Path | Access | Meaning |
| --- | --- | --- |
| `/` | 0500 | Fixed directory vocabulary; stateless enumeration cookies |
| `api` | read | Exact ASCII `sophia-wm-files version=1 output_transport=9p2000.L\n` |
| `limits` | read | Immutable binary epoch, capabilities and bounds |
| `snapshot` | read | Latest complete binary scene; open pins that exact immutable object |
| `events` | read | Ordered binary records, read by byte offset and retained until explicit acknowledgement |
| `transaction` | read/write | One bounded candidate buffer owned by its open fid |
| `submit` | write | Explicit submission of that buffer's epoch, submission ID and exact length |
| `ack` | write | Acknowledgement of a complete event sequence number |
| `status` | read | Immutable text snapshot of this attachment's capabilities and retained event counts |

Opening `snapshot` with no complete snapshot available returns `EAGAIN`.
The API line includes its final newline. Clients requiring this release refuse
the retired `output_transport=current_ipc` value; no compatibility fallback is
provided. Release rollback restores a compatible Session and client together.
At most one snapshot fid and one candidate buffer may be pinned per attach.
Repeated opens of other files share the same attach-owned bounds. `getattr`
reports the pinned snapshot length and qid, not a later scene's length. Reads
beyond its end return EOF. Closing a snapshot releases only that pin.

A Cycle announces the snapshot's epoch, transaction and scene generation.
The adapter retains that scene until the matching cycle settles, so a reader
cannot accidentally open a later scene while handling the earlier request.
If an old snapshot fid remains open, it continues to expose its old bytes and
identity. A new snapshot open returns `EBUSY` until that fid is clunked; it
never aliases the old pin to the new scene. At most the current scene and one
older pinned scene coexist, each bounded to 1 MiB. The client checks the opened
snapshot's values against the Cycle before consuming it.
Opening/reading files never creates windows, scenes or transactions.

### Status

An admitted WM can open `status` before or after negotiation. It is the
last directory entry. Older servers may return `ENOENT` on walk. The
`api` line and binary files are unchanged. Do not attach a second client
for monitoring. A separately admitted [observer](sophia-wm-inspection.md)
uses its own export.

Each open pins one ASCII line of at most 160 bytes, including the final LF.
Fields have exactly this order and one space between them.

```text
sophia-wm-status version=1 epoch=9 ceiling=3 selected=none journal_records=0 journal_bytes=0
```

Numbers are unsigned decimal without leading zeros. `epoch` is the nonzero
connection epoch. `ceiling` is the capability mask from Limits. `selected`
is `none` until binding, then the selected mask, which may be zero. All
three numbers fit in u64. Selection says nothing about profile activation.
`journal_records` and `journal_bytes` count unacknowledged events and their
complete encoded bytes, including headers. The journal limits apply.

Reopen to refresh. The unopened file reports size zero. An open fid reports
the pinned length and reads return EOF at or past it. Reading neither
consumes an event nor pins the scene or journal. Revocation fences open
status fids in the same way as other WM files.

## Candidate assembly and submission

There is one unsubmitted buffer per attach, limited to 1 MiB including its
header. Its first nonempty write starts a 12-second assembly deadline; later
progress and retries do not extend it. This does not extend any shorter
existing profile/driver deadline. Empty writes return zero and allocate nothing.

Writes must append at the current end or exactly repeat bytes entirely within
the assembled prefix. Gaps, conflicting overlap, overlap-and-append, overflow,
or bytes beyond the declared record length refuse without changing the prefix.
The complete record is not delivered to Session on `Rwrite` or clunk. Clunk,
expiry or disconnect discards unsubmitted data. Flushing an append before it
executes cancels only that append and preserves the earlier acknowledged prefix.
Expiry releases the buffer and makes the old fid stale.

`submit` takes one complete fixed-size record at offset zero. It names the
admitted epoch, a nonzero attach-local submission ID and the exact candidate
length. Submission IDs increase within an attach and are distinct from domain
transaction IDs, request IDs, scene generations, 9P tags and fids. Domain IDs
retain Session's semantic correlation; file admission applies the separate
increasing domain watermark described below.

Before submission, the adapter validates the complete binary shape, bounds,
capabilities and epoch, and obtains admission from the single existing driver
phase owner. The export has no mirrored phase machine. Only complete submit
begins proposal delivery; partial file writes do not mark `ProjectionPending`.
Dirty notifications before submission therefore remain governed by the driver's
current semantic phase. It reserves the existing bounded
semantic queue slot and its acknowledgement capacity before transferring
custody. Queue refusal leaves the exact candidate retryable. The adapter does
not perform a second policy validation or commit: configuration, projection,
session-operation and presentation decisions still belong to their existing
Session/Engine owners.

A submit refused with `EAGAIN` has transferred nothing. The WM services and
acknowledges pending events or uses bounded retry backoff within the owning
response deadline before trying again; it must not spin on a withheld permit
or full journal. The core does not park a write request waiting for semantic
credit.

After custody transfers, an ordered `Submitted` event records the submission
ID. This means only that the existing driver accepted a complete value. It is
not a configuration, scene or presentation outcome. The existing correlated
semantic outcome follows from its owner. `Rwrite` on `submit` remains a byte
count. A submitted candidate is immutable; clunk or flush cannot undo it.

The last accepted candidate and its `Submitted` record stay available until
that record is acknowledged. An identical submit before acknowledgement
returns success without re-enqueueing. A conflicting repeat refuses. A later
ID cannot replace unacknowledged candidate custody. After acknowledgement the
bytes may be released, but the last submission-ID watermark remains; replay
at or below it returns `EALREADY`. There is no exactly-once claim across
disconnect. Recovery uses the fresh epoch, current committed snapshot and
existing checkpoint/profile rollback rules.

## Events, reads and cancellation

Events have strictly increasing nonzero sequence numbers within the admitted
epoch and monotonically increasing byte offsets. A record is appended whole;
9P reads may split it arbitrarily. Re-reading retained bytes returns identical
bytes. Reads at the current end block; reads beyond it return `EINVAL`; reads
below the acknowledged retention floor return `ESTALE`.

For the direct client, `getattr(events).size` is the current absolute journal
tail offset, not the number of retained bytes. Acknowledgement advances the
retention floor without shrinking that size; the size is neither a pin nor
permission to read an acknowledged prefix. This describes the implemented
direct-client contract, not ordinary seekable-file semantics.

Mounted event access is not accepted by this milestone. Its later contract must
prove uncached reads and metadata (`cache=none` or an equivalent userspace
policy), end-of-file blocking, retention-floor errors, flush and reconnect.
In particular, a mount must not turn a cached tail into permanent EOF or serve
acknowledged bytes from its cache. `getattr` and event retention tests through
the chosen mount client are required before advertising mounted access.

`ack` is one fixed-size epoch/sequence record at offset zero. It acknowledges
all records through that sequence. Exact repeats succeed. An older sequence,
a future sequence or a wrong epoch refuses. It releases transport retention
only: it cannot create a receipt, commit a proposal or release source/native
custody. At most 64 records and 1 MiB of event bytes are retained. The existing driver may dequeue one command before calling the adapter. That
single command remains in-flight custody throughout borrowed `send`; the
adapter reserves the whole journal record before appending it or releasing
that custody. It adds no command queue or peek owner.
An adapter send has a four-second monotonic deadline from its first attempt,
matching the current IPC write bound. Waiting for acknowledgement capacity does
not extend that deadline. On expiry it returns a bounded send failure through
the existing worker failure/disconnect path. Stop wakes the wait immediately.
No core/export lock is held while waiting. The driver therefore never joins an
unbounded producer on Drop. There is no additional retry owner.

A pending read consumes nothing. `Tflush` cancels that request and its wait,
without advancing the event offset or acknowledgement floor. Once an ordinary
write or submit has executed, flush does not undo its effect. The 9P core
reserves reply space before calling exports; an output-full condition cannot
consume an event and silently discard its reply. A tag identifies request
custody, never a semantic transaction.

Input revocation, actual presented-frame observation and swallowed-release
debt remain local Session transitions. They do not wait for an event read,
acknowledgement or free 9P queue slot. A slow or disconnected WM loses live
authority under the existing rules even when its final receipt cannot be read.

## Binary envelope and payload ownership

All integers are little endian. Binary runtime files contain complete records,
not `sophia_wm_v1` frame headers or Begin/Chunk/End messages. The common record
header is 32 bytes:

| Offset | Width | Field |
| --- | --- | --- |
| 0 | 4 | total bytes including header, at most 1 MiB |
| 4 | 2 | WM file API version, exactly 1 |
| 6 | 2 | record kind |
| 8 | 8 | admitted connection epoch |
| 16 | 8 | attach-local submission ID for a candidate; zero otherwise |
| 24 | 8 | event sequence for events; zero for candidates and snapshots |

The envelope decoder requires an explicit object, event or candidate class; a
record of another class refuses. The file owner must additionally match the
exact permitted kind (for example Limits versus Snapshot). The typed kind
specifies body shape and allowed phase. Counts,
lengths, enum values, reserved zeros and UTF-8 are validated before exposing a
semantic value. Integer conversions are checked. Unknown kinds and unnegotiated
sections refuse; no partial semantic value escapes an assembly failure.

Payloads represent negotiation, exact profile prepare/activate/rollback and
completions, configuration/catalog and outcome, a complete scene and request,
a complete projection and outcome, dirty notification, session operation and
outcome, and presentation receipts. They preserve every existing semantic
identity and capability, including launch classifications/origins, tab and
translation groups, output actions, generic presentation and exact presented
action identities. Large arrays are sections of one complete object; 9P
fragments file bytes and never defines array or commit boundaries.

The bounded envelope and complete-array bodies are specified in
[`sophia-wm-files-v1.kdl`](../protocol/sophia-wm-files-v1.kdl). It includes the
kind table, 32-byte header, 16-byte section header, 24-byte submit and 16-byte
ack. Sections have unique ascending nonzero kinds, nonzero row count and byte
length, and zero reserved fields. Context-specific row sizes and aggregate
bounds remain in the shared neutral record codec, which checks them before
row allocation. The envelope exposes borrowed raw bodies and sections. The
typed array entry points use the shared neutral codecs for Snapshot,
Projection and Configuration; they do not construct old IPC transfer frames.

Their body prefixes are respectively 32, 40 and 48 bytes after the common
header, followed by complete sections. The schema pins every field offset.
Snapshot includes the domain transaction, scene generation and active output.
Projection includes the domain transaction, request, base generation and
active output. Configuration includes the domain transaction, policy generation
and chrome styles. Chrome colours use `0x00RRGGBB`; the legacy scalar frame's
`0xff` alpha byte is not part of this file representation. Snapshot and
Projection require an output section, and a snapshot's active output must
occur in it. Session still validates complete output coverage and scene truth.

The file codec itself refuses unnegotiated sections. The direct legacy codec
does not take the selected set; the legacy runtime separately gates indicators,
tab and translation groups, presentation and other extensions. Snapshot encoding omits unselected extensions;
WM candidates must omit them themselves, or submission refuses. Hagia must
honour the selected set, not merely the capabilities it offered. Capability
requirements within individual rows and final authority checks remain with
Session. A transport Submitted event names the submission ID; policy settlement
names the original domain transaction/request identities. Neither substitutes
for the other.

Configuration, Projection and SessionOperation candidates carry client domain
transaction IDs from one strictly increasing namespace per admitted connection;
gaps are allowed. This file admission rule fits Hagia's serialized allocator
and uses one bounded watermark. It does not harden or replace the legacy IPC
transaction set. Dirty carries no domain transaction and must not borrow its
submission ID as one. Profile completions echo server-owned transaction IDs
and are outside the client namespace.

The domain watermark advances only when a complete candidate acquires its
Submitted journal reservation and driver delivery custody. Decoding, capability,
phase/permit or capacity refusal leaves it unchanged. A domain ID at or below
the watermark refuses with `EALREADY` while retaining staging; a later Session
outcome does not release that consumed ID. An exact retained submit retry takes
the existing idempotent path before this check and cannot enqueue a second
event. A fresh admitted epoch resets the client watermark; the logical
filesystem qid allocator continues across epochs.

The Cycle event has a 48-byte prefix, the affected output IDs and one exact
cause body. It names both the immutable snapshot transaction and the separate
request transaction/request ID. File cause codes are SceneChanged=0, Action=1,
Focus=2, PointerFocus=3, Interaction=4, OutputAction=5, PresentationAction=6,
ActionLifecycle=7 and ChordAction=8.
These are file codes: legacy PointerFocus/Interaction numbering must not be
copied. Geometry fields are signed 32-bit values; the shared semantic validator
enforces the interaction-specific rules.

### Chord lifecycle

With `action_lifecycle` selected, a Configuration may carry up to 256
`ConfigurationActionLifecycle` rows. Each row names one catalog action that is
not a session operation, at most once, with `held_ms` 0 or 50 to 5000 and
`reserved` 0; anything else refuses the Configuration. Session then reports the
chord behind that action's keyboard activations. Other actions, and activations
from presentation, indicators or control, get no lifecycle.

With `chord_actions` selected as well, Session sends each admitted keyboard
activation that opens or joins a followed chord as ChordAction instead of
Action. `activation_serial` names that activation and `chord_serial` the
chord's first admitted activation: the opener carries equal serials, and each
join carries its own `activation_serial` with the opener's `chord_serial`. Held
and Ended for the chord name that same `chord_serial` in their
`activation_serial`. A client can therefore distinguish followed activations
from ordinary Actions and correlate each with its chord's single terminal,
including overlapping chords of the same action on different seats. Serials
are opaque correlations within the connection epoch, never an origin or a
time. ChordAction requires `actions`, `configuration`, `action_lifecycle` and
`chord_actions`. It grants no session-operation authority, since a declared
action is never a session operation.

The opening chord fixes lifecycle eligibility under the rules below. While
`chord_actions` is selected, joins of a followed chord remain ChordAction even
if a replacement Configuration removes its declaration. Keyboard activations
that neither open nor join a followed chord keep their ordinary cause kind, as
does every activation from presentation, indicators or control; those carry no
lifecycle. Without `chord_actions` followed activations remain Action, exactly
as before, and a client that selected only `action_lifecycle` never receives
ChordAction.

Where the rules below speak of a chord's Actions, they include its ChordAction
activations when `chord_actions` is selected. Admitted counts, opener refusal,
first-in first-out order, the eight credits and the one Ended per chord are
unchanged: a join reserves no credit and creates no second terminal.

A chord opens when a declared action fires from the keyboard. It keeps the
`held_ms` and eligibility of the row it opened under until it ends: replacing
the Configuration neither alters nor ends an open chord, and only chords opened
afterwards follow the new rows. Further activations of the same action while
the chord is open join it. `count` is the number of the chord's Actions that
were admitted; an activation refused by either input queue is not counted. It
saturates at 0xffffffff. `activation_serial` always names the chord's first
admitted Action, so a client can match every lifecycle cause to that Action;
a press whose Action is not admitted opens no chord and reports nothing.

A chord is held by keys, and the chord that opened decides which. If its
opening press had modifiers, the chord is held while any modifier key is down
on the seat, including modifiers pressed after it fired. Otherwise it is held
while any trigger key of its admitted Actions is down: the opener's, and each
joining press adds its own, from any keyboard on the seat. Modifiers stay with
the focused client; the chord never consumes them. So a tap fires the Action
and then Ended(released) on the trigger's release. Alt held over Alt+Tab and
Alt+Shift+Tab gives two chords that are released together when the last
modifier goes up, in either order: Shift then Alt ends both at Alt, Alt then
Shift ends both at Shift. Chords that end together are reported in the order
they opened.

A sequence leader is the exception. A declared action that fires on a leader
press, such as `Super+w` before `Super+w k`, opens a chord that keys do not
hold. It lasts until its sequence completes, is abandoned or expires, or until
it is cancelled, so releasing Super during the sequence ends nothing.

`Held` is phase 1 with reason 0. It is sent at most once, when the chord is
still open `held_ms` after it opened, and never when `held_ms` is 0. `Ended` is
phase 2 and is sent exactly once per opened chord, as its last cause:

- 1 released: a chord held by keys is no longer held;
- 2 cancelled: a VT switch, device removal, a shortcut registry change, a
  seat reset, or keyboard routing leaving Session ended it first;
- 3 completed, 4 aborted, 5 timed out: a leader's sequence finished, was
  abandoned, or expired. Only leaders end this way, and leaders never end
  released.

Every other phase and reason pairing, and `count` 0, is malformed.

Each WM connection epoch has eight lifecycle credits. Admitting a chord's
first Action takes one. The credit is held while the chord is open and while
its Ended waits, and it returns only when Session successfully hands that Ended
to the WM as the in-flight Cycle; removing it from a queue, or a handoff that
fails, returns nothing. So open chords plus Ended causes still waiting in
Session share eight credits; one further Ended may be the in-flight Cycle under
the existing bounded transport custody. This holds however slowly the WM
consumes Cycles, and however many chords open, end, or are cancelled
meanwhile. While no credit is free, a press
that would open a new chord is still consumed as a shortcut, but Session
queues no Action for it and opens no chord. A press that joins an open chord
needs no credit: its Action is ordinary input under the physical bounds.
Ending a chord early never frees its credit. A new epoch discards every open
chord and every pending lifecycle cause without a cause, and restores all
eight credits, because those Actions belonged to the old epoch.

Actions, Held and Ended keep their relative order, and their order against
other ordinary queued causes. The opening Action is delivered before any Held
or Ended for its chord, Held before Ended, and nothing for a chord follows its
Ended. Session's existing priority security cancellation is still queued ahead
of ordinary causes and may pass them. It never reorders them among themselves,
and it takes or returns no credit. Ended is exempt from the input queue bounds,
since the credits bound it. That exemption lets it enter a full queue but
never lets it pass an ordinary cause queued before it. Held is not
exempt: when a bound drops it, its chord still ends. A Configuration being
replaced holds the queue as a whole, which delays them all equally.

### Held capture

With `held_capture` selected, a presentation whose covered outputs are all
Overlay may name a keyboard output and carry bindings, as a replacement
presentation does. Held capture requires `surface_instances` and
`presentation_actions`. It lets a WM take keys while a chord is held, for
example to cancel or confirm a switcher, without replacing applications.

An Overlay keyboard capture never takes a modifier key. Shift, Control, Alt
and Super presses and releases keep their ordinary routing, so the focused
client sees both edges and chords end as they would without the capture.
Every other press within the capture's scope is matched exactly against the
bindings: a match is a presentation action, and an unbound key is consumed
and reaches no client. A consumed press keeps its release.

Chord-followed presses, such as a further Tab of a held Alt+Tab, still belong
to the shortcut authority, and recovery and session controls keep precedence.
A held modifier does not delay the capture. Any other key an application
already holds does, until it is released, so an application sequence keeps
its owner. A publication that mixes Overlay and replacement outputs with a
keyboard output is malformed. Without `held_capture`, an Overlay keyboard
output refuses the publication.

Dirty and session-operation candidates, their typed outcomes and presentation
receipts have bounded complete bodies in the same schema. Strict neutral
validators check targets, exact identities and affected outputs. Known legacy
codec exceptions remain confined to the compatibility path. File candidates
require their selected POLICY_DIRTY or SESSION_OPERATIONS capability; cycle
causes use the shared cause-capability map. Submitted carries only the accepted
submission ID and candidate kind. It has no commit outcome or presentation
identity. The journal supplies its actual epoch and sequence; no placeholder
event header is needed to encode that body.

ProjectionOutcome's `expect_session_operation` describes the next permitted
semantic exchange: it is true only when the projection committed and its
action requires a session operation. Every non-committed outcome carries false.
Hagia checks this against its pending intent before settlement, checkpointing
or sending an operation. Submitted custody does not create that obligation.

Staging belongs to the per-attach file owner. It enforces the 1 MiB total and
requires submit length to equal the actual complete staged length. If the
generic listener's sixteen-connection limit were used with one staging attach
per connection, this would permit at most sixteen MiB of candidate staging;
the WM endpoint instead admits only its one supervised writer. Snapshot/event
retention and server output queues have their separate stated bounds.

Negotiation and profile bodies use the fixed layouts in the file schema and
the neutral profile identity records. Independent Nim bodies and cross-language
valid/malformed binary corpora remain required. Record-array layouts already
have a neutral codec owner shared by both transports. The new adapter must not build old IPC
frames or feed files through the old transport. Hagia implements the published
layouts independently in Nim; Sophia source is not a Hagia dependency.

Readable snapshot and event inspection is a required development exit. The
`wm_file_inspect` protocol example renders captured records through the same
public decoders as the role, preserving identities and distinguishing Submitted
custody from reported outcomes:

```sh
cargo run --offline --locked -p sophia-protocol --example wm_file_inspect -- \
  snapshot --path=/absolute/captured-snapshot.bin --epoch=3 --capabilities=0x3dfff
cargo run --offline --locked -p sophia-protocol --example wm_file_inspect -- \
  events --path=/absolute/captured-events.bin --epoch=3 --capabilities=0x3dfff
```

The caller supplies the expected epoch and capability context; these example
values are not discovery or authenticated admission. Snapshot mode accepts
exactly one object. Events mode accepts an empty capture or at most 64 complete,
contiguous event records starting at any nonzero sequence, bounded to one MiB
in total. It does not infer phase or historical completeness. A malformed suffix
refuses the whole capture before text is emitted. Unknown supplied capability
bits retain the public decoders' semantics.

This is offline inspection of a regular captured file. It opens no socket,
mount or writer, sends no ACK, and provides no atomic live capture mechanism.
The separate [host inspection service](sophia-wm-inspection.md) provides a
sanitized live view for either WM transport. It has independent admission,
snapshot pins and event retention, with no access to the writer's ACK or
candidate paths. Raw binary records are not a `cat`-readable interface.

## Required evidence

The transport checkpoint proves the base protocol independently of these role
semantics. The role checkpoint additionally proves fragmented reads/writes,
discarded staging, exact duplicate submit, stale/relabelled epochs, cancellation
on both sides of submission, missing and duplicate writers, bounded journal
pressure, shutdown, and no extra commit or receipt from an acknowledgement.

The paired executable checkpoint joins real Hagia with existing Session
prepare/commit and backend receipt owners. It covers the current capability
matrix, restart/profile rollback and all-output/topology behavior. Output
evidence names the independent 9P assignment. Simulated completion, direct
sockets and physical acceptance are distinct. Compare identical workloads
before claiming a performance gain; source retirement alone makes no latency
or physical acceptance claim.

## Writing a client from these files

This section collects what a WM needs to go from launch to a committed
projection. [`sophia_wm.py`](../examples/window-manager/sophia_wm.py) follows it
in Python without an SDK, except for step 2. Launch authentication is mandatory,
so that example runs only in a test harness and cannot serve a real session. The
sections above own the rules; the [KDL](../protocol/sophia-wm-files-v1.kdl) owns
the record layouts.

### Start-up order

1. `SOPHIA_WM_9P_SOCKET` holds the filesystem path of a Unix stream socket.
   Connect to it and negotiate `9P2000.L`.
2. Complete [launch authentication](factotum-launch-authentication.md) and
   attach with that afid, `uname=wm`, `aname=spatial-policy` and a numeric user
   of `0xffffffff`. Session refuses an attach without it.
3. Read `api` and `limits`. Open `events`, `submit` and `ack`, and keep them
   open. `submit` and `ack` take each new record at offset zero.
4. Submit Negotiate. Wait for Negotiated.
5. When Limits has `profile_required` set, as it is in every normal session,
   answer ProfilePrepare with ProfilePrepared, then ProfileActivate with
   ProfileActive. The staged file named by `SOPHIA_WM_POLICY_CANDIDATE` begins
   with `schema 1`, then `profile-generation` as a decimal number and
   `profile-digest` as 64 quoted hexadecimal digits. Compare both with the
   command before accepting, and answer a mismatch with RejectedIdentity or
   close the connection. Do not compute the digest: it covers the whole
   desktop profile, not this file.
   ProfileRollback can also arrive during these steps. Answer it with
   ProfileRolledBack.
6. Submit one Configuration. Session sends no Cycle before it commits. A
   ConfigurationOutcome other than Committed ends the connection.
7. Wait for a Cycle. Open `snapshot`, answer with a Projection and wait for the
   ProjectionOutcome. Repeat.

Each candidate uses a fresh open of `transaction`. Opening it returns `EBUSY`
until the previous candidate's Submitted event is acknowledged. Submitted
always precedes the semantic outcome of the same candidate. Session sends one
Cycle at a time and settles it before the next. With `surface_instances`
selected, PresentationReceipt events can arrive between those steps.

Session waits 12 seconds for each expected answer: Negotiate, each profile
reply, Configuration, Projection, and the SessionOperation that follows an
outcome with `expect_session_operation`. The limit is fixed when Session starts
waiting. Reads, acknowledgements and retries after `EAGAIN` do not extend it.
Missing it closes the connection. It does not produce a TimedOut outcome, which reports that applications did not
settle an accepted projection in time.

### Identities to send

| Field | Value |
| --- | --- |
| `transaction` in Configuration, Projection and SessionOperation | The client's own increasing number, from one sequence shared by all three |
| Configuration `generation` | The client's own nonzero number. It is unrelated to the profile generation and may start at 1. |
| Projection `request_id`, `base_generation` | The Cycle's `request_id` and `scene_generation` |
| Dirty `policy_generation` | Higher than the last one Session accepted. It starts at 1, so the first Dirty uses 2 or more. Cycles repeat the accepted value. |

A Cycle's `snapshot_transaction` and `scene_generation` must equal those in the
opened snapshot. Its `request_transaction` is Session's own correlation number.
A client does not send it back.

### Capabilities

Request only what the client uses. Session refuses a candidate with `EACCES`
if it needs a capability that was not selected.

| Use | Required capability |
| --- | --- |
| Configuration | `configuration` |
| A focus ring or frame in a Configuration | `chrome` |
| Profile steps | `profile_activation` |
| Action rows | `actions` |
| Dirty | `policy_dirty` |
| SessionOperation | `session_operations` |
| SceneChanged and Focus causes | none |
| Action cause | `actions` |
| PointerFocus cause | `pointer_focus` |
| Interaction cause | `pointer_interactions` |
| OutputAction cause | `actions`, `output_actions` |
| PresentationAction cause | `actions`, `surface_instances`, `presentation_actions` |
| ActionLifecycle cause | `actions`, `configuration`, `action_lifecycle` |
| ChordAction cause | the three above and `chord_actions` |
| Indicator step rows | `actions`, `indicators`, `output_actions`, `indicator_steps` |

Other row sections name theirs in the KDL's `gate`. The indicator and output
status rows need `indicators`. `multi_output` gates nothing: a client that does
not request it still receives every output.

### Configuration contents

A Configuration may have no sections. Its catalog uses the SnapshotAction row,
and its lifecycle requests use ConfigurationActionLifecycle. In `style_bits`,
bit 0 enables the focus ring and bit 1 the frame. An enabled style has a width
of 1 to 64; a disabled one has width 0.

### Row values

| Field | Values |
| --- | --- |
| Surface `kind` | 1 toplevel, 2 dialog, 3 utility, 4 popup, 5 unknown |
| `capability_bits` | bit 0 movable, 1 resizable, 2 focusable, 3 closable, 4 fullscreen |
| `request_state_bits`, `current_state_bits`, `presentation_bits` | bit 0 fullscreen, 1 maximized, 2 minimized. Zero is the ordinary state. |
| `transform` | 1 identity, the only value |
| Interaction `phase` | 1 begin, 2 update, 3 end, 4 cancel |
| Interaction `kind` | 1 move, 2 resize, 3 drag, 4 scroll |
| Interaction `axis` | 0 none, 1 horizontal, 2 vertical |
| Indicator `state_bits` | bit 0 active, 1 urgent, 2 occupied, 3 visible elsewhere |
| Output status `focus_bits` | bit 0 has a focused surface |

Zero means absent for `current_output`, and `(0, 0)` means absent for a focus
or transient surface pair. A zero pair of sizes means no such constraint, crop
or size request. In a PresentationAction, `target_id` and `target_generation`
are both zero or both nonzero.

### Indicator steps

`ProjectionIndicatorStep` (kind 65295, capability bit 27) says which action one
wheel step over an indicator runs. Sophia never works out an order from slots,
state bits or labels: without a row, a step over that indicator does nothing.
Session selects `indicator_steps` only with `actions`, `indicators` and
`output_actions`.

- `output` and `indicator` name an indicator in the same Projection. There is at
  most one row for each.
- `previous_action` and `next_action` are the actions for the two directions. 0
  means no step that way. A row with both 0 is invalid.
- Each nonzero action must be the `action` of an indicator on the same output in
  the same Projection.

Session refuses a Projection that breaks a rule as it does for indicator rows.
The rows are committed with the indicators and replace every step row of each
output the Cycle names. They are cleared when the indicators are. An accepted
step arrives as an ordinary OutputAction cause, one for each accepted request.
A WM that does not select the capability sends the same bytes as before.

A shell reaches these rows only through its own
[workspace wheel capability](sophia-shell-files.md#workspace-wheel-normative).

### Placements

A Projection has one ProjectionOutput row for each output the Cycle names, and
no other. Placement rows carry no output. They follow in the order of the
output rows, and `placement_count` says how many belong to each. Within an
output the order is bottom to top.

To move a surface to another output or change the active output, the Cycle must
name both outputs. If it does not, keep the change private, submit a Dirty that
names both, and apply it in the Cycle that follows.

Coordinates are global, as are the bounds and work areas in the snapshot. Add
the output's work-area origin to a local position. `state_generation` repeats
the value from the snapshot row.

Snapshot surface rows are in ascending ID order. That is neither stacking nor
age, so a client that needs either must remember it between snapshots. A surface
that has not been placed yet carries the application's own geometry.

Session adjusts a requested size to the surface's constraints before it
validates the proposal. The next snapshot shows the committed geometry. A focus
must name a surface placed on that output that is focusable and not minimized,
or the projection is invalid.

### Outcomes and the end of a session

The table covers projection outcomes. If Session reports a configuration
outcome other than `Committed`, it ends the connection.

| Outcome | What follows |
| --- | --- |
| Committed | The projection is in force. |
| RejectedStale, TimedOut | Session sends another Cycle. Wait for it and do not resend. |
| RejectedInvalid | Discard this proposal and keep the last committed state. Stay connected. Session sends no replacement Cycle for this rejection. Wait for a new cause and do not resend. |
| Disconnected | Stop. The connection has ended. |

Session can end the epoch at any point, including while an outcome is due.
A normal logout and a revocation look the same: a waiting read answers
`ESTALE`, then the socket closes. A client can also see only the close. Neither
one says what happened to an unanswered submission.

### Submission errors

| Error | Meaning | Next step |
| --- | --- | --- |
| `EAGAIN` | Session is not ready for this kind of candidate, or the journal is full. Nothing transferred. | Handle pending events, back off and retry the same record. |
| `EALREADY` | The submission ID or domain transaction was already used. | Do not resend. |
| `EBUSY` | A different candidate is still unacknowledged. | Acknowledge its Submitted event. |
| `EACCES` | The candidate needs an unselected capability. | Fix the client. |
| `EINVAL` | The record is malformed, or its ID or length differs from the submit record. | Fix the client. |
| `ESTALE` | Wrong epoch, expired staging or a revoked connection. | The error does not say which. If the client's own 12-second assembly limit has passed, open `transaction` again. Otherwise stop. |
