# C and Rust SDK API parity

## 9P refusals, 2026-12-26

The Rust and C SDKs name the same 23 wire numbers. Both preserve unlisted
values in a 32-bit field. The policy peers use literal 11 for an idle read
and 35 for a terminal refusal, independent of the host.

The namespace tests check the exact refusal on both walk and open.
PipelineError::Remote corresponds to SOPHIA_9P_REMOTE and the wire number
from the C openers with an error output. The lock discovery reader
reports an oversized file as locally invalid after clunk. A real 71
is still a remote refusal. Both failures close image discovery while
leaving the role session usable.

For both shell and lock, only ENOENT on image-channel means absence.
Wire 11 on walk, open or read of any of the three discovery files ends
image discovery for the connection (Sophia t453). Both scripted peers
exercise all nine cases. The shell then reads status and the lock
receives a submission receipt for a new frame demand. A complete set
with mismatched generations can still be read again on a later pass.
The C change is needed alongside these tests before updating the pins.

## Positioned source reads, 2026-12-26

| Rust | C |
| --- | --- |
| `SourceLayout::new`, `source_bytes`, `slot_extent` | `sophia_sm_source_bytes` with a local `sophia_sm_source_layout` |
| `slot_offset` | `sophia_sm_slot_offset` |
| `SourceReader::import_r10` | `sophia_sm_import_r10` |
| `SourceReader::read_at` | `sophia_sm_read_at` |
| `SourceError::{Invalid, BadSeals, WrongLength}` | `SOPHIA_SM_INVALID`, `SOPHIA_SM_BAD_SEALS`, `SOPHIA_SM_WRONG_LENGTH` |
| `SourceError::{ShortRead, System, Unsupported}` | `SOPHIA_SM_SHORT_READ`, `SOPHIA_SM_SYSTEM`, `SOPHIA_SM_UNSUPPORTED` |

Both imports consume the descriptor even on failure. Linux accepts the
revision 10 shell only. A Rust owner can share a reader by reference
or `Arc`. A C owner may share a const reader and must wait for all
users before calling `sophia_sm_source_reader_free`. Each read uses a
private destination. Both SDKs check the shared layout table and have
independent admission, worker, short-read and interruption tests.
No client-supplied source is accepted for a version 1 role.

## Experimental shared memory, 2026-12-25

**This is a gap, not parity.** Both SDKs carry the same experimental storage:
frozen regions, a ring of reusable slots and private snapshots. Both have
storage and custody tests, and their layout files are identical (SHA-256
`c69bb1813567b7e28534ce1630421488a7e9e1a16a095123e5996354e498ebdf`).

On macOS and PureDarwin they differ:

- C has only `sophia_sm_inherit_read_only`, for a supervised, single-threaded
  fork fixture. A C client started as a separate program cannot register a
  ring by passing a Mach memory entry.
- Rust also has `ProducerRing::mach_entry` and `RingReader::import_mach`, for a
  supervised diagnostic between two programs. The caller authenticates the
  sender, chooses the layout and epoch itself and checks authorization again
  before it uses a frame.

Consequence for a release: do not claim that separately started C clients can
use the Darwin ring. The experiment adds no client operation, 9P record or
permission in either SDK, and no role client uses it. The gap stays open under
Sophia t333.

## Notifications, 2026-12-19

Both SDKs use a provisioned sender or presenter grant on a dedicated
connection. The Rust client owns the pipeline. The sender supplies the
grant, number and generation on every write. A presenter gets one
untrusted notice and the namespace the owner assigned. A repeated
ticket can only shorten the display lifetime. The [portal checks](portal.md)
distinguish independent record tests from joined Session evidence.

## File and URI trial, 2026-12-19

Both clients borrow a sealed file for save, validate a received descriptor
and its receipt for open and keep URI delivery on the stream. Rust takes
the attached pipeline and optional side socket. C borrows the attached
client and takes the side socket. Callers set one monotonic deadline of
at most ten seconds. Rust sends one nonblocking packet at selection.
The C dispatcher can service the packet separately. Both close on
an uncertain selection. See [the portal checks](portal.md).

## Portal policy trial, 2026-12-19

Both providers require the grant number from provisioning before
walking `policy-v1`. Each read needs an explicit request. An idle
reply leaves the next poll to the caller. The local deadline starts
at the request. C uses monotonic milliseconds and Rust uses `Instant`.
Both reject a stale display callback without consuming the question.
Both stop on a malformed or foreign record, expiry, a short
acknowledgement or a lost reply. See [the portal checks](portal.md).

## Native text trial, 2026-12-19

Rust `sophia_text_client::Client` owns a dedicated attached pipeline.
C `sophia_text_init` borrows the caller's attached connection for the
lease. Both bind the editor or method before reading, retain a single
event until its answer and reject stale order and out-of-range UTF-8
offsets. A terminal End needs no Ack. Close the C client before the
wire and discard private copies on either side. Callers own deadlines.

The Rust `text` and record tests and C `text_files_test` exercise
scripted peers, Unicode selection, method replies and refusal. Sophia
records the exact revisions and joined host evidence separately.
The launcher and lock entry keep their own contracts.

## Edge provider trial, 2026-12-19

Use Rust `ShellClientOptions::edge(timeout)` or C `SOPHIA_SF_EDGE` with
revision range 10–10 and `SOPHIA_SF_EDGE_CAPABILITIES` (0x8182). The launch
claims are `shell` and `edge`. The caller hands the authenticated root to
the existing shell session. Both clients require the edge role, exact
capabilities and published limits. A refusal ends setup. Use the grant's
limits to size the owned CPU ring and retain each slot until release.
Connection loss never authorizes reuse under a new grant.

Rust covers blocking and caller-driven setup in `file_wire_attached` and
`file_wire_connecting`, including a wrong role, wider revision ranges,
missing limits and changed capabilities. `shell_image_adapter` exercises
the edge image channel. C uses `shell_edge_profile_test` and
`shell_image_test`. The host enforces placement, grant isolation and action
ownership. This profile adds no new records or focus authority.

## Clipboard revision 2, 2026-12-18

See [portal parity](portal.md#negotiated-clipboard-2026-12-18)
for requester negotiation, one-shot recipients and caller lifetimes.

## Automatic portal recipient transport, 2026-12-18

Use Rust `Namespace::open_portal_api` or C `sophia_ns_portal_open`
for the read-only `api` file on a freshly authenticated portal-client
root. See [recipient coverage](portal.md#recipient-transport).

## Automatic inspection transport, 2026-12-18

After a provisioned inspection attach, call
`Namespace::open_inspection_snapshot` or `sophia_ns_inspection_open`
once on a worker. Both borrow the pinned directory, quiescent stream
and its sole root fid for up to three seconds. They return a read-only
snapshot fid on the same connection. No transport flag is needed.
Use `uses_control_ring` or `sophia_9p_local_active` to see the result.
Rust owns the queues in the pipeline. In C keep the zero-initialized
local object at a stable address and follow `sophia_9p_local.h` while
it owns a wire. End it before closing the stream.

Two fid slots suffice for the socket. A third permits discovery.
Missing discovery and clean refusal preserve the open fid. Retire
the connection on a setup error without replay. The directory tests
cover a narrow budget, absent discovery, refusal, denial and timeout.
The provision peer exercises the same opener with Session on either
transport. The lower-level interfaces remain available for event loops.

## Shell journal revocation

An `ESTALE` reply on `events` or `ack` ends that connection. Rust exposes
`PeerClosed` as it does for revoked submit. C exposes `SOPHIA_SS_STALE`
and retains the remote errno. Neither confirms the failed ACK or replays
an uncertain submission. Object fetches retain their separate retry rules.
The Rust journal tests also cover a final `Submitted` arriving in the same
drain as the failed ACK and reject other journal errors as protocol failures.

## Manual journal waits, 2026-12-16

Rust `ShellConnection::wait_for_io` returns when its own dispatch
retains a new head. Inspect `journal_event` before waiting again.
An existing head can remain held while waiting for snapshot data.
Only consumption permits the acknowledgement to advance.

C `6083023` leaves the sleep to the caller. Check `sophia_ss_event`
after driving the session and before sleeping. The Rust regression
in `file_wire_journal.rs` covers the quiet socket and the second
wait. C's `whole_request_and_retained_event` covers delivery and the
acknowledgement boundary. The C driver has no internal sleep to fix.

## Local observer transport trial, 2026-12-16

On an active observer ring, Rust's blocking wait services ready work
directly and sleeps only on the notification socket. The C event loop
already reports immediate work and waits for input for returned credit.
Both clients check the two live peers before discovery and again before
descriptor transfer. C uses only the admitted stream for the initial
walk and open, then repeats the check before creating the mapping and
through confirmation. No panel wait or control record changed.

For an independently granted inspection role on Linux, call
`Namespace::inspection_channel` or `sophia_ns_inspection_channel` once
after attach. Both borrow the pinned directory and role stream. Absence
returns None or ENOENT. Keep using that socket. On success the caller
owns the nonblocking descriptor. Complete one ordinary role round trip
before passing it to the discovery entry point below. Retire the stream
on identity or ambiguous setup failure. There is no image channel.

Both clients bind one random 32-byte abstract name to the two socket
types. This routes the attempt within the view. Require matching live
kernel credentials on both connections. When a PID namespace hides the
host PID, require two live pidfds with matching pidfs device and inode.
Anonymous inode identity cannot qualify. Both provision peers select
from the supplied directory without a transport flag. Rollout remains
subject to Sophia's qualification.

The Rust and C peers start from fb8cae4 and 28a622b. On Linux with
compatible atomics the caller supplies one authorized role stream and
a dedicated, prebound descriptor channel. No discovery runs at login.
Each SDK checks the live process and socket types. The role owner must
establish that the channel belongs to this admission before handoff.

Rust takes an OwnedFd in `Pipeline::discover_local_transport`. Poll the
pipeline and `local_transport_source` with `control_interest` until
`control_deadline` clears. C takes ownership of the side fd in
`sophia_9p_local_begin`. Keep the zeroed local state at a stable address,
drive `sophia_9p_local_service` with monotonic milliseconds and poll
both interests until the absolute deadline or readiness. Keep servicing
the local state after selection. End it before closing the borrowed
stream. Drain ordinary completions in both loops. Use the active query
only after confirmation. No role acquires image access through this API.

A missing discovery file and a clean preparation refusal preserve
the same socket. A failed exchange after sending a descriptor ends the
connection. Never replay a request automatically. The Linux conformance
peer exercises a pending event read, flush, repeated snapshot reads,
foreign names, clean refusals and revocation. These tests use inherited
fixture channels. Real admission, performance and release parity remain
separate gates.

The two standalone `local_peer` programs also accept `pressure` and
`bad-ready` from the host test harness. In pressure mode the harness
uses a third socket on stderr for two test barriers. It resolves a
pending event before serving the queued flush, then holds the reader
while another observer runs. Both peers check the read-only refusal of
a maximum write, two full 65,536-byte replies and the 4,096 and 4,097
byte fragment boundaries. In bad-ready mode the peer requires terminal
failure. The harness supplies the failed exchange, checks for retries
and bounds exit separately for missing and malformed responses.

The host also cancels while awaiting Ready and checks a failed wait
after confirmation with a pending event read. Both peers use an invalid
nanosecond field to force EINVAL after arming. On either exit the caller
drops the Rust pipeline or ends the C owner and retires the borrowed
stream. The harness counts descriptors and mappings before process exit.

## Already-ready request batching, 2026-11-06

On Rust base `564be8c7a6c20b3100fd6345b2df7aa0b542737a`, each drive round
applies its one buffered/consumed journal event before retiring completed
outputs and queuing outgoing requests. This permits a now-eligible cumulative
ACK and an already queued FrameCommit to share the pipeline's existing send.
There is no batching delay, new record or public API. The request bytes, ACK
holds, manual-ACK policy, retry/custody rules and I/O budgets remain unchanged.
The change may send the newer ACK before the frame where the old scheduling
sent that ACK afterwards; it still never acknowledges an unconsumed head.

C `8b7beb3b9ae802b1a26ac51e42ae74b98601a7fc` updates its consumed watermark
synchronously in `sophia_sf_client_event_consume`, so it has no deferred Rust
head application to move. Its queued operations retain separate output slots;
this is semantic/ordering compatibility, not a claim of equal syscall counts.
No C implementation or ABI change is needed for this internal Rust scheduling
change. Independent conformance remains the authority on custody, not sends.

The failing-before scripted test changes two sends into one for an eligible
ACK/frame pair. Controls cover retained heads, disabled automatic ACK and a
zero-byte dispatch followed by progress without peer input. The actual producer
fixture also exercises co-sent ACK/FrameCommit packets, with unchanged frame
payloads. Evidence: `~/.local/state/sophia-sft-ready-batch-01`. No native CPU or
owner-pass improvement is established by these device-free observations.

## Optional complete-write SFT transport, 2026-11-06

Paired bases: Rust `fd9330b64fb415dab8daacb769bcca835b546661`,
C `1e3b5a607a7d891d127dd996a3cf466539f660ec`.
Both clients probe write-only `frame-submit` after acquiring the reusable writer
on an explicitly negotiated r13 connection. Only lookup ENOENT selects absence;
other lookup/open errors terminate startup. A complete FrameCommit fitting
msize minus 23 and iounit (zero means unbounded) uses one Twrite at offset zero.
Other candidate kinds retain the existing pair path. Oversized records never
enter the complete-write node. Existing size behavior is preserved: C fragments
staging writes; Rust's ordinary queued lane refuses a record larger than msize
before any record write, with DroppedUnsent custody. This existing capability
difference is not fixed or hidden by the optimization; matching small-msize tests
pin the two behaviors. Node-iounit fallback is exercised in both clients.

No function signature, new opcode, automatic r13 opt-in, credit or ACK-policy
change. C's caller-allocated private state grows; rebuild consumers and foreign
bindings against the matching header and library before integrating this SDK.
The complete bytes stay owned by the pending submission through EAGAIN retries.
Full Rwrite and Submitted preserve existing custody semantics and reply-order
handling; short/contradictory replies or unknown disconnect never switch routes.
Definitive refusal still clunks staging, ESTALE ends the connection, and accepted
custody still requires its covering journal ACK before another record.

The caller's buffers and lifetimes are unchanged (Rust owned outbox, C bounded
caller storage). After definitive refusal C reopens the writer before the next
record; Rust opens it with that record, which may use the old pair once. Both
routes are allowed and neither repeats an uncertain submission. Independent
scripted peer tests cover payload identity, absent/iounit fallback, discovery
errors, backoff, both reply orders, refusal and uncertain custody. Host tests and
real-producer counting are separate gates, not a CPU performance claim.


## Terminal-only SFT, 2026-11-06

Paired bases: Rust `b483e1ee9d79730705d372ffcebd47c7b12c4514`,
C `0df720b0b1af7dd793f55b2bceac867bc1261b6b`.
Required capability bit 19 opts an r13 SFT connection into terminal-only
notices; bit 18 and existing image/content prerequisites remain mandatory.
Both SDKs require an exact matching grant, refuse unsolicited/missing grants,
accept terminal credit without a Prepared notice and reject Prepared under
this option. Ordinary r13 behavior and all byte layouts remain unchanged.
Caller-owned stream credit, source-release ownership and ACK batching are
unchanged; there is no automatic retry with a weaker capability request.
The bar, launcher, dock and descriptor negotiation masks preserve this option
without granting any role or image authority it does not already require.

Matching scripted negotiation and real journal tests cover the option,
missing/unsolicited grant, missing SFT, terminal credit and illegal Prepared.
Existing golden vectors and legacy lifecycle tests remain applicable. This
checkpoint is device-free, not native qualification or default enablement.
Host evidence: `~/.local/state/sophia-sft-terminal-only-implementation-01`.


## Mapped ISB builder, 2026-10-18

Both SDKs build an ISB in place, so producers fill pixels without a staging
canvas or a `pwrite` copy. The Rust builder lives in the new leaf crate
`sophia-isb` and is re-exported by `sophia-image-producer`.

| Operation | C | Rust |
| --- | --- | --- |
| Create with a resource bound | `sophia_ip_isb_create_bounded(width, height, max_bytes, &fd, &pixels, &bytes)` | `create_mapped_isb(width, height, max_resource_bytes)` or `MappedIsb::create` |
| Create without a bound | `sophia_ip_isb_create` (the same path, bound `UINT64_MAX`) | pass `u64::MAX` |
| Fill | write through `pixels` | `MappedIsb::pixels_mut` |
| Finish | `sophia_ip_isb_finish(fd, pixels, bytes)` | `MappedIsb::finish(self) -> OwnedFd` |
| Abandon | `munmap(pixels, bytes)`, then `close(fd)` | drop the builder |

Shared behavior. A zero dimension, a stride above `UINT32_MAX`, a size above
the slice-length or pointer-difference limit (Rust `isize::MAX`, C
`PTRDIFF_MAX` and `SIZE_MAX`) or the file-offset limit (`INT64_MAX`), or a size
above the caller's bound (normally the role's granted `max_resource_bytes`) is
an argument error before anything is allocated. On 64-bit targets the
pointer and offset limits coincide; on 32-bit targets a single 4 GiB row is
refused. The
memfd is `CLOEXEC` and sealable. `fallocate` mode 0 sizes it and allocates
every page, and GROW and SHRINK are sealed at once, so the backing cannot
shrink beneath the mapping. The one shared writable mapping is marked
`MADV_DONTFORK`, so a forked child holds no writable alias that would block
F_SEAL_WRITE or outlive it. Finish unmaps, adds WRITE, GROW, SHRINK and SEAL,
and reads the seals back before reporting success. Up-front allocation reports
ordinary memory exhaustion at creation rather than as a fault while filling.
That narrows `SIGBUS` exposure; it does not rule out hardware memory errors or
kernel reclaim faults, and neither SDK claims it does.

