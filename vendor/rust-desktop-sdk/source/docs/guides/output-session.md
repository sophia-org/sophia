# Output session

The developing output client also exposes `Connecting::direct` and `attached`.
Drive startup with caller-monotonic milliseconds and a byte budget, then transfer
the ready session once with `take_session`. Consume retained events explicitly;
topology publications are exposed only after their exact object reaches EOF and
clunk. `topology` borrows the verified snapshot without a deep-copy handoff.
Proposal admission returns custody tickets, not proof of committed topology.
See [output parity](../parity/output.md) for remaining qualification gates.
