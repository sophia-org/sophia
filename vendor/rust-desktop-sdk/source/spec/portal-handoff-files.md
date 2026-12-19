# File and URI handoff, trial revision 1

Session admits a single operation on a dedicated
[portal client](portal-client-files.md) connection. A file grant names
one direction, two distinct namespaces, one source generation, the
ordered offer and a local object selected by the owner. A URI grant
names one scheme and an admitted handler. Neither connection discovers
other grants. Ordinary registration, clipboard rights, a policy decision
or a ring binding alone gives no such access. The trial is off by default.

## Opening

Authenticate the portal client stream and attach to its granted root.
Use the grant generation the issuer supplied. For open and save, pair
the descriptor channel described below. Keep 9P on the stream throughout.
A URI handler uses the stream alone. Walk `handoff-v1` and open it once
for reading and writing (flags 2). A missing name means unavailable.
A second open cannot claim the operation.

Use msize of at least 8192 and iounit of at least 4128 if nonzero.
Use offset zero, a read count of 4128 and one outstanding operation.
An idle read returns EAGAIN. The caller may schedule another poll.
A file offer waits for the authenticated channel. Bound the entire
exchange by a single monotonic deadline at most ten seconds from
client startup. Waiting and polling never restart it. The owner's
grant, security interval and two-second transfer deadline can end it
sooner. Treat any other remote error, malformed reply, clock reversal
or loss of the connection as terminal. Close the dedicated connection
and discard unfinished work. Never retry a selection or resume on a
new connection.

## Records

All integers are unsigned little endian. Check the exact length and
reject trailing bytes, unknown values and mismatched identities. Every
record starts with these 32 bytes.

| Offset | Width | Field |
| --- | --- | --- |
| 0 | 4 | ASCII magic |
| 4 | 2 | Operation |
| 6 | 2 | Type count on an offer, selected index otherwise |
| 8 | 8 | Provisioned grant generation |
| 16 | 8 | Transfer number |
| 24 | 8 | Source generation |

All three identities are nonzero. The operation is 1 for open, 2 for
save, 3 for http, 4 for https, 5 for mailto and 6 for tel. The peer
checks the expected operation and grant on the first read. It echoes
the complete identity on selection and checks it on every reply.

1. Read one `SHO1` offer. After the header come 1 to 16 distinct
   types in offer order. Each has a one-byte length from 1 to 255
   followed by that many ASCII bytes. A type has two nonempty parts
   separated by one slash. Each starts with an alphanumeric character
   and contains only alphanumerics and `!#$&^_.+-`. This profile
   excludes parameters. Compare the bytes exactly. A URI offer has
   just `text/uri-list`.
2. Choose an index from 1 to the offered count or use 0 to cancel.
   For a save, send the descriptor first unless cancelling. Write one
   40-byte `SHS1` record. The last eight bytes are the file length for
   save and zero otherwise. Cancellation always uses length zero.
   Only Rwrite count 40 acknowledges submission. Cancellation ends
   here. Acknowledgement of a selection does not establish success.
3. Poll for one `SHR1` receipt. It repeats the selected index. At
   offset 32 it carries the actual byte count as a u64. For files
   the record ends at byte 40 and a save must match the selected
   length. For open, receive the matching descriptor before exposing
   the result. URI receipts append exactly the counted URI bytes.
   No operation can return a second receipt.

## File channel

Use the granted directory's `transport` Unix SEQPACKET endpoint on
Linux. Pair it with the stream by the same random 32-byte abstract
name on both sockets, as for local transport discovery. Verify the
socket types, peer credentials and process identity on both ends.
Session matches exactly one live attachment and rechecks its
Factotum grant, endpoint, audience, namespace and generation. This
binding consumes the side channel. Neither end offers a ring or
reuses a prior pairing. If pairing or verification is unavailable,
refuse the file transfer.

Pass one 40-byte `SHF1` packet with exactly one SCM_RIGHTS descriptor.
Its fields from offset 4 match the corresponding save selection or
open receipt. Use close-on-exec on receipt. Reject a short or truncated
packet, truncated control data, unexpected control messages or any
other descriptor count. Close all received descriptors on error.
Only a sealed regular file is eligible. Check F_SEAL_WRITE,
F_SEAL_GROW, F_SEAL_SHRINK and F_SEAL_SEAL before checking its exact
size. Accept 0 through 65536 bytes inclusive. Read from offset zero
independently of the sender's file position. Neither an access mode
nor F_SEAL_FUTURE_WRITE proves immutability. An empty transfer still
requires a sealed descriptor. No file data, local pathname or descriptor
number travels in these 9P records.

The owner pins the approved local source or destination directory.
It accepts a single local name, refuses links and directories and
never resolves a peer-supplied name. Open returns an immutable snapshot.
Save stages privately and publishes the whole result without replacing
any existing name. Unsupported filesystems fail closed. Cancellation
or failure discards unpublished data. A lost receipt does not undo an
already published file or recall a descriptor already sent.

## URI delivery

Deliver one URI of 1 to 2048 visible ASCII bytes, with no backslash.
Its exact lowercase scheme must match the admitted operation. Require
`http://` or `https://` and a nonempty authority before any slash,
question mark or fragment. Require nonempty content after `mailto:`
or `tel:`. Pass the original bytes as data to the selected handler.
Never expand commands, follow a remote pathname, interpret a file URI
or choose another handler from the payload.

## Authority and lifetime

The [portal owner](portal-authority.md) checks both namespace rights,
the exact direction and policy, source generation, offer and selected
type. It admits one transfer through revision 1. Collect and validate
the whole payload before the effect. Text types require UTF-8.
Recheck the original security interval and binding at execution and
while delivering guarded 9P bytes. Clunk, disconnect, expiry, replacement
or revocation prevents later effects. A failed attempt consumes the
selection. Session can authorize another attempt only with a new grant.