A forked child has no copy of the mapping. It must not touch an inherited
builder: Rust callers must neither use nor drop it (`std::mem::forget`), since
dropping would unmap whatever the child has since mapped there, and C callers
must neither access nor `munmap` the pixels. The child also inherits the
unsealed fd until `exec` (`CLOEXEC`), and must close it or `exec` without
writing to it. `fork` is already `unsafe` in Rust; the builder adds no safe
path to either state.

Ownership differs idiomatically. C callers hold the fd throughout and keep it
on every finish result; REFUSED means the seals are missing and the fd must not
be offered. Rust exposes no fd before `finish`, which consumes the builder and
closes the fd on any error (`IsbError::Refused(errno)` or
`IsbError::Unsealed(seals)`); `create_mapped_isb` maps these to
`ProducerError::Argument` and `ProducerError::Refused`. Rust's writable view
borrows the builder, so no write can follow `finish` (a `compile_fail`
doctest pins error E0505); C relies on caller discipline.

The existing C `sophia_ip_isb_create` keeps its signature but now takes the
hardened path: it allocates up front, seals size at creation, excludes the
mapping from fork and refuses a stride above `UINT32_MAX`. Callers must not
resize or remap the fd; no SDK caller or test did. Rust's `pwrite`-based
`IsbSource` / `create_isb` / `finish_isb` remain for compatibility and still
copy every byte. `sophia-isb` is the only Rust crate that permits `unsafe`: it
denies it at the crate level and allows it only in its private `mapping`
module. Every other crate, including `sophia-image-producer`, keeps the
workspace `forbid`.

Independent tests. Rust `sophia-isb`: exact pixels and length through sealing,
every seal verified with write, grow, shrink, `fallocate` and further-seal
refusal, bounds (exact size accepted, one byte under refused, stride and
overflow refused), kernel `smaps` flags `rd wr sh dc` on the live mapping, a
cross-thread finish, the borrowed-view compile failure, and one FD/mapping
accounting test covering refusal before allocation, abandonment, finish and
a mapping refused under a lowered address-space limit after the memfd was
allocated. `sophia-image-producer`: a mapped source is admitted and crosses
the socket with exactly the bytes written through the mapping. C
`isb_mapped_test`: the same bounds, pixel, seal and cleanup cases with output
sentinels, size seals while mapped, a writable remap refused after finish, a
real `fork` in which finish succeeds while the child lives and the child's
write faults, and a negative control that restores inheritance and observes
F_SEAL_WRITE fail with EBUSY.

Evidence (Sophia `isb-client-migration-20261018`):
`claude-mapped-isb-rs-workspace-test.log`, `claude-mapped-isb-rs-clippy.log`,
`claude-mapped-isb-rs-fmt.log` and `claude-mapped-isb-c-check.log`. These are
device-free SDK checks. They make no performance or native-presentation claim,
and Sophia and comparator adoption are separate.

## ISB-only resource APIs, 2026-10-18

This supersedes the byte-upload operation maps and B3 upload-window history
below. Shell and lock clients no longer open upload files or expose byte-upload
helpers. Shell ResourceBegin/Chunk/End and lock ResourceBegin/End are refused
locally before spending a submission identity. Passive record codecs remain
available for negative conformance tests; portal transfer APIs are unaffected.

| Operation | C | Rust |
| --- | --- | --- |
| Shell image submission | `sophia_ss_image_begin` | `ShellConnection::image_begin` |
| Owning native session image submission | attach `sophia_ss_image` to the session | `NativeLauncherSession::enable_image`, `image_begin` |
| Adopt settled launcher pixels | `sophia_ns_adopt_image` | `adopt_native_image` / owning session `adopt_image` |
| Offer the launcher over shared pixels, revision 19 | `sophia_launcher_hello` | `ShellClientOptions::launcher_pull` |
| Bind its source; the first bind waits only in Rust | `sophia_ns_pull_bind` | `NativeLauncherSession::pull_bind` |
| Follow a new allocation | `sophia_ns_pull_rebind`: 0, `SOPHIA_9P_BUSY`, `SOPHIA_LAUNCHER_PLACE_CHANGED` | `pull_rebind`: `Started`, `LoanOpen`, `PlaceChanged` |
| Draw and lend one picture | `sophia_ns_pull_ready`, `_fill`, `_abort`, `_offer` | `pull_ready`, `pull_fill`, `pull_abort`, `pull_offer` |
| Lock image submission | `sophia_lc_image_begin` | `Session::image_begin` |
| Cancel an image offer | role image adapter cancel | role image adapter cancel |
| Resource retirement | native resource retire / lock ResourceRetire | native resource retire / lock ResourceRetire |

Image submission transfers source custody only on success; Busy/refusal leaves
the source with the caller. Adoption still requires Accepted and settled
Retained disposition, consumes the offer only on success, and keeps retirement
waiting for ResourceReleased. Both SDKs preserve late matching Accepted without
resurrecting a retiring resource. Public struct layouts changed: rebuild C
clients and bindings.

The independent C and Rust lock conformance peers each passed sealed-image
submission, presentation, chord/entry events and unlock against Sophia's current
production export. Protected launch tests separately cover revocation with an
ImageBegin staged locally before custody and replacement with a fresh epoch.
These are device-free tests, not physical-locking or performance qualification.
Evidence: `isb-client-migration-20261018/isb-only-{c,rust}-lock-conformance-01.log`
and the corresponding `lock-auth-export` logs. SDK source publication and Sophia
verified-pin adoption remain separate from the runtime's pending full gate.


## Native ISB resource adoption, 2026-10-18

Rust `ShellConnection::adopt_native_image` and C `sophia_ns_adopt_image`
transfer a producer-verified Settled, Accepted, Retained offer into the native
launcher's bounded resource registry. They check the role connection, content
grant, dimensions, byte bound, duplicate resource identity and registry capacity.
Success forgets the offer inside the operation; failure leaves the offer and
registry slot untouched. No caller-supplied acceptance claim is used.

Image metadata's `admission_epoch` is the content grant epoch, not the
connection epoch. Callers obtain it from negotiated ContentLimits. The two
epochs can differ; the producer knows only the connection epoch, while the
server and native adoption helper check the content grant.

An already retained image can be adopted after image-channel closure while its
role connection remains live. Role closure, stale grants and unaccepted or
unsettled offers refuse adoption. Retirement still waits for ResourceReleased;
forgetting an offer neither releases the resource nor permits replay after
release. A matching late Accepted is an idempotent no-op even during retirement.
A wrong offer transaction, downgrade to Admitted or contradictory rejection
fails the lifecycle.

Both SDKs independently exercise settlement, rejection, cancellation, closure,
capacity, grant and dimension bounds, duplicate identity, retirement, release
and contradictory statuses through scripted 9P and real SEQPACKET peers. C
consumes its retained application-event head before awaiting a later journal
read; Rust buffers observations separately. C's late-status control supplies a
repeated Accepted through the peer; Rust also covers its original buffered
Accepted arriving at the lifecycle after adoption. These establish local SDK
custody, not authenticated production admission or physical presentation.

C consumers must rebuild: `sophia_ns_resource` now carries the adopted offer.
The former byte-upload APIs are removed in the ISB-only series above; image
adapters never select them as fallback.

## ISB-only image setup and content roles, 2026-10-18

The image producer in both SDKs now returns Error after every channel closure;
there is no byte-fallback configuration or Bytes path. A closed adapter cannot
be replaced on the same connection. Existing cancellation, journal-loss and
SourceReleased custody rules still apply. Legacy byte APIs remain temporarily
for migrating callers and are not selected by an image adapter.

Rust `ShellConnection::enable_image` and C `sophia_ss_image_attach` allow setup
after negotiated Limits. Clients pass the real role bounds and transfer timeout,
then wait for Hello/ChannelReady. Both require the r9 sealed and content grants;
setup never adds authority. C also supports attaching during negotiation, and
Rust's existing image constructors remain available. Times stay in the caller's
monotonic domain. Endpoint directories belong to the admitted role connection.

Bar, dock and launcher use the same shell image channel. Launcher exact masks
and C dock exact masks now admit their existing role grants plus sealed at r9;
no other grant is added. Rust catalog operations accept the known r8 and r9
revisions with their existing capability. Protocol introduction constants and
wire encodings are unchanged. Metadata-only connections retain their behavior.

Independent scripted C/Rust controls drive dock and launcher from Limits through
real SEQPACKET Hello, ImageBegin, descriptor transfer, Accepted and Retained
settlement, using each role's ordinary content observation path. They also
exercise missing grants, invalid role masks, closure and cancellation. These are
supplied-authority fixtures, not protected launch or native presentation proof.
Consumers must rebuild for the removed configuration field and path variant.

ISB terminology (2026-10-18): both SDKs expose the same Immutable Shared Buffer
construction and finalization operations, through Rust `create_isb` /
`finish_isb` and C `sophia_ip_isb_create` / `sophia_ip_isb_finish`. Existing image
producer, shell-adapter and lock-adapter scenarios exercise the renamed APIs.
The naming change preserves source-kind encodings and custody behavior.

## Opt-in sealed-image role adapters, Rust, 2026-10-17

The BAR shell adapter (`9cc9678`, corrected by `1e1eecf`) and lock adapter
integrate the shared producer with their existing 9P sessions. Default
constructors remain byte-only. Explicit selection and sealed grants gate
discovery; DMA is not requested. Each adapter reads one bounded, immutable
three-file set per pass, waits for clunk completion, and treats only an absent
image-channel file as clean absence. Generation mismatches retry; other read
or coherence failures close the image path without destroying the role session.

Image events are consumed internally in journal order; ResourceStatus remains
public and reaches the producer only for its exact offer transaction and resource
identity. Cancellation prepares the candidate before permanently suppressing
Source transmission. SourceReleased retains sole settlement authority after
admission. Both socket interests and image deadlines join the caller's drive;
neither adapter hides a second event loop. A validated selection without a sealed
grant reports Unavailable consistently, including through the producer view.

These capabilities correspond to C role adapters and cancellation through
`e777235` (published in the C `d51b033` stack). Rust's lock controls exercise real
9P discovery and SEQPACKET descriptor handoff, cancel-before-admission, ordered
status/release, clean absence, malformed/denied/oversized/clunk-failed discovery,
channel contradictions and an ungranted sealed path. Shell controls additionally
pin failed-forget custody, transaction-specific status routing and clock
preflight. Full lock-client/producer suites and strict Clippy pass; shell's
205-test result is recorded by its lane. Production-export interoperability and
native performance remain separate qualification gates; this is not a claim
that t338 is complete.

## Rust lock revision selection, 2026-10-17

The lock session validates the explicit Negotiated selection against the offered
range, epoch, sequence and requested grants before changing journal decoding.
Session and Connecting expose selected_revision(); r1 offers retain their bytes.
Sealed offers require a maximum revision of at least 2; DMA requests remain
refused. This matches C lock-client selection at `6122b60`, without yet claiming
its discovery/producer adapter: those Rust integration paths remain unfinished.
Literal journal controls cover same-read and split-read r2 receipts, invalid
selections and grants, and identity failures. The full lock-client suite and
strict all-target Clippy pass.

## Sealed-image producer, Rust, 2026-10-17

`sophia-image-producer` provides the role-neutral channel half corresponding to
C `sophia_ip` at `d51b033`. It owns a connected SEQPACKET socket and up to four
offers; discovery and journal records remain the role caller's responsibility.
Time and poll readiness are caller-supplied. Both implementations require the
known shell r9 or lock r2 selection, admission before Source, permanent cancel
suppression, exactly-once send attempts and authoritative release. Rust returns
the source/socket `OwnedFd` with local begin/attach errors; C leaves the integer
descriptor with its caller. Neither reconnects or silently chooses byte fallback.

Independent Rust controls cover both role codes with real SCM_RIGHTS, descriptor
ownership, EAGAIN/resume, ambiguous send, expiry, cancellation, four-offer order
and final release. Root reran 19 distinct tests. These are channel controls, not
authentication, a live 9P role-adapter result, or native performance evidence.
The C producer and adapters pass the full C check; Rust role adapters remain
unfinished, so complete role capability parity is still open.

Rust's safe sealed builder writes exact bounded ranges using `pwrite` and then
seals; it does not expose C's writable mapping helper (superseded by the
2026-10-18 mapped builder above). Existing sealed FDs are
also accepted after seal/type/size checks. This storage-construction difference
must be included in producer-cost measurements; it is not a zero-copy claim.

## Lock sealed-source refusal names, 2026-10-17

Both SDKs name lock r2 reasons `invalid_source` (10) and
`validation_timeout` (11). Wrong backing length retains `size_mismatch` (4).
The existing open-vocabulary codecs already preserve these values; no decoder
bound or negotiation behavior changes. Rust producer/adapters remain unfinished.

## Image cancellation contract sync, 2026-10-17

The shared contract now explicitly gives shell and lock ResourceCancel the
metadata offer ID as transaction identity; the shell grant uses the connection
epoch and metadata admission epoch. Cancellation may queue behind ImageBegin,
permanently suppresses an unsent Source once locally recorded, and never
releases admitted custody before SourceReleased. Queue refusal changes nothing;
an acceptance that wins the race is retained. C `e777235` implements these
controls. Rust producer and role adapters remain unimplemented, so cancellation
and producer parity are still open. This spec sync changes no Rust codec or API.

## Explicit lock revision selection, 2026-10-17

LockNegotiated now has explicit revision-aware encode/decode and a
decode_selected entry point returning the wire selection. Plain APIs remain
r1-only. At r2 the grant mask may contain image bits 2/3; PRESENT remains
required. The client must validate its offered range and requested grants
before installing the returned selection. No capability implies a revision.
The body remains 16 bytes and existing r1 encodings are unchanged.

The matching C Negotiated revision path landed in `af75ab3`; its lock adapter
landed in `6122b60`. Codec selection is aligned, but this does not implement the
Rust producer or role adapters. C remains ahead on those capabilities.

## Image receipts and context checks, 2026-10-17

Explicit Rust shell r9 and lock r2 receipt entry points now carry ImageBegin
as Submitted.candidate_kind. Plain APIs and earlier revisions retain their
legacy candidate sets. C 21d03b8 provides equivalent revision-aware receipt
encoding and decoding. Both independently test the actual kind bytes, old
record byte identity, invalid revisions, identities, padding and other image
kinds. This does not enable negotiation or a producer channel.

