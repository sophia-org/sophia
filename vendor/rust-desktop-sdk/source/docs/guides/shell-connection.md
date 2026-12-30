# Shell connection

## Event loop

For an external level-triggered event loop, `ShellConnection` implements
`AsFd` and exposes `io_interest()` alongside `wake_deadline()`. Drive `poll_io`
and drain typed events before sleeping. Recompute interests after state changes;
service `immediate` work without waiting, monitor only the requested socket
interests (plus hangup/errors), and wake by the retry deadline even on an idle
socket. The SDK owns I/O. Use the borrowed descriptor only for monitoring,
except for the private r17 identity checks below.
`wait_for_io` remains available for applications that need a simple wait.

Use `dispatch(now, byte_budget)` to supply time and bound one complete service
call to that many bytes and 32 syscall attempts per direction. A zero budget
does no socket I/O. Drain with `take_*` methods when controlling the clock;
`poll_*` receive methods and `wait_for_io` use the default driver. Retry backoff
matches C: 4 ms, doubling to 256 ms, with earlier retry after event progress.

## Waiting between polls

Shell event loops should drain typed observations and call `wait_for_io` with
their next application deadline when idle. It wakes on socket readiness or an
SDK retry deadline. A fixed sleep between `poll_io` calls adds that sleep to
each dependent file operation; an update can require many such operations.
Both I/O servicing and the wait are bounded. Do not wait while application
work is ready to run.

## Reserving content

Before a local UI change that needs a content record, `reserve_content` (or
`reserve_content_group` for a complete candidate) validates and holds the record
and its queue capacity. Perform the local change, then call the returned
handle's `commit`; dropping it cancels. Commit performs no I/O or allocation and
returns Queued tickets. The handle exclusively borrows the connection, so keep
it within one synchronous operation.

For records chosen later, `reserve_capacity(slots, bytes)` returns a connection-
bound token that can stay live during dispatch and other admissions. Use
`commit_reserved_content` or `commit_reserved_content_group`, or explicitly
`cancel_reservation`; dropping this token alone does not release credits.
Invalid records or sizing leave it live. This form guarantees queue credits,
but encoding/allocation can still fail at commit, unlike the prepared handle.

## Batches

For several content operations, build `ContentBatchItem::Record` and
`ContentBatchItem::Candidate` items, each with its own transaction. Use
`enqueue_content_batch`, `reserve_content_batch`, or
`commit_reserved_content_batch`. Admission is all-or-none locally, with one
ticket per item. The server still accepts or refuses each operation separately;
one accepted batch is not an atomic server transaction.

`ShellBatchItem` extends those forms to native, descriptor, indicator and catalog
operations through `enqueue_shell_batch`, `reserve_shell_batch` and
`commit_reserved_shell_batch`. It validates records and role support but does not
register lifecycle state or prove action eligibility. Use role helpers for
those checks. A one-item batch provides delayed single-record admission.

## Queue limits, close and custody

`set_queue_limits(QueueLimits { .. })` configures an empty live queue before
handoff to a role facade. Defaults preserve 64 records/2 MiB with 32 records/
8 KiB of control headroom; zero headroom uses a shared pool. In-flight records
remain charged until settlement. Queue resizing is refused while records or
delayed credits are held. Limits do not shrink retained allocation capacity.

`close` ends locally without I/O while keeping custody and decoded observations
readable. It releases delayed credits and blocks new work; the owned descriptor
closes on Drop. The native facade also clears input and lifecycle authority.

Use `custody_result(ticket)` to distinguish retained custody from
`CustodyLookupError::Unavailable` (evicted history) and `Unissued`. The existing
`custody` method still returns `None` for both lookup failures. Tickets must
be queried on their issuing connection.

## Native launcher

For the native launcher, negotiate revision 7 with exactly the application
catalog, content surface, discrete input and native launcher capabilities.
`enqueue_native_launcher_tracked` sends allocation requests, input ACKs and
activations; `enqueue_native_candidate_tracked` sends a whole candidate.
`reserve_native_input_response` prepares an ACK and optional keyboard activation
before a local edit; commit admits both or neither, with separate custody tickets.
Drain `take_native_launcher_observation` for native events, content outcomes and
catalogs in order. Do not mix other receive methods into that ordered stream.
`NativeLauncherLifecycle` adds opening, presentation, focus and keyboard-input
tracking. Feed observations in order, use `enqueue_native_candidate_with_lifecycle`
to admit and track a candidate together, and `prepare_native_input` before any
edit. The returned handle holds the exact response; commit consumes the retained
input, while Drop leaves it available. Its status reports edit/activation
eligibility and the input ACK scheduling deadline. Call `service` after driving
the connection to reconcile custody and disconnects. Publication notices disarm
stale scenes before snapshot fetching completes.

