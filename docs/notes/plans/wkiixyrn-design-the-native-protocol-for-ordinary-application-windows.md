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
leaves open. The choices below still need approval.

The exit is the design's own. A real independent client creates content,
responds to routed input, resizes, disconnects and reconnects through the
production owners. Negative controls establish namespace exclusion,
stale-identity refusal and resource retirement.

Read at `b0e3b7078`. No code was built or run for this note.

## What exists

| Piece | What it provides | Limit |
| --- | --- | --- |
| `ApplicationExport`, `crates/sophia-9p-authority/src/lib.rs` | One root per admitted connection, epochs that are never reused, stale fids after revocation | The root is empty |
| [Surface trial](../../native-surface-files.md) | A witness requests a window, Session allocates the surface and buffer identities, the frontend emits the same transaction batch records the X authority uses | Two fixed slots, solid fills painted by the owner, at most 1280 by 720, no resize, synthetic input only |
| [Text trial](../../native-text-files.md) | Physical keys to a focused editor with evdev keycode, keysym and modifiers; Engine maps keys and schedules repeat; composition by a separate method; a lease per focus | Opt-in, preassigned connections, simulated presentation |
| [Driver trial](../../sophia-driver-files.md) | Key, button and motion records in window-local logical pixels; opaque 16-digit window names that are never reused | Synthetic input into a disposable target |
| [Semantics trial](../../native-semantics-files.md) | One application-supplied toggle with separate read and activate rights | One toggle |
| [Desktop trial](../../sophia-desktop-files.md) | One approved text transfer of at most 4096 bytes in one direction | Text only, one value |
| [Image channel](../../sophia-image-channel.md) and [owned ring](../../sophia-owned-ring.md) | Client pixels without copying through 9P. Shell revision 10 uses owned rings as its only CPU upload; lock revision 2 uses sealed buffers | Admitted for shell and lock roles only |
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

## Proposed answers

### 1. First content format

| Option | For | Against |
| --- | --- | --- |
| Pixel bytes written to a 9P file | No new channel | The October 18 decision made byte-only image producers unsupported |
| Sealed buffers on the image channel | Accepted contract, in both SDKs | A fresh buffer per frame; shell revision 10 retired it for shells |
| Owned ring on the image channel | The shell's current path; Session copies at acceptance | Each host needs a reader the producer cannot shrink (t377, t378) |
| DMA-BUF | No CPU copy | Waits on t339 and t304 |
| Drawing commands | Small frames | The draw class is not approved |

Keep the format open. Performance, CPU per frame and security take
priority. Session must never read storage the application can still
change or shrink. A read-only handle in Session cannot rule out other
writable mappings. Require a separate application image grant and
bounded charges for sources, slots and retained images. Only compare
paths that preserve custody through use and release.

Compare these options at 1920 × 1080 and 3840 × 2160.

- An [owned ring](../../sophia-owned-ring.md) with a copy at acceptance.
  The shell ring stays mutable during ingestion. An application variant
  would need to exclude producer writes and shrinking before Session
  reads the source. Generation checks alone cannot do that.
- A sealed buffer that Session maps without a copy. Include allocation,
  sealing, transfer, validation and retirement in the cost.
- DMA-BUF for GPU clients, subject to the same custody requirement
  and the [renderer import boundary](../../renderer-import-boundary.md).
  Include synchronization and release costs.

A shell slot is limited to 4 MiB. The current offer requires the full
tightly packed BGRA image to fit. That takes 8,294,400 bytes at 1080p
and 33,177,600 at 4K. A small damage region alone cannot satisfy the
limit. The [earlier comparison](4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md)
used a 1920 × 512 strip and changed the producer path. It cannot
predict Session copy cost for either size.

At matched presentation rates report producer and Session CPU separately
and together per presented frame, plus latency, missed frames, bytes
copied and peak memory. Compare full updates with small changes and
measure whether copying only damage helps. Require matching pixels
and a valid retained image for every partial update, including after
resize or a missed frame.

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
Consider coalescing only consecutive unread motions for the same
target. Preserve button and key transitions in order. Specify a bounded
queue and what happens to held input if the reader stops acknowledging.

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

1. Write the file contract and link its record tables in the
   [frontend design](../../sophia-9p-authority.md).
2. Build the export in `crates/sophia-9p-authority` beside the trials, with
   device-free tests in the crate's `tests/`.
3. Write the independent client in C and in Rust against the SDKs.
4. Agree on Session integration after t364.
5. Run the acceptance and its negative controls on an installed build.

## Decisions for niltempus

1. Which content paths meet the custody requirement and perform best
   at both application sizes? Defer selection until measured.
2. May the image channel be admitted to an application role?
3. Allocation by request record with Session-assigned names?
4. Input: the text and driver record shapes, with motion coalescing?
5. Is the version 1 scope right, in particular leaving popups out?

## Not examined

The frame records of the desktop trial, the owned ring's cost per frame for
application-sized windows, and how the X authority reports presentation
outcomes to its clients. Portability of the ring is tracked by t377 and
t378.
