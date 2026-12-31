# Host services SDK parity

File API 6, 2026-12-30, for contract revisions 1 to 6. The contract is
[`spec/sophia-service-files.md`](../../spec/sophia-service-files.md). Sophia
owns admission, demand, expiry and publication.

| Capability | C | Rust |
| --- | --- | --- |
| Records | `sophia_service_decode_api`, `_limits`, `_system`, `_battery`, `_volume`, `_network`, `_session`, `_power`, `_contents`, `_event`; `sophia_service_encode_negotiate`, `_snapshot`, `_battery_snapshot`, `_volume_snapshot`, `_network_snapshot`, `_power_snapshot`, `_session_action`, `_power_action`, `_action`, `_result`, `_submit`, `_ack` | The same names in `sophia-service-protocol`, but `encode_volume_action` and `encode_action_outcome` |
| Start on an authenticated root | `sophia_service_init` | `Session::new` |
| Progress | `sophia_service_dispatch` | `dispatch` |
| Polling and timers | The borrowed wire's descriptor, `sophia_service_wants_write`, `sophia_service_next_wake` | `fd`, `io_interest`, `next_wake` |
| Negotiated | `sophia_service_ready` | `ready` |
| Provider demand | `sophia_service_demand`, `sophia_service_publish_at` | `demand`, `publish_at` |
| Publish | `sophia_service_publish`, `sophia_service_publish_battery`, `sophia_service_publish_volume`, `sophia_service_publish_network`, `sophia_service_publish_power`, `sophia_service_outcome` | `publish`, `publish_battery`, `publish_volume`, `publish_network`, `publish_power`, `outcome` |
| Reader value | `sophia_service_system`, `sophia_service_battery`, `sophia_service_volume`, `sophia_service_network`, `sophia_service_session_choices`, `sophia_service_power_choices` | `system`, `battery`, `volume`, `network`, `session_choices`, `power_choices` |
| Reader contents | `sophia_service_lend`, `sophia_service_contents` | `theme`, `settings` |
| Reader action | `sophia_service_act`, `sophia_service_act_session`, `sophia_service_act_power`, `sophia_service_action_status` | `act`, `act_session`, `act_power`, `action_status` |
| Provider action | `sophia_service_perform`, `sophia_service_perform_power`, `sophia_service_answer` | `perform`, `perform_power`, `answer` |
| Errors | Returned, and stored in `error`, `wire_error` and `remote_error` | Returned, and `error` |
| End | `sophia_service_close`; the caller closes the descriptor | `close`, or drop; the session owns the connection |

Differences in form only: a C fact is absent when its `present` bit is clear,
and a Rust fact is `None`. C borrows its wire and fixed storage. Rust owns its
pipeline. A C provider passes its service to `sophia_service_init`, and a Rust
one names it in its profile. What can start is a set of bits in C, and named
flags in Rust. A C reader lends 131,200 bytes for `theme` and the same for
`settings`, and never reads one that it lent nothing for. Rust owns that memory
and reads whatever Session announces.

## Shared behavior

- One session type serves both profiles. It uses at most three requests and
  five fids.
- The session acknowledges each event after it has recorded what it says.
- A candidate is sent once. A refusal for time or demand drops it and leaves
  the session usable. No error leads to a second copy, and nothing is replayed
  on another connection. Only the offer that negotiates is repeated, unchanged,
  while an earlier provider connection has yet to end.
- A reader hides a fact when a lock refuses the read, and every value when the
  connection ends. It looks again on the next announcement, or after ten
  seconds.
- `theme` and `settings` are kept while a lock refuses a read or a newer version
  is being read, so a client always has one whole version. The SDKs do not
  interpret the bytes.
- Both offer revisions 1 to 6. An owner that knows only an older one selects it,
  and its services work as before.
- An action is sent once. Whether it is refused, unknown or finished, the
  session never sends it again, and its result changes no value.
- A provider can answer each action once. A late answer that Session refuses is
  dropped, and the session stays usable.
- An action on `session` or `power` waits for the person as long as Session does.
  No timer in the SDK ends it.
- Only a `volume` provider accepts a `Perform`, and only a `power` provider a
  `PerformPower`. Any other ends the session. Neither SDK starts a provider of
  `session`, `theme` or `settings`.
- A reader follows each service separately. A lock or a slow read of one does not
  change the value of the other.
- A provider sends facts only for the service that Session assigned. Naming
  another one ends the session.
- A reply that takes three seconds ends the session. `theme` and `settings` need
  many replies, and each has that long. A quiet owner
  that owes nothing does not.

## Evidence

Both codecs check all 76 of Sophia's golden records, the same 193 one-byte
changes and every shortened record. Both sessions run the same nineteen scenarios
against a scripted peer with a supplied clock.

## Limits

Neither SDK reads the `status` line. It is a diagnostic about the connection,
and no client needs it to provide or read a service. Neither finds the
endpoint: the [guide](../guides/service-session.md) says how a program does.
