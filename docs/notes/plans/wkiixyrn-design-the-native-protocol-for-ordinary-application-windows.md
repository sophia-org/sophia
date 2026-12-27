---
id: wkiixyrn
date: 2026-12-23
kind: plan
status: proposed
tags: [plan, architecture, 9p, applications, t379]
---
# Design the native protocol for ordinary application windows

## Scope and exit

The keyboard part of t379 depends on [shared seat state](#t386). The
window lifecycle and pixel measurements can proceed independently.

t379 follows t364. On 2026-12-23 niltempus approved Session-assigned
window identities, raw key codes with a stated keymap and a top-level
window scope for version 1. The shared pixel path and performance goals
stand. Measure before choosing a format. The
[frontend design](../../sophia-9p-authority.md#contract-and-acceptance-work)
owns the contract. On 2026-12-24 niltempus chose XKB keymap text,
modifier state on key and button records and separate unacknowledged
motion and scroll cells. See the [input decisions](../investigations/ks8kqzcr-how-puredarwin-applications-would-reach-sophia.md#t379)
for the focus boundary and outstanding measurements.

t379 closed on 2026-12-26 with [a smaller exit](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t379).
What follows is the whole design's, and t469 carries it on.

The exit is the design's own. A real independent client creates content,
responds to routed input, resizes, disconnects and reconnects through the
production owners. Negative controls establish namespace exclusion,
stale-identity refusal and resource retirement.

On 2026-12-26 niltempus added: "t379 should also be portable and cross
platoform". Portability is therefore in scope and in the exit. What that asks
of each host is under [Portability](#portability), and the exit on the
[critical path](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t379)
carries it.

The trial inventory is from `b0e3b7078`. The later design review used
source at `fa5fd6ed5`. The comparisons below are planned measurements.

## What exists

| Piece | What it provides | Limit |
| --- | --- | --- |
| `ApplicationExport`, `crates/sophia-9p-authority/src/lib.rs` | One root per admitted connection, epochs that are never reused, stale fids after revocation | The root is empty |
| [Surface trial](../../native-surface-files.md) | A witness requests a window, Session allocates the surface and buffer identities, the frontend emits the same transaction batch records the X authority uses | Two fixed slots, solid fills painted by the owner, at most 1280 by 720, no resize, synthetic input only |
| [Text trial](../../native-text-files.md) | Physical keys to a focused editor with evdev keycode, keysym and modifiers; Engine maps keys and schedules repeat; composition by a separate method; a lease per focus | Opt-in, preassigned connections, simulated presentation |
| [Driver trial](../../sophia-driver-files.md) | Key, button and motion records in window-local logical pixels; opaque 16-digit window names that are never reused | Synthetic input into a disposable target |
| [Semantics trial](../../native-semantics-files.md) | One application-supplied toggle with separate read and activate rights | One toggle |
| [Desktop trial](../../sophia-desktop-files.md) | One approved text transfer of at most 4096 bytes in one direction | Text only, one value |
| [Image channel](../../sophia-image-channel.md) and [pixel ring](../../sophia-owned-ring.md) | Client pixels without copying through 9P. Shell revision 10 uses pixel rings for CPU uploads. Lock revision 2 uses sealed buffers | Admitted for shell and lock roles only |
| `sophia_protocol::authority` | CPU buffer snapshots and patches, DMA-BUF and fence registrations, routed input with delivery receipts, cursor images, pointer grabs, metadata candidates | Records only; each authority brings its own protocol |

The shared core refuses `Tmkdir`, `Tlcreate` and `Tunlinkat`
([shell files](../../sophia-shell-files.md#resource-staging-without-client-created-files)),
so a client can never name a new file.

## What an application needs

The needs are those of PureDarwin's display interface, recorded in the
[investigation](../investigations/ks8kqzcr-how-puredarwin-applications-would-reach-sophia.md#t379).

| Need | Status |
| --- | --- |
| Create and close a window | Partly: the surface trial, two fixed slots |
| Client-drawn CPU pixels with damage | Missing for applications; Engine records and the image channel exist |
| Resize and its acknowledgement | Missing |
| Physical keyboard and text | Partly: the text trial |
| Physical pointer, scroll, enter and leave | Missing; the driver trial fixes a record shape |
| Presentation outcomes | Missing in the files; Engine reports them to authorities |
| Maximize, minimize, fullscreen proposals | Missing |
| Cursor image | Missing in the files; an authority record exists |
| GPU buffers | Missing; t339 and t304 own DMA-BUF for the shell |
| Subsurfaces and popups | Missing |
| Selection and drag by MIME type | Missing; must cross a portal |
| Menus, status items, recent items | Missing; belong with a shell role |

## One pixel path for native 9P clients

The goal is one implementation for receiving, validating, taking custody
of and releasing pixels from applications, the shell and the lock provider.
Each role keeps its own grant, identities, limits and memory charges.
Keep [lock capacity](../../sophia-image-channel.md#budget-fairness-and-failure-invariants)
reserved. Coverage and unlock must progress even when a window stalls,
floods the queue or exhausts its budget. Keep the lock provider's sealed
source requirement until a replacement proves the same guarantees.

Apply the [shell invariants](4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md#contracts-that-every-candidate-must-retain).
Recheck authority at admission and service. Limit work per turn and
preserve deadlines across wakes. Test cancellation, starvation, lost
wakes and idle polling. A faster path must keep these checks.

Start with applications. Keep placement separate. The WM places a window,
while Session places a panel or a lock image on an output. Application
updates must still cross the [authority boundary](../../sophia-9p-authority.md#the-authority-contract)
as `sophia_protocol::authority` records. Compare an owned CPU update
against a record carrying a reference to an accepted buffer and its
damage. Specify identity, lifetime and release for the reference.
A window must present its own application grant.

Before changing shared code, automate the existing shell workload and
check pixel correctness, settlement, idle cost and CPU per frame. Add
a busy window and a stalled window beside a panel. Measure input latency
and panel delivery under both loads. Migrate the shell and lock provider
separately once their own checks pass.

A **pixel ring** carries image slots. A [control ring](../decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md)
carries local 9P traffic on qualified hosts. This terminology leaves wire
values and saved measurement formats intact.

## Decisions and open questions

### 1. First content format

| Option | For | Against |
| --- | --- | --- |
| Pixel bytes written to a 9P file | No new channel | The October 18 decision made byte-only image producers unsupported |
| Sealed buffers on the image channel | Accepted contract, in both SDKs | A fresh buffer per frame; shell revision 10 retired it for shells |
| Pixel ring on the image channel | The shell copies pixels at acceptance | Each host must prove that the application cannot shrink the source or make a read of it fault (t377, t378) |
| DMA-BUF | May avoid a CPU copy | Requires synchronization and custody checks. Coordinate with t339 and t304 |
| Drawing commands | Small frames | The draw class is not approved |

On 2026-12-26 niltempus chose the pixel ring on the image channel, with
one copy at acceptance, as the first content format. The earlier
decisions point the same way: byte-only producers are unsupported, the
shell retired a sealed buffer per frame for its cost, DMA-BUF was
measured and not adopted (t339), and one pixel path is wanted for all
native roles. Two conditions hold. An application gets its own image
grant and limits, never the shell's. A host offers the ring only after
its source policy is proved: Linux requires the grow and shrink seals,
FreeBSD is t377 and Darwin is t378. The ring does not authenticate
pixels; a racing writer can spoil only its own picture. Slot limits and
copy cost at the two sizes below are measured before they are fixed,
as the first implementation step. The byte layout follows the ring's,
with the format field kept.

Performance, CPU per frame and security take
priority. What Session may rely on is fixed by the
[shared memory decision](../decisions/mywfw51i-give-shared-pixel-memory-one-contract-with-a-storage-guarantee-proved-on-each-host.md)
of 2026-12-26, strict reading: the application can never make
Session's read of the source fault or block, so the source cannot
shrink while Session can read it; header fields are sampled once into
private memory; pixels are copied once at acceptance; the application
may write at any time, and the generation check is not a security
boundary. This replaces an earlier sentence here that forbade reading
storage the application could still change. A host that has proved
nothing gets no ring. Require a separate application image grant and
bounded charges for sources, slots and retained images. Only compare
paths that preserve custody through use and release.

Compare these options at the sizes of the
[method](#measurement-method-frozen-2026-12-24).

- A [pixel ring](../../sophia-owned-ring.md) with a copy at acceptance.
  The pixel ring stays mutable during ingestion, for applications as
  for the shell. Shrinking must be excluded before Session reads the
  source. Generation checks cannot do that, and are kept only to detect
  an honest producer caught mid-write.
- A sealed buffer that Session maps without a copy. Include allocation,
  sealing, transfer, validation and retirement in the cost.
- DMA-BUF for GPU clients, subject to the same custody requirement
  and the [renderer import boundary](../../renderer-import-boundary.md).
  Include synchronization and release costs. A GPU completion fence
  alone cannot exclude later writes.

A shell slot is limited to 4 MiB. The current offer requires the full
tightly packed BGRA image to fit. That takes 8,294,400 bytes at 1080p
and 33,177,600 at 4K. A small damage region alone cannot satisfy the
limit. The [earlier comparison](4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md)
used a 1920 × 512 strip and changed the producer path. It cannot
predict Session copy cost for either size.

#### When the producer outruns the display

When the queue fills, test replacing the oldest **unread** offer before
copying it. Supersede only within the same live window, grant, size and
configuration. Never skip a resize acknowledgement or reclaim a slot
a reader has taken. The [rule on pacing](#5-scope-of-version-1) was
changed for accepted frames on 2026-12-26.
If the new offer is invalid, keep the last valid image.

For example, if one frame changes the left edge and the next changes
the right, the displayed result must include both changes. Accumulate
damage from the last accepted baseline. Copy the union only if the
new source contains all those pixels. Otherwise process the intervening
patches in order or require a complete image. Test this with disjoint
patches, a resize between offers and a refused replacement.

For each admitted offer, record one final outcome, including supersession,
before the matching `SlotReleased`. Reuse a source only after its last
reader finishes. Keep the accepted image charged until its last consumer
releases it. Session keeps one private record of outstanding loans per
window and generation. Use it on resize, close, disconnect and revocation.
Reject stale, duplicate and wrong-window returns. A reused name or slot
must never let a late completion release a replacement.

Bound queued and reader-held slots independently per window and charge
them against the role budget. Size the source pool for queued slots,
reader-held slots, slots being drawn and any retained source history.
With one of each of the first three and no history, three 4K BGRA slots
cost 99,532,800 bytes before Session's copies. Derive the count at
admission. Test that one blocked reader cannot consume another window's
reservation.

These are design experiments drawn from iceoryx2 at
`013dc1447`. See its `safely_overflowing_index_queue.rs`, the sender
and receiver in `iceoryx2-cal/src/zero_copy_connection/common.rs` and
`required_amount_of_samples_per_data_segment` in `publish_subscribe.rs`.
Keep custody checks and the loan record inside Session. Use these
ideas without importing the library or trusting client bookkeeping.

Read on 2026-12-24 at the same revision, by reading only:

- On overflow the oldest unread sample returns to the sender from the
  push itself. One compare-exchange on the read position decides
  whether sender or receiver takes it
  (`safely_overflowing_index_queue.rs:327-394`).
- The return queue holds `buffer_size + max_borrowed_samples + 1`
  entries and fails with `RetrieveBufferFull` when full
  (`zero_copy_connection/common.rs:389-391, 1057-1060`). The error
  `UsedChunkListFull` is declared and never produced.
- Both queues, their positions, the loan bitset and the sample size sit
  in one storage that both processes write (`common.rs:208-216`). The
  sender checks the segment id and a double return in release builds.
  The offset range and alignment are `debug_assert` only
  (`common.rs:841-873`). The receiver checks no bounds on an offset it
  is given (`resizable_shared_memory/dynamic.rs:405`). This is why the
  library cannot face an untrusted application.
- Memory grows by adding a segment. A reference is 64 bits: 8 for the
  segment and 56 for the offset. Segment numbers are never reused and
  stop at 254 (`pointer_offset.rs`, `dynamic.rs:54, 657-664`).
- A connection opens only if the crate version and every setting are
  equal. Nothing is negotiated, and nothing authenticates the peer
  beyond file permissions (`common.rs:465-510`,
  `dynamic_storage/posix_shared_memory.rs:80-87, 293, 381`).

A second pass on 2026-12-24 read the drain, the permissions and the
platform layer at `7c8439429`, whose cited files equal `013dc1447`:

- The sender drains its whole return queue on every loan and every send
  (`iceoryx2/src/port/details/sender.rs:400-523`). The queue's capacity
  therefore suffices between honest peers. It overflows only if the
  receiver returns a sample twice or one it never held, which `release`
  does not check (`zero_copy_connection/common.rs:1041-1061`); the
  sample then leaks. An idle sender reclaims nothing, even from a dead
  receiver. Session must refuse a double release and must release on
  its own schedule, whatever the application does.
- A loan from an empty pool fails at once. Only a send without overflow
  can block, and that wait has no timeout (`common.rs:767-806`).
- Shared objects are owner-only files with predictable names in
  `/dev/shm` and `/tmp`. Nothing checks ownership or peer credentials,
  nothing is sealed, and a domain is only a name prefix. A reader maps
  payload memory read-only, but any process of the same user can reopen
  it for writing (`dynamic_storage/posix_shared_memory.rs:80-83`,
  `port/details/data_segment.rs:271`). `FAQ.md:275-283` says access
  rights management is not implemented. `ROADMAP.md` lists identity and
  access management, `memfd`, `eventfd` and dmabuf as not done.
- A listener is woken by one byte on a Unix datagram socket found by
  path, on every platform (`event/recommended.rs:15`). Waiting on
  several sources uses epoll on Linux and `select` elsewhere
  (`reactor/recommended.rs:16-20`). No kqueue or futex path exists. On
  macOS an unnamed semaphore is emulated by polling every 1 to 2 ms
  (`iceoryx2-pal/posix/src/macos/semaphore.rs`), and shared memory needs
  a name-translation file in `/tmp`. FreeBSD needs a marker file too.
  This layer is no model for t377 or t378.
- `README.md:84-136` rates Linux, FreeBSD, macOS and Windows tier 2 and
  nothing tier 1. Its published latency is about 92 to 99 ns from 64
  bytes to 4 MiB on an i7-13700H. That is a busy-wait handoff of a
  reference: the receiver does not touch the payload and nothing
  sleeps. It records no wake-up latency. It is a floor for a handoff,
  not a figure for a frame.
- An event deadline is advisory. The notifier learns of a miss after it
  has delivered (`port/notifier.rs:718-754`).

Not read: the lock-free queue internals, the release path of a
still-referenced old segment, and the Windows and QNX backends.

#### Performance gates

On Linux, compare every eligible path with a native Wayland toplevel on
**niri** at both sizes. Repeat on crunch and a slower machine. Match
the fill, damage, buffer count and lifetime, output mode, scale and
delivered rate within each comparison. Keep CPU and GPU producers in
separate rows. Report an unmatched run as inconclusive. Freeze the method,
minimum frame count, uncertainty rule and any numerical limits with
niltempus before scoring. No performance limit has been chosen.

- Test idle, bursts, steady redraw and overproduction with full images
  and small changes. Compare full and damage-only copies. Under overload
  switch supersession on and off at the same offered rate. Count offers,
  replacements, copies, bytes, presented frames and missed refreshes.
  Check pixels against ordered playback.
- Measure application and server CPU separately and together per
  presented frame. On Linux use process totals from `/proc/PID/stat`
  for both stacks. Record every included PID and start time, exclusions
  and sampling interval. Reject unexplained process changes. Report idle
  CPU per second, peak memory, wakeups and service turns per frame.
  Count control traffic, validation, copies, release and retirement.
- Report achieved frame intervals and latency from fill start to
  presentation, with submission to presentation separately. Name the
  completion signal on each stack and keep the distributions separate.
  Use comparable builds. Confirm any CPU saving with the expected change
  in work and repeatable accounting bounds.

Reuse the [shell measurement rules](mvbubiv9-reduce-shell-9p-allocation-overhead-against-the-paired-ipc-baseline.md),
[matched CPU workloads](../investigations/iq4zf50w-how-do-we-compare-sophia-xlibre-and-niri-with-matched-pixel-producers.md)
and [GPU comparison criteria](../investigations/nb3mgbwc-what-must-match-before-comparing-gpu-buffers-across-sophia-niri-and-xlibre.md).
`wmbench/external-bar` at `51488da` supplies fill and Wayland feedback
code. Its panel client needs a toplevel workload. Earlier panel ratios
cannot qualify an application or the current default build.

**Performance of a port.** Qualify Linux first. This order is for the
performance comparison only. It does not hold back the protocol or its
tests on other hosts, which [Portability](#portability) covers. For each
port require parity with Linux Sophia on the same hardware, booting each OS
natively and running the same workload with equivalent CPU accounting.
Report the host's own compositor separately as context. Measure every
extra copy, allocation or round trip from a [host substitution](../investigations/xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md)
and state what would remove it. A VM can establish correctness. A port
remains unqualified for performance until measured on hardware.

#### Portability

This is how the work reads niltempus's sentence in the
[scope](#scope-and-exit). It is not in niltempus's words.

- The protocol, the C and Rust client libraries and Session's side of the
  protocol name no operating system. Only the host layer does.
- Each part lands with its tests run on Linux, FreeBSD, macOS and PureDarwin.
  Where a host has no Sophia display they run without one.
- NetBSD and OpenBSD join when their guests exist (t451). For DragonFly and
  Redox, no design choice may shut them out, and each gap is written down.
- A host without a proved pixel path runs all the rest, and refuses images. By
  the [pixel memory contract](../../sophia-shared-pixel-memory.md#9-versioning-and-negotiation)
  Session refuses Create there, because a window needs an accepted frame. Tests
  of windows, input and focus on such a host use a private test producer.
- A Sophia display on another host is not implied.

#### Measurement method, frozen 2026-12-24

niltempus froze the quantities and both pass rules below on 2026-12-24,
before any run. A change to either after a scored run makes that run an
observation. On 2026-12-26, still before any scored run, niltempus approved
2560x1440 instead of 3840x2160 for the real screen, because there is no 4K
monitor here. The method reuses the panel work on crunch
([iq4zf50w](../investigations/iq4zf50w-how-do-we-compare-sophia-xlibre-and-niri-with-matched-pixel-producers.md),
[4rifczhw](4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md))
and its sampler in `~/dev/niltempus/tools/cpu-window`.

| Quantity | Frozen value |
| --- | --- |
| Sizes | 1920x1080 and 2560x1440 on a real screen. 3840x2160 in software only: it can show that 4K works, never its speed |
| Output | One output, scale 1, variable refresh off, others off, at its native rate |
| Baseline | niri 26.04 with an `xdg_toplevel` client on `wl_shm` and `wp_presentation` |
| Candidates | Pixel ring with copy at acceptance, and a sealed buffer mapped without copy. DMA-BUF in separate GPU rows |
| Buffers | Three on each stack |
| Fill | `shade_mod128_a255`, from the same `fill.c` on each stack |
| Workloads | Idle. Steady full-frame redraw at the refresh rate. One 64x64 change per frame. Overproduction at twice the rate with supersession on and off |
| Window | 120 warm-up frames, then 2,000 intervals between kernel page-flip completions |
| CPU | `cpuwin.py`, application and server separately and together |
| Blocks | Six balanced same-boot blocks per comparison. Twelve where an interval contains zero and the decision depends on it |
| Statistics | Mean and paired 95% interval of CPU per presented frame. Fill start to presentation and submission to presentation at p50, p95 and p99, one distribution per completion signal |

Rules carried from the panel work:

- A single run is a stage observation, never a bound.
- The sampler resolves 20 microseconds per frame per process.
  Differences under about 40 microseconds combined do not separate.
- An interval that contains zero shows neither a saving nor equality.
- Absolute cost never transfers between machines.
- An unmatched run is inconclusive.
- A window on the 1 Hz fake Present clock is excluded from latency.

Pass rules:

- One candidate beats another when the paired interval of CPU per
  presented frame excludes zero and p99 from fill start to presentation
  rises by at most 50 microseconds. The panel work promoted on this
  rule. When CPU does not separate them, the candidate with the
  stronger custody property wins.
- A candidate is acceptable against niri when the upper end of the
  paired interval, Sophia minus niri, is at most 10% of niri's mean,
  for application and server together, at each size and workload.

Machines: crunch first, then the x13 with the same frozen method before
a path is accepted. bean-void cannot run it. It is Void under WSL2,
with no kernel mode setting, so it has no page-flip completions to
bound the window and no fixed refresh.

The [toplevel reference client](../investigations/iq4zf50w-how-do-we-compare-sophia-xlibre-and-niri-with-matched-pixel-producers.md#application-reference-client-on-december-24)
passed short headless protocol checks at both sizes. Use the strict
`wl-app` build on niri. Count kernel presentation intervals separately
from submissions, especially when overproducing.

What remains before a scored run:

- An application producer. `ApplicationExport` has an empty root, the
  surface trial paints solid fills up to 1280x720, and the image
  channel admits the shell and lock only.
- A pixel ring slot above the shell's 4 MiB. A 1080p frame is 8.3 MB
  and a 4K frame 33.2 MB.
- An application plan for the sampler. `cpuplan.py` expects a panel
  descriptor and heights of 24 or 512. Bind the application, server
  and presentation window to the same run before comparing CPU.
- Test sessions on the x13, which t343 defers.

Panel figures for scale only, in microseconds per presented frame at
1920x24: Sophia 324.80 against niri 299.35 at 60 Hz on 2026-12-16, a
paired gap of 25.45 (11.93 to 38.97). They cannot qualify an
application.
### 2. Required 9P operations

Use the [existing profile](../../sophia-9p-profile.md). On 2026-12-24
niltempus chose the [launch authentication](../../factotum-launch-authentication.md)
used by the WM and shell. A Session-launched application discovers
its endpoint through [namespace discovery](../../namespace-discovery.md)
and attaches with a verified afid. Refuse an attach without one.
A handed socket pair is a test fixture only.

Use one authenticated connection per application. Session still needs
to wire `ApplicationExport` to the [t317 attach and custody model](jsschoen-converge-public-roles-on-one-9p-core.md#t317).
[t384](#t384) covers programs launched by other applications.

### 3. Object allocation

| Option | Against |
| --- | --- |
| Client creates a directory | The core refuses `Tmkdir` |
| Fixed numbered slots, as in the surface trial | A hard window limit in the wire format |
| Request record; Session allocates and a directory appears | None found |

**Accepted direction.** The application requests a window. Session
allocates its identity. The proposed file API accepts a create record
and returns an opaque name under `windows/`. Retiring a window makes
its fids stale. A reconnect cannot revive the old name.

### 4. Input encoding

**Accepted direction.** Deliver raw key codes and identify the keymap
that interprets them. Applications must not have to guess the layout.

**Proposed rules for review**

- Deliver the routed evdev code, direction and keymap generation.
  Publish the keymap before its first event. Cancel held keys before
  changing maps. Keep composition separate from key transitions.
- Route presses to the committed focus. Complete cancellation for the
  old focus before routing to the new one. Never transfer old releases.
- Let Engine schedule repeat for eligible held keys. Mark repeats and
  stop on release, focus loss, cancellation or revocation.
- Send pointer enter, motion, button, scroll and leave in window-local
  logical coordinates. Keep a drag bound to its press target through
  release or cancellation.
- Cancel held input on lock, lost authority, window retirement or a
  stalled reader. Clear producer state even if the client cannot read
  cancellation. Reconnection starts without held input or replay.
- Begin with one outstanding transition until acknowledgement.

**Accepted on 2026-12-24.** Use XKB keymap text with an explicit
format field. Include the modifier mask with each key and button
record. Do not disclose ordinary keys already held at focus entry
or send their later releases. For each pointer lease, replace unread
motion in one cell and accumulate scroll in another. Deliver pending
values before a subsequent transition. Neither cell requires an
acknowledgement.

Measure CPU per frame and input latency under normal load and with a
stalled reader. Include queue limits, acknowledgement deadlines and
the effect of reading several records at once.
[Engine's `RoutedInputCoalescer`](../../../crates/sophia-engine/src/input/routed.rs)
already buffers routed motions by target surface. Check whether the
frontend can use it before delivery. Coalesce only consecutive unread
motions for one target and lease. Never overwrite an outstanding event.
Test a stalled acknowledgement, a target change, a focus change and
button and key transitions. Bound the queue and specify how to release
held input if the reader stalls.

### 5. Scope of version 1

Version 1 covers top-level windows with content, resize, focus and close.
On 2026-12-24 niltempus approved these window rules.

- **Pacing.** Offers need no permit. For the same size and configuration,
  a newer frame supersedes an unread older offer. Report that outcome
  for the older offer. Never skip a frame that answers a Configure.
  **Changed on 2026-12-26 by niltempus:** Session may drop the first
  frame for an older Configure once a frame that answers a newer one is
  accepted, and only if Engine has not used it. The
  [pixel memory contract](../../sophia-shared-pixel-memory.md#the-first-answer-to-a-configure)
  has the rule.
- **Size.** Create may suggest initial geometry through
  `SurfacePresentationIntent.geometry`. The WM decides and issues
  Configure. Later on December 24 niltempus deferred application
  resize requests. Version 1 refuses `RequestSize` (kind 9) with
  `EINVAL`. A later version needs an advisory request carrying the
  surface, size and generation and a corresponding WM snapshot field.
- **Labels.** Keep untrusted class and title private to the frontend.
  Limit the title to 128 bytes. Admission establishes identity. Emit
  at most one label in `AuthorityClientMetadataCandidate` according
  to the broker's disclosure rule. Use title for `Full`, class for
  `ClassOnly` and no label for `None`. The WM receives neither string.
  Under `Full`, use the class when the title is empty.

The same decision sets two interface rules.

- Bound unread outcomes by the number of sources admitted for that
  window. Use no separate limit. Report supersession when replacing an
  offer. A source cannot be reused until its release has been read.
- Put the contract version in the file name. Serve one file per
  supported version without negotiating versions. Reserved flags
  must be zero.

On 2026-12-24 niltempus chose starting values for measurement. Use
three sources per window, 32 windows per application, one label change
per window per 100 ms and 16 pending transitions per window with a
two-second deadline. Measure these limits and record sizes. The
[first content format](#1-first-content-format) was chosen on 2026-12-26.

Support different languages and alternative keyboard layouts. Report
the active XKB group in Focus and send a Layout transition on change.
Modifier bit 5 is Num Lock, bit 6 is Level 3 and bit 7 is Level 5.

Use the [frozen measurement method](#measurement-method-frozen-2026-12-24)
from `acd684483` on crunch first, then on x13. Disposable Sophia and
niri measurements over SSH on x13
are authorized only while the machine is idle. Check for an active
user first and never interrupt a session.

Defer child windows, popups, cursor images, clipboard, drag and drop
and menus. A drag within one window grants no cross-application transfer.
Maximize, minimize, fullscreen and status items also remain outside the
initial acceptance client.

## Steps after the decision

1. Draft the file contract and link its record tables in the
   [frontend design](../../sophia-9p-authority.md). A
   [first draft](../../native-application-files.md) is open for review.
2. Establish the shell checks, prototype replacement and measure the
   content formats before choosing one. Record the workload, cost and
   custody result for each candidate.
3. Build the export in `crates/sophia-9p-authority` beside the trials, with
   device-free tests in the crate's `tests/`. Run them on each host that
   [Portability](#portability) names before a part lands.
4. Write the independent client in C and in Rust against the SDKs, and run
   both on the same hosts.
5. Agree on Session integration after t364.
6. Run the acceptance and its negative controls on an installed build.

## Open decisions

1. Which format meets the custody and performance goals at application
   sizes? Compare measured results before selecting it.
2. How should the image channel authenticate the application grant?
   Should the authority carry owned bytes or an accepted buffer reference?
3. Which queue bounds, acknowledgement deadline and read sizes
   satisfy the input tests? Cover a keymap change, focus transfer during
   repeat and cancellation during a drag.

## Examined on 2026-12-24

Read at `dea4c444b`. No build or run.

- **Desktop trial frame records.** [`frames-v1`](../../sophia-desktop-files.md#frames)
  is a reader of completed output, not a producer path. A 48-byte header
  pins the newest image: topology, scene epoch, output, a serial, width,
  height, stride and `XR24`. Pixels are read in pieces of at most 4096
  bytes at offset `(serial << 32) | index`, and a different serial gives
  `ESTALE`. It carries pixels through 9P, so it is no model for
  application content. Its pinned read fits small, rarely read data and
  the [draft contract](../../native-application-files.md#the-keymap)
  reuses it for the keymap.
- **Presentation outcomes in the X authority.** Session sends
  `AuthorityPresentRetirementClock` samples: a clock source, UST in
  microseconds, MSC and a `historical` flag
  (`crates/sophia-protocol/src/authority/present_clock.rs`). The
  authority routes them in
  `x11_socket/routing/registry/present_clock_completion.rs` and reports
  each retired presentation to its client as Present CompleteNotify
  with a mode of copy, flip, skip or suboptimal copy, then IdleNotify
  for the buffer. It answers with `AuthorityPresentCompleteRouteOutcome`.
  The draft's Outcome and Released records carry the same two facts.

## Plan 9 prior art, 2026-12-24

Read from the manual pages below. The 9front site refused automated
access, so `kbdfs(8)` came from an unofficial mirror of the 9front tree.

| Question | Plan 9 or 9front | Effect on the [draft](../../native-application-files.md) |
| --- | --- | --- |
| Key state at focus | Each `kbd` message, `k` for press and `K` for release, carries all keys currently down | Adopted for modifiers only. Held ordinary keys stay undisclosed |
| Key repeat | A separate `c` message resent at the repeat rate | Already a flag on the key record |
| Keymap | `kbmap`: text lines of layer, scancode and Unicode value over ten fixed layers | Confirms a table works but loses groups and compose. XKB text stays recommended |
| Window creation | Write `new` to `wctl`, or mount the window service with an attach specifier | The write form matches Create. The attach form is excluded |
| Resize and state | A `wctl` read returns the rectangle and state, and the next read blocks until they change. The mouse file sends `r` on resize | Matches Configure and Focus |
| Pointer motion | A mouse read returns current position, buttons and a millisecond stamp, and blocks until they change | Adopted: motion and scroll are single cells without Ack |
| Pixels | `draw(3)` carries image data as writes through 9P | Not taken. That path was rejected on per-frame cost |
| Authority | Any process in the namespace can open `wsys/<id>/` of another window. No revocation | Not taken |

Sources: [rio(4)](https://9p.io/magic/man2html/4/rio),
[mouse(3)](https://9p.io/magic/man2html/3/mouse),
[draw(3)](https://9p.io/magic/man2html/3/draw),
[kbdfs(8), unofficial mirror](https://raw.githubusercontent.com/m-soweli/9front/front/sys/man/8/kbdfs)
and plan9port's [drawfcall(3)](https://9fans.github.io/plan9port/man/man3/drawfcall.html),
whose window protocol is "intentionally undocumented and may change".

## Not examined

The pixel ring's cost per frame for application-sized windows. It needs
builds and stays unmeasured. Portability of the pixel ring is tracked by
t377 and t378. Drawterm, Inferno's window manager and the server test
harness in the Go library `dotwaffle/ninep` were not read.

## t386

### Keyboard layouts across frontends

The [keyboard review](../../native-application-files.md#what-the-keyboard-requirement-needs-first)
found that the X keymap exposes group zero and two levels. A refreshed
modifier mask alone cannot describe the active layout. This is a source
finding. No live layout change was tested.

Specify one keyboard state per seat and how the X frontend, native
applications, launcher and lock observe it. Check two languages, an
alternative layout, Level 3, group changes while a key is held and a
focus change during repeat. Verify that the keymap and group agree
across clients and that a new focus lease discloses no earlier keys.

#### Source review on 2026-12-24

At `63632cfcb`, Session's `live_session/input/routing/key.rs` updates the
launcher's text keyboard before shortcut handling. The X worker sees
routed events. `owner_loop/session_lock_phase.rs` creates a fresh lock
keyboard from the configuration. In the Engine, `SessionLockKeyboard::reset_keys`
creates another fresh XKB state. A language change while the launcher
owns input could therefore leave X or the lock using a different group.
This is a source finding. No login or password entry was tested.

Start with a two-layout fixture. Switch from US to German in the launcher,
enter lock and reset the keyboard. Compare the selected group and the
mapping of physical key 21 at each step. Check that neither a held Shift
nor an incomplete compose sequence crosses the boundary. Preserve the
existing single-layout case. Keep test strings synthetic.

The proposed seat owner counts each device's held keys, updates XKB only
on first press and final release, and releases the departing device's share
on removal. Capture the state before and after each transition. X event
state needs the former and native input needs the latter. Preserve both
through deferred focus changes. Check toggles with no focus, during
launcher capture and in consumed shortcuts. A replay must not advance the
seat twice. Keep compose state private to each input destination.

Test the X map and notifications separately with an independent reader.
The snapshot in `sophia-x-authority/src/keyboard.rs` reads only group
zero, levels zero and one. Check multi-group replies, AltGr and a pure
group change with unchanged modifiers. Native keymap publication and
Focus/Layout require a consistent seat snapshot even before the X wire
changes land.

#### Progress on 2026-12-26

- `SeatKeyboard` counts each device's keys and reports the state before
  and after a change. The launcher and the lock are built on it. Each
  keeps its own instance, so no key typed in the lock reaches the desktop.
- A keyboard that is unplugged releases its modifiers in the launcher and
  in the lock. A lost input source, as at a VT switch, releases them too.
  Before, a Shift held on an unplugged keyboard stayed down in both.
- The lock starts with the layout selected on the desktop and keeps it
  when the input source goes and returns.
- Each routed key carries the layout selected before it, also through a
  deferred focus change. The X frontend adopts it before the key, and
  states the group in bits 13 and 14 of every key and pointer event.
- X clients read every group and level: the map, the names, the core rows
  and a modifier map taken from the compiled keymap. StateNotify had its
  fields in the wrong bytes. It now has them where the protocol puts them,
  and names the group. A client is told of a change it missed before its
  next key. `tools/probes/x11_keymap.c` reads the server with libX11 and
  xkbcommon and finds no difference for five sets of layouts.
- With the plain US layout, two things change for X clients that translate
  through XKB, both to what other X servers do. Keypad digits follow Num
  Lock, and Caps Lock gives capitals.
- An X client hears a key once, through XI2 or core, as Xvfb sends it.
  Before, a client that selected only XI2 presses held up the next key for
  five seconds at each release.
- A guest with an emulated keyboard switches from US to German and locks.
  The password typed by key position unlocks it and a GTK client then reads
  German text, three runs of three. Without the lock's layout the password
  is refused, and without the layout on each key the text is wrong. No run
  used a physical keyboard.
- Not done: the native Focus and Layout records, which come with t379.
  The private input service does not follow the seat's layout. A client
  that asks for another group than the seat's is refused.

Two behaviours are kept as they were until they are decided. The lock
starts with Caps Lock and Num Lock off whatever the desktop has, and a
layout or lock key used in the lock is forgotten at unlock.

Open decisions include which layout and lock changes survive unlock,
how to indicate Caps Lock, whether Level 3 also invokes Alt shortcuts
and whether synthetic input changes seat state.
Keep the current unlock boundary and emergency bindings pending review.

## t384

### Applications launched by other applications

On 2026-12-24 niltempus chose a launch request to Session. The parent
requests a launch and Session gives the child a fresh admission.
The new launch must refuse the parent's connection as proof of a
child admission. This requirement applies to the launch operation.
[Launch authentication](../../factotum-launch-authentication.md)
does not prevent a cooperating parent from passing an existing
descriptor. That descriptor still represents the parent's rights.
See the [launch options](../investigations/t00in9om-how-a-program-started-by-another-application-gets-a-window.md).

Design how a program launched by an application such as a terminal
obtains its own native connection. This is outside version 1 of
[t379](../investigations/ks8kqzcr-how-puredarwin-applications-would-reach-sophia.md#t379).
Keep this separate from child windows within one application.

Trace discovery, launch custody, authentication and the new admission.
Specify which rights a launcher may request, who approves them and
what happens when either process exits, reconnects or loses access.
Show one terminal launch and the refusal of an unapproved launch,
a stale handoff and an attempt to reuse the parent's authority.
Record the design decision and the checks needed before implementation.