Both Rust image codecs now provide caller-context packet validation and
discovery coherence, matching the C capability. Rust additionally revalidates
public typed limits and formats passed to coherence; C requires decoded
inputs. Neither infers narrowing from ChannelReady: the caller supplies the
granted source mask. No authenticated endpoint or runtime custody is proved
by these codec checks.

## Coordinated image codec and KDL checkpoint, 2026-10-17

Both SDK spec copies now declare the seven image kinds with explicit classes.
Rust shell envelopes require an explicit negotiated r9 for those kinds, and
lock envelopes require r2. Ordinary entry points retain their old vocabulary.
The C image codec remains separate from its legacy role codecs. Neither SDK
changes the revisions it offers or opens a descriptor channel.

Explicit shell ResourceStatus entry points in both SDKs admit reason 13 only
for Rejected at r9. Rust sizing follows the same rule without allocating.
Legacy entry points and the other seven reason fields retain the <=12 bound.
The Go oracle has matching revision-aware support but still offers old revisions.

Rust packet and discovery values are owned; formats own their row vector.
C format rows borrow the original input bytes, while its packet and discovery
values are copied. C also supplies cross-object coherence and caller-bound
checks. Rust body codecs do not yet supply that check: the discovery reader
must compare epochs, all three generations, discovery/limits equalities,
source-kind grants and per-output bounds before Hello. Actual received FD
counts are also a separate caller check in Rust. This gap blocks a claim of
complete discovery/packet-admission parity; it does not activate a fallback.
No channel I/O, authenticated endpoint, custody implementation or performance
result is established by this codec checkpoint.

## Acceptance-time image-channel boundary, 2026-10-17 (historical)

The spec copies now include the shared shell/lock descriptor contract and its
54-case sealed-only corpus. The coordinated Sophia acceptance changes both
topology contracts and reserves ResourceStatus Rejected reason 13 for shell r9.
At acceptance the SDK codecs kept the <=12 bound and did not advertise r9;
Sophia's Rust emission path and the Go oracle then also retained <=12.
The coordinated checkpoint above supersedes that codec boundary. Production
connections still use the old revisions; authenticated discovery and channel
service remain t338 work in both SDKs.
Lock's reason vocabulary remains open; reason 9 is named for the r2 refusal.

This is a spec/evidence update, not public descriptor API or ABI support. The
existing byte APIs, advertised revisions and production behavior are unchanged.
The local lifecycle peers remain models, not authenticated export, worker or
GPU-completion proof. The image contract is authoritative for subsequent work.


## Proposed sealed lifecycle peer, 2026-10-17 (historical fixture checkpoint)

`descriptor_custody` exercises proposed Sophia x6jp929h at `0f3289c2e`.
It is a test-side producer/owner model, not an exported SDK or authenticated
9P endpoint. Source packets use the proposed 200-byte layout and real local
SEQPACKET/SCM_RIGHTS with sealed files for both role codes. Control admission,
Ready/Closed events, terminal journal consumption and worker completion are
explicit fixture calls; SourceReleased has an independent record decoder.
Peer credentials are supplied as a test predicate, not established by a launch.
The source metadata fixes one grant/allocation and an eight-byte image.

The peer covers the Ready and Admitted barriers, denied versus absent discovery,
two snapshot mismatches with one attempt per drive pass and a startup deadline,
monotonic IDs/exhaustion, socket EAGAIN plus POLLOUT, uncertain-send no-replay,
stale and duplicate packets, missing/extra received rights, cancellation before
receive/after receive/during validation, expiry, channel loss, journal loss,
terminal reservations, and retained backing leases. Terminal reservation and
backing-byte budgets are separate; ordinary transaction/admission journal
traffic is outside this ledger. A cancelled validation retains its FD and charge
until the fixture worker returns. No release is invented on a dead journal.
Review follow-ups separate ResourceStatus, SourceReleased, ChannelClosed and
ResourceReleased model events; explicit cancellation uses disposition 4 and
expiry/refusal uses 3. Stored admitted metadata, varied topology, isolated
offer/byte/journal bounds, send failure on a closed socket, ancillary truncation,
and owner-integrated seal/size/pixel refusals have independent assertions.
Released source offers are distinct from retained resource backing: a late
packet does not fault merely because the resource still has consumer leases.
A fake capture-completion seam retains all four slots and received references
through timeout and epoch loss until an explicit safe-cleanup signal. This
checks the quarantine state transition only; the source is still a sealed file,
and no DMA-BUF or GPU operation occurs.
The producer exposes a caller-driven admission deadline and timeout: a stalled
unsent source stops requesting writable service at expiry, never sends later,
and still waits for authoritative release. Packet shape, including zero or
mismatched offer IDs and malformed plane rows, is checked before stale-ID drain.
ResourceReleased waits for journal capacity without dropping the backing charge.
The Rust model explicitly calls collection after journal consumption; production
must retrigger it on ACK. Producer custody is single-offer; concurrent four-offer
producer scheduling and distinct not-ready versus ID-exhaustion API errors are
not proved. The owner separately exercises the four-offer bound.
The existing kernel/decoder targets separately exercise truncation, seal variants,
wrong sizes and the complete draft vector corpus.

Snapshot replacement is a policy model over immutable owned bytes, not a
multi-read production export test. No GPU operation, capture/quarantine safety,
authenticated Hello, cross-process owner or public event-loop implementation
is proved. The test does not make the draft normative or complete t337's
acceptance gate. C peer implementation and cross-review are in progress in an
independent worktree; parity must be checked against its signed result before
any adoption. No public API, ABI, spec copy or Sophia vendor pin changes here.

## Draft image codec fixtures, 2026-10-17

Independent test-only decoders exercise 53 reviewed vectors from proposed Sophia
x6jp929h (3a1e5588d): channel Hello/Source, records 0x7000–0x7006 and discovery.
Each rejects every truncated prefix of a valid case and trailing bytes.
An additional one-row/64-byte formats case brings the corpus to 54. Formats
length is checked before capacity or sealed-only support. A separately generated,
correctly sized 4097-row object reaches Capacity; the old short 4097-row case
now correctly reports Length.
Every corpus row also names its required refusal category; malformed data,
stale identities, count/arithmetic failures and incoherent snapshots cannot
substitute for one another. These enums are fixture diagnostics, not new wire
reason codes. Channel, limits and formats generations are decoded independently
and compared between discovery and both objects. Matching changed generations
pass; changing only discovery or one participating object fails coherence.
The fixture fixes the admitted grant/allocation and sealed-only discovery;
it is not a general DMA format decoder or a public protocol implementation.
The source corpus is draft-vectors.json (d76d9b3f84854dabb04a223c522bd6001af2b85a0fc73b2987de16e1d6b6e71a)
and draft-object-vectors-r2.json (8444e92f1f1db24165f2576aa02376a4f3f46825169cc4792fc517325771775b).
Their literal cases are copied into test support only, not normative spec/.

On Linux, both decoders also compare declared bytes to real sealed file sizes:
0, 7 and 9 bytes refuse an 8-byte declaration, while 8 passes. Unsupported seal
queries refuse. These checks do not transfer the file through an authenticated
owner or validate pixels. Production codecs, admission, journal custody and
DMA-BUF validation remain unimplemented by this slice; no public ABI changes.

## Proposed image-channel kernel fixtures, 2026-10-17

Sophia's proposed t337 design (x6jp929h at fb5d2ae57) now has independent
Linux kernel-prerequisite tests in both SDK trees. They exercise real SEQPACKET
SCM_RIGHTS, required seals and FUTURE_WRITE rejection, producer-close survival,
receiver CLOEXEC, missing/extra rights, control truncation, bounded nonblocking
send backpressure and socket writable readiness after draining the burst. The
fixture bounds SO_SNDBUF and accepts ETOOMANYREFS as a distinct per-user limit;
POLLOUT proves socket progress, not availability of an SCM_RIGHTS credit.
Each checks its FD-table count returns to baseline, not the lifetime of kernel
references invisible in /proc/self/fd. Truncation with no control storage must
deliver zero FDs. C additionally verifies that a shared writable
mapping makes F_ADD_SEALS(F_SEAL_WRITE) fail with EBUSY, a received sealed mapping
survives closing both producer and receiver FDs, and a new shared writable
mapping fails EPERM. Rust keeps its unsafe-code
prohibition and checks the resulting seal requirement without mapping memory.
(Since the 2026-10-18 mapped builder, `sophia-isb` alone permits `unsafe`, in
its private mapping module.)

These tests use no new public API and do not implement the proposed transport.
They establish kernel prerequisites only, not codec, authentication, admission,
journal custody, GPU completion or production-export conformance. C runs
descriptor_kernel_test; Rust runs sophia-shell-client's descriptor_kernel test.
The draft custody matrix remains to be implemented independently in both SDKs.
No public ABI or vendored contract changes are part of this fixture slice.

## Queued shell submit (B2), 2026-10-17

Review follow-up: both SDKs retain a full successful submit reply as authoritative
custody on disconnect or terminal failure, including while the record reply or
journal event remains missing. This also aligns the ordinary AwaitSubmitted
path. Live progress still waits for the journal; the reply does not advance the
covering-ACK barrier. Malformed journal data fails validation but cannot erase
independently established custody.

C preserves its existing stale-session classification for ESTALE on the record
write, retaining the record errno while draining the paired submit. Rust continues
to report a record-write refusal as a protocol error, as before B2. Both stop the
connection and preserve the same custody; their terminal error categories differ.
The B2 C client layout already changed, before B3: rebuild every C consumer and
foreign-language binding with the matching header and library.

Both SDKs may issue submit behind the final record fragment before its reply.
They retain both outcomes, preserve observed custody and stop after a failed
record without retrying the incomplete assembly. Normal submit retry remains
unchanged after a successful record write. Caller APIs and buffer ownership
are unchanged; C's client storage layout grows, so consumers and bindings
must rebuild against matching headers and library.

Rust can queue covering ACK, record and submit together on a reusable writer.
C keeps its confirmed-ACK barrier, then queues record and submit together.
This is a scheduling difference, not different custody semantics. Independent
scripted tests establish ordering and failure handling. Independent startup
peers pass exports `116075541` and `feaf3cbc7`; broader export failures,
vendor adoption and native performance remain separate gates.

## Cumulative shell ACK scheduling, 2026-10-17

Rust's automatic mode now gathers consumed records until the bounded drive
would yield, or until the next transaction needs its covering ACK. Manual mode,
object holds and I/O budgets are unchanged; there is no delay timer. C already
coalesces consumed records in its explicit `sophia_ss_ack` call. Its caller keeps
choosing that boundary; no automatic ACK is introduced into a manual API.
Independent tests in both SDKs consume three records and send one cumulative
ACK. Existing snapshot-hold and custody-barrier controls pass. This is an
internal automatic-policy optimization in Rust, with the equivalent explicit
operation tested in C; it does not establish a native request-count reduction.

## Reusable shell transaction writer, 2026-10-17

Review follow-ups explicitly test that C delays discovery until Negotiated has
arrived even when Submitted was acknowledged earlier. Rust's scripted peer
withholds the covering ACK reply and observes the next record write outstanding
at the same time. C still waits for the confirmed ACK before the next record;
this scheduling difference preserves custody but may cost an extra service pass.
These tests establish ordering, not measured native performance.

The optional `transaction-reuse` node follows signed Sophia `ee22309ba`.
Both SDKs probe after negotiation and its covering ACK; only lookup ENOENT
selects legacy transactions. Successful writers survive submissions; covering
ACKs permit reuse, and definitive refusals close the writer before replacement.
C retains explicit caller-driven ACK scheduling and startup readiness; admission
waits for discovery and the writer barrier. Rust retains its automatic and manual
ACK modes. C consumers must rebuild against the changed client storage layout.
Independent scripted tests cover repeated reuse, refusal replacement and lookup
errors. Both independent startup peers pass the real export. Snapshot adoption and
native performance qualification remain pending; request reductions are not measured allocation savings.

The [2026-10-17 release audit](../release-qualification.md) records verified
C/Rust capability parity, exact tested revisions and remaining limits.

## Announced snapshot scheduling, 2026-10-17

Rust `set_automatic_snapshot_fetch(false)` lets a caller defer new snapshot
fetches. `pending_snapshot` exposes the current kind/generation/Qid;
`request_snapshot` admits that exact request without I/O. A stale identity
changes nothing. Dispatch performs the bounded fetch and verification before
delivering the ordinary typed snapshot. Re-enabling automatic mode resumes
waiting work; already started fetches and their bounded retries continue.
C already requires `sophia_ss_object` to start each fetch.

Scripted Rust controls prove no object walk before caller permission, wrong
identity rejection, duplicate request handling, automatic resumption and close.
C's descriptor tests independently assert no object walks before explicit
requests. Both peers pass Sophia's real metadata/content export scenario with
caller-requested descriptor fetching and explicit journal ACKs. The Rust shell
suite and strict Clippy pass. No new allocation or background task is added to
the scheduling decision; this is not a measured performance claim.

Rust now retains the latest pending identity in fixed storage for each feed.
`pending_snapshots` lets callers select any pending feed; `prefetch_snapshot`
also accepts an unannounced identity for a disclosed feed. One fetch runs at
a time. A verified identity releases only its exact matching publication;
an earlier unverified feed still holds cumulative ACKs. Scripted tests in both
SDKs cover prefetch before publication and a different-Qid refusal to release
the hold. Both independent peers pass the real metadata/content export while
fetching Tabs before the earlier Descriptors publication.

Prefetch before publication has scripted coverage only.
[Shell sizing](../guides/shell-sizing.md) maps allocation-free candidate queries and their tests.

## Retained journal delivery, 2026-10-17

Rust `set_automatic_event_delivery(false)` retains one validated application
event. `journal_event` borrows its sequence and typed `JournalRecord` without
cloning. Repeated dispatches expose the same head; `consume_journal_event`
schedules its consumption without I/O or a duplicate receive-queue copy.
Dispatch applies its effects before later events and advances ACK eligibility.
Startup and Submitted custody remain SDK-owned, as in C. Existing automatic
delivery remains the default; switching modes cannot retract prior delivery
or queued ACKs. A retained head must be consumed before automatic delivery
resumes. Local close leaves the head readable but refuses further consumption.

C's `sophia_ss_event/consume` already provides caller-consumed delivery.
Independent scripted controls keep the head and ACK limit stable across
dispatches. Rust additionally checks ordinary event ordering, close retention,
automatic resumption and prefetch-before-publication-consumption. Both real
metadata/content peers hold each publication across dispatches before consuming
it, then recover a wrong-generation fetch and fetch Tabs before Descriptors.

Snapshot results still use Rust's existing owned receive APIs; they are not
journal heads. In manual fetch mode the caller controls replacement and can
take ownership of a result before requesting another. Automatic snapshot
coalescing and the documented failed-decode eviction behavior are unchanged.

## Explicit snapshot fetch failures, 2026-10-17

Rust explicit requests now retain a `SnapshotFetchFailure` with the requested
identity and error. Inspect `snapshot_failure`, then `take_snapshot_failure`
before requesting another fetch. Failed objects never release journal holds.
Automatic fetches keep their existing terminal-error policy; callers needing
recovery disable automatic fetching and choose requests explicitly, as in C.
Transport failures and local allocation failures still terminate the connection.
Rust retries EAGAIN/ESTALE a bounded number of times before retaining failure;
C returns the fetch error to the caller for its retry decision.

Rust scripted controls cover wrong Qid, generation, epoch, trailing bytes,
object size overflow, EIO and exhausted EAGAIN/ESTALE retries, followed by a
successful explicit retry. C's independent descriptor controls cover wrong Qid,
generation, epoch and trailing bytes without clearing ACK holds. Both peers
pass the real metadata/content export after requesting a wrong Tabs generation,
observing failure and fetching the correct identity on the same connection.
Malformed-object recovery is scripted evidence, not a production-server fault
injection. A failed Rust decode can discard an older undelivered snapshot;
the retained journal API above does not turn snapshot results into journal heads.

