# Notification files, trial revision 1

A sender may post one notice and replace it while it is live. A
separately admitted presenter may read the oldest live notice for its
edge. Session attributes the notice and resolves one action or dismissal
against the target it actually presented. Neither participant can
authorize a transfer, collect a credential, send input or start a program
through these files. The trial is off by default.

## Admission and file operations

Session chooses a direction, checks both namespaces' notification
rights and admits each end on its own [portal client](portal-client-files.md)
connection. Use a provisioned grant, authenticate the stream and attach
to its granted root. Use the grant generation from the issuer. The
sender opens `notify-v1` once for reading and writing (flags 2). The
presenter opens `notices-v1` once for reading (flags 0). A missing name
means unavailable. Neither grant includes policy or file handoff rights.

Use msize of at least 4096, iounit of at least 1536 if nonzero, offset
zero and one whole record per operation. Allow one outstanding operation.
Read with count 1536. EAGAIN on read means idle. The caller can poll
again later. A presenter must remove a notice on an idle reply, expiry
or connection loss. Bound each operation with the caller's monotonic
deadline. Treat clock reversal, a short write, a malformed record,
connection loss or any other remote error as terminal. Never retry a
write, resume a session or replay a result.

Integers are unsigned little endian. Require exact lengths, zero
reserved fields, known values and nonzero identities. The grant in
each record belongs to the reader or writer of that file. Check it
even on the first record.

## Publication

Write one `SNN1` record. Only an Rwrite matching the full length
acknowledges submission. The owner still has to admit the transfer.

| Offset | Bytes | Field |
| --- | --- | --- |
| 0 | 4 | ASCII SNN1 |
| 4 | 2 | Urgency, 1 low, 2 normal or 3 critical |
| 6 | 2 | Number of action labels, 0 through 4 |
| 8 | 8 | Sender grant |
| 16 | 8 | Sender's notice number |
| 24 | 8 | Generation |

After the 32-byte header come a summary, a body and the action labels
in order. Each string starts with its length in bytes as a u16. The
summary has 1 through 128 bytes, the body 0 through 1024 and each label
1 through 64. All strings are UTF-8. Reject the whole record on overflow.
Reject these code points, written in hexadecimal, in every string.

```text
0000..001F 007F..009F 00AD 0600..0605 061C 06DD 070F 0890..0891 08E2
180E 200B..200F 2028..202E 2060..206F FEFF FFF9..FFFB 110BD 110CD
13430..1343F 1BCA0..1BCA3 1D173..1D17A E0001 E0020..E007F
```

The first generation is 1. To replace a live notice, repeat its grant
and number and add exactly one to its generation. Never wrap. A new
generation invalidates the previous target even if the text is identical.
If replacement races a terminal result, the owner refuses the write
with ESTALE. A terminal notice cannot be replaced. Clunk or disconnect withdraws
the sender's notice. Clearing state inside an application has no effect
on desktop dismissal.

## Presentation

Read one `SND1` record. Its first 32 bytes use the publication layout
with magic SND1, the presenter's grant at offset 8, an owner-assigned
ticket at 16 and the notice generation at 24. Tickets start above zero,
increase on each new admission and never exceed 2^61 minus 1. The next
eight bytes hold the source namespace from the admission record. The
next four give 1 through 10000 milliseconds remaining. The next four
are reserved. The same strings as in the publication follow at offset 48.

The presenter may see the same ticket again before expiry. A repeated
ticket must have the same namespace, generation, urgency and strings.
Never display a lower ticket. Measure the lifetime from the start of
the read. A later read may return idle while the owner admits a
replacement. A repeated read can shorten the local deadline and cannot
extend it. Stop displaying a notice at that deadline. A late reply
cannot restore it.

Show the namespace number separately as the source. Render all sender
text literally as untrusted content. Keep notifications visually distinct
from permission questions. A sender's name, title or claim that a password
or approval is needed carries no authority. Never parse markup, interpret
a command, treat a label as a URI or infer a desktop action from text.
Urgency does not extend a deadline or confer priority over another sender.

Use ordinary discrete targets on the admitted [edge](sophia-shell-files.md).
For action index 1 through the number of labels, or 5 for dismissal,
use these values on the dedicated presentation.

| Field | Value |
| --- | --- |
| action kind | 1 |
| target ID | 8 times the ticket plus the index |
| target generation | Presenter grant |
| action ID | Index |

Only the Session-issued activation and its exact, timely Consumed
acknowledgement on the still presented target can settle the notice.
Session checks the ticket, provider, sender and generation again.
A stale or cancelled action carries no authority. Writing to the
presenter's file never selects an action.

## Result and limits

The sender polls for a single 32-byte `SNR1` result. It carries the
current publication's grant, number and generation at offsets 8, 16
and 24. At offset 4 a u16 gives the result. At offset 6 a u16 gives the
selected action index for result 1 and zero for all other results.

| Result | Meaning |
| --- | --- |
| 1 | Activated, index 1 through the number of offered labels |
| 2 | Dismissed |
| 3 | Expired or provider retired |
| 4 | Refused, including policy or capacity |

A sender grant admits one chain of generations and one terminal result.
A publication consumes one place from a queue of sixteen, including
work awaiting the [portal owner](portal-authority.md). Admit at most
one live notice per source namespace and at most two submissions in
any second per source namespace, including replacements. Refuse
excess work without evicting another sender. Display in admission
order. A replacement takes a fresh ticket at the back of the queue.
A notice expires within ten seconds of submission. The transfer must
reach the owner within its ordinary two-second collection budget.

A new presenter cannot read or act on its predecessor's notices.
A changed security interval, revoked grant or lost sender prevents
further disclosure or activation. Recheck buffered 9P replies at
delivery. An expiry or provider change can leave a terminal result
for a still authorized sender. Session cannot recall text already
read by the presenter.
