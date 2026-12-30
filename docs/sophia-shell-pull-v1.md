# Shell pixel intake, private version 1

Revision 19 uses bit 28 for a fixed producer source and one trusted
Session intake process per channel. This is a default-off conformance
profile. No installed host is eligible. The original ring and transfer
profiles keep their existing meanings.

## Selection and startup

On the authenticated shell 9P connection, request revision 19 at both
ends of the range. Accept only the selected profile in the table.

| Bar profile | Required | Welcome at 19 |
| --- | --- | --- |
| Pixel intake | `0x10000781` | `0x10000783` |
| Pixel intake and retained frames | `0x10040781` | `0x10040783` |

Reject any mismatch. Never fall back. Use the ordinary revision 8
content layouts for allocation, resource status and retirement, input,
journal sequence and cumulative ACK. Keep connection, grant and channel
authority separate. Preserve the live peer, discrete input policy and
allocation checks. Neither selection authorizes an owned ring, an image
offer or a pixel stream.

Before producer execution, the trusted launcher reserves a source, two
Session destinations, the helper and bounded outstanding work. Bind
that reservation to one protected launch and the same byte and source
accounts used at admission. Give the producer only its own pixel storage.
No pixel descriptor or payload goes over 9P. The Linux experiment uses
a launcher-created, fixed-size memory file. The producer gets read/write
access, the helper gets read access and the display never maps it. Check
the exact extent and the grow, shrink and seal seals. A file supplied
by a client cannot establish this binding. Other hosts must independently
establish the same guarantees or refuse setup.

## One outstanding loan

After the allocation, open `pixel-pull-v1` once for reading and writing.
Read discovery at offset zero. Write a whole offer at offset zero. Use
the exact lengths, offsets and little-endian integers in
`sophia-shell-pull-v1.kdl`. Each record starts with four ASCII bytes, the
total length, connection epoch, grant epoch and channel ID. Check positive
identities, generations, sequences and numbers, zero reserved fields and
every arithmetic operation. Reject stale or malformed records.

1. **SP1D** describes one allocation and output, their generations,
   topology and pixel size. Its length is 88 bytes. A change outside the
   fixed reservation requires a fresh admission.
2. **SP1O** lends a finished image. Match the target and topology. Use
   strictly increasing offer numbers and increasing generations on reuse
   of a resource ID. Format 1 is premultiplied BGRA, four bytes per pixel,
   with stride equal to four times the width. Damage must be nonempty
   and in bounds. Supply the complete image on the first offer and keep
   every pixel available for repair on later offers. Stop writing before
   offering. Reserve space for the request, status and release.
3. **SP1Q** records the rectangle Session chose, possibly the entire
   image. Check the next journal sequence, loan and resource identities,
   rectangle and exact byte count. The producer sends no bytes in reply.
   Session issues one private job to its helper, which reads directly
   into an inactive destination. A partial copy is never publishable.
4. **SP1R** ends the loan after the matching ordinary ResourceStatus.
   Acceptance covers the full resource and uses release reason zero.
   A cancelled waiting offer can settle without a request. A failed
   transfer with uncertain completion closes the channel. Never infer
   release from a timeout, disconnect or presentation.

Read the events on the single shell journal. Acknowledge in sequence.
Source reuse, resource retirement and the final display read are separate.
Wait for ResourceReleased before reusing a retained identity.

## Publication and retirement

Session selects a destination with no readers, checks the job result
and exact byte count, and rechecks grant, target, topology, cancellation
and the original deadline before publishing. The trusted helper must
disable write access before reporting completion. A producer that
changes the source during intake can corrupt its own input. Validate
the destination before publishing and never read the source for display.
On failure keep the last accepted image. Quarantine uncertain writes.
Hold charges until confirmed helper exit and the last reader. Bound the
producer and its aliases separately within the protected launch. A
helper exit gives no receipt for resources still held by the producer.

Only the second selection permits retained frame transactions. Use
the revision 13 frame layouts listed in the KDL, the ordinary submission
receipt and the same journal. Enforce stream identity, one credit,
outcome and close rules. Reference only accepted CPU resources of this
grant. Refuse embedded images before submission custody. Flag 2 permits
predecessor intent. Preserve the previous scene on failure and retire
predecessors after successful replacement and their last use.

## Conformance

The four rows in `sophia-shell-pull-v1.tsv` use authority IDs 41, target
1920 by 24, topology, allocation, output, resource, offer and generations
1. The request covers 184320 bytes. Its sequence is 9, status is 10 and
release is 11. These equal IDs are fixture values. The retained selection
reuses the frame examples from `sophia-shell-transfer-frames-v1.tsv`.
