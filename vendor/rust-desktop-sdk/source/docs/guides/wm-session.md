# WM protocol and session

To check journal usage once the session is ready, call
`Session::request_status` with an absolute deadline. Continue normal
dispatch and call `Session::take_status` after each turn. It returns
`None` while pending. If an older server lacks the file, the result is
`Some(Status::Unsupported)`. A malformed line or a disagreement with the negotiated epoch
or capabilities ends the session.

Taking the result frees the shared snapshot slot. A status read uses the
existing connection and leaves the event and acknowledgement cursors alone.
Request it again for a fresh count.

The WM protocol crate includes negotiation, profile handoff, snapshots,
configuration, projection, Cycle events and outcome records. Its schema and
golden corpus match the C SDK's pinned contract. Encoding a valid record does
not establish custody or a committed scene. See [WM parity](../parity/wm.md) for
the session's production evidence and remaining qualification limits.

Start the developing WM client with `Connecting::direct` for a supplied-admission
socket or `Connecting::attached` for an authenticated pipeline/root. Drive
`dispatch` until `ready`, then call `take_session`. Version, file opening and
role negotiation share the original absolute deadline; constructors perform
no socket I/O. Direct startup is never an authentication fallback.
WM requires at least eight request slots, sixteen fids, msize at most 64 KiB,
and input capacity of twice the negotiated msize plus 64 bytes for concurrent
event/snapshot reads and scalar replies. Handoff requires no unfinished traffic
and the exact sole root. Default pipeline bounds satisfy these requirements.
Drive it with monotonic milliseconds and a byte budget; inspect socket interests
and the wake deadline before sleeping. `event` retains one application head
until `consume`. `submit` returns a local custody ticket; `custody` distinguishes
Submitted from refusal and uncertain disconnect. Submitted does not establish
scene commit. Call `request_snapshot` while its Cycle is the retained head;
the request freezes the expected epoch, transaction and scene generation before
the event is consumed. `snapshot_result` borrows the verified object only after
EOF and clunk; `release_snapshot` frees the result for another fetch. One fetch
or retained result is allowed at a time. The generic `wm_conformance_peer`
example passes Sophia's supplied-admission production adapter/worker exchange
alongside the independent C peer. Protected launch, terminal-error coverage and
full WM qualification remain separate gates; see [WM parity](../parity/wm.md).
