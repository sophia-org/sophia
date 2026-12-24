# Output codec and session

`sophia_output_files.h` encodes and decodes the output file records in
`spec/sophia-output-files-v1.kdl`. A published Topology is authoritative, so
decoding also applies the snapshot invariants in `spec/sophia-output-files.md`;
proposals decode structurally and reach the server's topology owner for
semantic validation.

`sophia_output_session.h` owns one output attach: bootstrap, negotiation,
submission custody, cumulative acknowledgements and topology fetches. Each
ObjectPublished event is presented only after the SDK has read that exact
object (matching Qid path and epochs) and released its handle, so the ack
that follows consumption never precedes the full read. The next proposal opens
its transaction only after the previous Submitted is acknowledged. EAGAIN
retries identical bytes; other refusals settle the ticket. A negotiation
refusal ends the session after its acknowledgement.
`sophia_desktop_output_environment` requires `SOPHIA_OUTPUT_9P_SOCKET` and
refuses the retired `SOPHIA_OUTPUT_SOCKET`.

Revision 1 does not publish a head's current transform or VRR policy, and a
proposal restates them for every enabled head. Callers must obtain explicit
values rather than defaulting them.

## Status

`sophia_os_request_status` asks the server for its one-line view of this session: the epoch,
the selected capabilities and how many unacknowledged events it holds for
this connection. Keep dispatching and call `sophia_os_take_status` after each turn; it returns
`SOPHIA_9P_AGAIN` until the read completes. An older server without the file gives
`available == 0`.

The counts are occupancy when the server opened the file. They are not the
room left: an outcome reserved for an outstanding proposal is not counted
until it is recorded. Request again for a fresh count.

The read uses the session's own connection and moves neither the event nor
the acknowledgement cursor. It has its own fid, so it never delays the
topology fetch a publication owes. A request returns `SOPHIA_9P_BUSY` while a read is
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
