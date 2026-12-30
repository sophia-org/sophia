# Shell transfers into Session storage, version 1

Revision 18 assigns bit 27 (`SESSION_TRANSFER`) to a bar that supplies
pixels on request. This is a default-off conformance profile. No host
qualifies for production. The profile replaces the private revision 16
experiment. Revision 14 still describes a mapped ring.

## Admission

Use the authenticated shell 9P connection. The client asks for exactly
revision 18 at both ends of its range and requires exactly `0x08000781`.
The only valid welcome selects 18 and grants `0x08000783`. Require
the same protected peer, live connection and content grant, discrete
input policy and allocation authority throughout. Retain the ordinary
shell bar records for those functions, including allocation, journal,
resource status and retirement. Use the revision 8 content record layouts.
Neither side may infer an image revision from 18. No image channel,
mapped handle, drawing, frame transaction or extra capability is
authorized. Refuse any other combination. Never retry on the same
connection under a different profile.

After welcome and before requesting its allocations, the producer
connects once to the local Unix stream `pixel-v1.sock` beside the role
socket. The owner checks that it is the same protected peer. After the
allocation results, open `pixel-transfer-v1` once for reading and writing.
The control file belongs to that connection alone. Read discovery at
offset zero. Write one complete offer at offset zero. All control and
events stay on 9P. Only the requested payload and its prefix use the
stream. The producer never receives access to Session storage.

## Records

The layout in `sophia-shell-transfer-v1.kdl` is normative. Each control
record and each ST1 event begins with four ASCII bytes, its exact total
length and the connection epoch, content grant epoch and channel ID.
All integers are little-endian. IDs, generations, offer numbers and
sequences are positive. Reserved fields must be zero. Reject truncated,
overlong or stale records and any mismatch of identity or generation.

* **ST1D** gives the topology generation and one or two targets.
  Derive the count from the length, exactly 88 or 136. Each target
  names one live allocation and output, their generations and the
  allocated pixel size. Outputs and allocations must be distinct.
* **ST1O** offers an immutable source for the duration of the transfer.
  Match one target and the topology. Numbers increase strictly across
  the channel. Resource IDs stay with one target and generations increase
  on reuse. At most one offer per target can be pending. Format 1 uses
  premultiplied BGRA bytes and a stride of four times the width. Damage
  is a nonempty rectangle inside the image. The first offer for each
  target must cover the whole image. Check bounds and all products
  before use. Reserve journal space for the request, status and release
  before accepting an offer.
* **ST1Q** requests a rectangle, possibly the whole image even for small
  damage. Exactly one request can be outstanding on the stream. Check
  the offer and resource identities, rectangle and byte count. Respond
  with the matching offer number and byte count, then exactly four bytes
  per pixel, tightly packed in row order, without padding. Never send
  ahead of a request.
* **ST1R** ends the source loan. The ordinary ResourceStatus for the
  same transaction (offer number) and resource comes first. Success
  requires acceptance for the full resource extent and reason zero on
  release. Failure carries the content reason. A waiting offer may be
  cancelled before a request. An issued transfer that fails ends the
  channel. Do not replay an ambiguous stream.

Read ST1Q and ST1R among ordinary journal events. Check the next sequence
across both kinds of event and acknowledge cumulatively. Source release
does not retire a resource. Follow the shell retirement rules and wait
for ResourceReleased before reusing a retained identity. Session keeps
accepted bytes immutable and charged until the last reader returns.

## Limits and evidence

Check the grant, topology, cancellation and original deadline again
before publication. Keep two private destinations per target and never
wait for a busy reader on the Session thread. Revoke the channel on loss
of authority. Production requires the shared pixel contract's four host
guarantees, including bounded queue costs and independent progress. A
successful conformance run confers no host authority.

The four rows in `sophia-shell-transfer-v1.tsv` use connection, grant
and channel 41, topology 1, one 1920 by 24 target, and offer, allocation,
output, resource and generations 1. The full frame contains 184320 bytes.
The request is sequence 9, status 10 and release 11. These sample values
do not imply that the three authority IDs must be equal.
