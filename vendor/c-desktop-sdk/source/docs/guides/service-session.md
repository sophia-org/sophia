# Host services session

This session reads host facts, or supplies them. The services are `system`, for
processor and memory use, `battery`, `volume`, `network`, `session`, `power`,
`theme` and `settings`.
Sophia fixes which of the two a program may do before it starts.

## Connect

A shell component or a provider:

1. Find the endpoint. Session sets exactly one of two variables:
   `SOPHIA_SERVICE_9P_SOCKET` names a socket to connect to, and
   `SOPHIA_SERVICE_9P_FD` gives the number of an inherited stream. Treat
   neither, or both, as an error.
2. [Authenticate](namespace-and-launch.md) on the launch channel with the user
   name `service` and the attach name `provider` or `reader`. A bar that also
   reads services finishes one login before it starts the other, because both
   use its one launch channel.
3. Start the session on that root. Session allows ten seconds from launch to
   the end of negotiation.

## Connect from a recipe

A program that a namespace recipe started has neither variable. Its recipe must
grant `services`.

1. [Open the namespace](namespace-and-launch.md) and look for a 9P endpoint with
   interface `service-reader`, version 1. The recipe chooses its path.
2. Connect with `sophia_ns_connect`, and authenticate with the user name
   `namespace-client` and the attach name `service-reader`.
3. Start the session as a reader.

`examples/system` is a complete program that does this and prints the figures.

## Drive it

Call `sophia_service_dispatch` when the wire's descriptor is ready, and at
`sophia_service_next_wake` if there is one. Poll for output only while
`sophia_service_wants_write`. The caller owns the clock, the wire and the
session's storage, and must not move the storage.

## Read

Call `sophia_service_system`, `sophia_service_battery`, `sophia_service_volume`
and `sophia_service_network`, as you need them, after each dispatch. Show nothing for a call that returns zero. Show facts only in the
`SOPHIA_SERVICE_AVAILABLE` state, and only those whose `present` bit is set. A
clear bit is a fact the host could not measure, not zero.

Close a reader that is not in use. Being connected is what makes the provider
sample.

## Provide

Wait until `sophia_service_publish_at` gives a time, and sample then. Pass
`sophia_service_publish`, `sophia_service_publish_battery`,
`sophia_service_publish_volume` or `sophia_service_publish_network` the demand generation you sampled under. Stop sampling when `sophia_service_demand` is
inactive, and discard earlier readings whenever its generation changes. Send
`SOPHIA_SERVICE_WAITING` when there is nothing current to report, and
`SOPHIA_SERVICE_UNSUPPORTED` when this host can never supply the service.

A `battery` provider submits at least every ten seconds while demand is active
(`SOPHIA_SERVICE_BATTERY_REFRESH_MS`), and sooner when a fact changes. If it
cannot read the host's power sources, it does not know that the host has no
battery: send `SOPHIA_SERVICE_WAITING`, not `SOPHIA_SERVICE_UNSUPPORTED`. The
same holds for `volume`, which may submit every tenth of a second.

A `network` provider describes the main connection only. A speed needs two
readings of one connection, so leave it out of the first snapshot and after the
connection changes. If the provider cannot read the interfaces, it does not know
that the host is disconnected: send `SOPHIA_SERVICE_WAITING`, never `SOPHIA_SERVICE_DISCONNECTED`.
Its speeds can suggest what the user is doing. A default route does not prove
that the internet is reachable, so a reader must not say so.

`sophia_service_outcome` says what became of the last candidate. Sample again
after `SOPHIA_SERVICE_TOO_SOON` or `SOPHIA_SERVICE_STALE_DEMAND`. Do not send
the old values.

## Change the volume

This needs revision 3 and the separate `service-actions` grant.

A reader calls `sophia_service_act` with the target generation of the `volume` value that
the user was looking at. `sophia_service_action_status` follows it to one result.

- State a final value. For "a little louder", add to the level you show.
- `SOPHIA_SERVICE_DONE` says that the host accepted the request, not what the level is.
  Show only what the next value reports. The host may round a level.
- **Never send an action again because its result is missing or unknown.** It may
  have happened. Show the current state and let the user decide.
- Drop an action that was `SOPHIA_SERVICE_ACTION_STALE`. After `SOPHIA_SERVICE_ACTION_BUSY`, only the user's
  newest choice may follow.
- While a slider moves, keep the newest level only, and send it after the last
  result.

A provider looks at `sophia_service_perform` after each dispatch. Check that the device
still exists, change that device and no other, and call `sophia_service_answer` within two
seconds. If the answer is refused with `SOPHIA_SERVICE_BUSY`, keep the outcome and answer
later. Do not perform the action again.

A device name can name a person, and a muted microphone is only what the host
reports.

## Lock, log out, restart and shut down

This needs revision 5 and the `service-actions` grant. **Sophia does not serve
`power` yet**, so today its call below gives nothing.

`sophia_service_session_choices` and `sophia_service_power_choices` say what could start now, with
the target generation that an action must name.

- Offer nothing without a value, and only what the value says can start. An
  available service can have nothing to start.
- Call `sophia_service_act_session` or `sophia_service_act_power`. `sophia_service_action_status` follows
  it, as it does for `volume`. One action of any service is outstanding at a
  time.
- **Do not ask the person yourself.** Session asks before a log out, a restart
  or a shut down, and not before a lock. The result can take more than half a
  minute.
- A cancelled question ends as `SOPHIA_SERVICE_NOT_DONE`. Do not show it as an error.
- Never send the action again by yourself.

No program provides `session`: Session supplies it. A `power` provider passes
`sophia_service_publish_power` what the host would allow this user now without a
password, and refreshes it at least every ten seconds. If it cannot ask the
host, it sends `SOPHIA_SERVICE_WAITING`. `sophia_service_perform_power` gives it an action that the
person has already confirmed. It starts that action and no other, at most once,
and calls `sophia_service_answer` within two seconds.

## Theme and settings

This needs revision 6. **Sophia does not offer revision 6 yet**, so today there is
nothing to read. `theme` is one file for the whole session. `settings` is the
component's own file, which no other component can read.

Lend storage with `sophia_service_lend`, once for each service that you want.
Then `sophia_service_contents` gives the newest whole version. Its bytes stay valid
until the next `sophia_service_dispatch`, so parse or copy them first.

Each service needs `SOPHIA_SERVICE_LENT_BYTES`, which is 131,200 bytes: two records
of at most 65,600. One half holds the version in use while the next one arrives in
the other, so a slow read or a lock never leaves you without a whole version. The
session does not allocate memory, and keeping the buffers outside
`struct sophia_service_session` means that a client without these services does not
pay for them.

- Session does not check the bytes. Treat them as input that can be wrong. If you
  cannot use a version, keep the last one that you could.
- Compare the version number to see whether the contents changed. An empty file
  is a valid version.
- `SOPHIA_SERVICE_WAITING` means that there has been no usable file. Use your own default.
- Other components can show another version for a while. Do not wait for them.
- A lock does not take the value away. A change made during a lock arrives after
  it.

## After an error

`SOPHIA_SERVICE_INVALID`, `_CLOCK`, `_BUSY` and `_STALE` change nothing. Any
other error ends the session. Close the descriptor and forget the last value.
Session starts a provider again itself. [Parity](../parity/service.md) lists
the matching Rust calls.