Use `allocate_native`/`release_native_allocation` for allocation ownership.
Submit pixels through the image adapter, then call `adopt_native_image` after
Accepted and settled Retained disposition. `NativeLauncherSession` also exposes
`enable_image`, `image_begin`, `image_cancel`, `image_forget` and `adopt_image`.
Use `retire_native_resource` for retirement. Closing an allocation invalidates
local use but resources remain owned until the server releases them.

`demand_native_frame`, `cancel_native_demand` and `present_native_scene` track
permits and build candidates from current allocations and accepted resources.
Drive `service_at` with host monotonic milliseconds. Permit deadlines and the
caller-supplied margin are advisory; local expiry cannot authorize another
demand before the server ends the old one. `action` exposes retained pointer
events; `prepare_native_action` reserves an exact ACK and optional activation
of any eligible displayed row. Drop preserves the event; commit consumes it.
Cancellation events owe no ACK. `NativeLauncherSession` owns a fresh negotiated
connection and combines these operations with ordered `next_event`/`done`,
automatic transaction IDs, prepared responses, bounded `dispatch` and scheduling
`obligations`. Its two supplied clocks are transport `Instant` and host monotonic
milliseconds. Response Drop keeps the event; commit consumes it. Fetched
catalog/facts observations must be installed by the caller before presenting.
`presented` returns borrowed metadata for the last Presented candidate.
`apply_input` reserves before an editable input callback and commits its result
as Consumed or Stale. A callback panic fails the lifecycle closed and resumes
unwinding; it cannot safely replay an edit whose external effects are unknown.
Never use local admission as proof of presentation or application startup.

## Descriptor records

The protocol crate also carries the descriptor, tabs, shortcut/reference and
revision-4 launcher records, native file codecs and pure validation. This
descriptor client role follows `spec/sophia-shell-files-v1.kdl` and
`spec/sophia-shell-descriptors.md`. Scripted-peer tests cover custody and
disclosure; Sophia separately tests these clients against its production export.

## Terminal-only SFT

Experimental terminal-only SFT uses explicitly required r13 capability bit 19;
no default changes. See [API parity](../parity/api.md#terminal-only-sft-2026-11-06).

## Status

`ShellConnection::request_status` asks the server for its one-line view of this
connection: the epoch, the selected capabilities and how many unacknowledged
events it holds readable for this connection. Keep dispatching and call
`take_status` after each dispatch; it returns `None` until
the read completes. An older server without the file gives `ShellStatus::Unsupported`.

The counts are occupancy when the server opened the file. They are not
remaining credit and do not say when a stalled reader is closed. Request
again for a fresh count.

The read uses the same connection and moves neither the event nor
the acknowledgement cursor. It takes turns with image discovery:
a request returns `QueueSaturated` while a status read is in flight, a result
is untaken, or a discovery pass is running, and discovery waits for a status
read in flight. A result nobody took blocks nothing but the next request.

A malformed line, one that disagrees with the negotiated epoch or
capabilities, or any refusal other than a missing name at walk ends the
connection during dispatch, whether or not the result is taken.

There is no deadline, as for an object fetch. A server that never answers
leaves the request in flight. Bound the wait yourself and drop the connection
if it expires; the journal acknowledgement timer is unrelated and must not be
used for this.
## Private panel profiles

The shell client leaves both features off by default. They are private Linux
integration profiles. Neither is a public revision or a claim of C SDK parity.
Enabling a feature does not change the ordinary hello. An exact bar profile
must be requested and accepted. Recovery uses a new ordinary connection.

- `experimental-panel-transfer` selects revision 16 through
  `panel_trial::options`. The optional `sophia-pixel-transfer` crate sends
  pixels on a separate channel. Keep each offered source immutable until
  the matching terminal result.
- `experimental-panel-sheet` selects revision 17 through
  `panel_sheet::options`. Only on that connection may the owner also query
  socket type, peer pidfd and `fstat` identity on the borrowed control socket.
  Never duplicate, close, transfer, change flags or perform I/O on the borrow.
  Discovery supplies metadata only. The SDK neither imports nor authenticates
  the image. Keep the original draw freshness and `Offer` until
  `Offer::matches` accepts the release from this connection. A superseded
  draw requires withdrawal. A disconnect never proves release.
