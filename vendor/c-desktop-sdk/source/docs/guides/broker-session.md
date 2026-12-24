# Broker session

Broker sessions now retain their submit handle across responses. The private
fields in public transaction storage have changed; rebuild consumers and
foreign-language bindings with matching headers. Receipt acknowledgement,
assembly cleanup and retry semantics are unchanged; see [API parity](../parity/api.md).

The developing broker API (`sophia_broker_session.h`) retains one request and
submits its one- or two-row response atomically. Startup borrows a quiescent 9P
client and an admitted root; it does not authenticate the caller. The caller
drives progress and acknowledgements, chooses explicit retries and closes the
borrowed descriptor on failure. The session never reconnects or replays work.
Independent C/Rust peers pass Sophia's generic export and protected-launch gates.
Sophia's live broker now uses the Rust counterpart. Performance acceptance and
the full desktop SDK release audit remain open. See [broker parity](../parity/broker.md).

## Status

`sophia_br_request_status` and `sophia_br_take_status` read the optional
`status` line on an established session: the server's epoch, the negotiated
revision and the occupancy of this connection's journal when the file
opened. The counts are never the room left. The read moves neither the event
nor the acknowledgement cursor.

Status uses a request slot and a fid of its own. The session's other lanes
can fill three requests (event read, acknowledgement, transaction) and five
fids (root, events, ack, transaction, retained submit), and treat a full wire
as fatal. A wire with fewer than 4 requests or 6 fids therefore gets
`SOPHIA_BR_NO_CAPACITY` before anything is sent. That answer is permanent
for the wire and changes nothing: the session works as before at the old
minimum of 3 and 5.

`SOPHIA_BS_BUSY` means a read is in flight or a result is untaken;
`available == 0` means an older server refused the walk with `ENOENT`. Any
other refusal, or a line that is malformed or disagrees with the session,
ends the session during dispatch. There is no deadline: bound the wait and
close the session if it expires.
