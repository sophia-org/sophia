---
id: sy7lhvb8
date: 2026-11-08
kind: investigation
status: investigated
tags: [investigation, architecture, performance, sft, ipc]
---
# Which Redox ring and Orbital patterns can reduce Sophia frame overhead safely

## Current resumption

The [December 18 decision](../decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md#december-18-rollout-decision)
supersedes the socket hold for independently granted inspection
snapshots. See the [selection and rollback checks](#automatic-inspection-selection-december-18).
Keep panel v1 and existing socket clients compatible. The
[panel CPU comparison](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
retired without qualification on December 23. Preserve the registered
margins and keep the two boots separate. A future panel change needs
its own measurements.

## Automatic inspection selection, December 18

niltempus chose the default so Sophia can benefit from Redox's
continuing research and development on rings and their shared
buffers. The decision leaves the timing results intact. On December
16 the two separate CPU intervals were inconclusive. On December 17
combined CPU, compositor CPU and both latency bounds passed. The
producer interval against the 1% margin was [−6.055, 1.693] µs/frame.
Control `b9` exceeded 350 µs/frame. The placement diagnostic stopped
at `b6`. None of these results establishes physical qualification.

Sophia `20a2b0ba6` imported signed Rust `3eda0be8548b8d62cfb244c16970d02b1480b074`
and C `3d162431f9f4b620e0fa0875a754a906d534afa8`. Both trees matched
the upstream commits. Sophia `1bd699afa` enables the default. The
[snapshot openers](../../namespace-client-guide.md#automatic-inspection-transport)
replace the peers' manual discovery loops. The default native Session
offers the channel only for independent inspection. An absent offer
or clean refusal preserves the stream. A failed identity check or
ambiguous transfer ends the connection. Neither queue access nor the
choice of transport grants an image, a new role or a longer lease.

Each independently built peer read the snapshot and lost access on
revocation in three fresh protected launches per build. Each chose
rings with the default Session and the socket with the same source
built without default features. Rollback used a fresh issuer and grant
each time. The CLI and pending-read revocation checks passed on both
builds. The independent 72-case transport run returned to four file
descriptors and zero mappings after every case.

The owner test finishes confirmation before submitting a snapshot
walk. With the request queued before arming or sent immediately after,
a zero-time poll found work, one visit answered and the next poll was
idle. The first fixture omitted the transition out of the confirmation
reply and saw a blocked read. It now checks that the switch is active.
The Rust pin also carries `9a4a8e7`. Its shell wait returns when it
retains a new journal head. That regression and the concurrent
revocation check both passed. No panel timing experiment was promoted.

The independent Rust workspace passed 1,046 tests. The C suite passed
all seven inspection opener cases and the Nim binding check. Sophia's
`cargo xtask check` passed on the corrected fixture, including all six
scanout archives. It did not prove GPU pixel equivalence.
Logs, build commands and hashes are in
`~/.local/state/t331/t351-default-STkIKTjs/`. These checks ran with
devices hidden. No installed release or running session changed.

## December 17 handoff

Resume [t351](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
on `feature/t350-local-transport`. Keep the socket default. The
[December 17 comparison](#idle-physical-results-december-17) on crunch
finished with exit 43. The producer interval crossed the 1% margin.
Control `b9` averaged 353.84 µs/frame. Keep every arm
and leave the completed package closed. The [December 16 idle run](#idle-physical-results-december-16)
also missed the producer bound. Do not pool runs across boots.

The [placement diagnostic](#placement-stop-december-17) stopped
at `b6` with exit 42. One terminal missed the refresh window. Only
two pairs completed. Keep the incomplete series closed. The
[guest checks](#guest-pause-check-december-17) illustrate how a late
reply can occur. Further control-only runs cannot decide rollout.
Leave the prepared trace unused. Revisit physical qualification
when a concrete change to the candidate warrants it. Keep the
original margins, ordinary scheduling and all prior attempts.

[Check the saved inputs](#resuming-on-crunch) before building.
Sophia `b190e9e99` imports Rust `7de7dd0` and C `6083023`. Both passed
the [observer comparison](#pinned-observer-results-december-16) and
the [owner and guest checks](#panel-checks-on-the-imported-sdks-december-16).
Only the experimental Session offers the independent channel. Keep
the protected PID namespace and verify live pidfs identity on both
sockets for a hidden host PID. Use the [socket build of `520f37adb`](#observer-rollback-december-17)
and a fresh issuer for rollback. The panel control predates grants.

Keep ordinary scheduling and the timing reader. [Control runs](#control-results-december-16)
varied widely with identical binaries. Both producers stalled under
unpaced stress. The [separate Rust fix](#journal-candidate-checks-december-16)
`9a4a8e7` on `fix/t351-journal-wait` returns when a wait retains a new
journal head. Keep it separate from the [publication and wait trial](#waiting-before-the-write-reply),
which reduced guest producer CPU but left combined CPU inconclusive.
Keep the existing caller and both SDK pins.

Preserve the
[qualified panel baseline](../plans/4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md#immediate-critical-path-for-the-compositor-gap)
of 276.51 compositor plus 48.29 producer µs per frame with history off
(324.80 µs combined). Require all twelve pairs, the 128-shade proofs
and the registered 1% non-regression test before changing the default.

## Question

Which ideas from Redox's ring-buffer work, Orbital, and related projects could
reduce Sophia native CPU/frame while preserving admission, custody, immutable
accepted pixels, and atomic tear-free presentation?

The initial review was source research requested by niltempus.
It changed no runtime source, build, benchmark or external agent workspace.
Orbital was inspected read-only over SSH on x13; related upstream sources were
read through Redox's website and GitLab. No remote agents were contacted.

## Evidence

The x13 checkout `~/src/orbital` was clean at
`56620bba7dfd2652bd6b4e97909faecfcde2e27d` before and after inspection.
The source observations below refer to that checkout, not a measured Orbital run.

Pinned related upstream revisions:

| Project | Revision |
| --- | --- |
| redox-rings | d787c28c2dba79b9325d2a5a3e8c96dce4ebb2eb |
| redox-scheme | 3514d5696fb8cbbe7d517d37d3074d7cd5cfdded |
| orbclient | e9573da7e4cce13898094aba9923f69547461c19 |
| event | 9cb80f2b59aa7589b963f0f329c047feb842a3f2 |
| redox-buffer-pool | 259719734304f6d2138b8b910fbdac663ebe6ff0 |
| base (RamFS, graphics-ipc, driver executor) | d63a289a480388f30d3d91d5d8518a6270452fbf |

### Ring transport: the strongest architectural reference

The [Redox ring-buffer project report](https://www.redox-os.org/news/nlnet-rb-summary/)
describes userspace submission/completion rings, shared buffers, futex wakeups,
and optional descriptor notifications. Unlike Linux io_uring, the kernel does
not itself consume these userspace-to-userspace command queues. Ring setup uses
the existing scheme interface and passes mappings/handles to the peers.

The [raw ring implementation](https://gitlab.redox-os.org/redox-os/redox-rings/-/blob/d787c28c2dba79b9325d2a5a3e8c96dce4ebb2eb/src/raw.rs)
uses single-producer/single-consumer indices, acquire/release ordering,
cache-separated indices, and ring-distance checks. Its
[synchronization layer](https://gitlab.redox-os.org/redox-os/redox-rings/-/tree/d787c28c2dba79b9325d2a5a3e8c96dce4ebb2eb/src/sync)
includes waiter notification and spinning before sleep. These are references,
not a safety audit or a recommendation to import the crate into Linux Sophia.
In particular, spinning can increase the very CPU/frame cost we want to reduce.

The report's roughly 14–15x I/O result is a different workload. Its other IPC
figures also include kernel changes such as combined reply/wait and context
switch improvements. None predicts a Sophia compositor speedup. The
[RamFS integration](https://gitlab.redox-os.org/redox-os/base/-/blob/d63a289a480388f30d3d91d5d8518a6270452fbf/ramfs/src/main.rs)
is useful as a concrete consumer of the ring interface; it does not establish
Sophia's pixel authority or presentation guarantees.

### Orbital: readiness and batching, with important limits

[core.rs](https://gitlab.redox-os.org/redox-os/orbital/-/blob/56620bba7dfd2652bd6b4e97909faecfcde2e27d/src/core.rs)
dispatches typed Scheme/Input/DisplayHandle readiness. The scheme path reuses a
request buffer, drains batches, dispatches with caller context, and invokes
`handle_after` after a batch. That is a useful example of handling already-ready
work together before sleeping or redrawing.

It is not an entirely scan-free reactor: `handle_after` walks window handles to
post pending notifications, then redraws. Therefore "Orbital only touches the
ready object" would overstate the source. Also, its Cargo dependencies do not
show that this inspected compositor already uses the new redox-rings transport.

[compositor/mod.rs](https://gitlab.redox-os.org/redox-os/orbital/-/blob/56620bba7dfd2652bd6b4e97909faecfcde2e27d/src/compositor/mod.rs)
queues damage and draws intersecting regions. This is a simple damage strategy,
not proof of optimal merging or opaque occlusion culling: overlapping damage
can cause repeated drawing, and synchronization uses an enclosing rectangle.

[window.rs](https://gitlab.redox-os.org/redox-os/orbital/-/blob/56620bba7dfd2652bd6b4e97909faecfcde2e27d/src/window.rs)
separates opaque blits from transparent blends. Its synchronization comments
explicitly discuss flicker, shadow copies, and future double buffering. Opaque
windows read the public image; transparent windows use a shadow. These are not
Sophia's immutable accepted-pixel semantics.

[display.rs](https://gitlab.redox-os.org/redox-os/orbital/-/blob/56620bba7dfd2652bd6b4e97909faecfcde2e27d/src/compositor/display.rs)
CPU-renders into a framebuffer and calls `dirty_framebuffer`; the inspected path
does not demonstrate atomic page-flip/fence guarantees. Orbital is consequently
not evidence for replacing Sophia's GL/native presentation implementation.

### Other projects worth consulting selectively

| Reference | Useful lesson | Boundary for Sophia |
| --- | --- | --- |
| redox-scheme | Batch request/response buffers; explicit reply-and-receive call | Redox's kernel call is not a Linux syscall available to Sophia; existing 9P buffering should be checked first. |
| event | Typed readiness subscriptions used by Orbital | Keep Sophia's existing Linux poll mechanism; borrowing the dispatch pattern does not require a new dependency. |
| orbclient | Opaque copy vs blend specialization; contiguous full-width blits use bulk copy | Sophia already has pixel and cache optimizations. Demonstrate missing work elimination before another kernel rewrite. |
| redox-buffer-pool | Guards and reclamation around outstanding references | Review teardown principles; do not replace bounded frame slots with a general allocator without evidence. |
| base graphics-ipc | DRM handle and CPU shadow-buffer separation | Useful implementation comparison, not a new custody design or proof of atomic presentation. |

Source anchors:

- [redox-scheme reply-and-receive](https://gitlab.redox-os.org/redox-os/redox-scheme/-/blob/3514d5696fb8cbbe7d517d37d3074d7cd5cfdded/src/lib.rs#L499)
  uses `call_rw` with read/write counts; request-buffer reuse is at line 289.
- [event wrappers](https://gitlab.redox-os.org/redox-os/event/-/blob/9cb80f2b59aa7589b963f0f329c047feb842a3f2/src/wrappers.rs).
- [orbclient image operations](https://gitlab.redox-os.org/redox-os/orbclient/-/blob/e9573da7e4cce13898094aba9923f69547461c19/src/image.rs#L212):
  blend and contiguous-copy paths, not an established SIMD win for Sophia.
- [buffer-pool guards and reclamation](https://gitlab.redox-os.org/redox-os/redox-buffer-pool/-/blob/259719734304f6d2138b8b910fbdac663ebe6ff0/src/lib.rs).
- [graphics-ipc CPU-backed buffer](https://gitlab.redox-os.org/redox-os/base/-/blob/d63a289a480388f30d3d91d5d8518a6270452fbf/drivers/graphics/graphics-ipc/src/lib.rs#L67):
  optional shadow storage and row-wise copies into a DRM dumb buffer.

## Finding and resolution

Ponytail recommendation: borrow the smallest useful pattern, not the stack.
First consult readiness/batching code against actual redundant work in Sophia.
If a ring experiment is warranted, change only the transport of existing SFT
commands and completions. Keep the frame transaction and pixel/presentation
contracts unchanged; do not combine an allocator, async executor, SIMD rewrite,
and protocol-semantic change into the same treatment.

```text
9P: authenticated setup, grants, metadata, configuration, recovery
                          |
                 bounded submission queue
                          |
       validate and privately snapshot untrusted command
                          |
         existing admission, private pixel capture,
             validation and atomic presentation
                          |
                 bounded completion queue
                          |
                    producer observes
```

This is a proposed experiment, not the current transport or an amendment to the
SFT decision. Pixel sharing already exists; the proposed ring targets control
transport, repeated dispatch, and wakeups. It does not authorize direct trusted
rendering from client-mutable pixels.

Security/progress invariants that must survive:

- Validate all shared indices, distances, lengths, offsets, identities and epochs.
  Copy an untrusted descriptor into private state before acting on it; a shared
  mapping is not authority and must not enable time-of-check/time-of-use changes.
- Enforce mapping ownership/permissions and retain fresh custody checks. Model
  hostile mutation as well as cooperative acquire/release publication.
- Distinguish queue consumption, acceptance, presentation, source release and
  resource release. A ring head is not automatically a covering semantic ACK.
- Reserve bounded admission and completion capacity before irreversible work.
  Preserve backpressure, fairness, cancellation, and fail-closed teardown.
- Prove arm/recheck/wake ordering, including notification arriving just before
  sleep, queue exhaustion, disconnect, and stale mappings after revocation.

## Validation and remaining work

Completed: source inspection, upstream revision recording, and comparison with
Sophia's current documented contract. No implementation, build, native launch,
CPU/frame comparison, model-checking run, or full security audit was performed.
There is no demonstrated speedup or claim that this reaches Niri's measured lane.

A separately authorized transport experiment should first model the queue/wake/
revocation rules with existing SFT messages and deterministic negative controls.
Then measure the same workload with only transport changed: combined and owner/
peer CPU per completed frame, calls and wakeups, latency/cadence, and idle CPU.
Keep tracing outside qualification timing. Do not reopen already-inconclusive
batching candidates merely because another project uses batching.

No implementation task is opened by this investigation. Coordinate any future
work with the agent already optimizing Sophia; this note is input to that work,
not permission to interrupt or duplicate it.

## Connections

- [SFT architecture decision](../decisions/dwm37bn6-submit-native-frames-as-bounded-transactions-over-the-existing-shell-transport.md)
  keeps the existing authenticated files transport; the ring sketch above is a
  future experiment and does not silently supersede that decision.
- [SFT design and implementation status](../../native-frame-transactions.md)
  owns frame lifecycle, custody, credits and acceptance criteria.
- [Continuous-frame CPU plan](../plans/4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md)
  owns the measured optimization queue; this investigation supplies references.
- [Readiness must name an obligation](../concepts/readiness-readiness-must-name-an-obligation.md)
  supplies the local standard for safe source-specific scheduling.

## November 8 follow-up: namespaces, links and portability

Read-only clones on Crunch distinguish three mechanisms: filesystem symlinks
store names, hard links refer to the same filesystem node, and namespace
registration maps a scheme name to an already-open service descriptor. Current
Redox uses scheme-rooted paths such as `/scheme/audiohw`; historical `scheme:`
examples are not current API recipes. URL spelling is naming, not an IPC ABI.

The namespace manager in `base/bootstrap/src/initnsmgr.rs` uses a map of names
to descriptors, can fork a selected subset and can narrow namespace permissions.
Registration receives a descriptor through a registration handle. Opening a
scheme duplicates its registered descriptor; unlink removes the name, not all
previously opened handles. Audiod opens its hardware handle before entering a
namespace containing only memory/rand and retains the hardware handle afterward.
RedoxFS's `flink_internal` links an existing node; relibc implements filesystem
symlinks and inter-scheme resolution separately from namespace registration.

Plan 9's [bind](https://9p.io/magic/man2html/2/bind) changes a process namespace,
with replacement or ordered unions; it is not an on-disk symlink. The inspected
Redox manager is not an implementation of arbitrary directory binds/unions.
Both systems establish handles; neither requires a fresh full name traversal
for every I/O. Redox's scheme request/completion ABI is not 9P. Its shared-ring
extension is distinct from the ordinary scheme ABI's use of SQE/CQE names.

Source pins (shallow clones under `~/src`, clean at inspection; no builds).
Local directories are `redox`, `redox-book`, `redox-kernel`, `redox-base`,
`redox-relibc` and `redoxfs`, respectively; table names below are upstream
repository names, and implementation anchors are relative to those repositories:

| Repository | Revision |
| --- | --- |
| [redox](https://gitlab.redox-os.org/redox-os/redox/-/tree/284f2691855f085608b57b7c6ba4ac87ec5adbb1) | 284f2691855f085608b57b7c6ba4ac87ec5adbb1 |
| [book](https://gitlab.redox-os.org/redox-os/book/-/tree/4bcfb67fb739a6215c9944162ad9db78e85133ad) | 4bcfb67fb739a6215c9944162ad9db78e85133ad |
| [kernel](https://gitlab.redox-os.org/redox-os/kernel/-/tree/909f2e82cf66796fcb1a8ff046d3361cb4ab3342) | 909f2e82cf66796fcb1a8ff046d3361cb4ab3342 |
| [base](https://gitlab.redox-os.org/redox-os/base/-/tree/d63a289a480388f30d3d91d5d8518a6270452fbf) | d63a289a480388f30d3d91d5d8518a6270452fbf |
| [relibc](https://gitlab.redox-os.org/redox-os/relibc/-/tree/c3cc8b5fe1c6fbc40d6b5ea87e39daf2e19ddbc4) | c3cc8b5fe1c6fbc40d6b5ea87e39daf2e19ddbc4 |
| [redoxfs](https://gitlab.redox-os.org/redox-os/redoxfs/-/tree/5ba45a6887374ab425326656a276bb3b62eba7dc) | 5ba45a6887374ab425326656a276bb3b62eba7dc |

Primary implementation anchors: `base/bootstrap/src/initnsmgr.rs` (Namespace,
SchemeRegister, open_scheme_resource, unlinkat/on_sendfd), `base/audiod/src/main.rs`
(open hardware then mkns/setns), `relibc/redox-rt/src/sys.rs` (register_scheme_to_ns),
`relibc/src/platform/redox/path.rs` (inter-scheme symlink resolution), and
`redoxfs/src/mount/redox/scheme.rs` (flink_internal). The book's `communication.md`
and `influences.md` explain the ABI and separate Plan 9 inspiration from
Minix/seL4 microkernel and BSD sandbox influences; documentation has explicit
outdated-information caveats, so the implementation anchors control these facts.

The [portable-interface concept](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md)
records the resulting direction and ring experiment gates. Sophia already has
scoped discovery and authenticated bound connections; do not add a name router
per frame. Keep existing custody/revocation and private pixel capture. No new
runtime interface, shared-ring dependency or supported OS is established by
this research, and no Redox speedup is a Sophia prediction.

## November 28 follow-up: updated sources and the untested part of the carrier question

niltempus asked again what Sophia's native 9P could take from Redox's rings,
with performance and security first and Linux, the BSDs and Redox as intended
hosts. The [portable-interface concept](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md)
already answers the direction, and this follow-up changes none of it. It records
what the sources show now and what the one carrier experiment left unexamined.
Nothing was built, run or measured.

The shallow clones under `~/src` were fast-forwarded on Crunch. `redox-rings`
is at `ca86de0`; its changes since `d787c28` are a dependency update and
formatting. `redox-base` is at `3f3e9c80`, `redox-kernel` at `8d5f775` and
`redox-relibc` at `fb9c8eb`.

Two source facts are new to this note. `relibc/src/platform/redox/ring.rs`
is a C-facing library over the rings. It pairs a submission and a completion
ring with a shared-memory chunk allocator from `redox-buffer-pool`, so a record
names its payload by offset and length, and it sends one notification for a
batch of queued submissions. RamFS serves these records by file-table index
(`ramfs/src/scheme.rs`, `handle_ring_req`), which is the Redox analogue of a
read or write on an open 9P fid. The second fact is a caution: `base` commit
`35b8b8cb` (2026-11-05) returned the audio daemon to its original IPC "until
uring method is more stable". The rings are still settling upstream.

The control-carrier experiment recorded in the
[CPU plan](../plans/4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md)
tested a narrow case. It moved one record, the frame commit and its receipt, on
the changing-panel workload with one outstanding attempt. The host read the
request with a private `pread` and answered through a pipe, so each attempt
still crossed the kernel in both directions and nothing could batch. Its closing
result, no consistent reduction, therefore says little about a shared ring with
a conditional wake, about several records served in one owner visit, or about
9P traffic other than frame commits. Window-manager policy, shell metadata and
input delivery were outside it.

The panel syscall census counts calls per completion by process or thread role.
The device-free commit-exchange census in
`~/.local/state/sophia-control-carrier-census-01/REPORT.md` counts reads, writes
and bytes per synthetic commit. Neither supplies 9P message rates by role and
file on an ordinary desktop. That measurement would distinguish two questions.
Rates and bytes per file show where small messages recur. Owner CPU in wire
service and the number of messages already ready in each owner visit show
whether batching could save meaningful work without delaying the first message.
Track this broader workload separately if it is scheduled. The t344 panel
comparison remains on the overlay CPU screen.

The concept's security gates stand and bound any such proposal. The host copies
a record into private memory before it validates or acts on it. Shared indices
are untrusted values. A ring head is not a semantic acknowledgment. A host that
cannot enforce the required isolation refuses the mode. One portability point
needs checking before it is relied on: the present custody of shared pixels
uses Linux memfd seals, and which BSDs offer an equivalent write and size
exclusion has not been verified against their sources.

## Desktop wire census (t347)

A diagnostic native build counts 9P requests at dispatch, encoded replies at
queueing, deferred and cancelled reads, and request and reply bytes. Role
means the export implementation. File classes are allowlisted last walk
components with fixed buckets for setup, unrecognized names and unknown fids.
The census records no payloads or peer-supplied names.

A physical Session pass records zero, one or multiple dispatched messages.
Each export service visit measures thread CPU including its poll, counts complete
messages already in its input buffer, and separates messages completed by the
first socket read from subsequent reads. The first read can include bytes that
arrived during the visit. Extra messages decoded by that same read already share
one syscall. The CPU of visits with several such messages or multiple buffered
frames on a connection is an opportunity ceiling. It includes work that any
carrier still has to perform.

The first physical comparison on HDMI-A-2 uses the standard native two-slot
CPU panel and fixed control/census/census/control order. Costs cover Session
and peer over 2,000 presentation intervals. Desktop phases add idle, two
windows, focus, typing, geometry and close. Attribute CPU by export service
role and traffic by logical file. Measure overhead before drawing conclusions.

Signed diagnostic `9a1feb772` is on `diag/t347-wire-census`.
The reference binary is the verified default native build at `8fa63b578`.
Its production sources match the reference tree `33f6dfec8`. Both enable the
qualified panel overlay. The diagnostic uses thread CPU clocks, emits aggregate
records about once per second and distinguishes work inside the physical owner
pass from other service. Follow the existing Session logs in the private
evidence packages for raw input to the reducer.

Each package pins four fresh arms in control/census/census/control order.
From the mini run
`ssh -t crunch 'bash ~/.local/state/t331/wire-census-01/run.sh'`
in a quiet window. The panel postflight checks the standard protocol,
process identity, native completions, releases, cadence and tty4 restoration.
Process CPU includes instrumentation overhead. The report brackets totals
at monotonic interval edges and keeps two per-pair overhead estimates.

The four panel arms completed. The two controls used 923.92–924.47 and
919.92–920.48 µs/frame for Session and peer combined. The diagnostic added
56.10–57.33 and 62.61–63.76 µs/frame. Median presentation interval was
16,667 µs throughout. Observed owner wire service took 133.19–140.56 and
133.26–140.44 µs/frame with the diagnostic enabled. The shell had zero
complete frames buffered at service entry and zero requests from later
socket reads in both charged intervals. A first read often supplied several
requests. All CPU in shell visits with batching opportunities came to at
most 86.43 and 86.66 µs/frame, including required dispatch and diagnostic
cost. This workload gives no reason to introduce a ring to coalesce reads.
The frequent event reads and acknowledgements are candidates for a future
protocol-level accounting if the desktop shows the same pattern.

The panel reducer flagged two context buckets per arm. One shell event
read was charged inside an owner pass and one excess reply outside it.
Totals reconcile by export, logical file and opcode in both logs. The
counts do not identify individual requests. See
`wire-census-01/panel-reconciliation.json`, `result.json` and `native.sha256`
under `~/.local/state/t331`.

The attended `wire-desktop-01` stopped in the first diagnostic arm via the
emergency input guard. VT4 was restored. Its first control completed but
the four-arm desktop comparison is pending. The automated replacement,
`wire-desktop-auto-01`, keeps the same installed desktop and Kitty. The
per-arm profile starts a receipt collector inside each terminal. An
unprivileged uinput keyboard drives the six phases. Receipts establish
both terminal opens, both focus transfers, receipt of the fixed word, two
geometry changes, and exits. The driver monitors the active VT and pinned
Session. The local recovery and watchdog still own seat restoration.

### Current resumption

The November 29 control-ring follow-up is in Rust SDK `34b7ba0` and C
SDK `e332512`. Both copy fitting fragments directly into private caller
storage and publish the ready prefix of a write once. In both SDKs an
8,199-byte write took one tail publication, down from three. A complete
read staged zero bytes through scratch, down from 8,199. Reading four bytes
of a 31-byte fragment still staged all 31 before returning credit.
All four old/new C and Rust pairings exchanged the same bytes in both
directions. Operation counts and fixture sources are under
`~/.local/state/sophia/development-evidence/control-ring-batch-CwoLCN/`.
Desktop CPU/frame for these changes is unmeasured.

The paired slot-release experiment saved 43.48 µs/frame (4.66%) across
Session and the panel producer. All four native pairs favored the candidate.
The ordinary owned-slot path now uses the measured change in `478fe2d6e`.
Offer-to-presented p99 rose by 27–35 µs in every pair. The producer
submitted earlier within the refresh cycle. The production review below
compares those timings from a common start.
The direct comparison against shipping supersedes the earlier six-block
result. The same-socket prototype met its CPU, frame and desktop thresholds.
The [accepted release handshake](../decisions/nimr6g0p-negotiate-the-linux-panel-control-ring-over-the-authenticated-descriptor-channel.md)
is implemented on the integration branch. The signed Sophia release
build `353606275` uses the
authenticated image channel and imports Rust SDK `24a733bc4` and independent
C SDK `ab5474a`. Eligible rev10 Linux panels discover the transport during
normal operation. A missing node or refused source reservation leaves the
panel on the socket.

Lom `677e0b7` ran in the installed desktop profile with the release panel
binary. Its live work statistics recorded six uploads (1,105,920 bytes)
with the control ring active. The wrapper restored tty4 and released the
session. The signed inputs and original receipts are under
`~/.local/state/t331/panel-control-native-01/` and `panel-control-desktop-01/lom/`.

Both peers presented 2,120 frames in the first CPU pair. The candidate
workload `05743bd` omitted the explicit-retirement policy and End counters
required by postflight. The run stopped there. The replacement workload
`679012d` counts each successful explicit retire and each matching release
and emits the stock counter format. Its 16 device-free tests passed.

The release campaign finished all 24 matched 60 Hz CPU pairs. The shipping
socket averaged 931.82 µs/frame across Session and the panel. The release
ring averaged 926.68 µs/frame. The estimated saving was 5.14 µs/frame
(0.55%, paired 95% interval −5.02 to +15.29). Twelve pairs favored each
arm. In every pair the panel used less CPU and Session used more. Across
pairs the panel saved 41.01 µs/frame and Session added 35.87 µs/frame.
Fill-to-Presented p99 increased 6.75 µs, within the 50 µs allowance.

The CPU gate required the lower confidence bound for savings to exceed
zero. The campaign therefore recommended retaining the shipping socket. The campaign stopped before the eight desktop input
arms. The 16.74 µs/frame result below belongs to the earlier prototype.
The process split locates the offsetting cost in Session. The comparison
used different pinned SDK and workload builds, so attributing that cost
to a particular host function requires a separate measurement.

Replay of the sealed evidence reproduced the result from all 48 arms and
verified clean VT shutdowns. The per-pair manifests are under
`~/.local/state/t331/panel-control-native-02/`. The paired estimates are in
`~/.local/state/t331/panel-control-cost-02/result.json`.

For the crunch live desktop, niltempus approved promoting RC1 with automatic
ring selection for eligible panels and socket fallback. The decision rests
on the working transport and the successful Lom upload. The paired CPU result
remains inconclusive, and desktop idle and input latency remain unverified.
The crunch package uses the installed HDMI-A-2 profile and pins Sophia
`353606275` and Lom `677e0b7`. [RC1 release notes](https://github.com/sophia-org/sophia/releases/tag/panel-control-ring-v1-rc1)

### Automated desktop census

All four automated arms completed. Both terminals reported their initial
size, both focus transfers reached the intended terminal, the second
terminal received the fixed word and changed size twice, and the driver
witnessed both terminal exits. All four wrappers returned success and
restored tty4. An independent replay matched the terminal receipts, phase
CPU calculations and per-phase 9P totals to the raw logs. Both instrumented
arms reconciled by export, file and opcode. The workload used a virtual
keyboard and a receipt collector inside real Kitty windows.

| Desktop phase (12 s) | Owner 9P CPU, upper bound (µs/s) | Owner CPU in visits with batchable requests, upper bound (µs/s) |
| --- | ---: | ---: |
| Idle | 408 / 410 | 101 / 94 |
| Open | 584 / 598 | 114 / 118 |
| Focus | 507 / 525 | 96 / 100 |
| Type | 504 / 540 | 96 / 108 |
| Resize | 512 / 507 | 106 / 111 |
| Close | 439 / 408 | 107 / 107 |

The paired entries are the two instrumented runs, rounded to the nearest
microsecond. All owner roles reported zero complete frames already buffered
at visit entry, zero requests completed by a later socket read and zero
read-budget hits throughout these intervals. Shell event reads and ack
writes each averaged about 8–10/s here versus 518–547/s on the changing
panel. The desktop Session used 0.89 and 0.88 CPU seconds in the two
controls, and 0.90 and 0.92 CPU seconds in the corresponding diagnostic
runs, over 72 seconds of measured phases per arm. Phase CPU comes from a
100 Hz process clock. Input-to-display latency was not measured.

Park the shared ring and conditional-wake experiment for these workloads.
The desktop ceiling was 118.26 µs per second in batchable owner visits,
including dispatch that a ring must still perform. The heavier panel
already coalesces requests in its first read. For further panel CPU work,
trace what triggers shell event and acknowledgement exchanges and price the
cost per presentation before changing custody or acknowledgement semantics.

Evidence lives in `~/.local/state/t331/wire-desktop-auto-01/`.
`timing.json` contains phase, role, file, byte and message counts.
`verified.json` and `verify-native.py` record the replay, and
`native.sha256` covers the results and source receipts. The signed
diagnostic remains available on `diag/t347-wire-census` at `9a1feb772`.

### Panel exchange follow-up (t344)

Replaying the four t347 peer journals against the native panel revisions
identified the r10 owned-ring source path in every presentation. Each arm
recorded 2,120 offers, acceptances, slot releases, permits, submissions and
presentations. The reference arms both had a 40 µs median from the peer
observing acceptance to observing slot release over the charged interval.
This is a peer observation interval. It includes scheduling and cannot price
transport CPU or establish the boundaries of the underlying event reads.

The earlier ACK-handoff trials already tested SDK pipelining and cumulative
ACKs. Candidate 38 established a source-release dependency on the older
image-offer path. The live r10 counterpart is
`shell_transport/files/export/owned_ring/release.rs`: a reconciled settlement
cannot publish SlotReleased while its exact offer still owes ResourceStatus.
A check of the t347 census confirms that its role/file counts lack the
sequence, byte range and owner-pass identities needed to establish whether
these two events occupied separate reads.

The next native package is `~/.local/state/t331/journal-cost-01`. Its first
arm pins diagnostic `a4cb78342` on `diag/panel-journal-turns`. It traces
journal appends, completed reads, visibility and advancing cumulative ACKs,
plus status, release and status-blocked release attempts by offer. The
reducer requires contiguous record offsets and associates each included
record with a unique read and a covering ACK. Presentation intervals are
defined by the peer's next offer and joined by generation. Unrelated events
in the interval have only temporal association with that generation.
The second arm profiles the stock executable and peer with their existing
PID, executable, thread and completion-window checks.

Both native argument and SSH preflights passed. The journal reducer accepted
60 synthetic frame intervals and rejected a duplicated read. The stack
reducer replayed the historical hp-02 capture (1,018 samples over 1,501
intervals). That run predates the current overlay baseline. The source,
binary pins, checks and replay are in the package preparation manifest.
From the mini, launch the two unattended measurements with
`ssh -t crunch 'bash ~/.local/state/t331/journal-cost-01/run.sh'`.
Selection of a production candidate and the uninstrumented, reversed-order
CPU comparison await the new measurements.

The November 29 trace attempt completed 2,120 presentations and restored
tty4, but the host diagnostic and peer journal wrote into the same output
stream. Sixteen offer records were missing from the extracted client journal,
so the runner rejected the arm before starting the stock profile. The
retained capture is useful only for individually reconciled observations.

For generations 121–231, 110 of 111 joined the exact offer, status, slot
release, both single-record reads, both covering ACKs and native completion.
Generation 137 lacked its offer and was excluded. In all 110, a release
attempt hit the status reservation, ResourceStatus was published and read
in that same owner pass, and SlotReleased was published in the next pass.
This establishes a specific exchange boundary on the current r10 path.
Its CPU cost remains open. The replay and raw receipts are in
`journal-cost-01/recover-observations.py` and `intact-observations.json`.

The retry in `~/.local/state/t331/journal-cost-02` runs the stock profile
first. Signed diagnostic `3a6ad79d7` writes the trace to a private file
identified by the bound host PID. A concurrent-writer check verified
1,024 diagnostic records and 1,024 independent stderr records. Both native
argument and SSH preflights passed. Launch from the mini with
`ssh -t crunch 'bash ~/.local/state/t331/journal-cost-02/launch.sh'`.

### Qualified native trace and stock profile, November 29

Both `journal-cost-02` arms passed native postflight with 2,120 presented
generations per arm and all 2,119 predecessor releases. Both restored tty4.
The top-level command exited with an error after the captures because the
unprivileged report could not read the root-owned profile window. Offline
replay recomputed that window from the original perf enable/disable times
and kernel completion receipts and decoded the original sample data.
`native.sha256` pins the replay, window, results and raw captures.

For steady generations 121–180, nine records per presentation occupied
nine distinct reads and nine covering cumulative ACKs. The sequence was
ResourceStatus, SlotReleased, Submitted, FramePermit, Submitted, two
CandidateOutcome records, Submitted and ResourceReleased. The peer's
receipts and store/offer identities specifically join the first two events.
All 60 reconciled settlements initially encountered their status hold.
The status was journaled and read in the same owner pass, while release
was journaled in the next. The trace establishes a causal publication
dependency for that pair. Sequence and time establish order for the
remaining records, without proving each of those boundaries is necessary.

The stock sampled profile covered 1,501 completed intervals and 1,392
on-CPU samples. Estimated 9P socket CPU was 70.0 µs/frame on the owner
and 83.4 on the peer. The classifier attributed 4.0 to wire wakeups and
15.3 to encoding/decoding across them. The journal/release category on
the owner was 3.3 µs/frame. Other stacks, including 28.0 owner and 24.7
peer µs/frame in ambiguous I/O, remain outside those estimates.
`journal-cost-02/price.json` contains every role and bucket. These are
sampled costs for the whole path and do not price the marginal exchange.

### Paired slot-release experiment

Signed candidate `478fe2d6e` keeps the existing r10 records and cumulative
ACKs. For a completed successful copy, the owner checks its current ring,
slot custody, an empty output FIFO and the matching accepted status at the
store's head. It uses the existing admission and reserved journal credit,
then attempts the ordinary slot release before a pending event read can
run. Saturation, stale offers, cancellation and other FIFO work retain
their normal path. A real-wire test exercised cancellation and subsequent
slot reuse. Reverting the candidate made the test fail specifically at
the accepted slot's same-visit assertion. Runtime unit, owned ring budget,
readiness, formatting, layout and Clippy checks passed.

`diag/t344-paired-slot-release` at `5f70cae87` instruments the same change.
The native experiment compares its journal against the 60 control
presentations, then prices Session plus peer with uninstrumented binaries
in two four-arm blocks (C/P/P/C and P/C/C/P). Each arm checks native
cadence, render path, protocol and retirement. A separate four-arm desktop
test measures the final keystroke of each of 24 words from uinput key-down
to receipt in the focused Kitty PTY. This is an input-delivery endpoint.
All 13 native arms passed and restored tty4. The two traces agreed on
generation, sequence and record kind for all 540 events. On all 60
candidate offers, ResourceStatus and SlotReleased were published in the
same owner pass and delivered in one read. Distinct reads and advancing
cumulative ACKs each fell from 540 to 480. The journal peaked at two
retained records in both traces, 152 bytes on stock and 208 on candidate.
Both had drained before the next offer's status at the end of the window.

| CPU per presented frame, µs | Stock | Candidate | Saving |
| --- | ---: | ---: | ---: |
| Session | 715.97 | 687.77 | 28.21 |
| Panel producer | 216.70 | 201.43 | 15.27 |
| Combined | 932.67 | 889.20 | 43.48 |

Values are the means of four runs per build using the midpoint of each
process-clock bracket. The two order-balanced blocks saved 40.41–41.34
and 45.49–46.66 µs/frame respectively. Those ranges describe clock
bracketing. Individual pair midpoints saved 15.43–66.32 µs/frame.
Each of the eight timing runs had zero late slots, a median presentation
interval of 16,667 µs and 2,119 predecessor releases. Offer-to-presented
p99 increased in all four pairs, by 35, 31, 27 and 31 µs respectively.

All 96 desktop words reached the focused Kitty terminal. Key-down to PTY
receipt p95 was 351/351 µs on stock and 351/347 µs on candidate, rounded.
Visible key-to-pixel latency and a contemporary niri comparison remain
unmeasured. These results apply to the changing native panel on Crunch.

The evidence lives under `~/.local/state/t331/`. The CPU comparison and
artifact hashes are in `slot-release-cost-01/{result.json,native-results.sha256}`.
The two retention replays are in that directory. Input timings are in
`slot-release-input-01/result.json`.

### Production review, November 29

The successful-copy path checks the live ring identity, custody of the
handed-off slot, an empty output FIFO and the matching accepted status
at the head of the resource store. Admission checks the ordinary control
budget. The append consumes the offer's existing reservation. Only a
successful append removes the store event. Slot release uses its own
reservation and the existing retry path. Clients can already receive
multiple ordered records in one read and acknowledge them cumulatively.
This changes publication timing within the existing contract.

Two existing all-features tests caught a separate contract in the
experimental frame-transaction protocol. Its copy owner waits for the
resource service to publish status before a later visit releases the
slot. The production change checks the negotiated frame capability and
leaves those connections with their existing service order. The check
compiles only with the experimental feature. The measured binary's
runtime feature list was empty (`measured-runtime-features.json`).
Both the default-feature workspace tests and the full `cargo xtask check`
passed with devices and networking hidden. The logs are `default-tests.log`
and `production-gate-final.log` under `slot-release-cost-01/`.

The producer's monotonic timestamps separate an earlier submit from a
later terminal receipt. Across 2,000 steady frames per arm, the median
time from the previous Presented receipt to this frame's submit fell by
13.5–35.5 µs in the four pairs. Median receipt-to-receipt time stayed
at 16,667 µs in every arm. From the start of filling the source slot to
the Presented receipt, paired p99 shifts were +1, +1, −3 and +11 µs.
The 27–35 µs increase measured from submit remains visible. The wider
interval and the input results support enabling the change for eligible
settlements. Screen-visible response remains outside this measurement.
The replay and per-arm values are in
`slot-release-cost-01/review-phase.{py,json}`.

### Linux shared control ring experiment, November 29

The experiment starts from shipping revision 10 at `f0f975609`. Fast-forward
pulls of Redox, redox-rings, base, kernel, relibc and redox-buffer-pool
are recorded under `~/.local/state/t331/shared-ring-01/*.pin`. Redox moved to
`10f6f79`, the buffer pool to `717f6a7`, and rings was current at
`ca86de0`. Building the latter with default features disabled and sync
enabled failed on Sophia's Rust 1.96.1 at its nightly likely/unlikely
feature gate. Its nightly build ran zero tests for that configuration.

The Linux adapter uses Redox's fixed SPSC queue, cache-separated cursors and
waiter arm/recheck design. Each endpoint maps its own write page before
sealing the size and future writes. Only the owner writes its own cursors
and waiting flags. Slot payloads use aligned atomic words; the receiver
copies the length and data into private storage before decoding. Fixed
fragments reassemble the original 9P stream. The peer retains its journal
read, fids, tags and explicit acknowledgments. Successful setup uses a
private barrier on the authenticated shell connection, rechecks the live
side-channel authority and owned-ring identity, and exchanges sealed memfds
on that socket. The socket then carries doorbells and peer hangup.

Device-hidden checks exchanged frames across an exec boundary and exercised
wraparound, full queues, short I/O, private copies, wake and closure.
The 9P reactor retained a waiting read across cutover. The authenticated
owned-ring fixture drove the private barrier and received Rclunk over the
new carrier. The workspace experiment and independent panel peer are
unreleased. The native results follow.

### Native shared-ring decision, November 29

Keep the shipping socket for the revision-10 panel. The two ring modes
shared the same Linux adapter and authenticated 9P exchange. Notifying
only a waiting peer reduced combined CPU by 74.50 µs/frame against a
doorbell on every batch. The existing socket already beat the per-batch
ring in all six paired runs. Only 14.81 µs/frame of mean saving remained
when comparing the conditional ring with the socket.

| Transport | Session µs/frame | Panel peer µs/frame | Combined µs/frame |
| --- | ---: | ---: | ---: |
| Socket on the experimental build | 680.02 | 198.84 | 878.86 |
| Ring with a doorbell per batch | 735.72 | 202.83 | 938.55 |
| Ring with conditional wake | 702.67 | 161.38 | 864.05 |

All six transport orders ran at 60 Hz. Each arm completed 2,120 frames,
with 2,000 steady-state frame intervals priced using process CPU clocks.
Socket minus conditional-ring combined savings across the six blocks were
+34.12, −3.55, +23.08, −3.61, +6.36 and +32.45 µs/frame. The 1.68%
mean saving includes a peer saving of 37.46 µs/frame and a Session
increase of 22.65 µs/frame. The shipping socket averaged 6.20 µs/frame
less CPU than the experimental socket in the separate four-run socket
calibration. Its paired differences had opposite signs. The six-block
result measures the transport within one build. Shipping savings and a
comparison with niri remain unmeasured in this campaign.

The diagnostic host observed 48,755 requests and 48,756 replies per arm.
Host doorbell writes fell from 52,798 to 29,884 (43.4%). Both rings
peaked at two occupied slots and recorded zero full-queue events.
Doorbell writes count notifications issued by the host. Actual scheduler
wakeups were outside this capture.

Median frame cadence was 16,667 µs in every timed arm. Across pairs,
conditional-ring p99 increased by 22–33 µs from offer to Presented
and by 1–7 µs from the start of filling to Presented. At desktop idle
with a settled panel, the two transports each averaged 7,917 µs of
Session plus peer CPU per second, from two 12-second intervals per mode
at 100 Hz process tick resolution. With the panel animating and no
keyboard input, socket and conditional-ring means were 65,832 and
67,499 µs/s. Per-arm keyboard p95 across static and moving workloads
was 290–336 µs on the socket and 276–349 µs with conditional wake.
Each arm exercised 24 key presses and timed delivery to Kitty's PTY.
The observation ends before display scanout.

All 24 panel and eight desktop runs completed and restored tty4.
The first postflight assumed the executable name was always `sophia`.
Its corrected replay validated the diagnostic executable's truncated
Linux process name together with the original PID, start time and exact
pinned executable. The initial failure receipt remains in
`shared-ring-01/db/replay/`. The captured run was reused.
Both result files reproduced byte for byte from the retained receipts.
Under `~/.local/state/t331/`, see `shared-ring-01/result.json`,
`shared-ring-input-01/result.json` and `shared-ring-native-01/results.sha256`.
The Sophia source measured was `8eac69087`. Its experimental crate has two
open source-layout findings, an inline test module and a direct diagnostic
print. The layout receipt is `shared-ring-native-01/result-layout.log`.
Revisit a shared carrier if a
different producer shows sustained batching or the Session-side cost falls
enough to justify maintaining the mapped protocol.


### Preregistered direct comparison with the shipped socket

The earlier six pairs priced a carrier change within one experimental build.
The next decision compares the shipping socket at `f0f975609` directly with
the conditional ring at `8eac69087`. Both use the same panel executable.
Twenty-four adjacent pairs run at 60 Hz, with twelve pairs in each order.
The randomized order is fixed in `~/.local/state/t331/ring-direct-01/order.json`.
Each arm must qualify all 2,120 presentations and 2,000 timed intervals.

For each pair subtract the conditional-ring combined Session and peer CPU
from the socket combined CPU, using process-clock bracket midpoints.
Advance only if the lower end of the two-sided paired Student t 95%
interval (23 degrees of freedom) is positive and the paired mean increase
in fill-start to Presented p99 is at most 50 µs. Use every qualified pair.
An external interruption requires review and archiving both arms before a
rerun. A transport or protocol failure counts against adoption.

The desktop gate then exercises the two builds twice in each workload,
in both orders. Require focus, key-delivery and cleanup receipts. Use at
most one additional process tick in the mean 12-second settled idle phase
and at most 100 µs increase in mean per-arm key-down to PTY p95 separately
for the settled and animated panel. The launcher and replay checks live
under `~/.local/state/t331/ring-direct-native-01/`. A positive result
advances the eligible panel path to compatibility, release and layout review.

### Direct comparison result and release review, November 29

All 24 pairs qualified in the registered order. Combined process CPU was
883.44 µs/frame on shipping revision 10 and 866.70 on the conditional ring.
Mean paired savings were 16.74 µs/frame (1.90%, paired 95% confidence
interval 8.55–24.94). Twenty of the 24 pairs favored the ring. Session
rose from 685.14 to 704.30 µs/frame. The peer fell from 198.30 to 162.40.
Paired mean fill-start to Presented p99 increased 4.50 µs (budget 50).
The first stock arm of pair 23 had two interleaved diagnostic lines.
The interruption review reconciled them against the original peer journal.
Both arms were rerun and the initial capture was excluded.

All eight desktop runs passed the focus, delivery and seat cleanup checks.
Settled-panel keyboard p95 fell 12.77 µs, animated-panel p95 rose 19.17 µs
(budget 100 each). Settled idle Session and peer CPU rose from 7,500 to
8,333 µs per second. This lands at one extra 100-Hz process tick per
12-second interval, the registered limit. These are CPU and key-to-PTY
measurements on the CPU-owned-ring test panel. The installed desktop
configuration selects Lom with direct GPU access. Neither Lom-specific
CPU savings nor a new comparison against niri was measured.

All 28 pair manifests revalidated. Replay of the original captures reproduced
the CPU result and both desktop reports byte for byte. The record is under
`~/.local/state/t331/ring-direct-native-01/`, including `outcome.sha256`,
`timing-replay.log` and `desktop-replay.log`.

**Release review.** Production adoption needs a different bootstrap.
The prototype sends a shared-memory descriptor in each direction on the
original authenticated 9P socket after the barrier read. The accepted
[shell file contract](../../sophia-shell-files.md#file-descriptors-and-gpu)
and [descriptor decision](../decisions/qujwzrdz-admit-shell-content-through-a-negotiated-descriptor-channel-beside-the-9p-wire.md)
reserve descriptor delivery for a separate negotiated channel. The private
experiment also depends on a sibling Sophia checkout in the Rust SDK and
has no independent C SDK counterpart. Retain the measured conditional wake
and the bounded queues. Propose a control-ring operation on a separate
authenticated channel, with old peers remaining on the socket, and review
its custody, versioning and disconnect semantics in both SDKs. Qualification
of the release build must use the final negotiation path.

The [proposed production handshake](../decisions/nimr6g0p-negotiate-the-linux-panel-control-ring-over-the-authenticated-descriptor-channel.md) records this release decision for review.

### General shared buffer pool

Revisit Redox's chunk allocator when an identified variable-size bulk payload
shows measurable allocation or copying cost. Compare the pool against the
existing path for that payload. Require a per-peer byte limit, explicit
ownership through release, safe reuse across generations and complete
reclamation after disconnect before proposing adoption.

### December 16, ring transport scope

Upstream heads remained [redox-rings ca86de0](https://gitlab.redox-os.org/redox-os/redox-rings/-/tree/ca86de024e2d1eec3e2777653949125f50408cce)
and [redox-buffer-pool 717f6a7](https://gitlab.redox-os.org/redox-os/redox-buffer-pool/-/tree/717f6a7d1fa3b6db27c8924b6e5237f1f505d9f1).
The caller review covered base through ae903c85, kernel through 158bc616
and relibc through 87ff18fa. Two changes suggest lifecycle tests.
The [disk worker](https://gitlab.redox-os.org/redox-os/base/-/commit/49be4ce9194700089c28d8ade1bb1d68a6a93bf6)
releases the completion queue lock before yielding on a full queue.
The [event scheme](https://gitlab.redox-os.org/redox-os/kernel/-/commit/85743b656f69ced98f0236d08f284ef12f2620ab)
reaches poll cleanup even when a read fails. Exercise saturation while
another peer makes progress and check that failed waits lose their
registrations. These source changes establish no Sophia CPU saving.

The [panel contract](../../sophia-control-ring.md) has a general 9P byte
stream inside a panel-specific handshake. Arbitrary fragments carry
ordinary 9P records. The setup binds connection, grant, descriptor channel
and owned-image generations. A status reader has no image to name.
Leaving those IDs zero or manufacturing a panel identity would defeat
the binding. Keep ordinary provisioning on its 9P socket.

The initial recommendation, before the [local transport decision](../decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md),
was to wait for another sustained workload. Reuse the queue, wake,
ordered cutover and private decoding code. Specify a separate negotiated
binding to that role's authenticated transport, authority generation and
memory budget. Require independent C and Rust peers to preserve outstanding
requests, revocation and disconnect semantics. Test fallback before
commit and close on failure after commit. Keep version 1 compatible.

### Stable Rust and ownership probe, December 16

The [accepted direction](../decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md) now calls for a
common local default with performance qualification per pairing. The
initial compiler experiment left the ownership question open. We checked
the upstream Git HEAD and clean local source at
[`ca86de024e2d1eec3e2777653949125f50408cce`](https://gitlab.redox-os.org/redox-os/redox-rings/-/tree/ca86de024e2d1eec3e2777653949125f50408cce).
The package identifies itself as `redox-rings` 0.2.1. Its `LICENCE`
contains the Redox OS MIT notice. Preserve that notice in any copy.

The disposable Linux consumer re-exported `redox_rings::raw::RingHeader`.
It used Sophia's stable Rust 1.96.1, edition 2024 and an offline path
dependency with default features disabled. A device-hidden Cargo check
produced the following results.

| Source and features | Result |
| --- | --- |
| Clean upstream, no defaults | E0554 at `src/lib.rs:3` on the unconditional `likely_unlikely` feature |
| Disposable archive, no defaults | Passed after removing the feature, two imports and four `unlikely` wrappers in `raw.rs` and `ffi.rs` |
| Same archive with `redox-rings/sync` | Passed with two public async trait warnings |

The edits leave each bounds comparison in place. They may change code
generation. The [manifest](https://gitlab.redox-os.org/redox-os/redox-rings/-/blob/ca86de024e2d1eec3e2777653949125f50408cce/Cargo.toml)
still depends on `redox_syscall` with defaults disabled. We did not test
the default userspace features, execute an upstream queue, measure speed
or alter either production tree. See the consumer manifests, locks,
`rustc.log`, `check.log`, `hints.diff`, `raw.log` and `sync.log` in
`~/.local/state/sophia/development-evidence/redox-rings-fit-r4JZ6h7X/`.

The [upstream raw implementation](https://gitlab.redox-os.org/redox-os/redox-rings/-/blob/ca86de024e2d1eec3e2777653949125f50408cce/src/raw.rs)
stores both padded 32-bit atomic cursors in one header. Each index uses
its high bit for a waiter. The producer advances tail and the consumer
advances head. The ordinary typed pop reads a slot through a pointer.
The [Sophia panel contract](../../sophia-control-ring.md) assigns write
access per endpoint across two mappings. It uses 64-bit cursors, separate
wait flags and atomic words copied into private storage. Each of the 16
slots carries up to 4,096 fragment bytes. That limit applies to a fragment,
not the negotiated message size. An unchanged upstream header and typed
pop do not implement these ownership and access rules.

The [wait traits](https://gitlab.redox-os.org/redox-os/redox-rings/-/blob/ca86de024e2d1eec3e2777653949125f50408cce/src/sync/mod.rs)
are a useful separation point for host notifications. Test whether the
queue arithmetic and wake protocol can operate over endpoint-owned
storage without weakening local protections. The alternative is a
Sophia implementation with shared behavioral tests. The [selection
gate](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t349) requires a process-level proof.

### Transport selection and pin rehearsal, December 16

Keep the existing Sophia queue behind one transport per language.
The Rust host and SDK can use the same crate. The standalone C SDK
keeps its own implementation and must pass the same vectors. Import
no Redox source or dependency in this change. Review upstream fixes
before each transport release and immediately for correctness issues.
Reopen direct use when a stable core can operate on split, endpoint-owned
cursor storage and privately copied atomic words without imposing a Redox
wait backend. No operation on untrusted storage may depend on the writer
cooperating with Rust's borrowing rules.

| Property | Redox raw 0.2.1 on this host | Sophia Linux control |
| --- | --- | --- |
| Ownership | One 256-byte header aligned to 128. Consumer stores head at 0, producer stores tail at 128. Both locations share a page | Each side owns a 66,048-byte file with its own outgoing tail at 0, consumed head at 128, interests at 256 and slots at 384. The peer maps it read-only |
| Waiting | Bit 31 of each AtomicU32, set with a relaxed read-modify-write. The sync layer supplies host coordination | Separate read and credit interests. Sequentially consistent arm, recheck, publication and interest observation. Socket hints only |
| Counters | Acquire/release publication with 31 index bits. The raw producer treats entering the waiter bit as unreachable. The probe exercised slot wrap only | Unsigned wrapping u64 subtraction with distance at most 16. SDK tests cover word rollover and excessive distance |
| Payload | The producer borrows mutable typed slots. Typed pop reads through a pointer | Aligned relaxed atomic u64 copies into private storage before parsing. Peer mutation cannot change a private snapshot |

Padding prevents cache-line sharing here. It cannot assign separate
write rights within one page. Reimplementing the cursor accessors, slot
ownership, copying and waiter protocol around the upstream header would
leave two queue implementations to audit. The algorithms and conformance
cases are the useful shared boundary today.

#### Update record

Upstream [redox-rings](https://gitlab.redox-os.org/redox-os/redox-rings)
still advertised the new pin on December 16. A review of the two trees
found dependency bumps, import ordering and one unused import removal.
Neither cursor access nor typed slot semantics changed. The caller on
the probe side was identical. No Redox kernel or userspace integration
was run. The Redox MIT notice in `LICENCE` was identical in both archives
and remains in the SDK's `LICENSE.redox`.

| Input | Old and restored | New |
| --- | --- | --- |
| Git commit | `d787c28c2dba79b9325d2a5a3e8c96dce4ebb2eb` | `ca86de024e2d1eec3e2777653949125f50408cce` |
| Git archive SHA-256 | `cce9d51e04819f098077c2c6b74a2024eb7fc7d93b8183f2ae196c9b628b1ab5` | `c063c0f56043f1a14d1b52696c85d7eed987be537dc4739f2b5ffef801b39781` |
| Probe lock SHA-256 | `f79243c8ee3c288105909fd6b6030b2523c2e6ebc45b8688ec3a9a75167a24e9` | `e4ca90836c329eb2496fe65a331d24107fce3c67416b64281bff957aeeafe37f` |
| Resolved redox_syscall | 0.9.5 | 0.10.0 |
| Optional libredox minimum, disabled here | 0.2.0 | 0.2.2 |

Use the [trusted-memory probe](../../../tools/probes/redox_ring_fit.rs)
as `src/main.rs` in a disposable Cargo package named `sophia-redox-fit`,
version 0.0.0, edition 2024. Its only dependency is
`redox-rings = { path="upstream", default-features=false }`. Extract
`git archive` of the selected pin under `upstream`. Preserve the clean
archive. Against a separate copy apply one probe-only edit series.
Remove the feature line from `src/lib.rs`, the two `use core::hint::unlikely`
imports and the four `unlikely` wrappers around the distance comparisons
in `src/raw.rs` and `src/ffi.rs`. Leave the comparisons intact.
The transport maintainer owns this diagnostic change. The full/empty
assertions cover the exercise. No patch was submitted or shipped.
Retire it when upstream supports these builds on stable without the hints.

Use the archived lock for each pin. The first offline attempt lacked
redox_syscall 0.9.5. Fetching the locked dependency filled the cache
before the offline trials. In a device-hidden environment run
`cargo-slot redox-rings cargo +1.96.1 run --offline --locked` on old,
new and a fresh extraction of old with its original lock. Each processed
256 ordered values in 16 full/empty cycles. The restored file hashes
matched the original. This rehearses reference updates only.

#### Process control and limits

The Rust SDK at `fb8cae4b1123b6c80c315eb4e983c3d12c9cc3e5`
passed its independent `sophia-ring-transport` suite, including real
exec, full queues, credit at arming, hangup and corrupt distance.
The new [9P process check](../../../crates/sophia-9p/tests/ring_process.rs)
exchanges sealed files over an inherited socketpair. Both processes
refuse a write to the peer file. The real server decoder and independent
test framer complete version, attach and 30 attribute calls. Request and
reply 16 each split their length across slots 15 and 0. This fixture
uses an explicit test signal on each turn. The SDK suite exercises
conditional wakes. The malformed-distance injection is in-process.

The [server tests](../../../crates/sophia-9p/tests/pending_read_retries.rs)
also exercise a pending socket read, split mapped confirmation, flush,
a full 16-slot reply ring, progress by another client and delivery of
the blocked reply when credit returns. The
[state checks](../../../crates/sophia-9p/tests/transport_contract.rs)
exercise trial binding, delivery order, single release, replay, bounded
visits and ten wait schedules per matching interest pair. Skipping the
recheck loses a wake. These controls do not establish a live descriptor
broker, C interoperability for the proposal, performance or rollout.
Run `cargo-slot sophia cargo test --offline --locked -p sophia-9p --all-features`
under device isolation.

Evidence is in `~/.local/state/sophia/development-evidence/redox-rings-fit-r4JZ6h7X/`.
See `oldpin`, `newpin` and `rollback` for locks, source hashes and
`checked.log`, plus `check.log`, `hints.diff`, `fetch-old.log`,
`control.log`, `process.log`, `flush.log` and `contract.log`.

The final device-hidden run in `final.log` tested the sources committed
as `516dc9154c9fd245d3fded2faac6e382e6950719` on top of `326c73047`.
The sophia-9p summaries total 178 passes with all features and 172 with
default features, including helper summaries. The all-feature parent
explicitly ran the ignored process helper. Neither run reported failures.
Formatting, layout, offline metadata, crate Clippy with warnings denied
and the strict crate documentation build passed. The first documentation
build in `merged.log` reported 21 unresolved links from wire field widths.
Formatting those widths as code resolved them without changing the codec.

### Inspection transport trial, December 16

Sophia `6d96cdd53937945134850713a530457d9ab48ff4` pins the trial
records. The SDKs were built separately with rustc 1.96.1 and GCC
14.2.1 on Linux. The paired source commits are

| Implementation | Signed commit |
| --- | --- |
| Rust | `b7acae34e057138ee17c5a49e58867ea080d2278` |
| C | `c4293ec55fd42ff09920d0b39609167733dc79f6` |
| Shared import and contract checks | `92cc29d9e6a81fe1a91a533d04548355da325412` |
| Host and inspection fixture | `0a2bbad4bb942173a7a290632566be137c8025b9` |

The [common host](../../../crates/sophia-runtime/src/local_transport.rs)
reserves capacity before exposing a binding. The eight-per-grant and
32-per-Session ceilings include pending attempts. The owner checks
admission at each step. A dedicated descriptor socket carries only the
Offer and Ready packets. The last socket Rread and first mapped Tclunk
delimit the switch. Keeping one 9P connection preserves fids, pending
tags, flush ordering and delivery guards. An old peer that never
requests discovery loses only its unused reservation at the deadline.
The 48-byte panel exchange still uses its original image binding.

The [fixture](../../../crates/sophia-runtime/tests/support/inspection_transport.rs)
wraps the read-only inspection export. The parent creates both pairs
before spawning either peer. The kernel credentials on these pairs
identify their creator. This arrangement proves a supervisor handoff,
not the identity of an independently connecting tool. The trial owner
serializes revocation and delivery on one thread. A production owner
must check its real admission and hold the grant through delivery.

| Peer scenario | Observed result in each SDK |
| --- | --- |
| Discovery absent, legacy caller, grant at capacity, Prepare refused | Existing socket remains usable |
| Upgrade accepted | Same open snapshot read 64 times after the switch. An outstanding event read was flushed and foreign names stayed unavailable |
| Revoke after assembling the first mapped snapshot reply | Connection closed without delivering those bytes |
| Fresh connection with discovery absent | Socket works again without replay |

Each execution selects its path explicitly in the test log. Across
14 child exits the isolated host returned to four open descriptors,
zero ring mappings and zero reservations after every case. These are
process counts from the fixture. No recurring production logging was
added. The SDKs check lengths, single-byte mutations, descriptor counts
and aliases against literal packets. Host controls cover substituted
generations, challenge mutation, replay, duplicate live files, queued
offers racing a clunk, withdrawal before Ready and absolute expiry.

For reproduction under device and network isolation, build the Rust
`sophia-9p-client` example `local_peer` through the SDK's cargo slot
and run `make build/local_peer` in the C checkout. Set `T350_RS` and
`T350_C` to those executables inside the isolated host. Run
`cargo-slot sophia cargo test --locked --offline -p sophia-runtime --features panel-control-ring --lib inspection::tests::transport -- --include-ignored --nocapture`.
The ignored test runs a separate host process to count its own resources.

Receipts live in `~/.local/state/sophia/development-evidence/t350-BZekX7RO/`.
`rs-gate.log` records 1,039 passes plus targeted Clippy. `c-gate.log`
records the standalone checks. `before-pin.log` exercises the export
with the candidate transport before import. `pins.log` covers the
signed imports and ten pin tests. The staged Git trees matched both
SDK commits. `reopen.log` covers the paired process runs and the
separate 9P core tests. The first workspace build in `workspace.log`
found a missing module in an output test. Both output harnesses now
include the common SDK importer. Their targeted rerun is in `repair.log`.

`c66066c23` adds channel loss and refusal of a partial confirmation,
an unrelated clunk and an ordinary request before confirmation.
`worker-gate.log` records all seven transport tests with the peer
executables supplied. `workspace-2.log` records the default workspace
run while the feature-specific tests were being extended. Its summaries
total 6,739 passes, 117 ignored and no failures.

The earlier all-feature run in `host-gate.log` passed. The subsequent
`final-host.log` includes the pinned Rust SDK gate and one failure in
the panel copy control at `shell_frame_copy_combined_lane.rs:24`.
The hooked worker had a ready commit while the plain worker did not.
Both owners had admitted the same number of jobs. The service proposes
work before collecting completions, then reconciles in the same visit.
Comparing independent workers immediately therefore admits a race.
`51e574491` keeps the first-visit result, pending count and no-reservation
checks, waits on each admitted worker's existing readiness descriptor
and compares readiness and resource charges before journal publication.
The two refusal cases still compare immediately. No runtime code changed
in this correction. `full-rerun.log` records 12 passes through all five
lane tests, followed by the all-feature 9P and runtime suites with
1,202 passes, 46 ignored and no failures, then the layout check.
Counts sum test summaries and may include subprocess helpers.

**Initial evidence boundary.** The two complete SDK paths exercised a real
socket, mapped traffic, flush, revocation and recovery on a fresh
socket. The malformed packet, maximum length, simultaneous slow reader,
wait ordering and interrupted confirmation controls run at separate
layers. Before closing the [paired trial](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t350),
drive those failure cases through both peer event loops and show that
neither retries an ambiguous operation. For an independent observer,
bind the channel to the same live view, connection and grant checked by
`AuthenticatedFiles::check_side_channel`. In particular two connections
from the same process cannot be paired by PID or arrival order. Exercise
concurrent attempts and rejection of swapped channels before enabling
discovery. The hardware panel has no new CPU or latency result.

## Paired observer checkpoint, December 16

Sophia `0931943e5` imports signed Rust `e9fded31924b7146ef57b1165cfbe61806c9fb4f`
and C `abf9222e33e7bfa416cd3295598d1ee18b8aa309`. Both staged source trees
matched the upstream trees. The SDK worktrees are `~/dev/sdk-rs-t350` and
`~/dev/sdk-c-t350`, both on `feature/t350-transport`. The branches are local.
These changes extend fixtures only. They leave the wire contract, login
profile and panel unchanged.

The [reproduction steps](#inspection-transport-trial-december-16) still apply.
The isolated host ran 50 cases across the two independent executables.
After every case it counted four open descriptors, zero control mappings
and no outstanding reservation. The counts include nested peer runs within
the pressure and crash cases as part of the enclosing case.

- Each SDK received a pending event before the queued flush acknowledgement.
  Other runs let the flush win. A maximum-size write to an open read-only
  snapshot returned EBADF. The next operations succeeded.
- Test-only snapshot offsets supplied deterministic bytes for replies of
  4,096, 4,097 and 65,536 bytes including framing. With two maximum replies
  outstanding, the host stopped seeing readiness with output still queued.
  It filled the hint socket to WouldBlock. A second observer using the
  same pool finished its reads. The first then verified every byte or, in
  the crash control, exited under SIGKILL while still blocked.
- Both peers failed closed on a changed generation, grant, challenge or
  direction, an aliased, unsealed, wrong-size or nonempty mapping, a short
  packet, channel loss, silence, a lost or partial confirmation, wrong tag
  and an oversized frame. The fixture checked for extra traffic before
  reconnecting. The host separately refused swapped offers between
  simultaneous connections from one process.

Evidence is under `~/.local/state/sophia/development-evidence/t350-peer-G1873Zcb/`.
Rust 1.96.1 and GCC 14.2.1 ran with devices and network isolated.
`rs-gate.log` records 1,039 passes, fixture digests, format and targeted
Clippy. `c-gate-final.log` covers the standalone suite. `prepin.log` records
eight host tests before import. `pins.log` records ten import tests and layout.
`host-final.log` repeats the eight tests after import and runs all-feature
9P and runtime tests. Its summaries total 1,212 passes and 46 ignored,
including the isolated subprocess and repeated tests.
The first workspace log stops at slot selection and supplies no result.
`workspace-2.log` records format, locked offline metadata and the full
default workspace run with 6,739 passes, 117 ignored and zero failures.
`SHA256SUMS` verifies the six gate logs.

**Remaining boundary.** The supervisor supplied both sockets. No installed
issuer was enabled. Exact arm/sleep interleavings still rely on the queue
controls. Check failed waits and cancellation against the t350 table.
For t351 start at `AuthenticatedFiles::check_side_channel`. Bind the
descriptor channel to the specific admitted stream, view and grant.
Exercise two actual admissions from one process with exchanged channels
before measuring. Preserve the socket fallback for a clean refusal.
Use the [rollout gates](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
before pushing or installing a candidate for live testing.

## Transport teardown, December 16

Sophia `43c766fb6111bd3ff07ab8733325921d2081c0d6` imports signed Rust
`55e6cd527396dd84166705e5ca6f269d8175c881` and C
`5793987680697585598c7cfd0d4ed83552f03e96`. Both imported trees matched
their sources. Only fixtures and coverage changed. Use the
[same isolated commands](#inspection-transport-trial-december-16).

Both clients cancelled after Offer while waiting for Ready. The host
received the Offer and saw no replay. On a confirmed ring, each client
armed for the outstanding event read and forced EINVAL from the kernel
wait with an invalid nanosecond field. These are caller-owned poll sets.
Dropping the Rust pipeline or ending the C owner twice restored each
peer's original descriptor count and removed its one or two mappings
before process exit. Four cycles per SDK each ended with a fresh working
ring. Both peers then used a fresh socket against a host without discovery.
All 72 cases returned the host to four descriptors, zero mappings and
zero reservations. The [earlier cases](#paired-observer-checkpoint-december-16)
still cover flush order, channel loss, saturation and unrelated progress.
The ten arm, recheck and sleep schedules and the missed-wake mutation
are model evidence. The peer runs do not force scheduler interleavings.

The receipts are in `~/.local/state/sophia/development-evidence/t350-wait-gTcp7LIN/`.
Rust 1.96.1 and GCC 14.2.1 ran with network and devices isolated.
`prepin.log` exposed an extra inherited descriptor against a hard-coded
count. `prepin2.log` and `host.log` compare the same process before and
after teardown. `sdk-final.log` records 1,039 Rust passes, targeted
Clippy, fixture verification and the standalone C suite. `pins.log`
records ten import tests and layout. `host.log` includes the eight
transport tests and all-feature runtime and 9P suites, 1,212 passes
and 46 ignored including repeated subprocesses. `SHA256SUMS` covers
the logs. This qualifies the isolated handoff only. No installed path,
panel negotiation, history setting or physical measurement changed.

## Authenticated observer, December 16

Sophia `d762f54a0e010a507d2643764dcf9a547f57fa15` on crunch uses the
signed [SDK imports](../../../vendor/rust-desktop-sdk/manifest.json) at
`f1279dceb`. The Rust source is `8593eb5b78f7c3e2a5f4705ced36dc10873e163e`
and the [C source](../../../vendor/c-desktop-sdk/manifest.json) is
`56eb89e15863cb72ab6873e70b4596d1a97bab28`. All three branches are
local. The [client sequence](../../namespace-client-guide.md#isolated-inspection-transport-trial)
uses the pinned directory, the existing Factotum grant and an ordinary
file operation before discovery. It introduces no new record or image
permission.

The [Session listener](../../../crates/sophia-session/src/namespace_launch/observer_transport.rs)
belongs only to the independently issued view. It retains no unmatched
socket. The [inspection owner](../../../crates/sophia-runtime/src/inspection/transport.rs)
checks the exact endpoint, audience 5, admission and generation.
Explicit grant revocation serializes with the bounded service visit.
The owner releases the guard before waiting. The one-use Offer still
has to match that connection. A protected client observes PID zero for
its host. The two SDKs check peer credentials and liveness and require
the same pidfs device and inode in that case. In a separate disposable
probe each accepted the same hidden host and rejected a different live
host with the same visible credentials. No sandbox option changed.

Build `provision_peer` in each SDK worktree using the Rust namespace
example and the C `build/provision_peer` target. Under device and network
isolation set `SOPHIA_PROVISION_PEER` to each absolute executable in turn.
Run `cargo-slot sophia cargo test --locked --offline -p sophia-session --features native-session,experimental-observer-transport --lib independent_observer_external_sdk -- --ignored --nocapture`.
Repeat with only `native-session`. Each peer obtained a fresh grant,
opened a snapshot, selected the expected path without a client flag,
read on the same fid and lost access on revocation. The socket build
exercises reconnection rollback. The installed release was untouched.

The [protected issuer test](../../../crates/sophia-session/tests/support/independent_observer.rs)
uses the same command with the filter `independent_observer` and no
`--ignored`. Two concurrent admissions from one process used one grant.
The peer connected the side sockets in reverse order, checked distinct
Prepare generations and exchanged Offers. Both sides and both role
streams closed without a Ready or any extra bytes.
The same issuer then authenticated a fresh connection. It kept a pending
event read through confirmation, saw ENOENT for image, WM and repeat
discovery walks and lost the retained read on explicit revocation.

Receipts are in `~/.local/state/sophia/development-evidence/t351-auth-Orhc1UtE/`
on crunch. `sdk.log` covers Rust formatting, targeted Clippy, 1,039
passes, documentation and C `make check`. `pidfs.log` records the
disposable positive and negative controls with two inherited sockets
in a child PID namespace. `provision.log` and `socket.log` show both
choices before pin adoption. `pins.log` records signature checks,
ten import tests and layout. Both imported source trees matched the
corresponding Git trees.

At `d762f54a0`, `final.log` records all 72 transport cases on the new
pins, both protected SDKs on both paths, the crossed Offers test and
the all-feature 9P and runtime suites. The default workspace run in
`workspace.log` reported 6,397 passes, no failures and 113 ignored.
Clippy flagged the size of the experimental dispatch enum in `review.log`.
Revision `c8db396dafa971e5f1a11ebd2503bcf95c7a4ad5` allocates the switch
only on successful prebinding. In `boxed.log`, formatting and strict
all-feature Clippy passed for Session and runtime. The protected issuer
tests, both SDK ring selections and 20 runtime inspection tests passed
again. `SHA256SUMS` covers the logs. These device-hidden checks leave
observer cost and physical panel performance unmeasured.

## Observer comparison registration, December 16

Use crunch with devices and network hidden, the protected issuer at
`c8db396da`, release builds with native Session and panel control in
both arms. Add only `experimental-observer-transport` to the candidate.
Run disposable extensions of the two pinned provision peers. Keep the
same executable per SDK, grant policy, snapshot, role and request size.
Require explicit selection, nonempty replies, revocation, fresh issue,
reset and supervisor reclamation every run. Keep failed attempts.

Run ten fresh pairs per SDK. Alternate socket first and ring first
and alternate which SDK starts each round. No trimming or replacement
of slow runs. Measure each arm in this order.

1. Observe a provisioned view without a role for 250 ms. Authenticate,
   then time channel discovery, walking and opening the snapshot and
   any switch separately from the first full read of up to 65,000 bytes.
2. Hold the open role quiet for 500 ms. Read 32 groups of 16 with
   1 ms between groups, then 2,048 consecutive reads, then 128 reads
   with a 1 ms pause after submission before consuming the reply.
3. Leave another reply unread while a second authenticated socket
   connection to that export reads a snapshot. Then drain and revoke.

Record monotonic elapsed time, client CPU, both recipe workers' scheduled
CPU and voluntary switches as a wakeup proxy. Exclude the busy test
supervisor. Allow a short fixed pause before each window to sample
the workers externally. Count that pause against worker CPU only.
Record process memory and mapping extent, descriptors and setup bytes.
Use separate short syscall traces for call counts and idle cadence.
No tracing in the timed arms. No diagnostic code in installed paths.

For each SDK use paired differences (ring minus socket) with two-sided
95% Student intervals across the ten pairs (9 degrees of freedom).
Require the upper bound on combined CPU per read to stay within 5%
of control in each repeated workload, and lower throughput bounds
within 5% of control. Use paired differences against the scaled
control for these tests. Allow 50 µs added to the mean per-run
nearest-rank p99 in each repeated workload and to the first read,
using the upper bound. Allow 1 ms extra setup wall time and 500 µs
extra combined setup CPU after authentication by the same rule.
Require second-client completion within one second every time.

Apply the [trial resource limits](../../local-9p-transport-trial.md)
including 139,264 shared bytes per pair on 4 KiB pages. Allow 512 KiB
additional combined proportional resident growth from before admission
to the end of continuous reads (upper bound). Require no client polling
or extra periodic host wake source while idle. Compare with the existing
20 ms checks and allow two extra voluntary switches across both workers
per half second on the upper bound. Any failure or inconclusive bound
holds rollout. No physical claim follows from this comparison.

## First observer costs, December 16

The [registered comparison](#observer-comparison-registration-december-16)
at `b12d92920` failed. The same provision peers used the expected path
on every run, and both clients used less CPU on continuous reads.
The role workers spent more than the clients saved. Values below are
means across ten pairs with the paired 95% interval for ring minus
socket. CPU includes the client and the inspection and portal workers.

| SDK and workload | Socket | Ring | Difference interval |
| --- | ---: | ---: | ---: |
| Rust setup CPU, µs | 109.71 | 631.78 | 473.99 to 570.15 |
| C setup CPU, µs | 106.96 | 720.06 | 553.09 to 673.10 |
| Rust burst CPU, µs/read | 20.17 | 24.79 | 4.11 to 5.12 |
| C burst CPU, µs/read | 22.12 | 23.93 | 0.04 to 3.58 |
| Rust continuous CPU, µs/read | 19.70 | 22.67 | 2.51 to 3.45 |
| C continuous CPU, µs/read | 21.33 | 21.78 | −0.33 to 1.22 |
| Rust continuous reads/s | 73,296 | 56,646 | −18,196 to −15,104 |
| C continuous reads/s | 64,263 | 56,174 | −10,588 to −5,590 |
| Rust delayed CPU, µs/read | 21.91 | 37.71 | 14.83 to 16.78 |
| C delayed CPU, µs/read | 21.92 | 38.40 | 15.45 to 17.50 |

Neither SDK established the 5% CPU limit on any repeated workload.
Both missed continuous throughput. Rust burst throughput was inconclusive.
Both met the wall, latency, progress, idle switch and memory limits.
The two workers made 52 voluntary switches in each quiet sample,
including the sampling pause. Each client slept once. Idle worker
CPU still rose by 225 µs for Rust and 278 µs for C per sample.

Separate traces show 256 wake-pipe writes for 128 delayed Rust reads
and 254 for C, against 128 each on the socket. After the outer wait
on the socket bell, the inner wait could see the ready queue, select
the local eventfd and leave the bell readable. A second visit then
repeated custody checks. The listener also attempted to accept a side
channel on every visit, including idle deadlines.

Receipts live on crunch in
`~/.local/state/sophia/development-evidence/t351-cost-AA1aDsyk/`.
`build.py` extends each pinned SDK fixture outside the source trees.
`build3.log` identifies the four binaries. The builds used Rust 1.96.1
in both checkouts and GCC 14.2.1. The nightly version in `env.log`
is the default outside those checkouts. Each `timed-*.json` records
the selected path, client timings and counters, worker samples and
memory. `report.py timed` gives the means, intervals and scaled tests
in `report.log`. Times in the raw files are nanoseconds. The 15 ms
pause before each phase lets the parent sample the two role workers
before client timing starts. Worker costs include that pause and may
include other activity in those workers. Voluntary switches approximate
wakeups. There was no kernel scheduler trace. `calls.log` counts calls
by start time from separate raw-argument strace runs.

The first sampler stopped on a third thread with a similar name.
The validation run exposed a three-second wait when the disposable C
peer polled before checking a buffered reply. The corrected peer
checks the completion queue first. Neither validation attempt entered
the ten pairs. The first trace exceeded the sampler's start margin.
The diagnostic rerun uses only the client's timestamp boundaries.
No timed pair was removed. `SHA256SUMS` covers these files.

### Repeat rule

Repeat the complete comparison with a nonblocking visit on the active
observer ring and accept the side channel only on readiness. Use the
same clients, fresh socket controls, ordering, sample sizes, workloads
and limits. Check whether the extra delayed-reader visits disappear
in the separate traces. Keep all authority checks and the 20 ms wait.

## Observer cost repeat, December 16

At `19138557632d9694a053794a3c826ef2f9fb6a68`, the
[active inspection owner](../../../crates/sophia-runtime/src/inspection/authenticated.rs)
uses one [nonblocking visit](../../../crates/sophia-9p/src/unix.rs)
after the external wait. It still services pending reads and checks
the connection, revocation and delivery. The listener accepts channels
only on readiness. The [regression test](../../../crates/sophia-9p/tests/support/observed_readiness.rs)
checks a real wake, a quiet visit, hangup and the absence of a nested
poll. The panel keeps its existing service path.

All 40 fresh grants selected the intended transport and passed the
second-client, revoke, fresh issue, reset and supervisor cleanup checks.
Both SDK executables matched the [first comparison](#first-observer-costs-december-16)
by hash. The table reports means and two-sided 95% intervals for paired
differences. The percentage gates use the scaled controls in the
[registration](#observer-comparison-registration-december-16).

| SDK and workload | Socket | Ring | Difference interval |
| --- | ---: | ---: | ---: |
| Rust setup CPU, µs | 117.01 | 552.47 | 392.43 to 478.48 |
| C setup CPU, µs | 105.02 | 658.81 | 496.77 to 610.80 |
| Rust burst CPU, µs/read | 20.21 | 21.24 | 0.74 to 1.31 |
| C burst CPU, µs/read | 21.73 | 20.71 | −1.99 to −0.07 |
| Rust continuous CPU, µs/read | 19.72 | 20.20 | 0.30 to 0.67 |
| C continuous CPU, µs/read | 21.97 | 19.39 | −3.26 to −1.91 |
| Rust continuous reads/s | 72,825 | 66,618 | −7,071 to −5,343 |
| C continuous reads/s | 62,326 | 63,946 | −3,154 to 6,393 |
| Rust delayed CPU, µs/read | 22.14 | 22.98 | −1.61 to 3.30 |
| C delayed CPU, µs/read | 22.57 | 22.07 | −0.93 to −0.08 |

The upper bound for extra C setup CPU was 611 µs against 500 µs.
Continuous throughput fell below 95% of control in Rust. The lower
bound for C against the scaled control was −38 reads/s. Its mean
continuous p99 rose 24.45 µs with an upper bound of 79.86 µs against
50 µs. Pair eight includes a 266.04 µs C ring p99 and 32.09 µs per
delayed Rust read. Both stay in the results. Their cause is unknown.
The upper bounds for Rust burst and delayed CPU exceeded 105% of
control by 0.30 and 2.20 µs/read respectively. All other registered
timing limits passed. The second client always finished within 408 ms.

The 500 ms idle phase showed only one client sleep, no client poll
and no new wake source. Both workers together averaged 52 voluntary
switches on the ring including the sampling pause. Each process mapped
139,264 shared bytes. Combined proportional resident growth above
control had upper bounds of 160.42 KiB for Rust and 194.85 KiB for C.
Descriptor counts stayed stable from setup through the delayed reads.

In separate traces the host drained 128 notifications on 128 delayed
reads with each SDK. The worker wake pipe had 128 reads with no
self-writes. On 2,048 continuous reads the workers made 26,655 polls
against 16,414 for Rust sockets and 16,416 for C sockets. The Rust
peer made 6,144 polls against 4,096. The C peer made 2,048 against
4,096. Setup used 72 getsockopt calls in C and 42 in Rust. Both
sent a 72-byte Offer and received a 72-byte Ready. These counts
locate extra work. They do not establish which checks can be combined.

The repeat receipts are in
`~/.local/state/sophia/development-evidence/t351-visit-Qv90WVBL/`
on crunch. `repeat.log` records hashes and order, `report.log` gives
each cost and uncertainty bound, and `calls.log` covers the separate
traces. `audit.py` independently checked both sets of samples, including
their order, counts, memory, stable descriptors and scaled comparisons.

### Observer call stacks and panel controls

Separate short runs used eight continuous reads and captured poll
stacks. In `stacks2.log`, both arms check liveness and grant status
on the normal inspection path. The ring also checks before delivery
and in `authorized_switch` after service. Each check visits launch
custody once and the grant recipient twice. The ring avoids the
inner server poll. That accounts for the net five additional host
polls per read in the longer traces. On the Rust peer, all 24 polls
on the ring and 16 on the socket were inside `Pipeline::wait`. On
the C peer, six socket option checks came from local begin and 66
from service. The first whole-process stack trace timed out. The
first focused pass duplicated a thread selection and misinterpreted
file offsets. Use only the corrected `frames.py` results for call
sites. None of these traced runs measures cost.

The reference source was `c6e44e5`. A temporary manifest used the
current Sophia checkout and its pinned SDK with observer transport off
and on. The first archive omitted the shared producer journal. With
that source included the socket build passed, but the observer build
reported `NotConnected` in the revision 13 deferred case while servicing
content resources after all four preparation receipts. See `owner2.log`.
Five alternating pairs then passed all revision 10 and 13 streaming and
deferred receipt checks in `owner3.log`. The disconnect remains unexplained.
The same run verified the archived guest input hashes, accepted
`bothRelease` and rejected `stockRelease` with 20,000 empty reads and
2,000 writes. This checks the budget test against prior captures.
There is no guest or physical qualification of the new binaries.

In `vtests.log`, formatting, locked metadata and strict all-feature
Clippy passed for the affected crates. The protected issuer tests
passed. The all-feature 9P and runtime suites reported 1,204 passes
and 46 ignored. The default workspace in `default.log` reported
6,397 passes and 113 ignored. Both evidence directories have verified
`SHA256SUMS` manifests.

## Observer client registration, December 16

Test signed Rust `7de7dd07791fa0b99ce159aa23fc8d6b3176c624` and
C `3c5cb109cc267d0d2e126dd17e941f79bf0ba719` against both unchanged
release hosts from [the repeat](#observer-cost-repeat-december-16).
Keep their hashes fixed to isolate client changes before considering
new host pins. Repeat the [registered ten pairs per SDK](#observer-comparison-registration-december-16)
without changing the workload, order, inclusion rule or limits.
In separate traces count Rust waits during continuous reads and C
peer identity queries during setup. Require the existing 72 transport
cases and authenticated path checks. No change to the socket default
or the physical gate follows from an isolated client result.

## Observer client results, December 16

The [registered clients](#observer-client-registration-december-16) failed
qualification. Neither revision was imported. Both Session executables
matched the [previous comparison](#observer-cost-repeat-december-16)
by hash. Registration was at `f961d9954`. The first attempt missed
the start of the Rust ring authentication window. The sampler rejected
it before setup. The incomplete pair is preserved. A new full sequence
of ten pairs per SDK ran in the registered order without exclusions.

All 40 runs selected the expected transport, served a second authenticated
connection within 422 ms, revoked the first grant, issued a fresh one,
reset and reclaimed the supervisor. Means and paired 95% intervals below
use the same units and [limits](#observer-comparison-registration-december-16)
as before. The last column gives ring minus socket.

| SDK and workload | Socket | Ring | Difference interval |
| --- | ---: | ---: | ---: |
| Rust setup CPU, µs | 122.37 | 591.50 | 453.49 to 484.77 |
| C setup CPU, µs | 112.26 | 606.80 | 440.56 to 548.51 |
| Rust burst CPU, µs/read | 20.05 | 20.42 | −0.99 to 1.74 |
| C burst CPU, µs/read | 22.10 | 20.53 | −3.07 to −0.07 |
| Rust continuous CPU, µs/read | 19.28 | 19.03 | −0.98 to 0.49 |
| C continuous CPU, µs/read | 22.15 | 19.19 | −3.67 to −2.25 |
| Rust continuous reads/s | 74,964 | 64,864 | −14,040 to −6,160 |
| C continuous reads/s | 60,969 | 65,033 | −837 to 8,964 |
| Rust delayed CPU, µs/read | 21.40 | 22.58 | −0.50 to 2.87 |
| C delayed CPU, µs/read | 23.54 | 23.12 | −3.95 to 3.10 |

Rust continuous throughput fell 13.5%. Even the upper confidence
bound was 2,481 reads/s below 95% of control. The Rust client saved
2.17 µs per continuous read while the workers spent 1.92 µs more.
The Rust burst throughput lower bound missed by 28.36 reads/s.
Its burst and delayed CPU upper bounds exceeded 105% of control by
0.74 and 1.81 µs/read. The delayed p99 upper bound was 122.16 µs
above control against an allowance of 50 µs. C exceeded the setup
CPU allowance by 48.51 µs and the delayed CPU limit by 2.01 µs/read
at the upper bounds. The other registered timing checks passed.

Each idle client slept once. Neither polled. Both workers together
recorded 52 voluntary switches per arm with no additional wake source.
The shared extent stayed at 139,264 bytes per process on the ring.
The upper bounds on extra proportional resident growth were 175.80 KiB
for Rust and 127.80 KiB for C. Descriptor counts stayed constant from
setup through delayed reads.

Separate traces show 2,048 client polls for 2,048 continuous ring
reads in each SDK, down from 6,144 in Rust. Socket clients made 4,096.
The ring workers still made about 26,655 polls against 16,415.
Both ring clients made 42 setup socket option queries, down from 72
in C. Each sent a 72-byte Offer and received a 72-byte Ready.
The reduction in calls alone did not qualify either client.

Rust now waits for the role bell only when the queues require it.
An early attempt left a stale notification when the reply arrived
between arming and waiting. Draining the bell on receive passed 300
repetitions with a second reply and a retained first reply. Panel
discovery keeps its prior wait path. C checks both sockets at entry,
uses the admitted stream for Walk and Open, then checks again at
Prepare and through confirmation. Replacing the side socket before
Prepare failed closed.

Evidence on crunch is in
`~/.local/state/sophia/development-evidence/t351-client-W1qwqGYu/`.
`incomplete-repeat.log` records the missed window. See `repeat.log`,
`report.log`, `audit.log`, `verify.log` and `calls.log` for the full
sequence, bounds, independent checks and separate traces. In
`candidateGate.log` both peers passed all 36 transport cases each.
In `rollback.log` the unmodified provision examples selected ring,
then socket on new connections with fresh authority. Both release
hosts passed their five protected issuer tests.

`sdkchecks.log` records C checks and the first Rust documentation
failure. The three affected client links were corrected. `sdkFinal.log`
records 1,040 Rust passes, targeted Clippy and client documentation
checks. Seven unrelated shell protocol warnings remain in the workspace
documentation. See `stressRun.log` and `stress2.log` for the wait race.
The evidence manifest covers 137 files and verified successfully.

### Panel owner lifetime, December 16

At reference revision `c6e44e5` the peer could close the socket after
its fourth receipt while the fixture was entering another owner turn.
Calling the content service alone after peer completion passed.
Calling `turn_connected` first reproduced the earlier revision 13
deferred failure at `host.rs:36` with `NotConnected`. The journal
already showed four presentations, three predecessor releases and
stream closure.

External test branch `test/t351-panel-peer-lifetime` at
`07b5fc31a09b362d5406d27bf836970c12819c09` keeps the successful
peer's wire in the thread result until explicit owner close. The
fixture always runs the final turn. With that turn and the old drop
order, `finalOwner.log` reproduces the failure. With the fix, five
alternating pairs passed both owner tests on the current Sophia pins,
with observer support off and on. These include the revision 10 and
13 receipts, byte comparisons at both heights and owner quiescence.
The production panel and qualified binary were untouched. This gives
no new guest work counts or physical CPU/frame result.

## Observer host phases, December 16

At `98368fa66`, a disposable archive recorded monotonic timestamps in
each inspection worker. Each build used the same [candidate peers](#observer-client-registration-december-16).
The worker wrote its samples at shutdown. Each of the four diagnostic
runs accounted for all 512 burst, 2,048 continuous and 128 delayed
replies. The table gives median elapsed µs per continuous reply.
The write ends on return from the driver. The next interval includes
the rest of the turn up to entry into the external poll.

| Phase | Rust socket | Rust ring | C socket | C ring |
| --- | ---: | ---: | ---: | ---: |
| Wait return through write | 7.14 | 7.42 | 7.21 | 8.65 |
| Within that, delivery guard | 0.02 | 1.62 | 0.02 | 1.69 |
| Write return to next wait | 4.46 | 6.20 | 4.52 | 7.04 |
| Within that, post-visit admission | 0.02 | 1.67 | 0.02 | 1.73 |
| Within that, dispatch and wait setup | 4.40 | 4.49 | 4.46 | 5.01 |

The [dispatcher](../../../crates/sophia-session/src/namespace_launch/dispatch.rs)
attempted to accept new connections even when only a connected client
woke it. Both paths paid that cost. The independent worker also polled
the same issuer twice in each authority check. It took its custody
from the recipient, then asked the same recipient to check custody
again before polling the opener and channel. These traces locate work.
Use separate uninstrumented builds to decide qualification.

### Host comparison registration

Keep the SDK candidates fixed by hash. Test the same host changes on
both sides. Accept on listener readiness and combine the four handles
in a fresh poll at each independent grant check. Preserve admission,
guarded delivery, post-visit validation, idle cadence and withdrawal.
Repeat the [registered comparison](#observer-comparison-registration-december-16)
in full on the new socket and ring builds. Preserve every attempt.
Check listener accepts and worker poll counts separately under tracing.
Require the provisioning, protected observer and 72 transport cases,
then repeat the external owner controls. Keep the socket default and
current SDK pins unless both clients clear the cost limits.

## Observer host results, December 16

At signed Sophia `40fb29b47dbb79cdcbc6f5693da22012faf30237`, the
[grant worker](../../../crates/sophia-session/src/launch_authentication/custody.rs)
derives its custody from the grant's own recipient. Each grant check
uses a fresh [four-descriptor poll](../../../crates/sophia-runtime/src/supervisor/launch_custody.rs)
for the issuer wrapper, issuer peer, opener and channel. Withdrawal is
checked on both sides of the poll. A failed observation ends access.
Ordinary supervised clients still use their own two process handles.
After the first visit the role worker attempts new accepts only when
a listener signals. Both release hosts include these changes.

The [registered comparison](#host-comparison-registration) passed for
Rust and missed two C limits. The client hashes matched the
[previous trial](#observer-client-results-december-16). Each SDK used
ten new alternating pairs. The table gives means and the paired 95%
interval for ring minus socket. All 40 samples are included.

| SDK and workload | Socket | Ring | Difference interval |
| --- | ---: | ---: | ---: |
| Rust setup CPU, µs | 107.01 | 564.22 | 423.95 to 490.46 |
| C setup CPU, µs | 108.57 | 575.50 | 428.38 to 505.48 |
| Rust burst CPU, µs/read | 15.82 | 15.64 | −0.50 to 0.14 |
| C burst CPU, µs/read | 15.93 | 16.23 | −0.49 to 1.08 |
| Rust continuous CPU, µs/read | 15.47 | 14.99 | −0.90 to −0.07 |
| C continuous CPU, µs/read | 15.65 | 15.30 | −0.78 to 0.08 |
| Rust continuous reads/s | 70,597 | 78,050 | 5,869 to 9,037 |
| C continuous reads/s | 69,108 | 76,269 | 5,588 to 8,734 |
| Rust delayed CPU, µs/read | 17.00 | 14.53 | −3.30 to −1.64 |
| C delayed CPU, µs/read | 16.78 | 15.55 | −2.05 to −0.42 |

The C setup CPU upper bound exceeded the 500 µs allowance by 5.48 µs.
The client accounted for 230.00 µs of the mean increase and the workers
for 236.94 µs. In bursts the C client saved 1.04 µs/read while the
workers spent 1.33 µs/read more. The paired upper bound against 105%
of socket CPU was +0.286 µs/read. Both means were within the allowances.
Neither interval established compliance. The other timing gates passed,
including first read and all repeated p99 comparisons.

Both clients slept once during each idle period. The workers averaged
52 voluntary switches per half second in each arm. No new periodic wake
source appeared. Shared mappings were 139,264 bytes per process with
stable descriptor counts. The upper bounds for additional proportional
resident growth were 404.39 KiB for Rust and 339.82 KiB for C. Every
second connection finished within 412 ms. All runs passed selection,
revocation, reissue, reset and supervisor cleanup.

On 2,048 continuous reads the separate traces counted 10,255 worker
polls on the Rust ring against 8,214 on sockets. C had 10,257 against
8,217. The previous ring hosts used about 26,655 polls. No worker
attempted an accept during continuous reads. Setup still made 66 socket
option queries on the host and 42 on each ring client. Review where
time goes before changing identity or wait handling.

### Host validation and evidence

See `~/.local/state/sophia/development-evidence/t351-phases-2MCcGqFO/`
on crunch. The first diagnostic patch stopped at an ambiguous insertion
point. `profile2.log` and `phases.log` cover the corrected build and
diagnostic runs. The first subsequent socket build reused an instrumented
9P library. `rejected-symbols.log` records the detection before timing.
After rebuilding from the checkout, `artifacts.py` checked both executables
for diagnostic symbols and matched the SDK hashes. `binaries.sha256`
verified before and after the comparison. See `repeat.log`, `report.log`,
`audit.log`, `verify.log`, `split.log`, `calls.log` and `counts.log`.
The 132-file evidence manifest verified.

The [recipient test](../../../crates/sophia-runtime/tests/provision.rs)
observed channel loss and issuer withdrawal without another service
turn and preserved the first end reason. Formatting, locked metadata,
provisioning tests and strict all-feature Clippy for runtime and Session
passed. The 72 transport cases, five protected issuer tests per host and
both unmodified examples on ring and socket passed. The all-feature 9P
and runtime suites passed 1,205 tests with 46 ignored. The default
workspace passed 6,398 with 113 ignored. See `unit.log`, `candidate.log`,
`rollback.log` and `default.log`.

The [corrected external owner](#panel-owner-lifetime-december-16)
passed five pairs with observer support off and on using the existing
Sophia pins. See `finalOwner.log`. The socket default and installed
panel remain unchanged. No new guest work counts or physical frame
measurements were taken.

## C setup and burst diagnostics, December 16

Five alternating diagnostic pairs used C `3c5cb10` and the host at
`44e609210`. The test executables sampled thread CPU around each
operation. Clock calls and logging affect this work. Keep these figures
separate from qualification.

| Work in ring setup | Mean client µs | Mean worker µs |
| --- | ---: | ---: |
| Verify both sockets | 78.60 (7 checks) | 90.47 (11 checks) |
| Create mapping | 13.21 | 16.54 |
| Send or receive Offer | 4.44 | 6.57 |
| Connect peer mapping | 15.14 including Ready | 12.43 |

The client spent 64.22 µs connecting the side channel. The host sent
Ready in 6.12 µs. From Ready through the barrier reply the client spent
33.35 µs, then 32.62 µs through confirmation. These two spans include
their own identity checks. Do not add them to the first row.

Per transport the probe captured five initial reads, 155 immediately
after a 1 ms pause and 2,400 others. The ring worker averaged 11.83 µs
after pauses and 11.30 µs otherwise, measured from wait return to the
next poll. The socket worker used 10.42 and 10.48 µs respectively.
The ring client used 6.20 and 6.06 µs against 7.59 and 7.39 µs on
sockets. The larger first read after the idle phase occurred only
once in each group of 512. There is little evidence for treating
pause boundaries as the main burst cost.

### C output registration

Use signed C `60830238b1da057c2365d0719a0d4c044fdff5f6` with Rust
`7de7dd0` and the two [previous host executables](#observer-host-results-december-16)
unchanged by hash. The C client may send the next setup request during
the current service visit only if no output was eligible on entry.
Keep all deadlines, peer checks per visit, reply order, retry rules
and per-direction budgets. Expect five client identity checks instead
of seven on an uncontended ring switch. Count calls separately.

Repeat the [registered ten pairs](#observer-comparison-registration-december-16)
for both clients with identical peer workloads, arm order, inclusion
rules and bounds. Retain every attempt and report the burst gate as
measured. Require transport and protected issuer tests, including
reconnection rollback. Keep the default and pins until both pass.

## C output results and SDK import, December 16

The C split-write test failed before the change. With four bytes of
credit it now sends the Lopen prefix after Walk, spends the next 11
finishing it and leaves Prepare queued. The C suite, 36 transport
cases per SDK and five protected issuer tests per host passed. Fresh
connections selected the expected path on both hosts.

Both SDKs passed every bound across 40 untrimmed arms. The separate
C ring setup trace had 30 getsockopt calls and 16 polls, down from
42 and 21. All five visits checked both sockets. The burst path did
not change. Its result below describes this sample only.

| SDK | Added setup CPU µs (95% interval) | Burst µs/read, socket → ring | Upper bound vs 105% control µs/read | Continuous reads/s, socket → ring |
| --- | ---: | ---: | ---: | ---: |
| Rust | 429.21 (387.05 to 471.36) | 15.545 → 15.489 | −0.699 | 71,028 → 78,582 |
| C | 434.30 (399.71 to 468.89) | 16.077 → 15.960 | −0.266 | 69,240 → 76,702 |

On crunch see `~/.local/state/sophia/development-evidence/` under
`t351-phases-2MCcGqFO` for diagnostics and `t351-burst-yixVjeH5`
for tests, hashes, raw pairs, separate traces and checks. An initial
diagnostic launch lacked its source path. The first rollback manifest
had inconsistent spacing and failed verification before testing.
Both attempts are retained.

### Pinned comparison registration

Sophia `b190e9e99` imports both signed revisions through xtask.
Both source tree IDs match upstream. Repeat the [same comparison](#observer-comparison-registration-december-16)
on rebuilt hosts with these pins, ten new alternating pairs per SDK,
all prior limits and inclusion rules unchanged. Keep results separate.
Repeat the owner checks with both feature settings and check the
qualified producer and the updated producer in the guest. Keep
automatic selection experimental pending all gates.

## Pinned observer results, December 16

Both SDKs passed the [registered repeat](#pinned-comparison-registration)
on crunch. The release hosts rebuilt against the imported trees.
All four executables matched the pre-import hashes. Ten alternating
pairs per SDK completed with no exclusions. The table gives socket
and ring means and the upper bound on ring CPU minus 105% of socket
CPU, in µs per read. A value above zero fails that test.

| SDK and workload | Socket | Ring | Upper bound | Reads/s, socket → ring | Added p99 upper bound µs |
| --- | ---: | ---: | ---: | ---: | ---: |
| Rust burst | 15.683 | 15.566 | −0.650 | 12,799 → 12,847 | 9.85 |
| Rust continuous | 15.375 | 14.832 | −1.044 | 70,884 → 78,481 | 1.05 |
| Rust delayed | 16.746 | 15.284 | −1.454 | 946 → 947 | 2.22 |
| C burst | 15.882 | 15.839 | −0.584 | 12,746 → 12,785 | 11.65 |
| C continuous | 15.734 | 15.209 | −0.711 | 69,372 → 76,625 | 1.15 |
| C delayed | 17.045 | 15.193 | −2.067 | 946 → 947 | −1.75 |

The switch still costs CPU. Rust added 430.94 µs at setup (95%
interval 384.73 to 477.15), C 447.45 (423.59 to 471.30). The upper
bounds for added wall time were 358.06 and 387.53 µs. For the first
read they were 33.28 and 24.66 µs. All throughput lower bounds cleared
95% of control. The other connection always completed within 411 ms.

Each endpoint mapped 139,264 bytes. Descriptor counts were stable.
The upper bounds for additional proportional resident growth were
358.10 and 334.20 KiB. Each idle peer slept once without polling.
Workers switched voluntarily about 52 times per half second in both
arms. Separate traces showed the existing 20 ms checks. During 2,048
continuous reads both peers halved their poll count to 2,048. Worker
polls rose from 8,215 to 10,256 for Rust and 8,217 to 10,259 for C.
The host made 66 socket option queries at ring setup. Rust made 42
and C made 30.

In `t351-adopt-jVMlwWmG` see `pin.log` for signatures, ten import
tests and layout. See `postcheck.log` for formatting, locked metadata,
strict all-feature Clippy, 72 transport cases, protected issuer tests
and the all-feature 9P and runtime suites (1,205 passed, 46 ignored).
The default workspace passed 6,398 tests with 113 ignored. Both
unmodified provision peers selected the ring on the feature build
and the socket with a fresh grant on rollback. Each host passed five
issuer tests. See `default.log`, `rollback.log`, `binaries.sha256`,
`repeat.log`, `report.log`, `audit.log`, `calls.log` and `verify.log`.
All measured arms passed selection, revocation, reissue and cleanup.

## Panel checks on the imported SDKs, December 16

The [reference owner](#panel-owner-lifetime-december-16) at `07b5fc3`
passed five pairs with the observer feature off and on. Both revisions
10 and 13 preserved pixel bytes and the streaming and deferred receipt
boundaries. The guest producer used that same checkout with Sophia's
vendored Rust sources. No panel protocol change was required.

Each of four new boots selected mapped revision 13 with history off,
matched all 2,120 offers to deferred preparation receipts, presented
2,120 frames and settled 2,119 predecessor releases. Each had 2,000
consecutive measured refresh intervals, three empty reads per interval
and zero write or writev calls in the window. All four traces had
coverage before and after the window and zero overruns. The Session
and sampler exited cleanly.

| Guest | Session SHA-256 prefix | Producer SHA-256 prefix | One-byte hints |
| --- | --- | --- | ---: |
| Pinned control | `76fc2a58` | `7142c909` | 3,951 |
| Updated producer | `76fc2a58` | `6708dee0` | 3,941 |
| Prior hardware binaries | `36177039` | `8c67dd27` | 3,970 |
| Integrated candidate | `85e0580b` | `6708dee0` | 3,998 |

The first pair held guest Session `f6810822d` fixed. The prior
hardware producer's original release path now names the Git-pinned
control. Its dependency artifact still matches the hardware receipt
by hash. The integrated Session used `b190e9e99` with native Session,
experimental native frame readback and the experimental observer
feature. The first native build lacked the guest's required frame
feature and was never booted. The integrated build used ordinary
release optimization. These are single-output, traced work checks.
Some boots overlapped builds. Do not compare their CPU figures or
substitute them for the trained two-display physical comparison.

On crunch see `~/.local/state/sophia/development-evidence/t351-adopt-jVMlwWmG/`.
See `finalOwner.log`, `oldpaths.log`, `hwPeer.sha256`, `hwSession.sha256`,
`frameHost.log`, the four guest directories and `confirm.log`.
The external work test in `budget.log` accepted every fresh trace and
rejected the historical stock trace with 20,000 empty reads and 2,000
timed writes. Guest overlays were temporary. No installed file changed.

## Physical comparison inputs, December 16

The old campaign's offline verifier stopped at libinput. A read-only
audit of all 403 recorded inputs found three differences. The retired
checkout's launcher matches the current checkout by hash. The original
producer is available at the dependency path recorded above.
`libinput.so.10` changed from `09ad6e83` to `fcc2d6a8`
(`libinput-1.33.0_1`). Both Sessions link it. Keep the old receipts
intact. Use a new campaign and check the library on both arms.

The candidate used the same three isolated training workloads as
the qualified control. X, panel and lean guests completed. The merged
profile covered 43,694 functions. The first optimization build used
a different wrapper path and reported missing profile data. Reject
`07fdfdf9`. Rebuilding with the training wrapper path and forcing
recompilation produced `50b63667` with no warnings. Only the latter
is eligible. Neither comparison executable contains the LLVM profile
writer.

In `t351-adopt-jVMlwWmG`, see `history.log`, `drift.log`,
`production/training-stats.log`, `production/use.log` (rejected),
`production/matched.log`, `pairInputs.log` and `pair.sha256`.
Verify the six hashes again before packaging. The first two entries
are the exact prior hardware control (Session `1c0dd2060`, producer
`b804481` with Rust `dc7c3b5`). The next two are the trained candidate
and its producer. The last two are the common launcher and library.
Cargo slots are mutable. No executable is archived in the evidence.

The trained candidate passed a fifth guest boot with the same mapped
revision 13, receipts, presentation and release counts, zero misses,
6,000 empty reads, 3,999 hints and no timed writes. See
`guestTrained.log`, `confirmAll.log` and `finalBudget.log`. All five
traces passed the external guard and the old negative control failed
as expected. The 269-file evidence manifest verified. No live seat,
physical CRC, input or physical frame timing was exercised.

## Two-display campaign, December 16

The first campaign in `~/.local/state/t331/t351-ya2bl5cs/` is complete.
Retain it for review. See the [results](#physical-comparison-results-december-16).

The launcher rechecks the inputs and idle seat before requesting
sudo for tty4. It uses the existing VT, PAM, display and cleanup
checks. The noninteractive SSH session required a password and did
not launch the campaign. Keep the two detached source checkouts
`~/dev/sophia-t351-control-EBff9bRT` and
`~/dev/sophia-t351-trial-EBff9bRT` clean until the run and review
finish. The capture tool verifies each signed commit and launcher.
Do not rebuild into the pinned slots before the run.

The [comparison inputs](#physical-comparison-inputs-december-16)
and 269-file evidence manifest verified. The control checkout is
`1c0dd2060`. The candidate checkout is `520f37adb`, which differs
from `b190e9e99` only in notes. Both use the same libinput and the
same launcher contents. There are 500 pinned files. The SHA-256 of
`ssh/campaign-pins.json` is
`4f669d0788b91af7362392b0b0069ff6e07ff3768ab3008e52b4100803017880`.

The four held-shade runs use the same CRC peer. Control full and off
are `qb` and `qd`, candidate full and off are `qx` and `qy`. Require
all 128 distinct shades to match across the four. Only HDMI-A-2 is
sampled for pixels. The next 24 runs alternate which arm starts each
pair. Both timed producers defer preparation receipts. Both must
drain after the measured window. The old streaming control fails
this test. Each run uses history off, 120 warmup presentations and
2,000 intervals on mapped revision 13 with no observer workload.

Read `summary.txt`, `result.json`, per-arm checkpoints and attempt
logs under the campaign directory. Apply the [registered limits](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351).
Exit 42 records a cadence rejection. The first launcher masked
comparison exit 43 as exit 1.
Keep every attempt. Review custody, idle input, responsiveness,
both display readbacks, releases and cleanup before any rollout.

Preparation evidence is in `~/.local/state/t331/t351-prep-EBff9bRT/`.
The first namespace mapped the root-owned PAM helper to UID 65534.
The second preparation used Landlock to restrict device access while
preserving real ownership. All 28 native plans passed preparation
and the read-only launch checks. The verifier refused a modified peer
configuration mounted privately over one arm. Six prior hardware
rows reproduced exactly. Replaying the two archived shade fixtures
through all four paths matched their receipts and rejected a changed
shade. These are analysis checks only.

See `stage2.log`, `readiness.log`, `mismatch.log`, `audit2.log` and
`proofReplay.log`. The first synthetic test expected the wrong order
in pair four. Correcting the expected order left the analysis unchanged.
The initial WM test lacked Cargo's target directory. Under cargo-slot
each release test host passed two protected custody tests and six
observer and WM tests. Both logs show the child connection reset in
the deliberately failed replacement case. The parent verified reap
and lease release. See `custody2.log`.

## Physical comparison results, December 16

Hold rollout. On crunch `attempt-vxsKAos3.log` reached the final
comparison after four shade proofs and twelve alternating pairs.
All 788 checkpoint hashes verified. Offline replay reproduced all
four shade tables, 24 timing rows and the final report. Both output
modes matched throughout the campaign. All four proofs matched 128
distinct shades on HDMI-A-2. Every timing arm had 2,001 consecutive
refreshes and 2,119 predecessor releases. No late samples, missed
joins or cleanup failures appeared. All 28 VT sessions closed.

Values are µs per frame for CPU and µs for latency. The paired 95%
interval is for candidate minus control. The last column uses the
registered comparison against 101% of control for CPU (must be ≤0)
and unscaled control for latency (must be ≤50).

| Measure | Control | Candidate | Change (95% interval) | Test upper bound |
| --- | ---: | ---: | ---: | ---: |
| Compositor | 282.083 | 282.972 | +0.889 (−6.026 to +7.803) | +5.031 |
| Producer | 46.517 | 47.106 | +0.589 (−2.194 to +3.372) | +2.922 |
| Combined | 328.601 | 330.078 | +1.477 (−6.250 to +9.204) | +5.970 |
| Fill to terminal p99 | 16,686.75 | 16,684.83 | −1.92 (−4.78 to +0.94) | +0.94 |
| Fill to refresh p99 | 17,202.75 | 17,199.50 | −3.25 (−8.82 to +2.32) | +2.32 |

All three CPU intervals cross the permitted margin. The data also
leave the sign of each difference unresolved. Control `b5` alone
exceeded 350 µs/frame at 353.19. Its process-clock bounds were
353.05 to 353.34. Candidate `d9` peaked at 347.36. Six pairs rose
and six fell. The original 324.80 reference remains qualified.

### Input and variability

The input guard was armed in every run. The Session journal recorded
motion at 28.92 s and a button at 30.94 s in the 33.33 s measured
window of `b5`. Motion also appeared at 26.22 s in `d6` and 2.59 s
in `d10`. The first motion in `d5` came at 44.27 s, after measurement.
These markers establish activity without identifying its source.

For diagnosis only, split each window into eight consecutive groups
of 250 intervals and interpolate the process clocks at the observed
refreshes. In `b5` compositor cost was 273 to 307 µs/frame in the
first seven groups and 451 in the last. One five-second window had
448 native wakes and 138 deadlines. Quiet windows typically had 300
and zero. This coincidence cannot explain all the variance. Pairs
nine and eleven had no recorded motion and combined deltas of +26.28
and +22.56 µs/frame. Do not drop pairs or infer a transport regression.

## Idle input repeat, December 16

The first physical trial violated the registered idle condition.
Use one new, independent campaign with the same binaries, workload,
four proofs, twelve pairs, order, confidence rule and bounds. No
selective replacements or pooling. The new launcher checks the
materialized journal after cleanup and checkpointing each arm. Since
motion and axis markers record first use, require idle input for the
whole launch. Exit 44 stops on input. The old Python wrapper raised
on comparison exit 43. The replacement propagates 43 directly.

The [same detached checkouts](#two-display-campaign-december-16)
remain required. All 501 pins and 28 read-only preflights passed.
The new manifest digest is
`cc946b61a7a4140227d74391e2efd92dcc64df129694d75eb5ec2f3379b58cc7`.
The operator launched this campaign in `~/.local/state/t331/t351-4una9fd_/`.

Review evidence is in `~/.local/state/t331/t351-review-sISqHMGl/`.
See `verify.log`, `profile.log`, `receipts.sha256`, `freshAudit.log`,
`readiness.log` and `exit.log`. Replaying the input check flagged
all four affected launches. Synthetic key, button, motion, scroll and
missing-evidence controls passed. The new comparison returned 43 on
the saved measurements and zero on a synthetic within-bounds case.

## Control shade stop, December 16

Attempt `attempt-I7wbjFJm.log` exited 44 after `qd`. Both control
shade tables matched across full and off. All 58 checkpoint entries
verified, the two proofs replayed exactly and both sessions restored
tty4. No candidate proof or CPU timing arm started.

The first pointer motion marker in `qd` came 31.49 s after the first
journal row, 12.36 s after the last shade proof tick. The guard covers
the entire launch. The journal does not identify the source of the
motion. Keep both partial results separate from the next run.

The replacement uses the same binaries, schedule, idle policy and
limits. Stops now report the phase, event type and elapsed time.
Replaying the new check over the 28 prior launches and the two new
proofs reproduced the same classifications. All 501 pins and 28
read-only preflights passed. The manifest digest is
`d047c927212d8a499d449cfa83bd4be0a81900be9af79e71d739902048d54854`.
See `~/.local/state/t331/t351-idle-3pRomGSN/` for `inspect.log`,
`validate.log`, `readiness.log` and `receipts.sha256`.

The operator completed the replacement in `~/.local/state/t331/t351-59fr7dd9/`.

## Idle physical results, December 16

Hold rollout. On crunch `attempt-FAKLIGnP.log` completed all 28
launches on one boot. No input markers tripped the guard. All four
proofs matched 128 distinct shades on HDMI-A-2. Both output modes
matched. Every timing arm used mapped revision 13 with history off,
had 2,001 consecutive refreshes and settled 2,119 predecessor
releases. All 28 PAM and tty4 cleanups passed. No active input
responsiveness claim follows from an idle test.

The table covers all twelve fresh pairs. CPU is in µs per frame and
latency in µs. The change and interval use candidate minus control.
The final column tests candidate minus 101% of control for CPU
(limit zero) and the unscaled latency difference (limit 50).

| Measure | Control | Candidate | Change (95% interval) | Test upper bound |
| --- | ---: | ---: | ---: | ---: |
| Compositor | 281.637 | 278.920 | −2.718 (−8.918 to +3.483) | +0.701 |
| Producer | 50.369 | 47.804 | −2.566 (−6.550 to +1.419) | +0.929 |
| Combined | 332.006 | 326.723 | −5.283 (−11.421 to +0.854) | −2.422 |
| Fill to terminal p99 | 16,686.25 | 16,686.33 | +0.08 (−1.48 to +1.65) | +1.65 |
| Fill to refresh p99 | 17,198.75 | 17,201.42 | +2.67 (−0.33 to +5.66) | +5.66 |

Combined CPU fell in nine pairs and peaked at 344.45 across both
arms. The combined result satisfies the compatibility margin. The
interval on actual savings still includes zero. Keep the historical
324.80 reference and the socket default. No samples from the
[first comparison](#physical-comparison-results-december-16) or the
interrupted campaign enter these results.

### Why the component tests remain unresolved

In pair eleven compositor CPU rose 18.33 while producer CPU fell
14.21. Their sum rose 4.12. The paired standard deviations on the
scaled tests were 9.81 and 6.29 µs/frame respectively. Even allowing
each process clock to take any value within its sampling bounds,
the two upper limits stay positive. The maximum possible shifts
are 0.355 and 0.081 µs/frame. Combined still passes.

Over six complete five-second windows per arm the recorded owner
counts show 1,800 native wakes and zero deadline wakes in every arm.
Both builds averaged 5,401.92 owner passes. There is no indication
of an extra periodic wake here. The recordings lack CPU placement
and frequency histories, so they cannot attribute variation to either.

As a diagnostic, group the launches into the six existing blocks
of control, candidate, candidate, control. Within each block compare
the two runs of the same build. The median absolute differences
were 6.84 compositor and 3.15 producer for the control, 7.25 and
2.52 for the candidate. Control runs were roughly 203 s apart and
candidate runs 68 s apart. These descriptive checks do not isolate
a cause or establish an acceptance result.

Next compare the exact control against itself at the same separation
as the qualification pairs. Check whether scheduled CPU tracks core
placement, frequency or other load using a separate diagnostic run.
Check the overhead of collection itself. Preserve fresh custody
checks. Do not extend the completed sample, drop pairs, widen the
margin or enable the default on the combined result alone.

The campaign is complete. Its launcher is single-use. On crunch see
`~/.local/state/t331/t351-pairs-8j8Yz9Zi/`. All 501 input pins and
788 checkpoint entries verified. `verify.log` records the independent
interval calculations and replay of the four proofs and 24 timing
rows. See `windows.log`, `sources.log`, `spread.log`, `control.log`
and `receipts.sha256` for the diagnostics and inventory.

## Control repeatability December 16

The [idle comparison](#idle-physical-results-december-16) left both
individual bounds open. With equal sample means at the reference
costs, a twelve-pair interval can clear the 1% test only if the
standard deviation of the scaled differences is at most 4.35 µs
for Session and 0.76 µs for the producer. These figures divide the
respective margins by 2.201 and multiply by the square root of twelve.
They illustrate the precision needed when the true effect is small.
The [qualification rule](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
still applies to the actual candidate and control.

Run six blocks of four consecutive launches with the qualified
Session and producer throughout. Each block contains one adjacent
pair with the ordinary checks alone (`b`) and one with extra sampling
(`d`). Alternate which pair comes first, starting with `b`. This
matches the usual launch separation within each pair. Keep the
same two displays, revision 13, serial feedback, history off, 120
warmup frames and 2,000 measured intervals. Keep input, refresh,
release, identity, plane and cleanup checks. Stop on a failed arm.
No SDK candidate, observer traffic or shade proofs enter this run.

For each process and their sum report the six second-minus-first
differences per sampling mode, their standard deviation and median
absolute difference. Compare sampled and ordinary pair means within
each block. Report the mean of the six changes with a two-sided 95%
Student interval (five degrees of freedom). Inspect the 350 µs
ceiling separately. Check each receipt against its checkpoint.

The existing plane reader samples the two bound process leaders
roughly every 421 ms. On sampled launches it records their last CPU,
that CPU's reported frequency, migrations and involuntary switches,
along with system busy ticks, CPU pressure and the reader's own probe
cost. Require at least 35 samples inside the measured window and
gaps under two seconds, including the ends. Check within-pair CPU
changes against placement, frequency and load. The frequency readings
are snapshots, system load includes the test, and worker threads can
run elsewhere. Keep scheduler statistics, affinity and power policy
unchanged. Treat any associations as exploratory.

The single-use run on crunch in `~/.local/state/t331/t351-aa-g5w6in3y/`
is complete. The unprivileged
preflight verified 24 plans and 437 pins without starting a session.
See `~/.local/state/t331/t351-aa-prep-b4P7akaO/` for the checksums,
probe smoke test and replay. All twelve archived control costs
reproduced. Coverage tests used archived plane times with synthetic
counters. Input checks classified all 28 launches from the earlier
contaminated campaign.

## Control results December 16

All 24 launches used the qualified control. Replay verified 437
input pins, 672 checkpoint entries, one boot, idle input, consecutive
refreshes, predecessor releases and clean teardown. Each launch
measured 2,000 intervals. Means and pair gaps are in µs/frame.

| Process | Ordinary mean | Sampled mean | Ordinary median absolute gap | Sampled median absolute gap | Sampled minus ordinary, 95% interval |
|---|---:|---:|---:|---:|---:|
| Session | 278.387 | 285.655 | 9.798 | 7.215 | +7.268 [−2.280, 16.816] |
| Producer | 47.572 | 50.266 | 4.347 | 3.746 | +2.694 [−1.805, 7.194] |
| Combined | 325.959 | 335.921 | 12.797 | 11.114 | +9.962 [0.695, 19.230] |

The combined change was positive in all six blocks. It averaged
4.46 with the ordinary pair first and 15.46 with that pair last.
The reader itself spent 10.397 µs/frame inside probes. Its CPU is
outside both process clocks. Subtracting it would understate the
workload cost. Only sampled arm `d4` exceeded 350. Its combined
CPU was 354.03 (297.43 plus 56.60), with a lower sampling bound
of 353.90. Keep that arm and omit the extra probes from future timing.

For ordinary pairs the median launch separation was 67.82 s.
The standard deviations of second minus first were 6.89, 7.80
and 6.66 µs/frame in table order. The second launch used 11.25
less combined CPU on average. Five of six combined gaps were
negative. Keep launch order visible. Process clock bracket half
widths were at most 0.164 combined. All 24 traces recorded 1,800
native wakes and zero deadline wakes over six complete five-second
windows each.

In all 940 measured snapshots the leaders shared an L3 cache.
They occupied sibling threads of one core in 34 snapshots. Across
six sampled pairs the correlation of combined CPU changes with
Session clock readings was −0.79 and with producer readings −0.67.
System busy time ranged from 0.308% to 0.353%. Arm `d4` had the
lowest producer clock reading on average and the most involuntary
Session leader switches. These few snapshots per second cannot
identify a cause. The ordinary launches have no placement history.

See `~/.local/state/t331/t351-aa-review-NUeFF1tD/` on crunch.
`verify.log` records each pair and the independent block intervals.
`variance.log`, `windows.log` and `sources.log` cover the associations,
250-frame windows and owner counts. `receipts.sha256` identifies
the inputs to replay. Keep these observations out of qualification.

## Placement diagnostic December 16

Test whether restricting placement makes consecutive costs more
repeatable. Use six fresh pairs of the same qualified binaries
without the extra probes. Keep the ordinary timing and custody
checks. Limit the test runner and its Session descendants to logical
CPUs 8–14, with the synthetic producer launched on CPU 15. These
are distinct physical cores sharing the L3 cache where both leaders
were seen in 920 of 940 snapshots. No cores are reserved. Leave
the host power policy and existing processes alone. Check the
topology at preflight and both leader masks during identity checks.
This changes the runner's placement too, so any improvement would
apply to the whole arrangement.

Compare the median absolute gap, signed mean, standard deviation
and root mean square gap with the six ordinary pairs above. Their
root mean square gaps were 10.63, 7.61 and 12.79 µs/frame. Include
the signed mean because a consistent order effect can leave the
standard deviation small. Use the [precision figures](#control-repeatability-december-16)
for planning only. Flag every arm above 350. The runs are separated
in time. They cannot establish a causal gain or qualify an ordinary
desktop. Retain the [registered comparison](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
with fresh pairs, original limits and separate shade proofs.

The single-use campaign in `~/.local/state/t331/t351-p-y29bdpmk/`
on crunch is complete. Preflight verified 12 plans
and 270 pins. The tests checked child process masks and rejected
wrong masks and stale process identities. Replay reproduced all
twelve ordinary costs. See `~/.local/state/t331/t351-placement-prep-1izFWnIw/`.

## Placement results December 16

Keep ordinary scheduling. The six fixed-placement pairs narrowed
the producer gaps, but the producer still exceeded the precision
reference and Session varied more. The two control campaigns ran at
different times. Their means cannot isolate the effect of placement.

| Process | Mean µs/frame | Median absolute gap | Mean signed gap | Gap SD | RMS gap | Ordinary RMS gap |
|---|---:|---:|---:|---:|---:|---:|
| Session | 282.338 | 12.719 | −0.582 | 13.664 | 12.487 | 10.631 |
| Producer | 53.890 | 1.246 | +0.726 | 2.851 | 2.702 | 7.611 |
| Combined | 336.227 | 9.130 | +0.145 | 12.499 | 11.411 | 12.789 |

All twelve runs used control Session `36177039` and producer
`8c67dd27` on one boot. Replay verified 270 input pins, 336
checkpoint entries, both leader masks, idle input, both displays,
2,001 consecutive refreshes and 2,119 predecessor releases per arm.
All processes exited cleanly. The six complete five-second windows
in every arm recorded 1,800 native wakes and zero deadline wakes.

Only `b2` crossed 350. Session used 298.32 and the producer used
53.21 µs/frame. Even the lower bound on their sum was 351.41.
Six of its eight 250-frame windows exceeded 350. In the first pair
Session rose 11.62 while the producer fell 1.20. Keep the whole pair.

For diagnosis only, interpolate between adjacent process clock
readings at refresh boundaries. Every full-window estimate stayed
inside its original bracket. Combining 1,000-frame windows into
2,000 reduced the producer RMS gap from 2.73 to 2.70 and the Session
gap from 14.49 to 12.48. In the fifth pair the producer cost
increased by 5.8 in one half and 6.2 in the other. Longer windows
alone offer no demonstrated route to the required precision.
Use whole launches as observations and retain the original brackets
for qualification.

## Clock reader checks December 16

The ordinary 5 ms process clock reader is separate from the extra
probes in the [control comparison](#control-results-december-16).
Its own CPU averaged about 267 µs per 60 Hz interval in both control
sets. Neither process total includes this cost. Check for interference
before changing the reader.

Across the two control sets and the idle trial, group 1,998 interior
terminals per launch into consecutive triples. Rank each triple by
distance from the nearest clock read. At first Session appeared to
cost 6–8 µs more near a read. That estimate typically covered four
5 ms periods near a read and three farther away. Comparing three
periods in both groups, the mean differences ranged from −1.8 to
+0.3 µs across the three sets and two window positions. The apparent
penalty depended on the window boundaries. These partial windows
serve only to check the hypothesis.

Deferring JSON output in a disposable reader reduced its own CPU
inside six short paired sampling windows by 66.54 µs per 60 Hz
interval. A second device-free test exercised all six orders of
no reader, ordinary reader and deferred output. Two processes passed
tokens through pipes and computed checksums at 60 Hz. Each launch
measured 150 iterations after 30 warmup iterations. The deferred
reader used 49.38 µs less during measurement. Including startup
and drain, the change was −26.44 [−64.19, +11.31] per nominal interval.
The workload pair changed by +15.34 [−28.12, +58.79] relative to
the ordinary reader. These exploratory paired 95% intervals give
no clear workload saving. Retain the original reader and its
incremental receipts. This test exercised neither display.

## Panel stream instructions December 16

The producer's application sources and Rust shell client are unchanged
between the measured pins. The underlying Rust stream gained per-visit
credit checks for the independent observer. Panel streams use
`RingStream::new` with no credit limit. Check whether the cost of
testing that option remains on the panel path.

Link the same disposable Rust fixture separately against the release
ring libraries for `dc7c3b5` and vendored `7de7dd0`. Rustc 1.96.1
matched the libraries after the ambient nightly refused the control.
For each transfer start service on both endpoints, write once, read
and verify the payload, then require an empty read to return
`WouldBlock`. Use waiting-peer notifications without a sleeping peer.
Subtract Cachegrind counts for 1,000 iterations from 5,000 and
divide by 4,000 to exclude setup.

| Payload bytes | Control instructions | Candidate instructions | Added conditional branches |
|---:|---:|---:|---:|
| 48 | 648 | 663 | 6 |
| 122 | 1,180 | 1,195 | 6 |
| 4,096 | 27,007 | 27,022 | 6 |

At 122 bytes the two service starts account for four extra instructions,
the write for five and the two reads for six. This is a reproducible
change in a small fixture. It cannot explain differences between
identical launches. It gives neither a per-frame count nor elapsed
CPU cost.

Three device-hidden runs of the candidate revision 13 owner test
each passed four frames and four deferred preparation checks. Between
consecutive fills the producer made 10–12 service starts, 13–15
reads and three writes in each of nine observed intervals. Callgrind
stopped during Rustix clock initialization. GDB counted function
entries instead. Earlier attempts stopped at a thread switch or
included the owner's expected-pixel fills. Only the producer calls
the stream between fills. The debug test has no physical pacing
and breakpoints can change polling. Do not multiply these counts
by the fixture delta to claim a release cost.

## Panel stream cost December 16

Use the more frequent of the two observed call mixes for a narrow
release comparison. Each synthetic cycle has twelve service starts,
three writes, three successful reads and twelve empty reads on the
panel stream. The opposite endpoint drains each 48-byte message
and replies with 122 bytes. These are illustrative lengths. Verify
every transfer and every empty result. Both endpoints run in one
process without a sleeping peer.

Twelve alternating pairs of 250,000 cycles each averaged 0.393
µs per cycle for the control and 0.380 for the candidate. The
paired difference was −0.013 µs with a two-sided 95% interval
of [−0.034, +0.008]. The extra instructions alone do not justify
specializing the stream or replacing the SDK pins. This comparison
includes both endpoints and process startup. It excludes 9P dispatch,
cross-process wakeups, frame preparation and display timing.
It cannot establish a physical CPU bound.

This test used the Git build of the control SDK. See the
[cross-process check](#cross-process-panel-check-december-16)
for the distinction between the two builds of the control revision.

On crunch see `~/.local/state/t331/t351-p-review-NMQuhK5V/`.
`verify.log`, `sources.log` and `receipts.sha256` cover the physical
replay. `precision.log` and `phase.log` compare the windows.
`reader.log` and `interference.log` cover the two reader experiments.
`matched.log`, `attribute.log` and `crosscheck.log` record the release
library hashes, instruction counts and independent arithmetic.
See `calls.log` for the owner counts, `owner.log` for the failed
Callgrind attempt and `mix.log` for the paired release comparison.

## Cross-process panel check December 16

Keep two builds of Rust `dc7c3b5` distinct. The Git-pinned producer
`7142c909` links ring library `216f725f0e2c2e35`. The hardware
control `8c67dd27` links `1fbf2e48e4b4521c` from its original local
build. Matching the SDK revision selected the Git build on the first
attempt. The saved Cargo dependency fingerprints exposed this
difference. The historical hardware control itself was correct.
Retain the first attempt separately in `~/.local/state/t331/t351-wake-QmBWJ1Ne/`
on crunch. Do not pool it with the hardware-library repeat.

The repeat uses a disposable fixture outside Sophia. It links the
release libraries selected by the two Session binaries and the
two hardware producers. Check each direct library against its
binary's dependency fingerprints. The driver is rebuilt for the
experiment. It supplies test authentication verdicts and display
completion. It cannot establish launch security, GPU timing or
physical acceptance.

Run the owner and producer in separate processes with devices and
network hidden. Use the reference producer's revision 13 frame
loop, two mapped slots, serial feedback and deferred receipts.
The owner waits on the component descriptors, checks every pixel
of each 1920×24 frame and keeps the displayed bundle until its
successor. Check the connection revision, ring selection, offers,
slot selection, resource generations, terminal order, prior resource
releases, journal drain and cleanup. Process clocks bracket steady
frames. Host CPU includes the fixture's pixel checks. Paced producer
CPU includes the call to sleep on each deadline. A supplied
completion need not wait for a refresh.

Compare SDKs with a fixed control owner in twelve alternating pairs
per condition. Use 120 warmup frames and 2,000 measured frames
without pacing, or 30 and 180 with producer deadlines at 60 Hz.
In a separate comparison, run both SDKs against both owners in
eight blocks per condition, using four balanced orders twice.
Keep the same unpaced counts and use 30 plus 90 frames at 60 Hz.
Use two-sided 95% Student intervals over pairs or blocks. Keep
instrumented runs separate.

All 64 crossed runs passed the receipt checks. The owner woke
about three times per measured frame, twice for the wire alone and
once for the image channel alone. The table gives changes in combined
CPU, in µs/frame. The full change compares the two builds used
together. Each component effect averages over both builds of the
other component.

| Pacing | Both changed | SDK effect | Session effect |
| --- | --- | --- | --- |
| None | +4.83 [−3.49, +13.15] | +3.22 [−2.25, +8.69] | +1.61 [−7.59, +10.81] |
| 60 Hz | −4.81 [−21.98, +12.36] | −7.07 [−23.19, +9.06] | +2.26 [−8.07, +12.58] |

The narrower [stream test](#panel-stream-cost-december-16) with
the hardware control library again counted 15 extra instructions
and six branches per transfer. The synthetic cycle took 0.380
versus 0.420 µs, a change of +0.040 [+0.009, +0.071]. Keep both
measurements. Neither estimates a physical frame cost. Moving the
producer's first wait ahead of the explicit poll also gave no
clear saving on the imported SDK. The producer difference was
−0.63 [−2.85, +1.59] unpaced and +0.53 [−13.51, +14.58] at 60 Hz.
Keep the reference caller.

Both fixed-owner series failed. The imported producer stalled at
frame 1,650 of 2,120 in the third unpaced pair. An independent
series stalled with the historical producer at frame 1,407 in
the ninth pair. Neither series supplies a twelve-pair estimate.
The owner timed out after two seconds. In a separate control
stress run, the owner had supplied completion for frame 7,028,
rearming found no ready descriptors and the producer exhausted
its five-second settlement wait. Extra owner turns did not
reliably resolve the stall. Exclude teardown waits during the
10,000-frame journal dump from this diagnosis.

Three instrumented runs of the imported client stalled with
148 bytes buffered, no read outstanding and no immediate work
reported. A separate guard caught four newly retained heads
just before sleep in 480,000 frames. In manual mode the internal
poll in `wait_for_io` can deliver a head without advancing the
handled sequence or populating the normal inbox. Only the caller
can consume that head. Sleeping here can leave both processes
waiting. This also reproduces with a scripted socket peer.

Rust SDK `9a4a8e7` returns if that poll produces a new manual
head. An already held head still permits waiting for snapshot
data. Consumption and acknowledgement stay separate. The regression
test slept the full two seconds on `7de7dd0` and passed in debug
and release with the fix. C `6083023` leaves sleeping to the
caller. Its retained-event and acknowledgement tests passed.

The signed candidate passed 1,041 Rust workspace tests, formatting
and shell-client Clippy. The release provision peer was byte-identical
to the original (`7b98b98f85e3`). The C suite passed. Rebuilding
only the Rust shell library for the disposable producer preserved
both owner executable hashes. Each owner completed 24 unpaced
runs of 10,000 frames and two paced runs of 210 frames. All
480,840 frames passed the pixel and receipt checks. This stress
run kept receipt digests after validation. It did not measure
physical CPU cost or explain the earlier confidence intervals.

Check the candidate's producer budget with fresh guest traces.
Repeat the owner and authenticated observer checks and verify
the SDK exports before adoption. Keep physical qualification separate.
Require a reproducible workload change or better measurement
precision before spending another physical run. Retain the
historical control and all registered margins.

On crunch see `~/.local/state/t331/t351-wake-pinned-njWAmXOT/`.
`audit.log` checks the inputs and the 41 completed launches in
the two interrupted series. See `balanced.log` for the crossed
comparison, `streamcheck.log` for the isolated repeat, `stall.log`,
`recover.log`, `inspect_wait.log` and `head.log` for the diagnosis,
and `red.log`, `sdkcheck.log`, `rsfull.log`, `ccheck.log`,
`observercheck.log` and `replay.log` for the candidate. The earlier
directory holds `first.log` for the caller comparison. Both
directories have verified SHA-256 manifests.

## Journal candidate checks December 16

Test Rust `9a4a8e7` with unchanged C `6083023` in a detached
Sophia checkout at `41977b5ec`. The temporary import produced
tree `6aec57243f1e2cd6bb33903ee2a9e05353a48963`. Both SDK
source trees matched the signed upstream commits. All ten import
checks and the layout check passed. The main checkout still uses
Rust `7de7dd0`.

All 36 transport cases per SDK restored the descriptor and mapping
counts. With the protected launcher and the two original release
hosts, the Rust candidate and the C peer both selected the ring
with the feature and the socket without it. The independent
observer controls passed on both builds. The external panel owner
at `07b5fc3` passed five pairs with the feature disabled and enabled,
covering revision 10 and 13 pixels, drain and journal boundaries.

Use four fresh boots to check producer work. The first repeats
the historical physical control binaries. The second uses the
fixed producer with the reference guest Session. The last two
hold the trained Session constant and change only the producer.
Use 120 warmup frames and 2,000 measured intervals. The virtual
display and kernel tracing make these boots unsuitable for the
physical CPU comparison. Some overlapped compilation.

| Boot | Session SHA-256 prefix | Producer SHA-256 prefix | One-byte hints |
| --- | --- | --- | ---: |
| Historical pair | `36177039` | `8c67dd27` | 3,997 |
| Reference guest with fix | `76fc2a58` | `ff5de9e9` | 3,949 |
| Trained with imported SDK | `50b63667` | `6708dee0` | 3,858 |
| Trained with fix | `50b63667` | `ff5de9e9` | 3,946 |

Every boot used mapped revision 13, joined all 2,120 offers to
deferred preparation receipts and presentations, and released
2,119 predecessors. No intervals were missed. Each measured
window had 6,000 empty reads and zero writes. The budget allows
at most 8,000 empty reads, requires at least 2,000 one-byte hints
and forbids timed writes. The negative control failed as expected
with 20,000 empty reads and 2,000 writes. Hint counts depend on
the wake order. These four runs cannot resolve a CPU difference.

Both independent SDK startup peers passed metadata and content
negotiation against the export. The shell client passed 17 live
and file-wire tests and the independent Go oracle passed both
tests. The all-feature 9P and runtime suites passed 1,205 tests
with 46 ignored. The first Clippy command selected three packages
and left the backend's sustained-panel feature off. That exposed
an existing literal unwrap in `drm/native_scanout/prepare.rs`.
Strict all-target Clippy passed with all features on the backend,
Session, 9P and runtime. The backend source was unchanged.

On crunch see `~/.local/state/sophia/development-evidence/t351-journal-qLlZmBfG/`.
`pin.log` and `trees.txt` identify the temporary import. See
`protected.log`, `owner.log`, `transport.log` and `exports.log`
for the functional checks. The oracle script lacked execute
permission. `verify.log` records its run through the shell and
the four-package Clippy run. See `guestBaseline.log`,
`guestSeries.log`, `budget.log`, `negative.log` and `audit.log`
for the boots, trace windows and input checks. The six physical
inputs and four observer binaries retained their original hashes.
No physical arm or observer timing pair was added.

## Precision replay December 16

Rechecked 60 launches against their checkpoints. Keep the ordinary
and sampled controls, restricted placement and idle comparison
separate. All 127,200 frames matched offer, acceptance, terminal
and slot release records. All 127,140 predecessor releases matched
the preceding resource and generation. Both over-budget controls remain
in the analysis. The input-contaminated trial stays outside it.

### Limits on the existing comparison

Each process clock reading bounds the CPU at a refresh. Give every
arm its entire recorded range. For each pair the uncertainty radius
is the candidate radius plus 1.01 times the control radius. The upper
endpoint of the paired Student interval is convex in the twelve
differences. Its tangent at the recorded midpoints gives a lower
bound throughout that box. Evaluating all 4,096 corners gives the
maximum. These are bounds on the upper endpoint in µs/frame.

| Process | Recorded | Lower bound | Maximum | Required |
| --- | ---: | ---: | ---: | ---: |
| Session | +0.701 | +0.479 | +0.924 | ≤ 0 |
| Producer | +0.929 | +0.878 | +0.979 | ≤ 0 |
| Combined | −2.422 | −2.690 | −2.153 | ≤ 0 |

Better clock interpolation cannot change any of those decisions.
The actual pair standard deviations were 9.81 for Session and
6.29 for the producer. Holding the observed means fixed would
require at most 8.71 and 4.83 respectively. At equal means the
[planning limits](#control-repeatability-december-16) are tighter.

Use the last 90 warmup intervals to predict second-minus-first
CPU. Fit a slope through zero on the six ordinary control pairs.
For the idle comparison remove the balanced role contrast from
each diagnostic error series before computing its root mean square.
The Session gap fell from 9.34 to 8.68 µs/frame while the producer
gap rose from 6.00 to 9.65. Subtracting the mean launch-order
effect from the controls gave 14.54 and 6.17. Keep the raw costs.

The producer's fill time, time from terminal receipt to the next
fill, and time from acceptance receipt to terminal receipt together
tracked much of its CPU variation. Fitting a multiplier on that
last span using ordinary controls gave 4.62. Applying this model
to the idle comparison left a root mean square gap of 0.48. It
would also subtract a real 1 µs fill regression in full and turn
a 1 µs regression in the last span into an apparent 3.62 µs
saving. These timestamps include work the SDK can change. Never
use them to correct a qualification result.

### Short windows for profiling

Use each unchanged launch as its own control. Compare two halves
of 1,000 intervals with alternating short blocks. Of eight block
lengths examined on the 60 launches, take ten frames forward for
a separate check. Repeat A, B, B, A fifty times, reversing the
labels on alternate launches within each binary. Keep all 2,000
intervals. Leave the outer edges unchanged. Put each internal
switch 8,333 µs after its refresh, between bursts of frame work.
Bracket every cut with complete readings on either side. A switch
affects both labels in opposite directions, so count its uncertainty
twice. Adjacent blocks of the same label need no cut.

Check this choice on four earlier campaigns with twelve Sophia
launches apiece. Each cell gives the root mean square of the
within-launch difference in µs/frame, using clock midpoints.

| Earlier campaign | Session halves | Session short blocks | Producer halves | Producer short blocks |
| --- | ---: | ---: | ---: | ---: |
| `cursor-time-e34bxozh` | 11.61 | 1.88 | 8.73 | 0.49 |
| `pg-hw-usok_4p8` | 10.00 | 2.24 | 5.51 | 0.23 |
| `flight-hw-vcslbpr6` | 10.66 | 2.26 | 7.67 | 0.75 |
| `split-hw-ws5ezoex` | 18.25 | 1.82 | 11.04 | 0.57 |

With the most adverse clock endpoint in each launch, the short
block values were at most 3.22 and 0.80. Cutting at refresh instead
gave maxima of 35.61 and 6.36. The flight recorder dated its first
completion from frame one. Count back 2,000 intervals from the
last completion and verify every cut against terminal counts.
An independent replay checked all 108 launches and recovered
synthetic increments of 2.765 Session and 0.483 producer µs/frame
on B from the cumulative clock readings to within 0.001 µs/frame.

Recovering an increment does not guarantee a conclusive interval.
Even with identical work the nominal interval excluded zero for
the producer in the second campaign and Session in the fourth.
Across all 400 balanced assignments of the initial label within
each campaign, the 0.483 µs producer increment gave a positive
lower endpoint in 188 to 400 assignments, depending on the campaign.
These assignments reuse the same launches. They are a sensitivity
check, not independent trials.

Use this method to screen a reversible dispatch change only if
its effect can be confined to the intended frames. First run
identical paths, record the start order in advance, and check for
work that crosses a switch. It cannot compare two separate Session
or SDK binaries. Retain the twelve fresh pairs and all original
physical gates. No new launch or change to scheduling, logging,
power, the reader or either pin followed from this replay.

On crunch see `~/.local/state/t331/t351-precision-zhut7nSh/`.
`design.txt`, `rows.json`, `metrics.log` and `dispatch.log` cover
the original checks. See `timing.txt` and `table.json` for the
window search, `holdout.txt` and `historical.log` for the separate
check, and `validate.log` and `balance.log` for signal recovery
and label sensitivity. See `check.log` for the identity counts
and an independent bound on clock uncertainty.
The first segment reader encountered a
sample outside the process lifetime. The corrected reader uses
only samples bracketing the measured interval. The first historical
reader stopped at the flight recorder's different start marker.

## Buffered dispatch December 16

Start with the [journal wait fix](#journal-candidate-checks-december-16)
at Rust `9a4a8e7`. Rebuild only the shell client and reference
producer for each trial. Keep the remaining release dependencies
fixed. Run the [cross-process fixture](#cross-process-panel-check-december-16)
with the integrated Session libraries. For the 60 Hz runs the
owner supplies completion on a fixed schedule. The producer has
no pacing sleep. Check every pixel, presentation, slot identity,
predecessor release and teardown. This fixture supplies test
authentication and completion. It cannot measure scanout.

Count work separately from timing. In 120 measured frames at
60 Hz the ordinary path made 1,080 dispatches, 2,280 drive rounds
and 1,440 transport polls. Processing a second buffered record in
the same round (`95ec01c`) saved 120 rounds and zero polls.
Using only the wait call still took 1,434 polls. Replaying the
explicit SDK experiment `79d521c` with caller change `978ccb9`
saved 120 polls and 360 rounds. This path can return before
observing a disconnect only when a complete successor becomes
visible to the caller and no acknowledgment needs sending. It
falls back to ordinary service for an internal release alone.
The temporary SDK passed 264 shell-client tests, including partial
input, closure, acknowledgment order and the journal wait regression.

Use the [ten-frame windows](#precision-replay-december-16) to
compare the ordinary path with the explicit shortcut. Run identical
paths first. Reverse the initial label in alternate launches. Use
12 launches of 2,000 frames after 120 warmup frames unpaced and six
of 240 after 40 warmup frames at 60 Hz for each comparison. Read
each process clock at the frame boundaries. In four separate
instrumented launches all 4,480 measured frames processed four
records and applied three consumed heads. The acknowledgment cursor
trailed the handled cursor by three in both arms at every boundary.
Only the candidate took the shortcut, exactly once per frame.

Then compare separate binaries in twelve alternating pairs per
condition, with the same unpaced lengths and 180 frames after 30
warmup frames at 60 Hz. The table gives candidate minus ordinary
CPU in µs/frame with two-sided 95% Student intervals across launches
or pairs. Each launch contributes one difference to the window test.

| Comparison | Producer | Owner | Combined |
| --- | ---: | ---: | ---: |
| Identical paths, unpaced | −0.06 [−0.21, +0.09] | −0.02 [−0.25, +0.22] | −0.07 [−0.42, +0.27] |
| Shortcut, unpaced | −0.55 [−0.66, −0.43] | −0.04 [−0.28, +0.20] | −0.59 [−0.82, −0.36] |
| Identical paths, 60 Hz | −0.82 [−2.78, +1.13] | +0.14 [−4.75, +5.02] | −0.69 [−7.25, +5.88] |
| Shortcut, 60 Hz | −0.05 [−1.21, +1.11] | −1.75 [−7.57, +4.08] | −1.79 [−8.63, +5.04] |
| Separate binaries, unpaced | −2.23 [−6.17, +1.71] | −2.55 [−9.05, +3.95] | −4.78 [−15.20, +5.63] |
| Separate binaries, 60 Hz | −0.42 [−4.76, +3.93] | +3.85 [−7.70, +15.40] | +3.43 [−12.03, +18.89] |

Check the work counts against the trained Session `50b63667`
in a virtual display guest. Use the full reference producer
at `07b5fc3` with counters between settlements 120 and 2,120.
The ordinary producer `640fa5fc` and trial `6be7397f` each made
14,000 dispatches and 4,000 waits. The shortcut reduced drive
rounds from 32,000 to 22,000 and transport polls from 18,000
to 16,000. The peer-filtered kernel traces showed 6,000 and
4,000 empty reads respectively, 4,000 one-byte hints each and
zero timed writes. Both passed the producer work budget.
The negative control failed with 20,000 empty reads and 2,000
writes. Each boot completed 2,120 presentations and 2,119
predecessor releases with no missed interval. These instrumented
boots establish work counts only.

### Looking past an internal image record

The guest had two visits per frame with a complete successor,
twice as many as the fixture. A third boot (`06f41848`) classified all 4,000
visits. Half exposed a caller event. The other 2,000 processed an
internal `D4E1` image record with another whole record behind it.
Test one more bounded step only in that case. Require no pending
object fetch. Keep the ordinary path if no caller event becomes
visible or an acknowledgment needs sending. Leave ordinary polls,
budgeted dispatch and waits alone.

This variant (`b57fac32`) made 14,000 transport polls in 18,000
rounds. Dispatches and waits stayed at 14,000 and 4,000. Empty reads
fell to 2,000, one per frame. All 4,000 one-byte hints arrived, with
no timed writes. Both additional boots passed the budget and all
presentation and release checks. The extended variant passed 264
shell-client tests and 160,420 frames on the two fixture owners.
The fixture exercises fallback and stress. Its different grouping
of records makes it unsuitable for timing the extra step.

In separate guest boots remove all dispatch counters. Use the
producer process clock before each ten-frame block and after the
last frame. Store the readings until the end. Time 2,000 frames
after 120 warmups, with 1,000 frames per label. Alternate ABBA
and BAAB across boots. First run ordinary service on both labels.
The two differences were +0.544 and −0.625 µs/frame. Every measured
frame made three empty reads between fill start and observation of
the predecessor release.

Then switch between the ordinary and extended paths. Producer CPU
fell in all six boots. The mean difference was −2.652 µs/frame
with a two-sided 95% Student interval of [−3.838, −1.467] over
the six differences. ABBA and BAAB averaged −2.721 and −2.583.
All eight boots passed the work budget, cadence and release checks.

One empty read depends on the previous path. In each mixed boot,
950 ordinary frames following ordinary service made three empty
reads apiece. The 950 trial frames following trial service made
one apiece. Each of the
50 transitions in each direction made two. Keep every transition
in the estimate. This measures the switching schedule. It cannot
establish a saving with the shortcut always enabled.

For that comparison use six more pairs of guest boots, alternating
which path runs first. Remove the counters and clock hooks. Keep
the trained Session fixed. Use the guest sampler over the same
2,000 intervals after 120 warmups. Report two-sided 95% Student
intervals across pairs. Keep the virtual display, tracing and
20 ms sampler separate from the physical comparison.

| Guest µs/frame | Ordinary `a7b58956` | Extended `89924957` | Difference and 95% interval |
| --- | ---: | ---: | ---: |
| Producer | 54.25 | 51.73 | −2.52 [−5.23, +0.20] |
| Session | 260.58 | 265.59 | +5.01 [−4.81, +14.82] |
| Combined | 314.83 | 317.32 | +2.49 [−7.55, +12.53] |

All twelve boots passed the producer work budget and completed
2,120 presentations and 2,119 predecessor releases apiece without
a missed refresh. Each ordinary boot recorded 6,000 empty reads
and each trial 2,000. The traces contained 3,998 to 4,000 one-byte
hints and no writes in the measured interval. Terminal p99 rose
5.17 µs [−0.44, +10.78]. Keep all six pairs, including the last,
where Session used 22.33 µs/frame more with the trial producer.

The lower read count held across boots. Neither producer nor
combined CPU showed a conclusive saving in separate launches.
Keep the current caller and both imported SDKs. The trial was
Rust only. Its proposed public method has no tested C equivalent.
No physical launch followed.

On crunch see `~/.local/state/t331/t351-dispatch-X7s5xVuR/`.
`counts.log`, `wc2.log`, `test.log`, `w2.log`, `pairs.log`,
`boundary.log` and `audit.log` cover the fixture. Two script
generation errors stopped before measurement. The first audit
used the timing length for the shorter counter run. The corrected
audit checked the same receipts with their recorded lengths.
See `local.patch`, `caller.patch`, `third.patch`, `thirdtest.log`
and `stress.log` for the experiments. `budget.log`, `extra.log`,
`crosscheck.log` and `wholeaudit.log` cover the guest checks.
`SHA256SUMS` covers 842 files. The six physical and four observer
binary hashes still match the original manifests.

## Session without an observer December 16

Hold the producer and SDKs fixed. Build from Sophia `789ce867b`
in a detached checkout with and without `experimental-observer-transport`.
Cargo reported a feature difference in Session and Runtime only.
Both builds include the panel control ring, native Session and frame
readback. Use ordinary release optimization for this diagnostic.
Keep the trained physical executables out of the build.

Separate a quiet grant from the absence of a grant. Session creates
a [shared admission pool](../../../crates/sophia-session/src/launch_authentication/files.rs)
at startup with the feature. The [issuer](../../../crates/sophia-session/src/namespace_launch/issuer.rs)
starts the [role workers](../../../crates/sophia-session/src/namespace_launch/dispatch.rs)
when it issues a grant. The 20 ms check for revocation already
applies to both builds. In the [import comparison](#pinned-observer-results-december-16)
all 40 empty phases had two role workers, 26 voluntary worker
switches in 250 ms and no mapped ring. Enabling the feature added
one descriptor. The four separate syscall traces each recorded
26 worker polls. The paired difference in worker CPU per empty
phase was +8.91 µs [−11.63, +29.45] for Rust and −6.70
[−29.70, +16.31] for C.

With no grant in the [panel fixture](#buffered-dispatch-december-16),
both builds bound the shell and image sockets only. The owner and
validation worker slept together throughout a 60 ms producer pause.
The first 750 ms pause expired the frame credit. The next attempt
put the pause inside only one clock window and failed the duration
check. Move the pause inside both windows. Keep the timeout and
all receipt checks. Exclude these traced runs from timing.

Use the same Rust `9a4a8e7` producer in twelve untraced pairs per
condition. Alternate launch order. Use 120 warmups and 2,000 frames
unpaced, or 30 and 180 with owner completion at 60 Hz. The table
gives enabled minus disabled CPU in µs/frame and two-sided 95%
Student intervals over whole pairs.

| Fixture | Owner | Producer | Combined |
| --- | ---: | ---: | ---: |
| Unpaced | +1.91 [−2.76, +6.59] | +1.63 [−1.12, +4.39] | +3.55 [−3.87, +10.96] |
| 60 Hz | −5.62 [−18.60, +7.36] | −6.12 [−12.44, +0.20] | −11.75 [−30.50, +7.01] |

At 60 Hz the owner averaged 3.0079 wakes per frame disabled and
3.0065 enabled, a difference of −0.0014 [−0.0131, +0.0103].
There was no clear CPU difference. Neither condition establishes
equivalence at the physical margins.

### Extra panel wakeups

Boot the full Session in a virtual display guest, first disabled
(`6592ef8e`) then enabled (`85e0580b`), then in reverse order.
Use the same journal-fixed producer `ff5de9e9`. Trace syscall
returns for the main Session thread and producer. All twelve
worker snapshots had 25 threads, no recipe dispatcher, 18 sockets,
eight pidfds and one panel ring. A sync file varied between samples.
No new socket, thread or memfd appeared in the main thread's
2,000 measured intervals. Counts here cannot estimate CPU.

The panel usually made three empty image receives and 24 empty
polls per interval. Four receives coincided with 29 empty polls
in 186, 7, 15 and 13 intervals in boot order. In the last boot
three intervals had two receives and 19 empty polls, and two had
three receives and 26 empty polls. Every interval with a fourth
receive had a separate wake before the two-byte notification read.
The observed variation does not isolate an observer cost.
In the separate fixture traces, the image socket returned
`EAGAIN` once per owner wake. Its peer pidfd was checked once
per wake plus twice per frame. The guest return traces alone
cannot identify the descriptors. Preserve all custody checks.

In a disposable test of the [9P server](../../../crates/sophia-9p/src/unix.rs),
arm an empty mapped queue and let the peer publish after a quiet
poll. A new poll can choose the local eventfd. The server returned
the correct version reply but left the socket notification readable.
The next turn cleared the notification without another reply.
This reproduces a redundant wake without an observer or display.

The trial `5118aa5f` tried a nonblocking notification read even
when the local eventfd was ready. The new test failed on the
original server and passed with the trial. The ring-enabled 9P
suite reported 180 passes including the child peer. The external
C metadata test was skipped. In two guest boots 3,999 measured intervals
had three empty receives and 24 empty polls. One had two and 19.
The two-byte read followed the first empty receive in every
interval. No fourth visit appeared. All six full Session boots
passed the producer work budget and completed 2,120 presentations
and 2,119 predecessor releases each without a missed refresh.

Keep the trial out of production. For a request queued before the
server armed the socket, the trial added a receive returning
`EAGAIN`. The original made no receive. The armed case consumed
one byte in both. The full guest traces establish work counts,
not a CPU saving or a guarantee against a late notification.
Retain the registered physical comparison unchanged.

On crunch see `~/.local/state/t331/t351-session-DwVOz0lv/`.
`recheck.log`, `syscalls2.log` and `sessionpairs.log` cover the
builds, fixture and archived grant checks. The corrected readers
distinguish build and target profiles and include shortened wait
deadlines. See `guestcheck.log`, `reversed.log` and `pattern.log`
for the two boot orders. `late.log`, `bell.patch`, `trialTests.log`,
`checkedBell.log`, `caseTrials.log` and `original.log` cover the
reproduction, trial and original-server repeat. The temporary
worktree was removed. `SHA256SUMS` covers 317 files. All ten
physical and observer input hashes matched the original manifests.

## Armed notification trial December 17

The server can select the socket while the queue is empty, then
select the local eventfd after the peer publishes. In a detached
checkout of `aeefa4e34`, remember the socket selection per mapped
connection until the next ready service. Use the existing nonblocking
drain then. Leave the caller, validation and custody checks intact.
The regression test failed on the original server. With the patch,
the ordinary armed request and the late request each consumed one
byte. A request queued before arming made no receive. A hint that
arrives after the drain could still cause another wake.

The default and ring-enabled 9P tests passed. The latter reported
180 passes including the child. The separate external C metadata test
passed too. Formatting and strict 9P Clippy passed after formatting
the new assertion. Independent observer tests covered revocation and
isolation. Both pinned SDK peers selected the ring with the patched
experimental host and the socket on fresh connections to the rollback
host.

Build two ordinary release executables with experimental observer
support. All 248 Cargo artifact profiles and feature sets matched.
Keep the journal-fixed producer `ff5de9e9` and omit observer traffic.
In two instrumented virtual display boots the main thread read two
notification bytes after the first empty image check in every measured
interval. Of 4,000 intervals, 3,972 had three empty image checks and
24 empty polls. The other 28 had two and 19. None had four checks.
The [previous traces](#extra-panel-wakeups) had 221 such intervals
in 8,000 across both feature settings.

For timing remove the main thread trace and snapshots. Keep the usual
producer trace and guest CPU sampler. Use six fresh pairs, alternating
launch order, with 120 warmups and 2,000 measured intervals per boot.
The intervals below are two-sided 95% Student intervals over six
paired differences, in µs per frame for CPU and µs for latency.

| Guest metric | Original `85e0580b` | Trial `98ab69c3` | Trial minus original |
| --- | ---: | ---: | ---: |
| Session CPU | 378.58 | 377.26 | −1.32 [−8.11, +5.46] |
| Main thread CPU | 319.64 | 316.94 | −2.70 [−8.89, +3.49] |
| Producer CPU | 55.33 | 54.54 | −0.79 [−5.01, +3.44] |
| Combined CPU | 433.91 | 431.80 | −2.11 [−8.75, +4.54] |
| Terminal p99 | 16740.83 | 16724.83 | −16.00 [−58.12, +26.12] |
| Fill p99 | 16561.67 | 16560.67 | −1.00 [−3.48, +1.48] |

All 14 boots passed the producer work budget and joined 2,120
presentations and 2,119 predecessor releases apiece with no missed
refresh. The negative control failed as expected. Both guest latency
upper limits were below 50 µs. The trial needed negative upper limits
for owner and combined CPU to warrant further testing. Neither cleared
zero. Keep the patch in evidence. No physical arm was added.

In these 14 boots and the previous four instrumented controls, all
36,000 measured producer intervals had two one-byte sends separated
by one receive returning `EAGAIN`. The median gap between send returns
was 3–4 µs per boot. In all six boots tracing both sides, Session made
one two-byte receive per interval. Return values alone cannot identify
the descriptors, establish which requests were pending together or
justify suppressing a wake. Trace those operations before changing
either SDK. Check split arrivals, partial credit and rearming.

On crunch see `~/.local/state/t331/t351-armed-PA7nrOOV/`. The original
physical control binary was missing. Recreate its checkout at
`~/dev/sophia-cursor-turn` from signed `1c0dd2060` and rebuild with
the archived profile and wrapper. The result matched `36177039`
byte for byte by SHA-256. Keep this checkout for qualification.
`restore.log` and `audit.log` verify all ten physical and observer
inputs. See `armed.patch`, `red.log`, `green.log`, `traced.log` and
`sdkcheck.log` for the trial. See `design.txt`, `profiles.log`,
`diagnosticCheck.log`, `wholeResults.log` and `sends.log` for the
comparisons. Removed both trial checkouts. `SHA256SUMS` covers 312 files.

## Deferred event read December 17

To identify the two producer sends in the [previous traces](#armed-notification-trial-december-17),
repeat with the trained Session
`50b63667`, producer source `07b5fc3` and the Rust journal fix
`9a4a8e7`. In a private build record queue order, 9P headers, dispatch
state and call times in memory. Dump them after settlement 2,120.
Match the calls to guest kernel entries and exits for that producer.
Use the settlement window for the join and the original presentation
window for the producer budget. They start and end at different times.

In both control boots all 2,000 frames followed the same sequence.
The client published a 415-byte `Twrite` to `frame-submit` (fid 9),
then entered the wait with no events read pending. Both sends used
the same notification socket as the receive. The notification
receive on fd 7 returned `EAGAIN`. The next publication was a
23-byte `Tread` on `events` (fid 3). The second boot also checked
the write tag and fid against the direct submission target. The first
boot sent 3,998 notifications and the second sent 3,999. A publication
does not require a hint when the peer has no matching interest.

The client defers the read so it can accompany the next request.
The drive loop tests socket writability. A mapped pipeline reports
immediate work and leaves writability false. In a temporary Rust
trial, also let a newly started submission trigger the existing read
queueing check. Keep the two tags, ordering and normal notification
rules. The producer published 438 bytes in one write in every measured
frame and sent 2,000 hints. No hint was discarded by the caller.

All three boots made 6,000 empty receives. Each came from the first
round of a dispatch. There were 2,000 with a submission pending,
2,000 with the read arm set and 2,000 with 74 event bytes buffered.
The middle group now had a read outstanding. The poll still checks
peer closure. A ready queue alone does not establish liveness.

The Rust 9P client, ring and shell suites passed 348 tests. A separate
pipeline test filled the ring, recovered credit and checked every first
write length from 1 to 438 bytes. It verified both request bodies,
the next wake after each rearm, independent replies and quiescence.
The two fixture owners completed 160,420 frames in all, including
unpaced stress and 60 Hz runs. The trial covers a new submission.
It does not establish coalescing for every other request or change
the public interface. No C implementation or SDK pin changed.

### Separate guest pairs

Remove the added instrumentation and syscall entry trace. Retain the
normal producer budget trace. Alternate launch order for six pairs,
each arm with 120 warmups and 2,000 measured intervals. Use all six
differences, including the first high control. The intervals are
two-sided 95% Student intervals, in µs/frame for CPU and µs for p99.

| Guest metric | Control `a7b58956` | Trial `1d3df8a0` | Trial minus control |
| --- | ---: | ---: | ---: |
| Session CPU | 267.79 | 264.51 | −3.28 [−17.53, +10.97] |
| Main thread CPU | 207.57 | 206.50 | −1.07 [−11.10, +8.96] |
| Producer CPU | 55.14 | 52.56 | −2.57 [−8.60, +3.46] |
| Combined CPU | 322.93 | 317.08 | −5.85 [−23.40, +11.70] |
| Terminal p99 | 16723.00 | 16715.67 | −7.33 [−25.52, +10.85] |
| Fill p99 | 16585.83 | 16584.83 | −1.00 [−5.97, +3.97] |

Every control interval had two one-byte sends. Every trial interval
had one. All but one of the 24,000 intervals had three empty receives.
One trial interval had two. All 15 boots passed the producer budget,
joined 2,120 presentations and 2,119 predecessor releases each and
missed no refresh. Both negative controls failed as expected.
Both guest latency upper endpoints stayed below 50 µs. Producer and
combined CPU needed negative upper endpoints to warrant another
performance trial. Neither cleared zero. Keep the patch in evidence.
No physical launch or change to the registered comparison followed.

On crunch see `~/.local/state/t331/t351-sends-dheZu1mf/`.
The first probe build needed the numeric fields of the fid and tag.
The first join used presentation boundaries for settlement markers.
See `allMap.log` for the corrected joins and boundary calls and
`empty.log` for dispatch state. See `batch.patch`, `test.log`,
`split.rs`, `split.log` and `stress.log` for the trial. The first
timing reader expected syscall entries. `timing.py` checks the original
return traces without rerunning any arm. See `design.txt`, `checks.log`
and `audit.log`. All ten physical and observer hashes matched.
`SHA256SUMS` covers 319 files.

## Resuming on crunch

From `~/dev/sophia` on `feature/t350-local-transport`, read the
[current resumption](#current-resumption) and run the following checks.
The [publication experiment](#deferred-event-read-december-17) is
recorded in `197f5ee4e`. The December 16 `pair.sha256` records the old
libinput. Use the December 17 manifest for the current host.

```sh
cargo-slot sophia cargo xtask context task t351
(cd ~/.local/state/t331/t351-sends-dheZu1mf && sha256sum --quiet -c SHA256SUMS)
(cd ~/.local/state/t331/t351-wait-SGSbtAuo && sha256sum --quiet -c SHA256SUMS)
(cd ~/.local/state/t331/t351-fold-yJAIwyjH && sha256sum --quiet -c SHA256SUMS)
(cd ~/.local/state/t331/t351-reboot-tl8nYDq5 && sha256sum --quiet -c SHA256SUMS && sha256sum -c pair.sha256 proof-peer.sha256 manifest.sha256 socket-cli.sha256 peers.sha256)
(cd ~/.local/state/t331/t351-review17-FCxNChwL && sha256sum --quiet -c SHA256SUMS && sha256sum --quiet -c receipts.sha256)
(cd ~/.local/state/t331/t351-core-prep-KfB2EmYb && sha256sum --quiet -c SHA256SUMS sealed.sha256 pair.sha256)
(cd ~/.local/state/t331/t351-core-review-BLjOlOMT && sha256sum --quiet -c SHA256SUMS receipts.sha256 b6.sha256)
(cd ~/.local/state/sophia/development-evidence/t351-adopt-jVMlwWmG && sha256sum -c binaries.sha256)
(cd ~/.local/state/sophia/development-evidence/t351-journal-qLlZmBfG && sha256sum -c guest-inputs.sha256 hardware.sha256 peer.sha256)
```

Both imported SDKs use `feature/t350-transport` in their own repositories.
The separate Rust wait fix is `fix/t351-journal-wait` at `9a4a8e7`.
The producer fixture uses `test/t351-panel-peer-lifetime` at `07b5fc3`.
Keep the trial patches off those branches. Build experiments in isolation
to preserve the release slots. If the control is missing, see the
[verified restoration](#armed-notification-trial-december-17). Recheck
the hashes before comparing. The completed physical attempts remain
part of the record.

## Mapped wait, December 17

With the [paired publication](#deferred-event-read-december-17), the
producer enters `wait_for_io` with an events read outstanding. Its
first poll normally tries to drain the notification socket even if
the mapped queues are quiet. In an isolated Rust build, let the wait
itself check readability and hangup. Keep the queue recheck after
arming, service buffered work and retain the ordinary dispatch path.

This saves one empty receive but can cost another poll. The frame
write reply wakes the producer. The next dispatch reads the reply
from the mapping while its notification remains on the socket. The
events read is still outstanding. Skipping the socket check again
makes the next wait return on the old notification.

A scripted peer reproduced that sequence with a real pair of rings.
After draining the initial typed delivery, send a lean commit carrying
the previous journal acknowledgement. Answer the write and leave
the events read pending. The next idle wait woke early. Requiring the
acknowledgement to be awaiting confirmation restored the idle wait.
The narrower version also returned on a newly retained manual head.
Disconnect before the reply left custody unknown. A complete write
reply followed by disconnect preserved submitted custody. Both
disconnect cases include the caller's poll after waking.

The test attaches the mappings after the scripted handshake. It does
not test negotiation. See `fixture.sh`, `mapped.rs`, `red.log` and
`green.log` in `~/.local/state/t331/t351-fold-yJAIwyjH/` on crunch.
The first fixture still had an item in the inbox and correctly
returned immediately. Separate pipeline tests cover a full queue,
credit return, all 438 split positions, a buffered reply, expiry
of an idle wait and peer exit.

### Waiting on any outstanding read

On crunch, compare Rust `9a4a8e7` with the same revision plus paired
publication and the wait change. Both use producer `07b5fc3`, trained
Session `50b63667`, mapped revision 13 and no observer traffic. The
producer hashes start with `a7b58956` and `4fb87897`. Both fixture
owners completed their stress and 60 Hz checks, 160,420 frames in
total. The three SDK suites including the two pipeline checks passed
350 tests.

All six alternating QEMU pairs completed. After 120 warmups each boot
contributed 2,000 measured intervals, with 2,120 presentations, 2,119
predecessor releases and no missed refresh. Every trial interval saved
one empty receive and one send. In 11,999 of 12,000 trial intervals,
two successful polls followed one another without a receive between
them. No control interval had that pattern. The existing producer
budget passed because it counts receives, writes and coverage. It
does not bound the number of waits.

The host was shared. Some early boots overlapped short scripted
fixture checks on other CPUs. All boots remain in the comparison.
The scripted reproduction independently confirms the extra wake.

Reject this version. The two-sided paired 95% intervals for trial
minus control included zero for producer CPU (−2.91 to +0.87 µs/frame)
and combined CPU (−16.44 to +13.59). The terminal p99 upper endpoint
was +142.25 µs, above the +50 µs limit. See `design.txt`, `batch.patch`,
`wholeResults.log`, `checks.log` and `audit.log` in
`~/.local/state/t331/t351-wait-SGSbtAuo/`. All 253 files verified.

### Waiting before the write reply

Limit the shortcut to a commit that carries a journal acknowledgement
and still awaits confirmation. After the write reply, the normal first
poll drains the notification. The trial changes neither the producer
caller nor the 9P pipeline. The control again used Rust `9a4a8e7`.
The trial producer hash starts with `c020e9ab`. The scripted test,
350 SDK tests and another 160,420 fixture frames passed.

In six fresh alternating pairs, each trial frame used one send, two
empty receives and two successful polls. Each control frame used two
sends, three empty receives and two successful polls. Neither arm
had consecutive polls. All twelve boots passed the producer budget,
refresh, presentation, release and cleanup checks. Both trials used
the same negative controls. The historical trace with live writes
failed as expected.

Whole-boot means and paired two-sided 95% Student intervals follow.
CPU is in µs per presented frame and latency in µs.

| Guest measure | Control | Trial | Trial minus control |
| --- | ---: | ---: | ---: |
| Session CPU | 265.88 | 268.58 | +2.70 [−7.17, +12.58] |
| Producer CPU | 54.26 | 49.67 | −4.59 [−9.11, −0.08] |
| Combined CPU | 320.14 | 318.25 | −1.89 [−10.14, +6.36] |
| Terminal p99 | 16,719.83 | 16,719.17 | −0.67 [−10.73, +9.39] |
| Fill p99 | 16,585.17 | 16,585.00 | −0.17 [−3.09, +2.76] |

The producer cleared its bound and both latency upper limits stayed
below +50 µs. The combined interval still permits an increase. Keep
the patch in evidence. This comparison covers publication and wait
together and cannot attribute the change to either operation alone.
It supplies no physical acceptance. See `batch.patch`, `design.txt`,
`wholeResults.log`, `checks.log` and `audit.log` under
`~/.local/state/t331/t351-fold-yJAIwyjH/`. All 259 files verified.

## Physical inputs after the December 17 reboot

The [previous comparison](#idle-physical-results-december-16) remains
complete. Keep all prior attempts. The new package measures compatibility
on crunch with kernel `6.18.68_1` and `libinput-1.33.1_1`. Neither arm
contains an experimental wait change. Do not pool results across boots.

The old `pair.sha256` caught the change from `fcc2d6a8` to `5844ba68`.
Both library hashes matched the corresponding cached XBPS packages.
The full 501-file check also found a missing shade producer and changes
to PAM files for account management. Rebuilding the shade producer
offline from signed `8371db6` in `~/dev/panel-card-crc` reproduced
`029efc7d` exactly. Nine PAM files were absent. The new `chpasswd` and
`newusers` policies matched `shadow-4.20.5_1`. The other 489 inputs
matched, including the restored producer and session policies.

On crunch see `~/.local/state/t331/t351-reboot-tl8nYDq5/`. The first
restricted preparation could not read the Nix store. Granting read
access to the store preserved device isolation. See `build.log`,
`inputs.log`, `audit.log`, `idle.log` and `readiness.log`. The
replacement checks the kernel release and the entire PAM file set.
Private mount tests rejected a modified peer configuration and an
additional PAM file. No system policy or installed binary changed.

All 493 pins and all 28 read-only preflights passed for
`~/.local/state/t331/t351-6a_1_tlm/`. Its `ssh/campaign-pins.json` SHA-256 is
`1190c68ab29ea13b0f09b8a5ddc538d7ea986a407361ab1fcafab26c2bdaf445`.
The [completed comparison](#idle-physical-results-december-17) retains
all four shade runs and twelve alternating pairs together.

## Observer rollback, December 17

Use the [socket build with independent grants](../../namespace-client-guide.md#isolated-inspection-transport-trial)
for rollback. The physical panel control `1c0dd2060` predates
`e4226fb76`, which added the CLI grant commands. With that older
binary the protected issuer printed usage and exited before activation.
Keep it for the panel comparison only.

From signed `520f37adb` the offline release build enabled
`native-session,experimental-native-frame-readback` and left
`sophia-session/experimental-observer-transport` off. The Session and
runtime feature records confirm that selection. The new CLI
(`6592ef8e`) and the trained candidate (`50b63667`) each passed
`grants`, `run --recipe inspect` and `grants reset` in the protected
fixture on both release test hosts. Each case started a fresh issuer.
These checks exercise the commands and authenticated child. They
do not measure the new binary's performance or test an installed upgrade.

Separately, the same Rust and C provision peers selected the ring on
the experimental host and the socket on the default host. Each host
passed two protected custody tests and six issuer and WM checks.
The feature host rejected both crossed Offers, switched with a pending
read and denied foreign names. Revocation ended the pending read and
the next grant had a fresh identity.

On crunch see `~/.local/state/t331/t351-reboot-tl8nYDq5/` for the
failed `socket-cli.log`, `build-socket.log`, `socket-cli.sha256`,
`rehearse.log`, `provision.log`, `custody.log` and `final-readiness.log`.
All 50 preparation files verified. The binaries remain in their build slots.

## Idle physical results December 17

Keep the socket default. The [updated host](#physical-inputs-after-the-december-17-reboot)
completed all 28 launches on one boot. The launcher returned 43.
Replay verified 493 input pins and 788 checkpoint entries. Both displays
kept their modes. All four shade proofs recovered 128 distinct shades
on HDMI-A-2. Each timing arm had 2,001 consecutive refreshes and
2,119 predecessor releases. Input stayed idle, postflight passed and
all 28 PAM sessions restored tty4 without residual processes.

Use the original alternating twelve pairs. The control ran Session
`36177039` and producer `8c67dd27`. The candidate ran `50b63667` and
`6708dee0`. Both used mapped revision 13, deferred receipts and history
off. The [registered intervals](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
are paired two-sided 95% Student intervals in µs. Subtract 1.01 times
control for CPU per frame and control alone for latency.

| Measure | Control | Candidate | Paired interval | Upper limit |
| --- | ---: | ---: | ---: | ---: |
| Compositor CPU | 282.822 | 278.543 | [−11.592, −2.623] | 0 |
| Producer CPU | 50.442 | 48.765 | [−6.055, +1.693] | 0 |
| Combined CPU | 333.264 | 327.308 | [−13.089, −5.488] | 0 |
| Terminal p99 | 16,685.667 | 16,686.000 | [−2.242, +2.908] | +50 |
| Refresh p99 | 17,196.583 | 17,201.750 | [+1.595, +8.739] | +50 |

Producer CPU fell in seven pairs. The raw change was −1.677
[−5.525, +2.172] µs/frame. After the allowance the upper endpoint
still exceeds zero. Even moving every clock endpoint within its
bracket could change that upper endpoint by at most 0.080 µs/frame.
The comparison establishes neither a producer regression nor
compatibility at the required margin.

Only control `b9` exceeded the separate ceiling. Session used 301.412
and the producer 52.431 µs/frame. The combined bracket was
[353.744, 353.941]. Candidate `d9` used 336.93. Pair nine contributed
+1.52 µs/frame to the raw producer differences, which ranged from
−12.43 to +6.65. Keep the whole pair. No niri comparison ran.

For diagnosis, bracket each 250-frame block with complete process
clock readings before and after its refresh boundaries. In `b9`
blocks three through seven each exceeded 350 even at the lower
endpoint. Block six alone was [372.12, 374.92]. The six complete
five-second windows in every timing arm recorded 1,800 native wakes
and no deadline wakes. No single late frame explains the excess.

The producer clock was identical at all three sample choices nearest
4, 8.333 and 12.5 ms before each acceptance across all 24 arms.
Comparing successive readings isolates 2,000 bursts per arm. The
median burst cost was 54.70 µs in `b1` and 41.79 in `d1`. In pair two
the medians were 53.81 and 36.58. The variation reaches typical frames.
Receipt handling and filling the next slot both varied. These wall
times include work the SDK can change. Keep the [original totals](#limits-on-the-existing-comparison).

See `~/.local/state/t331/t351-6a_1_tlm/` on crunch for the attempt,
checkpoints and `result.json`. The separate review is in
`~/.local/state/t331/t351-review17-FCxNChwL/`. See `receipts.sha256`,
`verify.log`, `spread.log`, `sources.log`, `periods.log` and
`split-6a_1_tlm.log`. The first diagnostic readers encountered a
post-exit sample and too little padding for the outer cuts. The
corrected readers bound the sample range and check all cuts.

## Producer placement December 17

The [instrumented controls](#control-results-december-16) recorded the
last CPU and migration count of each leader. Of 928 gaps between
samples within launches, 699 had no reported producer migration.
Use complete intervals inside each gap, with process clock readings
nearest 8.333 ms before each acceptance. In all ten launches that
covered both physical core 13 and other cores in its L3 group,
the producer used less CPU on core 13. The mean within-launch
difference was −17.73 µs/frame. The Session leader showed the
same direction in all nine comparable launches. These comparisons
are exploratory. The extra sampling itself affected cost.

Test the pattern independently after reboot using the
[two-process fixture](#session-without-an-observer-december-16).
The owner used the Session libraries from `50b63667`. The producer
used fixture `07b5fc3` and Rust `9a4a8e7`. Both executables stayed
identical across all three tests. Read grouped user-mode counters
once after each measured loop. No multiplexing occurred. All 76
launches passed pixel, receipt and cleanup checks over 18,120 frames,
including 15,840 measured frames. No display devices were exposed.

In twelve ordinary launches of 360 measured frames at 60 Hz, producer
CPU ranged from 66.48 to 87.51 µs/frame. Retired user instructions
ranged from 76,837 to 76,999 per frame. User cycles ranged from
88,181 to 155,180. The instruction count changed little even when
cycle cost changed substantially.

Run two separate comparisons of eight blocks each, four placements
per block and 180 measured frames per launch. Use four balanced
orders twice. First cross owner CPUs 6 and 14 with producer CPUs
7 and 15. Crossing L3 domains added 21.79 [19.61, 23.97] µs/frame
to producer CPU. Both leaders shared L3 in all 940 older snapshots.
That contrast alone cannot explain the earlier results.

Next hold the owner on CPU 14. Compare producer CPUs 13 and 29
with 15 and 31. Each pair shares a physical core. All four share L3.
Average the siblings within each block. Intervals are two-sided
95% Student intervals over eight blocks, first core minus second.

| Measure per frame | CPU 13 | CPU 29 | CPU 15 | CPU 31 | Difference [95% interval] |
| --- | ---: | ---: | ---: | ---: | ---: |
| Producer CPU, µs | 64.51 | 68.71 | 78.30 | 80.39 | −12.73 [−16.94, −8.53] |
| Owner CPU, µs | 125.75 | 135.03 | 141.61 | 143.55 | −12.19 [−18.08, −6.31] |
| Combined CPU, µs | 190.26 | 203.74 | 219.91 | 223.94 | −24.93 [−34.41, −15.44] |
| Fill time, µs | 4.96 | 4.93 | 5.07 | 4.97 | −0.08 [−0.22, +0.07] |

The fixture's p99 interval still allowed an increase of 364 µs.
During a separate ten-second read of host interrupt counts, card0
delivered 602 interrupts to CPU 29. Card1 used CPU 30 and its count
did not advance. This establishes routing during the check. It
cannot identify a cause or recover placement during the ordinary
physical comparison. Do not change system affinity or power policy.

See `~/.local/state/t331/t351-review17-FCxNChwL/` on crunch. The 363
verified files include `effects.log`, `ownereffects.log`, `design.txt`,
`counters.log`, `locality.txt`, `placement.log`, `core.txt`,
`fixed.results`, `irq.log` and `audit-counters.log`.

## Physical placement check December 17

Test whether the [producer difference](#producer-placement-december-17)
persists with the qualified control on both displays. Use six new
pairs of Session `36177039` and producer `8c67dd27`. Restrict the
runner and Session to CPUs 8–12 and 14. Use CPU 13 for the producer
first in odd pairs and CPU 15 first in even pairs. Check both leader
masks and the observed interrupt routing. Leave the scheduler, power
policy, interrupts and timing reader unchanged. Keep input idle and
both displays connected. No extra sampling or observer traffic.

Use 120 warmups and 2,000 measured intervals per launch. Report CPU
13 minus CPU 15 and paired two-sided 95% Student intervals over all
six pairs. Require negative upper endpoints for both producer and
combined CPU to reproduce the direction. Report Session separately
and flag every arm above 350 µs/frame. Retain all attempts. Do not
adjust earlier costs or select favorable arms for qualification.
The [ordinary comparison](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
still requires both builds, shade proofs and twelve fresh pairs.

The [stopped campaign](#placement-stop-december-17) is in
`~/.local/state/t331/t351-core-vpcol3gs/` on crunch. See `design.txt`
there. The 263 pins and all twelve read-only preflights passed. The
preparation in `~/.local/state/t331/t351-core-prep-KfB2EmYb/` has
60 verified files. The first two attempts to prepare plans in a
private user namespace could not verify root ownership of taskset
and the PAM helper. Unprivileged host preparation preserved both
checks. See `audit.log`, `mask.log`, `idle.log`, `extra.log`,
`readiness.log` and `sealed.sha256`. Replays checked both contrast
directions. Negative tests rejected wrong masks, changed interrupt
routes, an altered peer and an extra PAM file.

## Placement stop December 17

The [control diagnostic](#physical-placement-check-december-17)
stopped after cleanup in `b6` on CPU 15. Both the cadence reader
and the original cost checker rejected generation 264. Keep the
strict 4,166 µs association window and the stop. No candidate ran.

| Arm | Producer CPU number | Session µs/frame | Producer µs/frame | Sum µs/frame |
| --- | ---: | ---: | ---: | ---: |
| b1 | 13 | 281.64 | 33.28 | 314.93 |
| b2 | 15 | 285.99 | 53.07 | 339.06 |
| b3 | 15 | 291.90 | 51.60 | 343.50 |
| b4 | 13 | 278.00 | 32.87 | 310.87 |
| b5 | 13 | 281.44 | 37.56 | 319.00 |

Producer CPU on 13 was lower by 19.78 and 18.74 µs/frame in the two
complete pairs. The corresponding combined differences were −24.14
and −32.64. Keep `b5` unpaired. There is no six-pair estimate.

Generation 263 matched controller sequence 619031 and 265 matched
619034. Both intervening refreshes were recorded. The producer
observed terminal 264 after 42,716 µs, 8,926 µs after tick 619033
and 7,741 µs before 619034. The next terminal came 7,228 µs later.
The other 2,000 terminals matched uniquely. There was one extra
refresh between the endpoints. History was off, so neither intervening
tick can be assigned to 264 from an internal completion record.

Nine successive process clock readings showed no producer CPU
increase over at least 39.96 ms. Session used 178 µs between those
readings. The enclosing five-second window counted 299 native wakes,
299 image worker wakes, 300 wire wakes and one expired shell
authentication wait. The counters cannot place that wait within
the window or distinguish a blocked producer from a runnable one.

All six launches passed the input guard, both output mode checks,
2,119 predecessor releases and tty4 cleanup on one boot. Replay
verified 140 checkpoint entries across the first five arms. The
stop preceded the sixth checkpoint. The separate review in
`~/.local/state/t331/t351-core-review-BLjOlOMT/` records the 46 files
in `b6.sha256` after the stop. See `receipts.sha256`, `replay.log`
and `gap.log`. No later launch ran.

### Guest pause check December 17

Use the original control binaries in a one-output VKMS guest.
An uninterrupted traced boot completed 2,120 frames with no missed
refresh. A separate boot paused the producer three times and Session
twice for about 40 ms each. Both boots verified 2,119 predecessor
releases and clean teardown. All five pauses caused late terminals.

During producer pauses the delay from Session's notification to
the producer's receive was 24.04–40.37 ms. Each included one or
two long owner poll timeouts. During Session pauses the delay
from display delivery to the owner's read was 32.16–32.63 ms.
Neither included a long owner poll timeout. The expired wait in
`b6` is consistent with a delayed producer. The physical record
lacks the scheduler trace needed to assign a cause.

See `base.log`, `pause.log` and `guest.txt` in the same review.
The first two boots lacked the guest `tail` command and never armed
the scheduler trace. The corrected reader used shell input and
checked both process identities. Count only expired owner polls
lasting at least 19 ms. The first tally included zero-time checks.

The four-run trace prepared in `~/.local/state/t331/t351-lag-prep-UZsLriJk/`
passed archived replay and read-only preflight. It remains unused.
It could localize a recurrence on the control, but neither outcome
would resolve the candidate's producer interval.
