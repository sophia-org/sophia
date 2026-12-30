# One 9P pixel file for windows and components

This private profile uses the same `pixel-pull-v1` file, records and
source loan for both roles. The matched Linux release selects it for both roles.
An unsupported launch fails closed. The ordinary comparison build keeps
its earlier protocol. Switching releases is an operator decision.

| Step | Component | Application |
| --- | --- | --- |
| Authority | Shell login, allocation and output | Application login, window and acknowledged Configure |
| File | `pixel-pull-v1` in the role root | `windows/<name>/pixel-pull-v1` |
| Discovery | Read SP1D | Read SP1D |
| Offer | Write SP1O | Write SP1O |
| Request, outcome and return | Read SP1Q, ResourceStatus and SP1R from the existing journal | Read the same three records from the window's pixel file |
| Visible lifetime | Scene and resource retirement | Window queue, replacement and final reader |

The [record rules](sophia-shell-pull-v1.md) apply to both. Both use
the same [record layouts](../protocol/sophia-shell-pull-v1.kdl) including
the ordinary 88-byte ResourceStatus envelope with the offer number
as transaction. Validate each authority independently. One source is
lent at a time. SP1Q describes the rectangle Session chose to read.
The helper reads the source directly into the free image. No pixel,
pointer or descriptor travels on 9P. The producer makes no per-frame
call on a second transport.

## Binding an application

Session selects the grant before login for an admitted program. The authenticated connection
discloses `pixel-channel-pull-v1`. Reuse the application Channel and
ChannelReady record layouts. Use Hello version 19 before Create, with
the connection epoch and channel generation from discovery and no fd.
This selection makes no backing guarantee to the producer. Disable
ring and frames files for the connection. Never retry another version.

After the first acknowledged Configure, reserve the source and both
destinations for that window. Send a single read/write source descriptor
on the authenticated local image socket with an exact copy of SP1D.
The receiver must match the packet to the file discovery and validate
the backing before use. Allow a single producer mapping in the private
trial. Keep the source charge through the lifetime of both owners.
No per-frame confirmation uses this socket.

Open the window's pixel file once for reading and writing. Use one
whole record per operation with offset zero. Reads wait for the next
record. Retain at most one submitted offer and four pending responses.
The initial read is discovery. Read the release before another offer.
Window event acknowledgments remain on the events file. The pixel
sequence starts at 1 and advances by one per response, including status.
Reading a response does not authorize presentation.

A window identifies its allocation by the numeric window name and 1.
The route fields hold the channel generation and content grant epoch.
They disclose no physical output. The topology field is the applicable
Configure serial. Discovery gives the first serial. Offers must echo the
serial they answer, even if the dimensions stay the same. Validate the
live serial, channel, grant, authenticated worker and surface before
dispatch and again before publication. The window target has one resource
ID and increasing generations. Limit a frame to 4 MiB for this status
layout. A resize beyond the allocation needs new admission.

A waiting offer may be cancelled before SP1Q when no destination is
available, a Configure supersedes it or intake is suspended. Only in
that case may ResourceStatus be the first response. Require status 4,
reason 11 (Cancelled), next ordinal 0 and zero admitted bytes. Require
the matching SP1R with reason 11 before reuse. The two responses occupy
consecutive sequence numbers. The offer number and resource generation
are consumed. No copy was issued and the prior image remains current.
Coalesce updates and retry with a fresh number and generation after a
bounded delay. A cancellation grants no presentation or resource credit.

A completed copy superseded by Configure may return cancelled status
and SP1R without publication. Revoke a lost grant and abandon any
uncertain loan without a reusable release. Keep the last accepted image
through its last reader. The shell's optional retained scene operations
are outside the shared pixel file.

The [window example](../protocol/golden/sophia-window-pull-v1.tsv)
uses connection 41, grant 42, channel 43 and window 7 at 1920 by 512.
The second offer answers Configure 4. Resource 1 has generation 2.
Request, status and release occupy sequences 4, 5 and 6. Both SDKs
also check the [component example](../protocol/golden/sophia-shell-pull-v1.tsv).


The [waiting cancellation](../protocol/golden/sophia-window-pull-cancel-v1.tsv)
uses the same second offer. The status has sequence 4 and the return has
sequence 5. The next offer is number 3 with generation 3 and its first
response has sequence 6.
