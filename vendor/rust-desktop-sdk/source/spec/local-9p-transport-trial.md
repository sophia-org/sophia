# Local 9P transport, version 1

On December 18, 2026, niltempus chose automatic selection for eligible
inspection connections. This changes the rollout decision. The measured
CPU limits remain unmet. The 72-byte handshake and transition rules
approved on December 16 still apply.
The [existing panel](sophia-control-ring.md) continues to negotiate on
its authenticated image channel with its original five identities.
See the [transport decision](notes/decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md)
and [qualification criteria](notes/plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md).

## Eligibility and discovery

Use ordinary 9P2000.L for version, authentication, attach and role
discovery. Selection is automatic in the SDK. The first eligible pair
is a read-only inspection client and its Session export on Linux with
compatible byte order and lock-free aligned 64-bit atomics. Both SDKs
must keep the same file API, poll integration and observable errors.
The portal recipient is eligible in Session's `portal-transport`
trial. Provisioning, the relay, remote transports and unsupported
hosts remain on sockets. No role or pixel right follows from
transport selection.

For an independently issued inspection grant, the SDK entry points
are Rust `Namespace::open_inspection_snapshot` and C
`sophia_ns_inspection_open`. Call once on a worker after authentication
with the pinned directory and a quiescent role connection whose only
fid is the attached root. The opener takes at most three seconds in
total, including the existing switch deadline. It opens the dedicated
channel first, then walks and opens `snapshot` read-only on the stream
so Session can pair the channel before discovery. With only two fid
slots it skips the channel and opens the snapshot on the stream.

For an independently granted `portal-client` root, Rust
`Namespace::open_portal_api` and C `sophia_ns_portal_open` use the
same sequence and deadline with the read-only `api` file in place
of `snapshot`. A directory may serve both roles through one listener.
Each stream needs its own channel, grant and switch. A host that
offers queues only for inspection must keep the portal file readable
over its original socket. Only the role's own admission can authorize
discovery. Neither opener requests a capture or reads a payload.

The caller gets the same open fid on either transport. No transport
flag is needed. Keep the socket for liveness. A failed peer check,
timeout or ambiguous switch ends the attempt. Retire the connection
without replay. Existing clients that use only the socket still work.

Only a currently admitted role connection may walk the name
`transport-ring-v1` from its attached root. Use a dedicated read-only
fid. Until the SDK has both an eligible endpoint and a separately
authenticated descriptor path it stays on the socket. Old clients need
never walk the name. ENOENT at discovery, an unsupported host or a clean
preparation refusal leaves the original authorized stream usable. A
permission error never authorizes another route.

Use a private AF_UNIX SOCK_SEQPACKET channel per attempt. The test
supervisor can pre-bind a socketpair to this connection and its current
grant. For a provisioned observer, resolve the proposed `transport`
endpoint inside its admitted directory. The host must bind both ends to
the same service instance, peer process and role admission as the stream.
Check the kernel peer credentials and live process handles, current view,
audience and all applicable custody requirements. The client must verify
the same trusted service as on its role connection. Decline discovery
where these checks are unavailable. A pathname, UID, PID number or
record by itself cannot satisfy the binding. Recheck before mapping,
before commitment and through every guarded delivery. Never send
descriptors on the 9P bytestream.

## Trial records

Read exactly 72 bytes at offset 0 on the discovery fid. A successful
Rread carries Prepare. Send Offer as one datagram, then receive Ready
as one datagram. Each packet repeats the host's entire binding. Read
integers as little endian. No padding or trailing bytes are allowed.

| Offset | Bytes | Field |
| --- | ---: | --- |
| 0 | 4 | Unsigned total length 72 |
| 4 | 4 | ASCII `T1PR`, `T1OF` or `T1RD` respectively |
| 8 | 8 | Connection generation inside this Session |
| 16 | 8 | Current role grant generation |
| 24 | 8 | Generation of the dedicated descriptor channel |
| 32 | 8 | Single-use switch generation |
| 40 | 32 | Session-issued one-use random challenge for the admitted stream |

All generations are nonzero. Allocate checked generations and a fresh
kernel-random challenge for each reservation. Retire the binding on
close, cancellation, timeout or switch. Never log the challenge. Require
the right direction, exact outstanding tuple, challenge and channel
owner together. Compare the challenge in constant time. Reject stale,
cross-connection and repeated packets. Reject a second Offer even with
the same descriptor. Discard an unbound stranger without invalidating
the named client's reservation. Once bound, a malformed exchange or
identity failure closes the affected connection.

Prepare carries no rights. Each datagram carries one SCM_RIGHTS message
with exactly one descriptor. Adopt close-on-exec. Reject data or control
truncation, unrelated control messages, extra rights, a file already
registered to a live mapping, or the local file itself. Close all acquired
rights on every failure path. Check file identity, seals, exact extent
and zero cursors before accepting the peer. The host creates a fresh
outgoing mapping for every connection. A hostile client could retain
access to its own storage. Never trust any value in that storage or
place a server reply there.

