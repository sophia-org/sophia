---
id: 7guxpmjw
date: 2026-12-18
kind: adr
status: proposed
tags: [adr, portal, clipboard]
---
# Negotiate larger clipboard transfers before collecting bytes

## Context

Both [requester](../../sophia-portal-files.md) and
[recipient](../../portal-client-files.md) limit a complete clipboard
object to 65,536 bytes. X INCR and 9P offsets already split a transfer
into pieces. Neither lets a peer infer a larger object limit.

## Proposed decision

Try a fixed clipboard profile for [t359](../plans/queue-16-portals-and-confined-applications.md#t359).
Revision 2 means a 1 MiB object, at most 16 KiB per write or read
and one outstanding payload operation per peer. These are trial
ceilings. A 1 MiB object crosses both the v1 limit and the X
single-property threshold. Keep the current two-second deadline
for the whole paste, including negotiation.

1. The registered source and recipient must both opt in. Bind their
   capabilities to the existing admission and generation. The owner
   refuses revision 2 if either adapter lacks support or if the owner
   has a lower configured ceiling. A grant still requires the exact
   direction, type, selection generation and recipient.
2. A requester requiring the larger limit sends the existing
   `Negotiate(2, 2)`. A v1 owner can decode it and answer `Refused`.
   Keep `limits` and the envelope unchanged. Only a matching
   `Negotiated` for revision 2 and this epoch selects the profile.
   Keep v1-only requests and clients on v1. Never truncate, retry
   on another connection or combine grants to make a large paste.
3. Keep one upload slot. Reserve the declared size before accepting
   bytes. Bound each write by the negotiated message size minus the
   23-byte Twrite header and any nonzero writer iounit. Wait for
   the complete Rwrite before sending the next range. Check expiry,
   lock revision, policy, namespace rights and owner generation at
   every range and before handing off the complete object.
4. A native recipient signals support by holding a new read-only
   `clipboard-v2` fid open on its authenticated root. Its snapshot
   describes the profile. Bind the offer to that open instance.
   Clunk, disconnect or a new epoch invalidates the offer. Publish
   larger objects through a separate `transfer-v2` name only on
   that binding. Refuse a v1 read of a larger object. Old fids
   remain bound to their original Qids. Check the lease on each
   read and before delivery, as for `transfer` today.
5. X authority may advertise support only when it can both receive
   and deliver INCR. Stop at the cumulative limit even if the
   source advertised a smaller lower bound. Keep an unknown-length
   conversion bounded until its final empty chunk supplies the exact
   size. Use a fresh lease check for each recipient delete.

Only a complete, validated object may replace the previous value.
Failure before installation leaves it alone. After installation,
revocation stops future delivery. It cannot recall bytes already
read. The [common owner](bdxxcof6-unify-portal-transfer-authority-across-protocol-adapters.md)
alone settles the grant. Transport selection conveys no permission.

## Alternatives

Raising the v1 limit would let an old recipient encounter an object it
cannot read. Publishing partial bytes would lose the previous value
on malformed UTF-8, cancellation or an incomplete final chunk.

## Acceptance and connections

No revision 2 support is advertised yet. Before rollout, specify the
wire fixtures and account for concurrent staging, retained objects
and replacement across registrations. Test 65,536, 65,537, 1,048,576
and 1,048,577 bytes with independent C and Rust peers, including
previous clients against the new owner and new clients against v1.
Exercise both X selections and byte orders, pressure, missing final
chunks and every interruption above. Keep capture and other transfer
kinds on their existing contracts.
