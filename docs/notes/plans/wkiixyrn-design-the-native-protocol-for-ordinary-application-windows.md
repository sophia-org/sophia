---
id: wkiixyrn
date: 2026-12-23
kind: plan
status: proposed
tags: [plan, architecture, 9p, applications, t379]
---
# Design the native protocol for ordinary application windows

## Scope and exit

t379 is on the critical path after t364. This note inventories what the
native trials already provide and proposes answers to the five questions the
[frontend design](../../sophia-9p-authority.md#contract-and-acceptance-work)
leaves open. The shared pixel path and performance goals are agreed.
The mechanism and version 1 scope still need approval.

The exit is the design's own. A real independent client creates content,
responds to routed input, resizes, disconnects and reconnects through the
production owners. Negative controls establish namespace exclusion,
stale-identity refusal and resource retirement.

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

## Proposed answers

### 1. First content format

| Option | For | Against |
| --- | --- | --- |
| Pixel bytes written to a 9P file | No new channel | The October 18 decision made byte-only image producers unsupported |
| Sealed buffers on the image channel | Accepted contract, in both SDKs | A fresh buffer per frame; shell revision 10 retired it for shells |
| Pixel ring on the image channel | The shell copies pixels at acceptance | Each host must prevent the application from changing or shrinking the source during reads (t377, t378) |
| DMA-BUF | May avoid a CPU copy | Requires synchronization and custody checks. Coordinate with t339 and t304 |
| Drawing commands | Small frames | The draw class is not approved |

Keep the format open. Performance, CPU per frame and security take
priority. Session must never read storage the application can still
change or shrink. A read-only handle in Session cannot rule out other
writable mappings. Require a separate application image grant and
bounded charges for sources, slots and retained images. Only compare
paths that preserve custody through use and release.

Compare these options at 1920 × 1080 and 3840 × 2160.

- A [pixel ring](../../sophia-owned-ring.md) with a copy at acceptance.
  The shell pixel ring stays mutable during ingestion. An application
  variant must exclude producer writes and shrinking before Session
  reads the source. Generation checks alone cannot do that.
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
a reader has taken.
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

**Portability.** Qualify Linux first. For each port require parity with
Linux Sophia on the same hardware, booting each OS natively and running
the same workload with equivalent CPU accounting. Report the host's
own compositor separately as context. Measure every extra copy,
allocation or round trip from a [host substitution](../investigations/xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md)
and state what would remove it. A VM can establish correctness. A port
remains unqualified for performance until measured on hardware.

### 2. Required 9P operations

**Recommendation:** the [existing profile](../../sophia-9p-profile.md) and no
new operation. One authenticated connection per application, as
`ApplicationExport` already binds it.

### 3. Object allocation

| Option | Against |
| --- | --- |
| Client creates a directory | The core refuses `Tmkdir` |
| Fixed numbered slots, as in the surface trial | A hard window limit in the wire format |
| Request record; Session allocates and a directory appears | None found |

**Recommendation:** the third. The client writes a create request to a
control file. Session allocates the surface and buffer identities, as it
does in the surface trial. The reply names a new directory under `windows/`
with an opaque name in the driver trial's form. A name is never reused, and
a retired window's fids are stale.

### 4. Input encoding

**Recommendation:** reuse the two record shapes that exist.

- Keys: the text trial's fields. Engine maps the key and schedules repeat,
  and the record carries both the evdev code and the keysym. That answers
  the keymap question without giving the application a keymap.
- Pointer: the driver trial's window-local logical pixels, extended with
  scroll, enter and leave.
- Text entry and composition: the text trial unchanged, as its own file.
- One event is outstanding until acknowledged, as in the trials.

Measure the CPU per frame and input latency of one acknowledgement
per event under both normal load and a stalled reader.
[Engine's `RoutedInputCoalescer`](../../../crates/sophia-engine/src/input/routed.rs)
already buffers routed motions by target surface. Check whether the
frontend can use it before delivery. Coalesce only consecutive unread
motions for one target and lease. Never overwrite an outstanding event.
Test a stalled acknowledgement, a target change, a focus change and
button and key transitions. Bound the queue and specify how to release
held input if the reader stalls.

### 5. Scope of version 1

**In:** toplevel windows; client CPU pixels with damage; resize with
acknowledgement; close; focus; keyboard, pointer and text; presentation
outcomes; title and class as metadata candidates for the broker.

**Later, each with its own decision:** maximize, minimize and fullscreen
proposals; cursor images; popups and subsurfaces; DMA-BUF; selection and
drag through a portal; menus and status items through a shell role.

A toolkit such as PureDarwin's needs most of the later list. Version 1 is
sized for the acceptance client, not for a toolkit port.

## Steps after the decision

1. Draft the file contract and link its record tables in the
   [frontend design](../../sophia-9p-authority.md).
2. Establish the shell checks, prototype replacement and measure the
   content formats before choosing one. Record the workload, cost and
   custody result for each candidate.
3. Build the export in `crates/sophia-9p-authority` beside the trials, with
   device-free tests in the crate's `tests/`.
4. Write the independent client in C and in Rust against the SDKs.
5. Agree on Session integration after t364.
6. Run the acceptance and its negative controls on an installed build.

## Decisions for niltempus

1. Which content paths meet the custody requirement and perform best
   at both application sizes? Defer selection until measured.
2. How should the image channel authenticate the application grant?
   Should the authority carry owned bytes or an accepted buffer reference?
3. Allocation by request record with Session-assigned names?
4. Input: the text and driver record shapes, with motion coalescing?
5. Is the version 1 scope right, in particular leaving popups out?

## Not examined

The frame records of the desktop trial, the pixel ring's cost per frame for
application-sized windows, and how the X authority reports presentation
outcomes to its clients. Portability of the pixel ring is tracked by
t377 and t378.
