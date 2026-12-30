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
2. Connect with `Namespace::connect`, and authenticate with the user name
   `namespace-client` and the attach name `service-reader`.
3. Start the session as a reader.

## Drive it

Call `dispatch` when `fd` is ready, and at `next_wake` if there is one.
`io_interest` says whether to wait for input, for output or not at all. The
caller owns the clock. The session owns the connection.

## Read

Call `system`, `battery` or both after each dispatch. Show nothing for a call
that returns `None`. Show facts only for `State::Available`, and only those that are `Some`. `None` is a
fact the host could not measure, not zero.

Drop a reader that is not in use. Being connected is what makes the provider
sample.

## Provide

Wait until `publish_at` gives a time, and sample then. Pass `publish`,
or `publish_battery`, the demand generation you sampled under. Stop sampling when `demand` is inactive,
and discard earlier readings whenever its generation changes. Send
`State::Waiting` when there is nothing current to report, and
`State::Unsupported` when this host can never supply the service.

A `battery` provider submits at least every ten seconds while demand is active
(`BATTERY_REFRESH_MS`), and sooner when a fact changes. If it cannot read the
host's power sources, it does not know that the host has no battery: send
`State::Waiting`, not `State::Unsupported`.

`outcome` says what became of the last candidate. Sample again after `TooSoon`
or `Stale`. Do not send the old values.

## After an error

`Invalid`, `ClockRegression`, `Busy` and `Stale` change nothing. Any other
error ends the session and closes the connection. Forget the last value.
Session starts a provider again itself. [Parity](../parity/service.md) lists
the matching C calls.