The [literal fixtures](../crates/sophia-9p/tests/support/transport-v1.txt)
give each name, descriptor count and hex bytes. The sample identities
and challenge are deliberately predictable. The
[model](../crates/sophia-9p/tests/transport_contract.rs) rejects a
mutation at each byte, every truncation, an extra byte, wrong direction
and incorrect rights counts. These are test values only.

## Ownership and transitions

Reserve the connection, grant and Session budgets together before
returning Prepare. Start an absolute two-second monotonic deadline at
reservation. Recheck it in each setup transition even if service of
the timer was delayed. Nothing extends it. The SDK finishes a partial
ordinary request before the barrier and holds subsequent requests in
their existing bounded client queue. Keep the same 9P connection object
and export throughout.

| State | Permitted transition | Result |
| --- | --- | --- |
| Socket | Prepare accepted | Prepared. Reserve one pair. If full return EAGAIN with no reservation |
| Prepared | Local allocation fails before any Offer attempt | Clunk the discovery fid on the socket. Release on clunk and continue only after Rclunk |
| Prepared | Send Offer and the client's sealed file | Offered. A send of uncertain outcome is terminal |
| Offered | Host validates and sends Ready with its sealed file | Ready. Neither endpoint may publish yet |
| Ready | Client validates and appends Tread at offset 1, count 1 | Draining. End ordinary socket requests at this exact boundary |
| Draining | Host finishes all earlier queued replies, then Rread with one ASCII R | Keep each delivery guard through short writes. Only the last byte transfers ownership |
| Confirming | Client consumes R and sends only Tclunk of the discovery fid on the ring | Retain pending reads. Require this complete first request and its matching Rclunk on the ring |
| Confirmed | Host publishes Rclunk and client consumes it | Each side resumes ordinary work after its confirmation. The socket carries hints and hangup only |
| Any live state | Revocation, peer loss, bad state, setup timeout or ambiguous transfer | Closed. Cancel or settle once, disarm, unregister, unmap, release all charges once |
| Closed | Any late event | Discard. Reconnect only through fresh authentication |

Freeze new dispatch and pending-read retries at the barrier. A partial
or extra socket request behind it is an error. A pending read that has
no queued answer keeps its original fid, tag, credit and deadline. On
resumption it competes with Tflush under the existing 9P rules. A flushed
unanswered read cannot later reply. An already queued answer precedes
Rflush, including across a short write. Never reinterpret a hint as a
request or replay an operation whose reply may have been lost. Close
cannot retract bytes already visible to a peer. Drop partial fragments
and consult the role's own recovery rules for unknown outcomes.

## Queues, waits and bounds

Reuse the [panel mapping and publication rules](sophia-control-ring.md)
unchanged. Each endpoint writes its own 66,048-byte mapping only. Its
tail publishes outgoing fragments and its head returns incoming credit.
Keep local cursors private. Reject unsigned wrapping distance over 16
before any slot access and lengths outside 1 through 4,096. Copy aligned
atomic words into private memory once. Decode only the resulting bytes.
The private stream decoder handles split lengths, coalesced requests
and wrap while enforcing the negotiated msize. A fragment never changes
message, authentication or journal limits.

Use sequentially consistent publication, wait flags and cursor recheck.
Register readable, writable or both, then recheck all selected conditions
before sleeping. Check the peer's interests after publishing data or
credit. A saturated hint socket already has a wake pending. Drain stale
hints within the visit budget and consult cursors again. A hint never
creates credit. Treat hangup and failed waits as terminal. Keep expiry,
revocation and unrelated clients serviceable while a reader stalls.

Allow one pending or active pair per connection,
eight per grant and 32 per Session. Charge two page-rounded mappings
per pair, 139,264 bytes on 4 KiB pages, or 4,456,448 bytes for 32 pairs.
Allow at most one descriptor channel, two transient mapping descriptors,
one private 4,096-byte fragment per direction and 256 bytes of pending
record storage per reservation. Drop file descriptors after mapping and
the side channel after confirmation. Budget the socket and its local
readiness eventfd for the lifetime of the transport. Count unbound channels
against the setup limits from accept, with the same absolute timeout,
and refuse any that cannot be charged to the admitting view. Keep the
existing connection, role, pending-tag and byte limits in force. The
lowest applicable limit wins. No extra queue for a blocked peer.

Visit at most four fragments per direction per turn within the owner's
existing work budget. Rotate ready peers. Park a full writer on returned
credit without holding a lock or polling socket writability. Test
progress with one stalled peer and a second ready peer. These numerical
limits still apply after the [rollout decision](notes/plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351).