## Journal ACK scheduling, 2026-10-17

Rust's `ShellConnection::set_automatic_journal_ack(false)` defers future ACKs;
`acknowledge_journal` queues one through the current safe limit without I/O.
Automatic ACKs remain the default. C already provides explicit `sophia_ss_ack`.
Neither call bypasses unverified snapshot holds or retracts an already queued
ACK. Delaying progress can stall submissions or trigger server revocation.

Rust `journal_progress` separates handled, safe-limit, queued and confirmed
watermarks, with pending ACK/object flags. Handled means retained by the SDK,
not processed by the application. C's `obligations.consumed` follows explicit
event consumption instead; this new Rust control does not claim that the two
delivery models are interchangeable. Input/action ACKs remain separate.

Rust's manual-ACK tests cover caller deferral, no I/O on queueing, held replies,
return to automatic mode, close and the unverified-object barrier. C's
`selected_feeds_and_holds` independently checks no ACK before caller request
and no confirmation before dispatch. Rust's full shell suite and strict Clippy
pass. Both independent `shell_startup_peer` executables pass Sophia's real
export in metadata/content modes: fetch a descriptor snapshot, defer its ACK,
explicitly queue it, then wait for confirmation. Admission is supplied; no
protected launch, presentation or performance claim follows from this check.
Manual object scheduling and retained-head delivery are covered above;
[allocation-free sizing](../guides/shell-sizing.md) has separate codec and allocation checks.

[Shell startup](../guides/shell-startup.md) maps caller-driven connection, timers,
bounded progress and handoff in both SDKs, with independent export evidence.

The [transport and namespace map](transport.md) covers generic wire
operations, directory/attribute access, discovery and their ownership rules.

The [launch operation map](launch.md) covers caller-driven negotiation,
timers, bounded I/O, relay reuse and the remaining ownership differences.

The [broker operation map](broker.md) records the current broker API,
paired coverage, ownership and release limits. Checkpoints below retain their
original source dates; an older missing-implementation statement is not a
current inventory.

## Broker retry readiness, 2026-10-17

Rust `Transaction::retry_ready` / `Session::retry_ready` match C
`sophia_bt_retry_ready` / `sophia_br_retry_ready`. These pure queries distinguish
received EAGAIN from locally queued but unissued work. They return false after
retry issuance or terminal failure. EAGAIN retains Queued custody, not Refused;
applications must schedule explicit retries from readiness, not Refused custody.
Paired socket tests check initial queuing, EAGAIN, immutable retry and close.

## Broker submit-handle reuse, 2026-10-17

Both integrated broker sessions keep the opened `submit` fid until connection
close. Negotiation opens it once; later responses reuse it. Each candidate
still gets a fresh transaction assembly, and its clunk still waits for the
Submitted receipt acknowledgement. Standalone transaction drivers retain their
original ownership and clunk both handles. No wire record, retry identity,
deadline or public session operation changes.

Independent C and Rust socket peers require one submit walk across negotiation
and two responses, one assembly clunk per candidate, and no clunk before its
receipt ack. Existing fragmented writes, immutable EAGAIN retry, malformed
receipts and connection-loss scenarios pass. This removes three serial file
operations per later response; it is not a measured latency or CPU improvement.
The C transaction storage layout changes; rebuild consumers and bindings with
matching headers. Sophia pin adoption and the release cost comparison remain
separate steps.

Both revised peers pass Sophia's `external_sdk_broker_lifecycle` and
`external_sdk_protected_broker_lifecycle` against source `2af4195ab` with
Bubblewrap 0.13.0. These export gates cover negotiation and single-/two-row
responses; the independent socket peers provide the two-response reuse check.

## Current publication candidate, 2026-10-16

Both native peers now pass `external_sdk_protected_broker_lifecycle` in Sophia's
`broker_sdk` harness. Each launches through ProcessSupervisor/Bubblewrap with
MetadataBroker evidence and exact kernel peer admission, then completes native
negotiation, single-row retirement and two-row disclosure exchanges, receipt
acknowledgement and cleanup. The original socketpair gate also passes. These are
generic peers; the production reducer and live Session migration remain open.
Bubblewrap is 0.13.0. The peer explicitly uses a supplied socket path when
`SOPHIA_BROKER_9P_SOCKET` is set, otherwise supplied stdin; a failed path never
falls back. Strict peer/harness Clippy and C compilation pass.

Current peer SHA-256: C
`5bafac353d5f1d64642412627a3b02f737d7edd0e04384164146ec19cc3e60c9`;
Rust `b10603e16a7a8885bc30b7167c538a8b5a8b1e2a0e45ba8d469b88307fb5dd58`.
The peer changes and Sophia harness remain uncommitted.

Portal recipient capture/frame integration, portal requester sessions and broker
sessions are ready for signed source publication. Both complete SDK test suites,
the Nim requester binding smoke test, Rust all-target strict Clippy, formatting
and contract hash checks pass. The shared-core broker fixtures qualify the
listed exchanges, not the unfinished live migration.
Full t333 closure and Sophia pin adoption remain separate gates. The checkpoints
below preserve earlier evidence and their original qualification limits.

## Broker discovery checkpoint

C and Rust broker peers now pass the shared-core export gate
`cargo test -p sophia-runtime --test broker_sdk -- --ignored`, with
`SOPHIA_BROKER_SDK_PEER` naming each independent executable. Both exercise native
startup, negotiation, single-row retirement and two-row disclosure responses,
acknowledgement and cleanup. The owner checks one atomic effect commit. The
socketpair fixture uses synthetic protection evidence; it does not prove protected
launch or foreign-process admission. Production selection remains legacy.

Tested executable SHA-256: C `524fe2f37617c536743dd2c05253a8f26f214d55460088b35b02a35eedd47cbb`;
Rust `9aff103202df64216cd94a1d1c6f84a6cf037bb3a9cf5319fde3df7143af4938`.
Sources remain uncommitted in the existing SDK worktrees and Sophia.


Broker response checkpoint (2026-10-16): both SDKs pass 12 independent
socket scenarios. New coverage preserves a pending label containing NUL, newline
and multibyte UTF-8 after journal consumption. Both SurfaceAdmitted and
SetDisclosure two-row responses reject a bad second row locally, then accept the
corrected pair with submission ID two. The peer receives one complete 448-byte
candidate, not separate row submissions. Strict Rust Clippy passes.

Next: t314's production broker export and runtime migration. Its acceptance
requires every existing broker path through files, no legacy production caller,
a compiled foreign-attach negative, and latency/CPU/copied-byte comparison before
legacy retirement. The owning plan is `jsschoen` section t314; existing Session
integration is `crates/sophia-session/src/live_session/metadata_broker.rs`.
The client fixtures do not prove those server properties. Changes remain
uncommitted, and the installed desktop and SDK pins remain unchanged.


Broker deadline, loss and retry checkpoint (2026-10-16): both SDKs now
pass nine independent socket schedules. New cases prove that an acknowledged
request still expires at its response deadline, loss after response submission
leaves custody Unknown, and explicit EAGAIN retry preserves every candidate and
control byte. The deadline test first drains the journal ack and prior cleanup,
so an unrelated handshake or ack timer cannot satisfy it. Strict Rust Clippy
passes. Next: retained-label and two-row integrated response coverage, then the
production broker migration and its protected-admission and measurement gates.
No production qualification is claimed; changes remain uncommitted.


Broker session failure checkpoint (2026-10-16): both independent socket
fixtures now pass six schedules: the full lifecycle, stale receipt epoch,
contradictory negotiated limits, refusal through terminal acknowledgement, short
ack reply and wrong receipt ID. Stale or uncorrelated receipts leave custody
unknown; errors after a valid receipt preserve Submitted. Both sessions stop
being ready on failure. C callers close the borrowed fd; Rust closes its owned
connection. Test peers accept EOF/reset and broken pipe during deliberate closure;
all protocol and custody assertions remain required. Strict Rust Clippy passes.

Next: response timeout and connection-loss schedules, immutable EAGAIN retry,
label retention and two-row integrated responses. Production export, protected
admission and comparative measurements remain open under t314. No production
qualification or publication is claimed; all changes remain uncommitted.


Paired broker session checkpoint (2026-10-16): C `sophia_br` now supplies
the integrated session counterpart to Rust `session::Session`. Both retain one
request in fixed storage independently of journal consumption, route all replies
through one connection driver, encode responses once, and wait for receipt ack
before transaction cleanup. C borrows the transport and requires fd closure on
terminal failure; Rust owns it. Neither reconnects or replays work.

Independent C and Rust socket fixtures pass negotiation, request retention,
a 448-byte response, acknowledgement and both transaction clunks. All 16 Rust
broker client tests and eight protocol tests pass. C's new session compiles under
strict warnings and passes its lifecycle test. These fixtures do not yet qualify
failure behavior or the production export. Next: matched refusal, loss, stale
epoch, deadline, malformed-event and two-row session schedules. Then t314 still
requires the production migration, protected admission and comparative measurements.
Changes remain uncommitted; SDK pins and the installed desktop are unchanged.


Rust broker session checkpoint (2026-10-16): `session::Session` now owns
the pipeline and routes startup, journal, ack and transaction replies. It copies
one pending request into fixed storage so journal consumption cannot invalidate
its label; response construction encodes borrowed rows once. Dispatch shares a
bounded I/O budget. A literal socket fixture passes negotiation, request delivery,
response submission, acknowledgement and both transaction clunks. Strict Clippy
passes. This is one happy-path fixture, not production qualification.

The C integrated session is still missing. Its independently tested startup,
journal, transaction and ordering components are ready to wire together next.
Do not claim broker session parity, publish this capability or adopt SDK pins
until C implements it and both pass equivalent fault schedules and production
export gates. Rust also still needs refusal, loss, stale epoch, response deadline,
malformed event and two-row integrated tests. t314's export, protected admission
and comparative measurements remain open.


Broker ordering checkpoint (2026-10-16): C `sophia_bp` and Rust
`phase::Ordering` now check handshake receipt ordering, negotiated limits,
one pending request, increasing request IDs and response receipt correlation.
Refusal keeps a fixed deadline from local observation; acknowledging only the
preceding receipt cannot extend it. The server owns publication-time enforcement.
Paired tests and strict Rust Clippy pass. This component assumes journal and
transaction validation; it does not own request data, socket I/O, response timers
or ack/cleanup pacing. Those remain work for the integrated session. Production
migration, protected admission and measurement gates remain open under t314.


Broker transaction drivers now stage Negotiate and complete 448-byte
ResponseSet records, submit explicitly and clunk both fids after receipt
acknowledgement. C `sophia_bt` and Rust `transaction::Transaction` use fixed
candidate storage and borrow operation bytes; they neither poll nor own the
transport. One session driver must match tags and close on terminal failure.
The original deadline includes cleanup. The assembly deadline starts when the
first write enters the transport and never extends with progress. EAGAIN waits
for explicit retry of the same control. Connection loss preserves known custody.

Thirteen Rust broker client tests and the independent C transaction suite pass,
including fragmented staging for both record sizes, retry, receipt/write ordering,
acknowledgement before release, assembly expiry, disconnect and failed or timed-out
cleanup. Strict Rust Clippy passes. These are component tests, not production
export evidence. Next: integrate startup, journal and transactions into the broker
session, then qualify against t314's production migration and admission gates.


Both SDKs now discover broker metadata on the caller-admitted root: Rust
`startup::Opening` and C `sophia_bo`. They retain the connection, read exact API
and 72-byte Limits records through EOF, and require successful clunks before
handoff. Fixed metadata storage and bounded dispatch avoid per-fragment role
allocations. The caller retains the admission authority channel; discovery does
not authenticate or negotiate. Rust owns and closes failed connections; C borrows
the wire and requires its caller to close the fd on failure.

Paired socket fixtures cover seven-byte fragments, one-byte I/O budgets,
incorrect version/epoch, directory replies, truncated/trailing records, failed
clunks, deadlines and clock regression. Rust's nine broker client tests, the C
startup suite and strict Rust Clippy pass. Transaction I/O, session integration,
t314's production export, protected admission and comparative measurements remain
open. No SDK pin or installed desktop changed.

Both SDKs now decode the designed metadata-broker API descriptor and Limits:
C `sophia_bf_decode_api/limits` and Rust `sophia-broker-protocol`.
These allocation-free decoders validate exact API/role identity, canonical
nonzero epochs, envelope identity, reserved fields and all advertised bounds.
C leaves outputs unchanged on failure. Independent literal, truncation,
overflow and boundary tests pass; strict Rust Clippy passes.

The KDL is copied from signed Sophia
`519f07fd1b6db3a665ae1e74368a3d2e234cbf9c`, SHA-256
`d0e224ee984a0ce3efe8aee209af1a9fff6bb2997362f1586a346e1fa7c78cb8`,
and is included in `spec/SHA256SUMS`. The markdown remains at the same source.
Both now also decode Negotiated, Refused, Submitted and all five BrokerRequest
kinds. C `sophia_bf_decode_event` and Rust `decode_event` borrow label text
from the input record, preserve absent/empty/control labels and accept zero
surface/candidate-generation values for the reducer's domain denials.
Envelope classes, fixed padding, strict booleans, UTF-8 and per-kind unused
fields are validated without allocation. Four Rust tests and independent C
discovery/event suites pass; C failure leaves its output unchanged.

Both now encode one atomic ResponseSet with fixed storage, validating all rows
before touching output. Request ID/kind are taken from the supplied pending
request; surface, candidate-generation, attention and permitted row/rejection
relationships are checked. Both two-row lowering shapes, absent/empty/control
labels, present-zero icons and grant target generations have independent tests.
A failed second row leaves the entire output unchanged. Six Rust tests and
three C broker suites pass; strict Clippy passes. Current owner state, retained
generation/grant and enqueue-capacity validation remain server responsibilities.

Both now encode Negotiate, submit and cumulative ack controls. Unsupported or
inverted revision ranges remain representable for server Refused. Encoders
reject zero identities, invalid declared lengths and short output buffers before
writing; bytes beyond the record stay untouched. Eight Rust tests and four
independent C broker suites pass, with strict Clippy clean.

Broker submission components now retain a fixed 448-byte candidate and 24-byte
submit control: Rust `sophia-broker-client::Submission` and C
`sophia_bs_submission`. Explicit same-ID retry, both receipt/write orders,
acknowledgement before release, short/failed writes, clock regression and
disconnect custody pass paired tests. Borrowed request/label inputs are encoded
at construction; no later caller lifetime or allocation is needed. Event values
now retain the validated epoch for receipt correlation. The C event struct is
unreleased and its layout changed; rebuild clients/bindings before adoption.

Four Rust custody tests plus eight protocol tests and the independent C custody
suite pass; strict Clippy passes. These components share no portal authority or
runtime dependency.

Both now retain fragmented/coalesced events in a fixed 512-byte journal:
Rust `Journal` and C `sophia_bj`. Event labels borrow the head until consume;
reads pause while it is held, and buffer compaction occurs only when needed.
Acknowledgements freeze their sequence/bytes until the write reply; later
consumption cannot alter them. Three Rust journal tests and the independent C
suite pass borrowed pointer lifetime, fragmentation, compaction, frozen acks,
gap/stale-epoch/malformed-text refusal, clock bounds and deadline expiry.
The local timer begins at observation, not server publication; the separate
Refused drain timer remains session work. No allocation or performance gain is
claimed beyond the fixed-storage implementation.

Startup, transaction I/O and full broker sessions remain absent.
t314 still requires protected admission, atomic
responses, broker migration and comparison measurements before retirement.

Matrix revision 48, 2026-10-16. Sophia t333 owns the complete parity gate.
This matrix maps shell event-loop and content-admission operations; it is not a complete role
inventory. Contract inputs are the pinned API-1 shell files and WM custody
rules in `spec/`, checked by `spec/SHA256SUMS`. C comparison source:
`sophia-desktop-sdk-c` `a90e235` (unreleased 0.10.0-dev; see below).

