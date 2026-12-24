---
id: wkiixyrn
date: 2026-12-23
kind: plan
status: proposed
tags: [plan, architecture, 9p, applications, t379]
---
# Design the native protocol for ordinary application windows

## Scope and exit

t379 follows t364. On 2026-12-23 niltempus approved Session-assigned
window identities, raw key codes with a stated keymap and a top-level
window scope for version 1. The shared pixel path and performance goals
stand. Measure before choosing a format. The
[frontend design](../../sophia-9p-authority.md#contract-and-acceptance-work)
owns the contract. On 2026-12-24 niltempus chose XKB keymap text,
modifier state on key and button records and separate unacknowledged
motion and scroll cells. See the [input decisions](../investigations/ks8kqzcr-how-puredarwin-applications-would-reach-sophia.md#t379)
for the focus boundary and outstanding measurements.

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

## Decisions and open questions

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
two-second deadline. Measure these limits and record sizes. Pixel
format remains open.

Support different languages and alternative keyboard layouts. Report
the active XKB group in Focus and send a Layout transition on change.
Modifier bit 5 is Num Lock, bit 6 is Level 3 and bit 7 stays reserved.

The December 24 measurement decision is recorded in `acd684483` on
`t379-native-app`. For each size and workload, the upper end of the
paired interval for Sophia minus niri must be at most 10% of niri's
mean for application and server CPU together. Prefer lower CPU per
presented frame when the interval excludes zero and p99 from fill
start to presentation rises by at most 50 µs. Use stronger custody
when CPU does not separate the candidates. Measure on crunch first,
then x13. Disposable Sophia and niri measurements over SSH on x13
are authorized only while the machine is idle. Check for an active
user first and never interrupt a session.

Defer child windows, popups, cursor images, clipboard, drag and drop
and menus. A drag within one window grants no cross-application transfer.
Maximize, minimize, fullscreen and status items also remain outside the
initial acceptance client.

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

## Open decisions

1. Which format meets the custody and performance goals at application
   sizes? Compare measured results before selecting it.
2. How should the image channel authenticate the application grant?
   Should the authority carry owned bytes or an accepted buffer reference?
3. Which queue bounds, acknowledgement deadline and read sizes
   satisfy the input tests? Cover a keymap change, focus transfer during
   repeat and cancellation during a drag.

## Not examined

The frame records of the desktop trial, the pixel ring's cost per frame for
application-sized windows, and how the X authority reports presentation
outcomes to its clients. Portability of the pixel ring is tracked by
t377 and t378.

## t384

### Applications launched by other applications

On 2026-12-24 niltempus chose a launch request to Session. The parent
requests a launch and Session gives the child a fresh admission.
The child cannot reuse the parent's connection or authority.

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
