# Broker session

The broker client starts from an exclusively owned, quiescent 9P pipeline and
admitted root: drive `startup::Opening`, transfer its `Opened` result, then drive
`session::Session`. It retains one request independently of journal consumption.
Respond once, acknowledge events explicitly and retry only when requested by the
application; disconnect never reconnects or replays. The supplied-root constructor
does not authenticate the caller. The `broker_peer` example demonstrates the
lifecycle against Sophia's generic export and protected-launch gates. Sophia's
live broker now uses this SDK. Performance acceptance and the full desktop SDK
release audit remain open; [broker parity](../parity/broker.md) records their limits.

## Status

`Session::request_status` and `Session::take_status` read the optional
`status` line on an established session: the server's epoch, the negotiated
revision and the occupancy of this connection's journal when the file
opened. The counts are never the room left. The read moves neither the event
nor the acknowledgement cursor.

Status uses a request slot and a fid of its own. The session's other lanes
can fill three requests (event read, acknowledgement, transaction) and five
fids (root, events, ack, transaction, retained submit), and treat a full
pipeline as fatal. A pipeline with fewer than 4 requests or 6 fids therefore
gets `StatusRequest::NoCapacity` before anything is sent. That answer is
permanent for the connection and changes nothing: the session works as
before at the old minimum of 3 and 5.

`StatusRequest::Busy` means a read is in flight or a result is untaken;
`Status::Unsupported` means an older server refused the walk with `ENOENT`.
Any other refusal, or a line that is malformed or disagrees with the
session, ends the session during dispatch. There is no deadline: bound the
wait and close the session if it expires. The `status` module is provisional
and hidden from the generated documentation.
