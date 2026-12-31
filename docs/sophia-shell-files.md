# Shell files over 9P2000.L

Status: **accepted contract (t251, accepted by the operator on 2026-09-26).**
The content and descriptor exports are implemented. Descriptor contract
acceptance is recorded under t271; remaining IPC compatibility retirement is
tracked separately. The items under "Open decisions" stay open. Source references
are to the tree this draft was written against (signed `2f9c2220`, based on
`11d6deef9`).

The contract changes the transport of the shell role, not its semantics. Every
operation keeps its current owner, admission, bounds and receipt meaning. It
adds no file-descriptor passing, no GPU grant and no new desktop feature, and
it covers only direct Unix-socket clients. Mounted access has its own open
contract in the [control bus](sophia-9p-control-bus.md).

## Current owners, versions and grants

The [Sophia Frame Transactions contract](sophia-frame-transactions-wire.md)
allocates explicit r13/bit 18 records over this same 9P transport, with pixels
retained on the owned-ring/image path. SFT integration remains default-off and
unqualified; its new records do not change the existing revisions below.

### Request ordering on a shell connection

The shell export executes synchronous requests in wire order on each
connection. A client may queue a fresh `Twalk` followed by `Tlopen` for the
new fid without waiting between them. This is a shell-profile guarantee,
not an assumption about arbitrary 9P servers. Pending journal reads do not
block later requests, and clients must match replies by tag rather than
assume reply order.

