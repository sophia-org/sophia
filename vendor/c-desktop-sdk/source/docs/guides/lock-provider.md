# Lock provider

The lock API is experimental. The pinned contract (Sophia's signed master
merge `61d545c90`, see [the provenance record](../provenance.md)) still marks itself as revision 1
(draft), and Sophia has not yet accepted it explicitly. It can change
incompatibly before that acceptance. `compatibility.json` sets
`lock_files=false` until the contract is accepted. The permanent production
export and protected revocation gates have passed; see [lock parity](../parity/lock.md) for their
scope. This does not accept the draft contract or qualify physical locking.
`sophia_lock_files.h` encodes and decodes the records in
`spec/sophia-lock-files-v1.kdl`, checked against Sophia's golden records.

`sophia_lock_client.h` owns one lock provider attach: it reads `api` and
`limits`, negotiates (with any UI chords), and handles submission custody,
cumulative acknowledgements and lock object fetches. CPU pixels use the
revision-2 adapter in `sophia_lock_image.h`. Negotiated, Refused and Submitted are consumed internally;
every other event is acknowledged only after the caller consumes it. An
ObjectPublished is presented only after the SDK has read that exact lock
object. One whose object was already replaced is consumed unread, because
the newer object's announcement follows it. A provider renders only: it never
sees the secret's characters and cannot enter or leave the locked state. The
client does not discover the socket (`SOPHIA_LOCK_9P_SOCKET`) or reconnect;
a replacement process gets a new connection and a new client.

## Sealed lock images

Attach `sophia_lc_image` after initializing the client and before Negotiated.
Poll its descriptor beside the role descriptor, call image dispatch after role
service, and honor its timeout. `sophia_lc_image_begin` takes the sealed source
only on success. Observe ResourceStatus and SourceReleased before forgetting a
settled offer; Accepted alone does not end source custody. The metadata's
admission epoch is the lock epoch. Byte-upload helpers have been removed.