| Operation | Native C | Native Rust | Contract or remaining difference |
| --- | --- | --- | --- |
| Monitor the socket | `sophia_ss_poll_fd` | `ShellConnection: AsFd` | C retains caller ownership; Rust lends its owned descriptor. Never bypass SDK I/O. |
| Read/write interests | `sophia_ss_poll_events` | `ShellConnection::io_interest` | Read while live; write only for queued transport bytes. Recompute after progress. |
| Local work | Submit queues transport output; drain `sophia_ss_event`, consume and acknowledge obligations | `io_interest().immediate`; drive `poll_io` and drain typed receive methods | Do not sleep with undrained work. Rust also flags newly admitted work and exhausted drive rounds. |
| Nonblocking service | `sophia_ss_dispatch` | `ShellConnection::dispatch(now, byte_budget)` | Both bound the whole call to the supplied bytes and 32 syscall attempts per direction. Zero budget permits local processing without socket I/O. Rust's convenience `poll_io` retains its separate fixed limits. |
| Retry timer | `sophia_ss_timeout(now_ms)` | `wake_deadline()` with `dispatch(now, byte_budget)` | Both accept caller time and reject backward supplied times before changing state. Rust uses `Instant`; C uses monotonic milliseconds. |
| Retry identity | Same staged transaction, epoch and submission ID | Same staged transaction, epoch and submission ID | Neither retries in the refusal pass or replays across epochs. Both start at 4 ms and double to 256 ms; progress can permit an earlier retry. |
| Terminal connection | Poll interests become zero; inspect session state/error | `io_interest()` returns a terminal error | Stop monitoring; drain already received events and inspect custody. No automatic reconnect or replay. |
| Convenience wait | Caller composes poll, timer and dispatch | `wait_for_io` | Rust retains its existing convenience method. |

Rust checks: `external_loop_interest_tracks_queued_bytes_and_buffered_replies`,
`external_loop_drains_local_events_and_does_not_watch_idle_writability`,
`external_loop_stops_monitoring_a_closed_connection`, malformed-reply poison
controls, and the existing readiness/deadline tests. C counterparts:
`poll_reports_queued_output` in `shell_session_events_test.c` and
`eagain_waits_for_progress` in `shell_session_custody_test.c`. Both suites use
independent scripted peers. These checks do not establish production-export
qualification or physical desktop acceptance.

Dispatch controls add a Rust test that advances caller time through the full
4–256 ms schedule without sleeping, preserves staged transaction identity and
rejects backward time without progress. One-byte shell dispatches still reach
Submitted custody. Generic transport tests verify exact partial writes and
reads and that reusing a budget does not replenish it. C's matching partial
request control is `service_byte_budget_bounds_partial_requests`; its existing
`clock_rules` checks backward time and timestamp saturation.

Clock representations differ at their upper limit: C saturates deadlines at
`UINT64_MAX`; Rust rejects a supplied `Instant` that cannot represent the maximum
retry interval. Neither wraps time. With Rust's explicit driver, use `take_*`
receives; `poll_*` and `wait_for_io` drive the default clock and budget. Simulated
time must not be mixed with those convenience calls. These are documented API
differences, not evidence that every shell operation already has a counterpart.

## Content admission and reservations

| Operation | Native C | Native Rust | Contract or remaining difference |
| --- | --- | --- | --- |
| Atomic admission | `sophia_ss_submit` | `enqueue_content_batch` and existing single/group methods | All encoded units enter the bounded queue or none. Rust batches accept independent content records and whole candidates, each with its own transaction and ticket. Local admission is not server custody. |
| Reserve before choosing records | `sophia_ss_reserve` | `reserve_capacity(slots, bytes)` | One live token; dispatch and admissions using unreserved capacity can continue. Rust reserves from its bulk allowance, preserving control credits. |
| Commit delayed content | `sophia_ss_commit` | `commit_reserved_content_batch` and single/group methods | Both retain credits on invalid input/size and issue tickets only on successful admission. Rust still encodes/allocates at commit. |
| Prepare known records | Reserve then commit | `reserve_content_batch` and single/group methods | Rust's additional prepared handle exclusively borrows the connection; its commit needs no allocation, I/O or capacity check. |
| Cancel | `sophia_ss_cancel` | `cancel_reservation(&token)`; prepared handle `cancel`/Drop | Delayed-content tokens require explicit cancellation in both SDKs. Rust's prepared handle alone cancels on Drop. No admission or tickets. |
| Token identity | Session address, connection epoch and serial (0.10.0-dev) | Private shared identity checked against the connection | Wrong-connection and stale tokens cannot consume the live reservation. Do not move/reinitialize C session storage while a reservation is live. |
| Custody query | `sophia_ss_outcome` | `custody(Ticket)` | Local/admitted, in-flight, Submitted, refused errno, dropped-unsent and unknown map to the corresponding Rust values. Submitted is not semantic acceptance. |
| Old/unknown ticket | UNAVAILABLE for evicted, ARGUMENT for unissued | `custody_result` returns `Unavailable` or `Unissued` | Existing `custody` retains its `Option` API. Both keep the latest 256 tickets; unavailability is not an uncertain remote outcome. |

Rust scripted controls cover cancellation/drop without tickets or I/O, commit
to Queued and then Submitted, invalid groups, full queues, upload-slot reuse,
and a peer disappearing while the reservation is held. A compile-fail example
checks exclusive borrowing; an outbox test checks capacity acquisition before
commit and preservation of payload storage. C's `reservation` control covers
cancel, capacity isolation, invalid commits and closure while reserved.

Rust preparation uses the existing encoder and local checks. Runtime grant,
upload and semantic decisions still belong to the session. For lifecycle-aware
candidate registration, use the existing `enqueue_candidate_tracked`; a plain
content reservation does not update `ContentLifecycle`. Native lifecycle
helpers and batch coverage beyond content records remain open under t333.

`ContentBatchItem` describes one content record or whole candidate. A batch has
1–64 operations, subject to remaining byte/slot credits; each item produces one
ticket and its own server submission or upload write. Mixed batches use bulk
credits; only all-ACK batches use control capacity. Staged resource starts take
distinct free slots, and failure or cancellation commits none of their claims.
An atomic local admission is not a server-wide transaction: later refusal or
disconnect can settle each ticket differently.

Rust batch tests cover transaction/order preservation, invalid middle records,
count/byte/slot limits, delayed reservation preservation, control headroom,
resource-claim rollback and mixed custody after disconnect. C's
`admission_atomicity` already checks invalid middle records, byte/slot bounds,
queued versus in-flight custody and terminal classification; its full suite
passes at `a90e235`. This does not yet map every descriptor, catalog or native
input operation into a common batch API.

The delayed-content Rust token now survives connection service. Tests cover
reserved byte/slot isolation, control credits, unused-credit release, invalid
records, wrong-connection/stale tokens, cancellation and terminal release.
Allocation failure can still refuse a delayed-content commit while preserving
credits; use a prepared handle when the local side effect needs an infallible
commit. Rust takes nonzero bounded byte/slot counts. Both queues are configurable;
the accounting and optional Rust headroom are described below.

C regression `reservation_is_bound_to_its_session` failed on `cfa6561`: two
live sessions with the same reservation serial accepted one another's token.
The companion fix checks owner address and epoch as well as serial. This expands
the public reservation struct; 0.10.0-dev is unreleased and C consumers must
recompile before adoption. It changes no wire record or server authority.

Remaining inventory: every shell revision, operation, event, terminal outcome
and native lifecycle helper; generic transport, launch and
namespace ownership; WM/output clients missing in Rust; experimental lock client
missing in Rust; administration missing in both. Broker and portal coverage must
follow their accepted public contracts. No missing capability is supplied by an
IPC fallback. A codec alone does not establish client parity.

## Custody lookup and native lifecycle prerequisites

Rust `custody_result` distinguishes an evicted ticket from zero or a number
never issued by that connection. Retained `Custody::Unknown` remains a separate
outcome. Queries perform no I/O and work after disconnect. Tickets belong to
one connection; numeric tickets do not detect accidental use on another one.
Rust ledger and scripted disconnect checks match C's `old_and_unissued_tickets`
retention-boundary test and existing uncertain-custody controls.

## Native launcher transport

The Rust client now supports the pinned revision-7 launcher profile: exact
capability bits 5, 7, 8 and 11, with Limits. Other roles cannot use its native
record API or deliver native events. The public entry points map as follows:

| Operation | Native C | Native Rust |
| --- | --- | --- |
| Allocation, input ACK, activation | `sophia_ss_submit` with native records | `enqueue_native_launcher_tracked` |
| Whole native candidate | `sophia_ss_submit` with NativeCandidate | `enqueue_native_candidate_tracked` |
| Observe native/shared events and catalog | `sophia_ss_event`, consume; `sophia_ns_next` adds lifecycle policy | `take_native_launcher_observation`, transport only |
| Keyboard activation plus ACK | `sophia_ss_submit`; helper `sophia_ns_input_reserve/commit` | `reserve_native_input_response`, or `enqueue_native_input_response` |

Rust's prepared response validates matching event identities and distinct
transactions, then holds both records before a UI edit. Activation precedes
ACK. Commit admits both or neither locally, with independent custody tickets;
Drop cancels. It does not decide whether focus permits activation, infer an
input disposition, or enforce the input ACK deadline. The existing content
reservation handle is reused; it exclusively borrows the connection.

Use the native observation stream exclusively when ordering matters: native,
content and catalog receive methods otherwise remove items from the same inbox.
The catalog carries application entries without persistent identities. Existing
snapshot coalescing and bounded fetching still apply. Journal acknowledgements
confirm delivery, not application input acknowledgement or action completion.

Seven Rust scripted-peer checks cover exact negotiation, all native events,
catalog ordering, allocation/whole-candidate custody, cancellation, invalid
response identity, queue saturation, malformed input, foreign epochs and
separate custody after disconnect. C `f8ca212` passes its full suite, including
`sophia_shell_files_roles_test` and `native_session_test`'s `test_input` and
`test_activation`. C helper tests use a session stand-in; these paired checks
are not production-export or physical qualification.


## Native presentation and keyboard lifecycle

Rust now supplies `NativeLauncherLifecycle` for the presentation/input portion
of C's `sophia_ns`. `observe` applies ordered decoded observations; `input`
retains an input until its response commits. Opening IDs must rise, Prepared
never enables targets, focus must match the shown candidate and current revision,
and a later exact focus supersedes the previous lease without a fabricated
lease-order rule. Activation admission disarms the opening; close and disconnect
remove input authority. A late Presented for a closed opening cannot restore it.

`enqueue_native_candidate_with_lifecycle` admits the exact candidate and its
metadata together; failed admission registers nothing. `prepare_native_input`
checks eligibility and reserves the response before an edit. Drop cancels and
retains the input; commit records its tickets and consumes it without allocation
or I/O. `service` reconciles custody, counts refused ACKs once and disarms a final
connection. No automatic retry of application effects or reconnect occurs.

The input deadline is issuance microseconds divided by 1000 plus the timeout,
saturating at the clock representation limit, matching C. It is an early host
CLOCK_MONOTONIC scheduling deadline, not proof of timely server service.
`NativeLauncherObservation::Published` exposes catalog/output announcements
before fetching completes; old local scenes are disarmed at announcement, not
merely when the replacement object is installed. Exhaustive matches must add
this variant. Consume one ordered stream; feed a snapshot after accepting it
for scene construction. The reducer does not render or install UI state.

Nine Rust lifecycle controls and the existing transport checks pass, as do
workspace tests, strict Clippy and C's full suite at `62b62f6`. C counterparts
are `native_session_test`'s focus, input, activation, catalog-invalidation,
close and terminal controls. That C helper suite uses a session stand-in;
production-export acceptance is still pending.

## Native resources and pacing

Rust now tracks allocation and resource ownership and frame demands/permits:

| Operation | Native C | Native Rust |
| --- | --- | --- |
| Acquire/resize/release | `sophia_ns_allocate`, `sophia_ns_release` | `allocate_native`, `release_native_allocation` |
| Upload | `sophia_ns_upload_begin/end/cancel`, `sophia_ns_resource_cancel`, `sophia_ss_upload_chunk` | `begin_native_resource`, `upload_native_chunk`, `end_native_resource`, `cancel_native_resource` |
| Retire/release | `sophia_ns_retire`, resource events | `retire_native_resource`, `observe` |
| Demand/cancel | `sophia_ns_demand`, `sophia_ns_demand_cancel` | `demand_native_frame`, `cancel_native_demand` |
| Construct a scene | `sophia_ns_present` | `present_native_scene` |
| Reconcile time and custody | `sophia_ns_service` | `service_at` |

Both retain at most 16 resource identities and one upload. Rust copies each
caller chunk and returns a Stored custody ticket; C borrows its buffer until
upload progress finishes. Caller writes may split the declared layout chunks.
Rust validates layout against Limits and requires Stored before another write
or End. Failed payload is not replayed; cancel the resource. Both SDKs offer explicit-resource cancellation after a refused End. C's
`sophia_ns_resource_cancel` also delegates current-upload cancellation to the
existing transport wrapper. Neither helper releases the resource identity until
its terminal event. Independent tests cover refused End, cancellation and
identity retention; C also checks queue saturation and stale generations.

A rejected resize preserves the grant. Close removes local allocation use but
waits for server invalidation before replacing an orphaned grant. Resources
retain their own retirement/release lifetime. Submitted retirement is not release;
a refused retirement restores Accepted state. The Rust scene helper uses current
allocation/scale and accepted resources, fills context generations, checks byte
bounds and consumes a permit only on successful local admission. The lower-level
candidate API still registers metadata without resource/pacing policy.

Permit time is advisory demand enqueue plus TTL, with a caller margin. Local
expiry disarms use but keeps the demand outstanding until authoritative end;
neither SDK can prove timely arrival from that bound. Tests cover candidate
refusal before and after permit expiry. C's new regression failed on `c678319`
before repair: expiry first caused an indefinite wait for the same end. The fix
preserves that terminal observation and leaves newer demands untouched.

The Rust file wire also leaked upload slots after definitively refused Begins;
a six-refusal regression failed before repair. It now releases the pending
claim and drops queued payload for vanished bindings without blocking later
records. Full Rust tests, strict Clippy and C `make check` pass; 25 Rust native
checks include paired allocation, resource, pacing and refusal cases. Export
qualification, native capture and performance claims remain separate.

## Native pointer responses

C `sophia_ns_next`/`sophia_ns_action_ack` and Rust `observe`/`action`/
`prepare_native_action` retain invocation and dismissal until their exact ACK
is admitted. Cancellation owes no ACK. Both reject activation without current
presentation, focus, revision and catalog eligibility, and permit any displayed
row rather than only the keyboard selection. Both submit activation (cause 2)
before ACK, atomically for local admission, with independent remote outcomes.
Rust additionally exposes a prepared response: Drop preserves the action and
commit performs no I/O or allocation. C exposes immediate atomic submission;
it has no separate prepared pointer handle because no local text edit occurs.

Independent C and Rust tests cover the nonselected row. Existing C controls
cover busy admission, cancellation and one activation at a time. Rust controls
also check exact encoded ACK fields, stale presentation, unknown rows, revoked
focus, dismissal, cancellation, prepared cancellation, saturated pair admission
and both split-refusal orders. Full Rust workspace tests, strict Clippy, the
final 30-test native suite and C `make check` pass. Production exports remain
pending; these are SDK-level controls.

## Owning native facade and obligations

Rust `NativeLauncherSession` owns a fresh negotiated connection, retains the
current observation, assigns transaction IDs and exposes the native resource,
allocation, pacing and response operations. `next_event` applies a head once;
`done` cannot skip input or an Action owing an ACK. Response commit consumes it;
Drop leaves it available without consuming transaction IDs. C `sophia_ns` borrows
caller-owned `sophia_ss` storage and requires exclusive submission; its cancelled
input reservation may leave unused transaction IDs. Both models avoid reuse of
issued identities.

