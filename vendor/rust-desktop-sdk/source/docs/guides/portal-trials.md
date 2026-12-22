# Portal trials

## Notifications

The [notification trial](../../spec/portal-notification-files.md) uses
`sophia_portal_client::notification::Client`. Supply an attached root,
the provisioned grant, a role and an absolute deadline. Keep the launch
relay. Drive `poll` from `io_interest` and wake by `deadline`. A sender
can `publish` one generation at a time. Call `request` for each result
or presenter read and space idle reads with a timer.

Draw only the current `display(now)`. Use the namespace for attribution
and draw the strings literally. Call `target` with the action index
or `DISMISS` for a discrete edge target. Remove the notice as soon as
`display` returns `None`. The presenter cannot write a decision.

## Files and URIs

The [file and URI trial](../../spec/portal-handoff-files.md) uses a fresh
attached portal stream for each grant. Keep the launch relay alive.
For files, call `Namespace::inspection_channel` once on the directory
and stream. Supply that socket to `handoff::Handoff::start`. For a URI
pass `None`. Do not start a ring. Pass the expected operation, the
issuer's grant generation and the original deadline. Drive `poll` from
`io_interest`. Request a read on Idle and space idle retries with a timer.
On Offered, retain the displayed identity. Choose once by that identity
and the one-based type index. Zero cancels. Drop the client on completion
or error. Monitor `waiting_descriptor` for readability when a receipt
precedes the open descriptor. For a save use `handoff::seal` to make
a bounded immutable file on Linux. See [the portal checks](../parity/portal.md).

## Policy provider

The [portal policy trial](../../spec/portal-policy-files.md) uses a dedicated
authenticated portal client connection. Retain the launch relay. Pass
the attached pipeline, root and provisioned grant number to
`sophia_portal_client::policy::Provider::start`. Drive `poll` from
`io_interest`. After Idle or Answered, call `request` once. Space idle
polls with a timer. Display the owner-derived namespace pair and
operation. Pass the same question back to `answer` exactly once.
Use a monotonic clock and enforce both the overall connection deadline
and the earlier question deadline. Drop the provider on expiry or
uncertain delivery and discard any outstanding decision.

## Reusable frame buffers

For reusable portal image buffers, `Session::frame_buffer(&mut Vec, deadline)`
keeps storage with the caller on local rejection. Admission takes the original
buffer without a copy; recover it with `take_frame`, or `take_frame_scratch`
after failure. The consuming `frame` convenience method remains available.
