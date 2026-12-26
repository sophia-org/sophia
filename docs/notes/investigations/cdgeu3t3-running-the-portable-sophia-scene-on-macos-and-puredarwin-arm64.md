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
The [Darwin role checks](#direct-darwin-launch-and-role-checks) now
require a pinned direct child and an active registration. The [private Session exercise](#trusted-headless-session-on-darwin)
joins these checks to a real SDK child on both systems.
[Authenticated snapshots](#authenticated-session-snapshots) now carry
two frames from that child through the headless owner. The [SDK ring
exercise](#reusable-sdk-rings-in-a-trusted-session) reuses two slots
across eight frames per attachment on both systems. The [paced stream](#paced-streaming-on-the-authenticated-ring)
then sustained 60 Hz for 3,600 frames on each host. [Direct slot fill](#rendering-directly-into-the-registered-producer-slot)
reduced Mini CPU time in the opaque rectangle exercise. A [separate
calculator](#a-separate-calculator-on-the-private-endpoint) now keeps
its operands across reauthentication and renders one frame per scripted
key on both hosts. Confinement and live desktop endpoints remain open.
The trusted CPU scene passed the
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

### Transfer between executed peers

The standalone `tools/darwin/mach_peers.c` probe uses a trusted launcher
and two separately executed children. Reproduce it headlessly on Mini
from the checkout.

```sh
(
  set -e
  build=$(mktemp -d)
  trap 'rm -f "$build/peers" && rmdir "$build"' EXIT
  xcrun clang -O2 -std=c11 -D_DARWIN_C_SOURCE -Wall -Wextra -Werror \
    tools/darwin/mach_peers.c -o "$build/peers"
  "$build/peers"
)
```

The producer creates the 640×360 backing after exec. The launcher supplies
private bootstrap rights and checks hello messages against live post-exec
task identities. The receiver checks the expected producer's audit token
on each offer. It discards a right from the launcher and a separate offer
after revocation. Neither discarded right remains in its name space.

The receiver maps the producer's entry read-only with read-only maximum
protection. It observes generation 2 before and after copying 921,600
bytes privately in pieces no larger than 32 KiB. After the producer
mutates its pixels and exits, the alias reads generation 4 with the new
contents. Retiring that mapping leaves the original private bytes intact.
The handshake deliberately sequences the mutation. Generation checks
cannot constrain a producer that lies about its writes.

The same executable ran 20 times on Mini and once on a headless
PureDarwin ARM64 guest with no network. Both roles are trusted test
processes. No public service, Session grant, per-client budget, Mach
transport negotiation or untrusted client admission is implied. See
`~/.local/state/sophia-mini/shared-memory.JFc1Xs/darwin/` for the
source, driver, binary digest, native checks and guest serial log.

### Direct Darwin launch and role checks

The candidate `2e266ad5d` on `514dfa8be` adds a prerequisite to the
Session role checks on macOS. The trusted direct spawn owner must call
`pin_darwin_child` while the matching reservation is spawning. The
parent records a task name and the full opaque audit token after exec.
It rechecks the task token and uses a nonblocking, non-reaping wait for
the direct child. Failure to capture the task revokes the reservation.
Both activation turns require a live pin and the usual supervisor check.

Before the first authentication attempt, the trusted transport owner
must call `bind_darwin_connector` for the active launch and its actual
accepted Unix stream. The binding retains a duplicate of the endpoint,
checks `LOCAL_PEERTOKEN` and compares the specific registration's live
flag by allocation identity. Each qualification and retained admission
rechecks that binding alongside Session's existing Factotum and custody
checks. An independent grant or wrapper without a direct assignee has
no supported path. A stream identifies its original connector. It gives
no per-message proof if that connector delegates the stream.

On Tversion the Darwin role drops its admitted verdict and preserves
the pinned identity, attempt budget and connector. A fresh attach must
qualify again. This follows the [9P profile](../../sophia-9p-profile.md).
No Linux path changed.

The release peer test passed 20 consecutive runs on the Mini and one
on headless PureDarwin. Two separately executed children under one
account matched only their own connections. Checks failed after exit
and the parent collected both statuses. The connector tests used the
real 9P authentication state with supplied verdicts. The isolated owner
test compiled the changed launch and role methods and used the real
queue ingress, relay, authorization and 9P code. Scripted replies and
a socket pair supplied the supervisor and custody observations. Both
test programs passed on the Mini and PureDarwin with the worker dispatch
path included in the owner test. Five core authentication tests passed.
Seven additional wire tests passed in isolation with the scratch SDK.

**Live clients remain disabled.** Full native Session still stops with
the pinned SDK's `SocketFlags` errors. A disposable build using the
previously staged `36f763649` reached libseat, libudev, unsupported
Factotum host operations and Linux renderer dependencies. The direct launch below covers a private diagnostic endpoint.
A protected desktop launcher and production role endpoints remain open. Reproduction files, earlier
failures and guest serial logs are in
`~/.local/state/sophia-mini/shared-memory.JFc1Xs/launch/`.

### Trusted headless Session on Darwin

The diagnostic at `c81cfbaca` on `17694ea13` exercises one fixed,
trusted executable. It reopens stdio on `/dev/null` and passes only the
launch socket at fd 3 through `posix_spawn` with close-on-exec by
default. The owner pins the direct child's task, checks the accepted
socket against its audit token and watches exit through kqueue. The
reservation must be the very one consumed by the supervisor.

A private socket pair joins the real Session client and Factotum export
on separate threads in the same process. Only launch operations are
available. System entropy failure refuses a challenge. The coordinator
publishes one namespace client under a classic shared namespace with
no extra capabilities. A Session endpoint grant gates a private
read-only `status` file on the shared 9P core. The SDK child reads it,
negotiates Tversion and proves its identity again. Between negotiations
the retained namespace lease cannot authorize the side channel.
Revoking the launch while a third read waits must produce a wire error.
A disconnect or timeout alone fails the check.

Build this binary alone in a disposable Sophia checkout with the Rust
SDK importer pointed at `36f763649`. The shipped pin `74cfbf4a` still
fails at `sophia-9p-client/src/client_codec.rs:440` on both
`SocketFlags::NONBLOCK` and `SocketFlags::CLOEXEC`. The diagnostic
uses `--no-default-features --features darwin-headless`. The live
Session library is excluded in this macOS configuration. Do not combine
it with desktop builds or treat the feature as a general Session port.

```sh
tools/darwin/run session
tools/darwin/run session --check
tools/darwin/run session --iterations 100
tools/darwin/run session-guest
```

Both the Mini and the isolated PureDarwin ARM64 guest passed the
refusal checks. They covered a same-user foreign task, another
reservation with the same generation, incorrect principal, generation,
namespace or audience, attach without proof and a disconnected substitute
relay. Losing Factotum or the grant denied the pending read. A separate
exit case held the registration active and required the exit event,
the collected status and denial of the retained verdict. The child
checked its inherited descriptors. The parent compared its descriptor
set across the runs.

On the Mini the 100 consecutive runs passed. Times in microseconds are
wall time for one invocation of the launch cycle inside the process.
The 95th percentile is the 95th sorted observation in each column.

| Phase | Median | 95th percentile |
| --- | ---: | ---: |
| Startup through activation | 584.5 | 1,152 |
| Activation through first admission | 1,435.5 | 2,599 |
| Reads and fresh authentication | 527.5 | 786 |
| Withdrawal through shutdown | 275.5 | 467 |
| Whole cycle | 2,824.5 | 4,971 |

With one read pending for about half a second, the owner returned
early once on each system. Process CPU time was 110 µs on the Mini
and 163 µs in the guest. This includes the two owner threads and
excludes the child. These samples do not qualify frame performance.

A separate scratch integration with the two t415 commits through
`99aee4e30` kept one unconditional verdict clear at reset. It passed
another 100 Mini runs and both hosts' checks. Neither t415 nor the SDK
import is part of this branch. Evidence on the Mini is under
`~/.local/state/sophia-mini/headless-session-17694ea13/evidence/`.
Use `tip-*` for the candidate with only the SDK prerequisite in the
build, and `native-*` and `guest-*` for t415. Run `python3 verify.py`
there to check the results and binary hashes.

The child is trusted to retain its socket. This does not establish
per-message identity after delegation, sandbox isolation, supervised
descendants, PAM login, desktop role support or live client admission.

### Authenticated Session snapshots

Commits `c32e298c0`, `2083be4ae` and `04ec9b772` extend the trusted
diagnostic on `1e1aa5b96`. Use the same disposable SDK import at
`36f763649` as above. The branch keeps the existing SDK pin.

```sh
tools/darwin/run session --frames
tools/darwin/run session --frames --iterations 100
tools/darwin/run session-frames
tools/darwin/run session-frames-guest
```

The fixed executable receives a private bootstrap send right at spawn.
It renders 640 × 360 BGRA frames with the CPU compositor, creates
page-rounded, read-only Mach copy entries and drops its source mappings.
The receiver validates the kernel audit trailer against the pinned live
child and checks the sequence. A status read on the authenticated 9P
connection waits until Session consumes the corresponding offer. The
memory right travels separately. Session checks its current side-channel
authority before mapping and again after copying exactly 921,600 bytes.
The mapping has read-only maximum protection and no inheritance.

| Offer in arrival order | Expected result |
| --- | --- |
| 1 after initial attach | Accept |
| 2 queued before Tversion | Drop unmapped after reset |
| 1 repeated after fresh attach | Reject stale sequence |
| 3 after fresh attach | Accept |
| 4 queued before withdrawal | Drop unmapped after revocation |

The owner compares both accepted images with fresh renders after child
exit. The Mini passed 100 cycles with a stable descriptor set. The
headless PureDarwin guest matched both native frame digests and all
three refusal results. A separate integration executable launched
two real children. It refused a different task, checked the memory
entry name during a transfer and recovered the original set of Mach
port names on each success and refusal path. It passed 25 consecutive
release runs on the Mini.

The CoreGraphics check drew both retained images into bitmap contexts
and compared every byte. It also checked channel order and title-bar
position. The optional `session-replay` command displays only these
two recorded snapshots. The AppKit executable compiled and linked,
but no window was opened. No events reach the exited producer.

The fixture deliberately renders extra frames, copies accepted bytes
privately and renders references again. It measures neither steady-state
cost nor display pacing. It assumes a trusted, fixed producer and makes
no claim about immutable storage supplied by arbitrary clients. No
public image channel, writable shared ring or live client admission
changed. Mini evidence is under
`~/.local/state/sophia-mini/session-frames-1e1aa5b96/evidence/`.

### Reusable SDK rings in a trusted Session

The experiment at `43d571296` uses Rust SDK
`4cd7aa9c14e3b06dbf7f44f30d1ee682d5abf562` on `d22fe0b29`.
Use the same disposable SDK import procedure as for the snapshots,
substituting that revision. Only the experiment uses the separate
manifest and lock in `tools/darwin/session-ring`. The Sophia workspace
lock, vendor tree and verified pins are unchanged.

```sh
tools/darwin/run session-ring
tools/darwin/run session-ring --iterations 100
tools/darwin/run session-ring-check
tools/darwin/run session-ring-guest
```

One fixed child renders eight distinct frames, sends Tversion, proves
itself again and renders another eight. Each attachment gets a new
two-slot SDK ring. The parent verifies the kernel sender and registration
sequence on its private Mach inbox. The child keeps a writable view.
Session maps the reader with current and maximum protection set to read
only and no fork inheritance. It checks current authority before capture
and again before acknowledging a frame. Only private SDK leases survive.

The private diagnostic uses a status read offset to repeat the expected
epoch, generation and slot. The geometry is fixed. Only one read is
outstanding and only its matching reply releases that exact source
offer. Before reset and withdrawal the child publishes one extra slot
without waiting for a release. A second copy of the same send right is a
negative control. The parent discards this marker unmapped and drops
the registered reader while the child is still live. Reattaching requires a new registration. The old
offset must fail on the wire and the old offer must fail in the SDK.

The Mini passed 100 cycles with stable descriptor sets, 1,600 accepted
frames and three refusal cases per cycle. The PureDarwin guest ran
the same binary and matched the counts and both retained image hashes.
The other fourteen images per cycle were checked against fresh renders
before release. After child exit CoreGraphics matched both retained
images byte for byte, including the output from the snapshot control.
The private pool has two 921,600-byte destinations. This check includes
reference rendering and producer staging copies. It only exercises
ordered delivery with one outstanding tag and supplies no throughput,
pacing or zero-copy result.

The Rust SDK supplies the same slot and lease logic on Linux. Its
Linux reader uses a size-sealed file. Linux production still uses its
existing buffers. Neither the independent C handoff nor untrusted client
admission is qualified here. The Mini logs live under
`~/.local/state/sophia-mini/session-ring-1957206ed/evidence/`.

### Paced streaming on the authenticated ring

This is a headless 640 × 360 BGRA run on one directly supervised child.
The first attachment still checks the eight-frame ring and Tversion.
The fresh attachment warms up with 30 frames, then measures 60 frames
per requested second. Use the disposable SDK import at `4cd7aa9c1`
described above. Run these separately with no competing benchmark.

```sh
tools/darwin/run session-stream-check
tools/darwin/run session-stream 60
tools/darwin/run session-stream 10 --slow
tools/darwin/run session-stream-guest 60
```

The default duration is 60 seconds on the host. The guest command
defaults to a short pair of three-second runs. With 60 requested
seconds it runs the same 3,600 frames and 600-frame slow test as the
host. The accepted range is 1 to 120 seconds. A late wake advances to
the latest due slot. A one-shot kqueue timer uses the same monotonic
origin throughout. There is no spin loop. Only one authenticated read
can be outstanding. A second publish before release must return
WouldBlock. The delayed consumer holds a reply for at least 50 ms every
30 frames. Skipped schedule slots count separately from late replies.

Each process measures its own CPU between warmup and final release.
Session includes its local Factotum thread. A fixed-size, write-once
report under the authenticated private root carries the producer's
counters only after the final acknowledgement. The public role
contracts are unchanged. CPU includes rendering, staging and kernel
copies, authentication, IPC and pixel probes. During timing the owner
checks a changing stamp, background and title bar. It compares both
retained images with full renders after child exit. The revocation,
stale offer, wrong epoch and child exit checks still apply.

FPS uses the elapsed time from the first to the last acknowledgement
and one fewer interval than frames. Latency and gap arrays report
median, p95, p99 and maximum in microseconds. Render-to-ack begins
before composition. Publish-to-ack begins after filling the slot.
Capture includes both authority checks and the pixel probe, excluding
the injected wait. The RSS arrays give resident bytes at start, end and
process lifetime peak. Shared pages can appear in both processes.

| Run | FPS | Producer CPU µs/frame | Session CPU µs/frame | Render-to-ack p99 ms | Skipped ticks | Late replies |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Mini, 3,600 frames | 59.999 | 784.64 | 807.71 | 2.024 | 0 | 0 |
| Guest, 3,600 frames | 59.996 | 930.23 | 1,997.64 | 3.909 | 0 | 0 |
| Mini, 20 stalls | 56.238 | 770.54 | 759.14 | 55.979 | 40 | 20 |
| Guest, 20 stalls | 56.132 | 1,008.42 | 2,165.96 | 60.064 | 41 | 23 |

The Mini's producer and owner each used under 0.81 ms of CPU per
frame in the 60-second run. Their peak resident sizes were 5.89 MiB
and 8.19 MiB. The short timer comparison alternated ordinary sleep,
one-shot timer, one-shot timer and ordinary sleep. The Mini's p99 gap
was 23.70 and 24.12 ms with ordinary sleep and 17.70 and 17.25 ms
with the one-shot timer. Two short runs per timer provide no basis for
a CPU savings claim.

The endpoints are acknowledgements. No display, present fence, scanout
or input latency was measured. The guest results include virtualization.
These runs cover this fixture and size only. The Mini evidence is in
`~/.local/state/sophia-mini/session-stream-3f8176ed9/evidence/`.

### Rendering directly into the registered producer slot

Use the same disposable SDK import as the [paced stream](#paced-streaming-on-the-authenticated-ring).
The status-only, eight-frame ring and snapshot controls retain their
original rendering path. The paced diagnostic chooses direct fill on
the second authenticated attachment unless a comparison option is given.

```sh
tools/darwin/run session-stream 60
tools/darwin/run session-stream 10 --slow
tools/darwin/run session-stream-guest 60
tools/darwin/run session-stream 4 --reference --profile
tools/darwin/run session-stream 4 --staged --profile
tools/darwin/run session-stream 4 --direct --profile
```

All three modes use the same scene and authenticated ring. Reference
runs the original CPU compositor, including its exact nonzero count,
allocates an owned frame and copies it into the slot. Staged draws the
opaque rectangles into reusable scratch space and copies the result.
Direct borrows the SDK slot, paints into it and publishes only after
successful completion. The last two modes share a painter that requires
an exact, tightly packed destination, an opaque full-frame base and
only opaque solid rectangles. It rejects unsupported lists before
writing any bytes. The diagnostic has no use for the exact nonzero
count. The producer fills the full image every time, even on slot reuse.

CPU figures below are means of four 240-frame Mini runs per path with
profiling disabled. The order was reference, staged, direct, direct,
staged, reference, staged, direct, reference, reference, direct, staged.
All twelve completed without skips or late acknowledgements.

| Producer path | Producer µs/frame | Session µs/frame | Combined µs/frame |
| --- | ---: | ---: | ---: |
| Reference | 770.25 | 784.37 | 1,554.62 |
| Staged | 357.14 | 797.03 | 1,154.17 |
| Direct | 246.06 | 764.73 | 1,010.79 |

Direct used 35.0% less combined CPU than reference and 12.4% less
than staged. These are short comparisons for a single size and scene.
The reference comparison also changes allocation, rasterization and
metrics work. Only staged versus direct keeps the painter constant.

A separate four-second direct profile measured 122.5 µs/frame drawing
and 9.2 µs/frame in slot acquisition and publication. Session spent
494.6 µs/frame in SDK capture including the private copy and generation
checks. The two surrounding authority checks took 36.0 µs combined
and pixel probes took 3.1 µs. The remaining 232.0 µs of Session CPU
includes the 9P service, event loop, other policy work and measurement
overhead. These are process CPU measurements. The existing capture
latency in the stream report also includes policy and probes.

| 3,600 frames | FPS | Producer CPU µs/frame | Session CPU µs/frame | Render-to-ack p99 ms | Skipped ticks | Late replies |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Mini | 59.999 | 254.94 | 776.77 | 1.429 | 0 | 0 |
| PureDarwin guest | 59.995 | 342.25 | 1,992.38 | 3.219 | 0 | 0 |

Both longer runs retained the pre- and post-capture authority checks,
the SDK generation checks, the private receiver lease, the original
full-image reference checks during warmup and after exit, and one
outstanding read. In a separate slow test each host withheld 20 replies
for at least 50 ms. This fixture measures CPU delivery to acknowledgement.
It does not exercise a GPU, native windows or display pacing. See
`~/.local/state/sophia-mini/session-direct-45845965f/evidence/` on the Mini.

### A separate calculator on the private endpoint

On 26 December 2026 UTC the Mini and the headless PureDarwin guest ran
the same pair of ARM64 executables from `d946b579f`. The isolated ring
build uses the disposable import of Rust SDK `4cd7aa9c1` described above.
The ordinary 9P application root remains empty. This experiment uses
the private Session launcher and its Factotum connection.

~~~sh
tools/darwin/run session-app-check
tools/darwin/run session-calc '12+30='
tools/darwin/run session-app
tools/darwin/run session-app --iterations 100
tools/darwin/run session-app-guest
~~~

The runner builds the calculator first and supplies its SHA256 when
building Session. Session reads the companion from a fixed sibling path,
rejects a symlink or digest mismatch and writes the checked bytes into
its fresh mode-0700 endpoint directory. The launcher compares the device
and inode of that file with the open descriptor before calling
`posix_spawn`. The call takes a path. The build, account and directory
must stay trusted throughout launch. This pairing does not confine an
untrusted executable or defend against another process under that account.

The child receives only the role path, fixed mode, launch descriptor and
private Mach inbox send right, with standard streams reopened on
`/dev/null`. After attach the private `key` file yields a key and a
last-in-batch flag. The child must publish a matching offer and receive
its status reply before it can take another key. It checks that early
publication, duplicate reads, read-ahead and crossing the attachment
boundary without a new proof all fail. A fresh ring replaces the old
one on reattachment. Session checks the side channel around each SDK
capture and checks both retained images again after child exit.

The calculator accepts two to 64 keys. It evaluates integer operations
from left to right, truncates division toward zero and displays E on
division by zero or overflow beyond eight digits. C clears the error.
The default keys are `12+30=*7=/3=-21=`. At the reset the display reads
7 and the calculator still owes a multiplication by 42. The final display
reads 77. The separate readback program decodes the two retained BGRA
images. It has no access to the calculator state. No physical input,
public application files, window placement or GPU are involved.

All 100 Mini launches returned the same sequence of 16 accepted frames.
The descriptor count was unchanged across the run. The 16.31 seconds
of wall time include launch, descriptor inspection, two authentications,
hashing and teardown on every iteration. This is a lifecycle check.
The guest matched the two retained digests and the SHA256 over the
ordered 32-byte SHA256 digests of all 16 private frames,
`d00640edc5991302626b970f3276dfb1bdedb1cf6d5432dabc2b5764a1221c90`.
Six end-to-end tests passed on the Mini. The independent three-second
paced rectangle control delivered 180 frames at 59.999 FPS with no
skips or late replies.

### Darwin driver disconnect before commit

The separate 9P authority test at `d946b579f` returned `NotTargetable`
instead of `GrantEnded` after a disconnect. On a local Darwin socket
pair a zero-interest poll missed both close and write shutdown. With
read interest, the Mini reported IN for live queued data and IN plus
HUP for either end of input, even with data queued. Two additional
tests showed that a pending press could otherwise commit after the
sender stopped writing. These are confined test mailboxes.

At `2570505ae` the Darwin driver accepts only an idle peer or plain read
readiness and leaves incoming data for the next 9P turn. The Linux
RDHUP path is unchanged. The four focused cases passed 50 consecutive
times on the Mini. The same release test executable passed 33 wire
tests on each host. One independent SDK peer test stayed ignored.
The expanded Mini headless check passed 550 tests. See
`~/.local/state/sophia-mini/session-app-165988a40/evidence/` for the
initial failures, socket observations and both guest checks.

Separate scratch library checks passed for runtime, 9P authority and
X authority. Default Session and Session without default features
each reported 146 errors, including missing shell transport, broker
and Engine interfaces. The native-session build stopped in libudev
and libseat. The diagnostic does not supply those owners. The next
portability step is to separate the portable Session dependencies
from the Linux seat and display stack.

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

Later local test branches build on the image guards `06d4d3c50` (Rust)
and `97ebe1bbe` (C). The Mini passed 984 enabled Rust tests at
`1f083e6a6`, all-target Clippy and formatting. The C checks at
`b9b131790` passed, including 53 notification scenarios. The Darwin
build reports four excluded Linux descriptor fixtures. Positive
memfd, sealed image and packet transfer tests still require Linux.
A stream listener verified the Rust image adapter refused before
connecting. These revisions leave the Sophia pins untouched.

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
