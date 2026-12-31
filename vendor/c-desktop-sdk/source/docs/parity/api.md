# C and Rust SDK API parity

## Positioned source reads, 2026-12-26

| Rust | C |
| --- | --- |
| `SourceLayout::new`, `source_bytes`, `slot_extent` | `sophia_sm_source_bytes` with a local `sophia_sm_source_layout` |
| `slot_offset` | `sophia_sm_slot_offset` |
| `SourceReader::import_r10` | `sophia_sm_import_r10` |
| `SourceReader::read_at` | `sophia_sm_read_at` |
| `SourceError::{Invalid, BadSeals, WrongLength}` | `SOPHIA_SM_INVALID`, `SOPHIA_SM_BAD_SEALS`, `SOPHIA_SM_WRONG_LENGTH` |
| `SourceError::{ShortRead, System, Unsupported}` | `SOPHIA_SM_SHORT_READ`, `SOPHIA_SM_SYSTEM`, `SOPHIA_SM_UNSUPPORTED` |

Both imports consume the descriptor even on failure. Linux accepts the
revision 10 shell only. A Rust owner can share a reader by reference
or `Arc`. A C owner may share a const reader and must wait for all
users before calling `sophia_sm_source_reader_free`. Each read uses a
private destination. Both SDKs check the shared layout table and have
independent admission, worker, short-read and interruption tests.
No client-supplied source is accepted for a version 1 role.

## Experimental shared memory, 2026-12-25

**This is a gap, not parity.** Both SDKs carry the same experimental storage:
frozen regions, a ring of reusable slots and private snapshots. Both have
storage and custody tests, and their layout files are identical (SHA-256
`c69bb1813567b7e28534ce1630421488a7e9e1a16a095123e5996354e498ebdf`).

On macOS and PureDarwin they differ:

- C has only `sophia_sm_inherit_read_only`, for a supervised, single-threaded
  fork fixture. A C client started as a separate program cannot register a
  ring by passing a Mach memory entry.
- Rust also has `ProducerRing::mach_entry` and `RingReader::import_mach`, for a
  supervised diagnostic between two programs. The caller authenticates the
  sender, chooses the layout and epoch itself and checks authorization again
  before it uses a frame.

Consequence for a release: do not claim that separately started C clients can
use the Darwin ring. The experiment adds no client operation, 9P record or
permission in either SDK, and no role client uses it. The gap stays open under
Sophia t333.

## Notification trial, 2026-12-19

This opt-in client is for t363. Its contract is
`spec/portal-notification-files.md`, pinned from Sophia `6625ad734`.

- `sophia_portal_notification.h` has two caller-driven clients. Each runs on
  its own authenticated portal client connection and grant, with no ring.
  Each step takes the caller's monotonic time and dispatches at most one
  reply.
- Both inits check the wire as `inspection.c` does. It must be a live,
  versioned SOCK_STREAM connection with no ring, switch barrier, partial
  receive or outstanding request. The supplied root must be its only fid,
  with room for one more, and the msize must be at least 4096. A refusal
  returns `SOPHIA_9P_ARGUMENT` before any I/O. A nonzero grant and a future
  deadline are required.
- One operation is in flight at a time, bounded by the deadline the caller
  gave when it started. Reads use offset zero and count 1536. A nonzero
  iounit must be at least 1536. EAGAIN on a read means idle and the caller
  may poll again. Clock reversal, a short or long acknowledgement, a
  malformed record, a remote error or an expired operation is terminal. The
  client never retries a write or replays a result.
- The sender walks `notify-v1` and opens it with flags 2.
  `sophia_notify_publish` takes the grant, notice number and generation by
  value. The first publication uses generation 1 and a nonzero number. A
  replacement repeats the acknowledged grant and number with exactly one more
  generation. A wrong identity, bad content, an operation in flight or a
  finished sender is refused locally and changes nothing. Only an Rwrite of
  the full length makes a publication current. ESTALE on a replacement is
  terminal, with the errno in `remote_error`.
- The sender checks each string before writing. Strings must be strict UTF-8,
  without overlongs, surrogates or anything above U+10FFFF, and without the
  contract's forbidden code points. Summaries hold 1 to 128 bytes, bodies 0
  to 1024 and up to four labels 1 to 64 each.
- `sophia_notify_sender_poll` starts only after an acknowledged publication.
  The single `SNR1` result must be 32 bytes and repeat the current grant,
  number and generation. Activation needs an index from 1 to the current
  label count, and every other outcome needs zero. After the result the
  sender neither publishes nor polls.
- The presenter walks `notices-v1` and opens it with flags 0. It never
  writes. `sophia_notify_presenter_poll` records the read's start. Each
  `SND1` must carry the presenter's grant, a ticket from 1 to 2^61 minus 1,
  a nonzero generation and namespace, 1 to 10000 milliseconds remaining, a
  zero reserved word and valid strings.
- The local deadline is the read start plus remaining. A repeat of the shown
  ticket must match in every field except remaining, and it can only shorten
  the deadline. A lower ticket is malformed. A higher ticket replaces the
  display. Idle EAGAIN, expiry, an error or close removes the notice and
  scrubs its text. A late repeat of a removed ticket is ignored.
  `sophia_notify_presenter_notice` returns nothing at or past the deadline.
- Every presenter call that takes the time advances one clock, including
  `sophia_notify_presenter_notice` when nothing is shown. Reversal between
  any two calls, or a read past its own deadline seen through `notice`, is
  terminal. Any terminal path removes the notice and scrubs its bytes, as
  does a poll that cannot start or a reply that cannot be released. A read
  start whose lifetime would overflow is refused before I/O. The sender
  scrubs its staged record on a terminal error.
- The presenter sees the connection only while a read is in flight. Callers
  must watch the descriptor for hangup and errors even when nothing is in
  flight, and close the presenter at once on loss.
- `sophia_notify_target_id` gives the edge's discrete target as 8 times the
  ticket plus the index, for 1 to the label count or 5 to dismiss. The target
  uses action kind 1, the presenter grant as its generation and the index as
  its action ID. Session alone settles an action from its activation and
  ActionAck. The r10 Edge profile is unchanged.
- `src/tests/portal_notification_test.c` runs 53 scenarios against a
  scripted owner in another process. The owner checks every write byte for
  byte and asserts that each scripted operation was consumed. Sender cases
  cover:
  - all four outcomes and the longest record;
  - a missing file, a small iounit, short and long acknowledgements and
    ESTALE on replacement;
  - results with the wrong grant, number or generation, a high or zero index,
    an index on dismissal, an unknown outcome, a tail or the wrong magic;
  - a read error, both deadlines and clock reversal;
  - every forbidden range endpoint and malformed UTF-8 in each string field;
  - length, urgency and label-count limits, identity refusals, operations in
    flight and use after the result.
  Presenter cases cover:
  - the display, idle, expiry, deadline shortening, no extension, the late
    repeat, a new ticket, removal by idle and the largest ticket;
  - a lower ticket, a repeat with changed text, generation, namespace,
    urgency or tail;
  - a bad grant, ticket, generation, namespace, remaining, reserved word,
    urgency or label count, a forbidden character, a tail, bad magic or a
    short record;
  - a read error, the deadline and clock reversal;
  - clock reversal between two `notice` calls, a read deadline reached
    through `notice`, clock reversal when a poll starts and an overflowing
    read start;
  - init refusals for both ends.
  Every terminal case checks that the presenter's text and the sender's
  staged record are scrubbed, before any further call. Every scenario checks
  that no descriptor leaks. Mutating the forbidden
  ranges, the overlong, tail, replacement, result identity, index,
  acknowledgement, repeat, extension, lower-ticket, late-repeat, idle,
  deadline-boundary or reserved-word checks makes it fail. So does removing
  the `notice` clock tick, the poll-failure or dispatch-error withdrawal,
  the overflow refusal or the sender scrub.
- `src/tests/notification_peer.c` is a separate peer for a joined host run.
  It is built by `make build/notification_peer`. It starts like
  `handoff_peer`, issues an `inspect` grant from fd 0 and authenticates
  portal-client over the socket, with a 15-second bound.
  - `sender` posts notice 77 at generation 1, urgency 2, summary `First`, no
    body and labels `Later` and `Show`. After the full Rwrite it replaces it
    at generation 2 with summary `Ready` and body `untrusted`. It then polls
    until Activated with index 2 for generation 2.
  - `presenter` accepts only that second publication, checks its values and
    keeps polling until idle or expiry removes it.
  - It logs no text. No host run has used it yet.
- Rust `3e6eb9e` passes seven scripted notification tests, including
  retirement during a read and clock reversal between display checks. The
  Rust workspace passes 1,074 tests. Joined host runs are pending for both
  SDKs.

## File and URI handoff trial, 2026-12-19

This opt-in client is for t362. Its contract is `spec/portal-handoff-files.md`,
pinned from Sophia `d209bb0d4`.

- One operation runs on a dedicated portal client connection with its own
  grant. Never offer a ring on it. Open and save pair a descriptor channel.
  URI handoff (http, https, mailto and tel) uses the stream alone.
- `sophia_handoff_channel` runs once after attach and before any file
  operation. It reuses `sophia_ns_inspection_channel`, which binds the stream
  and a new SEQPACKET socket to one random abstract name and connects the
  granted directory's `transport` endpoint.
- `sophia_handoff_init` first checks the wire as `inspection.c` does. It
  must be a live, versioned SOCK_STREAM connection with no ring, switch
  barrier, partial receive or outstanding request. The supplied root must be
  its only fid, with room for one more, and the slot capacity must be 1 to
  `SOPHIA_9P_REQUESTS`. Any other state is refused with `SOPHIA_9P_ARGUMENT`
  before any I/O, for URIs too.
- `sophia_handoff_init` takes the side socket on every path. For open and
  save it checks the socket types, peer credentials and pidfd identity of
  both sockets before any file operation. The two peers must be one live
  process. Without that support the client returns
  `SOPHIA_HANDOFF_UNAVAILABLE`. It takes the issuer's grant generation and
  one deadline at most ten seconds ahead. Then it walks `handoff-v1` and opens
  it with flags 2.
- Every call takes the caller's monotonic time. The client reads only when the
  caller polls, with offset zero and count 4128. EAGAIN means idle. A clock
  that goes backwards, the deadline, a remote error, a malformed record, a
  short acknowledgement or loss of either socket is terminal. The client then
  closes every descriptor it holds.
- The offer must carry the expected operation and grant. Its transfer and
  source generation then bind the selection and the receipt. The client checks
  each type's syntax, rejects duplicates and trailing bytes, and requires
  exactly `text/uri-list` for a URI.
- `sophia_handoff_select` and `sophia_handoff_cancel` take the offer identity
  the caller displayed, by value. That is the operation, grant, transfer and
  source generation. Unless all four match the current offer, the call is
  refused and the offer stays unchanged. A stale callback from an earlier
  grant cannot act on a reused struct.
- `sophia_handoff_select` takes an index. Save also takes a borrowed sealed
  file. The client checks its seals and size, keeps a close-on-exec duplicate
  and sends it in one `SHF1` packet before writing `SHS1`. Index 0, a bad
  file or a file argument where none belongs is refused locally, and the offer
  stays. `sophia_handoff_cancel` writes index 0 and ends on acknowledgement.
- The receipt must repeat the whole identity and the index. A save receipt
  must match the selected length. A URI receipt must hold 1 to 2048 visible
  ASCII bytes with no backslash, the exact scheme, and an authority for http
  and https.
- An open descriptor stays untrusted until its receipt arrives. A packet
  before the selection is refused. The packet must be 40 bytes with exactly
  one SCM_RIGHTS descriptor, and its fields from offset 4 must match the
  receipt. The file must be regular and carry F_SEAL_WRITE, F_SEAL_GROW,
  F_SEAL_SHRINK and F_SEAL_SEAL, checked before its exact size of 0 to 65536
  bytes. A second packet already waiting is refused as a replay.
  `sophia_handoff_take_file` hands the descriptor over once.
- `sophia_handoff_seal` makes a sealed memfd of 0 to 65536 bytes for a save.
- `src/tests/portal_handoff_test.c` runs 126 scenarios across all six
  operations against a scripted owner in another process. That owner also
  checks the abstract-name pairing as Session does. Cases cover idle, success,
  empty files, the late descriptor and cancellation. They also cover a missing
  file, a small iounit, bad, duplicate and trailing types, a wrong operation
  or grant, refusal and a short acknowledgement. Stale identity, a wrong index,
  a wrong count, oversize, deadlines at the offer and at the descriptor, and
  clock reversal are covered too. Descriptor cases are unsealed, mismatched,
  two descriptors, none, a short packet, a replay, an early packet, a foreign
  peer and a missing endpoint. URI cases are a wrong scheme, a backslash, an
  empty authority, a wrong offer and a tail. Local refusals and init
  refusals are checked too. Each scenario offers selection and cancellation
  eight stale or zero identities and checks that the offer is unchanged. It
  also checks fourteen unquiet or unattached wires, each refused before any
  I/O. Every scenario checks that no descriptor leaks. Mutating the index,
  replay, peer, seal, identity or wire checks makes it fail.
- `src/tests/handoff_peer.c` is a separate peer for a joined host run. It is
  built by `make build/handoff_peer`. It starts like `policy_peer`, issues an
  `inspect` grant from fd 0 and authenticates portal-client over the socket.
  It takes one mode: open, save, http, https, mailto or tel. It expects
  transfer 17 at source generation 7 under the provisioned grant. Files must
  offer application/octet-stream then text/plain, and it chooses 2. Open
  reads from offset zero and checks exactly `opened`. Save sends `saved`. A URI must
  offer text/uri-list, it chooses 1, and it checks the fixed URI for the mode.
  It passes the displayed identity by value. It logs no path or payload.
- Rust `a8138ff` passes seven scripted handoff tests. They include deadline
  expiry while waiting for the descriptor and early, late and duplicate
  descriptors. The Rust workspace passes 1,067 tests.
- Protected joined runs passed all six issuer modes three times each, for C
  `9147560` and for Rust `a8138ff`, against the code now signed at Sophia
  `16ccdd9a2`.

## Portal policy trial, 2026-12-19

This opt-in provider is for t360. Its contract is `spec/portal-policy-files.md`,
pinned from Sophia `917c3ee6c`.

- `sophia_policy_init` starts from an authenticated, attached portal client
  root and the nonzero grant generation from the provision result. It walks
  `policy-v1` and opens it once with flags 2. ENOENT at the
  walk means unavailable. EAGAIN at the open means another provider is active.
  Both return `SOPHIA_POLICY_REMOTE` with the errno in `remote_error`.
- Every call takes the caller's monotonic time in milliseconds. A clock that
  goes backwards is refused locally.
- The client reads only when the caller calls `sophia_policy_poll`. Each poll
  sends one 64-byte read. EAGAIN leaves the client ready and idle, and the
  caller schedules the next poll on a timer.
- `sophia_policy_decode` and `sophia_policy_encode` are exact. Decode checks
  the length, magic, operation, reserved bytes, nonzero identities, distinct
  namespaces and the remaining time from 1 to 30000. It refuses with
  `SOPHIA_9P_INVALID`. Encode refuses a bad decision or a zero identity with
  `SOPHIA_9P_ARGUMENT`.
- Every question, the first included, must carry the provisioned generation
  and a number above the last one answered. A repeated, lower or foreign
  question stops the client.
- `sophia_policy_answer` takes the generation and question number the caller
  displayed, by value. Unless both equal the current question it refuses
  locally with `SOPHIA_9P_ARGUMENT` and keeps the question outstanding. A
  delayed decision cannot answer a successor.
- The local deadline is the time of the poll plus the remaining milliseconds,
  so a late reply can only shorten it. The client checks it when a read reply
  is decoded, when the caller answers and on every dispatch while a question
  is unanswered, queued or waiting for its acknowledgement. At or past the
  deadline it returns `SOPHIA_POLICY_EXPIRED` before any I/O, and a queued
  answer is never sent. Expiry is terminal.
- An answer is sent once. Only a full 24-byte Rwrite acknowledges it. A short
  acknowledgement, EINVAL, ESTALE or any refused record stops the client. The
  caller discards the question and closes the connection. The client never
  replays or retries a decision.
- The client does not flush a pending read or reread a pending question.
- `src/tests/portal_policy_test.c` covers the codec and a scripted owner. The
  owner checks that no read is sent while a question waits and that no
  expired question is answered. Cases include idle, deny and allow once, a
  gap in numbering, and an answer one millisecond before the deadline. Each
  question is also offered stale, future, foreign, zero and malformed
  decisions and a backwards clock, all refused locally with the question
  kept. Expiry is covered at the answer, while thinking, with the answer
  queued, while waiting for the acknowledgement and when a read reply is
  decoded late. Other cases are a zero init generation, a foreign first
  question, a missing file, a busy open, a small iounit, a short
  acknowledgement, ESTALE, a repeated, lower or foreign later question, equal
  namespaces and a record tail.
- `src/tests/policy_peer.c` is a separate peer for a joined host run. It is
  built by `make build/policy_peer`. It starts like `provision_peer`, issues an
  `inspect` grant from fd 0 and authenticates role portal-client over the
  socket. It passes the grant generation from the provision result to init. It answers three clipboard questions from namespace 41 to 42 at
  source generation 7 with 5 declared bytes. The answers are allow once, deny
  and allow once. It then waits for a fourth question and disconnects without
  answering.
- The Rust scripted tests pass. Joined runs against protected Session at
  Sophia `6ace2990e` passed for C `1066d2f` and Rust `28f72e0`.

## Native text trial, 2026-12-19

This opt-in client is for t111. Its contract is `spec/native-text-files.md`,
pinned from Sophia with hash `9863d29e`.

- `sophia_text_init` starts from an authenticated, attached root. The editor
  walks `text-v1` and the method walks `compose-v1`. The client opens the
  file read/write and writes Bind. The editor binds 1, 3, 5 or 7. The method
  binds 5.
- `sophia_text_encode` and `sophia_text_decode` check one role and one
  direction. They check every field, flag, length, UTF-8 string and offset.
  Every frame other than Bind needs a legal negotiated mask for the role.
  Preedit reaches an editor only with bit 2. Cancel reaches it without bit 2.
  Encode refuses with `SOPHIA_9P_ARGUMENT`. Decode refuses with
  `SOPHIA_9P_INVALID`.
- The client checks lease, event and revision order. The editor sees Focus
  first and once. End may come first. A later End keeps the lease, raises the
  event and keeps or raises the revision. A replacement Commit must fit the
  last acknowledged context. A method replacement must fit its Compose context.
- The caller applies each event. The editor answers with `sophia_text_ack`
  and supplies its context, cursor and anchor. The method answers with
  `sophia_text_answer`.
- End, a remote error or any refused record stops the client. The caller
  cancels composition, releases held keys and closes the connection.
  `sophia_text_close` scrubs retained text and context.
- The client does not flush a pending read.
- `src/tests/text_files_test.c` covers the codec and a scripted owner for
  both roles. It also covers stale revision, a second Focus, lease change,
  event order, a replacement range off a character boundary, a short write,
  ESTALE, a record tail and a small iounit. It covers End order, an initial
  End and illegal masks too.
- `src/tests/text_peer.c` is a separate peer for a joined host run. It is
  built by `make build/text_peer`. No host run has used it yet.
- Rust parity is not recorded here yet.

## Workspace wheel, 2026-12-25

A revision 10 bar granted capability bit 21 receives whole wheel steps over its
presented targets and may answer one with an indicator step (Sophia t040).