Rust integrates bounded dispatch, descriptor/interests, transport wake deadlines
and lifecycle service. C callers dispatch `sophia_ss` then service `sophia_ns`.
Rust `obligations` matches the C scheduling hints for input, action, allocation,
candidate and permit deadlines, missing snapshots/candidates, invalidation and
lost ACKs. Action receipt plus timeout is only a hint; repeated head reads must
not restart it. Neither SDK treats these hints as server authority. Rust's
Instant transport clock and host-monotonic millisecond lifecycle clock must each
advance monotonically. C uses host-monotonic milliseconds throughout.

Rust applies fetched catalog/facts generations as their observations are returned;
the caller installs their contents before presenting. C explicitly marks fetched
snapshot generations with `sophia_ns_catalog/facts`. Rust's facade takes ownership
on construction and drops the connection on construction failure; it requires
Limits still in the fresh connection's inbox. C initialization leaves borrowed
storage ownership with the caller.

Five Rust facade controls cover initialization, retained input, response Drop,
transaction exhaustion, clocks, disconnect and action hints. C independently
checks that rereading an Action does not restart its hint, alongside its existing
head and obligation controls. Full Rust workspace tests, strict Clippy, the final
35 native tests and C's full suite pass. Rust `presented` now exposes borrowed metadata/rows for the last Presented
candidate, matching C `sophia_ns_presented`; Prepared alone never supplies it,
and close/failure clears it. Neither accessor proves current focus eligibility.
Rust `apply_native_input` and owning-session `apply_input` match C
`sophia_ns_input_apply`: reserve before editable application code, invoke once,
then choose Consumed or Stale from its result. Uneditable input invokes no edit.
Rust pre-encodes both equal-size dispositions before the callback; selecting and
committing afterwards allocates nothing. C mutates its fixed record then commits.
A Rust callback panic fails the lifecycle closed and resumes unwinding, since
external edits cannot be replayed safely; C callbacks must return normally.

Independent tests cover a declined edit's Stale ACK. Rust additionally tests both
wire dispositions, full-queue suppression, uneditable input and caught panic;
C's existing tests cover reserve-before-edit and repeated heads. Full Rust tests,
strict Clippy and C tests pass; the native Rust suite now has 38 tests. The general batch API below closes delayed non-content admission; queue configuration is described below.
These gaps still block full t333 parity and production adoption.

## General role batches and delayed admission

Rust `ShellBatchItem` covers content records/whole candidates, native records
and whole native candidates, descriptor records, indicator activations, whole
catalog candidates and catalog activations. `enqueue_shell_batch`,
`reserve_shell_batch` and `commit_reserved_shell_batch` match C's immediate
`sophia_ss_submit` and delayed `sophia_ss_reserve`/`commit` across those records.
A one-item batch supplies delayed single-record admission. Prepared Drop cancels;
delayed validation/size failure preserves credits. Local admission is all-or-none,
with a ticket and independent remote outcome per item. Input is copied.

Mixed batches use bulk credits; all-control batches use control headroom.
Native and catalog negotiation checks still apply. Catalog candidates retain
their whole-record validation and chunk limit. These lower-level operations do
not register lifecycle state or prove eligibility/response correlation; use the
role helpers for those checks. A batch does not turn server effects into one
atomic transaction. C has the same caller responsibility for raw submissions.

New Rust controls cover delayed native pairs, prepared cancellation, retained
credits after invalid direction/size, descriptor pairs, catalog role rejection,
and whole catalog/activation records. C independently submits a delayed
descriptor pair through its real session peer. Full Rust workspace tests,
strict Clippy and C's full suite pass. Existing content batch controls still
cover staged upload rollback. Production-export qualification is pending.

## Configurable queue limits

C configures `queue_slots` (1–64) and `queue_bytes` (8 KiB–512 KiB) at session
initialization. Rust `QueueLimits` configures 1–64 total records and 1 byte–2 MiB,
with separate optional control-record and control-byte headroom. Every C queue
size is representable. Rust defaults remain 64 records/2 MiB with 32 records/
8 KiB reserved from bulk use. Zero headroom selects C's shared-pool policy.
Neither configuration changes server Limits or per-record codec bounds.

Rust `set_queue_limits` requires a live queue with no admitted units or delayed
credits; prepared handles prevent mutation through their exclusive borrow.
Invalid configuration and busy resizing preserve the old limits. Settings are
logical admission bounds and do not shrink retained allocator capacity. Configure
before transferring the connection into an owning native session.

Accounting differs with storage ownership: C copies a queued record into separate
transaction storage at handoff and frees its queue credits then; at most one
additional record is in flight. Rust transfers ownership without copying and
keeps that record charged until settlement. Thus a two-slot C queue can retain
two queued records plus one in flight, whereas Rust's two-record limit includes
that flight. This implementation difference is explicit; identical settings do
not promise identical admission timing or memory use.

Independent descriptor tests exercise two-record shared pools and document that
boundary. Rust controls cover byte/record headroom, delayed credits, invalid
limits and attempted resize while the wire owns bytes. Full Rust workspace
tests, strict Clippy and C `make check` pass. Production export checks remain
pending under t333.

## Shell session operation audit

| C operation | Rust counterpart | Ownership or control difference |
| --- | --- | --- |
| `sophia_ss_open_fd[_staging]`, `open_attached[_staging]` | `Connecting::direct/attached`; blocking `connect_files/from_attached` | C borrows fd/storage; Rust owns the pipeline. Both support caller-driven startup; see [startup controls](../guides/shell-startup.md). |
| `state`, `limits`, `refusal` | construction result/`welcome`, Limits observation, typed errors | Rust returns admission refusal during connection rather than retaining a half-initialized session for querying. |
| `poll_events`, `dispatch` | `AsFd`, `io_interest`, `dispatch` | Whole-call budgets and monotonic-time rules above. |
| `record_bytes`, `submit` | `shell_file_*_bytes`, `enqueue_shell_batch` | Both size application candidates without allocating or reserving capacity; Rust validates a supplied header. See [sizing](../guides/shell-sizing.md). |
| `reserve`, `commit`, `cancel` | capacity tokens and `commit_reserved_shell_batch` | Same all-or-none admission; Rust prepared handles additionally borrow exclusively and cancel on Drop. |
| `outcome` | `custody_result` | Retained unknown versus evicted/unissued distinctions above. |
| `event`, `consume` | `journal_event/consume_journal_event`, `set_automatic_event_delivery`; typed `take_*`; native `next_event/done` | Rust can retain a borrowed typed journal head until explicit consumption, or automatically deliver owned observations. Retained heads remain readable after local close. |
| `object`, `object_result` | `pending_snapshots/request_snapshot`, `prefetch_snapshot`, `snapshot_failure/take_snapshot_failure`, typed observations | Rust defaults to automatic fetch/retry; explicit fetches retain failures and allow retry. Both validate identity before releasing journal holds. See recovery and delivery limits above. |
| `request_status`, `take_status` | `ShellConnection::request_status`, `take_status` | Optional `status` line on the admitted connection (Sophia t257, `spec/sophia-shell-files.md`). One read at a time; the event and acknowledgement cursors do not move. A request is refused (C `BUSY`, Rust `QueueSaturated`) while a status read is in flight, a result is untaken, or an image discovery pass is in flight; discovery waits for a status read in flight and never for an untaken result. Every read stays within the open's iounit. Both validate during dispatch the exact negotiated epoch and capability mask (`selected=none` is refused) and the journal bounds. Only ENOENT on walk means unsupported; any other refusal or line ends the session, taken or not. No deadline, as for an object fetch: the caller bounds its wait and tears the session down. C reuses the image-discovery file reader; Rust keeps a separate slot with the same observable rules. |
| `ack_limit`, `ack`, generic `obligations` | `journal_progress`, `acknowledge_journal`, `set_automatic_journal_ack`, readiness and retry wake deadline | Rust defaults to automatic ACKs and counts SDK-retained events; C counts caller-consumed events. Both preserve snapshot barriers. Delivery ACK is separate from application input/action ACK. |
| `upload_begin/chunk/ready/pending/end/cancel` | resource records and Stored tickets; native upload helpers | C borrows chunks; Rust copies them and exposes custody. In-flight/queue accounting above. |
| `close` | `ShellConnection::close`, `NativeLauncherSession::close` | Local terminal classification without I/O. C leaves borrowed fd open; Rust keeps its owned fd until Drop. |

Local close preserves observed Submitted, classifies an issued uncertain submit
as Unknown and unsent tails as DroppedUnsent, releases delayed credits, blocks
new work and removes retry deadlines. Rust close is idempotent and retains
already-decoded observations. The native facade also disarms retained input and
lifecycle authority. Three Rust controls and C's existing staged/issued/retained
custody controls pass, alongside full workspace tests, strict Clippy and the full
C suite (43 Rust native tests).

Both SDKs now expose manual object scheduling, retained journal delivery and
allocation-free candidate sizing. Rust keeps automatic delivery as its default;
the controls and ownership differ as documented above. Codec coverage alone
does not prove full parity. The complete role audit and release/export gates
remain under t333.

## WM protocol foundation; session client pending

Rust `sophia-wm-protocol` extracts Sophia's neutral WM file codecs and passive
policy values at `1d071c144199548b55d8c42a961aa3e13b60ef74`. Its API/schema/docs
and golden corpus match the C SDK contract pins byte for byte. It imports no
Engine, X11, IPC or authority owner. Source paths and hashes are in the crate's
`EXTRACTION.md`; shared OutputId/TransactionId remain SDK identifiers.

The crate provides file envelope/section/submit/ACK validation; Limits and
capability negotiation; all profile handoff commands/completions; complete
snapshot/configuration/projection records and extension rows; every Cycle
cause; dirty/session-operation records; outcome and presentation receipts.
The 71 extracted controls cover literal envelopes, golden rows, capability gates,
truncation/reserved bytes, complete arrays and neutral semantic validation.
Full Rust workspace tests, strict Clippy and C's independent suite pass.

This is the codec foundation, not the missing WM session. Rust still needs C
`sophia_ws` equivalents for direct and already-authenticated attached startup,
caller-clock bounded dispatch/readiness, exact negotiation, retained event head,
submission/ACK custody barriers, immutable same-ID retries, fixed deadlines,
64-ticket retention, optional domain transaction allocation, Cycle-bound
snapshot identity/EOF checks, release and explicit close. No profile activation,
scene commit or application authority follows from codec-valid records. Paired
session and production-export tests are required before WM parity is complete.

Rust's developing `sophia-wm-client` now maps C's candidate record union to
`Candidate`: profile Prepared/Active/RolledBack, Configuration, Dirty,
Projection and SessionOperation. `encode` validates the selected capabilities
and supplied identities, then owns immutable bytes. Profile transaction IDs
remain server echoes; only configuration, projection and session operations
contribute a domain transaction. Five tests cover every variant, a literal
Dirty record, caller mutation, missing capabilities and invalid identities.
These are preparation APIs only: no admission, retry or custody is claimed.
The C implementation is unchanged; the session checklist above remains open.

The provisional Rust startup driver now opens API/Limits/events/submit/ACK on
a versioned pipeline, either attaching for supplied-admission fixtures or
continuing the authenticated root. It validates bounded objects through EOF,
refuses impossible offers and undersized control iounits, retains one deadline,
and shares a byte/syscall budget across at most 32 dispatch rounds. Five scripted
peer tests cover fragmentation, no reset/reattach, malformed files, clock rules,
expiry without sending and capability refusal. Strict Clippy passes. C's
`wm_session/bootstrap.c` remains the counterpart; no C implementation changed.
Rust startup is not negotiation: it issues no candidate and claims no custody.
Direct nonblocking version negotiation, final handoff-capacity checks, the
session driver and production-export tests remain required before release.

Rust's provisional journal now assembles all WM event kinds, validates
capability selection and scans transport controls behind a retained application
head. Consumption never acknowledges beyond that head. Malformed records stop
the scan; valid earlier controls remain established. Record/byte bounds, epoch
and sequence checks, and a fixed fragment deadline match C's
`wm_session/events.c`. Eleven independent literal-record tests cover retained
heads, custody ordering, malformed barriers, every fragment split, deadlines,
64-record retention and capability dependencies. The 21 WM client tests and
strict Clippy pass. The transport-control callback still needs the submission
driver's ticket validation; this is not an integrated custody or session gate.

Rust's provisional submission state machine now owns one immutable candidate,
keeps 64 custody results, allocates independent domain IDs and waits for the
Submitted ACK before the next transaction walk. It retains candidate bytes and
submission ID across EAGAIN, with a later-pass requirement and 4–256 ms backoff
or journal progress. Submitted wins either reply ordering; EALREADY requires
that observation. Disconnect preserves Submitted/refusal and distinguishes
unissued work from uncertain submission. Nine tests cover these rules, partial
writes, deadline bounds, history eviction and the journal-control connection.
All 30 WM client tests and strict Clippy pass. C's counterpart remains
`wm_session/submission.c`. The Rust operation driver must still connect this
state machine to actual pipeline tags, ordered reply draining and terminal
handling; scripted session/export qualification is not yet established.

Rust `Session` now joins startup, journal and submission on the actual 9P
pipeline. It owns request tags, processes journal replies before submission
replies, preserves final custody on EOF, services ACKs and exposes readiness,
deadlines, retained events, domain allocation and close. One dispatch shares
its budget across bounded rounds. Unix-socket peers exercise startup through
negotiation and application submission, both reply orders, EAGAIN, ACK barriers
and EOF after Submitted. All 32 WM client tests and strict Clippy pass.
This closes the driver connection gap above, not WM parity: snapshot fetching,
direct nonblocking version startup, handoff-capacity validation and complete
paired production-export qualification remain. C's existing driver is unchanged.

Rust now exposes `request_snapshot`, `snapshot_result` and `release_snapshot`
against C's `sophia_ws_snapshot` family. A request freezes the retained Cycle's
epoch, transaction and scene generation. The driver bounds bytes to 1 MiB,
checks the declared length and EOF, and waits for clunk before exposing decoded
rows. It allows one fetch/result, retries only pre-open EAGAIN with bounded
backoff and never extends the original deadline. Socket-peer scenarios cover
fragmented reads, Cycle consumption, pre-open retry, identity/length/EOF
mismatches, read/clunk refusal and expiry. All 35 WM client tests and strict
Clippy pass. Direct nonblocking version startup, handoff capacity checks and
paired export qualification remain; no production pin or C implementation changed.

Rust now supplies nonblocking `VersionHandshake` and WM `Connecting::direct` /
`attached`. Constructors perform no socket I/O; version, fixed-file startup
and role negotiation retain one caller deadline. Handoff verifies quiescence,
the exact sole root, eight request slots, sixteen fids, msize at most 64 KiB,
and input capacity of two negotiated messages plus 64 bytes for parallel reads
and scalar replies. C already exposes nonblocking version/session startup and
checks its caller-storage capacity; its storage model needs no matching layout.
Six generic handshake tests cover fragmented replies, errors, expiry and
unconsumed following bytes. WM socket tests now use the nonblocking entrypoint;
four added controls cover capacity, root ownership, deadline continuity and
invalid offers. The workspace suite, added tests and strict Clippy pass.
These close the startup gaps above. Complete WM operation/error coverage and
paired production-export qualification still gate release and pin adoption.

The [WM operation matrix](wm.md) now maps every C session entrypoint,
ownership differences and remaining qualification. Rust adds the passive
obligations view and fixes Connecting's missing negotiation retry wake.
The socket regression advances to the advertised EAGAIN wake, not the much
later bootstrap deadline; terminal flags and snapshot readiness are checked.
Subsequent changes add startup introspection, paired fault checks, supplied
production exchange and protected admission/revocation; [WM parity](wm.md) records
their exact scope. Release and pin adoption remain open.

## Output protocol foundation

Rust now provides `sophia-output-protocol`: API-1 envelope, controls, Limits,
topology and proposal codecs with passive output values. It is extracted from
signed Sophia `ad2fa4962ba1e7626b601e1a5b6b0ab95324bfc3`; the extraction
manifest records 21 original source hashes and the adaptations. Its schema
and normative file contract match the C SDK byte for byte. All 30 extracted
tests, the Rust workspace suite and targeted strict Clippy pass.

