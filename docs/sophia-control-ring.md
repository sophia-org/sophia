# Rev10 panel control ring v1

A Linux host with lock-free aligned 64-bit atomics may disclose the read-only
`control-ring-v1` file to an authenticated rev10 bar with a current ready
owned pixel ring. The existing image channel must be ready and bound to the
assignee. Walking an absent file returns ENOENT and leaves the socket usable.
The operation grants no image, GPU, or session authority.

On the experimental mapped-frame branch a GPU-denied bar may also discover
this file after negotiating revision 13 frame transactions and registering its
owned pixel ring. The same barrier, identity checks, charges and close rules
apply. The frame startup permission and role selection are still required.

1. Walk and open the file read-only. A one-byte read at offset 0 returns
   ASCII P and starts a two-second monotonic setup deadline. Only one
   upgrade may occupy a connection. Before replying P, the host charges both
   mapping extents to the grant's aggregate source and backing envelopes.
   A budget refusal returns EAGAIN. On that refusal or if the client cannot
   allocate its queue before Offer, clunk the discovery fid on the socket
   and continue there. Close releases any pending charge.
2. The client creates its queue and sends an Offer on the existing image
   SEQPACKET socket. Sophia checks live custody, validates the exact packet,
   maps the client's file read-only and replies with Ready and its own file.
   Each datagram has exactly one SCM_RIGHTS FD, begins with little-endian
   u32 length 48 and four ASCII bytes (Q1OF or Q1RD), then five nonzero
   little-endian u64 words: connection epoch, content grant epoch, channel
   generation, owned ring ID, owned ring generation. Require exact identity
   equality. Reject truncation, extra data, extra rights and unknown control
   messages. Close all received rights on failure.
3. After validating Ready, append a one-byte read at offset 1 to the 9P
   socket output and hold subsequent ordinary requests locally. This read
   returns ASCII R. Sophia pauses request dispatch and pending-read retries,
   drains queued replies through their original delivery guards and switches
   the same 9P connection to the mapped queues. A partial final write
   retains the barrier. The client consumes prior socket replies before R.
4. The client sends Tclunk for the discovery fid as its first mapped
   request and awaits Rclunk before releasing held writes. Existing fids,
   outstanding tags, and journal credits survive. Invalid custody, a
   missed deadline or an ambiguous cutover ends the affected connection.
   Discard partial queued data on disconnect. On reconnect start with
   ordinary 9P and a fresh grant.

Each endpoint owns one 66,048-byte sealed memfd (384-byte header plus 16
slots of 4,104 bytes). Its writable shared mapping is established before
adding GROW, SHRINK, FUTURE_WRITE and SEAL seals. Suppress inheritance of
the local writable mapping across fork. Validate seals and size before
mapping the peer file read-only. The local writer publishes tail at 0, head
for consumed peer slots at 128 and wait flags at 256 (readable 1, writable
2). Slots start at 384. Each contains an aligned native-endian atomic u64
length and 4,096 payload bytes handled as atomic u64 words. Reject lengths
outside 1 through 4,096 or unsigned cursor distances greater than 16.
Copy each fragment into private memory before decoding. Both endpoints
must be on the same host with compatible native atomics and byte order.

Publish cursors, arm wait interests and recheck using sequentially
consistent atomics. Payload words use relaxed atomic access. Check the
peer wait flag after publishing or releasing credit. Notify by writing
a hint to the existing socket only for observed interests. Treat socket
saturation as an outstanding hint and hangup as disconnection. Service
ready local work before sleeping and never poll a ring's ordinarily
writable doorbell socket for credit.
