# Portal policy files, trial revision 1

A policy provider may answer one question at a time. Session chooses
the provider, the eligible directions and the [edge presentation](sophia-shell-files.md).
An [independent grant](portal-client-files.md) admits the provider to
the portal client endpoint. These are separate rights. Neither a shell
connection nor an ordinary portal recipient can authorize a transfer.
The trial is off by default.

## Admission and custody

The owner binds the provider to one provisioned grant and one presented
edge generation. Only the designated endpoint exposes `policy-v1`.
Use an authenticated, attached portal client root. Walk the name and
open once for reading and writing (flags 2). A missing file means
unavailable. A second open while one provider is active gets EAGAIN.
The provider keeps its fid open across questions. Close it or the
connection to withdraw. No new descriptor channel is involved.

The provider displays the source and destination as namespace numbers
from the owner's admission records. It must identify the direction and
operation. The byte count is a hint, never a limit or proof. The owner
omits application labels, MIME strings, payloads and paths. Never accept
a program's name, title or request number as trusted identity. The
provider cannot collect credentials, inject input or start a program
through these files.

All operations use offset zero and whole records. Integers are unsigned
little endian. Reject short records, trailing bytes, unknown values and
nonzero reserved fields. Use an msize of at least 512 and an iounit of
at least 64 if supplied. Only one operation may be outstanding.

## Question

Read 64 bytes. EAGAIN means idle. Schedule another poll on a timer.
Repeated reads of a pending question return the same identities with
the remaining time. A provider must never extend its local deadline
on a reread. Every identity and generation must be nonzero.

| Offset | Bytes | Meaning |
| ---: | ---: | --- |
| 0 | 4 | ASCII `SPQ1` |
| 4 | 2 | operation, as in the portal TransferRequest |
| 6 | 2 | reserved |
| 8 | 8 | provisioned grant generation |
| 16 | 8 | question number, strictly increasing within the grant |
| 24 | 8 | source namespace |
| 32 | 8 | destination namespace, distinct from the source |
| 40 | 8 | source generation |
| 48 | 8 | declared bytes, zero if unknown or empty |
| 56 | 8 | remaining milliseconds, 1 through 30000 |

Operations are 1 clipboard, 2 copy by drag and drop, 3 file handoff,
4 screen capture, 5 screen recording, 6 URI open and 7 notification.
A number grants no support for that operation.

## Answer

Write 24 bytes for the question just read.

| Offset | Bytes | Meaning |
| ---: | ---: | --- |
| 0 | 4 | ASCII `SPA1` |
| 4 | 2 | 1 deny or 2 allow once |
| 6 | 2 | reserved |
| 8 | 8 | provisioned grant generation |
| 16 | 8 | question number |

Only a full 24-byte Rwrite acknowledges the decision. Malformed data
gets EINVAL. A foreign, stale, unread or repeated decision gets ESTALE.
On an uncertain write, short acknowledgement, expiry or terminal error,
discard the question and close the connection. Never replay a decision.

While the provider thinks, the transfer occupies one bounded slot
outside the transfer worker. A second question meets backpressure.
The host cancels the question on loss of either admission, lock,
source replacement, cancellation or timeout. A successor never inherits
it. Denial releases the slot without requesting bytes.

Allow once releases just the held request to the ordinary
[portal owner](sophia-portal-files.md). Only that owner may issue a
grant. It rechecks the original security interval, request, permissions
and source generation. A successful answer cannot promise delivery.
The transfer's own deadline and revocation checks still apply. Existing
requesters keep the paired Submitted and Decision records.