- C puts this event's acknowledgement in `wheel_steps.ack`. The caller sets its
  disposition and transaction, then submits INDICATOR_STEP and ACTION_ACK, in
  that order, in one `sophia_ss_submit` group. Rust builds the same pair with
  `enqueue_wheel_response`, which also refuses a step for a stale event. C
  leaves that rule to the caller; Session enforces it either way.
- Both SDKs refuse the event, the submission and its receipt at every other
  revision and without bit 21.
- `src/tests/shell_workspace_wheel_test.c` holds the byte fixtures, which match
  the Rust SDK's `shell_files_workspace_wheel.rs`.

WM clients that select capability bit 27 add `ProjectionIndicatorStep` rows
(kind 65295). Both SDKs need `actions`, `indicators`, `output_actions` and
`indicator_steps` for them, in the codec and in negotiation. Rust also checks
each row's identities, that one direction is set, and that an indicator has one
row. C checks the layout and leaves row meaning to the caller, as it does for
its other rows. Session checks both.

## Focused-window labels, 2026-12-25

A revision 10 bar granted capability bit 22 receives one optional label for
the focused window of each output (Sophia t043).

- C fetches `SOPHIA_SF_FOCUSED_LABELS` with `sophia_ss_object`, like any
  other announced object. Rust uses `poll_focused_labels` and
  `take_focused_labels`.
- Rust keeps only the newest undelivered object. C has no object queue: a
  newer announcement replaces the fetch that is owed.
- Both SDKs refuse the kind, and its announcement, at every other revision and
  without bit 22.
- `src/tests/shell_focused_labels_test.c` holds the byte fixtures, which match
  the Rust SDK's `shell_files_focused_labels.rs`.

## Edge provider profile trial, 2026-12-19

This opt-in shell role is for t109. Its contract is pinned from Sophia
`0dc55487` in `spec/sophia-shell-files.md`.

- A C caller selects `SOPHIA_SF_EDGE`. The value is appended to
  `enum sophia_sf_profile`, so existing profiles keep their numbers.
- The offer is exactly revisions (10,10) with
  `SOPHIA_SF_EDGE_CAPABILITIES`. That mask is 0x8182. It holds reservation,
  content surface, discrete input and the owned ring.
- Init refuses any other range or mask for edge. Init also refuses the edge
  mask for bar, launcher, dock and descriptor.
- The `api` file must name `role=edge` before Negotiate is sent. Negotiated
  must select r10 with exactly 0x8182 and publish Limits. Any other answer
  fails the session.
- Edge fetches Limits and Outputs. The SDK refuses fetches of the catalog,
  indicators and descriptor feeds.
- A host publication of another object fails the session. A launcher,
  catalog activation, indicator activation or descriptor event also fails
  the session. The application sees none of them.
- Edge submits the ordinary content records from AllocationRequest through
  ActionAck. The SDK refuses native, catalog, indicator and descriptor
  records before they are queued.
- Images use the existing owned CPU ring adapter. The bar's control ring
  never starts for edge.
- The caller authenticates with uname `shell` and aname `edge`. Reservation
  edge, thickness and resource budgets come from the host in the existing
  records and Limits.
- `src/tests/shell_edge_profile_test.c` covers offers, api, welcome,
  objects, events and submissions over the scripted peer.
  `ring_edge_role` in `owned_ring_session.h` covers an offer, its status, its
  release and the absent control ring.
- `src/tests/sophia_shell_files_role_peer.c` has an `edge` fixture. It is
  built by `make build/sophia_shell_files_role_peer`. Sophia's
  `shell_files_c_roles` host test passed with it on 2026-12-19. That run used
  supplied authority. It covered allocation, the owned image ring,
  presentation and one exact ActionAck.
- The Rust SDK offers `ShellClientOptions::edge(timeout)`. Its scripted tests
  cover both startup paths, the owned ring and refusal of unsolicited
  indicators.
- No installed Session has accepted an edge provider yet. Parity is recorded
  for these tests alone.

## Clipboard v2 trial, 2026-12-18

This opt-in trial is for t359. Revision 1 remains the default. Revision 2
is used only by callers that ask for it. See
[Portal parity](portal.md).

- **Requester:** C `sophia_pqr_init(..., 2, 2, ...)` matches the Rust
  session opened with (2,2). Revision 2 requires a Negotiated event
  carrying revision 2. Limits and the envelope stay at revision 1.
  - Only exactly (2,2) selects revision 2. A range that also includes 1,
    such as (1,2), expects revision 1. Any other range goes to the host,
    which refuses it.
  - Negotiated(2) is a protocol error unless the limits allow exactly
    65,536 bytes.
  - Non-clipboard requests are refused locally.
  - Payloads go up to `SOPHIA_PQ_CLIPBOARD_V2_BYTES` (1,048,576).
  - Each write is at most `SOPHIA_PQ_CLIPBOARD_V2_RANGE` (16,384)
    bytes, with one outstanding, within iounit and msize.
  - The host enforces the size cap with an explicit denial.
- **Codecs:** C `sophia_pq_decode_event_for` and
  `sophia_pq_encode_candidate_for` match Rust `decode_event_for` and
  `encode_candidate_for`. `sophia_pqs_init_for` and `sophia_pqt_init_for`
  carry the revision into a submission. The existing functions keep
  revision 1, and `sophia_pq_candidate` is unchanged.
- **Recipient:** C `sophia_pcv_init`, `sophia_pcv_open`,
  `sophia_pcv_fetch` and `sophia_pcv_finish` match Rust
  `Transfer::clipboard_v2`, `profile_ready`, `read_clipboard` and
  `result`.
  - Both check the exact profile, keep the `clipboard-v2` fid open, and
    read `transfer-v2` in chunks of at most 16 KiB up to 1 MiB, then an
    EOF read.
  - A remote error or a rejected reply discards the partial bytes and
    clunks both fids before failing.
  - Wire, deadline and malformed-reply failures stay terminal without
    clunks; the caller retires the connection.
  - The init deadline bounds the whole reader, idle time included.
    Fetch refuses at or past that deadline and never extends it: a later
    fetch deadline is clamped to it.

## Initial file refusals and image reads, 2026-12-26

The inspection and portal openers now return SOPHIA_9P_REMOTE for a
refused initial walk or open. Callers that inspected errno must switch
to sophia_ns_inspection_open_with_error or sophia_ns_portal_open_with_error.
These variants also write the full 32-bit number, including zero. Check
the return status first. This matches Rust PipelineError::Remote. Local
timeouts and malformed replies still have their own failure paths.

The adapters keep the wire number apart from the local read result.
Only wire ENOENT on image-channel itself yields ABSENT. An oversized
file or missing companion fails discovery. Neither allows byte fallback.
The standalone producer still takes a local read error. See the
[coverage record](../coverage.md) for the matching C and Rust wire 11 tests.

## Automatic portal recipient transport, 2026-12-18

Use Rust `Namespace::open_portal_api` or C `sophia_ns_portal_open`
for the read-only `api` file on a freshly authenticated portal-client
root. See [recipient coverage](portal.md#recipient-transport).

## Automatic inspection snapshot opener, 2026-12-18

C `sophia_ns_inspection_open` corresponds to Rust
`open_inspection_snapshot`. Both are blocking calls for a provisioned
inspection stream that launch authentication has just made ready. The
attached root must be the only fid, with no tag outstanding. Room for
one more fid opens the snapshot. Each call borrows the pinned directory,
the client and the root. C also takes a zeroed `sophia_9p_local` at a
stable address. Each returns the open read-only `snapshot` fid. There is
no transport flag.

Where the build can switch, the opener opens the inspection side
channel itself. It then walks and opens `snapshot` on the socket, so the
host has accepted the channel before discovery. Then it starts the
switch and drives it to completion. The whole call is bounded at three
seconds of `CLOCK_MONOTONIC`, including the switch's own two-second
deadline. Several cases keep the socket and skip the side channel:
a missing endpoint, an unsupported build, and no room for a third fid
for discovery. A clean refusal during discovery or Prepare also keeps
the socket, after the switch declines. The same-peer check stays
terminal on a mismatch. Retire the connection on any setup failure.
Nothing is replayed.

On success, C reports the path through `sophia_9p_local_active`. While
`local->wire` is set, drive and end it as described below. Otherwise
drive the client directly. The low-level entry points are unchanged.
The provision peer now selects through the opener and logs the path it
selected. Rust revision `3eda0be854` has the corresponding opener.
Both provision peers exercised the inspection export on rings and on
a fresh socket-only Session. Neither change affects panel v1.

## Local observer transport trial, 2026-12-16

The C setup driver can send the next discovery, barrier or confirmation
request in the visit that queued it if no output was eligible on entry.
It uses the ordinary bounded writer. An earlier write attempt, even one
that blocked, leaves the new request for a later visit. Both SDKs retain
the same wire order, peer checks, absolute deadline and retry rules.

On an active observer ring, Rust's blocking wait services ready work
directly and sleeps only on the notification socket. The C event loop
already reports immediate work and waits for input for returned credit.
Both clients check the two live peers before discovery and again before
descriptor transfer. C uses only the admitted stream for the initial
walk and open, then repeats the check before creating the mapping and
through confirmation. No panel wait or control record changed.

For an independently granted inspection role on Linux, call
`Namespace::inspection_channel` or `sophia_ns_inspection_channel` once
after attach. Both borrow the pinned directory and role stream. Absence
returns None or ENOENT. Keep using that socket. On success the caller
owns the nonblocking descriptor. Complete one ordinary role round trip
before passing it to the discovery entry point below. Retire the stream
on identity or ambiguous setup failure. There is no image channel.

Both clients bind one random 32-byte abstract name to the two socket
types. This routes the attempt within the view. Require matching live
kernel credentials on both connections. When a PID namespace hides the
host PID, require two live pidfds with matching pidfs device and inode.
Anonymous inode identity cannot qualify. Both provision peers select
from the supplied directory without a transport flag. Rollout remains
subject to Sophia's qualification.

The Rust and C peers start from fb8cae4 and 28a622b. On Linux with
compatible atomics the caller supplies one authorized role stream and
a dedicated, prebound descriptor channel. No discovery runs at login.
Each SDK checks the live process and socket types. The role owner must
establish that the channel belongs to this admission before handoff.

Rust takes an OwnedFd in `Pipeline::discover_local_transport`. Poll the
pipeline and `local_transport_source` with `control_interest` until
`control_deadline` clears. C takes ownership of the side fd in
`sophia_9p_local_begin`. Keep the zeroed local state at a stable address,
drive `sophia_9p_local_service` with monotonic milliseconds and poll
both interests until the absolute deadline or readiness. Keep servicing
the local state after selection. End it before closing the borrowed
stream. Drain ordinary completions in both loops. Use the active query
only after confirmation. No role acquires image access through this API.

A missing discovery file and a clean preparation refusal preserve
the same socket. A failed exchange after sending a descriptor ends the
connection. Never replay a request automatically. The Linux conformance
peer exercises a pending event read, flush, repeated snapshot reads,
foreign names, clean refusals and revocation. These tests use inherited
fixture channels. Real admission, performance and release parity remain
separate gates.

The two standalone `local_peer` programs also accept `pressure` and
`bad-ready` from the host test harness. In pressure mode the harness
uses a third socket on stderr for two test barriers. It resolves a
pending event before serving the queued flush, then holds the reader
while another observer runs. Both peers check the read-only refusal of
a maximum write, two full 65,536-byte replies and the 4,096 and 4,097
byte fragment boundaries. In bad-ready mode the peer requires terminal
failure. The harness supplies the failed exchange, checks for retries
and bounds exit separately for missing and malformed responses.

The host also cancels while awaiting Ready and checks a failed wait
after confirmation with a pending event read. Both peers use an invalid
nanosecond field to force EINVAL after arming. On either exit the caller
drops the Rust pipeline or ends the C owner and retires the borrowed
stream. The harness counts descriptors and mappings before process exit.

## Optional complete-write SFT transport, 2026-11-06

Paired bases: Rust `fd9330b64fb415dab8daacb769bcca835b546661`,
C `1e3b5a607a7d891d127dd996a3cf466539f660ec`.
Both clients probe write-only `frame-submit` after acquiring the reusable writer
on an explicitly negotiated r13 connection. Only lookup ENOENT selects absence;
other lookup/open errors terminate startup. A complete FrameCommit fitting
msize minus 23 and iounit (zero means unbounded) uses one Twrite at offset zero.
Other candidate kinds retain the existing pair path. Oversized records never
enter the complete-write node. Existing size behavior is preserved: C fragments
staging writes; Rust's ordinary queued lane refuses a record larger than msize
before any record write, with DroppedUnsent custody. This existing capability
difference is not fixed or hidden by the optimization; matching small-msize tests
pin the two behaviors. Node-iounit fallback is exercised in both clients.

No function signature, new opcode, automatic r13 opt-in, credit or ACK-policy
change. C's caller-allocated private state grows; rebuild consumers and foreign
bindings against the matching header and library before integrating this SDK.
The complete bytes stay owned by the pending submission through EAGAIN retries.
Full Rwrite and Submitted preserve existing custody semantics and reply-order
handling; short/contradictory replies or unknown disconnect never switch routes.
Definitive refusal still clunks staging, ESTALE ends the connection, and accepted
custody still requires its covering journal ACK before another record.

The caller's buffers and lifetimes are unchanged (Rust owned outbox, C bounded
caller storage). After definitive refusal C reopens the writer before the next
record; Rust opens it with that record, which may use the old pair once. Both
routes are allowed and neither repeats an uncertain submission. Independent
scripted peer tests cover payload identity, absent/iounit fallback, discovery
errors, backoff, both reply orders, refusal and uncertain custody. Host tests and
real-producer counting are separate gates, not a CPU performance claim.


## Terminal-only SFT, 2026-11-06

Paired bases: Rust `b483e1ee9d79730705d372ffcebd47c7b12c4514`,
C `0df720b0b1af7dd793f55b2bceac867bc1261b6b`.
Required capability bit 19 opts an r13 SFT connection into terminal-only
notices; bit 18 and existing image/content prerequisites remain mandatory.
Both SDKs require an exact matching grant, refuse unsolicited/missing grants,
accept terminal credit without a Prepared notice and reject Prepared under
this option. Ordinary r13 behavior and all byte layouts remain unchanged.
Caller-owned stream credit, source-release ownership and ACK batching are
unchanged; there is no automatic retry with a weaker capability request.
The bar, launcher, dock and descriptor negotiation masks preserve this option
without granting any role or image authority it does not already require.

Matching scripted negotiation and real journal tests cover the option,
missing/unsolicited grant, missing SFT, terminal credit and illegal Prepared.
Existing golden vectors and legacy lifecycle tests remain applicable. This
checkpoint is device-free, not native qualification or default enablement.
Host evidence: `~/.local/state/sophia-sft-terminal-only-implementation-01`.


## Worker-owned ring fills, 2026-10-30

[The worker rendering guide](../guides/owned-ring-worker.md) records independent C scenarios
paired with Rust `5d895652` / `4d81630` and the exact source bases. This is
behavioural parity under documented caller ownership. C uses its existing
pixels/offer split: callers exclude competing access, bind identity/geometry,
report worker failure and defer image close until worker completion. Rust's
owned loan enforces those storage properties. Do not claim automatic C loan
enforcement, native qualification or performance from this gate.

## Shell r10 owned ring, 2026-10-21

Contract: Sophia signed `c2193fa4b`, copied byte-for-byte into
`spec/sophia-owned-ring.md`, `spec/sophia-owned-ring-v1.kdl` and
`spec/golden/sophia-owned-ring-v1.tsv`, with the amended image-channel and
shell-files documents and KDL. Shell r10 (capability bit 15) is the only shell
CPU image path that Sophia's contract now accepts. Lock r2 sealed images,
DMA-BUF and metadata-only shell r1–r8 are unchanged. The r9 sealed shell
adapter stays in this series until Lom and Provlita migrate.

| Operation | C | Rust |
| --- | --- | --- |
| Capability, kind, revision | `SOPHIA_SF_CAP_OWNED_RING`, `SOPHIA_IC_KIND_BIT_OWNED_RING`, `SOPHIA_SF_REVISION_OWNED_RING` | `IMAGE_CAPABILITY_OWNED_RING`, `SHELL_IMAGE_SOURCE_OWNED_RING`, `SOPHIA_SHELL_OWNED_RING_REVISION` |
| Records (D4C1/D4F1/D4E1) | `sophia_or_*_encode`, `sophia_or_control_decode`, `sophia_or_source_decode`, `sophia_or_event_decode` | `shell_files::owned_ring` `RingRegistration`, `RingOffer`, `RingEvent` |
| Geometry | `sophia_or_geometry` | ring geometry in the codec |
| Ring memory | `sophia_ip_ring_create` / `sophia_ip_ring_close` | `sophia-isb` `MappedRing` |
| Registration | eager, after ChannelReady grants exactly 4; `ring_slots`/`ring_capacity` in `sophia_ss_image_config` | eager, after ChannelReady grants exactly 4; `ShellImageConfig {ring_slots, ring_capacity, content_grant_epoch}` (session), `RingProducerConfig` (producer) |
| Ring state | `sophia_ss_image_ring_state` (reason and control errno) | `RingProducer::ready`, `closed`, `cause`, `control_error` |
| Fill a slot | `sophia_ss_image_ring_pixels(img, slot)`, then `sophia_ss_image_ring_offer` | `acquire_slot` → `RingSlotFill::pixels_mut` → `commit`; or `image_upload_ring_fill` / `image_upload_ring` |
| Abandon a fill | do not offer; nothing is spent | `RingSlotFill::abort` or drop; nothing is spent |
| Offer custody | `sophia_ss_image_ring_info` (`adoptable`, `deadline_passed`), `_next` | `image_ring_offer` (`RingOfferState::Settled`, `deadline_passed`) |
| Cancel | `sophia_ss_image_ring_cancel` | `image_cancel` |
| Forget an offer | `sophia_ss_image_ring_forget` after RELEASED (adoptable or not), REFUSED or UNKNOWN | `image_forget` after `Settled`, `Refused` or `Unknown` |
| Native adoption | `sophia_ns_adopt_image` on an `adoptable` ring offer | `adopt_native_image` on a `Settled` ring offer |
| Sealed source at r10 | `sophia_ss_image_begin` refuses; the fd stays with the caller | `image_begin` refuses and returns the fd |
| Close | `sophia_ss_image_close` | drop |

Shared behavior.
- **Defaults.** One slot, with capacity equal to the granted `max_resource_bytes`
  rounded down to a multiple of four. A configured capacity above the grant
  fails locally before any write. Every registration may still meet
  RingRefused (Session headroom); that state is final for the connection, and
  there is no sealed or byte fallback.
- **Ring memory.** One memfd, allocated up front. GROW and SHRINK are sealed
  first; after the single shared writable mapping is marked DONTFORK,
  FUTURE_WRITE and SEAL are added, so the descriptor sent with D4F1 accepts
  no `pwrite` and no new writable mapping.
- **Ids and generations.** The SDK assigns offer ids from 1 and per-slot
  generations from 2 in steps of 2. It writes the generation word before the
  Offer and never touches the slot again until release.
- **Local refusals.** These spend nothing: dimensions out of range,
  `width*height*4` above capacity, a slot that is not free, and a resource
  already live in another slot.
- **Control writes.** One control write is active at a time. EAGAIN resends
  the identical bytes with 4–256 ms backoff. Any other errno is a definitive
  refusal; the id and generation stay spent.
- **Events and refusals.** An event may prove a record's acceptance before its
  Rwrite reply; a later refusal of that record is a contradiction.
