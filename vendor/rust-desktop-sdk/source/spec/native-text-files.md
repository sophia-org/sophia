# Native text files, trial revision 1

An editor receives text only while its surface has presented keyboard
focus. One separately admitted input method may help that editor compose.
This opt-in trial uses the [shared 9P core](sophia-9p-control-bus.md).
It leaves the launcher, lock entry, X keyboard and injected input
contracts unchanged. Shell roles, including the edge provider, carry no
grant for these files. No desktop enables the trial by default.

## Admission

Session checks an authenticated client admission, the focused seat and
surface, output generation, presentation and security interval. A prepared
candidate cannot receive focus. Each new focus gets a fresh nonzero lease.
The lease stands for that whole binding. Clients never choose its values
or see foreign identities. The method needs its own distinct admission
and connection. Session fixes both roles before attach. A successful
attach alone grants no keyboard authority.

One new connection per participant per lease. The editor walks `text-v1`.
The method walks `compose-v1`. Each root exposes only its own file. Open
once with read/write access. Use an msize of at least 1024 and an iounit
of at least 828 if the server specifies one. Use offset zero for every
operation. A write carries exactly one whole record. A read requests at
least 828 bytes and gets one whole record or waits. Clients may flush
a pending read. Apart from End, a repeated read sees the same record
on that file until its exact answer is accepted.

Each peer first writes Bind. Its flags must match the grant exactly.
Bit 0 selects editor text and is required. Bit 1 adds physical keys for
that editor. Bit 2 permits composition with disclosure of the editor's
bounded context. The method always requests 5. Without a method the
editor requests 1 or 3. With a method the editor requests 5 or 7.
A successful full write confirms the selection. Never probe another
role or downgrade after refusal. A peer that cannot account for a write
ends the connection and discards its state without replay.

## Record

Integers are unsigned little endian. The fixed header is 60 bytes.
Append `n` bytes of text followed by `m` bytes of context. Each field
must be valid UTF-8 without NUL. Text is at most 256 bytes and context
at most 512 bytes. Lengths exclude the header. Omitted fields and
unassigned bits must be zero. Reject truncation, tails and unknown kinds.

| Offset | Width | Field |
| ---: | ---: | --- |
| 0 | 4 | ASCII `STX1` |
| 4 | 2 | kind |
| 6 | 2 | flags |
| 8 | 8 | focus lease |
| 16 | 8 | event |
| 24 | 8 | revision |
| 32 | 8 | device |
| 40 | 4 | evdev keycode |
| 44 | 4 | keysym |
| 48 | 2 | modifiers |
| 50 | 2 | code |
| 52 | 2 | cursor |
| 54 | 2 | anchor |
| 56 | 2 | n |
| 58 | 2 | m |

Except for Bind, lease, event and revision must all be nonzero. The
owner issues increasing events and starts at revision 1. Answers echo
all three numbers. A method answer produces the editor event with the
same numbers. An editor Ack advances revision by one. No number wraps.
Cursor and anchor are byte offsets at UTF-8 boundaries. Either may
come first. Equal offsets mean an insertion point.

| Kind | Name | Direction and other permitted fields |
| ---: | --- | --- |
| 1 | Bind | Peer to owner. Flags as above. All identities zero. |
| 2 | Focus | Owner to editor. Exact selected flags. |
| 3 | Key | Owner to editor with keys. Nonzero device, keycode 1–767, keysym, modifiers and code 1 press, 2 repeat or 3 release. |
| 4 | Commit | Owner to editor or method to owner. Nonempty text. Flag 16 selects a replacement range in the last acknowledged context, using cursor and anchor. Otherwise insert at the current selection. |
| 5 | Preedit | Owner to editor or method to owner. Nonempty text, cursor and anchor in that text. |
| 6 | Cancel | Owner to editor or method to owner. Discard composition without changing the buffer. |
| 7 | Edit | Owner to editor. Code 1 left, 2 right, 3 home, 4 end, 5 backspace, 6 delete. Modifier bit 0 extends a selection on movement. |
| 8 | End | Owner to either peer. Code 1 replaced, 2 output lost, 3 revoked, 4 expired, 5 pressure, 6 device removed or 7 peer lost. No reply. |
| 9 | Ack | Editor to owner. May carry context, cursor and anchor in that context only with bit 2 negotiated. |
| 10 | Compose | Owner to method. Nonempty input text plus the last acknowledged context, cursor and anchor in it. |

Flag 8 marks a repeated Commit, Edit or Compose from the owner. A method
cannot set it. The owner preserves it on a resulting Commit. Flag 16
requires method authority. A Commit without flag 16 has zero cursor
and anchor. Without context an Ack has zero cursor and anchor too.
The replacement range must fit the exact
context of the Compose, including UTF-8 boundaries. The editor checks
the same range against its retained snapshot before applying it. A
method has one answer per Compose. It sees no other key events or
device identities. A method cannot write to the editor's file.
Preedit replaces the previous preedit. Commit ends it. Cancel and End
clear it. An editor that changes a snapshot independently must abandon
the lease before it applies another edit.

## Routing and retirement

Engine resolves shortcuts, lock, policy and shell capture first. A
consumed press owns its matching release. Only a physical key routed to
the focus can start a sequence. Key identifies a transition separately
from the text it produces. Device identifies the keyboard within this
lease. Keysym is the mapped XKB symbol, zero for no symbol. Modifier
bits 0 through 4 mean Shift, Control, Alt, Logo and Caps Lock. Control,
Alt and Logo combinations produce no text. An unconsumed Escape cancels
composition. Only movement can carry Shift in an Edit. A text-producing
press or movement/deletion can repeat
under the seat's repeat policy. Accept, Escape, shortcut and modifier
keys never repeat here. Release, device loss and revocation stop repeat.
The editor edits only on Commit or Edit. A bare Key never inserts text.

The initial Focus must be acknowledged. Each application event has
one receipt. The owner waits for the receipt before exposing the next
event or asking for composition. A method may supply only the response
to its current Compose. The authority checks the live binding and
exact event and revision on each answer. Malformed records fail with
EINVAL, unauthorized operations with EACCES, occupied files with EBUSY
and stale operations with ESTALE. A refusal leaves the current event
and buffer unchanged.

The owner bounds pending records at 16 per seat. It reserves capacity
for both the physical event and its edit before publishing either.
Each record has a 2 s deadline from admission on the monotonic clock.
Reading, retrying and sending a method response never extend it. End
uses independent terminal capacity. A stall affects only this lease.

Focus replacement, output loss, cover, security changes, device removal,
pressure, expiry or either peer leaving end the lease. Destroy queued
data and context. End, stale access or loss of the wire means cancel
composition and release every held key locally. A terminal event can
be read once by each remaining participant. Old fids cannot reach a new
focus. A physical release belonging to a former grant cannot act on the
new one. Do not log text, context or individual keys.
