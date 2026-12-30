# Host services session

This session reads host facts, or supplies them. The services are `system`, for
processor and memory use, and `battery`. Sophia fixes which of the two a program may do before it starts.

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

Call `sophia_service_system`, `sophia_service_battery` or both after each
dispatch. Show nothing for a call that returns zero. Show facts only in the
`SOPHIA_SERVICE_AVAILABLE` state, and only those whose `present` bit is set. A
clear bit is a fact the host could not measure, not zero.

Close a reader that is not in use. Being connected is what makes the provider
sample.

## Provide

Wait until `sophia_service_publish_at` gives a time, and sample then. Pass
`sophia_service_publish`, or `sophia_service_publish_battery`, the demand
generation you sampled under. Stop sampling when `sophia_service_demand` is
inactive, and discard earlier readings whenever its generation changes. Send
`SOPHIA_SERVICE_WAITING` when there is nothing current to report, and
`SOPHIA_SERVICE_UNSUPPORTED` when this host can never supply the service.

A `battery` provider submits at least every ten seconds while demand is active
(`SOPHIA_SERVICE_BATTERY_REFRESH_MS`), and sooner when a fact changes. If it
cannot read the host's power sources, it does not know that the host has no
battery: send `SOPHIA_SERVICE_WAITING`, not `SOPHIA_SERVICE_UNSUPPORTED`.

`sophia_service_outcome` says what became of the last candidate. Sample again
after `SOPHIA_SERVICE_TOO_SOON` or `SOPHIA_SERVICE_STALE_DEMAND`. Do not send
the old values.

## After an error

`SOPHIA_SERVICE_INVALID`, `_CLOCK`, `_BUSY` and `_STALE` change nothing. Any
other error ends the session. Close the descriptor and forget the last value.
Session starts a provider again itself. [Parity](../parity/service.md) lists
the matching Rust calls.
