# Native application files, draft

**Draft for review under t379. The file interface is unimplemented.**
This proposes the file boundary for ordinary application windows on the
[9P application frontend](sophia-9p-authority.md). It covers the scope
approved on 2026-12-23: top-level windows with content, resize, focus
and close, Session-assigned identities, and raw key codes with a stated
keymap. The [design plan](notes/plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md)
holds the reasoning and the measurements still owed. Every number, name
and layout below can change before acceptance.

The design decisions below date from 2026-12-24. The wire layouts
remain proposals. See
[Unresolved choices](#unresolved-choices). The
[input proposal](#input-proposal) keeps the options that were weighed.

## Connection and discovery

Session supplies or admits one authenticated
[9P2000.L stream](sophia-9p-profile.md) per application.
`ApplicationExport` binds the connection to its admission. No attach
argument selects a principal, namespace or right. The first attach fixes
them for the connection. No new 9P operation is needed.

The application authenticates as the window manager and shell
components do. niltempus chose this on 2026-12-24. It finds its
endpoint through
[namespace discovery](namespace-discovery.md), opens an authentication
conversation and attaches with the verified afid, under
[launch authentication](factotum-launch-authentication.md). An attach
without a verified afid is refused. A socket pair handed over by
Session is a test fixture only: its holder is the whole credential.
The window export sits behind the same login wrapper as the shell's and
the portal's files. The wrapper checks the login before every operation.
A protocol reset ends every window, and the application must log in again.
Session can serve these files to a program that it launched. It publishes
the endpoint to none yet, and no input reaches it.

Version 1 covers applications that Session launches directly.
[Child launches](notes/plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#t384)
need a separate design. The parent requests a launch from Session.
Session gives the child a fresh admission and tells the parent only
whether the program started.

The root holds these nodes. The application can never create one.

| Node | Access | Purpose |
| --- | --- | --- |
| `app-v1` | Read/write, one open | Window requests and their answers |
| `keymap` | Read | The keymap that interprets key codes |
| `pixel-channel-v1` | Read, one open | The application's image settings: endpoint, epochs, and the limits of its own image grant. Absent where the host has no proved pixel path. Its records are in the [pixel memory contract](sophia-shared-pixel-memory.md#the-settings-file-of-an-application) |
| `windows/` | Directory | One directory per live window of this application |
| `windows/<name>/events` | Read/write, one open | Configuration, focus, input and close for that window |
| `windows/<name>/frames` | Read/write, one open | Content offers and their outcomes |
| `windows/<name>/pixel-ring-v1` | Read/write, one open | Requests for pixel memory and their answers, by the same contract |
| `windows/<name>/label` | Write, one open | The class and title the application claims |

A window name is 16 lowercase hexadecimal digits, never all zeroes, as
in the [driver trial](sophia-driver-files.md). Treat it as opaque. It
carries no surface identity, XID, process ID or title. A name is never
reused. `Treaddir` on `windows/` lists only this application's live
windows. An unknown name answers `ENOENT`. A second open of any file
while the first is held answers `EBUSY`.

niltempus chose this on 2026-12-24: no negotiation. The file name carries
the contract version, as the trials do. A Session that serves several
versions exports several files, and an application opens the one it
speaks. A version Session does not serve is a file that does not
exist. Reading `pixel-channel-v1` keeps to this: the application asks for
nothing there. Reserved header flags must be zero, and a record that sets one
is refused. The version names this contract, never a build: iceoryx2
compares its crate version for equality, so a patch release breaks its
peers.

## Records

Integers are unsigned little endian unless stated. A write carries
exactly one whole record at offset zero. Except on `frames`, a read
returns one whole record or waits, and the application may flush it. Reserved fields and
unassigned bits are zero. A record of another length, with an unknown
kind, a nonzero reserved field or a kind the writer may not send answers
`EINVAL` and changes nothing.

Every record starts with the same 16 bytes.

| Offset | Width | Field |
| ---: | ---: | --- |
| 0 | 4 | ASCII `SAW1` |
| 4 | 2 | Kind |
| 6 | 2 | Flags |
| 8 | 8 | Serial |

The [draft schema](../protocol/sophia-application-files-v1.kdl) and its
[literal rows](../protocol/golden/sophia-application-files-v1.tsv) state the
records of `app-v1` and `events`. In them a Configure never has a zero width,
height or scale, and only the press of a key carries the repeat flag.

Session issues nonzero serials that increase within one file and never
wrap. A record the application writes carries the serial this document
names for it.

## Creating and retiring a window

`app-v1` records are 48 bytes: the header, then 32 bytes of body.

| Kind | Name | Direction | Serial | Body |
| ---: | --- | --- | --- | --- |
| 1 | Create | Application writes | Application's request number, nonzero and increasing | `u32` preferred width, `u32` preferred height in logical pixels. Zero means no preference |
| 2 | Created | Application reads | Session serial | `u64` request number, then the 16-byte window name |
| 3 | Refused | Application reads | Session serial | `u64` request number, `u32` cause |
| 4 | Retire | Application writes | Zero | The 16-byte window name |
| 5 | Retired | Application reads | Session serial | The 16-byte window name, `u32` cause |

The application writes Create. Session allocates the surface identity
and answers Created with the new name, or Refused. Refusal causes are
1 window limit, 2 budget, 3 not permitted, which includes a connection
without an image grant. The pixel memory contract
[adds 4 and 5](sophia-shared-pixel-memory.md#what-changes-from-today).
The size is a preference.
The first Configure on the window's `events` file states the real size.
A window is not shown before its first accepted frame.

Retire asks Session to remove a window. Session also retires a window on
its own, for example on revocation. In both cases Session sends Retired
once. Causes are 1 requested, 2 closed by policy, 3 revoked, 4 budget.
Retirement makes the window's fids stale: later operations answer
`ESTALE`. Work already queued, copied or submitted keeps its resources
until its consumers retire, as the
[frontend design](sophia-9p-authority.md#admission-input-and-lifetime)
requires.

At most one Create is outstanding. A second answers `EAGAIN`.

Start with [32 windows per application](#starting-values) and measure the limit.

## Window events

`events` records are 48 bytes.

| Offset | Width | Field |
| ---: | ---: | --- |
| 0 | 16 | Header |
| 16 | 8 | Lease |
| 24 | 8 | Time in microseconds on the monotonic clock. Zero in application records |
| 32 | 16 | Body |

| Kind | Name | Direction | Lease | Body |
| ---: | --- | --- | --- | --- |
| 1 | Configure | Read | Zero | `u32` width, `u32` height in logical pixels, `u32` scale in 120ths, `u32` zero |
| 2 | Focus | Read | New keyboard lease | `u32` keymap generation, `u32` modifier mask, `u32` layout group, `u32` zero |
| 3 | Unfocus | Read | The lease that ends | `u32` cause |
| 4 | Input | Read | Keyboard or pointer lease | The 16-byte input body below |
| 5 | Cancel | Read | The lease it applies to | `u32` scope: 1 keys, 2 pointer. `u32` cause |
| 6 | CloseRequested | Read | Zero | Empty |
| 7 | End | Read | Zero | `u32` cause. No reply |
| 8 | Ack | Write | Zero | Empty. Serial of the record read |
| 9 | RequestSize | Write | Zero | Not in version 1. `u32` width, `u32` height in logical pixels, both nonzero |
| 10 | Layout | Read | The keyboard lease | `u32` layout group, then zero |

Records are of two classes.

- **Transitions** change state: Configure, Focus, Unfocus, Cancel,
  CloseRequested, Layout and every Input except motion and scroll. The
  application acknowledges each one. Until then a repeated read returns
  the same record. At most one transition is outstanding, as in the
  [surface](native-surface-files.md#sequence) and
  [text](native-text-files.md#routing-and-retirement) trials.
- **Motion and scroll** report state. Between two waiting transitions, and
  after the last, stand at most one motion and then one scroll. A newer motion
  replaces the one that waits after the last transition, and scroll amounts
  add up there, ending at the limits of the field. A read hands the record
  over and nothing more is owed: no Ack is written.

A pending motion or scroll is delivered before a later transition, so a
button press never overtakes the motion that led to it. niltempus confirmed
this bound on 2026-12-26. The text accepted on 2026-12-24 kept one motion and one
scroll for the whole pointer lease, which would move a later motion before a
press or lose it. An Ack when no
transition is outstanding, or with another serial, answers `EINVAL`.
End needs no Ack. Every read waits when nothing is ready. An idle
window causes no 9P traffic.

When the 17th input transition would wait, or the application misses the
deadline while it has input to lose, its input **stalls**. Session drops all input
that waits. For each lease that the application has seen begin and not end it
sends the end once: Cancel (keys) and Unfocus, and Cancel (pointer), with cause
3. If the Cancel of a keyboard lease was already sent, only its Unfocus follows,
with the cause of that Cancel. Input starts again, with new leases and nothing replayed, when the
application has acknowledged everything it was sent, or at its next read if
nothing was owed. A lease whose start was never read is dropped whole.
Configure and CloseRequested are not counted and not dropped.

The deadline and bounds for transitions are under
[Starting values](#starting-values). **Open:** whether one read may
return several records. See the [input proposal](#input-proposal).

### Configure and resize

Configure states the size the window must draw at. Its serial names
that configuration. The application answers with a frame whose offer
carries the same serial. Session may send a newer Configure before the
old one is satisfied. Only the newest needs a frame. A size that was not
yet read is replaced in place, so at most one waits. Which of those
already read a frame may still answer is in the
[pixel memory contract](sophia-shared-pixel-memory.md#live-configures):
the last one answered, the oldest unanswered and the newest. Session never
skips presenting an acknowledged resize in favour of a newer offer at
the old size.

The application may write RequestSize to propose a size, for example a
terminal that wants 80 columns. It is a request only. The window manager
decides, and the answer is the next Configure, which may repeat the old
size. Nothing tells the application that a request was declined. A
second request replaces an unanswered one, so requests never queue.
niltempus approved the request on 2026-12-24 and then deferred it past
version 1. Version 1 refuses kind 9 with `EINVAL`.

Nothing carries such a request today. The X authority answers a managed
client's own resize with the size it already has, and no record reaches
Session (`crates/sophia-x-authority/src/dispatch/core/windows.rs:137-210`).
The window manager is never told what a client wants. The request needs
a new authority record of surface, size and generation, and a field in
the window manager's snapshot. The preferred size in Create has a path:
`SurfacePresentationIntent.geometry`.

### Focus

Focus starts a keyboard lease and names the keymap generation that
interprets every key under it. A lease is never reused. Unfocus ends
it. The causes of Unfocus and Cancel are one list: 1 the lease ended, 2 the
keymap changed, 3 the application did not acknowledge in time or its queue was
full. No record names a session lock: it is cause 1, as every ordinary loss of
focus is. A new keymap means Cancel for held keys, Unfocus, then a new Focus
with a new lease. A key never arrives outside a lease.

The modifier mask uses the bits of the
[text trial](native-text-files.md#routing-and-retirement): 0 Shift,
1 Control, 2 Alt, 3 Logo, 4 Caps Lock. It adds bit 5 Num Lock and
bit 6 Level 3 and bit 7 Level 5. Focus states the mask in effect
when the lease starts. Every key and button record states the mask in
effect after that transition, in bits 8 to 15 of the header flags. A
shift-click is therefore right even when Shift was pressed before the
lease. An application never rebuilds modifier state from earlier
records.

The layout group is the index of the active layout among the groups of
the keymap. Focus states it, and Layout states a change during the
lease. An application maps a key code with the keymap, the group and
the mask, and needs nothing else.

Only modifiers and the group are disclosed. A key that was already down when the
lease started is never reported, and neither is its release. An
application cannot learn what was typed before it had focus.

### Input body

The body is the request record of the
[driver trial](sophia-driver-files.md#request), which the frontend
design names as the shared layout. Kinds 1 to 3 are identical to it.
Kinds 4 to 6 are proposed here and a driver cannot write them.

| Offset | Width | Field |
| ---: | ---: | --- |
| 0 | 2 | Length, 16 |
| 2 | 1 | Kind: 1 key, 2 button, 3 motion, 4 scroll, 5 enter, 6 leave |
| 3 | 1 | 1 press, 0 release. Zero for other kinds |
| 4 | 4 | evdev code. Key 1–767, button 272–276, otherwise zero |
| 8 | 4 | Signed x in window-local logical pixels. For scroll, the horizontal amount in 120ths of a step |
| 12 | 4 | Signed y in the same units, increasing downward. For scroll, the vertical amount |

Header flag bit 0 marks a key repeat. Bits 8 to 15 carry the modifier
mask on key and button records and are zero on others. Enter starts a pointer lease and
gives the first position. Leave ends it. Buttons, motion and scroll
carry that lease. A drag keeps its lease and its window until release
or Cancel, and its positions may lie outside the window. Nothing in a
record says whether an event was injected.

### Close and end

CloseRequested asks the application to close. It may write Retire on
`app-v1`, or keep the window, for example to ask about unsaved work.
End tells the application the window is gone. Causes match Retired.
After End a read returns no bytes.

## Frames

**Open:** the pixel format and how pixels reach Session. The plan
compares a pixel ring, sealed buffers and DMA-BUF and awaits
measurement at application sizes. The records below are the part that
does not depend on that choice. The 16-byte source field stands for
whatever names the pixels: a ring slot, a sealed buffer or a registered
GPU buffer. Its layout comes with the format.

**Where this document and the
[shared pixel memory contract](sophia-shared-pixel-memory.md) differ, that
contract holds.** For a pixel ring it fixes the source field and the
[outcomes and release](sophia-shared-pixel-memory.md#outcomes-and-release).

`frames` records are 80 bytes: the header, then 64 bytes of body.

| Kind | Name | Direction | Serial | Body |
| ---: | --- | --- | --- | --- |
| 1 | Offer | Write | Frame number, nonzero and increasing | `u64` Configure serial it satisfies, `u32` width, `u32` height in buffer pixels, four `u32` for the damage rectangle x, y, width, height, 16-byte source |
| 2 | Outcome | Read | Session serial | `u64` frame number, `u32` result, `u32` cause, `u64` time in microseconds, `u64` refresh count |
| 3 | Released | Read | Session serial | 16-byte source |
| 4 | Presented | Read | Session serial | The same fields as Outcome |

Each admitted Offer gets exactly one Outcome. Results are 2 superseded
by a later offer, 3 refused, 4 accepted. Result 1 is no longer used.
Accepted means that Session has its own copy. It does not mean that the
frame was shown, and time and refresh count are zero. A full `Rwrite`
means only that the offer was admitted into Session's order.

Each accepted Offer then gets one Presented, after its Released. Result
1 is shown, with the time and refresh count of the retired presentation.
Result 2 is never shown, with a cause.

Released says Session no longer reads a source. The application reuses
a source only after its Released. The Outcome for an offer comes before
the Released of its source, as the
[plan](notes/plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#when-the-producer-outruns-the-display)
requires.

Damage states at least what changed since the last Offer that was
admitted. The application need not know what became of that one. Until a
frame that answers a Configure is accepted, each Offer that answers it
covers the whole window. The
[pixel memory contract](sophia-shared-pixel-memory.md#damage) has the
rule. Session refuses
an offer whose size differs from its Configure, whose damage leaves the
window, or whose Configure serial is unknown, older than one already
satisfied or no longer
[live](sophia-shared-pixel-memory.md#live-configures). The size in
buffer pixels follows from Configure by
[one formula](sophia-shared-pixel-memory.md#size-in-pixels).

Session bounds unread Outcome, Released and Presented records per
window. An
Offer that would exceed the bound answers `EAGAIN` and admits nothing.

niltempus chose this on 2026-12-24: the bound is the number of sources
admitted for the window, and is not a separate setting. A source cannot
be offered again until its Released is read, and its Outcome comes
first in the same stream. So a window with N sources never has more
than N unread Outcome and N unread Released records. Presented can come
after the source is free again, so with each ring of N slots Session
reserves [N + 2](sophia-shared-pixel-memory.md#outcomes-and-release) of
those as well. It reserves all of them before the ring is granted. An
application that keeps to the reuse rule never sees `EAGAIN`. A
superseded offer's Outcome is queued at the moment a newer offer replaces it.

An Offer that names a source not yet Released is refused and changes
nothing. Session never trusts the application to keep count. Session
sends Released when it stops reading a source, whether or not the
application offers again, so a window that stops drawing still gets its
sources back.

No acknowledgement is written for these records. A read returns as many
whole records as are ready and fit, so the Outcome of one frame and the
Released of its source can arrive in one reply.

### Pacing

The newest frame wins. niltempus chose this on 2026-12-24. An
application may offer whenever it holds a free source. No permit is
needed. If a newer offer arrives before Session has read an older one
of the same size and configuration, the older one is superseded and
its Outcome says so. The first offer that answers a Configure is never
skipped while it is unread, also not by a newer one for the same
Configure. Once it is accepted there is one exception, which niltempus
made on 2026-12-26: after a frame that answers a newer Configure is
accepted, the older one may be
[dropped](sophia-shared-pixel-memory.md#the-first-answer-to-a-configure)
if Engine has not used it. Session never reclaims a source a reader has
taken. The
[plan](notes/plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#when-the-producer-outruns-the-display)
gives the reason for the damage rule: the displayed result includes
every change. Session adds up the damage of the frames that it skipped,
so the application does not.

An application that wants to draw once per refresh waits for the
Presented of its last accepted frame before drawing the next. Outcome
comes earlier, when Session has copied the frame, and does not follow
the display. A superseded or refused frame has no Presented. An
application that does not wait is slowed only by its free sources and
the bound on unread records above.

## The keymap

`keymap` follows the pinned read of the
[desktop trial's frames](sophia-desktop-files.md#frames). Read exactly
16 bytes at offset zero to pin the current keymap.

| Offset | Width | Field |
| ---: | ---: | --- |
| 0 | 4 | Nonzero generation |
| 4 | 4 | Format |
| 8 | 4 | Length in bytes |
| 12 | 4 | Zero |

Read the bytes with offset `(generation << 32) | index`. A different
generation answers `ESTALE`. Session publishes a generation before the
first Focus that names it.

Format 1 is XKB keymap text, as libxkbcommon compiles it. niltempus
chose it on 2026-12-24. The field leaves room for another format later.

## Class and title

`label` takes one write at offset zero that replaces the whole label:
the class, a newline, then the title. Both are UTF-8 without NUL or
control characters. The class is at most 64 bytes and the title at most
128, the existing label bound. An empty write clears both. Anything else answers `EINVAL` and
keeps the old label. niltempus approved a bounded class and title on
2026-12-24.

The label is a claim. It never grants anything and never identifies
the application: identity comes from the admission.

It uses the metadata path X windows use. niltempus chose this on
2026-12-24. The frontend keeps the class and title to itself and emits
one label in an `AuthorityClientMetadataCandidate`. The metadata
broker's disclosure rule for the window decides which: the title under
`Full`, the class under `ClassOnly`, nothing under `None`. The
production default is `ClassOnly`. The class never crosses as a field
of its own. The shell receives the sanitised label. The window manager
receives none. Under `Full` a window with no title shows its class, as
the X authority does, and no label when both are empty.

Start with [one label change per window per 100 ms](#starting-values)
and measure the rate.
existing path orders candidates by generation and has no rate bound.

## Loss and reconnection

Revocation makes every fid stale and ends the connection's rights.
Disconnect retires every window of the connection. A reconnect is a new
admission: it sees no old window, lease, frame or keymap pin, and no
held input is replayed. A stale name answers `ENOENT` on a new
connection.

| Errno | Meaning |
| --- | --- |
| `EINVAL` | Malformed or out-of-order record. Nothing changed |
| `EACCES` | The admission does not permit the operation |
| `EBUSY` | The file is already open |
| `EAGAIN` | A bound is reached. Nothing was admitted |
| `ESTALE` | The window, lease or pin has ended |
| `ENOENT` | No such name in this application's view |

## Cost per frame and per event

These are the control messages the contract requires. They are targets
to confirm or reject by measurement. Nothing here is measured, and the
cost of moving the pixels themselves depends on the open format.

| Activity | 9P requests |
| --- | --- |
| Idle window | None. Every read is waiting |
| One presented frame | One Offer write, one read that returns its Outcome and Released, and one that returns its Presented |
| Pointer motion or scroll | One read per record the application takes, however many the device produced |
| Key or button transition | One read and one Ack write |
| Resize | One read and one Ack write, then the frame that satisfies it |
| Keymap | One pinned read per generation, never per focus |

## What an application can never do

Each line is a rule above, restated as a check for the
[acceptance](sophia-9p-authority.md#contract-and-acceptance-work).

- See, list or open another application's windows. Its root holds only
  its own.
- Use a window name, lease, frame source or keymap pin after it ended,
  or after reconnecting.
- Learn a key pressed outside its keyboard lease, or a pointer position
  outside its pointer lease.
- Make Session hold more by not reading. Motion and scroll are single
  cells, transitions have a bound and a deadline, and offers answer
  `EAGAIN`.
- Delay another window, the shell or the lock by stalling.
- Tell whether an input event was injected.
- Create, rename or remove a node, or choose an identity.
- Set its own size, or gain anything by the class or title it claims.

## How the records reach Engine

Only `sophia_protocol::authority` records cross to Session and Engine.
This table is the intended mapping, read from the records at
`dea4c444b`. It is not implemented.

| File record | Authority record |
| --- | --- |
| Create, Retire | Session allocates or removes a `SurfaceId`. Removal appears in `removed_surfaces` of `AuthorityObservedTransactionBatch` |
| Offer | One observed transaction batch. With CPU pixels, `cpu_buffer_updates` and a `software_present_submissions` entry. **Open:** an accepted-buffer reference instead of owned bytes |
| Configure | `AuthorityControlCommand::ConfigureSurface` |
| Create's preferred size | `SurfacePresentationIntent.geometry` |
| RequestSize | None exists. Deferred past version 1 |
| Label write | `AuthorityClientMetadataCandidate`, one label chosen by the disclosure rule |
| Focus, Unfocus | `FocusSurface`, `ClearFocus` |
| Layout, the group and the modifier mask | None exists. No authority record carries modifiers, a group or a keymap. See below |
| CloseRequested | `CloseSurface` |
| Input | `AuthorityRoutedInput` with `InputEventKind::Key`, `PointerButton`, `PointerMotion` or `PointerAxis`. Mode `Repeat` sets the repeat flag |
| Ack of a transition, or the read of a motion or scroll | `AuthorityClientInputDelivery` with outcome `Flushed` |
| Presented | `AuthorityPresentRetirementClock` supplies time and refresh count |

`AuthorityRoutedInputMode::StateOnly` and `PointerCursorContext` have no
file record here.

## What the keyboard requirement needs first

**State on 2026-12-26.** One type, `SeatKeyboard` in Engine, now holds the
held keys of each device, the modifiers and the layout, and gives the
keymap text. The launcher and the lock are built on it, the lock starts
with the layout selected on the desktop, and each routed key takes that
layout to the X frontend. No native frontend reads it yet. What follows
is the reading from before that work.

Read on 2026-12-24 at `0460b3bc0`. Sophia has no single keyboard state
today, and it is in effect a one-layout system.

- Each consumer compiles its own keymap from the same configured names
  and keeps a private state: the X frontend per seat
  (`crates/sophia-x-authority/src/keyboard.rs:311`), the launcher and
  the lock. After a layout switch they could disagree.
- The configuration takes one set of names
  (`crates/sophia-config/src/types.rs:201`). A value such as `us,ru`
  with a toggle option passes validation, and xkbcommon would compile
  both layouts into one keymap. Nothing documents or tests that, and no
  Sophia command or binding switches layout.
- X clients see one layout. The keymap snapshot reads group 0 and
  levels 0 and 1 only (`keyboard.rs:90-101`), so a second layout and
  the Level 3 symbols are absent. `XkbGetState` always reports group
  zero (`dispatch/extensions/xkb.rs:82-86`). Its modifiers are not
  constant: the connection fills them in before the reply is written
  (`x11_socket/connection/dispatch.rs:2267`).
- `AuthorityRoutedInput` carries a key code and whether it is pressed
  (`crates/sophia-protocol/src/packets/input.rs:35`). The frontend
  derives everything else.
- Nothing publishes keymap text.

So this contract needs three things that do not exist: one
authoritative keyboard state per seat, a record that carries its group
and modifier mask to a frontend, and the keymap text. The requirement
niltempus set is unmet for X applications as well, which is a defect
outside this task.

## Outside version 1

Child windows, popups, cursor images, clipboard, drag between
applications, menus, status items, maximize, minimize, fullscreen and
text composition. The [text trial](native-text-files.md) remains the
reference for composition.

## Starting values

niltempus accepted these on 2026-12-24 as the values to build and
measure against. Any of them may change once measured.

| Value | Starting value | Reason |
| --- | --- | --- |
| Sources per window | 3, fixed in version 1 | One Session reads, one queued, one being drawn. Newest-frame-wins returns a superseded source at once, so a fourth buys nothing. Three 4K BGRA sources cost 99,532,800 bytes |
| Windows per application | 32 | A count only bounds the directory and Session's records. The pixel budget of the admission is the real limit and is reached first at large sizes |
| Label changes | One per window per 100 ms, the latest kept | Each change is one synchronous request to the metadata broker. A terminal changes its title per command, far below ten a second. A cell needs no queue |
| Pending transitions | 16 per window, 2 s deadline | Already stated above. The text and surface trials use the same deadline |

## Remaining input choices

niltempus set the requirement on 2026-12-24: people must be able to
configure their keyboards with different languages and alternative
layouts. The layout group and the Level 3 bit below follow from it and
are accepted as the direction. niltempus also accepted Num Lock and
the empty-title rule the same day. The record layout remains a
proposal.

What the requirement needs from this contract:

- Every configured layout reaches the application. The XKB keymap text
  carries all of them as groups, with their variants and options.
- The application knows which layout is active. That is the group.
- A change to the configuration is a new keymap generation, which the
  application reads once.
- The levels of a layout work. Bits 0 through 7 carry the effective XKB
  modifiers Shift, Control, Mod1, Mod4, Lock, Mod2, Mod5 and Mod3, in that
  order. Look up each name in the supplied keymap. German Neo uses Mod5 for
  Level 3 and Mod3 for Level 5.
- Dead keys and compose sequences are not in an XKB keymap. An
  application that maps keys itself needs the compose table for its
  locale, as libxkbcommon applications do.
- Languages typed through an input method, such as Chinese, Japanese
  and Korean, need composed text and not key codes. That is the
  [text contract](native-text-files.md), not this file.

**The layout group.** A key record carries a key code, and
the application maps it with the XKB keymap. A keymap with two layouts
has two groups. Without the active group an application would type the
wrong alphabet after a layout switch. Focus carries the group beside
the modifier mask, and a transition, Layout, carries it when it changes
during a focus lease. A group change is rare, so it costs nothing per
key. The tables above show this layout. Its field positions and the
kind number remain a proposal.

**Modifier bits beyond five.** Bit 5 is Num Lock and
bit 6 is Level 3, the AltGr level that most European layouts need.
Bit 7 is Level 5. niltempus said on 2026-12-26 that different languages
and layouts must work, and Neo needs that level. Without Num Lock an
application cannot map the keypad. Without Level 3 it cannot map AltGr
symbols.

**The label under `Full` with an empty title.** The
class, as the X authority does, and no label when both are empty. One
rule for both frontends.

## Relation to Plan 9

Compared with Rio and 9front on 2026-12-24. The
[plan](notes/plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#plan-9-prior-art-2026-12-24)
has the sources.

- Creating a window by writing a request, learning of a resize from a
  blocking read, and one directory of files per window all match Rio's
  `wctl` and `wsys`. Rio can also create a window from a mount's attach
  specifier. That form is excluded: an attach argument selects nothing
  in Sophia.
- Modifier state on every key record follows 9front's `kbd`, which
  sends the set of keys held with each message. This draft discloses
  modifiers only.
- Motion as a state that a read collects follows `mouse(3)`.
- Plan 9 sends pixels through 9P writes and has no grants, leases,
  revocation or presentation feedback. None of that is taken.

## Unresolved choices

1. Pixel format and source reference. Awaits measurement.
2. Whether the frontend carries owned bytes or an accepted-buffer
   reference. How the image channel authenticates the application grant
   is settled in the
   [pixel memory contract](sophia-shared-pixel-memory.md#the-settings-file-of-an-application).
3. Whether three sources per window holds under measurement.
4. The record layout for the layout group.
5. Whether the transition bound and deadline hold, and whether an
   events read may return several records.
6. How an application started by another application connects (t384).
7. Whether the window limit and label rate hold in use.
8. The record and snapshot field for RequestSize, after version 1.
9. Every record size and kind number above.

## Input proposal

These answer open decision 3 of the plan. On 2026-12-24 niltempus
accepted three as the design direction: XKB keymap text, modifier-only
disclosure, and motion and scroll without acknowledgement. The bounds,
the deadline and several records per read remain to be measured.

### Keymap format

| Option | For | Against |
| --- | --- | --- |
| A. XKB keymap text, as libxkbcommon compiles it | Engine already links xkbcommon. Complete: levels, groups, locks. Applications on Linux and FreeBSD can load it with the same library | Tens of kilobytes. A client without libxkbcommon needs a parser |
| B. Rules, model, layout, variant and options by name | A few bytes | The client must hold the same XKB data files, so it can still guess wrongly |
| C. A Sophia table from key code and level to keysym | Small, no library, the same on every host | A new format. Loses groups, latches and compose unless it grows |

**Chosen: A**, carried by the format field so C can be added
later for hosts without the library. B fails the approved rule that an
application never guesses the layout. 9front's `kbmap` is a table of
kind C over ten fixed layers. It works there, but has no groups, latches
or compose.

### Modifier state

Adopted in the draft above: the mask travels in Focus and on every key
and button record, and no other held key is disclosed. The alternatives were a
separate modifiers record on each change, which costs an extra record
and Ack, and replaying held keys at Focus, which reveals keys pressed
before the lease.

### Three required cases

| Case | Proposed sequence |
| --- | --- |
| Keymap change while keys are held | Cancel (keys) on the old lease, Unfocus, publish the new generation, Focus with a new lease and the current modifier mask and group. No release is sent for cancelled keys and none is replayed |
| Focus moves during a repeat | Engine stops the repeat. The old window gets Cancel then Unfocus, and both are acknowledged or time out before the new window gets Focus. The old window never sees the physical release. The new window sees it only if it also saw the press |
| Cancellation during a drag | Cancel (pointer) on the pointer lease, with the cause. No button release follows. The lease ends, and a later Enter starts a new one |

The application treats Cancel as "forget what was held, do not act on
it". This matches the text trial, where End means release every held
key locally.

### Acknowledgement and bounds

| Option | For | Against |
| --- | --- | --- |
| A. Every record acknowledged before the next | Matches both trials. Simple ordering proof | One round trip per event. Motion at 1,000 Hz is the worst case |
| B. Transitions acknowledged; motion and scroll are single cells that a read collects | No write per motion. A stalled reader holds one record. Engine's `RoutedInputCoalescer` already keeps one pending motion per target surface and flushes it before state-changing input | Two delivery rules in one file |
| C. As B, and one read may return several records | Fewest round trips in a burst | Larger parser and a new partial-delivery case |

**Accepted direction: B**, which the draft above uses. Measure C before
adding it. Starting bounds for transitions: 16 pending per window, as
the text trial uses per seat, and a 2 second deadline per record on the
monotonic clock. When the deadline passes or the bound is reached,
Session cancels held input for that window, clears its own producer
state and stops routing to it until the application reads again.

Not measured: the CPU cost per frame and the input latency of any
option. The plan requires both under normal load and a stalled reader
before a choice.
