# Host services SDK parity

File API 2, 2026-12-30, for contract revisions 1 and 2. The contract is
[`spec/sophia-service-files.md`](../../spec/sophia-service-files.md). Sophia
owns admission, demand, expiry and publication.

| Capability | C | Rust |
| --- | --- | --- |
| Records | `sophia_service_decode_api`, `_limits`, `_system`, `_battery`, `_event`; `sophia_service_encode_negotiate`, `_snapshot`, `_battery_snapshot`, `_submit`, `_ack` | The same names in `sophia-service-protocol` |
| Start on an authenticated root | `sophia_service_init` | `Session::new` |
| Progress | `sophia_service_dispatch` | `dispatch` |
| Polling and timers | The borrowed wire's descriptor, `sophia_service_wants_write`, `sophia_service_next_wake` | `fd`, `io_interest`, `next_wake` |
| Negotiated | `sophia_service_ready` | `ready` |
| Provider demand | `sophia_service_demand`, `sophia_service_publish_at` | `demand`, `publish_at` |
| Publish | `sophia_service_publish`, `sophia_service_publish_battery`, `sophia_service_outcome` | `publish`, `publish_battery`, `outcome` |
| Reader value | `sophia_service_system`, `sophia_service_battery` | `system`, `battery` |
| Errors | Returned, and stored in `error`, `wire_error` and `remote_error` | Returned, and `error` |
| End | `sophia_service_close`; the caller closes the descriptor | `close`, or drop; the session owns the connection |

Differences in form only: a C fact is absent when its `present` bit is clear,
and a Rust fact is `None`. C borrows its wire and fixed storage. Rust owns its
pipeline. A C provider passes its service to `sophia_service_init`, and a Rust
one names it in its profile.

## Shared behavior

- One session type serves both profiles. It uses at most three requests and
  five fids.
- The session acknowledges each event after it has recorded what it says.
- A candidate is sent once. A refusal for time or demand drops it and leaves
  the session usable. No error leads to a second copy, and nothing is replayed
  on another connection. Only the offer that negotiates is repeated, unchanged,
  while an earlier provider connection has yet to end.
- A reader hides its value when a lock refuses the read, and when the
  connection ends. It looks again on the next announcement, or after ten
  seconds.
- Both offer revisions 1 and 2. An owner that knows only revision 1 selects it,
  and `system` works as before.
- A reader follows each service separately. A lock or a slow read of one does not
  change the value of the other.
- A provider sends facts only for the service that Session assigned. Naming
  another one ends the session.
- An ordinary reply that takes three seconds ends the session. A quiet owner
  that owes nothing does not.

## Evidence

Both codecs check all 29 of Sophia's golden records, the same 90 one-byte
changes and every shortened record. Both sessions run the same twelve scenarios
against a scripted peer with a supplied clock.

## Limits

Neither SDK reads the `status` line. It is a diagnostic about the connection,
and no client needs it to provide or read a service. Neither finds the
endpoint: the [guide](../guides/service-session.md) says how a program does.