This matches the C `sophia_output_files.h` codec surface, not the session
in `sophia_output_session.h`. Rust still needs startup, observe-required
negotiation/refusal, proposal custody/retry, automatically fetched topology
with exact publication/Qid identity, ordered events/ACK barriers, external-loop
service and terminal/recovery behavior. Output qualification remains open.
Candidate syntax must preserve semantically invalid values for the server's
topology owner to refuse; client parsing cannot assume authority.

The [output operation map](output.md) now tracks provisional Rust
fixed-file startup and the remaining session operations. Startup shares one
deadline, validates API/Limits through EOF, opens the role files and preserves
an authenticated root without reattaching. Seven socket tests and strict
Clippy pass. The provisional immutable submission lane now has nine tests for
custody, retry, deadlines and output-specific domain/refusal rules. C independently
checks out-of-order domains and EALREADY refusal through both constructors.
The provisional journal now validates negotiation/refusal and ordered events,
with seven literal-wire tests. C independently checks all six outcome kinds
and held-head ACK ordering. The provisional topology fetcher now checks publication identity through EOF
and clunk in five matched-reply tests. A developing session now joins the components, with three independent socket
tests for topology, final refusal ACK and unsent expiry. Complete proposal,
terminal and production tests remain. See output map revision 5 for limits.

Output map 6 adds the nonblocking connecting facade and integrated direct/attached
proposal retries, immutable bytes, out-of-order domains and ACK/clunk barriers.
The 35 Rust output tests and C suite pass; terminal and production gates remain.

Output map 7 adds paired terminal socket checks and the shared
[ownership/recovery guide](../guides/output-client.md). These are supplied-admission
checks, not protected grant revocation or production-export qualification.

Output map 8 records both independent SDK peers passing the same production
output worker exchange. Admission and topology-validation outcome are supplied;
protected launch, Engine application and release qualification remain separate.

Output map 9 records independent C/Rust protected launch, admitted-root handoff
and idle revocation, retaining negotiation custody. In-flight proposal revocation
and release-wide qualification are not established by this result.

[Experimental lock parity](lock.md) map 6 records the integrated Rust
Session and nonblocking Connecting facade, including explicit retry, retained
journal/object state, custody, 1–8 upload writes and draining cancellation.
Thirty-seven Rust tests and C's independent lock suite pass. Scripted socket
peers prove control progress and immediate cancellation readiness with held
upload replies. Production/protected-launch and release gates remain open;
the pinned lock contract is still draft.

Lock map 7 adds paired candidate C/Rust production upload/presentation and
protected idle-revocation gates. The new C obligations query matches Rust's
passive progress inspection without exposing private state. SDK reauthentication,
in-flight upload revocation and the release-wide negative-case audit remain open.
Lock map 8 adds paired protected revocation of an unfinished upload with a
settled prefix and queued tail. [Administration](admin.md) now pins the
accepted file contract and names the missing operations in both SDKs. Broker
files remain design-only under Sophia t314; portal requester and recipient
interfaces need separate typed coverage and must not share authority.

Admin map 2 adds equivalent allocation-free info decoding in C and Rust.
It validates service identity and advertised timeout fields only; neither
SDK yet has an administrative session client.

Admin map 3 adds borrowed invocation/status decoding and bounded invocation
encoding, including all ten outcomes and unchanged output on failure.
Catalog and administrative session support remain missing in both SDKs.

Admin map 4 adds bounded, allocation-free complete catalog decoding and
binary-search membership lookup in both SDKs. Administrative session support
and its production gates remain missing.

Admin map 5 adds matched-reply snapshot state machines in both SDKs, with
reusable storage and EOF/clunk barriers. The full administrative connection
driver and its production qualification remain missing.

Admin map 6 adds paired pipeline startup, bounded dispatch and same-connection
handoff through info/ctl. Command sessions and production qualification remain.

Admin map 7 adds paired immutable invocation custody and caller-driven status
scheduling, retaining uncertain and confirmed outcomes distinctly. Full session
integration and production gates remain.

Admin map 8 adds integrated same-connection sessions, retained catalogs,
monotonic command IDs, pending-only status snapshots and terminal custody.
Paired scripted socket exchanges pass; production qualification remains.

Admin map 9 adds nonblocking caller-connected socket facades and shared
ownership/recovery guidance. Startup deadlines and I/O budgets span phase
transitions. Production and release qualification remain open.

Admin map 10 adds paired production-export completion, stale-catalog refresh
and admission revocation after owner claim. Service loss and release-wide
qualification remain open.

Admin map 11 adds paired production service teardown before and after owner
claim, preserving client uncertainty and the server's queued/dispatched boundary.

Admin map 12 adds explicit fresh-service recovery with a different command,
preserved old uncertainty and isolation from an old ticket's late completion.

Admin map 13 adds paired abrupt service-process death before/after claim,
with retained uncertainty and no automatic retry.

## B3 upload window (working candidate)

Zero and oversized pixel Rwrite counts fail the connection in both SDKs without
resending. Rust retains Unknown custody for an issued unit whose invalid reply
establishes no accepted prefix; an oversized count cannot establish Stored on
terminal cleanup. Independent regression tests cover both invalid counts. C's
borrowed-buffer API exposes terminal failure rather than per-chunk custody.

Window regressions also cover terminal-event draining, head ESTALE, and partial
transport frames during refill. Rust tests cancellation with four issued and four
unissued chunks: confirmed writes remain Stored and unissued chunks become
DroppedUnsent after the peer's terminal status, not because enqueuing Cancel
preempts the outbox. An explicit Rust ResourceCancel follows already-queued
chunks of its resource. C refuses a caller cancellation while its borrowed upload buffer
is outstanding; a terminal resource event still fences and drains that window
before clunking and releasing the buffer. Neither shell SDK flushes upload tags.
Rust's slow-reader test forces kernel socket backpressure; C's one-byte dispatch
budget forces partial SDK output across calls. Both verify ordered window refill.

The shell client keeps up to four adjacent same-resource canonical upload units
in an inline window. Each retains its payload charge and custody ticket. Replies
match by tag but settle in issue order; a returned credit permits the next chunk
without waiting for the entire burst. Records and resource changes stop gathering.
Fragmented prefixes are confirmed sequentially; the final fragment can overlap
following units. Every write respects iounit and the canonical unit boundary.

Short writes and EAGAIN drain invalidated tails before resuming at the confirmed
cursor. Only EAGAIN backs off. Fencing prohibits recovery, and terminal status
drains outstanding replies before clunk. End waits for all upload units to settle.
Both SDKs close the writer after draining a permanent head refusal, cancelling
that resource before End. Rust previously kept the binding after refusing one unit;
later chunks now cannot resume that abandoned binding.
Five request credits remain reserved for control work. The fixed window adds no
per-burst allocation and does not change the caller API.

The paired C candidate windows a borrowed multi-chunk buffer, rather than Rust's
separate outbox units. A one-chunk C call usually has depth one. C can window
fragments and retries after event/ACK progress or time; Rust retries on time.
C retains its unconsumed-event refill gate and confirmed-ACK transaction barrier.
These scheduling differences remain explicit. C adds a low-level upload_retry
call; its high-level session owns the independent timer. Its client/session
layouts and default request storage grow, requiring consumer rebuilds.

Independent window/recovery tests pass locally; exact signed B3 revisions, export
adoption and native performance remain pending. Counts come from scripted peers
and instrumented captures, not a new production metrics API.


## Optional shell r10 DMA capture, 2026-10-22

Rust `ShellConnection::enable_dma_image` / `NativeLauncherSession::enable_dma_image`
select a DMA adapter only after content, owned-ring and DMA capability bit 14
are granted. The ordinary `enable_image` stays owned-ring. Both accept mask 6
in discovery; a ring-only connection receives ChannelReady mask 4.
`image_begin_dma_buf(metadata, fd, offset, stride, now)` offers one completed
LINEAR XRGB8888 plane. `ImageProducer::begin_dma_buf` is the lower-level API.
The producer validates the format row and actual FD span and size independently
of logical `width * height * 4` bytes; it sends no Source before ImageAdmitted.

The descriptor is returned on refusal before custody. After transfer the caller
must retain the backing allocation and must not write it until exact
SourceReleased. Accepted alone does not settle custody. Cancellation reserves its
control queue entry before marking the offer; disconnect is Unknown, not proof
of GPU completion. Native adoption requires Accepted and CaptureComplete and
rechecks the current grant and bounds. Lock and sealed r9 behavior is unchanged.

C counterparts are `sophia_ip_begin_dma_buf` and
`sophia_ss_image_begin_dma_buf` with the `dma_buf` adapter setting. Signed C
`3ccc7d04c28309ebed6fd53f399af7c7a5682d80` includes the positive adapter flow,
checked actual FD size and plane span, exact opaque format row, and native
adoption controls. Both adapters select one producer lifecycle per connection:
DMA mode does not register an owned ring; the default mode stays owned-ring.
Both require CaptureComplete for native DMA adoption and accept a ring-only
ChannelReady mask 4 from a server advertising mask 6.

The C full check and Rust producer/client suites pass. Independent supplied-memfd
checks cover admission-before-send, status-before-release, exact release custody,
native adoption and CPU compatibility. Final paired revisions belong in Sophia's
verified snapshot manifests. These checks prove packet shape and custody only.
Real GPU completion, device identity, immutable capture and performance remain
t339 native qualification gates.

## SFT passive codec parity, 2026-11-04

The independently implemented C and Rust codecs use the signed Sophia r13
contract and its 16 exact wire vectors. Neither language delegates to the other.

| Operation | Rust | C |
| --- | --- | --- |
| Values | `ShellFrameRecord`, `ShellFrameCommit`, `ShellFrameStreamKey` | `sophia_sft_record`, `sophia_sft_commit`, `sophia_sft_key` |
| Size | `shell_frame_record_bytes` | `sophia_sft_record_bytes` |
| Encode | `encode_shell_frame_record` | `sophia_sft_encode` |
| Decode | `decode_shell_frame_record` | `sophia_sft_decode` |
| Submission receipt | `*_shell_file_submitted_at_revision` | `sophia_sf_*_revision` |

All entry points require explicit revision 13. SFT itself requires negotiated
content authority, owned-ring bit 15 and bit 18, checked by the connection rather
than inferred from bytes. The old/default codecs still refuse the new kinds.
An r13 Submitted receipt preserves the actual Open/Close/Commit kind. Existing
client negotiation and producer APIs do not enable SFT.

Both codecs check the complete record/granted byte ceiling before reading scene
rows, the exact one-surface/count/optional-payload layout, zero reserved fields,
grant/output/allocation/facts coherence, two-slot source shape, the 4 MiB absolute
image bound, predecessor exclusion, refusal kinds and Prepared/terminal credit
rules. Registered capacity, fresh authority, allocation limits, admission and
exactly-once completion remain host duties.

Rust decoding owns its scene vectors; encoding writes into one allocated buffer
without copying rows or building a temporary candidate. C uses fixed-size,
caller-owned values/buffers, allocates nothing, and does not borrow decoded input.
C input/output buffers must not overlap. Invalid input leaves C output unchanged;
an invalid value or short encode buffer leaves destination and written unchanged.

Evidence: `~/.local/state/sophia-frame-sdk-codecs-01`. Shared goldens and targeted
refusals cover all seven record kinds and all image/retirement flag combinations;
12,056 deterministic mutations agree, and accepted cases round-trip canonically.
Tests also cover maximum row counts and explicit-r13 submission receipts. The C
parser path passes ASan/UBSan using system Clang. Full SDK checks and exact source
identities are recorded in the evidence receipt and the separate push receipt.

This is passive wire-codec parity only. It is not owning-session/producer parity,
production-export admission, fragmented-write/backpressure qualification, model
trace validation, or native performance/security acceptance. Those gates remain
open before host exposure or default enablement. No SDK vendor pin changes here.

## SFT typed client transport, 2026-11-04

Both owning connections can explicitly negotiate r13 with content authority,
owned-ring bit 15 and SFT bit 18. Neither default negotiation changes. Both
refuse missing authority or Limits, unsolicited SFT, and the incompatible
sealed-image, DMA-BUF, draw-list and W2 bits. Bar, dock, launcher and descriptor
startup use their existing role policy as well as this SFT gate.

Rust exposes `ShellConnection::reserve_frame`, `enqueue_frame` and `take_frame`;
manual delivery exposes `JournalRecord::Frame`. C uses the existing
`sophia_ss_reserve`/`commit`/`submit` and `sophia_ss_event`/`consume` with
`sophia_sf_record.value.frame`. The explicit `_revision` C codecs also accept
these values at r13; the default codecs still refuse them. Passive C types now
live in `sophia_shell_frame_types.h`, shared by the codecs and file client.
Rebuild C consumers and bindings against matching headers and libraries: the
public record union has grown. Rust exhaustive matches on journal records must
handle the new variant.

Open, Close and Commit each occupy one whole transaction in the existing
bounded queue. A Commit's embedded image is not separately submitted as a
legacy image offer. Requests must fit both the absolute 8192-byte ceiling and
the granted candidate-byte limit. Caller input remains owned by the caller on
refusal; a cancelled reservation sends nothing. Queue admission and Submitted
custody do not grant frame credit. EAGAIN retries the same submit identity and
staged bytes without rewriting the transaction. Disconnect keeps the existing
unknown-custody rule; never replay an uncertain request into another connection.

Frame events use the shared journal sequence and ACK boundary. Manual delivery
keeps an event until consumed; automatic delivery queues a typed event once.
Malformed or wrong-epoch events fail closed before any later buffered event.
The low-level typed API does not correlate a terminal with an owning stream:
the caller must match the full stream key and candidate generation before
using a returned credit, whose owner-clock deadline is opaque to the client.

Evidence: `~/.local/state/sophia-frame-client-transport-01`. Independent scripted
9P tests cover exact negotiation, all four Commit layouts, whole custody,
reservation cancellation, retry without restaging, granted-byte refusals,
manual ACK retention, queue-full refusal and malformed-event quarantine.
Existing queue/custody suites also run on both implementations.

This is a typed transport checkpoint, not a complete owning SFT producer.
Stream-credit/key tracking and the embedded-image adapter ownership join are
still pending; the image adapter remains restricted to its existing revisions.
There is no production export enablement, SDK pin update, native run, trace
validation or performance claim in this checkpoint.

## SFT owning stream credit, 2026-11-04

Rust `FrameStream` and C `sophia_ss_frame_stream` now own one frame credit and
completion correlation for a stream binding. Open/Commit/Close use the existing
connection and queue; their owners change only after queue admission succeeds.
No new socket, thread, timer, allocation or independently renewed credit is added
by this state machine. The caller supplies grant-wide monotonically increasing
stream/candidate identities; separate owners do not allocate identities globally.

Open starts without credit. Only the matching Opened grants it. Commit reserves
it after queue acceptance; neither Submitted nor Prepared returns it. A matching
terminal returns at most one provisional credit when its owner-clock deadline is
nonzero and the stream is still Open. The deadline is never compared with client
time. A typed Commit refusal releases the local reservation, since the host did
not spend credit, but the local candidate generation stays spent. A refused Open
does not spend its proposed stream id. Shape/binding/queue refusals leave the
owner unchanged; malformed, duplicate or mismatched observations enter Unknown
and preserve outstanding work without admitting more.

Close stops admissions immediately after its queue acceptance. Closed may arrive
before or after an accepted frame's terminal; both must drain before reopening.
An automatic Closed uses the opening transaction and can race a queued explicit
Close. The outstanding close reply must drain too, normally via FrameRefused.
A refused Close is retryable but never reopens admissions. Close uses a transaction
distinct from Open, so automatic expiry stays distinguishable. Reopening retains
local identity high-waters and stays within the same grant. Disconnect/revocation
enters Unknown permanently; never recreate or reset an owner to evade custody.

Route SFT events in journal order exactly once; this API does not consume or ACK
them, update native presentation targets, render, or retire resources. C fields
are SDK-owned and initialized once to zero; do not copy a live owner. Rust is
owned and non-Clone. These are frame-control obligations only: source-slot and
resource owners remain independent, and `frame_work_drained`/`frame_drained` do
not establish source release or resource reclamation. Embedded-image reservation,
stream/source atomic queue admission, real producer integration and model trace
validation remain the next gates. The transport's low-level APIs remain available
for conformance; they do not inherit this owner automatically.