- **Status evidence.** ResourceStatus is matched by grant and resource
  identity, never by transaction, because a cancel may carry its own. The
  application still receives every status. Failed ResourceRetire and
  ResourceCancel replies are Rejected statuses for the same resource, so no
  status settles a slot. Each live slot accumulates the terminal kinds it has
  seen (Accepted, Rejected, Cancelled). They are never cleared, and
  duplicates never fault. First, last and transaction never decide.
- **Release barrier.** Only the exact SlotReleased frees a slot: same ring
  identity, offer, slot, slot generation and resource. It selects the
  outcome, and it must match a kind already seen: reason 0 needs Accepted,
  reason 11 (Cancelled) needs Cancelled, and any other reason needs Rejected.
  The status then reports that outcome. Sophia emits status 4 only with
  reason 11, and status 3 with the same reason as the release. A release
  without matching evidence (including one before any status), a mismatch,
  ChannelClosed, socket closure or journal loss fails the ring and leaves
  live slots UNKNOWN, never reused.
- **Adoption.** Only a release with reason 0 and no generation change,
  after an observed Accepted, is adoptable.
- **Envelope at r10.** Only ChannelReady and ChannelClosed from the image
  event family, plus the Limits and Formats objects, are carried.
  ImageBegin, ImageAdmitted, SourceReleased, the ImageBegin receipt and
  ResourceStatus reason 13 are r9-only, and on an r10 journal they fail the
  session.
- **Local deadline.** Each offer's deadline is offer time plus the role's
  `transfer_timeout_ms`. `deadline_passed` (C `sophia_ss_ring_offer_info`, Rust
  `RingOfferInfo`, set by `RingProducer::expire`) flips while the offer is live,
  mirroring the sealed plane. It releases nothing: the slot stays unwritable
  and unforgettable until the final status and the exact SlotReleased.
- **Control fid.** A refused Tlopen of `owned-ring-v1` clunks its walked fid
  before the refusal is reported.

Independent tests.
- C: `owned_ring_codec_test` reads all 36 corpus rows. It applies shape decode,
  then capacity 184320 as a separate admission check, then the fd count, and
  re-encodes every accepted row byte for byte. Categories are not mapped to
  SDK refusals. It also covers geometry and canonical encode.
- C: `shell_image_test` adds ten r10 scenarios against the scripted 9P peer
  and a real SEQPACKET endpoint: refused control open (fid clunked); attach
  arguments; end to end (sealed begin refused, a passed deadline releases
  nothing); local and
  control refusals; cancel status under a foreign transaction; release before
  status; status evidence (failed retire and cancel replies before and after
  Accepted, a genuine refusal, and mismatched releases that fail); retired
  sealed events; RingRefused, local capacity refusal and journal loss; and native
  adoption, which is refused before release and for a rejected offer.
  `image_channel_codec_test` and `image_receipt_test` cover the role-qualified
  kind 4 and the r10 revision codec.
- Rust: Muse's scripted adapter suite (15 cases). Its revision is recorded when
  the Rust series is committed.

Production export: Sophia's `shell_files_c_roles` builds this SDK's
`src/tests/sophia_shell_files_role_peer.c` (launcher and dock at r10, direct
fill, settlement, forget) with `SOPHIA_C_SDK_SOURCE`, and `shell_native_sdk`
builds `src/tests/desktop_native_peer.c` (the native launcher lifecycle with a
ring offer settled by Accepted and the exact SlotReleased, then
`sophia_ns_adopt_image`). Both pass against sophia-d4-design with the C
2eb02472 and Rust ce926b53 pins.

Not covered: Lom/Provlita migration. The C commit and Rust revision must
both be recorded before Sophia moves its pins. Public struct layouts changed (`sophia_sf_client`,
`sophia_ss_image`, `sophia_ss_image_config`), so rebuild C clients and bindings.

## Mapped ISB builder, 2026-10-18

Both SDKs build an ISB in place, so producers fill pixels without a staging
canvas or a `pwrite` copy. The Rust builder lives in the new leaf crate
`sophia-isb` and is re-exported by `sophia-image-producer`.

| Operation | C | Rust |
| --- | --- | --- |
| Create with a resource bound | `sophia_ip_isb_create_bounded(width, height, max_bytes, &fd, &pixels, &bytes)` | `create_mapped_isb(width, height, max_resource_bytes)` or `MappedIsb::create` |
| Create without a bound | `sophia_ip_isb_create` (the same path, bound `UINT64_MAX`) | pass `u64::MAX` |
| Fill | write through `pixels` | `MappedIsb::pixels_mut` |
| Finish | `sophia_ip_isb_finish(fd, pixels, bytes)` | `MappedIsb::finish(self) -> OwnedFd` |
| Abandon | `munmap(pixels, bytes)`, then `close(fd)` | drop the builder |

Shared behavior. A zero dimension, a stride above `UINT32_MAX`, a size above
the slice-length or pointer-difference limit (Rust `isize::MAX`, C
`PTRDIFF_MAX` and `SIZE_MAX`) or the file-offset limit (`INT64_MAX`), or a size
above the caller's bound (normally the role's granted `max_resource_bytes`) is
an argument error before anything is allocated. On 64-bit targets the
pointer and offset limits coincide; on 32-bit targets a single 4 GiB row is
refused. The
memfd is `CLOEXEC` and sealable. `fallocate` mode 0 sizes it and allocates
every page, and GROW and SHRINK are sealed at once, so the backing cannot
shrink beneath the mapping. The one shared writable mapping is marked
`MADV_DONTFORK`, so a forked child holds no writable alias that would block
F_SEAL_WRITE or outlive it. Finish unmaps, adds WRITE, GROW, SHRINK and SEAL,
and reads the seals back before reporting success. Up-front allocation reports
ordinary memory exhaustion at creation rather than as a fault while filling.
That narrows `SIGBUS` exposure; it does not rule out hardware memory errors or
kernel reclaim faults, and neither SDK claims it does.

A forked child has no copy of the mapping. It must not touch an inherited
builder: Rust callers must neither use nor drop it (`std::mem::forget`), since
dropping would unmap whatever the child has since mapped there, and C callers
must neither access nor `munmap` the pixels. The child also inherits the
unsealed fd until `exec` (`CLOEXEC`), and must close it or `exec` without
writing to it. `fork` is already `unsafe` in Rust; the builder adds no safe
path to either state.

Ownership differs idiomatically. C callers hold the fd throughout and keep it
on every finish result; REFUSED means the seals are missing and the fd must not
be offered. Rust exposes no fd before `finish`, which consumes the builder and
closes the fd on any error (`IsbError::Refused(errno)` or
`IsbError::Unsealed(seals)`); `create_mapped_isb` maps these to
`ProducerError::Argument` and `ProducerError::Refused`. Rust's writable view
borrows the builder, so no write can follow `finish` (a `compile_fail`
doctest pins error E0505); C relies on caller discipline.

The existing C `sophia_ip_isb_create` keeps its signature but now takes the
hardened path: it allocates up front, seals size at creation, excludes the
mapping from fork and refuses a stride above `UINT32_MAX`. Callers must not
resize or remap the fd; no SDK caller or test did. Rust's `pwrite`-based
`IsbSource` / `create_isb` / `finish_isb` remain for compatibility and still
copy every byte. `sophia-isb` is the only Rust crate that permits `unsafe`: it
denies it at the crate level and allows it only in its private `mapping`
module. Every other crate, including `sophia-image-producer`, keeps the
workspace `forbid`.

Independent tests. Rust `sophia-isb`: exact pixels and length through sealing,
every seal verified with write, grow, shrink, `fallocate` and further-seal
refusal, bounds (exact size accepted, one byte under refused, stride and
overflow refused), kernel `smaps` flags `rd wr sh dc` on the live mapping, a
cross-thread finish, the borrowed-view compile failure, and one FD/mapping
accounting test covering refusal before allocation, abandonment, finish and
a mapping refused under a lowered address-space limit after the memfd was
allocated. `sophia-image-producer`: a mapped source is admitted and crosses
the socket with exactly the bytes written through the mapping. C
`isb_mapped_test`: the same bounds, pixel, seal and cleanup cases with output
sentinels, size seals while mapped, a writable remap refused after finish, a
real `fork` in which finish succeeds while the child lives and the child's
write faults, and a negative control that restores inheritance and observes
F_SEAL_WRITE fail with EBUSY.

Evidence (Sophia `isb-client-migration-20261018`):
`claude-mapped-isb-rs-workspace-test.log`, `claude-mapped-isb-rs-clippy.log`,
`claude-mapped-isb-rs-fmt.log` and `claude-mapped-isb-c-check.log`. These are
device-free SDK checks. They make no performance or native-presentation claim,
and Sophia and comparator adoption are separate.

## ISB-only resource APIs, 2026-10-18

This supersedes the byte-upload operation maps and B3 upload-window history
below. Shell and lock clients no longer open upload files or expose byte-upload
helpers. Shell ResourceBegin/Chunk/End and lock ResourceBegin/End are refused
locally before spending a submission identity. Passive record codecs remain
available for negative conformance tests; portal transfer APIs are unaffected.

| Operation | C | Rust |
| --- | --- | --- |
| Shell image submission | `sophia_ss_image_begin` | `ShellConnection::image_begin` |
| Owning native session image submission | attach `sophia_ss_image` to the session | `NativeLauncherSession::enable_image`, `image_begin` |
| Adopt settled launcher pixels | `sophia_ns_adopt_image` | `adopt_native_image` / owning session `adopt_image` |
| Offer the launcher over shared pixels, revision 19 | `sophia_launcher_hello` | `ShellClientOptions::launcher_pull` |
| Bind its source; the first bind waits only in Rust | `sophia_ns_pull_bind` | `NativeLauncherSession::pull_bind` |
| Follow a new allocation | `sophia_ns_pull_rebind`: 0, `SOPHIA_9P_BUSY`, `SOPHIA_LAUNCHER_PLACE_CHANGED` | `pull_rebind`: `Started`, `LoanOpen`, `PlaceChanged` |
| Draw and lend one picture | `sophia_ns_pull_ready`, `_fill`, `_abort`, `_offer` | `pull_ready`, `pull_fill`, `pull_abort`, `pull_offer` |
| Lock image submission | `sophia_lc_image_begin` | `Session::image_begin` |
| Cancel an image offer | role image adapter cancel | role image adapter cancel |
| Resource retirement | native resource retire / lock ResourceRetire | native resource retire / lock ResourceRetire |

Image submission transfers source custody only on success; Busy/refusal leaves
the source with the caller. Adoption still requires Accepted and settled
Retained disposition, consumes the offer only on success, and keeps retirement
waiting for ResourceReleased. Both SDKs preserve late matching Accepted without
resurrecting a retiring resource. Public struct layouts changed: rebuild C
clients and bindings.

The independent C and Rust lock conformance peers each passed sealed-image
submission, presentation, chord/entry events and unlock against Sophia's current
production export. Protected launch tests separately cover revocation with an
ImageBegin staged locally before custody and replacement with a fresh epoch.
These are device-free tests, not physical-locking or performance qualification.
Evidence: `isb-client-migration-20261018/isb-only-{c,rust}-lock-conformance-01.log`
and the corresponding `lock-auth-export` logs. SDK source publication and Sophia
verified-pin adoption remain separate from the runtime's pending full gate.


## Native ISB resource adoption, 2026-10-18

Rust `ShellConnection::adopt_native_image` and C `sophia_ns_adopt_image`
transfer a producer-verified Settled, Accepted, Retained offer into the native
launcher's bounded resource registry. They check the role connection, content
grant, dimensions, byte bound, duplicate resource identity and registry capacity.
Success forgets the offer inside the operation; failure leaves the offer and
registry slot untouched. No caller-supplied acceptance claim is used.

Image metadata's `admission_epoch` is the content grant epoch, not the
connection epoch. Callers obtain it from negotiated ContentLimits. The two
epochs can differ; the producer knows only the connection epoch, while the
server and native adoption helper check the content grant.

An already retained image can be adopted after image-channel closure while its
role connection remains live. Role closure, stale grants and unaccepted or
unsettled offers refuse adoption. Retirement still waits for ResourceReleased;
forgetting an offer neither releases the resource nor permits replay after
release. A matching late Accepted is an idempotent no-op even during retirement.
A wrong offer transaction, downgrade to Admitted or contradictory rejection
fails the lifecycle.

Both SDKs independently exercise settlement, rejection, cancellation, closure,
capacity, grant and dimension bounds, duplicate identity, retirement, release
and contradictory statuses through scripted 9P and real SEQPACKET peers. C
consumes its retained application-event head before awaiting a later journal
read; Rust buffers observations separately. C's late-status control supplies a
repeated Accepted through the peer; Rust also covers its original buffered
Accepted arriving at the lifecycle after adoption. These establish local SDK
custody, not authenticated production admission or physical presentation.

C consumers must rebuild: `sophia_ns_resource` now carries the adopted offer.
The former byte-upload APIs are removed in the ISB-only series above; image
adapters never select them as fallback.

## ISB-only image setup and content roles, 2026-10-18

The image producer in both SDKs now returns Error after every channel closure;
there is no byte-fallback configuration or Bytes path. A closed adapter cannot
be replaced on the same connection. Existing cancellation, journal-loss and
SourceReleased custody rules still apply. Legacy byte APIs remain temporarily
for migrating callers and are not selected by an image adapter.

Rust `ShellConnection::enable_image` and C `sophia_ss_image_attach` allow setup
after negotiated Limits. Clients pass the real role bounds and transfer timeout,
then wait for Hello/ChannelReady. Both require the r9 sealed and content grants;
setup never adds authority. C also supports attaching during negotiation, and
Rust's existing image constructors remain available. Times stay in the caller's
monotonic domain. Endpoint directories belong to the admitted role connection.

Bar, dock and launcher use the same shell image channel. Launcher exact masks
and C dock exact masks now admit their existing role grants plus sealed at r9;
no other grant is added. Rust catalog operations accept the known r8 and r9
revisions with their existing capability. Protocol introduction constants and
wire encodings are unchanged. Metadata-only connections retain their behavior.

Independent scripted C/Rust controls drive dock and launcher from Limits through
real SEQPACKET Hello, ImageBegin, descriptor transfer, Accepted and Retained
settlement, using each role's ordinary content observation path. They also
exercise missing grants, invalid role masks, closure and cancellation. These are
supplied-authority fixtures, not protected launch or native presentation proof.
Consumers must rebuild for the removed configuration field and path variant.

ISB terminology (2026-10-18): both SDKs expose the same Immutable Shared Buffer
construction and finalization operations, through Rust `create_isb` /
`finish_isb` and C `sophia_ip_isb_create` / `sophia_ip_isb_finish`. Existing image
producer, shell-adapter and lock-adapter scenarios exercise the renamed APIs.
The naming change preserves source-kind encodings and custody behavior.

## Producer transport and revision preconditions, 2026-10-17

The producer accepts only the implemented shell r9 or lock r2 selection and
requires a SEQPACKET socket at attach. Refusal preserves caller FD ownership
and the Discovered state. The Rust producer under review applies the same
checks; its role adapters and full parity qualification remain unfinished.

## Lock sealed-source refusal names, 2026-10-17

Both SDKs name lock r2 reasons `invalid_source` (10) and
`validation_timeout` (11). Wrong backing length retains `size_mismatch` (4).
The existing open-vocabulary codecs already preserve these values; no decoder
bound or negotiation behavior changes. Rust producer/adapters remain unfinished.

## Sealed-image offer cancellation, C, 2026-10-17

Both C adapters cancel an offer with the existing ResourceCancel record; no
wire kind is added. The record's transaction is the offer ID, and its resource
is the offer's resource. The shell record carries the files connection epoch
as grant_connection_epoch and the offer metadata's admission_epoch as
grant_content_epoch. sophia_ss_image_cancel returns a session ticket;
sophia_lc_image_cancel queues the lock client's one submission.

sophia_ip_cancel marks an offer on the producer. The mark is permanent: an
admitted source is never sent afterward and its descriptor stays held, even
when the cancel is refused or never answered. Settlement is unchanged. Only
SourceReleased closes the descriptor and settles an admitted offer, and
journal loss makes it UNKNOWN. A Cancelled status before admission refuses
the offer as before. After admission, a Cancelled status is recorded and the
offer still waits for SourceReleased; there is no early release. Acceptance
may win the race with the cancel, in which case Accepted is kept and the
release that follows settles the offer. An owner-initiated Cancelled routes
the same way without a local mark. Nothing is inferred from the cancel's own
outcome.

A cancel may be queued before ImageAdmitted, behind ImageBegin on the same
connection. Queue room is checked before the mark, so BUSY changes nothing.
The shell cancel ticket is the caller's alone: whatever its outcome, the mark
stays and custody is unchanged, and session end is journal loss as for any
offer. The lock adapter is BUSY while any submission is in flight or its
transaction file is recycling. A mark is refused once the offer has a status
or a mark, or is refused, settled or unknown.

A refused End or Cancel closes a byte upload in either client only when the
refused record names the upload's resource ID and generation. A refused image
ResourceCancel therefore leaves a byte upload's pending End alone. The shell
check is in shell_files/client.c and the lock check in lock_files/upload.c.

ABI: struct sophia_ip_slot gains cancelled and struct sophia_ip_offer_info
gains cancel_requested; callers must rebuild. Rust has no offer cancellation
yet. Tests: image_producer_test cancellation, shell_image_test cancel_before_admission,
cancel_races, cancel_lost_with_session and cancel_beside_upload, and
lock_image_test cancellation, cancel_beside_upload and cancel_journal_loss.
The scripted lock peer leaves a ResourceCancel naming the last ImageBegin's
resource for the test to answer, and can hold an upload End's status.

## Lock sealed-image adapter, revision 2, C, 2026-10-17

The lock client now adopts the explicit selection for every caller. Before
negotiation it decodes at the lower of the offer's maximum and 2; Negotiated
must select a revision inside the offered range, with grants within the
request, before any later event is decoded at the selected revision. An offer
of revision 1 is byte-identical to before. sophia_lc_init accepts capability 2
(sealed images) only with a maximum revision of 2 or more, and still refuses
capability 3 (DMA-BUF).

sophia_lock_image.h adds an optional adapter, mirroring the shell one. The
caller attaches it after sophia_lc_init or sophia_lc_init_attached and before
Negotiated arrives; the offer must span revision 2 and request capability 2.
After a selection of 2 with a sealed grant, sophia_lc_image_dispatch reads
image-channel, image-limits and image-formats through the client's own 9P
wire, one set per pass, with the shell's ENOENT, back-off and formats-cap
rules, then connects and attaches the image socket. A selection of 1, or no
sealed grant, closes the producer as unavailable, so the byte path serves
images when the caller allows it. The client is clockless: dispatch drives
discovery and connect, and records routed inside sophia_lc_service use the
producer's last time.

Image events (0x7001 to 0x7004) at revision 2 are consumed and acknowledged
by the client and routed to the producer; sophia_lc_event never returns them.
An image event without the adapter, at selection 1, without a sealed grant,
of another epoch or out of sequence fails the client. ResourceStatus naming a
live offer as its transaction, for the same resource, is routed and still
presented; status 1 is not routed, and Rejected reason 9 means unavailable.
ImageBegin is the client's one submission, so begin is BUSY while any
submission is in flight or awaits its ack. A refused submit, or a terminal
client whose ImageBegin submit was never queued, refuses the offer. A submit
possibly sent when the client ends is journal loss. See the offer
cancellation section for ResourceCancel naming an offer.

ABI: struct sophia_lc_client gains a trailing image pointer, the image
submission and whole-file-read fields, and struct sophia_lf_negotiated already
carries selected_revision; callers must rebuild. Rust has the selection
(8618793) but no lock image adapter yet. lock_image_test drives the adapter
against the scripted lock peer, now shared as src/tests/lock_client_peer.h,
and a real SEQPACKET endpoint.