A writer must receive both a complete successful walk and a successful open
before sending payload. A partial walk or either refusal ends that setup;
an early successful open does not authorize data. Bounded clients may retain
the sequential walk-then-open path when they lack a second request credit.
The [queued-write amendment](#queued-shell-writes) permits submit behind
the final record fragment. For CPU pixels use the
[revision 10 ring](#revision-10-owned-ring-cpu-images). Its slot and
resource release events have separate meanings.

### Protocol and revisions

`protocol/sophia-shell-files-v1.kdl` defines the file records and objects.
The role retains interface-major 1, interface-revision 8, max-descriptors 16,
max-label-bytes 128, max-pending-activations 16 and max-shortcuts 256. The
retired socket envelope has no role in file encoding. The content design is ADR
[6ndjwffd](notes/decisions/6ndjwffd-content-capability-design-for-sophia_shell_v1.md).
The GPU permission is ADR
[mn4mzcnf](notes/decisions/mn4mzcnf-separate-shell-presentation-from-gpu-execution-permission.md). Capability bits are revision-gated:

| Bit | Capability | Revision | Requires |
| --- | --- | --- | --- |
| 0 | descriptor switcher | r1 | |
| 1 | work-area reservation | r1 | |
| 2 | tab groups | r2 | |
| 3 | shortcut catalog | r3 | |
| 4 | reference sheet | r3 | |
| 5 | application catalog | r4 | |
| 6 | application launcher | r4 | 5 |
| 7 | content surface | r5 | |
| 8 | content discrete input | r5 | 7 |
| 9 | view indicators | r6 | |
| 10 | indicator activation | r6 | 9 |
| 11 | native launcher | r7 | 5, 7, 8 |
| 12 | persistent catalog | r8 | 1, 5, 7, 8 |
| 13 | sealed CPU source (retired) | r9 | refused on r10 |
| 14 | DMA-BUF capture | r10 | capture enabled and configured |
| 15 | owned ring | r10 | 7, authenticated attach and image channel |
| 21 | workspace wheel | r10; reserved at r14 | 7, 8, 9, 10, bar role and `workspace-wheel #true` on that component |
| 22 | focused-window label | r10; reserved at r14 | 7, 9, bar role and `focused-label "class"` on that component |

Bits 21 and 22 are also reserved at revision 14, for the bar only, with the
same meaning, records and conditions as at revision 10. The [allocation
ledger](../protocol/sophia-shell-allocations.md) assigns revision 14 to the
[shared pixel memory contract](sophia-shared-pixel-memory.md). A reservation
enables nothing. While revision 14 is not offered, the sections below that
allow these bits only at revision 10 hold as they stand.

A client's required capabilities are a requirement: an unavailable bit is
refused, never silently downgraded (`docs/sophia-shell-v1-direction.md`).

### Admission and grants

| Fact | Current owner |
| --- | --- |
| At most one each of Bar, ApplicationLauncher, Dock and Edge | `crates/sophia-config/src/shell_components.rs` (`MAX_SHELL_COMPONENTS`) |
| Bar = Legacy, Dock = PersistentCatalog, Launcher = NativeLauncher, Edge = Edge | `crates/sophia-session/src/shell_component_connections.rs` |
| Base profile checks before adding the r10 image capabilities. Bar up to r6 with bit 0; Launcher exactly r7 with bits 5, 7, 8, 11; Dock exactly r8 with bits 1, 5, 7, 8, 12 | `crates/sophia-runtime/src/shell_transport/negotiation_policy.rs`, `native_launcher.rs`, `catalog_candidates.rs` |
| One private 0700 endpoint per component, one active peer, protected launch under Bubblewrap | `crates/sophia-runtime/src/policy_socket.rs`, `crates/sophia-session/src/live_session/metadata_shell/component_session.rs` |
| Supervisor evidence filters accept; afid verification joins Factotum identity and current launch custody | `shell_component_processes/authentication.rs`, `live_session/metadata_shell/authentication.rs`, `shell_transport/files.rs` |
| One registry for all components, 64 MiB, four active epochs, sixteen retained | `crates/sophia-runtime/src/shell_content/epoch_registry.rs` |
| Descriptor component: one 9P endpoint, mutually exclusive with independent content components | `crates/sophia-session/src/live_session/metadata_shell.rs` |
| Direct GPU: a separate per-component grant; content and GPU permissions do not imply each other | ADR `mn4mzcnf`, `live_session/metadata_shell/gpu.rs` |

### Edge provider trial (t109)

Session may select one additional persistent provider at startup. Its
authenticated role is `edge`. It requests exactly r10 and bits 1, 7, 8 and
15 (`0x8182`). Any other revision range or mask fails negotiation. An older
host refuses the unknown role. A client must never retry as another role.
The existing records, image channel, journal, deadlines and release rules
apply unchanged. This profile has no catalog, descriptors, indicators, GPU
permission, panel control ring or frame transactions.

The provider requests a persistent allocation (role 1) on the configured
edge of an advertised output, within its thickness limit and with zero
margins. Session refuses popouts and overlapping edge grants. The allocation
consumes work area only with its presentation. Engine draws this layer above
the bar and dock and below the launcher. Lock coverage takes precedence.
Only discrete targets in this provider's presented content can receive its
actions. The grant carries no keyboard focus or trusted prompt authority.
Revocation cuts off new input and submissions. A replacement needs a fresh
grant even while the old presentation still holds storage.

### Content limits

`ContentLimits::prototype` (`vendor/rust-desktop-sdk/source/crates/sophia-shell-protocol/src/shell/content/limits.rs`)
is the starting grant. Session sets the following nominal limits in MiB
before accounting for retained grants. Clients read the actual `limits`
of each new grant.

| Profile and inventory | Resource | Staging | Resident | Retiring |
| --- | ---: | ---: | ---: | ---: |
| Edge | 1 | 1 | 2 | 2 |
| Other roles, all four selected | 3 | 3 | 8 | 5 |
| Other roles, dock selected, fewer than four | 4 | 4 | 8 | 5 |
| Other roles, no dock | 4 | 4 | 12 | 8 |

With all four selected, the resource stores reserve 53 MiB. Four single-slot
image rings can use another 10 MiB plus headers within the same 64 MiB.
Leaving the new role out preserves all previous grants.

| Limit | Prototype |
| --- | --- |
| `max_resource_bytes` | 4 MiB |
| `max_staging_bytes` / `max_resident_bytes` / `max_retiring_bytes` | 8 / 16 / 16 MiB |
| `max_session_retiring_bytes` | 64 MiB |
| `max_frame_payload` / `max_chunk_bytes` | 65536 / 65488 |
| `max_live_resources` / `max_resource_ids` / `max_open_transfers` | 64 / 4096 / 4 |
| `max_candidate_bytes` / surfaces / placements / targets | 8192 / 8 / 32 / 64 |
| `max_control_records` / input queue / output queue | 64 / 128 KiB / 256 KiB |
| transfer / transfer idle / candidate / prepare / present timeout | 2000 / 500 / 1000 / 1000 / 2000 ms |
| permit timeout / action-ack timeout / peer write | 250 / 1000 / 2000 ms |
| candidate rate | 120 Hz |

The Limits layout retains `max_chunk_bytes`, `max_frame_payload` and
`max_input_queue_bytes` and their scalar bounds for compatibility. The
`+24` and `+48` checks still apply. These fields grant no upload file.

### Resource custody

`ContentResourceStore` (`crates/sophia-runtime/src/shell_content/resources.rs`)
owns every transfer: `begin` (200), `chunk` (274), `end` (309), `cancel` (353),
`expire` (391), `lease` (407), `retire` (428), `collect` (453) and `revoke`
(486). Staging, resident, retiring and backing bytes are charged separately.
A renderer holds a lease. `ResourceReleased` is sent once, when no consumer
remains. Revocation aborts incomplete transfers and keeps referenced storage.

No descriptor crosses the 9P stream. Revision 10 CPU content uses a
separate [image channel](sophia-image-channel.md) and a registered
[pixel ring](sophia-owned-ring.md). The owner copies the offered pixels.

## Operation matrix

Each current message maps to one file operation. The receipt meaning does not
change. "Record" means a complete binary record in the envelope below.

| Current kinds | Direction | File operation | Owner and receipt meaning |
| --- | --- | --- | --- |
| 96 ClientHello | C to S | `Negotiate` candidate record via `transaction` + `submit` | Negotiation policy per profile; refused unless the exact role profile intersects |
| 97 ServerWelcome, 160 AdmissionRefused, 161 ContentLimits | S to C | `Negotiated` or `Refused` event; `limits` object | Selected revision, epoch, capabilities; refusal reasons 1-4 then revocation; limits immutable per grant |
| 98 DescriptorSnapshot | S to C | `descriptors` snapshot object plus event | Broker shell sources; at most 16 rows |
| 99 Candidate, 107 TabsCandidate, 112 ReferenceCandidate, 118 LauncherCandidate | C to S | Candidate records | Existing validators; outcomes 100/113/119 as events |
| 101 Activation, 102 ActivationAck; 120/121 | both | Activation event; ack record | Presented candidate and recipient epoch required |
| 103-106 Tabs, 108-110 Shortcuts, 114-116 plus 202 Catalog, 181-184 Indicators | S to C | `tabs`, `shortcuts`, `catalog`, `indicators` snapshot objects plus event | Each Begin/Entry/End transfer becomes one immutable object |
| 111 ReferenceRequest, 117 LauncherRequest | S to C | Events | Unchanged |
| 122 LaunchOutcome | S to C | Event | Started means process creation only |
| 162 ContentOutputFacts | S to C | `outputs` snapshot object plus event | At most 16 outputs |
| 163 AllocationRequest, 164 AllocationResult; 188 | both | Allocation record; result event | Allocation owner; granted/rejected/released/invalidated |
| 165 ResourceBegin, 167 ResourceChunk, 168 End | C to S | Retired for r10 CPU images | Offer a registered ring slot instead |
| 169 Cancel, 170 Retire | C to S | Records | Cancel the pending resource or retire the accepted resource |
| 166 ResourceStatus, 171 ResourceReleased | S to C | Events | Accepted means validated and stored; Released is sent once, when no consumer remains |
| 172-174 Candidate; 189-190, 198-199 | C to S | One complete candidate record per submit (at most 8192 bytes) | A pacing permit is required; Begin/Chunk/End collapse into one record |
| 175 CandidateOutcome | S to C | Event | Prepared, presented (exact candidate retired on its output), rejected, superseded |
| 176 FrameDemand, 178 DemandCancel, 177 FramePermit | both | Records; permit event | Permit TTL 250 ms; rate 120 Hz |
| 179 ContentAction, 180 ContentActionAck | both | Event; ack record | No coordinates cross |
| 185 IndicatorActivate, 186 outcome | both | Record; event | Exact snapshot action echo |
| 187 Opening, 191 Focus, 192 FocusRevoked, 193 Input, 197 Closed | S to C | Events | Focus lease minted by Session only after an actual Presented |
| 194 InputAck, 195 Activate | C to S | Records | Consumed or stale; activation causes keyboard or content action |
| 196, 201 ActivationOutcome | S to C | Events | Admitted means a queue slot only |
| 200 CatalogActivate | C to S | Record | The action names a catalog slot, never a command |

The launch context has no wire field. Session reads the committed WM output
launch context when a launch is queued
(`crates/sophia-session/src/session_actions/native_catalog.rs`). That stays
unchanged.

## Proposed export

### One export per component

Each component endpoint serves its own 9P export. The endpoint keeps today's
directory, socket, supervisor PID evidence, role profile and Bubblewrap
binding. The export admits one attach for each admitted connection epoch,
following the WM rule in [WM files](sophia-wm-files.md). There is no shared
tree, and there are no paths into another component's export. A replacement
process gets a fresh epoch. Each component keeps its own logical qid
allocator, which continues across epochs. The legacy descriptor shell is a
separate export profile on its own endpoint.

Paths, attach names, UIDs, fids and qids grant nothing. Authority comes from
the endpoint's admitted peer and the role profile Session fixed before the
peer connected.

### Authenticated shell launches

Normal Session launches of Bar, Dock, ApplicationLauncher and Edge require Factotum.
Session selects a separate confined namespace with no portal capabilities for
each component. The authentication claims are `uname="shell"` and respectively
`aname="bar"`, `"dock"`, `"launcher"` or `"edge"`. Session fixes the role before launch.
The expected-peer accept filter remains an availability defense. Root admission
requires the verified afid and current custody under
[launch authentication](factotum-launch-authentication.md).

The descriptor-shell owner uses the same launch transaction with
`uname="shell"`, `aname="descriptor"` and a separate confined namespace with no
portal capabilities. Initial headless startup and native-presentation recovery
advance on owner turns. Pausing, transport failure and GPU replacement revoke
local service and retain pending cancellation/reaping; a failed or cancelled
attempt burns its epoch. Successful negotiation is still required before the
shell can publish descriptors or use its separately admitted content grant.

Registration precedes protected spawn. Pending startup retains the component
attempt and content reservation; cancellation closes local service first and
the owner continues cancelling/reaping before permitting a fresh attempt.
Loss of launch authority revokes the connection and reports its grant for
presentation cleanup without waiting for child exit. The spawning thread's
lease remains held until the supervisor has been reaped. Session retains the
coordinator through outer shutdown cleanup as well as the ordinary owner loop.

Deployed SDK/client rollout remains separate t317 migration work.
Supplied-admission conformance fixtures can still use the explicit legacy entry
point; normal shell launches cannot fall back to it.

### Root vocabulary

The root is fixed per role profile and listable with `TREADDIR`. A name requires
both the role's existing disclosure permission and its negotiated capability.
The component bar keeps selected bit 0 for negotiation parity, but that bit is
inert today: only the separate legacy descriptor shell receives descriptor
snapshots. The component bar therefore exposes no `descriptors`, `tabs` or
`shortcuts` nodes or feeds. `ContentStoreProfile::Legacy` on the bar does not
turn it into the legacy descriptor shell. No capability bit alone widens a
component's metadata audience.

| Name | Access | Profiles | Meaning |
| --- | --- | --- | --- |
| `api` | read | all | Small immutable text, one line: `sophia-shell-files version=<api> role=<profile> epoch=<connection epoch> fd_transfer=none`. The epoch is the value every record header of this attach carries; a client reads it after attaching, before its first submit |
| `limits` | read | content profiles | The granted `ContentLimits` as a binary record, immutable for the grant |
| `events` | read | all | Ordered records by byte offset, retained until acknowledged |
| `transaction` | read/write | all | The attach's single candidate buffer; at most one open `transaction` fid per attach, as in the WM contract |
| `transaction-reuse` | read/write | all, when supported | Optional reusable writer for the same single candidate buffer; shares exclusion with `transaction` |
| `submit` | write | all | Submits the attach's staged candidate by epoch, submission ID and exact length; it names no fid |
| `ack` | write | all | Acknowledges events through a sequence number |
| `status` | read | all | One pinned text line about this attach; see [Status](#status) |
| `outputs` | read | content profiles | Pinned output facts object |
| `catalog` | read | launcher, dock; legacy descriptor when r4 and bit 5 are selected | Pinned catalog object, with r8 identities for the dock |
| `descriptors`, `tabs`, `shortcuts` | read | legacy descriptor | Pinned feed objects |
| `indicators` | read | bar with bit 9 | Pinned indicator object |
| `focused-labels` | read | bar with bit 22 | Pinned [focused-window labels](#focused-window-labels-normative) |
| `owned-ring-v1` | write | authenticated r10, bit 15, channel ready for source kind 4 | Register the ring or offer a slot |

Snapshot objects follow the WM snapshot rule. An event names each object's
generation and qid. Opening pins the object current at open time, and a later
object never aliases an open pin. An object that has not yet been published
answers `EAGAIN`.

An announced qid is not kept forever. Per feed, Session retains only the
current object and at most one older object still pinned by an open fid.
Each attach holds at most one open pin per feed; a second open while a pin is
held returns `EBUSY`. Publication continues while a pin is held; the
old pin stays immutable and the epoch fences it. Object identity (qid)
changes whenever the bytes change, even at an unchanged domain generation
(indicators can republish focus at the same generation).

The retention rule requires this invariant:

- the opened object's generation and qid are reported through `getattr`;
- a client whose opened object does not match the event it is handling must
  clunk, reopen, and continue from the newest event. `ESTALE` below the
  retention floor means: re-read every disclosed snapshot object and resume
  from the newest event sequence;
- a mismatch never authorises anything. Every activation, candidate or action
  names the exact generation and slot identity it acts on, and the existing
  owner validates that against current state, rejecting stale references as it
  does today.

The encoded snapshot cap per component is the sum over its role's disclosed
feeds of 2 x cap plus one shared 4 MiB build scratch. These are encoded-buffer
bounds, not RSS; allocator capacity, metadata and queues are accounted
separately. The per-object caps are: catalog 4 MiB, tabs 1 MiB, shortcuts
128 KiB, indicators 32 KiB, descriptors 4 KiB, focused labels 4 KiB,
outputs 1 KiB.

Each shell 9P connection may also retain one reusable read payload buffer with
capacity at most the negotiated frame limit minus the 11-byte Rread overhead.
This storage is separate from journal retention and queued output; include it
in transport memory accounting. It is allocated on demand and released on
version reset or disconnect. Reuse never borrows bytes from queued replies or
changes their node/epoch delivery checks.

The r8 catalog maximum is 3,014,740 bytes in old framing, and 3,145,876 bytes
conservative with headers, which fits the 4 MiB cap. The new codec must
enforce count, row, and header bounds independently.

When a catalog carries persistent identities (`identities_present=1`), each
entry has one nonempty identity name and those names are distinct by exact
UTF-8 bytes. Distinct slots cannot name the same persistent application.
Display labels and keywords do not establish identity and may repeat. A plain
launcher catalog (`identities_present=0`) carries no identity names.

### Negotiation is a candidate, not a node

The WM contract negotiates through a submitted candidate. This draft does the
same rather than adding a `negotiate` file. The client submits a `Negotiate`
record carrying what today's Hello carries: minimum and maximum revision and a
required capability mask. Session applies the role's fixed profile with the
same rules as today. Version 1 adds no optional-capability mask: that would
change shell negotiation rather than transport it. The result is one
`Negotiated` event with the selected revision, epoch, capability set and
limits generation, or a `Refused` event with the current reason (1 permission
denied, 2 unsupported, 3 invalid dependencies, 4 unavailable) followed by
revocation.

The `Negotiated` body preserves the shell role's welcome limits:
`max_descriptors` is 1–16, `max_label_bytes` is 1–128 UTF-8 bytes, and
`max_pending_activations` is 1–16. These bounds apply to every selected profile,
including a content profile that does not consume descriptors. Both encoders
and decoders refuse values outside these ranges; a zero value is not an
unused-field marker. This makes the existing role maxima explicit on the file
wire without changing the body layout.

There is exactly one selection per epoch. Replaying the same submission ID
replays its Submitted custody and cannot negotiate again. A separate node
would have to repeat the WM's custody, replay and epoch rules for a single
record, so it adds nothing.

### Records and submission

The envelope and custody rules are the WM file rules. The header holds total
bytes, API version, kind, epoch, submission ID and event sequence. A
submission ID rises strictly within an attach. `Submitted` records custody
only, and the semantic outcome follows as its own event. An identical submit
before acknowledgement returns success without re-enqueueing, and replay at or
below the watermark is `EALREADY`. A submit refused with `EAGAIN` has
transferred nothing.

Candidate Begin/Chunk/End collapse into one complete record, which stays
within `max_candidate_bytes` (8192 bytes in the Limits contract). As in the WM contract, each attach has one
candidate buffer, and `submit` refers to that attach's staged candidate. The
buffer therefore needs no more than the largest control record, not the WM's
1 MiB. The shell transaction cap is independently fixed at 64 KiB per attach
transaction buffer; it is not derived from the socket's frame limit.

### Reusable transaction writer

Accepted by niltempus on October 17, 2026 under
[the reusable-writer decision](notes/decisions/7mls2e2q-reuse-a-shell-transaction-writer-without-changing-custody.md).
Implementation and performance qualification are separate from this acceptance.

`transaction-reuse` is an optional transport extension. It uses the existing
record, `submit` and `ack` formats and grants no new role capability. The API
line, record version and role revisions are unchanged. Clients finish the
ordinary negotiation and its covering ACK before probing this node. Only
`ENOENT` from that lookup selects the legacy `transaction` lifecycle; this is
equivalent transport semantics, not a capability downgrade. Once the node is
found, an open, authority or protocol error must not select another path.

Opening claims one unique writer token in the attach's epoch. A live reusable
writer excludes legacy and reusable opens even while idle. A reusable open
also returns `EBUSY` while legacy staging or accepted custody exists. Expired
or released tokens hold no reservation and cannot affect a successor.
As with `transaction`, open requires read/write access and refuses append and
truncate. A `submit` write targets the single live assembly on either path.

The writer has five states:

- **Idle:** reads return EOF and size is zero. A valid nonempty write at offset
  zero begins assembly. Invalid initial writes change nothing. An empty write
  at offset zero succeeds without beginning assembly or starting a deadline;
  other initial offsets return `EINVAL`.
- **Assembling:** the legacy append, identical-range retry, declared-length and
  assembly-deadline rules apply. Complete record execution still precedes submit;
  the queued-write amendment permits overlapping their replies.
- **AwaitAck:** successful submit moves the bytes into immutable accepted
  custody. They remain readable until the covering ACK. Every write, including
  an empty write, returns `EBUSY` without changing bytes. Identical submit retry,
  `EALREADY`, `EAGAIN`, journal capacity and semantic outcomes keep their existing
  meanings. The covering ACK returns only the matching live writer to Idle.
- **Refused:** a definitive submit refusal retains the assembly for reads.
  Writes return `EBUSY`; the assembly deadline continues until clunk or expiry.
  A decoded, current-epoch submit returns the retained refusal errno.
- **Fenced:** assembly expiry, revocation, disconnect or epoch replacement
  permanently invalidates the token. Reads and writes return `ESTALE`. A new
  attach inherits neither assembly nor accepted state from the old connection.

No rearm request is needed. A client may queue the covering ACK followed by
the next offset-zero record write on the same connection. The server processes
them in wire order; an ACK that does not release the live submission leaves
the following write refused with `EBUSY`. A rejected ACK never authorizes work.

One record buffer moves between these states, bounded by the same `STAGING`
limits as legacy transactions (`SHELL_FILE_MAX_TRANSACTION_BYTES`, currently
64 KiB). Capacity is reserved at open under the existing transaction allowance,
not to an unbounded cache. ACK may recycle that capacity; clunk, expiry and
teardown release it. Idle time does not expire a writer; the existing assembly
deadline begins with the first nonempty byte and never renews on retries.

Malformed submit bytes and foreign-epoch submit records leave assembly unchanged
and submittable; they return `EINVAL` and `ESTALE`, respectively. `EAGAIN`
preserves assembly for retry. Journal sequence or offset exhaustion returns
`ENOSPC` without custody and is definitive. A definitive submit refusal retains the
bytes for diagnosis until clunk or expiry, as the legacy path does. SDKs clunk
that refused assembly before opening a fresh writer for later work. Clunk
before submit cancels assembly; after submit it cannot undo custody or release
accepted replay bytes before the covering ACK or connection teardown. A late
clunk cannot cancel a successor token. Metadata identifies only the held token:
a fenced token cannot reveal a successor's size or contents.

Resource settlement and slot release are independent of the transaction
writer. Both SDKs use the same transaction custody and recovery rules.

### Queued shell writes

Accepted by niltempus on October 17, 2026 under
[the bounded-pipelining decision](notes/decisions/s5msyyv2-pipeline-shell-writes-with-bounded-recovery-and-unchanged-custody.md).
SDK implementation and performance qualification remain pending. The prepared
reusable-writer capture precedes implementation of this amendment.

#### Final record fragment and submit

A client may queue its final transaction-record Twrite and submit Twrite in
that order on one connection, with distinct tags, without awaiting the final
record reply. All earlier fragments must have complete successful replies.
Setup, negotiation, covering ACK and single-live-transaction barriers remain.
Use fresh legacy staging or a reusable writer rearmed after its covering ACK;
this rule does not permit uncertain replay.

The export executes these requests in wire order. Custody begins only at the
existing submit acceptance point. Absent or incomplete assembly cannot gain
custody. Existing errno precedence remains: accepted/replay checks and inbound
EAGAIN can precede missing-staging ESTALE or length EINVAL. Clients reconcile
both replies and any matching Submitted before applying submit retry policy.

After a short or refused final record write, stop issuing that transaction and
consume its queued submit response. Do not retry an incomplete assembly because
submit answered EAGAIN. Preserve existing failed-record behavior. An unexpected
successful submit or matching Submitted is authoritative custody: retain it,
suppress replay and fail the connection. Submitted may precede Rwrite(submit).
Unknown custody applies only where neither an event nor an authoritative reply
established the outcome. After a successful record write, ordinary submit
EAGAIN/backoff, identical retry and terminal rules continue unchanged.

#### Bounded pixel window

The old byte-write window and its partial-write recovery rules applied
to retired upload files. They do not authorize pixel writes on revision 10.

### Resource staging without client-created files

After authenticated attach and negotiation, wait for ChannelReady with
source kind 4. Register on `owned-ring-v1`, wait for RingAdmitted and
send the descriptor on the image channel. Wait for RingReady before
offering any slot. Fill the slot, publish its generation and offer it.
Leave the slot untouched until SlotReleased. Match the final ResourceStatus
by grant and resource identity. A slot can be reused while a renderer
still holds the accepted resource. Retire that resource separately and
keep reading events until ResourceReleased.

See [pixel ring custody](sophia-owned-ring.md) for layout, bounds,
cancellation and release. A walk to `upload` fails with `ENOENT`.
ResourceBegin and ResourceEnd fail with `EINVAL` before transfer custody.

### Events, snapshots and acknowledgement

The rules are the WM journal's: strictly increasing sequences, byte offsets,
whole records, reads that block at the tail, `EINVAL` past it and `ESTALE`
below the retention floor. Acknowledgement releases transport retention only.

A component journal holds at most 256 records. The terminal reserve is 64
records, equal to `max_control_records`. An ordinary record such as an
`Outputs` announcement can enter only if the resulting journal fits within
192 records and the ordinary byte limit. **All retained records count**
toward those limits, including unacknowledged control records. Content
actions and allocation invalidations are control records and may use the
reserve. Outstanding reservations reduce the room for other control records.
A connection with bit 22 keeps one of those 192 places for a
[label clear](#focused-window-labels-normative).

For a queued response, distinguish three steps.

1. **Admission.** Session takes responsibility for the record in its
   output queue. A control credit covers this obligation. It does not
   guarantee immediate publication.
2. **Publication.** Session drains the queue in order. A blocked `Outputs`
   announcement therefore holds up a credited response behind it. Once
   the journal takes the response, the queue credit is free again. The
   journal retains the record even if a frame transaction defers its
   visibility to readers.
3. **Acknowledgement.** The component frees the journal place by
   acknowledging that sequence or a later one. Reading alone frees
   nothing.

An admitted [ring offer](sophia-owned-ring.md) has reserved places for its
status and slot release. Its status waits its turn in the output queue,
and the slot release follows the status. A refusal at admission writes
both records directly to the journal, in that same order. The component
can therefore receive a stale refusal before the queued `Outputs`
announcement for the new generation.

Byte bounds are derived from the largest Session-to-client record of each role
profile. The file envelope's 32-byte header (as in [WM files](sophia-wm-files.md))
replaces the 24-byte frame header. These file bodies also include an 8-byte
transaction, making the whole record 16 bytes larger than the old frame.
Use the native layouts when sizing the journal. The journal byte
bound is 256 times that record, rounded up to the next power of two and capped at
1 MiB. The terminal reserve is 64 times the largest terminal record. Snapshot
objects are not journal records; their events only name the object.

The journal progress timeout (`journal_ack_progress_timeout`) is 2000 ms,
independent of the socket's peer-write timeout. The clock starts when the
output queue, or an indicator set or catalog that Session still owes,
first finds no room in the journal. An acknowledgement that advances
restarts it. Neither a read, a repeated acknowledgement nor another try by
Session does. It stops when nothing is waiting for room. A visit that
serves no input may start the clock but does not judge the deadline.

Idle time does not count. At 2000 ms or more without progress while
something waits for room, Session closes and revokes the affected
component. Session does not acknowledge on the reader's behalf, overwrite
records or invent outcomes to make room.

### Status

An attached component can open `status` before or after negotiation. It is
listed after `ack`. Older servers may return `ENOENT` on walk. The `api`
line and the binary files are unchanged. Do not attach a second client for
monitoring.

Each open pins one ASCII line of at most 160 bytes, including the final LF.
Fields have exactly this order and one space between them.

```text
sophia-shell-status version=1 epoch=9 selected=none journal_records=0 journal_bytes=0
```

Numbers are unsigned decimal without leading zeros. `epoch` is the nonzero
connection epoch, as in `api`. `selected` is `none` until negotiation
completes, then the selected capability mask, which may be zero.
`journal_records` and `journal_bytes` are occupancy: the unacknowledged
events this attach can read from `events` at the moment of the open, and
their complete encoded bytes, including headers. Credited and unsolicited
records are counted together. A record Session has journaled but not yet
made readable is not counted. The numbers are not remaining credit and do
not say when a stalled reader is closed. The line names no other component,
grant, output or resource, and is the same for every role profile.

Reopen to refresh. The unopened file reports size zero. An open fid reports
the pinned length and reads return EOF at or past it. Reading neither
consumes nor acknowledges an event. The file is mode 0400; a write, create,
truncate or append open is refused with `EACCES`. Revocation fences open
status fids in the same way as other shell files.

### Per-role disclosure bounds

The table gives the feeds for each role family. Revision 10 adds
`owned-ring-v1` only under the root conditions above.

The root names come from the vocabulary above. Snapshot bound is twice the sum of
the disclosed feeds' caps (current plus one pinned older object) plus one
shared 4 MiB build scratch.
Every role below also discloses `transaction-reuse` when the extension is supported.

| Role profile | Root names | Snapshot feeds and caps | Largest S-to-C record (file framing) | Journal bytes | Terminal reserve | Snapshot bound |
| --- | --- | --- | --- | --- | --- | --- |
| Bar (r6) | `api`, `limits`, `events`, `transaction`, `submit`, `ack`, `status`, `outputs`; `indicators` with bit 9; `focused-labels` with bit 22 | outputs 1 KiB; indicators 32 KiB; focused labels 4 KiB | AllocationResult, 200 B (32-byte header + 168-byte body) | 65,536 (256 x 200 = 51,200, rounded) | 12,800 | 4,261,888; add 8,192 with bit 22 |
| Launcher (r7) | `api`, `limits`, `events`, `transaction`, `submit`, `ack`, `status`, `outputs`, `catalog` | outputs 1 KiB; catalog 4 MiB | NativeInput, 430 B (32-byte header + 398-byte body) | 131,072 (256 x 430 = 110,080, rounded) | 27,520 | 12,584,960 |
| Dock (r8) | `api`, `limits`, `events`, `transaction`, `submit`, `ack`, `status`, `outputs`, `catalog` | outputs 1 KiB; catalog 4 MiB with r8 identities | AllocationResult, 200 B | 65,536 | 12,800 | 12,584,960 |
| Descriptor (r1-r8) | `api`, `limits`, `events`, `transaction`, `submit`, `ack`, `status`; selected `descriptors`, `tabs`, `shortcuts`, `catalog`, `indicators` feeds | descriptors 4 KiB; tabs 1 MiB; shortcuts 128 KiB; catalog 4 MiB; indicators 32 KiB | LauncherRequest, 352 B | 131,072 (256 x 352 = 90,112, rounded) | 22,528 | 6,561,792 with descriptors, tabs and shortcuts; add 8,388,608 for catalog and 65,536 for indicators |

All rows use native file record sizes. Descriptor feed disclosure, selected-feed
accounting and combined descriptor/content grants follow
[the descriptor contract](sophia-shell-descriptors.md). Snapshot objects do not
consume journal bytes. The descriptor terminal reserve uses its largest event,
LauncherRequest, conservatively exceeding the actual terminal-record size.

Note: The component bar's inert bit 0 discloses no descriptor, tab, or shortcut feed.

Catalog objects can exceed the WM's 1 MiB snapshot bound: 4096 entries with
128-byte labels and 256-byte keywords. Content actions, focus revocation, input-lease
loss and allocation invalidation remain local Session transitions. They never wait
for a reader's acknowledgement credit.

### Record kinds and correlation (t252)

The byte layouts are in
[`sophia-shell-files-v1.kdl`](../protocol/sophia-shell-files-v1.kdl) and
`sophia_protocol::shell_files`. The kind table is closed, and it grows only with
the operations t252 implements:

| Class | Kinds |
| --- | --- |
| Object | `Limits` 1, `Outputs` 2 |
| Event | `Negotiated` 16, `Refused` 17, `Submitted` 18, `ObjectPublished` 19, `AllocationResult` 32, `ResourceStatus` 33, `ResourceReleased` 34, `CandidateOutcome` 35, `FramePermit` 36, `Action` 37 |
| Candidate | `Negotiate` 256, `AllocationRequest` 257, `ResourceBegin` 258, `ResourceEnd` 259, `ResourceCancel` 260, `ResourceRetire` 261, `Candidate` 262, `FrameDemand` 263, `FrameDemandCancel` 264, `ActionAck` 265 |

As in the WM contract, the header never carries a domain identity: events
have submission ID zero. A content record's body starts with its nonzero
transaction ID, followed by the existing `sophia_shell_v1` payload bytes of the
same record, so every existing record check applies unchanged. The owner's
event for that transaction carries the same ID back. The transaction ID is the
domain correlation, independent of the submission ID, which records custody
only.

Output facts are the `outputs` object (at most 1 KiB: sixteen outputs fit),
not a journal event. Each publication gets a fresh qid and is announced by one
`ObjectPublished` event carrying the object kind, the facts generation and
that qid; the object and its announcement commit together, and the event's
journal room is checked before a qid is spent. Opening `outputs` pins the
current object; a second open on the same attach is `EBUSY`, and a pinned
read never changes while newer objects are published.

Kinds 258 and 259 retain their numeric assignments and historical
layouts. They cannot start or finish a revision 10 transfer.

Candidates, pacing and content actions follow the same pattern.
`FrameDemand`, `FrameDemandCancel` and `ActionAck` are submitted records, and
`FramePermit`, `CandidateOutcome` and `Action` are events. Each is its
transaction ID followed by the record's value. A `Candidate` record is one
whole candidate: the transaction ID, the candidate header (grant, candidate
generation, output, facts generation, pacing permit, interaction generation),
the surface, placement and target counts as `u16` with one reserved `u16`, then
the rows. There are no chunk ordinals and no repeated counts or identities. The
record is at most 8192 bytes, header included; a candidate at the prototype
maxima (8 surfaces, 32 placements, 64 targets) fits. The candidate owner
receives Begin, Chunk and End in that order, so the permit, assembly, deadline
and outcome rules are the socket path's, unchanged. A record that is
malformed, or whose parts the value validators refuse (layout, counts,
reserved bytes, identities, per-row fields, rectangle arithmetic), is refused
at `submit` with `EINVAL`, and nothing reaches the owner. Rules that need
the owner's state or the whole candidate (target triple uniqueness,
overlapping bounds, targets inside their surface, current permits,
generations and slots) are the owner's; their outcomes are in "Negotiation
and pacing outcomes" and "Role family outcomes".

### Role family kinds (t252 B5, draft)

The launcher, dock and bar families follow the same rule: whole typed values,
no transfer shapes. Kind numbers are reserved here before implementation:

| Class | Kind | Replaces | Value |
| --- | --- | --- | --- |
| Object | `Catalog` 3 | 114-116 transfer, and 202 identities for r8 | The whole application catalog; for the dock, each entry with its r8 identity. Cap 4 MiB |
| Object | `Indicators` 4 | 181-184 transfer | The whole indicator snapshot: active output, output statuses, indicators. Cap 32 KiB |
| Object | `FocusedLabels` 8 | None; new | One optional label for each current output. Cap 4 KiB |
| Event | `NativeOpening` 38 | 187 | Opening, catalog generation, state revision |
| Event | `NativeFocus` 39 | 191 | The focus lease binding, minted only after an actual Presented |
| Event | `NativeFocusRevoked` 40 | 192 | Binding and reason |
| Event | `NativeInput` 41 | 193 | Semantic input event with its text |
| Event | `NativeActivationOutcome` 42 | 196 | Activation, status and reason; admitted means a queue slot only |
| Event | `NativeClosed` 43 | 197 | Opening and reason |
| Event | `CatalogActivationOutcome` 44 | 201 | Activation, status and reason |
| Event | `IndicatorActivationOutcome` 45 | 186 | The exact activation echo, status and reason |
| Event | `WheelSteps` 59 | None; new | Whole wheel steps over one presented target |
| Candidate | `NativeAllocationRequest` 266 | 188 | Parentless allocation, no reservation |
| Candidate | `NativeCandidate` 267 | 189, 190 and 174 | A whole candidate plus opening, catalog generation, state revision, selection and rows |
| Candidate | `NativeInputAck` 268 | 194 | Event and disposition |
| Candidate | `NativeActivate` 269 | 195 | Event, cause and slot |
| Candidate | `CatalogCandidate` 270 | 198, 199 and 174 | A whole candidate plus the catalog generation it presents |
| Candidate | `CatalogActivate` 271 | 200 | The content action and catalog generation, never a command |
| Candidate | `IndicatorActivate` 272 | 185 | Snapshot generation, output, indicator, action and event |
| Candidate | `IndicatorStep` 282 | None; new | Asks for the one step a `WheelSteps` event allows |

**Owner handoff.** These families are frame-shaped above the wire today, so
B5 moves the seam up to typed values on both sides of the transport:

- Session stops encoding frames for component roles. Indicator snapshots and
  application catalogs, plain or with r8 identities, reach the transport as
  typed values through `publish_indicators` and `publish_catalog`. Session no
  longer builds frames and hands them to `send_async`
  (`metadata_shell/indicators.rs`, the catalog paths in
  `metadata_shell/launcher.rs` and `application_catalog/publication.rs`).
- The transport's owner paths hand typed records to one queue call per wire,
  not raw socket frames through `output.push`:
  - native launcher: opening, focus, focus revocation, input, activation
    outcome and close;
  - catalog activation outcomes;
  - indicator activation outcomes.

  The socket wire encodes frames, including the multi-frame catalog and
  indicator transfers, and the file wire encodes events or publishes objects.
- Inbound, the file export decodes the new candidate kinds into typed
  submissions: native and catalog candidates as whole values, input acks,
  activations and indicator activations. The existing owner calls
  (`take_native_launcher_input_ack`, `take_catalog_request`,
  `take_indicator_request` and the candidate services) read them from the typed
  queue exactly as they read decoded frames today.
- Response credit is charged per record by kind, not in socket-frame bytes, and
  each wire enforces its own byte bounds. This removes the socket-shaped
  charge the file wire inherited in B4.

The descriptor profile carries its feeds and owner records as native objects,
events and candidates. Its admission, exact values, semantic refusals and
presentation rules are specified in [descriptor shell files](sophia-shell-descriptors.md).
Its seventeen kinds and twenty-four body/prefix/row layouts are included in
`sophia-shell-files-v1.kdl`. Session selects this role before negotiation;
capability bit 0 on an ordinary content component grants no descriptor authority.

Objects are published as `outputs` is: fits-then-qid-then-announce, pinned on
open, `EBUSY` for a second pin, a fresh qid whenever the bytes change. Each
owner hands its records to the wire as typed values; no owner queues a socket
frame on a file-wire component.

### Negotiation and pacing outcomes (normative)

These are the observable outcomes a client and the independent oracle rely
on. Layouts are in the KDL; this section fixes which records appear.

**Negotiation.** A Negotiate record is judged against the role profile Session
fixed before the peer connected.
- Accepted: one `Negotiated` event. For the component content profile the
  selected revision is min(maximum, 6) for any offer with
  1 <= minimum <= maximum and minimum <= 6. Content bits (7, and 8 with 7) are
  grantable only when the selected revision is at least 5. The capabilities
  are bit 0 (required in every offer), work-area reservation, the granted
  content bits, and the indicator bits only when requested at revision 6. `limits_published` is 1
  and the `limits` object is readable once the event is visible.
- Accepted (native launcher, r7): one `Negotiated` event with
  `selected_revision`=7 for any offer with minimum <= 7 <= maximum (any other
  offer is not served at all; see below). `required_capabilities` must equal
  exactly bits 5, 7, 8 and 11 (application catalog, content surface, content
  discrete input, native launcher) -- not a superset or subset -- and the
  granted `capabilities` echo that same exact mask.
- Accepted (persistent catalog, r8): one `Negotiated` event with
  `selected_revision`=8 for any offer with minimum <= 8 <= maximum.
  `required_capabilities` must equal exactly bits 1, 5, 7, 8 and 12
  (work-area reservation, application catalog, content surface, content
  discrete input, persistent catalog); the granted `capabilities` echo that
  same exact mask.
- Refused by content policy: one `Refused` event, then revocation. Reason 1
  (permission denied) when the operator denied content, with
  `denied_capabilities` the requested content bits (or only bit 8 when just
  discrete input is denied); reason 4 (unavailable) when content is
  unavailable or its budget cannot be admitted. For r7 and r8,
  `denied_capabilities` is instead the whole exact mask above, never a
  partial one: reason 4 when content is unavailable, reason 1 otherwise
  (denied outright, or granted without discrete input).
- An offer the profile cannot serve at all (minimum revision 0 or above the
  profile's maximum, minimum above maximum, bit 0 missing, discrete input
  without surface, or a required bit the profile cannot grant) ends the attach
  without a `Refused` event: the peer observes the export's revocation.
  Reasons 2 and 3 are reserved and not used by this version. For r7 and r8,
  the same "ends the attach" outcome (no `Refused` event) also covers: a
  revision window that does not include the exact fixed revision;
  `required_capabilities` other than the exact mask above; reaching
  negotiation with no content limits already reserved for this connection;
  and reserved limits whose grant names a different connection epoch.
- A second `Negotiate` submit after one was accepted fails with `EALREADY`;
  any content record before negotiation fails with `EACCES`. Neither is
  journaled.

**Pacing.**
- A `FrameDemand` that the candidate owner can serve yields a `FramePermit`
  with state 1, the permit, `ttl_ms` <= 250 and reason 0.
- A permit that expires unconsumed yields `FramePermit` state 2, reason 6
  (timeout).
- `FrameDemandCancel` naming the standing demand (permit_id 0) or its
  unconsumed permit yields `FramePermit` state 3, reason 11 (cancelled), with
  the same demand_id and the cancelled permit_id (0 when only the demand was
  standing). A cancel that names no current demand or permit is a stale
  record: the component's authority is revoked and nothing is journaled for it.
- A new permit for an output supersedes that output's pending, not yet
  submitted candidate: `CandidateOutcome` kind 4, reason 10 (superseded).
- While the lock cover is installed, Session rejects complete panel and dock
  candidates awaiting renderer submission with `CandidateOutcome` kind 3,
  reason 11 (Cancelled). The grant stays live. A submitted frame still needs
  its own renderer result. Cancellation changes neither the presented targets
  nor the work area. Release ordinary resources through the usual retirement
  request. On a frame stream the terminal returns credit and the owner
  releases the cancelled frame's private copy. Its predecessor stays current.
  Source settlement and resource release are independent.
- Lock withdraws every popout. Session invalidates its allocation with
  `AllocationLost` after withdrawal and refuses new popout requests while
  the cover is installed. Unlock restores the bar without its popout.
  A separately accepted image retains its ordinary retirement obligation.
- An opening launcher withdraws every popout in the same way, without waiting
  for its owner. Session refuses new popout requests until that launcher has
  closed. The popout does not return when it closes.
- While Session is withdrawing a popout, it rejects a complete candidate that
  still shows it with `CandidateOutcome` kind 3, reason 11 (Cancelled). The
  grant stays live.
- A press outside a popout dismisses it wherever the press lands: on an
  application, on another component, on the popout's own bar, or on another
  output. The press is consumed and activates nothing else.
- When unlock restores the same candidate, its original `Presented` epoch
  still identifies it. The client receives no second outcome. A fresh
  click can use that epoch without a repaint from the client. A press
  that began before the cover cannot activate a target after unlock.
- A `Candidate` whose `pacing_permit` is not the output's current unconsumed
  permit (missing, wrong, cancelled or expired) is a stale record, handled
  like the stale cancel above: it gets `Submitted` custody, no
  `CandidateOutcome`, and the component's authority is revoked. (Open product
  question, not a transport rule: whether a refused permit should instead
  yield `CandidateOutcome` rejected with reason 1 on both wires.)

### Role family outcomes (normative)

These are the observable outcomes for the native launcher (r7), persistent
catalog (r8) and view indicator (r6) families: which record, status and
reason a client sees for each negative case. Per-record field layouts and
byte-level rules are in the KDL; this section fixes lifecycle behaviour that
spans several records. `reason` values are the shared `ContentReason` codes
used throughout this contract (1 Stale, 2 Budget, 3 Malformed, 4
Unauthorized, ... 12 Revoked) unless noted otherwise.

**Native launcher activation (`NativeActivate` to `NativeActivationOutcome`).**
An activation is checked against the connection's current focus binding,
state revision, published catalog and (for a keyboard cause) outstanding
Accept receipt, in that order; the first failure decides the outcome.

| Status | Reason | Trigger |
| --- | --- | --- |
| 1 Admitted | 0 | Every check passes and the launch queue admits it. Admission is queue ownership only, not application startup. |
| 2 Stale | 1 | The binding does not match the current focus exactly (any field, including one already superseded by a later `NativeFocus`); the named `state_revision` does not equal the connection's current state revision (a query `NativeInput` since the binding was observed disarms an activation issued against the older revision); the catalog generation or connection epoch does not match; for `cause`=1 (keyboard), no matching Accept receipt remains eligible within `action_ack_timeout_ms`, or `slot` is not the presented candidate's `selected` slot; or the activation reaches the connection after `NativeClosed` for that opening (no Presented candidate remains). |
| 3 Unknown | 3 | `slot` is absent from the current catalog. |
| 4 Unauthorized | 4 | `slot` is present but not `available`, or not among the presented candidate's displayed rows. |
| 5 Capacity | 2 | Every check above passes but the launch queue itself refuses for capacity. |

A `NativeActivate` is never accepted "before a Presented candidate" or
"without a focus lease" as a distinct case: both collapse into Stale above,
because `native_launcher_focus()` is `None` until an actual Presented
mints a `NativeFocus`, so the binding-match check already fails.

**Native launcher input acknowledgement (`NativeInputAck`).** The
`disposition` a client declares is not itself checked; the session instead
checks whether the named `event` has an outstanding, not yet acknowledged
receipt. If it does, the receipt is retired (a non-Accept receipt regardless
of the declared disposition; an Accept receipt keeps the declared value,
which does not by itself affect activation eligibility above). If it does
not -- unknown, already acknowledged, or from an opening `NativeClosed` has
since cleared -- the ack is consumed with no reply and no other effect:
there is no outcome record for a stale `NativeInputAck`.

An Accept receipt remains eligible after its acknowledgement, regardless of
disposition, until its activation has been attempted, its eligibility deadline
passes, or its binding/opening is invalidated. Ack and activation may arrive in
either order. A receipt cannot authorize a second attempt. Local atomic queue
admission of both records does not make their server custody or effects atomic.

**Native and persistent-catalog candidates.** Most of a `NativeCandidate`'s
structure is a value-validator rule the decoder checks, on both wires,
before the record reaches the owner at all: exactly one surface, at least
one placement, `target_count` equal to `row_count`, every displayed
`NativeCandidateRow.slot` distinct and in range, and `selected` a member of
the displayed rows (or 0 when there are none). A record violating any of
these is refused at `submit` with `EINVAL`; nothing is journaled, not even
`Submitted`. A `CatalogCandidate`'s decoder checks only that every provided
surface has role=1 (panel); it does not check the surface or placement
*count*, so `surface_count` exactly 1 and `placement_count` at least 1 are
the persistent-catalog candidate owner's to enforce instead, once
`Submitted` custody has already transferred.

Everything else here needs live connection state the decoder does not have,
so only the owner judges it, after custody has transferred. A
`NativeCandidate` or `CatalogCandidate` naming a stale `catalog_generation`
(or, for the native launcher, a stale `opening` or `state_revision`) is
refused with `CandidateOutcome` kind 3 (Rejected), reason 1 (Stale). The
following are refused with the same kind 3, reason 3 (Malformed) instead: a
`CatalogCandidate`'s surface- or placement-count violation above; a
displayed row (native) or target action naming a catalog slot that is not
currently present and `available` in the connection's live catalog; and,
for either family, a duplicate (`target_id`, `target_generation`,
`action_id`) triple or an overlapping bounds rectangle on the same surface
among that record's targets -- the base `Candidate` rules, which the
decoder never checks either. A `NativeCandidate` or `CatalogCandidate`
whose `pacing_permit` is not the output's current unconsumed permit follows
the base `Candidate` pacing rule above instead: `Submitted` custody only, no
`CandidateOutcome`, and the component's authority is revoked. None of these
cases reach `NativeFocus`, an activation owner or the launch queue.

The preceding outcomes describe candidate validation before renderer submission.
There is also a revalidation when a pending native candidate is taken for
renderer submission: facts generation, interaction generation, opening, catalog
generation, state revision and allocation binding must still match. A mismatch
returns an owner error; current Session terminates the component and revokes its
grant. That path does not promise a Rejected outcome. These different stale-work
results remain a role-outcome consistency question (t262).

**Persistent catalog activation (`CatalogActivate` to
`CatalogActivationOutcome`).** `reason` is always 0 here regardless of
`status`, unlike the native launcher above; only `status` varies.

| Status | Trigger |
| --- | --- |
| 1 Admitted | The wrapped action's `event_id` is a live, already-issued one; `catalog_generation` and the grant's connection epoch match the currently published catalog exactly; a matching, still-awaiting, not cancelled, not expired ledger entry exists for that exact action; that entry's target is still part of the currently Presented candidate (activation is accepted only against the Presented target); `action_id` names a slot present in the current publication; and the launch queue admits it. |
| 2 Stale | Any eligibility check above (other than the slot lookup) fails. |
| 4 Unauthorized | `action_id` names a slot absent from the current publication, or the launch queue itself refuses as unauthorized. |
| 5 Capacity | Every eligibility check passes but the launch queue refuses for capacity. |

Status 3 (Unknown) is never produced for `CatalogActivationOutcome` in the
current code; an unrecognized slot is Unauthorized (4) here, where the
native launcher's analogous case above is Unknown (3).

**Indicator activation (`IndicatorActivate` to
`IndicatorActivationOutcome`).**

| Status | Reason | Trigger |
| --- | --- | --- |
| 0 Accepted | 0 | Session is unlocked and the request passes the interval check below. The connection epoch and generation match the last published snapshot. The output, indicator and nonzero action match one entry. The event passes the direct ID check or the ordinary linked-action check, and the WM admits the action. |
| 1 Stale | 0 | The lock has started and unlock has yet to take effect, including during draining, or a direct request was accepted outside the currently open interval. This takes precedence over the other checks. |
| 1 Stale | 0 | No snapshot has ever been published, or the named `connection_epoch`/`snapshot_generation` do not match the one last published. |
| 1 Stale | 0 | Ordinary input disabled: otherwise eligible, but `event_id` does not exceed the connection's high-water mark. |
| 1 Stale | 1 | Ordinary input enabled: `indicator_admission` finds no linked, still-awaiting action for the named `event_id` -- it is 0 or exceeds every event this connection has ever issued; no action with that `event_id` remains on the ledger (already collected once fully settled, or it was never an indicator-family action, e.g. a native-launcher or persistent-catalog action's `event_id`); its `action_ack_timeout_ms` deadline has passed; it was issued under a different `connection_epoch`; the WM has already recorded a decision for it (admitted or rejected), even though not yet acknowledged; or its own `output`/`indicator`/`action` differs from the ones named in this activation. Or, in either mode, the WM admission reports a duplicate. |
| 2 Unknown | 0 | No published `IndicatorEntry` matches the named (`output`, `indicator`, `action`) triple. |
| 2 Unknown | 2 | Otherwise-eligible, but the downstream admission step refuses for capacity. This family has no dedicated Capacity status; a capacity refusal is folded into Unknown/Budget here. |
| 3 Unauthorized | 0 | A matching `IndicatorEntry` exists but its `action` is 0 (published but not activatable). |

**Direct activation and lock.** With `INDICATOR_ACTIVATION` negotiated
and ordinary input disabled, each connection numbers its sets from 1. Clients echo
the number from the current connection. It can differ from the WM's
generation. A change only to the active output may reuse the number.
A new interval always gets a fresh number. Exhaustion ends the
connection.

The first set published while unlocked opens an interval. Locking
ends it, even if Session unlocks before the next service pass.
Indicators may still change while locked. After unlock Session opens
the next interval only when it commits a fresh set and its announcement
together. The contents may be unchanged. If the journal is full, Session retries
on a later pass. The journal progress timeout covers the owed set.

Session records the interval when it accepts a direct submission.
Acceptance and admission must fall in the same open interval. An
identical retry of an accepted submission keeps its original interval.
A set published while locked does not open an interval.

The direct event ID high-water mark starts at zero. Session raises it to
the greater of its current value and the request's event ID on any lock
or interval refusal, whatever snapshot the request named. It also raises
it when a request passes every check before WM admission, even if the WM
then refuses it. Other refusals leave it unchanged. After a lock or
interval refusal, read the new set and submit a fresh request with an ID
above the high-water mark.

A request still unread when that set commits can be accepted
in the new interval, even if the client predicted the number before
unlock. Session cannot determine the client's send time.

With ordinary input, lock revokes pending actions. A fresh action after
unlock can use the current set without a forced publication. In either
mode the lock leaves the grant unchanged. Retrying an outcome never
repeats WM admission.

### Workspace wheel (normative)

A bar with bit 21 can turn wheel movement over an indicator into one WM action.
The bit is denied by default. It requires bits 7, 8, 9 and 10 and
`workspace-wheel #true` on that component. It is available only when exactly
revision 10 is selected. Every other role and revision is refused.

**Event.** `WheelSteps` names the exact presented target under the pointer and
a signed count of whole vertical steps, from -16 to 16 and never 0. Positive
means next. It carries no coordinates, raw deltas, device or seat. Horizontal
movement sends nothing. Its `event_id` comes from the same counter as
`Action`. It is a control record.

**One at a time.** Session holds at most one unacknowledged `WheelSteps` for
each connection. It sends no other until that one is acknowledged and any
action it caused has settled. Movement in the meantime stays in a count bounded
at 16 steps. Session sends the event only if a click's records would still fit.

**Step.** The bar may answer with one `IndicatorStep` before its `ActionAck`.
The request names the grant, the event and the indicator snapshot the bar is
showing. It names no indicator, action or direction; Session takes those from
the event. One event causes at most one action, whatever its count.

**Acknowledgement.** Every `WheelSteps` needs an `ActionAck` with the same
identity and disposition 1 (Consumed) or 2 (Stale). A late one still frees the
place. A step after the acknowledgement is Stale.

**Outcome.** Every `IndicatorStep` within the connection's grant gets one
`IndicatorActivationOutcome` with its transaction, connection epoch, snapshot
generation and event ID. A wrong grant is fatal, as for `ActionAck`.

| Status | Reason | Trigger |
| --- | --- | --- |
| 0 Accepted | 0 | The WM admitted the action. |
| 1 Stale | 0 | The event is unknown, already answered or acknowledged, or older than `action_ack_timeout_ms`. |
| 1 Stale | 0 | The snapshot or WM connection changed, the target is no longer presented in the same place, or its indicator no longer offers the target's action. |
| 1 Stale | 0 | Session is locked, or a lock, button press or other barrier came after the event. |
| 2 Unknown | 2 | WM admission refused for capacity. |
| 3 Unauthorized | 0 | The WM offers no step in that direction for that indicator, or the step's action is not one that a published indicator on that output offers. |

Session never retries a refused step or aims it at a newer snapshot. It never
works out an order from slots, state bits or labels. While locked it sends no
`WheelSteps`.

### Focused-window labels (normative)

A bar with bit 22 can read `focused-labels`. The bit is denied by default. It
requires bits 7 and 9 and `focused-label "class"` on that component. It is
available only when exactly revision 10 is selected. Every other role and
revision refuses it. The grant and setting are fixed for the connection.
Withdrawing them ends the connection.

**Content.** A publication is a *set* or a *clear*. A set has exactly one row for
each output in the newest `Outputs` object announced on this connection, in the
same order and with the same output generations. A clear has no rows. An output
with no row has no label. A present label is the application class of the window
focused on that output. It is never the window title. A label is present only
while all of these hold:

- the output has a committed focused window that can still receive input;
- the metadata broker holds a current descriptor for that window; and
- the broker's current rule for that window is `ClassOnly`.

The `None` rule always gives an absent label. `Full` also gives an absent
label, because its descriptor text can be a title. Text that fails this
contract's text rule is absent. An absent label does not say why. The object
carries no window identity, list, icon, trust level or action, and a window
change that leaves every row equal is not published.

**Publication.** Each object replaces the previous one completely. `generation`
starts at 1 on each connection and increases by one with each publication, set
or clear. Nothing is published during a lock.

- Session publishes a *set* when the rows differ from the last published rows,
  every earlier `FocusedLabels` announcement on this connection has been
  acknowledged, no queued record or output facts are waiting to be journaled,
  and the journal has ordinary room. After a clear it also waits until some
  output has a label. Changes made meanwhile are not queued. Session reads the
  facts again when it can publish.
- Session publishes a *clear* in the first service pass in which it finds that a
  published label is no longer current and it cannot publish a set. This
  includes loss of focus, input eligibility, descriptor or disclosure, a changed
  class and a removed output. A clear does not wait for an acknowledgement or
  for queued records. At most one clear is unacknowledged. Until it is
  acknowledged, Session publishes no other label object.

**Room for a clear.** On a connection with bit 22, one record and 56 bytes of
the ordinary journal room are kept for the announcement of a clear, except while
a clear is unacknowledged. Ordinary records are then limited to 191. The
terminal reserve and the journal's total bounds are unchanged. This guarantees
room for one clear. It does not increase the room for any other record.

**Order.** A clear may be announced before records that were already waiting to
be journaled, including `Outputs`. Those records keep their order and take later
sequences. A client must not infer from a clear that an earlier request was
answered or that the outputs changed.

A client must fetch the newest announced object and acknowledge as usual. It
does not need to read an object that a newer one has replaced. Acknowledgement
releases records only. It does not confirm that a label was read or drawn, and
Session cannot tell when a client has stopped showing one. The
[journal acknowledgement limit](#events-snapshots-and-acknowledgement) applies
unchanged. A clear does not restart it.

**Opening.** `focused-labels` gives `EAGAIN` only before the first publication on
a connection. After that a fresh open always returns the newest published
object. Once a clear is published, a fresh open cannot return the old label.
The generation inside the object is authoritative, because an open can return
a newer object than the announcement being handled.

**Pinned files.** A file opened earlier keeps its exact bytes through a clear, a
later set and a lock. Session cannot withdraw those bytes or pixels the client
has already drawn. Only the end of the connection invalidates the file. While
it is open, a second open on the same attach gives `EBUSY`, so a client must
close it to read the clear.

**Lock.** From the start of locking until unlock completes, Session publishes
neither sets nor clears, including during shutdown and output changes. If a
label stops being current during a lock, the object published before the lock
can still be opened until unlock. After unlock the rules above apply at once to
the current facts. A component that connects during a lock gets `EAGAIN` until
Session publishes after unlock. This rule covers `focused-labels` only.
`indicators` can still change during a lock.

### Native launcher lifecycle and clocks (normative)

These rules describe the current production Session. Runtime fixtures may
supply different owner contexts; such a fixture does not establish a different
production value or clock domain. No additional authority is inferred from
client receipt time, an object read, or local queue admission.

**Catalog and facts.** Production Session publishes one native catalog per
grant, at generation 1. It does not republish that catalog during an opening.
There is therefore no supported transition in which an existing opening adopts
a new catalog generation. A client observing that situation must disarm new
candidates and activations for the old generation; it can continue acknowledging
input while awaiting close or termination. An arbitrary runtime fixture that
republishes a catalog is not evidence that production Session supports it.

Session advances `facts_generation` when output facts change, including a change
to the admitted image-channel import-format set. An unchanged set does not
advance the generation. Publish the new image-formats snapshot before the
Outputs announcement; its formats generation equals `facts_generation`.
The Outputs object
and its ObjectPublished announcement carry that same generation. A candidate
must name the Session's current facts when validated and when taken for renderer
submission. Fetch the facts used to build the candidate, and disarm that local
scene when a newer Outputs announcement arrives. This reduces stale work but
does not eliminate a race with a later server update. The announcement does not
reserve that generation for the client.

A format-only change therefore requires components to fetch current facts and
rebuild/resubmit candidates. This is the accepted topology cost of the
[image-channel contract](sophia-image-channel.md); current byte-only production
does not yet publish import formats. Old open snapshots remain immutable.

Production Session supplies `interaction_generation` **1** to the native and
ordinary shell candidate owners. It is not client-selected authority and is not
a counter the client may advance. The codec's field bound remains nonzero;
owner validation requires equality with the supplied context. Native focus,
input and activation bindings carry the presented candidate's value. A future
policy that changes this value needs a defined way to communicate it first.

**Input and actions.** `NativeInput.issued_mono_usec` uses Session's host
`CLOCK_MONOTONIC` microseconds. An admitted local client using the same clock
domain may compare it with its own clock. The acknowledgement deadline starts
at the later of issuance and the owner's last service timestamp. An unacknowledged
input expires after `action_ack_timeout_ms`; Session closes its opening with
reason 6 (Timeout). An Enter intent held while waiting for the requested revision
to be presented expires after `presentation_timeout_ms`, also closing with
reason 6. Late acknowledgements within the connection's grant after close are
consumed without effect; a wrong-grant acknowledgement is fatal. Using
issuance plus the timeout is an earlier client scheduling deadline; client
receipt time must not restart the server's deadline. Eligibility and expiry are
judged at Session service time. Sending before a local deadline does not
guarantee timely arrival or service.

`Action.kind` 1 is an invocation, 2 a dismissal, and 3 a cancellation. Kinds 1
and 2 require an exact `ActionAck` with disposition 1 (Consumed) or 2 (Stale).
Kind 3 requires no acknowledgement. A stale, cancelled, unknown or mismatched
action acknowledgement within the connection's grant has no effect; a wrong
grant is fatal. A missing kind-1 acknowledgement produces a kind-3 cancellation
after the deadline. The file codec requires disposition 1/2 for both acknowledged
kinds; the dismissal owner itself does not separately validate that value.
Native pointer activation (`cause` 2)
names the invocation Action's `event_id`, its row slot as `slot`, the current
focus binding and current state revision. It requires the matching eligible
action before its deadline and may name any displayed, available row, not only
the selected row. Native targets use `action_kind` 2 and `action_id` equal to the
row slot. This is distinct from the base ContentTarget profile's reserved kinds.
A keyboard-only SDK convenience layer may omit pointer activation while still
exposing Actions and their acknowledgement obligations.

**Permit time.** `FramePermit.ttl_ms` is the lifetime from the owner's grant-time
sample, not from client receipt. Current Session uses elapsed milliseconds from
its content service's `Instant` origin and samples before polling and servicing
demands in that visit. The timestamp and origin are not transmitted. Neither
receipt plus TTL nor enqueue plus TTL is a guaranteed client-side expiry bound:
the sample can precede ingestion, and queueing and scheduling delays are not
bounded by this protocol. A margin is an advisory scheduling policy only.

The owner expires an unused permit before ingesting later candidates. Expiry
produces FramePermit state 2/reason 6; a candidate subsequently naming it follows
the fatal stale-permit rule above. A client that judges a permit too old locally
must not treat that judgement as a server cancellation or send a speculative
cancel for it. It must wait for authoritative expiry/cancellation before asking
for another permit when it leaves the old permit unused. One standing demand
can wait alongside an outstanding permit or assembling candidate. Session
skips the output until a slot opens. If the output or named allocation is
lost first, the cancellation names permit ID zero. These rules provide no
guarantee that a candidate sent
before a local deadline reaches the owner before expiry. Changing that failure
policy or adding a usable issue timestamp is separate contract work (t262).

**Close and launch admission.** NativeClosed clears presentation, focus and input
authority immediately; it is not a resource-release barrier. Closing rejects
pending allocation proposals as Stale, cancels a standing demand or unused
permit with FramePermit state 3/reason 11, and rejects assembling or pending
candidates with CandidateOutcome kind 3/reason 11. Work already submitted to the
renderer remains with its owner and can still settle. After the old pixels are
removed, Session invalidates the opening's allocations with AllocationResult
status 4/reason 12. Resources retain their normal retire/release lifecycle, and
resource records remain serviceable after close.

A late allocation request, including release, is rejected Stale or ignored if
its request ID has already been processed. A new late candidate for the closed
opening receives a Cancelled outcome; a late demand receives FramePermit state
3/reason 11. Old identifiers can instead be ignored. After reopening, a late
demand is recognized as belonging to the old opening only if it names a
non-current allocation; an output-wide demand (allocation 0) is served as
current. The client must stop using the allocation at close rather than waiting
for its invalidation. Reopening requires a larger opening ID. Once a native
activation is Admitted, focus is disarmed, new input/focus cannot be issued for
that opening, and further activations are Stale. Session then closes it with
reason 11 (Cancelled); admission is still not proof that an application started.

**Identifiers and concurrency.** Within the grant's candidate owner,
`demand_id` must strictly increase across outputs; a non-rising value is a fatal
stale request. `candidate_generation` must strictly increase; a non-rising value
is rejected Stale. Allocation request IDs must strictly increase; a non-rising
value is rejected with AllocationResult status 2/reason 1. A transaction need
only be nonzero; these rules do not require it to be monotonic. Submission IDs
remain a separate strictly increasing attach-scoped sequence.

There is at most one standing demand and one permit/assembly per output. A newer
demand can replace the standing demand; grant consumes the demand and candidate
begin consumes the permit. Every new frame therefore needs a new demand.
FrameDemand reason 3 means withdrawal and takes priority over reason 1 or 2
(dirty or animation work, treated alike). Replacing a standing withdrawal with
reason 1 or 2 is a fatal stale request. Activation responses are serviced one at
a time; each Accept permits one attempt. Input receipt capacity is at most 16 and
at most `max_pending_actions` minus pending pointer-cancellation reservations;
other advertised allocation/candidate limits still apply.
An SDK may choose stricter single-operation bounds as local queue policy.

## Multiple writers, isolation and revocation

Components never share a writer or an export. Admission stays
`authorize_protected_peer` plus the exact-profile negotiation. Because that
evidence is a supervisor declaration, the t133 admission review applies to
every shell export.

`stop()` revokes the export: every held fid and waiting read answers `ESTALE`,
as `WmFiles::revoke` does. The socket then closes. The
retirement-claim settlement gate still precedes restart. Retained epochs (at
most sixteen) drain as they do today.

Revoking a grant removes its pending native catalog launches and withdraws an
admitted native launch whose single execution attempt has not begun
(`revoke_native_catalog_grant`,
`crates/sophia-session/src/session_actions/native_catalog.rs:275-296`). A
returned worker payload may stay alive, but it loses execution authority.
Execution is permitted only by `begin_native_catalog_execution`, which consumes
the one attempt and sets `native_execution_attempted` (:227-246). Once that
flag is set, revocation cannot recall a spawn already begun. The file
transport preserves exactly this and adds no cancel or execute authority of its
own.

Controls to port from `crates/sophia-session/tests/shell_component_connections.rs`:
component impersonation, three-role admission and a foreign grant. Controls to
add for 9P:

- an attach on another component's socket;
- a submit replayed across epochs;
- a stale snapshot object or ring offer after replacement;
- one component's slow reader while the others progress;
- a disconnect with an outstanding offer (staging released,
  referenced storage retained);
- revocation while a candidate is presented.

## File descriptors and GPU

The [image descriptor channel](sophia-image-channel.md) runs beside 9P.
The API continues to advertise `fd_transfer=none`. The October 18
[sealed-memory amendment](notes/decisions/qujwzrdz-admit-shell-content-through-a-negotiated-descriptor-channel-beside-the-9p-wire.md#accepted-amendment--immutable-shared-buffers-october-18-2026)
withdrew byte fallback. Revision 10 replaces the r9 sealed CPU source
with the owned ring. DMA-BUF has separate admission and retirement rules.

## Compatibility and revision skew

| Role | Revision | Client boundary |
| --- | --- | --- |
| Bar | r6 | Standalone desktop SDK content session |
| Native launcher | r7 | Standalone desktop SDK native launcher session |
| Dock | r8 | Standalone desktop SDK persistent catalog session |
| Descriptor | r1-r8 | Standalone desktop SDK descriptor session |

The C and Rust desktop SDKs expose native records over standard 9P2000.L.
Client implementations and their dependency pins belong in their repositories.
The table lists the base profiles. CPU image producers negotiate revision
10 and bit 15 in addition to their role capabilities. Session checks the
base profile before confirming revision 10. Bit 13 is retired. Bit 14
requires an enabled capture build and a configured DMA-BUF source.
See [the image channel](sophia-image-channel.md) for revision-specific
ResourceStatus reasons.
Skew is resolved by revision and capability negotiation, with no wire fallback.
Supervisor replacement starts a fresh process and epoch; reconnect never replays
unsettled submissions.

Every Session shell component uses 9P2000.L. Omitted `transport` selects it;
an explicit `9p2000.L` is accepted and `current-ipc` is refused. A descriptor
component excludes other shell components; the single-shell CLI selectors are
retired. Clients and inherited environment do not choose the server's protocol.
Protected launch supplies only the owner's `SOPHIA_SHELL_9P_SOCKET`, removing
supplied endpoint variables including the retired `SOPHIA_SHELL_SOCKET`.
There is no sniffing or fallback. Components share one `ContentEpochRegistry`;
the transport default neither creates another budget nor changes role grants.

Replacement stops and revokes the old component, retains outstanding retirement
claims and issues a fresh grant and connection epoch. It never migrates a live
grant. Profile reload does not replace the startup component selection. Recovery
to an IPC client requires a verified compatible older release as a whole for the
next login, rather than substitution in a running 9P Session. The default remains
experimental: source retirement does not close the outstanding t250/t252 latency
and physical qualification, or authorize installation.

## Independent clients and evidence

Independent checks include the Go file oracle and the C desktop SDK peer,
implemented separately from the server's Rust codecs. Product integration is
separate evidence in client repositories and desktop tooling. Upload alone (r5)
is not enough; content-profile evidence must also cover the r7 launcher and r8 dock:

- negotiation for each exact profile;
- allocation;
- ring registration, slot offer, cancellation, release and refusal of byte uploads;
- candidates and pacing;
- action acknowledgement;
- r7: native opening, focus lease, semantic input, activation and close;
- r8: catalog snapshot with identities, and catalog activation by generation
  and slot.

The Go oracle's admission is supplied, so that fixture does not prove supervisor
authentication. Protected C descriptor and content peers exercise the production
launch and presentation owners separately. Each test's limits remain explicit;
codec independence alone establishes neither physical presentation nor a product
client's behavior. The descriptor proof includes work-area changes only after
the matching presentation, tabs, shortcuts and launcher exchanges.

Required evidence follows the control bus's five retirement criteria, per
profile:

- wire conformance, including malformed records, partial writes and flush;
- equivalent admission, disclosure, receipts, presented input, reconnect and
  retirement through the production owners, with compiled negative controls;
- independent clients;
- measured performance against current IPC;
- a rollback and compatibility path.

## Per-role acceptance and work matrix

The transport must reproduce each behaviour below through the existing owner.
Rows marked as product gaps belong to their own tasks, not to this transport.

| Role | Must behave as today over files | Product gaps, not transport |
| --- | --- | --- |
| Dock (Provlita, r8) | Per-output allocations and edge reservations, checked against the allowed reservation extent. Pinned tiles from the catalog, with r8 identities at the 4 MiB cap. Activation names the catalog generation and slot and is accepted only against the Presented target. Launch context taken by Session from the committed WM output context, refused when stale. Replacing the dock does not disturb bar or launcher. Retained dock content retires after revocation, and storage is reclaimed. | Running-window feed (t043); reservation arbitration (t106) |
| Launcher (Bemenu, r7) | Opening from Session; parentless allocation with no reservation. Focus lease minted only after an actual Presented, and FocusRevoked on loss. Semantic input with stale acknowledgements. A query edit disarms activation. Activation admits a queue slot only; the revocation semantics above hold. Close, and the opening timeout. | Popout workflow (t099) |
| Bar (Lom, r6) | Panel allocation per output with its reservation. Indicator snapshot and exact activation echo. Presented work-area bands survive reconnect until the new first Present. Content upload and retirement within role limits. | Recovery (t100) |
| Legacy descriptor (Narthex, r1-r8) | Descriptor snapshot, candidate, activation and ack; tabs; shortcuts and reference; launcher catalog when r4 and bit 5 are selected. Reservation via candidate, and withdrawal. | The parked `overview` branch has no reserved revision or capability bit; its informal r9/bit-13 claim is withdrawn. Revival needs fresh allocation (currently r11/bit 16) |

## Budgets

**Current task acceptance (October 21, 2026):** niltempus replaced t331/t252's
numerical performance gates with four functional owned-ring workloads, one
report-only native performance run on crunch (t331), and one attended 60 Hz
desktop run with input, component replacement and rollback (t252). Reuse existing
correctness/security evidence. See the
[accepted exit and deferred t343 qualification](notes/plans/mvbubiv9-reduce-shell-9p-allocation-overhead-against-the-paired-ipc-baseline.md#current-exit--accepted-october-21-2026)
and [t252 exit](notes/plans/jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md#t252--join-and-accept-the-shell-path).
Custody, isolation, queue bounds, release correctness and protocol deadlines are
unchanged. Vello promotion and the broader performance matrix do not block these
tasks.

The table below preserves the historical numerical targets for t343, not active
t331/t252 performance gates. Earlier failures remain failures under their original
method; none becomes a pass through this amendment.

| Measure | Budget |
| --- | --- |
| Panel repaint: submit of a bar-sized resource (for example 1920x24, 180 KiB) to `accepted` | p95 within current IPC + 1 ms, p99 within + 2 ms |
| 4 MiB resource upload to `accepted` | p95 within current IPC + 10%; no timeout at the 2000 ms transfer bound |
| Candidate submit to Presented | p95 within current IPC + 1 ms, p99 within + 2 ms, at 60 and 120 Hz |
| Frame demand to permit | p99 below half the 250 ms permit TTL |
| CPU per uploaded MiB and allocations per frame | no more than current IPC + 10% |
| Failures | no timeout, disconnect or unbounded queue growth |

Each distribution reports p50, p95 and p99, the maximum, and every timeout,
with the same client, workload and output on both transports.

### Cost accounting scope (accepted October 15, 2026)

For the historical B9 cost method, measure steady-state Session plus client: CPU across all
their threads, including foreign-library CPU, and Rust global allocation and
reallocation calls. Divide CPU by exact uploaded MiB (1,048,576 bytes) and
allocation operations by offered frames. Include preparation, encoding,
transport, owner processing, presentation, retirement and intervening work
within the declared workload interval. Do not subtract idle costs.

Exclude startup before that interval, WM/authentication/helper processes,
foreign allocation calls, GPU allocations and kernel allocations. This scope
does not establish whole-desktop efficiency. Use separate instrumented cost
and ordinary latency runs. A cost pass requires the 9P upper bound to be at
most 1.10 times the paired IPC lower bound; overlapping uncertainty is not a
pass. The optimization objective is to beat IPC on both measures, established
only when the 9P upper bound is below the IPC lower bound. The +10% acceptance
ceiling describes the original numerical qualification, now deferred to t343;
it is not an active t331/t252 exit. Correctness and protocol limits remain unchanged.

## Amendment 1 (2026-09-26): native bodies, IPC-independent records

The operator set the migration's end state: all IPC code is purged and every
role runs on 9P files. The accepted body rule, a transaction ID followed by
the unchanged `sophia_shell_v1` payload, would keep the IPC payload codec
alive as the file format, so it is replaced before more families build on it:

- **Typed records are wire-neutral.** The shell record structs, limits and
  validators leave `sophia_protocol::ipc` for a neutral module. Their
  validation errors do not name the IPC codec. The IPC codec becomes one
  encoder over those values and is deleted at t255 without touching owners.
- **Every file record has a native layout**, defined in
  `sophia-shell-files-v1.kdl` and `sophia_protocol::shell_files` as
  `wm_files` does: no socket framing artifacts (chunk ordinals, repeated
  counts, Begin/Entry/End transfers). `Candidate` is one header and three
  counted row tables; limits, outputs, catalog and indicators are objects
  with their own layouts. Slice-1 kinds are re-encoded; nothing shipped.
- **Budgets are wire-neutral.** Owners charge response credit per record,
  and bulk records in native record-body bytes. The content registry and typed
  FIFO use the same charge; each wire enforces its own byte bounds. A record
  stays queued and charged until a journal append accepts it or the socket
  writes its last byte. A refused or partial transfer never releases custody.
- **Clients seam at typed values.** `sophia-shell-client` queues typed
  records and objects; each wire encodes natively. No frame translation.
- **The independent oracle is written from this file contract alone.**

The per-role behaviour, owners, bounds and budgets above are unchanged.

### IPC purge inventory (t255)

WM and shell socket implementations and SDK compatibility retire under t269
and t270. The file contract keeps its existing Limits layout: removing a client
adapter does not authorize changing negotiated fields or validation relations.
The remaining public IPC is tracked separately:

| Area | IPC code |
| --- | --- |
| Shell file contract (retained) | `Limits` fields `max_frame_payload`, `max_input_queue_bytes` and their +24/+48 validation relations remain wire-compatible. Owners charge native record-body bytes and per-record control credits; `max_output_queue_bytes` and the control reserve remain Session retention bounds. A layout change needs a separate coordinated contract amendment |
| WM file wire (retained) | `wm_records`, `wm_rows`, `policy_scalars` and `BinaryCodecError` are neutral owners; `sophia-wm-files-v1.kdl` owns the fixed row layouts |
| Output | output socket role (`ipc::output_v1`), migrated by t253 |
| Control | control socket (`ipc::control_v1`), per the control-bus plan |
| Broker/portal | `ipc::broker*`, `ipc::portal` (t254 inventory) |

## Open decisions

- The `AllocationResult` event `status=4` (invalidate) preserves today's semantics in v1:
  it is Session-initiated, holds no pre-reserved credit (`crates/sophia-runtime/src/shell_content/allocations.rs:379-407`),
  and uses the non-reserve journal space. A guaranteed variant would reserve +16
  (`max_allocations_total`).

## Revision 10: owned-ring CPU images

Revision 10 allocates capability bit 15, `OWNED_RING`, with
`CONTENT_SURFACE` (bit 7). The [owned-ring contract](sophia-owned-ring.md)
and [byte layout](../protocol/sophia-owned-ring-v1.kdl) govern registration,
slot offers and release. The authenticated root discloses `owned-ring-v1`
only after the image channel is ready with source kind 4. Its D4E1 events
share the journal sequence and acknowledgement custody; dispatch their magic
before attempting the ordinary shell header decode, only on r10 with bit 15.

Shell r9 sealed CPU ingress is retired. When image negotiation cannot select
r10, refuse with UnsupportedRevision; when r10 is in range but sealed bit 13
is required, refuse that capability. Metadata-only r1–r8 profiles remain
unchanged. Neither revision nor capability is inferred from the other. Lock
r2 and DMA-BUF retain their separate contracts. The parked overview proposal
must use a later allocation; it does not own r10 or bit 15.

For eligible Linux rev10 panels, the optional [control ring](sophia-control-ring.md) bootstraps on the authenticated image descriptor channel. Both queue descriptors travel on that channel.
