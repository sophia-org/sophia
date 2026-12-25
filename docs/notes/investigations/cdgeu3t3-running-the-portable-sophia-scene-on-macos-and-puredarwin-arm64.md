---
id: cdgeu3t3
date: 2026-12-25
kind: investigation
status: investigating
tags: [investigation]
---
# Running the portable Sophia scene on macOS and PureDarwin ARM64

## Current resumption

Keep untrusted client admission on hold on macOS and PureDarwin.
The [frame transfer](#transferred-frames-and-native-adapters-25-december-2026)
at `ab5079323` survived producer exit on both hosts. It checked the
post-exec sender and discarded a second offer after local revocation.
Session still needs to bind the wrapper and assignee to an authenticated
grant. The trusted CPU scene passed the
[half-hour run](#native-half-hour-timing-25-december-2026) and guest replays.

The [local SDK and build](#sdk-and-build) passed a scratch build of
X authority. The branch still uses the original SDK pin. Keep live X11
requests disabled. See the [shared memory review](#choosing-a-shared-memory-implementation)
before selecting an image or ring implementation.
Coordinate any shared transport work with the Linux owner. The Redox
portion of [t378](xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md#t378)
requires its own evidence.

## Question

How much of the desktop can be developed and timed on the Mac mini while keeping the path to a native PureDarwin host testable?

## Evidence

The Mini and Crunch used the same signed changes f65587402 and 546913619 on 87cca80a5. The Mini ran macOS 27.2.1 on Apple M4 Pro, with SDK 27.3 and Rust 1.96.1. On the Mini, run the checks in this order from the checkout.

```sh
tools/darwin/run check
tools/darwin/run bench 5
tools/darwin/run guest
```

The first command builds a selected native subset and checks the hidden AppKit window. The second measures two synthetic 640 by 360 outputs per pair. The third uses QEMU with HVF and a private disk copy. Its dependencies include Homebrew bash and flock for cargo-slot, libxkbcommon, Python with hashlib.file_digest, QEMU, mtools and e2fsprogs. The guest uses the [minimal ARM64 virt image](https://github.com/PureDarwin/PureDarwin/releases/tag/v2026.12.1), [kernel fix](https://github.com/PureDarwin/PureDarwin/releases/tag/v2026.12.1-kernel-fix) and [PDGOP](https://github.com/PureDarwin/PureDarwin/tree/v2026.12.1/src/Libraries/PDGOP). The driver verifies downloads before use. The initial TCG boot failed a kernel VARANGE assertion.

Mini evidence lives under ~/.local/state/sophia-mini. The check-hidden log contains 438 selected test passes and the hidden-window check. In bench1.json through bench3.json, the pair p95 was 322, 321 and 321 microseconds. A one-microsecond limit failed as expected in reject. The short runs preceded synchronization of the signed commits. Their release binary hash matched the later build. The CPU test includes periodic full redraw comparisons. Pacing sleeps affect wall time and CPU utilization. The per-pair histogram excludes them and caps buckets at 10,000 microseconds.

The pd/peer-2 log records a Darwin 25.5.0 ARM64_VIRT boot. The macOS-built scene ran inside PureDarwin and wrote through a guest framebuffer helper. A virtual USB Space key changed the focus. Both sampled regions matched the expected 640 by 360 RGB image on the 1280 by 800 surface. No host input injection was used.

## Finding and resolution

The portable core can reconcile geometry, hit-test, update focus and compose CPU pixels under both systems. AppKit hosts the Mac demonstration. The guest uses its own display and input paths. Neither result establishes a complete desktop or a bare-metal driver.

## Native half-hour timing, 25 December 2026

From 17:51 to 18:21 UTC, Mini ran the native CPU scene at
`546913619b5f43575df79388a08bc617790b09c8`. The release executable's
SHA-256 was `cf788f75bee039c211ded5f9eddcc0781d314c77387c45eafa5b37f3875694c0`.

| Elapsed | Timed output pairs | Checked frames | Pair p50 | Pair p95 | Slowest pair | Accepted |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| 1,800,020 ms | 2,595,207 | 1,522 | 266 µs | 324 µs | 2,127 µs | true |

The first 128 pairs checked both outputs against full redraws. During timing,
633 more pairs underwent the same check, accounting for the other 1,266
checked frames. The histogram counts only the timed pairs. The handoff
required more than the 256 frames checked during initialization.

The timing wrapper recorded 1,800.14 seconds wall time, 665.85 seconds user
CPU, 1.96 seconds system CPU and 7,094,272 bytes maximum resident set size.
The original timestamps, JSON and metrics are under
`~/.local/state/sophia-mini/long-546913619/`. The launcher left all four
files. Mini generated `SHA256SUMS` after completion and verified all four
entries with `shasum -a 256 -c SHA256SUMS`. The manifest's SHA-256 is
`88593ea733d99459b8a809fafb8da63f94d65da87c9aea05bf8700305567dfeb`.

## Darwin side channels, 25 December 2026

### Reproduce the headless checks

Run these commands from the checkout on an ARM64 Mac with the dependencies
listed above. Each guest run builds the probe once, runs it on macOS and
checks the injected file against those same bytes before booting the VM.

```sh
tools/darwin/run check-headless
tools/darwin/run probe
tools/darwin/run guest
```

The first command runs the selected Rust tests and Clippy. The second emits
one JSON object on stdout. The last emits a JSON object per host alongside
the scene and readback results. Match the objects by `probe_sha256`.
Exit zero means the experiment completed. The `decision` field concerns
untrusted clients. It stays at `hold` because this fixture cannot establish
a Session launch binding. Boolean observations use 1 for true and 0 for
false. Fields ending in `_errno` hold Unix errors. Fields ending in `_kr`
hold Mach return codes, where zero means success.

### Decisions by host

| Host | Launch identity | Stream descriptor channel | CPU image sources |
| --- | --- | --- | --- |
| macOS 27.2.1, Darwin 27.2.0 arm64 | Hold | Hold | Hold for ISB and owned rings |
| PureDarwin 2026.12.1, Darwin 25.5.0 ARM64_VIRT | Hold | Hold | Hold for ISB and owned rings |

Both kernels gave the observations below. The earlier same-process socket
check in `pd/peer-2` established only that a PID could be queried.

**Peer lifetime.** A child connected to a private Unix listener after fork.
The parent matched the connecting PID to the child and checked its effective
user and group. The socket audit token matched the child's own task token.
The parent registered `EVFILT_PROC` for its known child before releasing it
to send the fixtures. It observed both socket EOF and `NOTE_EXIT`, then
reaped the child. The PID query after exit no longer matched.

The token comparison relies on a cooperative child for its reference.
A supervised launch still needs an independent binding between the live
assignee, the connector and the authenticated 9P epoch. Recheck that binding
at each admission. A PID lookup or a peer-supplied token alone cannot grant
access.

**Descriptor custody.** `SOCK_SEQPACKET` returned errno 43. On a stream,
two queued, fragmented records each delivered the expected pipe. The
receiver rejected missing, extra and late rights and EOF in mid-record.
After each refusal, a nonblocking read of the witness pipe returned EOF.
With truncated ancillary data, the receiver saw `MSG_CTRUNC` and rejected the
record. The immediate pipe read after teardown returned `EAGAIN`, leaving
release of the final writer unconfirmed. The test runs this case last.
The two valid source descriptors arrived with `FD_CLOEXEC` clear.

Keep stream transport disabled. A future proposal must bind rights to a
specific record, handle partial writes without resending rights, bound reads
and ancillary storage, and refuse ambiguous records, truncation and early
EOF. It must establish complete cleanup and close-on-exec before any
inheritance. These two-byte fixtures cover a subset of those requirements.
Changing a public transport needs agreement on the contract and both SDKs.

**Source policy.** The producer retained a writable mapping and sent a
separately opened read-only handle. The reader duplicated the descriptor
and tried to write, resize, map shared writable pages and upgrade a read-only
mapping. All four operations failed for both the unlinked temporary file and
the POSIX shared-memory object. The reader observed a subsequent producer
write in both cases. Reject both as immutable shared buffers.

After unmapping, the producer could grow and shrink the file. The POSIX
object refused both operations, but its descriptor failed the regular-file
requirement for an owned ring. Neither source qualifies under the current
contract. The POSIX result warrants a separate review of fixed-size source
semantics before any proposed contract change. Keep images off the 9P stream.

### Evidence and repeatability

Mini tested `df9a69701a4bed2be564f3a30ffc1f4bc33252fc` in a fresh Cargo
slot. The headless run passed 438 selected tests and both Clippy commands.
The standalone native probe and two guest runs used the same ARM64 executable
with SHA-256 `90972064d21cc62bc317fad11e3ca13366247f914c26f0baac027df98e014341`.
The reports repeated exactly per host. Both guest runs matched the reset
and stepped RGB images, including the guest USB Space input. The rebuilt
scene matched the half-hour executable hash above.

An earlier development run failed the first RGB comparison while the long
probe report preceded display readback. The launcher now emits that report
after both comparisons. The cause of the initial mismatch remains uncertain.

On Mini, `~/.local/state/sophia-mini/t378-20261225.KYCj0b/verified/` holds
the logs, host reports, revision and scene hashes. Run
`shasum -a 256 -c SHA256SUMS` there to verify all nine files. The manifest
has SHA-256 `f0f347c48f4a792735f76409b57a99dec93f9cb01d681eb68f2c6db624e5203e`.

## Supervised child and Mach views, 25 December 2026

The headless commands above at `dccaffef7926ec36245b6312cf77e383d4e0c2c5`
gave the same results on macOS and PureDarwin.

**Independent identity check.** The supervisor used the PID returned by
`fork` to obtain a task name for its own unreaped child. It compared
`TASK_AUDIT_TOKEN` for that task with `LOCAL_PEERTOKEN` on the accepted
socket and polled the child's status with `waitid` before each transfer.
The child waited for the supervisor between transfers. Both live checks
matched. Substituting the parent's task failed, as did repeating the
check after observing exit and before reaping. The child-supplied token
from the earlier experiment played no part in these decisions.

This establishes a match at two observation points for a direct child.
Session still needs the [launch owner's checks](../../factotum-launch-authentication.md#current-launch-authority-across-workers)
for the wrapper, assignee, active registration and withdrawal of authority.

**Fixed-size views.** The producer filled 921,600 bytes, the size of a
640 × 360 BGRA frame. Each 933,888-byte Mach entry covered 57 pages.
The producer created a read-only view, released the entry port and forked
a reader. Only the view was inheritable among the two mappings. The
producer then changed every image byte and released both mappings before
signalling the reader.

| Entry | Reader saw | Last 12,288 bytes | Writable map | One extra page | Reader write upgrade |
| --- | --- | --- | --- | --- | --- |
| `MAP_MEM_VM_COPY` | All original bytes | All zero | Refused | Refused | Refused |
| `MAP_MEM_VM_SHARE` | All updated bytes | All zero | Refused | Refused | Refused |

The copy is a candidate for snapshots and the shared view for a live
producer ring. These are inherited mappings of synthetic data. Passing
a Mach right, verifying an externally supplied entry, enforcing logical
image bounds and retiring the last reference remain open. The existing
file-based image contracts still apply.

**Replay evidence.** A fresh Cargo slot passed 438 selected tests and
both Clippy commands. The native probe and two guest runs used executable
SHA-256 `e6c242e8dbe567ee8b09a03c63539fea4e36c85a0b0dc87d3913c9ef2fe9aa93`.
The observations repeated per host, including the stream cleanup and
close-on-exec limitations. Both replays matched the two RGB frames and
guest USB input. All nine files verified in
`~/.local/state/sophia-mini/t378-mach-20261225.bAjhJr/verified/`.
The SHA-256 of `SHA256SUMS` is
`91f9d791c4851765ab312f2980a9c17e61aff6396b12e94344a2bfc8622146c0`.

## X11 build on Mini, 25 December 2026

With Rust 1.96.1 and SDK 27.3 at the same revision,
`cargo check --locked --offline --lib -p sophia-x-authority` stopped in
four dependencies. `sophia-wake` uses eventfd. `sophia-sysv-shm` uses
memfd and file seals. The portal dependency reaches `sophia-linux-peer`
through the runtime, including descriptor and process supervision code.
The pinned Rust 9P client requests socket creation flags unavailable on
this target. The log is `x-authority-check.log` beside the verified
directory. At that revision the X11 socket adapter also returned no peer
credentials on Darwin.

## Transferred frames and native adapters, 25 December 2026

At `ab50793233fe8bcbab423f2aa3cb38df51666c53`, the probe launches itself
as a separate producer with `posix_spawn`. The child receives a private
bootstrap send right and a synchronization socket. The frame memory first
exists after exec. The producer fills a 640 × 360 BGRA-sized pattern, sends
one read-only Mach copy entry, overwrites its local bytes and unmaps them.

On macOS and PureDarwin, the receiver compared the kernel audit trailer
on each message to the live task token for the supervised producer. It
mapped the first frame read-only, withdrew the fixture grant and discarded
the second entry without mapping it. Both received names became invalid
after deallocation. After control EOF and successful producer exit, the
receiver verified all 921,600 bytes and the zero-filled tail, then unmapped
the retained frame. The producer needs no system services. A normal
application may need its original bootstrap environment.

The test covers direct supervision across exec and a local revocation
decision. Session's wrapper relationship, authenticated grant, concurrent
revocation and validation of third-party entries remain open. Keep untrusted
clients on hold on both systems.

The stream truncation test now has a separate receiver process as a
control. After that process exited the witness pipe reported EOF on both
systems. The in-process test still could not confirm immediate cleanup.
The macOS adapter refuses ancillary receives, sealed mappings and protected
launch operations whose guarantees it cannot provide. It also refuses
MIT-SHM CreateSegment while retaining the tested SysV mapping operations.

### X11 build boundary

The three libraries `sophia-wake`, `sophia-linux-peer` and `sophia-sysv-shm`
build independently on macOS. The Darwin connection wait uses kqueue to
observe disconnect and half-close while preserving queued input. A local
datagram socket carries wakeups. X11 receives the kernel's PID, UID and GID
with no start-time assertion. A temporary isolated harness passed twelve
existing wait tests and one credential check with warnings denied. The
harness excluded tests requiring the full X authority.

The pinned Rust SDK still blocks the X11 build at
`vendor/rust-desktop-sdk/source/crates/sophia-9p-client/src/client_codec.rs`,
line 440, columns 22 and 46. The original compiler diagnostics were

```text
error[E0599]: no associated function or constant named `NONBLOCK` found for struct `SocketFlags` in the current scope
error[E0599]: no associated function or constant named `CLOEXEC` found for struct `SocketFlags` in the current scope
```

Proposed upstream change for Darwin only. Create the Unix socket without
the unavailable flags. Use `fcntl` to preserve existing flags while adding
`O_NONBLOCK` and `FD_CLOEXEC` before connecting. Close on either failure
and keep the absolute deadline. Review concurrent fork/exec exclusion
during setup before accepting a pin change. Resume the complete build
after SDK coordination. The portal-to-runtime dependency remains in place.

### Headless verification

The headless commands above now include the three Darwin libraries in
the Rust test and Clippy runs. A guest replay at `5e8bdc7ff` reproduced
the first-frame mismatch even with probe output deferred. The driver now
allows one second for presentation, checks the complete PPM payload and
requires exact RGB equality before sending the guest Space key. A simulated
persistent mismatch failed and a delayed match passed.

At `ab5079323` the clean slot passed 459 tests and all three Clippy
commands. Both guest replays passed the USB and exact RGB checks. The
first frame took two readbacks in one run. The other three matched on
the first readback. Both systems ran the same probe with SHA-256
`ec64e8c25d305b1b072a54b38528f917d50c4a4ccb1398bf3586679a458fb517`.
Reports repeated exactly per host. On Mini, run `shasum -a 256 -c SHA256SUMS`
in `~/.local/state/sophia-mini/darwin-host.ZIEOIC/qualification/`.
The manifest SHA-256 is
`961b2cbec956bc645cc860a75ad978193e5d94b38cdd7292a711df1e8a35ce97`.

## Choosing a shared memory implementation

**Recommendation.** Share the rules for buffer size, ownership and release
across hosts. Implement the kernel operations separately. Keep the existing
9P roles and Linux image contracts. No new public capability or dependency
is proposed for the current pin.

A read-only mapping answers what one reader may do. It says nothing about
writes through an alias retained by the producer. The distinction matters
for the [image channel](../../sophia-image-channel.md) and the
[owned ring](../../sophia-owned-ring.md).

| Use | Required property | Candidate to test |
| --- | --- | --- |
| Immutable image | Fixed contents and extent for the lifetime of every renderer lease | Linux sealed memfd. On Darwin, try a snapshot made by a trusted owner. |
| Producer ring | Fixed extent, producer writes, reader cannot widen access. The accepted destination is immutable. | Linux grow and shrink seals with a restricted reader. On Darwin, examine a fixed Mach allocation with a separate reader entry. |
| Queue and reclamation | Bounded indices, ordered publication, explicit wake and final release | Reuse Sophia's existing queue rules. Compare the Redox implementations below. |

Keep these distinctions at the interface. A writable allocation can be
published as a snapshot only through an operation with a proved stability
guarantee. A ring reader can copy a committed slot to an owned destination.
It must never turn the live slot into a permanent immutable lease. Preserve
the logical length separately from the mapping size. Close the received
handle, retire the last view and account for each allocation until its
final reference goes away.

### Libraries and source code reviewed on Mini

- [Chromium's shared memory interface](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/base/memory/platform_shared_memory_region.h)
  separates writable, read-only and unrestricted shared handles. Its
  [Apple implementation](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/base/memory/platform_shared_memory_region_apple.cc)
  creates a named Mach allocation, limits protection on a reader entry
  and checks the supplied handle's mapping permissions. This is the
  closest model for a ring reader. It does not prove all other writers
  have disappeared. [mach2 0.5.0](https://docs.rs/crate/mach2/0.5.0/source/src/vm.rs)
  exposes the lower-level calls to Rust. Any use would need a reviewed
  ownership wrapper and a PureDarwin link test.
- [shared_memory 0.12.4](https://docs.rs/crate/shared_memory/0.12.4/source/src/unix.rs)
  opens existing POSIX objects read/write. The
  [iceoryx2 0.7.0 POSIX layer](https://docs.rs/crate/iceoryx2-bb-posix/0.7.0/source/src/shared_memory.rs)
  offers read access on open. Neither observation proves an immutable
  source. [ipc-channel 0.20.2](https://docs.rs/crate/ipc-channel/0.20.2/source/src/platform/macos/mod.rs)
  is useful for studying Mach message and mapping ownership. Adopting its
  channel would still leave Sophia's grant, size and revocation checks.
- [Redox rings](https://gitlab.redox-os.org/redox-os/redox-rings/-/blob/ca86de024e2d1eec3e2777653949125f50408cce/src/raw.rs)
  use acquire and release operations to publish progress. The
  [wait interface](https://gitlab.redox-os.org/redox-os/redox-rings/-/blob/ca86de024e2d1eec3e2777653949125f50408cce/src/sync/mod.rs)
  separates notification from the queue. The
  [buffer pool](https://gitlab.redox-os.org/redox-os/redox-buffer-pool/-/blob/717f6a7d1fa3b6db27c8924b6e5237f1f505d9f1/src/lib.rs)
  provides slice guards and reclamation. These mechanisms require
  backing memory with suitable permissions. The existing
  [Sophia probe](../../../tools/probes/redox_ring_fit.rs) and
  [stable Rust investigation](sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#stable-rust-and-ownership-probe-december-16)
  document the earlier comparison. The reviewed rings revision still
  declares a nightly feature.
- [Orbital](https://gitlab.redox-os.org/redox-os/orbital/-/blob/56620bba7dfd2652bd6b4e97909faecfcde2e27d/src/scheme.rs#L464)
  tracks mappings of a [mutable window image](https://gitlab.redox-os.org/redox-os/orbital/-/blob/56620bba7dfd2652bd6b4e97909faecfcde2e27d/src/window.rs#L391).
  [Redox relibc](https://gitlab.redox-os.org/redox-os/relibc/-/blob/05799d8d7a27115eacd6d69ade31714cee382d05/src/platform/redox/socket.rs#L473)
  passes the close-on-exec request to descriptor reception.
  Neither establishes a whole-object seal. This was a source review.
  Redox still needs a native test of handle transfer, mapping limits,
  sender identity, truncation and surviving aliases.

### Quartz as a reference

| Open question | How the comparison applies |
| --- | --- |
| Session and peer identity | Use the Mach message audit trailer to identify the sender at send time. Check the live task, authorized wrapper, assignee, epoch and current grant separately. A token or PID alone cannot establish them. |
| Image lifetime | Apple's `IOSurfaceRef.h` documents that an IOSurface port holds a reference. Lookup retains a surface and leaves the port to release separately. This illustrates lifetime management. It does not freeze producer writes. PureDarwin probes use Mach directly. |
| Missing seals and fixed ring extent | A port is not evidence that an arbitrary producer supplied a copy entry. Have the trusted owner create or snapshot the backing, check bounds and keep padding inaccessible or zero. A port also cannot satisfy the existing regular-file requirement without a separately negotiated change. |
| Descriptor custody | A Mach right can avoid ancillary data for a future image protocol. It cannot repair existing stream framing, cleanup after truncation, atomic close-on-exec or the SDK creation window. |
| Presentation and timing | Compare work per presented frame at a display deadline, including wakeups and copies. Keep window policy separate. Neither the CPU benchmark nor the virtual readback measured display pacing. |
| Protected launch and X11 | Quartz supplies no portable replacement for supervision, a protected role service, or 9P authentication. No WindowServer, IOSurface or private protocol dependency was added. |

The next useful experiment is to make the trusted receiver take its own
snapshot while the source remains writable. Test a retained writable
alias, producer exit, changes during publication, duplicate or oversize
offers, page padding, revocation and final release on both kernels. A
stable copy of a torn frame would still fail the publication test. Require
a coherent commit boundary. Keep C and Rust SDK behavior aligned before
any new public transport is selected.

## Mini qualification of 25 December 2026

### Mach presentation

At `51cee5351`, two clean-slot guest replays each presented ten frames
through read-only Mach copy entries. A supervised sender drives the
portable scene over private pipes. The display helper checks each
message's sequence, task token and child lifetime, copies the view into
PDGOP, then releases it. Eight virtual USB Space presses advance through
the first focus change. R restores the initial image. Return ends the
fixture after the final comparison. All 20 cropped 640 × 360 RGB images
matched the Mac control on the 1280 × 800 virtual display. One initial
image needed a second readback. This remains a trusted scene fixture.

### SDK and build

The signed local Rust SDK branch `darwin-socket-flags` starts at
`74cfbf4a`. Commit `2d4510a` sets close-on-exec first and then nonblocking
on macOS, preserving existing flags. Owned descriptors close on setup
failure. Both 9P and image callers can be multithreaded. No SDK production
process launch was found. An external inheriting fork between creation and
`F_SETFD` can retain the descriptor across exec. Callers need to exclude
such launches or use explicit descriptor inheritance. Namespace directory
access is already Linux-only. The image producer shares a private source
file within the full SDK tree. Standalone packaging needs separate review.

On macOS, a closed peer can leave a readable reply while setting or
clearing socket timeouts fails with `EINVAL`. Commit `36f763649` checks
for kernel hangup as well. It drains pending bytes without blocking and
reports a disconnected writer. A silent live peer still times out.
The 9P, launch and namespace packages passed 82 tests and strict Clippy.
Crunch reported 1,099 passing Linux SDK tests in 195 groups, strict
Clippy and formatting. The full Mac SDK suite, workspace Clippy and
Sophia runtime unit tests stop in `sophia-isb` on memfd, sealing APIs
and `LinuxDontFork`. No seal emulation was enabled.

The scratch checkout used Sophia's original SDK import and verification
modules in isolation because the normal xtask depends on runtime.
The local signed SDK was staged there only. With the crate sources at
`a76157c1c`, the locked offline build of runtime, portal and X authority
passed. The portal dependency is intact. Runtime keeps the supervisor
policy reducer. Protected process launch, broker and lock service,
shell content and their image paths are unavailable on macOS. Darwin
9P uses a nonblocking socket pair for wake and kernel peer metadata for
observation. DRM identities are refused. Linux DRM layout comparison
tests were excluded on macOS.

The X authority library tests linked with the Homebrew libxkbcommon
library directory on `LIBRARY_PATH`. Strict library Clippy passed across
four crates. The scratch run passed 32 9P tests, 24 portal tests and
44 selected X authority tests. The other 1,342 X authority tests were
filtered. The headless command with the original pin passed 491 tests
after combining the 9P invocations to avoid double counting.

**Live X11 requests remain disabled.** With a zero-length control buffer,
the Mac socket probe received four payload bytes, no reported rights and
no truncation flag. The witness pipe reported EAGAIN while the receiver
lived and EOF after it exited. The Darwin reader refuses before consuming
the header. The writer refuses rights and sets socket-local SIGPIPE
suppression for plain output.

Evidence is under `~/.local/state/sophia-mini/scene-mach.Sjpbms/` on Mini.
Run `shasum -a 256 -c SHA256SUMS` there and separately in `qualification/`
and `research/`. The top manifest SHA-256 is
`a41e63ea522b0b6e97603fe5de7d38d4bbedb8d73a1122bee4817456e7464b64`.
The research directory includes the source URLs and archived input hashes.

## Shared memory and CPU profiles on 25 December 2026

The independent SDK candidates are Rust `d22fe0b29` on `36f763649` and
C `ca2012c31` on `d855b3cc`. Both are local and signed. The SDKs use
matching geometry cases. The Linux fixture passed a sealed file and a
reused ring from Rust to a C process across exec. The Rust workspace
passed 1,107 Linux tests, Clippy and formatting. The C SDK passed
`make check` on Linux. Mini and the isolated PureDarwin ARM64 guest
passed seven Rust custody tests and the native C checks. Both Rust
verifiers ran in the guest. The full Mac SDK builds still stop at
Linux seals and fork advice in Rust `sophia-isb` and at `fcntl` and
`F_DUPFD_CLOEXEC` in C `src/image_producer/offers.c` line 151.

Linux verifies immutable imports. Darwin can freeze a local allocation.
An external read-only view does not prove exclusive custody. Lowering
one mapping's permissions left a writable alias on all three hosts.
Reversible transfer stays unavailable. Every reusable source still needs
one private capture, full validation and an authenticated release. The
tests establish neither session binding nor independent Mach handoff.
No pin, admission or production transport changed.

The two-process fixture at Rust `d29b09cec` compared a staged producer
with direct slot fill. Both consumers checked every private pixel.
The primary case used two slots, one retained 640×360 BGRA image,
32 warmup frames and 12 alternating pairs of 2,000 frames per arm.
Combined user and system CPU fell by 15.06 µs per completed frame on
Mini and 11.48 µs on Crunch. The upper limit of the paired 95% interval
for consumer CPU change on Crunch reached +7.29%, above the +1% gate.
All 24 Mini burst cases saved combined CPU. Only 13 also met every
process and latency limit. Keep this path experimental.

The Rust follow-up allocates directly into each private buffer. Four
4 MiB destinations needed five allocation requests in the isolated
construction test, down from nine. An optional reduction compares every
pixel with the fixture's expected value. In separate paired runs that
check saved 43.34 µs per direct-fill frame on Mini and 32.14 µs on
Crunch. Producer CPU rose 8.65% on Crunch. Keep the scalar control for
comparable results. Sophia's bounded premultiplication scan checks
different properties. Its isolated 640×360 unit loop measured 8.14 µs
of CPU for opaque pixels and 79.13 µs for partial alpha on Mini.
Private capture took about 52 µs in both cases using 32 KiB Mach reads.
Every tested size above 32 KiB brought back producer page faults.

A separate Mini experiment sent two complete releases together. Producer
CPU fell by about 15%, but a single outstanding offer could wait forever
under that rule. Combine only already completed releases if pursuing
this idea. Never delay a lone completion to wait for a second frame.

### Translucent solid rectangles

Sampling the headless scene at `84de91506` showed repeated frame ownership
and bounds checks in translucent solid blending. The candidate at
`8f29dee21` checks the clipped extent and borrows the destination once.
It keeps the original fallback for shared storage and irregular ranges.
The release build matched the measured candidate by SHA256.
The two builds produced the same bytes across 133 pipe frames. A scratch
comparison against the old function matched 20,480 cases including all
opacity values. Two public composition tests also passed alongside the
491-test Mac headless suite.

In 12 alternating pairs of one-second runs, process CPU per two-output
update fell from 293.72 to 219.94 µs. The paired 95% interval for savings
was 61.53 to 86.02 µs. Mean run p95 moved from 333.42 to 343.17 µs with
a change interval of −17.44 to +36.94 µs. These short synthetic runs
include startup and periodic reference checks. They do not establish
a tail latency improvement or qualify physical output. Keep the earlier
half-hour timing result attributed to its original revision.

Mini evidence lives under
`~/.local/state/sophia-mini/shared-memory.JFc1Xs`. The `scene` directory
holds the build hashes, reference replay, paired timings and headless
logs. The SDK checks, verifier comparisons and stage profiles are separate.
Crunch holds the SDK bundles and Linux logs under
`~/.local/state/sophia-mini-crunch/shared-memory-JFc1Xs` and the sibling
directory ending in `-rust`.

### Longer renderer runs and frame ownership

The one-second results above did not predict the longer runs. In 12
alternating pairs of five-second runs, the translucent change alone
lowered process CPU per update from 268.42 to 243.94 µs but increased
mean run p95 from 332.17 to 387.75 µs. The opaque row path and damage
coalescing each showed a similar tradeoff when tested separately on
that base.

Commit `dc87a0096` combines the row paths, coalesces overlapping or
touching spans with identical rows and skips a redundant clear under
a full opaque background. The damage optimization applies to two through
eight rectangles with only solids and no cursor. The five-second runs
improved CPU and p95, but one update took 79,031 µs. A 10-second repeat
had a maximum of 7,953 µs. No observation was discarded. The cause of
the long update is unknown.

A weak observer previously prevented a partial repaint and left old bytes
in the damaged area. A retained strong reference caused a full redraw
to panic. Both failures reproduced before `5cbe7f7d5`. That change makes
storage exclusive for painting, retains undamaged bytes and reuses the
same allocation for empty damage. Seven integration tests, the 491-test
headless check, formatting and focused Clippy passed on Mini. An additional
20,480 generated cases compared the final bytes and composed layer counts
with full redraws restricted to independently computed damage coverage.

The final release executable on Mini had SHA256
`09111d3c48ebddb537843b4caeb4628e699ffb64a3d8d1b17cb9ee214df42616`.
Its 133 replay frames matched the reference. In 12 alternating pairs
of 10-second runs, process CPU per two-output update fell from 266.19
to 192.56 µs. The paired 95% interval for savings was 70.50 to
76.76 µs. Mean run p95 fell from 333.08 to 286.33 µs, with the
reduction interval spanning 44.42 to 49.08 µs. The worst elapsed
update rose from 461 to 3,414 µs. This synthetic result supports lower
average CPU and p95 for this scene. It does not establish a tighter
worst-case latency bound. The original half-hour run remains separate.

The `longer`, `rows`, `coalesced`, `combined`, `confirm` and `ownership`
directories under the same Mini evidence root contain the successive
comparisons. Recompute them with `python3 -B scene_report.py` in that
directory. A separate `dispatch` experiment used immediate releases and
allowed a single read to collect already complete releases. None of the
72 measured bursts delivered a second complete release in the same read.
There was no measurable producer CPU benefit at two or four slots.

## Validation and remaining work

Crunch reported a successful Linux `cargo xtask check` at `546913619`
with 901 passing test suites. The completed rerun is under
`~/.local/state/t331/crunch-reboot-20261225/gate-rerun` on Crunch.
Native desktop presentation, GPU timing, client isolation and physical
device acceptance each require separate evidence.

## Connections

The [image channel](../../sophia-image-channel.md) defines connection
custody and immutable backing. The [owned ring](../../sophia-owned-ring.md)
defines the producer source requirements. The separate
[native application task](ks8kqzcr-how-puredarwin-applications-would-reach-sophia.md#t379)
requires an independent client through the production owners.