## Explicit lock Negotiated selection at r2, C, 2026-10-17

Lock revision 2 carries its selection on the wire. Negotiated's u16 at body
offset 0 is selected_revision, 1 or 2, and is never inferred from the granted
capabilities. Granted capabilities must include PRESENT (bit 0) and stay
within mask 15. Bits 2 (sealed images) and 3 (DMA-BUF images), now named
SOPHIA_LF_CAP_IMAGE_SEALED and SOPHIA_LF_CAP_IMAGE_DMABUF, are valid only
when the selection is 2. An explicit selection of 2 with mask 1 or 3 is valid.
The body stays 16 bytes and every other rule is unchanged.

sophia_lf_decode_revision and sophia_lf_encode_revision accept a selection
from 1 up to the given bound and preserve it in the record. Checking it
against the offered range is the caller's. sophia_lf_decode and
sophia_lf_encode stay revision 1: they read and write selection 1 with grants
within PRESENT|CHORDS, and refuse selection 2.

ABI: struct sophia_lf_negotiated gains a trailing uint16_t selected_revision,
so callers that embed it must rebuild. The plain decoder sets it to 1, and on
encode 0 means 1, so zero-initialized callers keep their bytes. The matching
Rust change is 8618793. Nothing advertises lock r2. image_receipt_test covers
plain selection 1 and its refusal of 2, byte identity under bound 1, every
mask with PRESENT at selection 2 and its refusal below bound 2, image bits at
selection 1, selections 0 and 3, missing PRESENT, unknown bits, reserved
bytes, the chord bound, length and capacity.

## Shell sealed-image adapter, BAR at revision 9, C, 2026-10-17

sophia_shell_image.h adds an optional adapter that joins a BAR shell session
to the image producer. The caller attaches it after sophia_ss_open_* and
before negotiation completes. The session offer must span revision 9,
require capability bit 13 and not request bit 14; DMA-BUF is never
requested. After an r9 welcome with sealed images, the adapter reads
image-channel, image-limits and image-formats through the session's own 9P
wire, one complete set per pass, hands the set to the producer, connects the
discovered endpoint beneath the caller's endpoint directory and attaches it.
For shell and lock, a wire refusal of walk, open or read on any of the
three discovery files ends image discovery for this connection. Only
ENOENT on image-channel means absence. Wire 11 is a discovery failure.
The role session stays usable. A complete set with mismatched generations
and a retryable connect still use the same backoff (4 ms doubling to
256 ms) inside the original startup deadline.
The image-formats read is capped at the contract's 64 + 40 * 4096 bytes even
when the caller's storage is larger, so a longer file is a discovery error.

At r9 the session decodes journal records with the revision 9 codec. Image
events (ImageAdmitted, SourceReleased, ChannelReady, ChannelClosed) are
consumed by the session and routed to the producer; sophia_ss_event never
returns them, including after the session ends. A ResourceStatus whose
transaction names a live image offer for the same resource is routed once
and still delivered to the application; status 1 is not routed. ImageBegin
is queued as an ordinary candidate with its own ticket, after queue room is
checked so the caller keeps its descriptor on BUSY. A refused or unsent
ImageBegin is a definitive pre-admission refusal; a session end with offers
in custody is journal loss. With the adapter attached, a welcome granting
image bits below r9 fails the session; an unattached session still fails on
any image event.

ABI: struct sophia_ss gains a trailing `struct sophia_ss_image *image`
pointer, and struct sophia_sf_client gains image-mode and whole-file-read
fields at its end. Both are caller-allocated public layouts, so callers must
rebuild against this header. With no adapter attached every path is
byte-identical to before. Launcher, dock and descriptor profiles are not yet
covered; the lock adapter follows separately. shell_image_test drives the
adapter against the scripted 9P shell peer and a real SEQPACKET endpoint.

## Clockless image-channel producer, C, 2026-10-17

sophia_image_producer.h adds the producer side of the image side channel
for the shell at revision 9 and the lock role at revision 2. It owns no 9P
and no clock. The role client reads one discovery set per pass and passes it
in, attaches a connected SEQPACKET socket, routes journal records and
resource statuses, and wraps the 96-byte ImageBegin body that begin returns
in its own record header and submission. The struct is a public fixed
layout, like sophia_ss and sophia_lc_client.

After a successful attach the producer owns the socket. After a successful
begin it owns the sealed source descriptor; on any other result the caller
still owns it. Begin takes sealed sources only, with all four seals and the
exact logical size. Discovery naming a source kind that negotiation did not
grant is a fatal discovery error, never narrowed; a set without the sealed
kind is clean unavailability. Offer IDs start at 1 and never repeat, at most the
discovered offer bound are live, and a source is sent only after
ImageAdmitted with byte-equal metadata. A failed or uncertain send closes
the producer's descriptor and leaves the offer ambiguous; it is never sent
again. A deadline begins at begin and expires locally only: the offer keeps
custody until a definitive refusal, SourceReleased or journal loss.
Contradictory records close the channel with a fault while every offer keeps
custody. Records of another epoch are ignored, and so are events for offers
already forgotten after their definitive end.

path() returns BYTES only for a clean closure (discovery absent, sealed
sources unavailable, peer or revoked closure, offer IDs exhausted) when the
caller allows byte fallback. Denied or malformed discovery, Hello and
startup timeouts, protocol faults, journal loss and caller closure are
errors even with fallback allowed. The connect helper is nonblocking and
reports a full listener backlog as AGAIN. sealed_create and sealed_finish
build a memfd source and seal it after unmapping.

This is C only and wires no session: no role client advertises r9 or r2
from this change. image_producer_test drives the producer against a
scripted owner over a real SEQPACKET socketpair for both roles and checks
the FD table after every case.

## Coordinated receipt and coherence checkpoint, 2026-10-17

Rust 93fe07b provides the shell r9 and lock r2 Submitted receipt entry points
corresponding to C 21d03b8. Both preserve plain codecs and earlier revisions,
carry ImageBegin as the actual candidate kind, and independently test legacy
byte identity and malformed receipts. Specs declare the additional receipt
value only at the corresponding negotiated revision.

Rust now also supplies caller-context packet checks and cross-object discovery
coherence for both roles. Rust revalidates public typed limits and formats;
the C coherence API requires decoded inputs. Both leave narrowing after
ChannelReady to the caller. These are codec capabilities, not channel or
authenticated custody implementation.

## ImageBegin Submitted receipts at shell r9 and lock r2, C, 2026-10-17

A Submitted record that acknowledges an accepted ImageBegin candidate names
the real kind, 0x7000. The C codecs carry it only through the explicit
revision entry points: sophia_sf_decode_revision and sophia_sf_encode_revision
at shell revision 9, and the new sophia_lf_decode_revision and
sophia_lf_encode_revision at lock revision 2. Both validate the record with
the legacy codec and one legal stand-in kind, then restore 0x7000, so every
other Submitted rule is unchanged: nonzero submission, zero reserved bytes,
event identity and the exact 48-byte length. sophia_sf_decode/encode and
sophia_lf_decode/encode, and every earlier revision, still refuse 0x7000.
The other image kinds and values outside the legacy range stay refused at
every revision. The lock _revision entry points accept revisions 1 and 2.
Negotiated's explicit selection is recorded in its own section above.

This is C only. The matching Rust entry points are recorded with their own
change. Selecting a revision in these calls advertises nothing; no session
offers shell r9 or lock r2, and no channel exists. image_receipt_test covers
both roles: legacy kinds byte-identical through every entry point, refusal
below the receipt revision, the other image kinds and out-of-range neighbors,
reserved, identity and over-length variants, and other 48-byte records with
0x7000 at the same offset.

## Coordinated image codec and KDL checkpoint, 2026-10-17

Both SDK spec copies now declare the seven image kinds with explicit classes.
Rust shell envelopes require an explicit negotiated r9 for those kinds, and
lock envelopes require r2. Ordinary entry points retain their old vocabulary.
The C image codec remains separate from its legacy role codecs. Neither SDK
changes the revisions it offers or opens a descriptor channel.

Explicit shell ResourceStatus entry points in both SDKs admit reason 13 only
for Rejected at r9. Rust sizing follows the same rule without allocating.
Legacy entry points and the other seven reason fields retain the <=12 bound.
The Go oracle has matching revision-aware support but still offers old revisions.

Rust packet and discovery values are owned; formats own their row vector.
C format rows borrow the original input bytes, while its packet and discovery
values are copied. C also supplies cross-object coherence and caller-bound
checks. Rust body codecs do not yet supply that check: the discovery reader
must compare epochs, all three generations, discovery/limits equalities,
source-kind grants and per-output bounds before Hello. Actual received FD
counts are also a separate caller check in Rust. This gap blocks a claim of
complete discovery/packet-admission parity; it does not activate a fallback.
No channel I/O, authenticated endpoint, custody implementation or performance
result is established by this codec checkpoint.

## Public image-channel codecs and shell r9 reason 13, C, 2026-10-17

The C SDK now has a passive public codec for the accepted image-channel
contract, declared in sophia_image_channel.h. It encodes and decodes the 40-byte
Hello and 200-byte Source packets, the seven shared records from ImageBegin
(0x7000) to ImageFormats (0x7006), and the ASCII discovery file. A separate
check compares one discovery set, meaning discovery, limits and formats, against
each other and against bounds the caller supplies from its role. A successful
check yields the expected role, epoch, channel generation, source kinds and
size bounds for packet decoding. Validation runs in a fixed order and each
refusal reports the first failed check, preserving the corpus categories. That
order is not the contract's field-table order. Encoders decode what they wrote
and return the same category, so they cannot emit bytes the decoder refuses.
Format rows are the one borrowed view: they point into the caller's input
buffer, which must stay alive and unchanged while the view is used. Packet and discovery results are owned
copies. DMA-BUF plane offsets and strides are left to the import validator;
the codec checks only descriptor order and reserved bytes for those rows.

The codec performs no I/O and holds no descriptors. It does not check seals,
map memory, enforce budgets or decide custody, and it does not open a channel or
advertise anything. The role codecs are unchanged. They still refuse the
0x7000 kinds, and sophia_sf_decode and sophia_sf_encode still refuse reason 13.
The new sophia_sf_decode_revision and sophia_sf_encode_revision take the
negotiated shell revision. At revision 9 they admit ResourceStatus reason 13,
image_channel_unavailable, but only with status 3 (Rejected). Every other
status, ResourceReleased and every earlier revision keep the existing bound.
Revisions outside 1 to 9 are argument errors. The shared reason helpers are not
widened. The lock reason vocabulary was already open; it now names reason 9.

image_channel_codec_test reads spec/golden/sophia-image-channel-v1.tsv at run
time. All 54 cases give their expected category. Every accepted case round
trips byte for byte, and every strict prefix and one-byte extension of it is
refused. Further controls cover two-plane DMA-BUF shape, unused and reserved
plane bytes, overflowed sizes, dispositions, close reasons, record direction,
limits grant pairs, format row order and flags, the 4097-row ceiling,
per-output and dimension bounds, and each generation in the coherence check.
All 59 bounded source mutants were killed. The test also passes under
clang AddressSanitizer and UndefinedBehaviorSanitizer.

The coordinated checkpoint above records the Rust counterpart and the remaining
coherence/admission gaps. The Go oracle now checks the negotiated revision;
none of these changes makes a production connection negotiate r9.

## Acceptance-time image-channel boundary, 2026-10-17 (historical)

The spec copies now include the shared shell/lock descriptor contract and its
54-case sealed-only corpus. The coordinated Sophia acceptance changes both
topology contracts and reserves ResourceStatus Rejected reason 13 for shell r9.
At acceptance the SDK codecs kept the <=12 bound and did not advertise r9;
Sophia's Rust emission path and the Go oracle then also retained <=12.
The coordinated checkpoint above supersedes that codec boundary. Production
connections still use the old revisions; authenticated discovery and channel
service remain t338 work in both SDKs.
Lock's reason vocabulary remains open; reason 9 is named for the r2 refusal.

This is a spec/evidence update, not public descriptor API or ABI support. The
existing byte APIs, advertised revisions and production behavior are unchanged.
The local lifecycle peers remain models, not authenticated export, worker or
GPU-completion proof. The image contract is authoritative for subsequent work.


## Draft image codec fixtures, 2026-10-17

Independent test-only decoders exercise 53 reviewed vectors from proposed Sophia
x6jp929h (3a1e5588d): channel Hello/Source, records 0x7000–0x7006 and discovery.
Each rejects every truncated prefix of a valid case and trailing bytes.
An additional one-row/64-byte formats case brings the corpus to 54. Formats
length is checked before capacity or sealed-only support. A separately generated,
correctly sized 4097-row object reaches Capacity; the old short 4097-row case
now correctly reports Length.
Every corpus row also names its required refusal category; malformed data,
stale identities, count/arithmetic failures and incoherent snapshots cannot
substitute for one another. These enums are fixture diagnostics, not new wire
reason codes. Channel, limits and formats generations are decoded independently
and compared between discovery and both objects. Matching changed generations
pass; changing only discovery or one participating object fails coherence.
The fixture fixes the admitted grant/allocation and sealed-only discovery;
it is not a general DMA format decoder or a public protocol implementation.
The source corpus is draft-vectors.json (d76d9b3f84854dabb04a223c522bd6001af2b85a0fc73b2987de16e1d6b6e71a)
and draft-object-vectors-r2.json (8444e92f1f1db24165f2576aa02376a4f3f46825169cc4792fc517325771775b).
Their literal cases are copied into test support only, not normative spec/.

On Linux, both decoders also compare declared bytes to real sealed file sizes:
0, 7 and 9 bytes refuse an 8-byte declaration, while 8 passes. Unsupported seal
queries refuse. These checks do not transfer the file through an authenticated
owner or validate pixels. Production codecs, admission, journal custody and
DMA-BUF validation remain unimplemented by this slice; no public ABI changes.

## Proposed image-channel kernel fixtures, 2026-10-17

Sophia's proposed t337 design (x6jp929h at fb5d2ae57) now has independent
Linux kernel-prerequisite tests in both SDK trees. They exercise real SEQPACKET
SCM_RIGHTS, required seals and FUTURE_WRITE rejection, producer-close survival,
receiver CLOEXEC, missing/extra rights, control truncation, bounded nonblocking
send backpressure and socket writable readiness after draining the burst. The
fixture bounds SO_SNDBUF and accepts ETOOMANYREFS as a distinct per-user limit;
POLLOUT proves socket progress, not availability of an SCM_RIGHTS credit.
Each checks its FD-table count returns to baseline, not the lifetime of kernel
references invisible in /proc/self/fd. Truncation with no control storage must
deliver zero FDs. C additionally verifies that a shared writable
mapping makes F_ADD_SEALS(F_SEAL_WRITE) fail with EBUSY, a received sealed mapping
survives closing both producer and receiver FDs, and a new shared writable
mapping fails EPERM. Rust keeps its unsafe-code
prohibition and checks the resulting seal requirement without mapping memory.
(Since the 2026-10-18 mapped builder, `sophia-isb` alone permits `unsafe`, in
its private mapping module.)

These tests use no new public API and do not implement the proposed transport.
They establish kernel prerequisites only, not codec, authentication, admission,
journal custody, GPU completion or production-export conformance. C runs
descriptor_kernel_test; Rust runs sophia-shell-client's descriptor_kernel test.
The draft custody matrix remains to be implemented independently in both SDKs.
No public ABI or vendored contract changes are part of this fixture slice.

## Proposed image-channel lifecycle and custody fixture, C peer, 2026-10-17

The C SDK now carries an independent peer for the sixteen-case custody matrix in
Sophia's proposed x6jp929h design. It was written by a different author from the
Rust peer in sophia-shell-client and shares no code or codec with it. Two test
programs, descriptor_lifecycle_test and descriptor_custody_test, run in the
Linux check-files target. They cover optional discovery, snapshot replacement,
readiness, duplicate channels and bad Hello, offer IDs, source send, ambiguous
send, kernel seals, ancillary ownership, the expiry race, cancellation in three
phases, channel loss, journal loss, 9P epoch end, capacity and sealed backing.
Every case runs once for the shell role and once for the lock role, including
the role-specific channel-unavailable reason, shell 13 and lock 9.

The fixture holds two separate state machines, an owner standing in for Sophia
and a producer standing in for an SDK client. Source and Hello packets cross a
real SEQPACKET pair with real SCM_RIGHTS references to real sealed memfds, and
received descriptors are checked for close-on-exec and counted back to the FD
baseline. Discovery text is parsed strictly and the limits and formats objects
are compared by their draft offsets. Journal events are structured values passed
in process, not encoded records; their bytes are covered by
descriptor_draft_codec_test. Both models are clockless: the caller supplies time
and its own drive-pass identity, and the producer exposes writable interest and
its next deadline. Discovery reads at most one complete set per caller pass, the
first included, which is the stricter of the two readings of the draft.
Admission reserves the offer slot, two terminal journal slots, the declared
sealed backing bytes and a backing slot together; acceptance moves that charge
into the retained backing instead of duplicating it. Epoch end retires every
backing, so an unleased one is unmapped at once and a leased one lives until its
last consumer lease ends, with no event on the dead journal. A Source whose
metadata differs from the admitted record faults the channel, and packet shape,
including descriptor counts, is checked before the stale-ID lookup so a stale
ID cannot hide a malformed packet. Channel loss withdraws interest in every live
offer: unsent and synchronously held sources release at once with disposition
4, and submitted work releases with disposition 5 only after its fake safe
cleanup. A producer never
sends after ChannelClosed, even for an offer still awaiting its release. On a
live journal with no free slot, a retired and unleased backing keeps its slot
and charge until ResourceReleased can be recorded, then records it exactly once.

The owner model is not an authenticated endpoint. Its credential check compares
SO_PEERCRED with the test process and proves nothing about supervised launch.
GPU custody is a fake completion signal that tests transitions only; it cannot
prove that GPU reads ended, safe rollback or quarantine cleanup. Validation
units run synchronously, so cancelling between them may unmap at once; that is
not evidence about cancelling an in-flight worker. No public ABI,
library code or vendored contract changes are part of this slice.

Both programs also pass under clang AddressSanitizer, LeakSanitizer and UBSan.
Twenty-nine mutants of the model, each breaking one named custody rule in a separate
source copy under a hard timeout, all fail a named assertion in the case that
covers that rule.

## Queued shell submit (B2), 2026-10-17

Review follow-up: both SDKs retain a full successful submit reply as authoritative
custody on disconnect or terminal failure, including while the record reply or
journal event remains missing. This also aligns the ordinary AwaitSubmitted
path. Live progress still waits for the journal; the reply does not advance the
covering-ACK barrier. Malformed journal data fails validation but cannot erase
independently established custody.

C preserves its existing stale-session classification for ESTALE on the record
write, retaining the record errno while draining the paired submit. Rust continues
to report a record-write refusal as a protocol error, as before B2. Both stop the
connection and preserve the same custody; their terminal error categories differ.
The B2 C client layout already changed, before B3: rebuild every C consumer and
foreign-language binding with the matching header and library.

Both SDKs may issue submit behind the final record fragment before its reply.
They retain both outcomes, preserve observed custody and stop after a failed
record without retrying the incomplete assembly. Normal submit retry remains
unchanged after a successful record write. Caller APIs and buffer ownership
are unchanged; C's client storage layout grows, so consumers and bindings
must rebuild against matching headers and library.

Rust can queue covering ACK, record and submit together on a reusable writer.
C keeps its confirmed-ACK barrier, then queues record and submit together.
This is a scheduling difference, not different custody semantics. Independent
scripted tests establish ordering and failure handling. Independent startup
peers pass exports `116075541` and `feaf3cbc7`; broader export failures,
vendor adoption and native performance remain separate gates.