Evidence: `~/.local/state/sophia-frame-client-stream-01`. Paired scripted 9P tests
cover single credit, queue rollback, Prepared, duplicate and wrong-tuple terminals,
refusals, both close/terminal orders, automatic-close/explicit-close races,
reopening and authority loss. No host pin update, default enablement, native
launch or performance claim. This extends the typed transport checkpoint; it
does not declare the complete SFT owning producer ready.

## SFT copied-source admission join, 2026-11-04

Explicit r13 clients can now attach the existing owned-ring image adapter with
exactly two slots. Negotiation remains opt-in: content, owned-ring and SFT must
be requested and granted; sealed, DMA, draw and retire-on-present capabilities
remain excluded. Discovery, D4 registration and the descriptor handoff retain
the r10 image-channel mapping. Separate legacy Offer submission is refused on
this connection; the whole FrameCommit contains its single copied-source offer.

Rust `FrameStream::submit_ring` takes a Commit without an image and fills a free
mapped slot directly through a closure. It validates the binding and exact
embedded offer, reserves the existing queue, then publishes the generation word,
queues the frame and reserves credit without intervening I/O or fallible work.
A refused queue or unwinding fill spends no offer, slot generation, candidate or
credit; the supplied record is restored before the fill runs. The lower-level
`RingSlotFill::offer` preview and allocation-free `commit_offer` support this
join; a preview must never be sent before publication succeeds.

C `sophia_ss_frame_submit_ring` joins the same ownership using a caller-filled
free slot from `sophia_ss_image_ring_pixels`. It restores the supplied record,
queues validated bytes without pumping, publishes the slot and reserves credit,
then runs the existing nonblocking pump. All validation/capacity failures precede
publication. The public image state grew; rebuild C clients with matching headers. Rust
source failures use the added `ShellClientError::Image(ImageAdapterError)` variant;
exhaustive error matches must handle it.
Both APIs return the ordinary custody ticket and an offer id. Caller storage
must not be modified while owned, including after local timeout.

Submitted proves transport custody only. Prepared or a terminal proves frame
admission but never releases pixels. Only matching ResourceStatus followed by
exact SlotReleased settles an admitted source. A matching FrameRefused before
admission, or a definitive transport refusal, can release a source that has no
admission/status evidence; its offer and generation remain spent. A contradictory
refusal after Prepared/status, wrong correlation, unavailable custody or journal
loss fails closed and preserves Unknown source ownership. A semantic refusal
may restore frame credit; a transport failure does not. Continue routing every
frame event to the stream owner and retain source/resource owners separately.

Independent scripted 9P peers with real SEQPACKET/mapped-ring handoff cover
queue rollback, exact embedded bytes/no legacy Offer, credit reservation, both
busy slots, exact release, refusal/retry identities, Prepared-before-refusal,
wrong correlation and disconnect. Rust also checks fill unwind. These are
SDK conformance checks, not host import, real Lom/reference producer adoption,
model trace validation, native qualification or a performance result.

## Worker-owned ring fills, October 30, 2026 — C parity recorded

Rust source `5d89565266c3a066c32c2eebac6fad40dc1d0a66`, based on
`0706ea2c78cd16ba59ed209620354f30a2c78906`, adds `OwnedRingSlotFill` and
shell-client acquire/commit/abort operations. The worker owns the mapping;
the owner continues protocol dispatch. Failed commits retain the loan, explicit
abort spends nothing, and abandoned loans fault the ring without reclaiming
memory from a live worker. Successful commit still requires status plus exact
SlotReleased before reuse/adoption. README documents the caller's deadline and
completion-wake obligations. There are no new wire records or capabilities.

Read-only C comparison: signed `3ccc7d04c28309ebed6fd53f399af7c7a5682d80`.
`src/shell_session/ring.c` already separates `sophia_ss_image_ring_pixels`
from `sophia_ss_image_ring_offer`. The former returns a raw payload pointer for
a free slot; it does not reserve that slot. The latter rechecks readiness,
identity/layout and control capacity before offering. `sophia_ss_image_close`
unmaps the memory through `sophia_ip_ring_close`.

C counterpart: signed `9adb3c5b83a52baf2a8728cb10fcf821d1d6729b` (tree
`cd509040abad184ee9afdf1a7d1ee01a77accfa8`, parent `3ccc7d0`). It adds no C
public API, ABI or production behavior. `sophia_shell_image.h` and
[the worker rendering guide](../guides/owned-ring-worker.md) document caller-owned custody, and
`src/tests/owned_ring_worker.h` adds real-pthread scenarios to
`shell_image_test`. The exact tested tree passed `make check` (74 test
binaries), including five worker scenarios:
- owner dispatch with a worker parked mid-fill, then exact SlotReleased,
  forget and a second real fill;
- local abort and validation refusal without spending an offer ID or slot
  generation;
- control-write backpressure (`AGAIN`) and retry with payload and header
  unchanged;
- session loss while the worker still holds the payload;
- image-channel closure while the worker still holds the payload.

It also passed the Nim binding check. Three source mutations were killed
(unmap on ring failure, pixels for a non-FREE slot, offer after CLOSED), and the
source was restored to the base blob. The SIGSEGV kill site of the unmap mutant
is inferred, not traced.

This is **behavioral parity under documented caller ownership**, not equal
enforcement. Rust's `OwnedRingSlotFill` excludes competing uploads, binds
producer instance and byte length, carries the mapping past producer
destruction, and faults the ring when a live loan is dropped. In C:
- `ring_pixels` reserves nothing, and the caller enforces one fill per image
  with no other pixels/offer call meanwhile;
- the worker calls no SDK function;
- completion must hand off with a real synchronization edge;
- the owner offers exactly the rendered geometry after revalidating identity;
- no saved result is offered across close/init;
- `sophia_ss_image_close`, reinit and destruction wait for the worker join,
  because image close unmaps immediately while dispatch and disconnect do not.

The C fixtures prove the valid sequence, not refusal of misuse.

**Still open:** each C or Rust consumer (including Lom) must qualify its own
completion, stale-result, cancellation, wake and destruction paths. Native
presentation, default adoption and performance are unqualified. This record
alone does not update Sophia's verified SDK pins or promote production direct
fill.

## SFT worker-fill integration, 2026-11-04

The SFT branches now retain the worker-fill contract already used by Lom:
Rust's signed `99b05e345be34678128733bf0166ded85b06239a` lineage and C's signed
`9adb3c5b83a52baf2a8728cb10fcf821d1d6729b` caller-ownership proof. Rust offers
`FrameStream::submit_ring_fill` for a returned `OwnedRingSlotFill`; C uses its
existing `sophia_ss_frame_submit_ring` after synchronizing with the fill worker.
Neither path adds a pixel copy or changes the wire grammar.

Rust validates the producer instance and exact loan length before queueing. Both
reserve the whole frame before publishing the source generation and spending
credit. Queue pressure retains the completed bytes for retry without rerendering.
No separate legacy Offer is emitted. Prepared and terminal credit remain separate
from ResourceStatus/SlotReleased, and conflicting admission/refusal evidence
keeps the source Unknown. Rust's legacy owned-fill commit is refused on r13, as
its other legacy upload methods already are. Acquire and explicit abort still
work; no abandoned worker mapping is reclaimed by protocol dispatch.

The new paired tests drive the real 9P/image-channel fixtures while a worker is
parked mid-fill, then join it, refuse admission under queue pressure, retry the
same bytes and require exact source release. Rust also checks foreign and wrong-
length loans, pre-admission refusal and contradictory Prepared evidence. The C
worker obeys [the worker rendering guide](../guides/owned-ring-worker.md): it calls no SDK function and joins before close.
Rust enforces unique loan ownership; C caller discipline remains a documented
requirement, not an equivalent memory-safety guarantee.

Evidence and exact paired revisions: `~/.local/state/sophia-frame-worker-fill-01`
and its publication receipt. The r13 legacy fallback policy still needs to be
joined with per-output stream drain during real producer integration; this API
alone does not enable a legacy offer on an r13 connection. Real Lom/reference
adoption, host negotiation, trace validation and native qualification remain
open. No performance or production-enable claim.

## SFT drained-image fallback, 2026-11-04

Rust `FrameStream::commit_legacy_ring_fill` and C
`sophia_ss_frame_legacy_ring_offer` explicitly resume ordinary owned-ring uploads
on the same r13 connection after that output stream closes and drains. Both
require the exact grant, output, allocation and facts binding. No pending or
Unknown SFT source may remain for the output: frame completion and Closed alone
do not release pixels. Source status plus exact SlotReleased remains necessary.
The ordinary legacy entry points still refuse r13; no protocol or ABI layout
changes are introduced.

Successful admission emits the existing legacy Offer and preserves registered
ring storage and accepted resources. Follow normal image settlement and then
FrameDemand/FramePermit/Candidate. This operation grants no frame credit and
never reconnects. Keep that output binding on legacy submission until a new
binding is selected; the actual producer owns this policy. It must freshly
validate render identity, retain the displayed lease, and finish source drain.
The host independently checks mode at admission; a client check is not authority.

Rust refusal retains the completed `OwnedRingSlotFill`; success makes it inert.
C returns the existing `SOPHIA_IPR_*` image result codes and preserves its
caller-owned slot rules: synchronize worker completion before offering and join
before closing/unmapping. Neither implementation adds a staging pixel copy.
Paired tests cover Open, Closed with a frame still outstanding, terminal before
source release, Accepted without release, exact release, the normal legacy
Offer bytes and settlement, wrong binding, empty/Unknown owner, and connection
closure without consuming the filled storage.

Paired source bases are Rust `397a94bab26dc7fe459e98d1d574ee3622398519` and
C `8d1fb091a3407e5bb65a7f484ed29b9154cae8b4`. Evidence and exact publication
revisions are recorded in `~/.local/state/sophia-frame-image-fallback-01` and
its adjacent publication receipt. Real producer integration, host import,
production negotiation, runtime traces and native qualification remain open.

## SFT initial retained images, 2026-11-04

Rust `FrameStream::commit_initial_ring_fill` and C
`sophia_ss_frame_initial_ring_offer` establish existing owned-ring resources
before the output owner's first Open. They require an unused, Closed owner and
an explicit key matching the upload and current grant. Opening, Open, Closing,
previously opened Closed, and Unknown owners refuse without spending the source.
Ordinary r13 image-upload APIs remain disabled; the host independently checks
that no open/draining stream owns the output before scheduling any legacy copy.

Initial establishment is not an unsupported-frame fallback: it grants no credit
and selects no frame path. Settle these ordinary uploads before opening SFT;
then retained layers can coexist with its at-most-one new image per frame.
Never replace an owner to bypass Unknown or a live stream. Once an active SFT
update is unsupported, use the separate drain-before-fallback API and keep that
binding on legacy. Neither API flattens regions, discards resources or reconnects.

Both implementations reuse the fallback upload validation and pending/unknown
SFT-source checks. Rust returns an inert worker fill only on admission; C retains
its existing caller-synchronized mapping lifetime. Tests independently upload and
settle three resources before Open, reject a mismatched key and post-Open/Unknown
use, and prove that initial uploads do not mint credit or send stream controls.
This is SDK preparation for the real Lom producer, not native qualification.

## Journal progress before a readiness sleep, SFT branch (2026-11-04)

The r13 branch carries forward the wait correction reviewed in Rust c7bde621.
`ShellConnection::wait_for_io` snapshots journal progress before its internal
I/O pass and returns if that pass handled a journal event, even when an image
transition did not add a content-inbox item. Callers can inspect SlotReleased
settlement before another sleep. The real socket regression fails on b483e1e
with a two-second wait and passes with automatic ACK both enabled and disabled;
an already-settled idle follow-up still blocks. Wire, custody, credit, deadlines
and ACK policy are unchanged. Adapter-socket-only transitions remain outside
this correction; no native stall cause or performance result is inferred.

C comparison 0df720b0b1af7dd793f55b2bceac867bc1261b6b has caller-composed
poll/dispatch and no hidden convenience drive before sleep (see the event-loop
matrix). No C implementation change is needed. No host SDK snapshot is changed
by this checkpoint; the native reference peer explicitly pins the corrected SDK.

## SFT lean commits, bit 20 (2026-11-07)

`SHELL_FRAME_LEAN_CAPABILITY` (`1 << 20`) is an explicitly required r13 option
on top of terminal-only; a request with bit 20 and without bit 19 is refused
before connecting, and the grant must echo both bits exactly. Under the
option a complete FrameCommit written to `frame-submit` carries the automatic
cumulative ACK in its header sequence word (0 when nothing new is handled),
and its exact-count Rwrite alone settles `Custody::Submitted`; a Submitted
record naming such a commit is a protocol error. Open, Close and any commit
on the paired `transaction`+`submit` path keep their Submitted record, zero
word and the covering ACK queued ahead of the writer. The header word is
confirmed only by the exact Rwrite; any other reply rolls the queued value
back to the confirmed one and a retry re-folds a fresh bound, so repeats are
idempotent and values monotone. The client keeps one ACK in flight: no
header word while a standalone `ack` is pending and no standalone `ack`
while a folded commit is pending.

With automatic ACK a lone ACK is held for `LEAN_ACK_HOLD` (250 ms, well under
the host's 2 s progress timeout) so the next commit can carry it; the hold
deadline joins `wake_deadline`, so `wait_for_io` wakes to send it when no
commit follows. Manual ACK policy and disconnect classification (a commit on
the wire at disconnect is Unknown) are unchanged. The protocol codec accepts
a nonzero sequence word only on a FrameCommit candidate; every other
candidate keeps the zero rule.

C comparison: the C client has no automatic ACK, so it has no hold. Under
lean, `sophia_ss_submit` records the session's current ACK limit and the
next complete commit carries it; `sophia_sf_client_ack` and `ack_through`
answer `SOPHIA_9P_BUSY` while a folded commit is in flight. A caller that
wants the saving acknowledges only when no commit will follow. A definitive
refusal of a folded commit leaves `acked_sequence` unmoved; the caller's next
`ack` re-covers it (an older `ack_through` after that can draw EINVAL from
the host, as it always could). Same wire bytes, custody results and refusal
classes; no native performance claim.

## Deferred `events` re-arm, 2026-11-07

`ShellConnection::set_deferred_event_reads(true)` (off by default) stops the
client from re-arming its `events` `Tread` in the pass that drained the
previous reply. The re-arm is queued behind the next request written in a
drive round (both leave in one write) or in the pass that `wait_for_io` or
`dispatch` begins, so a host that answers reads as soon as it appends is
woken once for the re-arm and the following write together. Custody, ACK
folding, event order and the one-outstanding-read rule are unchanged; a
caller that sleeps on the borrowed descriptor without those entry points
may wait with no read outstanding, which the method documents.

C comparison: not ported. The C client issues its events read from its own
stage machine and has no equivalent entry point yet; this is a measurement
option for the Rust reference peer, and the gap is recorded here until the
option is adopted or dropped. Same wire bytes and refusal classes; no native
performance claim.

## Experimental mapped frame transactions, 2026-12-05

A revision 13 CPU bar with a ready, authenticated owned pixel ring can try
the existing control-ring handshake when the host grants frame transactions.
A missing discovery file leaves the negotiated frame stream on ordinary 9P.
The experiment retains the same mapping charges, deadlines and disconnect
rules as revision 10. Desktop releases still use their pinned contracts.

## Draft application image setup, 2026-12-26

Sophia 769925c1e defines Channel, Ready and Closed in the read-only
application file `pixel-channel-v1`. Rust uses `Family::Channel` and C
uses `PX_CHANNEL_FILE`. Both own a copy of the endpoint bytes. Use its
explicit length. A name can fill all 64 bytes. A Channel describes fixed
limits for one connection. It carries no running balance. The caller
checks serial order, freshness, connection state and authority.

These are draft byte codecs. The same Sophia tables exercise both
implementations, including 541 new application channel rows. No file
is opened by a codec. This adds no server, host admission or negotiation.
