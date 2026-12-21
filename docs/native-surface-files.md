# Native surface files

**Private trial fixture, version 1.** This specifies the file boundary of
the t364 native witness. Only the disposable, device-free installed trial
uses it. It is a test fixture with no live role. It carries no text commits
and no public listener serves it. A confined witness creates two solid
windows, A and then B, and reports the synthetic input that B receives.
The input comes from the [window driver](sophia-driver-files.md) and never
from a device.
The optional [editing check](sophia-operator-security.md#single-window-input)
uses the same Input records. The application maps keys to its own
characters and checks the resulting buffer, click and drag state at
the end. No key produces a native text protocol event.

In the [toggle check](sophia-operator-security.md#one-native-toggle)
the Rust witness also publishes state for B over a separate
[semantic stream](native-semantics-files.md). In this mode any Input
record is a failure. The witness finishes the semantic exchange and
observes its closure before acknowledging End on the surface stream.

## Connection and discovery

Session supplies one authenticated, connected
[9P2000.L stream](sophia-9p-profile.md). Session decides admission, the
target and the moment each event is fed. No attach argument selects any of
these. The largest message size is 8192 bytes. The witness attaches once
with an empty `uname` and an empty `aname`. A nonempty name answers
`EACCES` and a second attach answers `EBUSY`.

The root holds one file, `surface-v1`. The witness walks to it and opens
it with flags 2. Any other open flags answer `EACCES`. A second open while
the first is held answers `EBUSY`.

## Record

Every read and every write carries exactly one 24-byte little-endian
record at offset 0. A read asks for exactly 24 bytes.

| Bytes | Field |
| --- | --- |
| 0 | Kind |
| 1 | Slot. 1 is A and 2 is B |
| 2..4 | Zero |
| 4..8 | Serial, `u32` |
| 8..24 | Payload |

Unused payload bytes are zero. The owner numbers its records from 1 and
adds 1 for each record it sends, whatever the kind.

| Kind | Name | Direction | Serial | Payload |
| --- | --- | --- | --- | --- |
| 1 | Create | Witness writes | 0 | `u32` opaque XRGB colour with high byte `FF` |
| 2 | Focused | Witness reads | Owner serial | `u32` width, then `u32` height, both nonzero |
| 3 | Ack | Witness writes | Serial of the record read | Empty |
| 4 | Input | Witness reads | Owner serial | The 16-byte request body in [Window driver files](sophia-driver-files.md#request) |
| 5 | End | Witness reads | Owner serial | Empty |

## Sequence

The witness writes Create for slot 1. The owner makes one solid window
of that colour and chooses its size. Once the window has a CPU
presentation and holds keyboard focus, the owner sends Focused for slot 1
with the presented size. The witness reads it and writes Ack. The witness
then writes Create for slot 2 and the same steps follow for B. Each slot
is created once and reported focused once.

After the witness acknowledges Focused for B, the owner sends each
synthetic input event that B receives as one Input record with slot 2.
A repeat is never sent. Cleanup releases are sent like any other event.
When all input has been released and the owner has stopped, it sends End
with slot 2. The witness reads it, writes Ack and exits.

At most one owner record is outstanding. A read with none outstanding
waits, and the witness can flush it. A read returns the outstanding record
again until the witness acknowledges it. The witness writes Ack for every
record it reads, End included, with the same slot and serial and an empty
payload. After the End is acknowledged a read returns no bytes.

## Refusals and loss

A refused write answers `EINVAL` and changes nothing. The owner refuses a
record of any other length, a nonzero offset, a nonzero reserved byte, an
unknown kind and a kind the witness may only read. It refuses a Create
with a nonzero serial, a colour without the `FF` high byte, nonzero
trailing payload, a repeated slot, or slot 2 while the Focused for slot 1
is unacknowledged. It refuses an Ack when nothing is outstanding, when the
outstanding record has not been read, or when its slot, serial or payload
differs.

An owner record left unacknowledged for 2 seconds after the owner queues
it ends the trial with an error. So does loss of the stream, or a new
version negotiation after attach, at any point before the End is
acknowledged. Session closes the stream on either failure.

## Evidence

An acknowledgement can advance the exchange once the server has handed
the record to the 9P core. A flush can still suppress that reply. Treat
the acknowledgement as flow control only. The trial checks the owner's
composition and delivery records separately from the trusted witness's
focus reports, event checks and exit status. Logs carry no record contents
or coordinates.