## Cumulative shell ACK scheduling, 2026-10-17

Rust's automatic mode now gathers consumed records until the bounded drive
would yield, or until the next transaction needs its covering ACK. Manual mode,
object holds and I/O budgets are unchanged; there is no delay timer. C already
coalesces consumed records in its explicit `sophia_ss_ack` call. Its caller keeps
choosing that boundary; no automatic ACK is introduced into a manual API.
Independent tests in both SDKs consume three records and send one cumulative
ACK. Existing snapshot-hold and custody-barrier controls pass. This is an
internal automatic-policy optimization in Rust, with the equivalent explicit
operation tested in C; it does not establish a native request-count reduction.

## Reusable shell transaction writer, 2026-10-17

Review follow-ups explicitly test that C delays discovery until Negotiated has
arrived even when Submitted was acknowledged earlier. Rust's scripted peer
withholds the covering ACK reply and observes the next record write outstanding
at the same time. C still waits for the confirmed ACK before the next record;
this scheduling difference preserves custody but may cost an extra service pass.
These tests establish ordering, not measured native performance.

The optional `transaction-reuse` node follows signed Sophia `ee22309ba`.
Both SDKs probe after negotiation and its covering ACK; only lookup ENOENT
selects legacy transactions. Successful writers survive submissions; covering
ACKs permit reuse, and definitive refusals close the writer before replacement.
C retains explicit caller-driven ACK scheduling and startup readiness; admission
waits for discovery and the writer barrier. Rust retains its automatic and manual
ACK modes. C consumers must rebuild against the changed client storage layout.
Independent scripted tests cover repeated reuse, refusal replacement and lookup
errors. Both independent startup peers pass the real export. Snapshot adoption and
native performance qualification remain pending; request reductions are not measured allocation savings.

The [2026-10-17 release audit](../release-qualification.md) records verified
C/Rust capability parity, exact tested revisions and remaining limits.

## Announced snapshot scheduling, 2026-10-17

Rust `set_automatic_snapshot_fetch(false)` lets a caller defer new snapshot
fetches. `pending_snapshot` exposes the current kind/generation/Qid;
`request_snapshot` admits that exact request without I/O. A stale identity
changes nothing. Dispatch performs the bounded fetch and verification before
delivering the ordinary typed snapshot. Re-enabling automatic mode resumes
waiting work; already started fetches and their bounded retries continue.
C already requires `sophia_ss_object` to start each fetch.

Scripted Rust controls prove no object walk before caller permission, wrong
identity rejection, duplicate request handling, automatic resumption and close.
C's descriptor tests independently assert no object walks before explicit
requests. Both peers pass Sophia's real metadata/content export scenario with
caller-requested descriptor fetching and explicit journal ACKs. The Rust shell
suite and strict Clippy pass. No new allocation or background task is added to
the scheduling decision; this is not a measured performance claim.

Rust now retains the latest pending identity in fixed storage for each feed.
`pending_snapshots` lets callers select any pending feed; `prefetch_snapshot`
also accepts an unannounced identity for a disclosed feed. One fetch runs at
a time. A verified identity releases only its exact matching publication;
an earlier unverified feed still holds cumulative ACKs. Scripted tests in both
SDKs cover prefetch before publication and a different-Qid refusal to release
the hold. Both independent peers pass the real metadata/content export while
fetching Tabs before the earlier Descriptors publication.

Prefetch before publication has scripted coverage only.
[Shell sizing](../guides/shell-sizing.md) maps allocation-free candidate queries and their tests.

## Retained journal delivery, 2026-10-17

Rust `set_automatic_event_delivery(false)` retains one validated application
event. `journal_event` borrows its sequence and typed `JournalRecord` without
cloning. Repeated dispatches expose the same head; `consume_journal_event`
schedules its consumption without I/O or a duplicate receive-queue copy.
Dispatch applies its effects before later events and advances ACK eligibility.
Startup and Submitted custody remain SDK-owned, as in C. Existing automatic
delivery remains the default; switching modes cannot retract prior delivery
or queued ACKs. A retained head must be consumed before automatic delivery
resumes. Local close leaves the head readable but refuses further consumption.

C's `sophia_ss_event/consume` already provides caller-consumed delivery.
Independent scripted controls keep the head and ACK limit stable across
dispatches. Rust additionally checks ordinary event ordering, close retention,
automatic resumption and prefetch-before-publication-consumption. Both real
metadata/content peers hold each publication across dispatches before consuming
it, then recover a wrong-generation fetch and fetch Tabs before Descriptors.

Snapshot results still use Rust's existing owned receive APIs; they are not
journal heads. In manual fetch mode the caller controls replacement and can
take ownership of a result before requesting another. Automatic snapshot
coalescing and the documented failed-decode eviction behavior are unchanged.

## Explicit snapshot fetch failures, 2026-10-17

Rust explicit requests now retain a `SnapshotFetchFailure` with the requested
identity and error. Inspect `snapshot_failure`, then `take_snapshot_failure`
before requesting another fetch. Failed objects never release journal holds.
Automatic fetches keep their existing terminal-error policy; callers needing
recovery disable automatic fetching and choose requests explicitly, as in C.
Transport failures and local allocation failures still terminate the connection.
Rust retries EAGAIN/ESTALE a bounded number of times before retaining failure;
C returns the fetch error to the caller for its retry decision.

Rust scripted controls cover wrong Qid, generation, epoch, trailing bytes,
object size overflow, EIO and exhausted EAGAIN/ESTALE retries, followed by a
successful explicit retry. C's independent descriptor controls cover wrong Qid,
generation, epoch and trailing bytes without clearing ACK holds. Both peers
pass the real metadata/content export after requesting a wrong Tabs generation,
observing failure and fetching the correct identity on the same connection.
Malformed-object recovery is scripted evidence, not a production-server fault
injection. A failed Rust decode can discard an older undelivered snapshot;
the retained journal API above does not turn snapshot results into journal heads.

## Journal ACK scheduling, 2026-10-17

Rust's `ShellConnection::set_automatic_journal_ack(false)` defers future ACKs;
`acknowledge_journal` queues one through the current safe limit without I/O.
Automatic ACKs remain the default. C already provides explicit `sophia_ss_ack`.
Neither call bypasses unverified snapshot holds or retracts an already queued
ACK. Delaying progress can stall submissions or trigger server revocation.

Rust `journal_progress` separates handled, safe-limit, queued and confirmed
watermarks, with pending ACK/object flags. Handled means retained by the SDK,
not processed by the application. C's `obligations.consumed` follows explicit
event consumption instead; this new Rust control does not claim that the two
delivery models are interchangeable. Input/action ACKs remain separate.

Rust's manual-ACK tests cover caller deferral, no I/O on queueing, held replies,
return to automatic mode, close and the unverified-object barrier. C's
`selected_feeds_and_holds` independently checks no ACK before caller request
and no confirmation before dispatch. Rust's full shell suite and strict Clippy
pass. Both independent `shell_startup_peer` executables pass Sophia's real
export in metadata/content modes: fetch a descriptor snapshot, defer its ACK,
explicitly queue it, then wait for confirmation. Admission is supplied; no
protected launch, presentation or performance claim follows from this check.
Manual object scheduling and retained-head delivery are covered above;
[allocation-free sizing](../guides/shell-sizing.md) has separate codec and allocation checks.

[Shell startup](../guides/shell-startup.md) maps caller-driven connection, timers,
bounded progress and handoff in both SDKs, with independent export evidence.

The [transport and namespace map](transport.md) covers generic wire
operations, directory/attribute access, discovery and their ownership rules.

The [launch operation map](launch.md) covers caller-driven negotiation,
timers, bounded I/O, relay reuse and the remaining ownership differences.

The [broker operation map](broker.md) records the current broker API,
paired coverage, ownership and release limits. Checkpoints below retain their
original source dates; an older missing-implementation statement is not a
current inventory.

## Broker retry readiness, 2026-10-17

Rust `Transaction::retry_ready` / `Session::retry_ready` match C
`sophia_bt_retry_ready` / `sophia_br_retry_ready`. These pure queries distinguish
received EAGAIN from locally queued but unissued work. They return false after
retry issuance or terminal failure. EAGAIN retains Queued custody, not Refused;
applications must schedule explicit retries from readiness, not Refused custody.
Paired socket tests check initial queuing, EAGAIN, immutable retry and close.

## Broker submit-handle reuse, 2026-10-17

Both integrated broker sessions keep the opened `submit` fid until connection
close. Negotiation opens it once; later responses reuse it. Each candidate
still gets a fresh transaction assembly, and its clunk still waits for the
Submitted receipt acknowledgement. Standalone transaction drivers retain their
original ownership and clunk both handles. No wire record, retry identity,
deadline or public session operation changes.

Independent C and Rust socket peers require one submit walk across negotiation
and two responses, one assembly clunk per candidate, and no clunk before its
receipt ack. Existing fragmented writes, immutable EAGAIN retry, malformed
receipts and connection-loss scenarios pass. This removes three serial file
operations per later response; it is not a measured latency or CPU improvement.
The C transaction storage layout changes; rebuild consumers and bindings with
matching headers. Sophia pin adoption and the release cost comparison remain
separate steps.

Both revised peers pass Sophia's `external_sdk_broker_lifecycle` and
`external_sdk_protected_broker_lifecycle` against source `2af4195ab` with
Bubblewrap 0.13.0. These export gates cover negotiation and single-/two-row
responses; the independent socket peers provide the two-response reuse check.

## Current publication candidate, 2026-10-16

Both native peers now pass `external_sdk_protected_broker_lifecycle` in Sophia's
`broker_sdk` harness. Each launches through ProcessSupervisor/Bubblewrap with
MetadataBroker evidence and exact kernel peer admission, then completes native
negotiation, single-row retirement and two-row disclosure exchanges, receipt
acknowledgement and cleanup. The original socketpair gate also passes. These are
generic peers; the production reducer and live Session migration remain open.
Bubblewrap is 0.13.0. The peer explicitly uses a supplied socket path when
`SOPHIA_BROKER_9P_SOCKET` is set, otherwise supplied stdin; a failed path never
falls back. Strict peer/harness Clippy and C compilation pass.

Current peer SHA-256: C
`5bafac353d5f1d64642412627a3b02f737d7edd0e04384164146ec19cc3e60c9`;
Rust `b10603e16a7a8885bc30b7167c538a8b5a8b1e2a0e45ba8d469b88307fb5dd58`.
The peer changes and Sophia harness remain uncommitted.

Portal recipient capture/frame integration, portal requester sessions and broker
sessions are ready for signed source publication. Both complete SDK test suites,
the Nim requester binding smoke test, Rust all-target strict Clippy, formatting
and contract hash checks pass. The shared-core broker fixtures qualify the
listed exchanges, not the unfinished live migration.
Full t333 closure and Sophia pin adoption remain separate gates. The checkpoints
below preserve earlier evidence and their original qualification limits.

## Broker discovery checkpoint

C and Rust broker peers now pass the shared-core export gate
`cargo test -p sophia-runtime --test broker_sdk -- --ignored`, with
`SOPHIA_BROKER_SDK_PEER` naming each independent executable. Both exercise native
startup, negotiation, single-row retirement and two-row disclosure responses,
acknowledgement and cleanup. The owner checks one atomic effect commit. The
socketpair fixture uses synthetic protection evidence; it does not prove protected
launch or foreign-process admission. Production selection remains legacy.

Tested executable SHA-256: C `524fe2f37617c536743dd2c05253a8f26f214d55460088b35b02a35eedd47cbb`;
Rust `9aff103202df64216cd94a1d1c6f84a6cf037bb3a9cf5319fde3df7143af4938`.
Sources remain uncommitted in the existing SDK worktrees and Sophia.


Broker response checkpoint (2026-10-16): both SDKs pass 12 independent
socket scenarios. New coverage preserves a pending label containing NUL, newline
and multibyte UTF-8 after journal consumption. Both SurfaceAdmitted and
SetDisclosure two-row responses reject a bad second row locally, then accept the
corrected pair with submission ID two. The peer receives one complete 448-byte
candidate, not separate row submissions. Strict Rust Clippy passes.

Next: t314's production broker export and runtime migration. Its acceptance
requires every existing broker path through files, no legacy production caller,
a compiled foreign-attach negative, and latency/CPU/copied-byte comparison before
legacy retirement. The owning plan is `jsschoen` section t314; existing Session
integration is `crates/sophia-session/src/live_session/metadata_broker.rs`.
The client fixtures do not prove those server properties. Changes remain
uncommitted, and the installed desktop and SDK pins remain unchanged.


Broker deadline, loss and retry checkpoint (2026-10-16): both SDKs now
pass nine independent socket schedules. New cases prove that an acknowledged
request still expires at its response deadline, loss after response submission
leaves custody Unknown, and explicit EAGAIN retry preserves every candidate and
control byte. The deadline test first drains the journal ack and prior cleanup,
so an unrelated handshake or ack timer cannot satisfy it. Strict Rust Clippy
passes. Next: retained-label and two-row integrated response coverage, then the
production broker migration and its protected-admission and measurement gates.
No production qualification is claimed; changes remain uncommitted.


Broker session failure checkpoint (2026-10-16): both independent socket
fixtures now pass six schedules: the full lifecycle, stale receipt epoch,
contradictory negotiated limits, refusal through terminal acknowledgement, short
ack reply and wrong receipt ID. Stale or uncorrelated receipts leave custody
unknown; errors after a valid receipt preserve Submitted. Both sessions stop
being ready on failure. C callers close the borrowed fd; Rust closes its owned
connection. Test peers accept EOF/reset and broken pipe during deliberate closure;
all protocol and custody assertions remain required. Strict Rust Clippy passes.

Next: response timeout and connection-loss schedules, immutable EAGAIN retry,
label retention and two-row integrated responses. Production export, protected
admission and comparative measurements remain open under t314. No production
qualification or publication is claimed; all changes remain uncommitted.


Paired broker session checkpoint (2026-10-16): C `sophia_br` now supplies
the integrated session counterpart to Rust `session::Session`. Both retain one
request in fixed storage independently of journal consumption, route all replies
through one connection driver, encode responses once, and wait for receipt ack
before transaction cleanup. C borrows the transport and requires fd closure on
terminal failure; Rust owns it. Neither reconnects or replays work.

Independent C and Rust socket fixtures pass negotiation, request retention,
a 448-byte response, acknowledgement and both transaction clunks. All 16 Rust
broker client tests and eight protocol tests pass. C's new session compiles under
strict warnings and passes its lifecycle test. These fixtures do not yet qualify
failure behavior or the production export. Next: matched refusal, loss, stale
epoch, deadline, malformed-event and two-row session schedules. Then t314 still
requires the production migration, protected admission and comparative measurements.
Changes remain uncommitted; SDK pins and the installed desktop are unchanged.


Rust broker session checkpoint (2026-10-16): `session::Session` now owns
the pipeline and routes startup, journal, ack and transaction replies. It copies
one pending request into fixed storage so journal consumption cannot invalidate
its label; response construction encodes borrowed rows once. Dispatch shares a
bounded I/O budget. A literal socket fixture passes negotiation, request delivery,
response submission, acknowledgement and both transaction clunks. Strict Clippy
passes. This is one happy-path fixture, not production qualification.

The C integrated session is still missing. Its independently tested startup,
journal, transaction and ordering components are ready to wire together next.
Do not claim broker session parity, publish this capability or adopt SDK pins
until C implements it and both pass equivalent fault schedules and production
export gates. Rust also still needs refusal, loss, stale epoch, response deadline,
malformed event and two-row integrated tests. t314's export, protected admission
and comparative measurements remain open.


Broker ordering checkpoint (2026-10-16): C `sophia_bp` and Rust
`phase::Ordering` now check handshake receipt ordering, negotiated limits,
one pending request, increasing request IDs and response receipt correlation.
Refusal keeps a fixed deadline from local observation; acknowledging only the
preceding receipt cannot extend it. The server owns publication-time enforcement.
Paired tests and strict Rust Clippy pass. This component assumes journal and
transaction validation; it does not own request data, socket I/O, response timers
or ack/cleanup pacing. Those remain work for the integrated session. Production
migration, protected admission and measurement gates remain open under t314.


Broker transaction drivers now stage Negotiate and complete 448-byte
ResponseSet records, submit explicitly and clunk both fids after receipt
acknowledgement. C `sophia_bt` and Rust `transaction::Transaction` use fixed
candidate storage and borrow operation bytes; they neither poll nor own the
transport. One session driver must match tags and close on terminal failure.
The original deadline includes cleanup. The assembly deadline starts when the
first write enters the transport and never extends with progress. EAGAIN waits
for explicit retry of the same control. Connection loss preserves known custody.

Thirteen Rust broker client tests and the independent C transaction suite pass,
including fragmented staging for both record sizes, retry, receipt/write ordering,
acknowledgement before release, assembly expiry, disconnect and failed or timed-out
cleanup. Strict Rust Clippy passes. These are component tests, not production
export evidence. Next: integrate startup, journal and transactions into the broker
session, then qualify against t314's production migration and admission gates.


Both SDKs now discover broker metadata on the caller-admitted root: Rust
`startup::Opening` and C `sophia_bo`. They retain the connection, read exact API
and 72-byte Limits records through EOF, and require successful clunks before
handoff. Fixed metadata storage and bounded dispatch avoid per-fragment role
allocations. The caller retains the admission authority channel; discovery does
not authenticate or negotiate. Rust owns and closes failed connections; C borrows
the wire and requires its caller to close the fd on failure.

Paired socket fixtures cover seven-byte fragments, one-byte I/O budgets,
incorrect version/epoch, directory replies, truncated/trailing records, failed
clunks, deadlines and clock regression. Rust's nine broker client tests, the C
startup suite and strict Rust Clippy pass. Transaction I/O, session integration,
t314's production export, protected admission and comparative measurements remain
open. No SDK pin or installed desktop changed.

Both SDKs now decode the designed metadata-broker API descriptor and Limits:
C `sophia_bf_decode_api/limits` and Rust `sophia-broker-protocol`.
These allocation-free decoders validate exact API/role identity, canonical
nonzero epochs, envelope identity, reserved fields and all advertised bounds.
C leaves outputs unchanged on failure. Independent literal, truncation,
overflow and boundary tests pass; strict Rust Clippy passes.

The KDL is copied from signed Sophia
`519f07fd1b6db3a665ae1e74368a3d2e234cbf9c`, SHA-256
`d0e224ee984a0ce3efe8aee209af1a9fff6bb2997362f1586a346e1fa7c78cb8`,
and is included in `spec/SHA256SUMS`. The markdown remains at the same source.
Both now also decode Negotiated, Refused, Submitted and all five BrokerRequest
kinds. C `sophia_bf_decode_event` and Rust `decode_event` borrow label text
from the input record, preserve absent/empty/control labels and accept zero
surface/candidate-generation values for the reducer's domain denials.
Envelope classes, fixed padding, strict booleans, UTF-8 and per-kind unused
fields are validated without allocation. Four Rust tests and independent C
discovery/event suites pass; C failure leaves its output unchanged.

Both now encode one atomic ResponseSet with fixed storage, validating all rows
before touching output. Request ID/kind are taken from the supplied pending
request; surface, candidate-generation, attention and permitted row/rejection
relationships are checked. Both two-row lowering shapes, absent/empty/control
labels, present-zero icons and grant target generations have independent tests.
A failed second row leaves the entire output unchanged. Six Rust tests and
three C broker suites pass; strict Clippy passes. Current owner state, retained
generation/grant and enqueue-capacity validation remain server responsibilities.

