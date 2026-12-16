# Local grant provisioning v1

This opt-in extension uses an ordinary 9P2000.L connection. One protected
launch receives a private listener in its published view and an inherited
issuer descriptor. Any descendant that inherits the descriptor has the
same issuance rights. A profile without an issuer publishes neither.

## Client exchange

1. Open a fresh Unix stream to `provision` under `SOPHIA_NAMESPACE_DIR`.
   Negotiate 9P2000.L with msize 65536. Attach `sophia-provision-v1` with
   empty uname, no afid and n_uname UINT32_MAX. Read `api` and require an
   exact match with the bytes in `sophia-provision-v1.kdl`, including the
   final newline. Use read-only opens except for write-only `request`.
2. Write one UTF-8 JSON object to `request` at offset zero, for example
   `{"version":1,"operation":"issue","recipe":"inspect","grant":null}`.
   All four keys are required exactly once. Omit no keys and add none.
   Supply null for each unused argument. Recipe names match
   `[a-z0-9_-]{1,64}`. Grant IDs are positive unsigned 64-bit integers.
3. Read the 32 raw bytes of `ticket`. Send one nonblocking datagram on
   `SOPHIA_GRANT_ISSUER_FD` with the matching operation and argument.
   Use the KDL offsets. The packet is 48 bytes plus the unquoted recipe
   bytes for Issue only. Do not send rights, padding or a trailing NUL.
   The ticket, operation, arguments, live issuer launch and current view
   must all match the same live connection. Session drops mismatches.
   Never log tickets. Closing one issuer descriptor after sending releases
   that reference. The consuming SDK call closes it on every exit. The
   borrowing call leaves it open.
4. Read `result` on the original stream. Retry only the read on EAGAIN
   under a bounded deadline. A full issuer queue means unavailable. Never
   replay the write or datagram after an uncertain outcome. Session closes
   an unsettled connection five seconds after accept and an unclaimed
   non-grant result five seconds after settlement. Reads, open fids and
   version negotiation leave these bounds unchanged.
5. For a grant, keep the connection and use the returned directory for
   endpoint discovery. The ordinary launch client sends Tversion to
   discard provisioning fids before attaching `sophia-launch-relay-v1`.
   Early relay attach with live provisioning fids returns EBUSY. The first
   relay attach permanently hides provisioning even across Tversion.
   The existing Factotum exchange and endpoint authorization still apply.
   An exec wrapper closes both inherited launch and issuer descriptors,
   exports the new directory and stream, then replaces itself in place.
   A fork followed by exit of the original process ends the grant.

## Results and authority

The immutable result is a UTF-8 JSON object with the six KDL keys. Session emits
compact JSON in the listed field order, with decimal integers and UTF-8
strings. Backslash, quote and control characters use JSON escaping. The
client may reject a result larger than 16 KiB. Version is 1. Unused fields are null. A successful Issue returns status `granted`,
a positive grant ID, an absolute directory and a lifetime in seconds.
List returns `done` and a `grants` array of at most 16 objects, each with
a grant ID, recipe and whole seconds remaining. Renew, Revoke and RevokeAll
return `done`. The only failures are `unknown`, `unavailable` and `denied`.
Refuse malformed, mismatched and unsuccessful results. Never fall back
to another endpoint. An ended, foreign or invented ID answers `unknown`.

Session binds each issue to the original peer process and stream. Deliberate
stream passing delegates its use while the bound process lives. A grant ends
on peer exit, stream loss, expiry, revocation, loss of issuer or policy,
or loss of the Session or its Factotum connection. A fresh grant always has
a new generation. No reusable secret is stored. A generation or directory
alone conveys no authority. The initial observer may read status and request
screen capture. Every transfer still requires separate approval. There is
no supervisor custody, application input or window-management permission.
