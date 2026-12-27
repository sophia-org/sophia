# Disposable desktop input, clipboard, screenshots, frames and application launch

**Private Session fixture for [t364](notes/plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364).**
Only the [desktop approval](sophia-operator-security.md#desktop-approval)
can issue input or frame streams. Screenshots and launch each need their own approval.
No login, shell, application or other operator
role can request these files through its own tree. Keep these off on
personal desktops. The one exception there uses none of these files:
[access by key chord](sophia-operator-security.md#access-by-key-chord), which with
`reach="desktop"` gives input to native windows and starts applications, without
pixels or clipboard, until the chord, Pause, a lock or the time limit ends it. A client can save every pixel it receives. Input to
an unrestricted application can confer account authority.

## Connections

The owner assigns a connected [9P2000.L](sophia-9p-profile.md) stream
per right. Each root lists exactly one file. Attach once with empty names
and no afid. Open the root with flags 0. Open the file once. A second
attach or file open is busy. No stream can walk another stream's file.
Use an 8192-byte msize. All integers below are little-endian.

The owner checks the common operator lease through each nonblocking
turn. Process local takeover before committing remote work. Stop on
loss of the indicator, custody, lock transition, deadline, loss of
either peer, renegotiation after attach or clunk of an opened file.
Drop pending input and drain reserved releases to the original target.
Only a new proof and approval can restore access. Peers must discard
incomplete replies on disconnection. Never replay a write.

## One clipboard transfer

This private window trial requires [directional approval](sophia-operator-security.md#clipboard-approval).
The application and the operator each receive one connected stream.
Use msize 8192. The sender alone sees `send-v1` and opens it with
flags 1. The receiver alone sees `receive-v1` and opens it with flags 0.
Keep both streams and opened files until the owner stops the transfer.

Write one value of 1 through 4096 UTF-8 bytes at offset zero. The
sender gets `EAGAIN` until the common clipboard coordinator authorizes
collection. Invalid text, length or offset gets `EINVAL`. The first
full write spends the slot. Any later write gets `EBUSY`. A full
write confirms submission only. Never repeat an uncertain write.

Read at offset zero with count 4096. Expect `EAGAIN` before publication.
A successful read returns the entire value. Further reads can only
return the same text while the grant is current. A stop cannot erase
delivered bytes. Clipboard policy, source generation and the execution
fence guard the final delivery. The [C](../tools/probes/desktop_peer.c)
and [Rust](../crates/sophia-session/examples/desktop_peer.rs) probes
use the generic SDKs in `send` and `receive` modes. The
[installed native trial](sophia-operator-security.md#native-clipboard-transfer)
checks each direction with window input disabled.

## One application launch

The [launch trial](sophia-operator-security.md#launching-one-disposable-application)
has its own signed scope. Its only file is `launch-v1`. It has no
input, frame, command or inspection connection. Open with flags 2.
Use offset zero. Write exactly one little-endian u64 with value 1.
The file accepts no path, arguments, environment, recipe or name.
Malformed requests get `EINVAL`. Every subsequent well-formed write
gets `EBUSY`, even after reading the outcome. Never retry a lost reply.

Read with count 16. Expect an empty read before submission or after
consuming the outcome. The read waits during preparation. The one result
is a u64 sequence of 1, a u32 status and a zero u32. Status 1 means
Started, 2 Failed and 3 Denied. Started means the supervised process
reported startup. A client needs separate evidence of a mapped window.
Loss of the lease before the result can leave the outcome unknown.

## Input

Open `input-v1` with flags 2. Read at offset 16 with count 192 for the
latest completed output identifiers. Expect `EAGAIN` before the first
set or after a topology change until the owner supplies a new set.
Each of eight slots contains three u64 values in order, topology
generation, scene epoch and output ID. All three are nonzero in a
populated slot. Unused trailing slots contain only zeros. No slot
identifies a window, focus, geometry or pixels. The peer can learn the
output count and observe changes of scene epoch. This read does not
consume an input result.

Use the IDs together. A reply in transit can already be stale. The
owner rechecks the triple at commit and returns EpochChanged on a
mismatch. Never substitute the newest IDs into a pending action.
Write one 48-byte record at offset zero.

| Offset | Bytes | Field |
| ---: | ---: | --- |
| 0 | 1 | Kind 1 key, 2 button, 3 motion, 4 scroll |
| 1 | 1 | 1 press, 0 release. Use 0 for motion and scroll |
| 2 | 2 | Zero |
| 4 | 4 | Unsigned evdev key 1–767 or button 272–276. Otherwise zero |
| 8 | 8 | Nonzero topology generation |
| 16 | 8 | Nonzero completed scene epoch |
| 24 | 8 | Nonzero output ID |
| 32 | 8 | Signed i32 x and y in output coordinates. Both zero for keys |
| 40 | 8 | Signed i32 horizontal and vertical scroll. One axis ±120 and the other zero for scroll. Both zero otherwise |

Pause (119) is reserved and returns `EACCES`. Invalid records return
`EINVAL`. A successful write reserves the sole result cell. A second
valid request gets `EAGAIN` until the result is consumed. Read 16 bytes
at offset zero for the [driver result](sophia-driver-files.md#result).
A read waits for a pending decision and returns empty when idle.
Requests have two seconds to reach a decision. A full write alone
proves submission. Applied means the destination queue accepted the
event. The harness uses an application mailbox. The installed X11 trial
requires delivery to the connection bound to that surface. It rechecks
the projection and target while an ingress reply is pending. A wheel
step requires both button masks and capacity for both events. Revocation
discards uncommitted tickets and retries any held releases on the original
connection. Verify the application's effect independently.

The owner supplies up to eight distinct completed output projections.
Key delivery requires one focused confined application. For pointer input
Engine resolves the hit or the original drag capture. Only one target
can hold controls at a time. The trial uses untransformed application
layers and excludes grabs, trusted review, lock, shell content and
emergency paths. It has no command, launch, window-management, clipboard
or inspection files.

## One screenshot

Open `capture-v1` with flags 0. This is the only file. Use the
[frame header and pixel reads](#frames) below. The owner freezes the
first eligible image published after approval, even if the reader has
yet to attach. The serial stays at 1. Before publication the header
returns `EAGAIN`. Repeated header reads pin the same image. A topology
change discards the image and ends the grant. A second screenshot
requires fresh approval. Stop cannot erase a copy the client saved.

## Frames

Open `frames-v1` with flags 0. The owner may publish a completed ordinary
application image of up to 32 MiB. It must exclude protected overlays,
credential entry and uninitialized bytes. Read exactly 48 bytes at zero
to pin the newest image. Before the first image expect `EAGAIN`.

| Offset | Bytes | Field |
| ---: | ---: | --- |
| 0 | 24 | Three u64 values for topology, scene epoch and output |
| 24 | 4 | Nonzero u32 serial increasing across topology changes |
| 28 | 12 | Three u32 values for width, height and stride in bytes |
| 40 | 4 | ASCII `XR24` |
| 44 | 4 | Zero |

Pixels are tightly packed, four bytes per pixel, blue, green, red and
an unused byte that Session sets to 255. Use offset `(serial << 32) | byte_index` and count
1–4096. Reads stop at the end. An index past the end gives `EINVAL`.
A different serial gives `ESTALE`. Another header read replaces the pin.
Only the pin and the latest image are retained. The writer never waits
for the reader to finish an image.

Before a layout change, advance the topology generation. This retires
the pin and latest frame, releases holds and settles pending input as
EpochChanged. Read a fresh header before reading more pixels. If a
guarded reply from the old topology remains in the output queue, the
shared core closes the connection because the reply may be partial.
This ends both rights. Bytes already delivered cannot be recalled.

The [C](../tools/probes/desktop_peer.c) and
[Rust](../crates/sophia-session/examples/desktop_peer.rs) probes use the
generic SDKs. The [Session harness](../crates/sophia-session/tests/support/desktop_control.rs)
supplies the projections. Each input peer first runs alone with a signed
input grant and no frame connection. It checks the two output slots
against the fixture. The harness also
runs each input peer alongside each frame reader under a combined grant
and uses the CPU renderer for the two test images.
The [installed reader](sophia-operator-security.md#reading-a-disposable-desktop-frame)
receives only frames. The [input test](sophia-operator-security.md#acting-on-a-disposable-desktop)
drives the focused X11 application without frames. The combined test
also verifies its repaint. All use one isolated software output and
require a fresh composition after approval. Neither probe is a
production client.