Both now encode Negotiate, submit and cumulative ack controls. Unsupported or
inverted revision ranges remain representable for server Refused. Encoders
reject zero identities, invalid declared lengths and short output buffers before
writing; bytes beyond the record stay untouched. Eight Rust tests and four
independent C broker suites pass, with strict Clippy clean.

Broker submission components now retain a fixed 448-byte candidate and 24-byte
submit control: Rust `sophia-broker-client::Submission` and C
`sophia_bs_submission`. Explicit same-ID retry, both receipt/write orders,
acknowledgement before release, short/failed writes, clock regression and
disconnect custody pass paired tests. Borrowed request/label inputs are encoded
at construction; no later caller lifetime or allocation is needed. Event values
now retain the validated epoch for receipt correlation. The C event struct is
unreleased and its layout changed; rebuild clients/bindings before adoption.

Four Rust custody tests plus eight protocol tests and the independent C custody
suite pass; strict Clippy passes. These components share no portal authority or
runtime dependency.

Both now retain fragmented/coalesced events in a fixed 512-byte journal:
Rust `Journal` and C `sophia_bj`. Event labels borrow the head until consume;
reads pause while it is held, and buffer compaction occurs only when needed.
Acknowledgements freeze their sequence/bytes until the write reply; later
consumption cannot alter them. Three Rust journal tests and the independent C
suite pass borrowed pointer lifetime, fragmentation, compaction, frozen acks,
gap/stale-epoch/malformed-text refusal, clock bounds and deadline expiry.
The local timer begins at observation, not server publication; the separate
Refused drain timer remains session work. No allocation or performance gain is
claimed beyond the fixed-storage implementation.

Startup, transaction I/O and full broker sessions remain absent.
t314 still requires protected admission, atomic
responses, broker migration and comparison measurements before retirement.

Matrix revision 48, 2026-10-16. Sophia t333 owns the complete parity gate.
This matrix maps shell event-loop and content-admission operations; it is not a complete role
inventory. Contract inputs are the pinned API-1 shell files and WM custody
rules in `spec/`, checked by `spec/SHA256SUMS`. C comparison source:
`sophia-desktop-sdk-c` `a90e235` (unreleased 0.10.0-dev; see below).

| Operation | Native C | Native Rust | Contract or remaining difference |
| --- | --- | --- | --- |
| Monitor the socket | `sophia_ss_poll_fd` | `ShellConnection: AsFd` | C retains caller ownership; Rust lends its owned descriptor. Never bypass SDK I/O. |
| Read/write interests | `sophia_ss_poll_events` | `ShellConnection::io_interest` | Read while live; write only for queued transport bytes. Recompute after progress. |
| Local work | Submit queues transport output; drain `sophia_ss_event`, consume and acknowledge obligations | `io_interest().immediate`; drive `poll_io` and drain typed receive methods | Do not sleep with undrained work. Rust also flags newly admitted work and exhausted drive rounds. |
| Nonblocking service | `sophia_ss_dispatch` | `ShellConnection::dispatch(now, byte_budget)` | Both bound the whole call to the supplied bytes and 32 syscall attempts per direction. Zero budget permits local processing without socket I/O. Rust's convenience `poll_io` retains its separate fixed limits. |
| Retry timer | `sophia_ss_timeout(now_ms)` | `wake_deadline()` with `dispatch(now, byte_budget)` | Both accept caller time and reject backward supplied times before changing state. Rust uses `Instant`; C uses monotonic milliseconds. |
| Retry identity | Same staged transaction, epoch and submission ID | Same staged transaction, epoch and submission ID | Neither retries in the refusal pass or replays across epochs. Both start at 4 ms and double to 256 ms; progress can permit an earlier retry. |
| Terminal connection | Poll interests become zero; inspect session state/error | `io_interest()` returns a terminal error | Stop monitoring; drain already received events and inspect custody. No automatic reconnect or replay. |
| Convenience wait | Caller composes poll, timer and dispatch | `wait_for_io` | Rust retains its existing convenience method. |

Rust checks: `external_loop_interest_tracks_queued_bytes_and_buffered_replies`,
`external_loop_drains_local_events_and_does_not_watch_idle_writability`,
`external_loop_stops_monitoring_a_closed_connection`, malformed-reply poison
controls, and the existing readiness/deadline tests. C counterparts:
`poll_reports_queued_output` in `shell_session_events_test.c` and
`eagain_waits_for_progress` in `shell_session_custody_test.c`. Both suites use
independent scripted peers. These checks do not establish production-export
qualification or physical desktop acceptance.

Dispatch controls add a Rust test that advances caller time through the full
4–256 ms schedule without sleeping, preserves staged transaction identity and
rejects backward time without progress. One-byte shell dispatches still reach
Submitted custody. Generic transport tests verify exact partial writes and
reads and that reusing a budget does not replenish it. C's matching partial
request control is `service_byte_budget_bounds_partial_requests`; its existing
`clock_rules` checks backward time and timestamp saturation.

Clock representations differ at their upper limit: C saturates deadlines at
`UINT64_MAX`; Rust rejects a supplied `Instant` that cannot represent the maximum
retry interval. Neither wraps time. With Rust's explicit driver, use `take_*`
receives; `poll_*` and `wait_for_io` drive the default clock and budget. Simulated
time must not be mixed with those convenience calls. These are documented API
differences, not evidence that every shell operation already has a counterpart.

## Content admission and reservations

| Operation | Native C | Native Rust | Contract or remaining difference |
| --- | --- | --- | --- |
| Atomic admission | `sophia_ss_submit` | `enqueue_content_batch` and existing single/group methods | All encoded units enter the bounded queue or none. Rust batches accept independent content records and whole candidates, each with its own transaction and ticket. Local admission is not server custody. |
| Reserve before choosing records | `sophia_ss_reserve` | `reserve_capacity(slots, bytes)` | One live token; dispatch and admissions using unreserved capacity can continue. Rust reserves from its bulk allowance, preserving control credits. |
| Commit delayed content | `sophia_ss_commit` | `commit_reserved_content_batch` and single/group methods | Both retain credits on invalid input/size and issue tickets only on successful admission. Rust still encodes/allocates at commit. |
| Prepare known records | Reserve then commit | `reserve_content_batch` and single/group methods | Rust's additional prepared handle exclusively borrows the connection; its commit needs no allocation, I/O or capacity check. |
| Cancel | `sophia_ss_cancel` | `cancel_reservation(&token)`; prepared handle `cancel`/Drop | Delayed-content tokens require explicit cancellation in both SDKs. Rust's prepared handle alone cancels on Drop. No admission or tickets. |
| Token identity | Session address, connection epoch and serial (0.10.0-dev) | Private shared identity checked against the connection | Wrong-connection and stale tokens cannot consume the live reservation. Do not move/reinitialize C session storage while a reservation is live. |
| Custody query | `sophia_ss_outcome` | `custody(Ticket)` | Local/admitted, in-flight, Submitted, refused errno, dropped-unsent and unknown map to the corresponding Rust values. Submitted is not semantic acceptance. |
| Old/unknown ticket | UNAVAILABLE for evicted, ARGUMENT for unissued | `custody_result` returns `Unavailable` or `Unissued` | Existing `custody` retains its `Option` API. Both keep the latest 256 tickets; unavailability is not an uncertain remote outcome. |

Rust scripted controls cover cancellation/drop without tickets or I/O, commit
to Queued and then Submitted, invalid groups, full queues, upload-slot reuse,
and a peer disappearing while the reservation is held. A compile-fail example
checks exclusive borrowing; an outbox test checks capacity acquisition before
commit and preservation of payload storage. C's `reservation` control covers
cancel, capacity isolation, invalid commits and closure while reserved.

Rust preparation uses the existing encoder and local checks. Runtime grant,
upload and semantic decisions still belong to the session. For lifecycle-aware
candidate registration, use the existing `enqueue_candidate_tracked`; a plain
content reservation does not update `ContentLifecycle`. Native lifecycle
helpers and batch coverage beyond content records remain open under t333.

`ContentBatchItem` describes one content record or whole candidate. A batch has
1–64 operations, subject to remaining byte/slot credits; each item produces one
ticket and its own server submission or upload write. Mixed batches use bulk
credits; only all-ACK batches use control capacity. Staged resource starts take
distinct free slots, and failure or cancellation commits none of their claims.
An atomic local admission is not a server-wide transaction: later refusal or
disconnect can settle each ticket differently.

Rust batch tests cover transaction/order preservation, invalid middle records,
count/byte/slot limits, delayed reservation preservation, control headroom,
resource-claim rollback and mixed custody after disconnect. C's
`admission_atomicity` already checks invalid middle records, byte/slot bounds,
queued versus in-flight custody and terminal classification; its full suite
passes at `a90e235`. This does not yet map every descriptor, catalog or native
input operation into a common batch API.

The delayed-content Rust token now survives connection service. Tests cover
reserved byte/slot isolation, control credits, unused-credit release, invalid
records, wrong-connection/stale tokens, cancellation and terminal release.
Allocation failure can still refuse a delayed-content commit while preserving
credits; use a prepared handle when the local side effect needs an infallible
commit. Rust takes nonzero bounded byte/slot counts. Both queues are configurable;
the accounting and optional Rust headroom are described below.

C regression `reservation_is_bound_to_its_session` failed on `cfa6561`: two
live sessions with the same reservation serial accepted one another's token.
The companion fix checks owner address and epoch as well as serial. This expands
the public reservation struct; 0.10.0-dev is unreleased and C consumers must
recompile before adoption. It changes no wire record or server authority.

Remaining inventory: every shell revision, operation, event, terminal outcome
and native lifecycle helper; generic transport, launch and
namespace ownership; WM/output clients missing in Rust; experimental lock client
missing in Rust; administration missing in both. Broker and portal coverage must
follow their accepted public contracts. No missing capability is supplied by an
IPC fallback. A codec alone does not establish client parity.

## Custody lookup and native lifecycle prerequisites

Rust `custody_result` distinguishes an evicted ticket from zero or a number
never issued by that connection. Retained `Custody::Unknown` remains a separate
outcome. Queries perform no I/O and work after disconnect. Tickets belong to
one connection; numeric tickets do not detect accidental use on another one.
Rust ledger and scripted disconnect checks match C's `old_and_unissued_tickets`
retention-boundary test and existing uncertain-custody controls.

## Native launcher transport

The Rust client now supports the pinned revision-7 launcher profile: exact
capability bits 5, 7, 8 and 11, with Limits. Other roles cannot use its native
record API or deliver native events. The public entry points map as follows:

| Operation | Native C | Native Rust |
| --- | --- | --- |
| Allocation, input ACK, activation | `sophia_ss_submit` with native records | `enqueue_native_launcher_tracked` |
| Whole native candidate | `sophia_ss_submit` with NativeCandidate | `enqueue_native_candidate_tracked` |
| Observe native/shared events and catalog | `sophia_ss_event`, consume; `sophia_ns_next` adds lifecycle policy | `take_native_launcher_observation`, transport only |
| Keyboard activation plus ACK | `sophia_ss_submit`; helper `sophia_ns_input_reserve/commit` | `reserve_native_input_response`, or `enqueue_native_input_response` |

Rust's prepared response validates matching event identities and distinct
transactions, then holds both records before a UI edit. Activation precedes
ACK. Commit admits both or neither locally, with independent custody tickets;
Drop cancels. It does not decide whether focus permits activation, infer an
input disposition, or enforce the input ACK deadline. The existing content
reservation handle is reused; it exclusively borrows the connection.

Use the native observation stream exclusively when ordering matters: native,
content and catalog receive methods otherwise remove items from the same inbox.
The catalog carries application entries without persistent identities. Existing
snapshot coalescing and bounded fetching still apply. Journal acknowledgements
confirm delivery, not application input acknowledgement or action completion.

Seven Rust scripted-peer checks cover exact negotiation, all native events,
catalog ordering, allocation/whole-candidate custody, cancellation, invalid
response identity, queue saturation, malformed input, foreign epochs and
separate custody after disconnect. C `f8ca212` passes its full suite, including
`sophia_shell_files_roles_test` and `native_session_test`'s `test_input` and
`test_activation`. C helper tests use a session stand-in; these paired checks
are not production-export or physical qualification.


## Native presentation and keyboard lifecycle

Rust now supplies `NativeLauncherLifecycle` for the presentation/input portion
of C's `sophia_ns`. `observe` applies ordered decoded observations; `input`
retains an input until its response commits. Opening IDs must rise, Prepared
never enables targets, focus must match the shown candidate and current revision,
and a later exact focus supersedes the previous lease without a fabricated
lease-order rule. Activation admission disarms the opening; close and disconnect
remove input authority. A late Presented for a closed opening cannot restore it.

`enqueue_native_candidate_with_lifecycle` admits the exact candidate and its
metadata together; failed admission registers nothing. `prepare_native_input`
checks eligibility and reserves the response before an edit. Drop cancels and
retains the input; commit records its tickets and consumes it without allocation
or I/O. `service` reconciles custody, counts refused ACKs once and disarms a final
connection. No automatic retry of application effects or reconnect occurs.

The input deadline is issuance microseconds divided by 1000 plus the timeout,
saturating at the clock representation limit, matching C. It is an early host
CLOCK_MONOTONIC scheduling deadline, not proof of timely server service.
`NativeLauncherObservation::Published` exposes catalog/output announcements
before fetching completes; old local scenes are disarmed at announcement, not
merely when the replacement object is installed. Exhaustive matches must add
this variant. Consume one ordered stream; feed a snapshot after accepting it
for scene construction. The reducer does not render or install UI state.

Nine Rust lifecycle controls and the existing transport checks pass, as do
workspace tests, strict Clippy and C's full suite at `62b62f6`. C counterparts
are `native_session_test`'s focus, input, activation, catalog-invalidation,
close and terminal controls. That C helper suite uses a session stand-in;
production-export acceptance is still pending.

## Native resources and pacing

Rust now tracks allocation and resource ownership and frame demands/permits:

| Operation | Native C | Native Rust |
| --- | --- | --- |
| Acquire/resize/release | `sophia_ns_allocate`, `sophia_ns_release` | `allocate_native`, `release_native_allocation` |
| Upload | `sophia_ns_upload_begin/end/cancel`, `sophia_ns_resource_cancel`, `sophia_ss_upload_chunk` | `begin_native_resource`, `upload_native_chunk`, `end_native_resource`, `cancel_native_resource` |
| Retire/release | `sophia_ns_retire`, resource events | `retire_native_resource`, `observe` |
| Demand/cancel | `sophia_ns_demand`, `sophia_ns_demand_cancel` | `demand_native_frame`, `cancel_native_demand` |
| Construct a scene | `sophia_ns_present` | `present_native_scene` |
| Reconcile time and custody | `sophia_ns_service` | `service_at` |

Both retain at most 16 resource identities and one upload. Rust copies each
caller chunk and returns a Stored custody ticket; C borrows its buffer until
upload progress finishes. Caller writes may split the declared layout chunks.
Rust validates layout against Limits and requires Stored before another write
or End. Failed payload is not replayed; cancel the resource. Both SDKs offer explicit-resource cancellation after a refused End. C's
`sophia_ns_resource_cancel` also delegates current-upload cancellation to the
existing transport wrapper. Neither helper releases the resource identity until
its terminal event. Independent tests cover refused End, cancellation and
identity retention; C also checks queue saturation and stale generations.

A rejected resize preserves the grant. Close removes local allocation use but
waits for server invalidation before replacing an orphaned grant. Resources
retain their own retirement/release lifetime. Submitted retirement is not release;
a refused retirement restores Accepted state. The Rust scene helper uses current
allocation/scale and accepted resources, fills context generations, checks byte
bounds and consumes a permit only on successful local admission. The lower-level
candidate API still registers metadata without resource/pacing policy.

Permit time is advisory demand enqueue plus TTL, with a caller margin. Local
expiry disarms use but keeps the demand outstanding until authoritative end;
neither SDK can prove timely arrival from that bound. Tests cover candidate
refusal before and after permit expiry. C's new regression failed on `c678319`
before repair: expiry first caused an indefinite wait for the same end. The fix
preserves that terminal observation and leaves newer demands untouched.

The Rust file wire also leaked upload slots after definitively refused Begins;
a six-refusal regression failed before repair. It now releases the pending
claim and drops queued payload for vanished bindings without blocking later
records. Full Rust tests, strict Clippy and C `make check` pass; 25 Rust native
checks include paired allocation, resource, pacing and refusal cases. Export
qualification, native capture and performance claims remain separate.

## Native pointer responses

C `sophia_ns_next`/`sophia_ns_action_ack` and Rust `observe`/`action`/
`prepare_native_action` retain invocation and dismissal until their exact ACK
is admitted. Cancellation owes no ACK. Both reject activation without current
presentation, focus, revision and catalog eligibility, and permit any displayed
row rather than only the keyboard selection. Both submit activation (cause 2)
before ACK, atomically for local admission, with independent remote outcomes.
Rust additionally exposes a prepared response: Drop preserves the action and
commit performs no I/O or allocation. C exposes immediate atomic submission;
it has no separate prepared pointer handle because no local text edit occurs.

Independent C and Rust tests cover the nonselected row. Existing C controls
cover busy admission, cancellation and one activation at a time. Rust controls
also check exact encoded ACK fields, stale presentation, unknown rows, revoked
focus, dismissal, cancellation, prepared cancellation, saturated pair admission
and both split-refusal orders. Full Rust workspace tests, strict Clippy, the
final 30-test native suite and C `make check` pass. Production exports remain
pending; these are SDK-level controls.

## Owning native facade and obligations

Rust `NativeLauncherSession` owns a fresh negotiated connection, retains the
current observation, assigns transaction IDs and exposes the native resource,
allocation, pacing and response operations. `next_event` applies a head once;
`done` cannot skip input or an Action owing an ACK. Response commit consumes it;
Drop leaves it available without consuming transaction IDs. C `sophia_ns` borrows
caller-owned `sophia_ss` storage and requires exclusive submission; its cancelled
input reservation may leave unused transaction IDs. Both models avoid reuse of
issued identities.

Rust integrates bounded dispatch, descriptor/interests, transport wake deadlines
and lifecycle service. C callers dispatch `sophia_ss` then service `sophia_ns`.
Rust `obligations` matches the C scheduling hints for input, action, allocation,
candidate and permit deadlines, missing snapshots/candidates, invalidation and
lost ACKs. Action receipt plus timeout is only a hint; repeated head reads must
not restart it. Neither SDK treats these hints as server authority. Rust's
Instant transport clock and host-monotonic millisecond lifecycle clock must each
advance monotonically. C uses host-monotonic milliseconds throughout.

Rust applies fetched catalog/facts generations as their observations are returned;
the caller installs their contents before presenting. C explicitly marks fetched
snapshot generations with `sophia_ns_catalog/facts`. Rust's facade takes ownership
on construction and drops the connection on construction failure; it requires
Limits still in the fresh connection's inbox. C initialization leaves borrowed
storage ownership with the caller.

Five Rust facade controls cover initialization, retained input, response Drop,
transaction exhaustion, clocks, disconnect and action hints. C independently
checks that rereading an Action does not restart its hint, alongside its existing
head and obligation controls. Full Rust workspace tests, strict Clippy, the final
35 native tests and C's full suite pass. Rust `presented` now exposes borrowed metadata/rows for the last Presented
candidate, matching C `sophia_ns_presented`; Prepared alone never supplies it,
and close/failure clears it. Neither accessor proves current focus eligibility.
Rust `apply_native_input` and owning-session `apply_input` match C
`sophia_ns_input_apply`: reserve before editable application code, invoke once,
then choose Consumed or Stale from its result. Uneditable input invokes no edit.
Rust pre-encodes both equal-size dispositions before the callback; selecting and
committing afterwards allocates nothing. C mutates its fixed record then commits.
A Rust callback panic fails the lifecycle closed and resumes unwinding, since
external edits cannot be replayed safely; C callbacks must return normally.

