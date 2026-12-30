# Shell pixel intake, private version 1

Revision 19 uses bit 28 for a fixed producer source and one trusted
Session intake process per channel. The matched Linux release selects the retained profile
for its bar and the launcher profile for its menu. Comparison builds
keep their existing wire values.

## Selection and startup

On the authenticated shell 9P connection, request revision 19 at both
ends of the range. Accept only the selected profile in the table.

| Shell profile | Required | Welcome at 19 |
| --- | --- | --- |
| Pixel intake fixture | `0x10000781` | `0x10000783` |
| Pixel intake and retained frames | `0x10040781` | `0x10040783` |
| Retained bar with one optional popout | `0x30040781` | `0x30040783` |
| Native launcher | `0x100009a0` | `0x100009a0` |

Reject any mismatch. Never fall back. Use the ordinary revision 8
content layouts for allocation, resource status and retirement, input,
journal sequence and cumulative ACK. Keep connection, grant and channel
authority separate. Preserve the live peer, discrete input policy and
allocation checks. No selection authorizes an owned ring, an image
offer or a pixel stream.

Before producer execution, the trusted launcher reserves one source,
two Session destinations per possible target, the helper and bounded outstanding work. Bind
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
   topology and pixel size. Its length is 88 bytes with one target.
   The popout selection also permits the second entry below. A change outside the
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

## A bar with one popout

Bit 29 selects the two-target profile together with bits 28 and 18.
It changes neither window nor launcher permissions. No other mask
permits a second target. Keep one connection, file, 4 MiB producer
source, helper, outstanding loan and frame stream. Reserve four private
destinations before launch, two for each target. The two targets have
independent readers and repair histories. Before every offer paint the
complete target into the source, even if damage is small.

The permanent first target is a top bar with role 1 and edge 1. A second target must be a
popout with role 2, edge 1, parent index 0 and the acknowledged anchor
on the same output, scale and topology. Check its
parent, allocation limits, coverage, extent and budget before granting
it. A refusal leaves the bar usable. Grant at most one popout at a time.
Install discovery before making the allocation result readable. Read
up to 136 bytes at offset zero on the existing fid after each grant.
Require 88 bytes for the bar alone or 136 for the same bar followed by
a distinct 48-byte popout entry. Match the entire entry to the grant.
A discovery read racing withdrawal may still receive the matching
two-entry record for that grant. Session accepts no further copies
for the withdrawn allocation. Never infer a new grant from a read.

Use one increasing offer number across both targets. Bind each resource
ID permanently to one target. New IDs increase across both targets.
The first generation is 1. Each later use
advances by one, including after cancellation and across popout openings.
No second offer is allowed until release. Use full damage on a new
allocation. Cancel a loan still waiting for a destination after two
seconds. A requested copy keeps its own two-second deadline.

The stream stays bound to the bar. Commit the complete scene in bar,
then optional popout order. Include one full placement for each surface
in that order and the current click targets for both. Name only accepted
resources of the matching target and allocation. Each commit changes at
most one picture and may retire at most one predecessor. When both
surfaces need updates, alternate, starting with a newly opened popout.
Preserve unchanged target identities and bounds across updates.
Associate input with the presented scene. Discard input for a dismissed
allocation, even if the next popout has the same dimensions.

To close, settle any popout loan, commit the existing bar alone with
retirement of the popout picture, then await presentation and resource
release before releasing the allocation. No new pixel loan is needed.
For a dismissed popout, including at lock, Session withdraws input and
visibility immediately. A pending loan or a valid offer racing the most
recent dismissal consumes its number and generation. Cancel it before
SP1Q, or discard a confirmed completed copy after SP1Q. In either case
send ResourceStatus 4, reason 11, zero ordinal and admitted bytes,
then SP1R reason 11. Never release an uncertain loan. Reject a scene
racing dismissal with a terminal outcome and renewed credit. The bar
remains live. A separately accepted picture unused by a rejected or
cancelled scene still needs an explicit retirement. Older or unknown
allocations give no authority. Reopening requires a fresh allocation.

## Reopening a launcher

The launcher keeps its catalog, focus, input, demand and candidate
permissions. It receives no bar or frame stream authority. The sealed
producer source has a capacity of 4 MiB. Each opening uses the exact
extent of the granted allocation within that capacity.

Close disarms offers immediately. An offer still waiting for a
destination consumes its resource generation and settles with cancelled
status and release without a request. If Session already issued SP1Q,
let the original deadline stand. On successful completion discard the
private result before returning the cancelled loan. Never expose that
result to a new opening. A failed or uncertain job ends the grant.

Keep the same open file, source and sequence counters. The old SP1D
remains readable for a discovery already in progress. After settlement,
grant a fresh allocation for a strictly newer opening on the same
output, scale and topology. Replace discovery before making that
allocation result readable. The client reads SP1D again and checks the
new allocation before lending a full image. A new resource ID starts
at generation 1. Each reuse advances by exactly one, including after a
cancelled loan. Retained resources still require their own retirement.
A change of output or topology requires a fresh protected launch.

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

Only the two retained bar selections permit frame transactions. Use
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

The additional `sophia-shell-pull-popout-v1.tsv` rows use connection
41, grant 42, channel 43, topology 5 and output 8 generation 3. The bar
is allocation 1 generation 1 at 1920 by 24. The popout is allocation 2
generation 1 at 340 by 280. Offer 2 lends resource 3 generation 1 for
the popout. The whole request covers 380800 bytes at sequence 12.
Status is 13 and release is 14.
