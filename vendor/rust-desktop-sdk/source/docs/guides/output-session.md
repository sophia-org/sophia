# Output session

The developing output client also exposes `Connecting::direct` and `attached`.
Drive startup with caller-monotonic milliseconds and a byte budget, then transfer
the ready session once with `take_session`. Consume retained events explicitly;
topology publications are exposed only after their exact object reaches EOF and
clunk. `topology` borrows the verified snapshot without a deep-copy handoff.
Proposal admission returns custody tickets, not proof of committed topology.
See [output parity](../parity/output.md) for remaining qualification gates.

## Status

`Session::request_status` asks the server for its one-line view of this session: the epoch,
the selected capabilities and how many unacknowledged events it holds for
this connection. Keep dispatching and call `Session::take_status` after each turn; it returns
`None` until the read completes. An older server without the file gives
`Status::Unsupported`.

The counts are occupancy when the server opened the file. They are not the
room left: an outcome reserved for an outstanding proposal is not counted
until it is recorded. Request again for a fresh count.

The read uses the session's own connection and moves neither the event nor
the acknowledgement cursor. It has its own fid, so it never delays the
topology fetch a publication owes. A request returns `Ok(false)` while a read is
in flight or a result is untaken; a result nobody took holds nothing on the
wire and blocks only the next request.

A malformed line, one that disagrees with the negotiated epoch, capabilities
or journal limits, or any refusal other than a missing name at walk ends the
session during dispatch, whether or not the result is taken.

There is no deadline. A server that never answers leaves the request in
flight. Bound the wait yourself and close the session if it expires; the
acknowledgement timer is unrelated and must not be used for this.

`api` names only the contract version. Neither it nor `status` states the
capabilities a server offers before negotiation.