Independent tests cover a declined edit's Stale ACK. Rust additionally tests both
wire dispositions, full-queue suppression, uneditable input and caught panic;
C's existing tests cover reserve-before-edit and repeated heads. Full Rust tests,
strict Clippy and C tests pass; the native Rust suite now has 38 tests. The general batch API below closes delayed non-content admission; queue configuration is described below.
These gaps still block full t333 parity and production adoption.

## General role batches and delayed admission

Rust `ShellBatchItem` covers content records/whole candidates, native records
and whole native candidates, descriptor records, indicator activations, whole
catalog candidates and catalog activations. `enqueue_shell_batch`,
`reserve_shell_batch` and `commit_reserved_shell_batch` match C's immediate
`sophia_ss_submit` and delayed `sophia_ss_reserve`/`commit` across those records.
A one-item batch supplies delayed single-record admission. Prepared Drop cancels;
delayed validation/size failure preserves credits. Local admission is all-or-none,
with a ticket and independent remote outcome per item. Input is copied.

Mixed batches use bulk credits; all-control batches use control headroom.
Native and catalog negotiation checks still apply. Catalog candidates retain
their whole-record validation and chunk limit. These lower-level operations do
not register lifecycle state or prove eligibility/response correlation; use the
role helpers for those checks. A batch does not turn server effects into one
atomic transaction. C has the same caller responsibility for raw submissions.

New Rust controls cover delayed native pairs, prepared cancellation, retained
credits after invalid direction/size, descriptor pairs, catalog role rejection,
and whole catalog/activation records. C independently submits a delayed
descriptor pair through its real session peer. Full Rust workspace tests,
strict Clippy and C's full suite pass. Existing content batch controls still
cover staged upload rollback. Production-export qualification is pending.

## Configurable queue limits

C configures `queue_slots` (1–64) and `queue_bytes` (8 KiB–512 KiB) at session
initialization. Rust `QueueLimits` configures 1–64 total records and 1 byte–2 MiB,
with separate optional control-record and control-byte headroom. Every C queue
size is representable. Rust defaults remain 64 records/2 MiB with 32 records/
8 KiB reserved from bulk use. Zero headroom selects C's shared-pool policy.
Neither configuration changes server Limits or per-record codec bounds.

Rust `set_queue_limits` requires a live queue with no admitted units or delayed
credits; prepared handles prevent mutation through their exclusive borrow.
Invalid configuration and busy resizing preserve the old limits. Settings are
logical admission bounds and do not shrink retained allocator capacity. Configure
before transferring the connection into an owning native session.

Accounting differs with storage ownership: C copies a queued record into separate
transaction storage at handoff and frees its queue credits then; at most one
additional record is in flight. Rust transfers ownership without copying and
keeps that record charged until settlement. Thus a two-slot C queue can retain
two queued records plus one in flight, whereas Rust's two-record limit includes
that flight. This implementation difference is explicit; identical settings do
not promise identical admission timing or memory use.

Independent descriptor tests exercise two-record shared pools and document that
boundary. Rust controls cover byte/record headroom, delayed credits, invalid
limits and attempted resize while the wire owns bytes. Full Rust workspace
tests, strict Clippy and C `make check` pass. Production export checks remain
pending under t333.

## Shell session operation audit

| C operation | Rust counterpart | Ownership or control difference |
| --- | --- | --- |
| `sophia_ss_open_fd[_staging]`, `open_attached[_staging]` | `Connecting::direct/attached`; blocking `connect_files/from_attached` | C borrows fd/storage; Rust owns the pipeline. Both support caller-driven startup; see [startup controls](../guides/shell-startup.md). |
| `state`, `limits`, `refusal` | construction result/`welcome`, Limits observation, typed errors | Rust returns admission refusal during connection rather than retaining a half-initialized session for querying. |
| `poll_events`, `dispatch` | `AsFd`, `io_interest`, `dispatch` | Whole-call budgets and monotonic-time rules above. |
| `record_bytes`, `submit` | `shell_file_*_bytes`, `enqueue_shell_batch` | Both size application candidates without allocating or reserving capacity; Rust validates a supplied header. See [sizing](../guides/shell-sizing.md). |
| `reserve`, `commit`, `cancel` | capacity tokens and `commit_reserved_shell_batch` | Same all-or-none admission; Rust prepared handles additionally borrow exclusively and cancel on Drop. |
| `outcome` | `custody_result` | Retained unknown versus evicted/unissued distinctions above. |
| `event`, `consume` | `journal_event/consume_journal_event`, `set_automatic_event_delivery`; typed `take_*`; native `next_event/done` | Rust can retain a borrowed typed journal head until explicit consumption, or automatically deliver owned observations. Retained heads remain readable after local close. |
| `object`, `object_result` | `pending_snapshots/request_snapshot`, `prefetch_snapshot`, `snapshot_failure/take_snapshot_failure`, typed observations | Rust defaults to automatic fetch/retry; explicit fetches retain failures and allow retry. Both validate identity before releasing journal holds. See recovery and delivery limits above. |
| `request_status`, `take_status` | `ShellConnection::request_status`, `take_status` | Optional `status` line on the admitted connection (Sophia t257, `spec/sophia-shell-files.md`). One read at a time; the event and acknowledgement cursors do not move. A request is refused (C `BUSY`, Rust `QueueSaturated`) while a status read is in flight, a result is untaken, or an image discovery pass is in flight; discovery waits for a status read in flight and never for an untaken result. Every read stays within the open's iounit. Both validate during dispatch the exact negotiated epoch and capability mask (`selected=none` is refused) and the journal bounds. Only ENOENT on walk means unsupported; any other refusal or line ends the session, taken or not. No deadline, as for an object fetch: the caller bounds its wait and tears the session down. C reuses the image-discovery file reader; Rust keeps a separate slot with the same observable rules. |
| `ack_limit`, `ack`, generic `obligations` | `journal_progress`, `acknowledge_journal`, `set_automatic_journal_ack`, readiness and retry wake deadline | Rust defaults to automatic ACKs and counts SDK-retained events; C counts caller-consumed events. Both preserve snapshot barriers. Delivery ACK is separate from application input/action ACK. |
| `upload_begin/chunk/ready/pending/end/cancel` | resource records and Stored tickets; native upload helpers | C borrows chunks; Rust copies them and exposes custody. In-flight/queue accounting above. |
| `close` | `ShellConnection::close`, `NativeLauncherSession::close` | Local terminal classification without I/O. C leaves borrowed fd open; Rust keeps its owned fd until Drop. |

Local close preserves observed Submitted, classifies an issued uncertain submit
as Unknown and unsent tails as DroppedUnsent, releases delayed credits, blocks
new work and removes retry deadlines. Rust close is idempotent and retains
already-decoded observations. The native facade also disarms retained input and
lifecycle authority. Three Rust controls and C's existing staged/issued/retained
custody controls pass, alongside full workspace tests, strict Clippy and the full
C suite (43 Rust native tests).

Both SDKs now expose manual object scheduling, retained journal delivery and
allocation-free candidate sizing. Rust keeps automatic delivery as its default;
the controls and ownership differ as documented above. Codec coverage alone
does not prove full parity. The complete role audit and release/export gates
remain under t333.

## WM protocol foundation; session client pending

Rust `sophia-wm-protocol` extracts Sophia's neutral WM file codecs and passive
policy values at `1d071c144199548b55d8c42a961aa3e13b60ef74`. Its API/schema/docs
and golden corpus match the C SDK contract pins byte for byte. It imports no
Engine, X11, IPC or authority owner. Source paths and hashes are in the crate's
`EXTRACTION.md`; shared OutputId/TransactionId remain SDK identifiers.

The crate provides file envelope/section/submit/ACK validation; Limits and
capability negotiation; all profile handoff commands/completions; complete
snapshot/configuration/projection records and extension rows; every Cycle
cause; dirty/session-operation records; outcome and presentation receipts.
The 71 extracted controls cover literal envelopes, golden rows, capability gates,
truncation/reserved bytes, complete arrays and neutral semantic validation.
Full Rust workspace tests, strict Clippy and C's independent suite pass.

This is the codec foundation, not the missing WM session. Rust still needs C
`sophia_ws` equivalents for direct and already-authenticated attached startup,
caller-clock bounded dispatch/readiness, exact negotiation, retained event head,
submission/ACK custody barriers, immutable same-ID retries, fixed deadlines,
64-ticket retention, optional domain transaction allocation, Cycle-bound
snapshot identity/EOF checks, release and explicit close. No profile activation,
scene commit or application authority follows from codec-valid records. Paired
session and production-export tests are required before WM parity is complete.

Rust's developing `sophia-wm-client` now maps C's candidate record union to
`Candidate`: profile Prepared/Active/RolledBack, Configuration, Dirty,
Projection and SessionOperation. `encode` validates the selected capabilities
and supplied identities, then owns immutable bytes. Profile transaction IDs
remain server echoes; only configuration, projection and session operations
contribute a domain transaction. Five tests cover every variant, a literal
Dirty record, caller mutation, missing capabilities and invalid identities.
These are preparation APIs only: no admission, retry or custody is claimed.
The C implementation is unchanged; the session checklist above remains open.

The provisional Rust startup driver now opens API/Limits/events/submit/ACK on
a versioned pipeline, either attaching for supplied-admission fixtures or
continuing the authenticated root. It validates bounded objects through EOF,
refuses impossible offers and undersized control iounits, retains one deadline,
and shares a byte/syscall budget across at most 32 dispatch rounds. Five scripted
peer tests cover fragmentation, no reset/reattach, malformed files, clock rules,
expiry without sending and capability refusal. Strict Clippy passes. C's
`wm_session/bootstrap.c` remains the counterpart; no C implementation changed.
Rust startup is not negotiation: it issues no candidate and claims no custody.
Direct nonblocking version negotiation, final handoff-capacity checks, the
session driver and production-export tests remain required before release.

Rust's provisional journal now assembles all WM event kinds, validates
capability selection and scans transport controls behind a retained application
head. Consumption never acknowledges beyond that head. Malformed records stop
the scan; valid earlier controls remain established. Record/byte bounds, epoch
and sequence checks, and a fixed fragment deadline match C's
`wm_session/events.c`. Eleven independent literal-record tests cover retained
heads, custody ordering, malformed barriers, every fragment split, deadlines,
64-record retention and capability dependencies. The 21 WM client tests and
strict Clippy pass. The transport-control callback still needs the submission
driver's ticket validation; this is not an integrated custody or session gate.

Rust's provisional submission state machine now owns one immutable candidate,
keeps 64 custody results, allocates independent domain IDs and waits for the
Submitted ACK before the next transaction walk. It retains candidate bytes and
submission ID across EAGAIN, with a later-pass requirement and 4–256 ms backoff
or journal progress. Submitted wins either reply ordering; EALREADY requires
that observation. Disconnect preserves Submitted/refusal and distinguishes
unissued work from uncertain submission. Nine tests cover these rules, partial
writes, deadline bounds, history eviction and the journal-control connection.
All 30 WM client tests and strict Clippy pass. C's counterpart remains
`wm_session/submission.c`. The Rust operation driver must still connect this
state machine to actual pipeline tags, ordered reply draining and terminal
handling; scripted session/export qualification is not yet established.

Rust `Session` now joins startup, journal and submission on the actual 9P
pipeline. It owns request tags, processes journal replies before submission
replies, preserves final custody on EOF, services ACKs and exposes readiness,
deadlines, retained events, domain allocation and close. One dispatch shares
its budget across bounded rounds. Unix-socket peers exercise startup through
negotiation and application submission, both reply orders, EAGAIN, ACK barriers
and EOF after Submitted. All 32 WM client tests and strict Clippy pass.
This closes the driver connection gap above, not WM parity: snapshot fetching,
direct nonblocking version startup, handoff-capacity validation and complete
paired production-export qualification remain. C's existing driver is unchanged.

Rust now exposes `request_snapshot`, `snapshot_result` and `release_snapshot`
against C's `sophia_ws_snapshot` family. A request freezes the retained Cycle's
epoch, transaction and scene generation. The driver bounds bytes to 1 MiB,
checks the declared length and EOF, and waits for clunk before exposing decoded
rows. It allows one fetch/result, retries only pre-open EAGAIN with bounded
backoff and never extends the original deadline. Socket-peer scenarios cover
fragmented reads, Cycle consumption, pre-open retry, identity/length/EOF
mismatches, read/clunk refusal and expiry. All 35 WM client tests and strict
Clippy pass. Direct nonblocking version startup, handoff capacity checks and
paired export qualification remain; no production pin or C implementation changed.

Rust now supplies nonblocking `VersionHandshake` and WM `Connecting::direct` /
`attached`. Constructors perform no socket I/O; version, fixed-file startup
and role negotiation retain one caller deadline. Handoff verifies quiescence,
the exact sole root, eight request slots, sixteen fids, msize at most 64 KiB,
and input capacity of two negotiated messages plus 64 bytes for parallel reads
and scalar replies. C already exposes nonblocking version/session startup and
checks its caller-storage capacity; its storage model needs no matching layout.
Six generic handshake tests cover fragmented replies, errors, expiry and
unconsumed following bytes. WM socket tests now use the nonblocking entrypoint;
four added controls cover capacity, root ownership, deadline continuity and
invalid offers. The workspace suite, added tests and strict Clippy pass.
These close the startup gaps above. Complete WM operation/error coverage and
paired production-export qualification still gate release and pin adoption.

The [WM operation matrix](wm.md) now maps every C session entrypoint,
ownership differences and remaining qualification. Rust adds the passive
obligations view and fixes Connecting's missing negotiation retry wake.
The socket regression advances to the advertised EAGAIN wake, not the much
later bootstrap deadline; terminal flags and snapshot readiness are checked.
Subsequent changes add startup introspection, paired fault checks, supplied
production exchange and protected admission/revocation; [WM parity](wm.md) records
their exact scope. Release and pin adoption remain open.

## Output protocol foundation

Rust now provides `sophia-output-protocol`: API-1 envelope, controls, Limits,
topology and proposal codecs with passive output values. It is extracted from
signed Sophia `ad2fa4962ba1e7626b601e1a5b6b0ab95324bfc3`; the extraction
manifest records 21 original source hashes and the adaptations. Its schema
and normative file contract match the C SDK byte for byte. All 30 extracted
tests, the Rust workspace suite and targeted strict Clippy pass.

This matches the C `sophia_output_files.h` codec surface, not the session
in `sophia_output_session.h`. Rust still needs startup, observe-required
negotiation/refusal, proposal custody/retry, automatically fetched topology
with exact publication/Qid identity, ordered events/ACK barriers, external-loop
service and terminal/recovery behavior. Output qualification remains open.
Candidate syntax must preserve semantically invalid values for the server's
topology owner to refuse; client parsing cannot assume authority.

The [output operation map](output.md) now tracks provisional Rust
fixed-file startup and the remaining session operations. Startup shares one
deadline, validates API/Limits through EOF, opens the role files and preserves
an authenticated root without reattaching. Seven socket tests and strict
Clippy pass. The provisional immutable submission lane now has nine tests for
custody, retry, deadlines and output-specific domain/refusal rules. C independently
checks out-of-order domains and EALREADY refusal through both constructors.
The provisional journal now validates negotiation/refusal and ordered events,
with seven literal-wire tests. C independently checks all six outcome kinds
and held-head ACK ordering. The provisional topology fetcher now checks publication identity through EOF
and clunk in five matched-reply tests. A developing session now joins the components, with three independent socket
tests for topology, final refusal ACK and unsent expiry. Complete proposal,
terminal and production tests remain. See output map revision 5 for limits.

Output map 6 adds the nonblocking connecting facade and integrated direct/attached
proposal retries, immutable bytes, out-of-order domains and ACK/clunk barriers.
The 35 Rust output tests and C suite pass; terminal and production gates remain.

Output map 7 adds paired terminal socket checks and the shared
[ownership/recovery guide](../guides/output-client.md). These are supplied-admission
checks, not protected grant revocation or production-export qualification.

Output map 8 records both independent SDK peers passing the same production
output worker exchange. Admission and topology-validation outcome are supplied;
protected launch, Engine application and release qualification remain separate.

Output map 9 records independent C/Rust protected launch, admitted-root handoff
and idle revocation, retaining negotiation custody. In-flight proposal revocation
and release-wide qualification are not established by this result.

[Experimental lock parity](lock.md) map 6 records the integrated Rust
Session and nonblocking Connecting facade, including explicit retry, retained
journal/object state, custody, 1–8 upload writes and draining cancellation.
Thirty-seven Rust tests and C's independent lock suite pass. Scripted socket
peers prove control progress and immediate cancellation readiness with held
upload replies. Production/protected-launch and release gates remain open;
the pinned lock contract is still draft.

Lock map 7 adds paired candidate C/Rust production upload/presentation and
protected idle-revocation gates. The new C obligations query matches Rust's
passive progress inspection without exposing private state. SDK reauthentication,
in-flight upload revocation and the release-wide negative-case audit remain open.
Lock map 8 adds paired protected revocation of an unfinished upload with a
settled prefix and queued tail. [Administration](admin.md) now pins the
accepted file contract and names the missing operations in both SDKs. Broker
files remain design-only under Sophia t314; portal requester and recipient
interfaces need separate typed coverage and must not share authority.

Admin map 2 adds equivalent allocation-free info decoding in C and Rust.
It validates service identity and advertised timeout fields only; neither
SDK yet has an administrative session client.

Admin map 3 adds borrowed invocation/status decoding and bounded invocation
encoding, including all ten outcomes and unchanged output on failure.
Catalog and administrative session support remain missing in both SDKs.

Admin map 4 adds bounded, allocation-free complete catalog decoding and
binary-search membership lookup in both SDKs. Administrative session support
and its production gates remain missing.

Admin map 5 adds matched-reply snapshot state machines in both SDKs, with
reusable storage and EOF/clunk barriers. The full administrative connection
driver and its production qualification remain missing.

Admin map 6 adds paired pipeline startup, bounded dispatch and same-connection
handoff through info/ctl. Command sessions and production qualification remain.

Admin map 7 adds paired immutable invocation custody and caller-driven status
scheduling, retaining uncertain and confirmed outcomes distinctly. Full session
integration and production gates remain.

Admin map 8 adds integrated same-connection sessions, retained catalogs,
monotonic command IDs, pending-only status snapshots and terminal custody.
Paired scripted socket exchanges pass; production qualification remains.

Admin map 9 adds nonblocking caller-connected socket facades and shared
ownership/recovery guidance. Startup deadlines and I/O budgets span phase
transitions. Production and release qualification remain open.

Admin map 10 adds paired production-export completion, stale-catalog refresh
and admission revocation after owner claim. Service loss and release-wide
qualification remain open.

Admin map 11 adds paired production service teardown before and after owner
claim, preserving client uncertainty and the server's queued/dispatched boundary.

Admin map 12 adds explicit fresh-service recovery with a different command,
preserved old uncertainty and isolation from an old ticket's late completion.

Admin map 13 adds paired abrupt service-process death before/after claim,
with retained uncertainty and no automatic retry.

## B3 upload window (working candidate)

Zero and oversized pixel Rwrite counts fail the connection in both SDKs without
resending. Rust retains Unknown custody for an issued unit whose invalid reply
establishes no accepted prefix; an oversized count cannot establish Stored on
terminal cleanup. Independent regression tests cover both invalid counts. C's
borrowed-buffer API exposes terminal failure rather than per-chunk custody.

Window regressions also cover terminal-event draining, head ESTALE, and partial
transport frames during refill. Rust tests cancellation with four issued and four
unissued chunks: confirmed writes remain Stored and unissued chunks become
DroppedUnsent after the peer's terminal status, not because enqueuing Cancel
preempts the outbox. An explicit Rust ResourceCancel follows already-queued
chunks of its resource. C refuses a caller cancellation while its borrowed upload buffer
is outstanding; a terminal resource event still fences and drains that window
before clunking and releasing the buffer. Neither shell SDK flushes upload tags.
Rust's slow-reader test forces kernel socket backpressure; C's one-byte dispatch
budget forces partial SDK output across calls. Both verify ordered window refill.

The shell client queues up to four writes from one borrowed, multi-chunk buffer,
splitting at canonical boundaries, msize and iounit. Replies match by handle and
settle in issue order. Short writes drain the invalidated tail and resume at the
confirmed cursor; EAGAIN drains first, then waits for retry. ESTALE stops recovery.
End and clunk cannot pass outstanding writes. The separate lock client is unchanged.
Both SDKs close the writer after draining a permanent head refusal, cancelling
the resource before End. Rust previously retained the binding after refusing one
unit; its B3 path now matches C's resource cancellation.

Direct low-level users must call `sophia_sf_client_upload_retry` after progress or
a bounded backoff when an upload waits. The client reads no clock. `sophia_ss`
provides an independent 4–256 ms upload backoff and reports the earlier upload or
submit deadline. Existing high-level dispatch/timeout loops need no new call.

Five control request slots are reserved. The default session now provisions
nine slots; caller-supplied eight-slot low-level clients use three upload credits.
Both client and session structs grew: rebuild consumers and foreign-language
bindings, recalculate storage with the matching library, and force Nim C rebuilds.

The paired Rust candidate gathers up to four adjacent same-resource outbox units,
retaining a ticket per unit. C borrows one buffer per call, so one canonical chunk
per call usually gives depth one. Rust confirms fragmented prefixes sequentially;
C can window fragments within a buffer. Both honor iounit and canonical boundaries.
Rust retries uploads on time; C retries after event/ACK progress or time. C retains
its unconsumed-event refill gate. These scheduling differences do not change custody.

Independent window/recovery tests pass locally; exact signed B3 revisions, export
adoption and performance qualification remain pending. Diagnostic counts belong
to scripted peers and instrumented captures, not a new production metrics API.

## SFT passive codec parity, 2026-11-04

The independently implemented C and Rust codecs use the signed Sophia r13
contract and its 16 exact wire vectors. Neither language delegates to the other.

| Operation | Rust | C |
| --- | --- | --- |
| Values | `ShellFrameRecord`, `ShellFrameCommit`, `ShellFrameStreamKey` | `sophia_sft_record`, `sophia_sft_commit`, `sophia_sft_key` |
| Size | `shell_frame_record_bytes` | `sophia_sft_record_bytes` |
| Encode | `encode_shell_frame_record` | `sophia_sft_encode` |
| Decode | `decode_shell_frame_record` | `sophia_sft_decode` |
| Submission receipt | `*_shell_file_submitted_at_revision` | `sophia_sf_*_revision` |

All entry points require explicit revision 13. SFT itself requires negotiated
content authority, owned-ring bit 15 and bit 18, checked by the connection rather
than inferred from bytes. The old/default codecs still refuse the new kinds.
An r13 Submitted receipt preserves the actual Open/Close/Commit kind. Existing
client negotiation and producer APIs do not enable SFT.

Both codecs check the complete record/granted byte ceiling before reading scene
rows, the exact one-surface/count/optional-payload layout, zero reserved fields,
grant/output/allocation/facts coherence, two-slot source shape, the 4 MiB absolute
image bound, predecessor exclusion, refusal kinds and Prepared/terminal credit
rules. Registered capacity, fresh authority, allocation limits, admission and
exactly-once completion remain host duties.

Rust decoding owns its scene vectors; encoding writes into one allocated buffer
without copying rows or building a temporary candidate. C uses fixed-size,
caller-owned values/buffers, allocates nothing, and does not borrow decoded input.
C input/output buffers must not overlap. Invalid input leaves C output unchanged;
an invalid value or short encode buffer leaves destination and written unchanged.

Evidence: `~/.local/state/sophia-frame-sdk-codecs-01`. Shared goldens and targeted
refusals cover all seven record kinds and all image/retirement flag combinations;
12,056 deterministic mutations agree, and accepted cases round-trip canonically.
Tests also cover maximum row counts and explicit-r13 submission receipts. The C
parser path passes ASan/UBSan using system Clang. Full SDK checks and exact source
identities are recorded in the evidence receipt and the separate push receipt.

This is passive wire-codec parity only. It is not owning-session/producer parity,
production-export admission, fragmented-write/backpressure qualification, model
trace validation, or native performance/security acceptance. Those gates remain
open before host exposure or default enablement. No SDK vendor pin changes here.

## SFT typed client transport, 2026-11-04

Both owning connections can explicitly negotiate r13 with content authority,
owned-ring bit 15 and SFT bit 18. Neither default negotiation changes. Both
refuse missing authority or Limits, unsolicited SFT, and the incompatible
sealed-image, DMA-BUF, draw-list and W2 bits. Bar, dock, launcher and descriptor
startup use their existing role policy as well as this SFT gate.

Rust exposes `ShellConnection::reserve_frame`, `enqueue_frame` and `take_frame`;
manual delivery exposes `JournalRecord::Frame`. C uses the existing
`sophia_ss_reserve`/`commit`/`submit` and `sophia_ss_event`/`consume` with
`sophia_sf_record.value.frame`. The explicit `_revision` C codecs also accept
these values at r13; the default codecs still refuse them. Passive C types now
live in `sophia_shell_frame_types.h`, shared by the codecs and file client.
Rebuild C consumers and bindings against matching headers and libraries: the
public record union has grown. Rust exhaustive matches on journal records must
handle the new variant.

Open, Close and Commit each occupy one whole transaction in the existing
bounded queue. A Commit's embedded image is not separately submitted as a
legacy image offer. Requests must fit both the absolute 8192-byte ceiling and
the granted candidate-byte limit. Caller input remains owned by the caller on
refusal; a cancelled reservation sends nothing. Queue admission and Submitted
custody do not grant frame credit. EAGAIN retries the same submit identity and
staged bytes without rewriting the transaction. Disconnect keeps the existing
unknown-custody rule; never replay an uncertain request into another connection.

Frame events use the shared journal sequence and ACK boundary. Manual delivery
keeps an event until consumed; automatic delivery queues a typed event once.
Malformed or wrong-epoch events fail closed before any later buffered event.
The low-level typed API does not correlate a terminal with an owning stream:
the caller must match the full stream key and candidate generation before
using a returned credit, whose owner-clock deadline is opaque to the client.

Evidence: `~/.local/state/sophia-frame-client-transport-01`. Independent scripted
9P tests cover exact negotiation, all four Commit layouts, whole custody,
reservation cancellation, retry without restaging, granted-byte refusals,
manual ACK retention, queue-full refusal and malformed-event quarantine.
Existing queue/custody suites also run on both implementations.

This is a typed transport checkpoint, not a complete owning SFT producer.
Stream-credit/key tracking and the embedded-image adapter ownership join are
still pending; the image adapter remains restricted to its existing revisions.
There is no production export enablement, SDK pin update, native run, trace
validation or performance claim in this checkpoint.

## SFT owning stream credit, 2026-11-04

Rust `FrameStream` and C `sophia_ss_frame_stream` now own one frame credit and
completion correlation for a stream binding. Open/Commit/Close use the existing
connection and queue; their owners change only after queue admission succeeds.
No new socket, thread, timer, allocation or independently renewed credit is added
by this state machine. The caller supplies grant-wide monotonically increasing
stream/candidate identities; separate owners do not allocate identities globally.

Open starts without credit. Only the matching Opened grants it. Commit reserves
it after queue acceptance; neither Submitted nor Prepared returns it. A matching
terminal returns at most one provisional credit when its owner-clock deadline is
nonzero and the stream is still Open. The deadline is never compared with client
time. A typed Commit refusal releases the local reservation, since the host did
not spend credit, but the local candidate generation stays spent. A refused Open
does not spend its proposed stream id. Shape/binding/queue refusals leave the
owner unchanged; malformed, duplicate or mismatched observations enter Unknown
and preserve outstanding work without admitting more.

Close stops admissions immediately after its queue acceptance. Closed may arrive
before or after an accepted frame's terminal; both must drain before reopening.
An automatic Closed uses the opening transaction and can race a queued explicit
Close. The outstanding close reply must drain too, normally via FrameRefused.
A refused Close is retryable but never reopens admissions. Close uses a transaction
distinct from Open, so automatic expiry stays distinguishable. Reopening retains
local identity high-waters and stays within the same grant. Disconnect/revocation
enters Unknown permanently; never recreate or reset an owner to evade custody.

Route SFT events in journal order exactly once; this API does not consume or ACK
them, update native presentation targets, render, or retire resources. C fields
are SDK-owned and initialized once to zero; do not copy a live owner. Rust is
owned and non-Clone. These are frame-control obligations only: source-slot and
resource owners remain independent, and `frame_work_drained`/`frame_drained` do
not establish source release or resource reclamation. Embedded-image reservation,
stream/source atomic queue admission, real producer integration and model trace
validation remain the next gates. The transport's low-level APIs remain available
for conformance; they do not inherit this owner automatically.

Evidence: `~/.local/state/sophia-frame-client-stream-01`. Paired scripted 9P tests
cover single credit, queue rollback, Prepared, duplicate and wrong-tuple terminals,
refusals, both close/terminal orders, automatic-close/explicit-close races,
reopening and authority loss. No host pin update, default enablement, native
launch or performance claim. This extends the typed transport checkpoint; it
does not declare the complete SFT owning producer ready.

## SFT copied-source admission join, 2026-11-04

Explicit r13 clients can now attach the existing owned-ring image adapter with
exactly two slots. Negotiation remains opt-in: content, owned-ring and SFT must
be requested and granted; sealed, DMA, draw and retire-on-present capabilities
remain excluded. Discovery, D4 registration and the descriptor handoff retain
the r10 image-channel mapping. Separate legacy Offer submission is refused on
this connection; the whole FrameCommit contains its single copied-source offer.

Rust `FrameStream::submit_ring` takes a Commit without an image and fills a free
mapped slot directly through a closure. It validates the binding and exact
embedded offer, reserves the existing queue, then publishes the generation word,
queues the frame and reserves credit without intervening I/O or fallible work.
A refused queue or unwinding fill spends no offer, slot generation, candidate or
credit; the supplied record is restored before the fill runs. The lower-level
`RingSlotFill::offer` preview and allocation-free `commit_offer` support this
join; a preview must never be sent before publication succeeds.

C `sophia_ss_frame_submit_ring` joins the same ownership using a caller-filled
free slot from `sophia_ss_image_ring_pixels`. It restores the supplied record,
queues validated bytes without pumping, publishes the slot and reserves credit,
then runs the existing nonblocking pump. All validation/capacity failures precede
publication. The public image state grew; rebuild C clients with matching headers. Rust
source failures use the added `ShellClientError::Image(ImageAdapterError)` variant;
exhaustive error matches must handle it.
Both APIs return the ordinary custody ticket and an offer id. Caller storage
must not be modified while owned, including after local timeout.

Submitted proves transport custody only. Prepared or a terminal proves frame
admission but never releases pixels. Only matching ResourceStatus followed by
exact SlotReleased settles an admitted source. A matching FrameRefused before
admission, or a definitive transport refusal, can release a source that has no
admission/status evidence; its offer and generation remain spent. A contradictory
refusal after Prepared/status, wrong correlation, unavailable custody or journal
loss fails closed and preserves Unknown source ownership. A semantic refusal
may restore frame credit; a transport failure does not. Continue routing every
frame event to the stream owner and retain source/resource owners separately.

Independent scripted 9P peers with real SEQPACKET/mapped-ring handoff cover
queue rollback, exact embedded bytes/no legacy Offer, credit reservation, both
busy slots, exact release, refusal/retry identities, Prepared-before-refusal,
wrong correlation and disconnect. Rust also checks fill unwind. These are
SDK conformance checks, not host import, real Lom/reference producer adoption,
model trace validation, native qualification or a performance result.

## SFT worker-fill integration, 2026-11-04

The SFT branches now retain the worker-fill contract already used by Lom:
Rust's signed `99b05e345be34678128733bf0166ded85b06239a` lineage and C's signed
`9adb3c5b83a52baf2a8728cb10fcf821d1d6729b` caller-ownership proof. Rust offers
`FrameStream::submit_ring_fill` for a returned `OwnedRingSlotFill`; C uses its
existing `sophia_ss_frame_submit_ring` after synchronizing with the fill worker.
Neither path adds a pixel copy or changes the wire grammar.

Rust validates the producer instance and exact loan length before queueing. Both
reserve the whole frame before publishing the source generation and spending
credit. Queue pressure retains the completed bytes for retry without rerendering.
No separate legacy Offer is emitted. Prepared and terminal credit remain separate
from ResourceStatus/SlotReleased, and conflicting admission/refusal evidence
keeps the source Unknown. Rust's legacy owned-fill commit is refused on r13, as
its other legacy upload methods already are. Acquire and explicit abort still
work; no abandoned worker mapping is reclaimed by protocol dispatch.

The new paired tests drive the real 9P/image-channel fixtures while a worker is
parked mid-fill, then join it, refuse admission under queue pressure, retry the
same bytes and require exact source release. Rust also checks foreign and wrong-
length loans, pre-admission refusal and contradictory Prepared evidence. The C
worker obeys [the worker rendering guide](../guides/owned-ring-worker.md): it calls no SDK function and joins before close.
Rust enforces unique loan ownership; C caller discipline remains a documented
requirement, not an equivalent memory-safety guarantee.

Evidence and exact paired revisions: `~/.local/state/sophia-frame-worker-fill-01`
and its publication receipt. The r13 legacy fallback policy still needs to be
joined with per-output stream drain during real producer integration; this API
alone does not enable a legacy offer on an r13 connection. Real Lom/reference
adoption, host negotiation, trace validation and native qualification remain
open. No performance or production-enable claim.

## SFT drained-image fallback, 2026-11-04

Rust `FrameStream::commit_legacy_ring_fill` and C
`sophia_ss_frame_legacy_ring_offer` explicitly resume ordinary owned-ring uploads
on the same r13 connection after that output stream closes and drains. Both
require the exact grant, output, allocation and facts binding. No pending or
Unknown SFT source may remain for the output: frame completion and Closed alone
do not release pixels. Source status plus exact SlotReleased remains necessary.
The ordinary legacy entry points still refuse r13; no protocol or ABI layout
changes are introduced.

Successful admission emits the existing legacy Offer and preserves registered
ring storage and accepted resources. Follow normal image settlement and then
FrameDemand/FramePermit/Candidate. This operation grants no frame credit and
never reconnects. Keep that output binding on legacy submission until a new
binding is selected; the actual producer owns this policy. It must freshly
validate render identity, retain the displayed lease, and finish source drain.
The host independently checks mode at admission; a client check is not authority.

Rust refusal retains the completed `OwnedRingSlotFill`; success makes it inert.
C returns the existing `SOPHIA_IPR_*` image result codes and preserves its
caller-owned slot rules: synchronize worker completion before offering and join
before closing/unmapping. Neither implementation adds a staging pixel copy.
Paired tests cover Open, Closed with a frame still outstanding, terminal before
source release, Accepted without release, exact release, the normal legacy
Offer bytes and settlement, wrong binding, empty/Unknown owner, and connection
closure without consuming the filled storage.

Paired source bases are Rust `397a94bab26dc7fe459e98d1d574ee3622398519` and
C `8d1fb091a3407e5bb65a7f484ed29b9154cae8b4`. Evidence and exact publication
revisions are recorded in `~/.local/state/sophia-frame-image-fallback-01` and
its adjacent publication receipt. Real producer integration, host import,
production negotiation, runtime traces and native qualification remain open.

## SFT initial retained images, 2026-11-04

Rust `FrameStream::commit_initial_ring_fill` and C
`sophia_ss_frame_initial_ring_offer` establish existing owned-ring resources
before the output owner's first Open. They require an unused, Closed owner and
an explicit key matching the upload and current grant. Opening, Open, Closing,
previously opened Closed, and Unknown owners refuse without spending the source.
Ordinary r13 image-upload APIs remain disabled; the host independently checks
that no open/draining stream owns the output before scheduling any legacy copy.

Initial establishment is not an unsupported-frame fallback: it grants no credit
and selects no frame path. Settle these ordinary uploads before opening SFT;
then retained layers can coexist with its at-most-one new image per frame.
Never replace an owner to bypass Unknown or a live stream. Once an active SFT
update is unsupported, use the separate drain-before-fallback API and keep that
binding on legacy. Neither API flattens regions, discards resources or reconnects.

Both implementations reuse the fallback upload validation and pending/unknown
SFT-source checks. Rust returns an inert worker fill only on admission; C retains
its existing caller-synchronized mapping lifetime. Tests independently upload and
settle three resources before Open, reject a mismatched key and post-Open/Unknown
use, and prove that initial uploads do not mint credit or send stream controls.
This is SDK preparation for the real Lom producer, not native qualification.

## SFT lean commits, bit 20 (2026-11-07)

`SOPHIA_SFT_LEAN_CAPABILITY` (`1 << 20`) is an explicitly required r13 option
on top of terminal-only: the grant must echo both bits exactly and a lean
grant without bit 19 is refused. Under the option a complete FrameCommit on
`frame-submit` carries a cumulative ACK in its header sequence word (0 when
none) and its exact-count Rwrite alone is custody (`submitted`, stage 4 and
on); a Submitted naming such a commit is `SOPHIA_9P_INVALID`. Open, Close and
paired submissions keep their Submitted, zero word and ACK-gated writer reuse.
`sf_validate` accepts a nonzero word only on a FrameCommit.

The word is chosen when the commit is armed: the consumed sequence, bounded by
`fold_limit`, which `sophia_ss` sets from `sophia_ss_ack_limit` at handoff so
object holds still apply. While the folded commit is unanswered,
`sophia_sf_client_ack`, `ack_through` and `sophia_ss_ack` return
`SOPHIA_9P_BUSY`. The exact Rwrite raises `acked_sequence` to the word; EAGAIN
keeps it for the identical retry; any other reply drops it unconfirmed and the
caller's next ack re-covers it (an older `ack_through` after that can draw
EINVAL from the host, as before). Disconnect with a lean commit on the wire is
unknown custody, as for any issued submit.

Rust comparison: Rust folds the automatic ACK bound at write time, holds a
lone automatic ACK for 250 ms so the next commit can carry it, and rolls the
queued value back on any non-exact reply. C has no automatic ACK and so no
hold: a caller that wants the saving acknowledges only when no commit will
follow. After a paired Open the C writer still waits for the caller's
standalone ACK before the next commit is armed (stage 7), whereas Rust lets
the first lean commit carry that covering ACK. Wire bytes, custody results
and refusal classes match; no native performance claim.

## Experimental mapped frame transactions, 2026-12-05

A revision 13 CPU bar with a ready, authenticated owned pixel ring can try
the existing control-ring handshake when the host grants frame transactions.
A missing discovery file leaves the negotiated frame stream on ordinary 9P.
The experiment retains the same mapping charges, deadlines and disconnect
rules as revision 10. Desktop releases still use their pinned contracts.
