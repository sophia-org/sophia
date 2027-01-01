# Desktop SDK coverage

## Private ring replacement checks

A fresh request can make one smaller attempt on a matching pre-grant
budget refusal. Use two slots at the exact configured size only if this
reduces capacity or the effective slot count. Continue on the old ring
until the new Ready. Order all events for a window, even after switching
rings. Only a confirmed return makes memory eligible for reuse on the
same connection. Preserve the source geometry and slot generations.
The active ring supplies the window's latest frame and receipt numbers.

Use `sm_px_replace` once the replacement is ready. Pass late frame
records to `sm_px_receipt_pair` until the earlier ring has no receipts
left. Zero-initialize each producer and kept source. Never copy a
producer or kept source. The kept source owns the original mapping from
`sm_px_finish_return` through `sm_px_claim_ready`. Drop it and the
producers on channel loss.

The receipt transcripts exercise the SDK's part on external storage.
The two Linux joined tests use separate issuer and producer processes.
They do not enable this policy in a normal launch or qualify a host.

## Native windows in the draft application client

The caller owns the fd and buffers. Start with `sophia_app_connect` and
`sophia_app_login`, drive the launch client, then give `sophia_app_init` the
role and its admitted root. Service the 9P pipeline and drain
`sophia_app_next` until `SOPHIA_9P_AGAIN`. The application client exclusively
borrows the pipeline. Its replies are copies. `sophia_app_cancel` retires
the borrowed client. Close the fd and discard the state on loss.

The client opens `app-v1`, `keymap` and each window's `events` and `label`.
It allows one pending Create. A Retired answer for another window cannot
settle it. Read app-v1 while writing Retire. Acknowledge each transition
after handling it. Motion, scroll and End take no Ack. Read keymap data
in chunks of up to 1,024 bytes under the generation returned by the header.
On a stale generation, pin again. The caller orders events, interprets the
keymap, chooses deadlines and decides whether to retry a refusal. A fresh
connection starts a fresh login and replays nothing.

A window may retire while the client opens its events or label file.
If the walk ends at a directory, `SOPHIA_APP_PARTIAL_WALK` gives the number of
directories reached. There is no new fid to clunk and no wire error
number. Other windows keep their state. A file where the walk requires
a directory remains a protocol error.

Both SDKs check the same 397 literal rows and use independent scripted
9P peers. These tests supply an admitted root. The separate Linux
`application_peer` launch fixture expects two NoPixelPath refusals.
Live admission and cross-host parity need separate results. The launch
fixture stops at refusal. It sends no pixels.

Build the separate colour test with
`make build/application_colour_peer`.
Give its absolute path to Sophia's `one_window_through_the_sdk` test in
`SOPHIA_COLOUR_PEER`. The owner supplies a test socket on standard input
and checks four software images on standard output. This covers creation,
a partial walk, a label, keymap reads, input, resize and retirement.
The test supplies admission and never presents pixels to a display.

The same binary serves `reconnect_without_a_pixel_path`. With
`--reconnect` the test owner supplies a second socket on standard output.
The client drops a window with its events file open. On the fresh connection
the old name is absent and two Create requests get `NoPixelPath`.
Both connections use test admission.

### Sizing a fresh application ring

`sm_px_request_growth` is an optional alternative to asking for the exact
image size or the channel maximum. It rounds the scaled image plus the
4,096-byte slot header up to a power of two, starting at 1 MiB. It removes
the header from the requested pixel capacity and caps the result at the
channel limit. A Configure outside the limits is refused. Session may
still refuse the request. The caller chooses the slot count.

The native example asks for two slots. It keeps a ring as long as the
image fits and jumps straight to the required step on growth. A pre-grant
budget refusal allows one smaller request with a new number. If both
requests fail, the client keeps the previous mapping and picture. With
no earlier ring it retires the window.


Session can close a window while the client opens its files. A walk
that reaches only `windows/`, a stale open, or a stale label write
makes the client wait up to five seconds for that window's `Retired`
on `app-v1`. The client sends no new ring request. A walk that reaches
the window but misses the file is an error. A partial walk creates no
new fid to close.

If the first size does not fit the grant or the first ring is refused,
the client asks Session to retire the window. Policy may have closed
it first. Whether Retire succeeds or answers `ENOENT`, the client reads
`app-v1` once and requires `Retired` for that window. The write and
read share a five-second deadline. Other write errors fail immediately.

A late `RingMapped` can get `ESTALE` while the window is still open.
The client reads the ring file once. A matching `RingRefused` leaves
the old ring usable. If this was the first ring, the client reports
the refusal and retires the window. A reply for a different ring or
a `RingReady` after this error fails the run.

If that read returns `ESTALE`, the client waits up to five seconds
for the matching `Retired`. A wrong window or a timeout is an error.
In the window loop, logout may close the 9P stream or image socket
during this wait. The client reports a disconnect and exits with
status 0 in either case. A disconnect does not count as `Retired`.

Input can still change the picture after a refusal. The example waits
for outstanding releases and calls `sm_px_resume_answered` to draw at the
last size Session accepted. A pending presentation still belongs to its
original frame. If an intervening draw overwrote the slot, repaint the full
image. The spent generation stays spent. If no size has been accepted,
wait for the next Configure. A refusal alone causes no redraw.

The C example keeps both producer objects at fixed addresses.
It waits for the last release before replacing the writer. On Ready it
discards the old ring and fills the whole new image. A late Presented
still belongs to its original frame. Discard frees no source charge on
this host. The wire format and host permissions stay the same.
### Reporting application damage

`sm_px_draw_with_damage` and `sm_px_draw_mapped_with_damage`
take a rectangle in buffer pixels. Supply a complete image on every draw.
Include every change since the last admitted offer. If admission is
uncertain, follow the existing custody rules. Send full damage until an
Outcome accepts a frame for the current Configure, even when the size
stays the same. An empty rectangle inside the image means no change.
The original draw calls continue to report full damage. Session decides
how much it can safely copy.

### Private Linux application pull build

Run `make colour-pull` to build `build/sophia-colour-c-pull --native`.
It uses the launch environment and controls described below. This build
selects only [revision 19](../spec/sophia-pixel-pull-v1.md). It does not
walk a ring or frames file. Build clients with `-DSOPHIA_APPLICATION_PULL`,
`src/application_pull/pull.h`, `libsophia-desktop-pull.a` and
`libsophia-9p.a`. Keep the matching application-client layout and archive
together. Neither this archive nor the example is installed by default.

After login, read the application channel, send Hello on the matched
image socket and wait for ChannelReady before Create. After the first
Configure ACK, receive one sealed source and compare discovery with the
first pixel file read before mapping. The caller keeps both sockets open,
owns polling, and must drop the producer on disconnect or protocol failure.
The draw callback borrows the writable bytes only until it returns.
Use a single window and one full BGRA offer at a time. The current
acknowledged Configure must fit the original capacity and 4 MiB.
The example coalesces changes and retires on oversize. It requires
status and matching release even when Session cancels before requesting
a copy. An accepted status
does not prove presentation. There is no fallback or automatic reconnect.

`make check-app-pull` uses a scripted 9P root and real local descriptors.
It covers ACK ordering, supersession, identity, source and release checks.
It does not test launch admission, Rust parity, installation or display.

### Native colour window (v2 comparison build)

This Linux example asks for one 540 by 352 window. Space and a primary
click advance through three opaque colours. Backspace reverses the order.
Escape or CloseRequested retires the window. The keys are physical controls.
The example accepts no text. It acts only on a press under the current
lease. It ignores repeats and keeps the colour across changes of focus.

Launch it with `--native` through a Sophia native recipe. The launcher
supplies `SOPHIA_LAUNCH_AUTH_FD` and `SOPHIA_NAMESPACE_DIR`. The program
takes the relay once at startup, marks it close-on-exec and removes the
variable. It logs in through the pinned application endpoint.

**This mode explicitly accepts a possible desktop stall and the end of
the desktop session.** It selects [application pixels v2](../spec/sophia-application-pixels-v2.md)
before any pixel walk, sends Hello and waits for Ready before Create.
Only Session may admit a reviewed installed build. There is no fallback.

If the first event is End, the client reports its cause and reads the
matching Retired. It sends no Ack, Retire or ring request in this case.

The local reply timer starts when the RingRequest write succeeds. It
allows Session's validation interval plus one second for delivery. This
does not extend Session's deadline. A deadline refusal (reason 3) leaves
the existing picture and mapping intact. Only an unadmitted RingRequest
backs off to one second. Reading Presented may free an answer place
and lets the client try sooner.

The client uses the sizing policy above. It draws a full BGRA image on the first Configure, on a colour
change and on resize. It keeps one outstanding offer and reads input while
waiting for receipts. It reuses the slot only after the matching Released.
On backpressure it resends the same Offer. The local queue keeps at most
16 redraws, replacing its newest entry when full. A size outside the
grant retires the window. Logout ends the process. Another launch starts
with fresh state. These rules leave the joined colour and reconnect
fixtures unchanged.

The reference colours in BGRA byte order are `21 48 a5 ff`, `ce 85 17 ff`
and `91 bf 38 ff`. The program writes a diagnostic line per transition
or frame receipt on standard error. A local run with a scripted owner can
check all the pixels in the source. Only a display test can confirm that
the window appeared.

Build the C example from the SDK root with GNU make.

```sh
make -j"$(nproc)" BUILD=build/colour-release CFLAGS="-O2 -DNDEBUG" LDFLAGS=-s build/colour-release/sophia-colour-c
```

The target links the experimental producer from this source tree.
`make install` omits the example. `make check-colour` builds it and
tests the controls and pixel fill without launching a session. The Rust
SDK's optional native fixture can also run this executable by absolute
path in `SOPHIA_COLOUR_PEER`.

### First application frame

Open `pixel-channel-v1` read-only at the root. Open `pixel-ring-v1` and
`frames` for reading and writing under the window.
Use `sophia_app_read_pixel` and `sophia_app_write_pixel`. A successful
read returns `SOPHIA_APP_READ` with the record in `data[0..bytes]`.
A ring or frame read may wait while a write on that file goes out.
The transport checks the record type, length and direction. It accepts
neither Hello nor a handle on these files. Send those over the separate
image channel in the direction specified by the contract. Never send
pixels through 9P. A missing settings file leaves image support off.

Each open consumes a fid. The transport limit still applies. Close files
you no longer need, such as the label after its update. On reopen, retain
the last sequence per window and match outstanding receipts in the caller.

The private producer handles one fresh BGRA ring for one window across
Configures. Use the channel snapshot from the admitted connection and send
Hello once on its checked image channel. Wait for Ready. Pass the window,
Configure serial, logical size, scale and a new request number. Three slots
are a preference. The grant may allow only two.

On Linux, `sophia_ns_image_channel` takes the advertised role path and
the endpoint leaf from the authenticated Channel. The caller owns the
nonblocking SEQPACKET socket. Both lookups use the pinned namespace.
There is no inspection pairing on this socket.

The default request fits the first image. Use `sm_px_request_max` to
reserve the channel slot ceiling for later sizes. The owner can refuse
either request. Use `sm_px_reconfigure` for a newer Configure of the same
window that fits the allocation and channel limits. The callback receives
only the active BGRA bytes. Fill them all. The mapping, generations,
in-flight slots and outstanding presentations survive resize.

Only after a definitive `ESTALE` on a new Offer write for a retired
Configure can the caller use `sm_px_not_admitted` for that exact slot
and frame. No admission took place. Its generation remains spent. This
does not apply to a repeated admitted Offer, `EAGAIN`, a refused Outcome
or transport loss.

Hold a source that arrives early until RingGranted arrives. The authenticated
Session supplies one close-on-exec descriptor for a fresh fixed-size source.
The Linux adapter matches both records before mapping, checks the exact
logical length and maps the whole source once, shared and writable. It
consumes the descriptor on all paths and closes it before returning
RingMapped. Only Session resizes or seals the source. A length check cannot
establish ownership, backing or exclusivity. Other hosts refuse the mapping.
Never use or drop a fork-excluded mapping in a child.

Pass both records and the descriptor to `sm_px_bind_fd`. Send RingMapped
and wait for `sm_px_ready` before calling `sm_px_draw_mapped`. Call
`sm_px_drop` on all terminal paths. Keep the separate `sm_px_bind`,
`sm_px_mapped` and `sm_px_draw` calls for externally managed storage.

Use one owner. The draw callback writes all pixels and retains no references.
Abandoning a draw spends its generation. Send the resulting 80-byte Offer
unchanged on retry. Only an Outcome followed by the matching Released frees
that use. An accepted frame can get Presented after a newer use of the slot.
Feed replies from this window in order. Stop on malformed or stale input.

The caller owns deadlines and cancellation. Stop writing and drop the state
on an uncertain write, disconnect, channel close, ring refusal or revocation.
A new connection starts from scratch. The first-frame fixture covers no partial damage,
returned storage, ring replacement or host admission. The 12 rows in
`first-frame.tsv` cover a synthetic grant and a full frame. They do not
establish that an image was displayed.

In the experimental archive use `shared_memory/producer.h`. A callback
returning zero gives `SOPHIA_SM_CHANGED` and leaves the Offer untouched.
Run `make check-shared-memory`.

### Application pixels, version 2

[Version 2](../spec/sophia-application-pixels-v2.md) is off by default.
The current Linux path reports zero proved guarantees. Only reviewed
installed builds of the colour client and `sophia-focus-demo` on the
Crunch Linux desktop can use the zero minimum. Every other launch is
ineligible, whatever the word says.

The byte codec preserves the full guarantee word, including zero.
Bits 5 through 63 are invalid. Version 1 still accepts only 15 and
31. The application producer applies `SM_PX_COOPERATIVE_MINIMUM` after
decoding, before the first mapping. For the two eligible programs its value is zero.
The client may use `sm_px_accept_stall_and_session_loss_v2` only after an
explicit choice for this connection. This accepts that the desktop
can stall and the desktop session can end. Never choose it on a retry
or carry the choice across reconnects.

Session must check the installed build, the allowed desktop and the
grant independently. Neither the guarantee word nor Hello gives
permission. Existing descriptor ownership, mapping lifetime and exact
release rules still apply. The v2 setup uses the same SAW1 channel
body and sends a version 2 Hello before Create. Each ring family
checks its own v2 magic. The application file client defaults to v1.

To choose v2 call `sophia_app_accept_stall_and_session_loss_v2` once
before the first Create or pixel walk. Read `pixel-channel-v2`, check
the channel and send the v2 Hello on its separate socket. Wait for
Ready with the matching generation. The client then permits Create and
the window's `pixel-ring-v2` and `frames` files. The frames still carry
SAW1. A failed walk cannot select another version. Closed or a queued
channel clunk stops new submissions. Retirement can still finish.

The caller owns the socket and the received source. A rejected setup
ends the image attempt. Close any pending handle, release the mapping
and never try a second version. A reconnect starts with v2 off.
The [schema](../spec/sophia-application-pixels-v2.kdl) and
[examples](../spec/golden/sophia-application-pixels-v2.tsv) cover the
wire format. Installing the SDK alone gives no application access.

## 9P refusals, 2026-12-26

The client test compares all 23 named wire errors with literal numbers and
checks that unlisted replies retain their full 32 bits. The policy and
notification peers send 11 for an idle read and 35 for a terminal refusal.
Opening a policy file can still fail with 11. The Linux handoff fixture
checks both offer and receipt reads. The Rust clients already compare
these replies with the wire value in `Errno::EAGAIN`.

The portable wire_refusal_test sends 0, 2, 11, 13, 35, 71 and UINT32_MAX
at both the walk and open of the inspection snapshot and portal API.
It checks an empty walk as a local failure. It also checks the shell and
lock file readers after a successful clunk. An oversized file is locally
invalid. Only an actual refusal returns a wire number.

The shell and lock image peers each refuse walk, open and read on
each of the three discovery files with wire 11 (Sophia t453). The
adapter ends discovery for this connection, releases the fid if there
is one and leaves the role usable. The shell then reads status. The
lock requests and receives a frame permit. The lock peer also serves
a mixed set of generations, then a coherent one on a later pass.
The broader t333 parity gate remains open.

## Clipboard v2 trial, 2026-12-18

All of these run in `make check`:

- **`portal_clipboard_test`** runs the reader against a forked fake
  host. It covers:
  - 1 MiB and 65,537-byte reads, checking every byte;
  - a 1,000-byte iounit;
  - the absent node (ENOENT, no clunk);
  - a wrong profile (reader clunked);
  - ESTALE after one chunk, which clunks `transfer-v2` before
    `clipboard-v2` and keeps no partial bytes;
  - one byte past 1 MiB;
  - idle past the init deadline, fetch at it, and a later fetch deadline
    clamped to it.

  The host fails any read over 16 KiB or over the iounit. These mutants
  fail the test: a 16,385-byte read, no idle deadline, and a re-armed
  fetch deadline.
- **`portal_requester_session_test`** negotiates (2,2), checks the
  Negotiate body and uploads 70,000 bytes. It also covers:
  - a local refusal of a file-handoff request under revision 2;
  - (1,2) answered with revision 1;
  - Negotiated(2) with a 4,096-byte limit, which is a protocol error.

  Removing either new check makes it fail.
- **`portal_requester_records_test`** covers the revision-2 Negotiated
  body: it is refused by the revision 1 decoder, and a revision 1 body
  is refused by the revision 2 decoder. It also covers the 1 MiB
  Begin/End bound through `sophia_pq_encode_candidate_for`, and
  revisions 0 and 3.
- **`portal_requester_upload_test`** checks 16 KiB writes at
  msize 65536 and refuses a 65,537 maximum.

These checks need Sophia's trial owner:

- `build/requester_peer` adds `v2-` modes: `v2-completed`, `v2-denied`
  (1,048,577 bytes), `v2-revoked`, `v2-cancel`, `v2-disconnect`,
  `v2-lost-outcome` and `v2-cancel-partial`.
- `build/portal_authenticated_peer` adds these modes:
  - `sdk-clipboard-v2`, `sdk-clipboard-v2-65536` and
    `sdk-clipboard-v2-65537`;
  - `sdk-clipboard-v2-revoke`;
  - `sdk-clipboard-v2-absent`.

## Portal recipient opener, 2026-12-18

`inspection_open_test` repeats the inspection scenarios below with
`sophia_ns_portal_open`, checking the `api` walk. The provision peer
authenticates each role independently and checks the recipient API
prefix on the selected transport before revocation.

## Automatic inspection snapshot opener, 2026-12-18

`inspection_open_test` runs in `make check` on Linux against a forked
fake host. It covers eight cases: a missing endpoint, a refused
snapshot, a silent host held to the three-second bound, ENOENT and EACCES at
discovery, a Prepare decline, a side channel served by another process,
and room for only two fids. A missing endpoint and the two-fid case
never send discovery, and the two-fid case never connects a side
channel. Discovery always follows the snapshot round trips. The
mismatch ends the stream before discovery. Every case returns the
descriptor count to its starting value. Argument refusals check that
nothing is sent. A socket-only build runs the first three cases. The
full ring switch needs Sophia's inspection fixture: build
`build/provision_peer`.

## Local observer transport trial, 2026-12-16

The discovery fixture finishes a split Walk reply with a four-byte
budget, checks the exact Open prefix sent in that visit and verifies
that completing Open output leaves Prepare queued until the next visit.

On Linux with peer pidfds, the local transport test replaces the
side socket after open. A valid Prepare must then fail before Offer.

The namespace suite refuses substituted transport symlinks and detects
an absent listener. The separate provision peer checks an authenticated
snapshot read and grant revocation on both trial and socket hosts.

`make check` exercises the fixed Ready vector, truncations, mutations,
descriptor count and alias rejection. Build `build/local_peer` to run
against the inspection fixture in Sophia. The peer needs an admitted
stream, bound side channel and event offset. The trial adds no listener.
The host drives both peers through the same failure and backpressure
cases listed in [API parity](parity/api.md). The pressure and teardown fixtures reserve stderr for
their synchronization socket. No production entry point uses that socket.

The [ISB-only update](parity/api.md#isb-only-resource-apis-2026-10-18)
supersedes historical shell/lock byte-upload coverage below. Current coverage
includes local refusal without ticket spending, sealed-image adapters, native
adoption, and independent C/Rust lock production-export presentation. Portal
uploads are unchanged. Native/performance acceptance remains separate.

Native launcher ISB adoption is available through `sophia_ns_adopt_image`,
paired with Rust's `adopt_native_image`. The [API map](parity/api.md) records
settled-offer custody, failure behavior and independent scripted coverage.
Production client migration and export qualification remain separate gates.

Mapped ISB construction is available through `sophia_ip_isb_create_bounded`
and the hardened `sophia_ip_isb_create`, paired with Rust's `MappedIsb` /
`create_mapped_isb`. The [mapped builder map](parity/api.md#mapped-isb-builder-2026-10-18)
records bounds, seals, fork exclusion, ownership and `isb_mapped_test` coverage.
No performance result is claimed.

Shell r10 owned-ring producers (`sophia_owned_ring.h`, `sophia_ip_ring_*`,
`sophia_ss_image_ring_*`) follow Sophia's signed `c2193fa4b` contract. The
[owned-ring map](parity/api.md#shell-r10-owned-ring-2026-10-21) records custody,
settlement, the shared corpus and scripted coverage. Production-export runs
and client migration remain separate gates.

The [version 1 pixel codec](../src/tests/pixel/README.md) checks the
application and shell records in the experimental archive against the
same tables as Rust. Live state tests and host qualification remain open.
The existing r10 and r13 clients keep their negotiated capabilities.

The [launch operation map](parity/launch.md) compares C's caller-driven
authentication with Rust, including partial I/O, deadlines and relay ownership.

## Required boundary

The C SDK and Rust SDK remain independent repositories, one per language.
Each must cover the complete public WM, shell, output and admin/control surface
previously served by IPC. Modules and library archives inside a repository do
not create additional SDKs. Hagia's Nim bindings call the C SDK.

All roles use ordinary 9P2000.L operations and error numbers. Sophia defines
the admitted files and their typed contents, not a private 9P dialect. Role
authorization, semantic acceptance and presentation remain with the server's
owners. Sharing transport does not merge roles or grant authority across them.

No product implements its own 9P pipeline, role envelopes or submission custody.
Clients retain their own policy and UI logic. No missing file operation falls
back to IPC. Former descriptor-based operations require a reviewed file or
protected-grant contract, rather than a hidden ancillary-data channel.

## Current development inventory, 2026-10-17

The candidate remains 0.10.0-dev, unreleased. The operation maps below describe
the current implementation; the older checkpoints that follow preserve their
original scope. An old missing-client statement is not the current inventory.

| Surface | Current implementation and evidence |
| --- | --- |
| Generic 9P and namespace discovery | [Transport map](parity/transport.md): bounded requests, metadata, discovery and secret cleanup. |
| Launch authentication | [Launch map](parity/launch.md): caller-driven authentication, admitted-root handoff and relay reuse. |
| Shell | [API map](parity/api.md) and [startup map](guides/shell-startup.md): all profiles, custody, content and native lifecycle; manual-control differences remain explicit. |
| WM | [WM map](parity/wm.md): complete entry-point inventory, supplied-admission exchange and protected idle revocation. |
| Output | [Output map](parity/output.md): topology and proposals, paired export and protected revocation evidence. |
| Lock | [Lock map](parity/lock.md): experimental session and uploads, paired export and protected revocation evidence. Contract acceptance remains pending. |
| Administration | [Administrative map](parity/admin.md): catalog, invocation, custody, status and explicit replacement; five paired production scenarios. |
| Broker | [Broker map](parity/broker.md): discovery, retained requests, atomic responses, explicit retry and production export evidence. |
| Host services | [Services map](parity/service.md): provider and reader sessions, checked against golden records and a scripted peer. The `status` line is not covered. |
| Portal | [Portal map](parity/portal.md): requester transfers and recipient capture/frame operations; refused-End live-cancellation limit remains explicit. |

`compatibility.json` now declares administrative file support. Lock support
remains false there because its contract is still draft, despite the implemented
client and passing permanent export tests. Neither flag declares full t333
release acceptance or physical desktop qualification.

## Historical release 0.8.0 checkpoint

The t318 discovery module independently parses the bounded v1 namespace file
and pins Linux directory/socket identities. Literal and local-socket tests
cover truncation, malformed paths, counts, long paths, replacement and symlink
refusal. It neither authenticates a role nor grants authority; production
Session publication and launch interoperability are separate gates.

The t317 development profile copy includes Sophia's opt-in Tauth/afid seam.
The generic C client implements Tauth and explicit attach-with-afid, including
QTAUTH validation, refusal cleanup and flush-race custody. `sophia_launch_auth.h`
provides the bounded launch-channel conversation over two caller-supplied
clients. Lock, output, WM and shell clients can continue from an admitted root without
another version or attach. Existing ordinary constructors remain unchanged;
applications must explicitly select this path. The shell handoff has scripted
coverage for bar, launcher, dock and descriptor profiles; successful production
shell authentication and deployed-client migration remain separate gates.

| Role | File contract | Client status |
| --- | --- | --- |
| Shell: bar, native launcher, catalog/dock, indicators, content | Pinned API 1, revisions 6–8 | Implemented; scope and evidence in README and tests |
| Shell focused-window labels (t043, object kind 8, capability bit 22, r10 only) | Pinned from Sophia `093436f8e` | C and Rust codec and scripted client tests pass. No Sophia Session publishes the object yet. |
| Shell workspace wheel (t040, event 59 and submission 282, capability bit 21, r10 only) | Pinned from Sophia `1b18f1763` | C and Rust have codec and scripted client tests. No Sophia Session sends the event yet. |
| WM indicator steps (t040, Projection row 65295, capability bit 27) | Pinned from Sophia `1b18f1763` | C and Rust have codec, golden row and negotiation tests. No Sophia Session offers the capability yet. |
| Shell edge provider (t109 trial, `role=edge`, exact r10 0x8182) | Pinned from Sophia `0dc55487` | C and Rust scripted tests pass. Sophia's `shell_files_c_roles` host test passed the C edge peer with supplied authority. No installed Session has accepted an edge provider yet. |
| Portal policy provider (t360 trial, `policy-v1`) | Pinned from Sophia `917c3ee6c` | C and Rust scripted tests pass. Joined runs against protected Session at `6ace2990e` passed for C `1066d2f` and Rust `28f72e0`. |
| File and URI handoff (t362 trial, `handoff-v1` with a paired descriptor channel) | Pinned from Sophia `d209bb0d4` | C and Rust scripted tests pass. Protected joined runs passed all six issuer modes three times each for C `9147560` and Rust `a8138ff` against Sophia `16ccdd9a2`. |
| Notifications (t363 trial, `notify-v1` sender and read-only `notices-v1` presenter) | Pinned from Sophia `6625ad734` | C scripted tests pass. Rust `3e6eb9e` passes seven scripted notification tests. Joined host runs are pending. |
| Native text (t111 trial, `text-v1` editor and `compose-v1` method) | Pinned from Sophia, hash `9863d29e` | C codec and scripted owner tests pass. The C peer has not run against a host yet. |
| WM: negotiation, profile handoff, configuration, snapshots, cycles, projections, session operations, presentation receipts | Sophia WM file API 1 (`b0721d0de`); `api` names the 9P2000.L output transport | Implemented: literal/scripted tests including exact `api` refusal of `current_ipc`, Sophia production WM export gate (`c4e17899e`) and Hagia thin bindings (`b3d8496`) |
| WM chord lifecycle: `action_lifecycle` Configuration rows and ActionLifecycle cause; `chord_actions` ChordAction cause | Additive contracts (`86bf6504`, generated rows `3a1dce11`; ChordAction `b0a2b030`) | Codec and negotiation, with literal and scripted-peer tests only; Session's implementation, production export gate and Hagia use are pending |
| WM held capture: `held_capture` (bit 22) keyboard output and bindings on an Overlay presentation | Additive contract (`ac04e1a7`) | Negotiation dependency with scripted-peer tests only; the codec is unchanged; Session's implementation and Hagia use are pending |
| Output authority: negotiation, topology publication, validate/apply proposals, outcomes | Sophia output file API 1, revision 1 (`b0721d0de`) | Codec/session, literal and scripted-peer tests, independent C exchange against the production export, and Sophia's attended native acceptance (`ddd27bd6d`; one card, two heads, refresh-only change). The candidate admitted-root constructor has scripted lifecycle coverage; authentication through production output startup remains a separate integration gate. |
| Lock provider: negotiation and chords, the lock object, uploads, frame demands and permits, candidates and outcomes, entry and chord events | Sophia lock file API 1, revision 1, experimental: the contract still marks itself draft (imported from `fd6ea7538`; byte-identical at the signed master merge `61d545c90`) | Record codec: literal round trips of Sophia's golden records and the contract's refusal rules. Client (`sophia_lock_client.h`): tested against a scripted 9P peer for bootstrap, negotiation and refusal, lock object fetches including a superseded announcement, uploads (admitted, rejected, refused, cancelled), demands, candidates, EAGAIN retry, custody held until acknowledged, and ESTALE. One scratch run against Sophia's production export (fd6ea7538): negotiation with a chord, lock fetches, a two-chunk upload, demand and permit, a presented candidate, entry and chord events, and the republish to unlocking. `lock_files` stays false until the contract is accepted and Sophia's permanent production export harness passes with this SDK vendored |
| Admin/control: the public control operations and their results | Existing control schema does not establish a 9P file contract | File contract and SDK client gap |

This table does not claim that a transport codec provides a session client, or
that a unit test proves operation against a live Session. `compatibility.json`
continues to describe implemented support until the relevant gates pass.

## Parity gate

[API parity](parity/api.md) maps the shell event-loop operations to the
native Rust SDK, with tests and remaining differences. Rust `1f33550` supplies
borrowed-descriptor/readiness access, caller time, whole-call byte/syscall
budgets and the same 4–256 ms backoff as C. C already provides these controls;
its library implementation is unchanged. `make check` passes, including the
new `service_byte_budget_bounds_partial_requests` control and existing clock
and retry tests. Full shell operation coverage, missing role clients and the
documented clock-representation differences remain explicit under Sophia t333.

Rust `85b37ed` adds prepared content reservations with infallible local commit
and cancellation by Drop. C's `reservation` test now also checks successful
cancellation without ticket issuance. `make check` passes. Rust still cannot
service the connection through that prepared handle. The later Rust `a2c0e74`
adds a separate `reserve_capacity` token that allows service and delayed record
selection. Rust `5b72169` adds atomic batches of content records and whole
candidates, with distinct transactions and custody tickets. Its batch controls
map to C's existing `admission_atomicity` tests; the full C suite passes at
`a90e235`. Non-content batch coverage and native lifecycle parity remain open.

The C cross-session token regression failed before the owner/epoch fix and now
passes with the full check suite. This is an unreleased 0.10.0-dev candidate:
the public reservation struct changed and requires consumer/binding rebuilds.

Descriptor support covers all seventeen native envelopes:
three whole objects, eight events, two activation acknowledgements and four
presentation candidates in `spec/sophia-shell-files-v1.kdl`. It validates envelopes, identities,
bounded text, row counts and uniqueness, action/connection bindings, style and
outcome relationships using literal vectors. Snapshots and larger candidate
rows borrow caller-owned encoded storage; fixed candidate arrays remain bounded.
The descriptor profile validates its explicit api role and exact
selected capabilities, supports metadata-only and combined content readiness,
and tracks fetch/ack holds for every disclosed feed. Scripted tests exercise
partial reads, EOF, supersession, qid/generation matching and capability
refusals. Existing content roles refuse descriptor disclosure before consumption.
The low-level file client accepts caller-owned transaction scratch through
`sophia_sf_client_init_buffers`; scripted tests send complete maximum tab and
reference candidates, preserving custody and explicit same-id EAGAIN retry.
The queued session accepts separate caller-owned transaction storage through
`sophia_ss_open_fd_staging`. Scripted tests cover maximum tab/reference groups,
fragmented writes, immutable hand-off, atomic refusal, reservations, paced
same-id retry and disconnect custody. Existing initializers retain 8 KiB inline
staging; per-kind codec limits and the total queue bound remain unchanged.
Sophia's independent C peer exercises all seventeen families against the
production export, all three descriptor host modes and the launcher host.
Its protected CPU presentation test checks reservation changes only after
matching presentation. These are deterministic gates, not physical GPU or
installed-desktop acceptance.
These descriptor records are part of the published API-1 contract.

For each role, inventory every former IPC request, response, event, capability,
resource grant and terminal outcome against a named file-contract operation.
The inventory must include negative behavior: refusal, backpressure, stale
epochs, revocation, disconnect, unknown custody and resource retirement.

A role is complete only after its authoritative contract, server export, C and
Rust client modules, literal codec tests and real-export conformance tests agree.
Migration must not silently drop an operation or report socket tests as file
coverage. Removed product IPC tests are retired with that wire; their required
behavior is accounted for by the replacement file tests.

## Product pins

Products vendor or otherwise bind an exact SDK source revision and tree. Pins
are per product: adding WM support for Hagia does not change Bemenu's existing
SDK pin. Builds verify the vendor manifest and record its digest and revision.
There is no ambient sibling SDK checkout in the build inputs.

## SFT r13 passive codecs

`sophia_shell_frames.h` covers the seven SFT records and explicit-r13
submission receipts against the shared wire corpus and Rust implementation.
See [API parity](parity/api.md#sft-passive-codec-parity-2026-11-04) for
ownership, refusal coverage and the still-open owning-session/producer gates.

## SFT typed transport

Explicit r13 requests/events now pass through the owning file session's bounded
queue and shared journal. Stream-credit ownership, embedded-image adapter
reservation/settlement, real producers and production exports remain open;
see [the paired checkpoint](parity/api.md#sft-typed-client-transport-2026-11-04).

## SFT owning stream control

`sophia_shell_frame_stream.h` adds a fixed-size one-credit owner with queue
admission, exact terminal correlation and complete close draining. The image
source ownership join and actual producers are still pending;
[paired contract](parity/api.md#sft-owning-stream-credit-2026-11-04).

SFT source join: `shell_image_test` includes `frame_image_session.h`, covering
r13/D4 registration, whole-frame source/queue/credit admission, exact refusal,
Prepared/status contradiction, two busy slots, slot release, wire refusal and
unknown disconnect. Existing r9/r10 image and DMA tests remain in the same binary.
No native or performance qualification is inferred.

Independent observer provisioning is covered in [launch parity](parity/launch.md#independent-grants-december-16).
The protected peer runs separately under Sophia.

## Experimental source reads

The [storage library](shared-memory.md) checks the three role layouts and
supports bounded revision 10 shell reads on Linux. The reader test covers
admission, descriptor lifetime, sharing with a worker and failed units.
The codec test compares the layout helper against both corpora. A host
without this import checks geometry, refusal and descriptor cleanup.
Session owns the live copy and cancellation tests. This archive remains
outside the installed client libraries.

## Opt-in shell transfers, revision 18

The [contract](../spec/sophia-shell-transfer-v1.md) and
[layout](../spec/sophia-shell-transfer-v1.kdl) allow one or two targets.
The Linux [conformance peer](../src/st1/README.md) checks one 1920 by
24 bar with full damage. Session supplies equal epochs, one output and
one allocation. The peer requires an exact revision and capability
match. It uses one outstanding loan and reuses its source only after
accepted status and producer release. The destination has separate
retirement and last-reader return. Loss, timeout or refusal ends the
connection without replay.

Run `make check-st1` for the [pinned records](../spec/golden/sophia-shell-transfer-v1.tsv)
and negative controls, including legacy magic, revision downgrade and extra capabilities.
Session owns the joined tests with both SDKs. The transfer-only profile
excludes frame transactions. The separate [retained profile](../spec/sophia-shell-transfer-frames-v1.md)
requires `--frames` and checks two presentations and one predecessor
return. Its [six layout cases](../spec/golden/sophia-shell-transfer-frames-v1.tsv)
exclude embedded images. Both profiles stay outside the installed
libraries and default build.

## Launcher over shared pixels

The native launcher can draw in one inherited 4 MiB source instead of
uploading its pictures. The [revision 19 profile](../spec/sophia-shell-pull-v1.md)
requires and accepts exactly `0x100009a0`, only on an authenticated
connection on Linux x86-64. Opening, input, frame demand, presentation and
retirement are those of the other launcher revisions.

[sophia_shell_launcher.h](../src/sophia_shell_launcher.h) is part of the
ordinary install. Open with `sophia_launcher_hello()` and profile
`SOPHIA_SF_LAUNCHER`, then bind the source once with `sophia_ns_pull_bind`
after the first allocation. Call `sophia_ns_pull_rebind` after each later
one. It never waits: `SOPHIA_9P_BUSY` means the last loan is still open, and
`SOPHIA_LAUNCHER_PLACE_CHANGED` means the source cannot be used there.

Both SDKs keep the same rules:

- A picture is settled and registered during dispatch, once its status, its
  return and the write reply have all arrived. A cancelled one must be drawn
  again. A picture may be shown only on the allocation it was drawn for.
- The caller names each picture. A new id is higher than every earlier one and
  starts at generation 1. Each reuse adds exactly 1, also after a cancel. A
  connection has at most 16 ids, or fewer if Session grants fewer.
- A new opening may change the size but nothing else. After a change of
  output, scale or topology the launcher must exit and be started again.
- A local refusal sends nothing. A wrong loan record, status or discovery
  ends the session.

`shell_launcher_session_test` covers this against a scripted Session. A live Session has not been tried yet.

## Private bar and popout profile

The [revision 19 profile](../spec/sophia-shell-pull-v1.md) requires
`0x30040781` and accepts exactly `0x30040783`. One loan covers one
picture at a time. A scene lists the bar first and changes at most one
picture. Even a cancelled loan needs a matching source return and write
receipt before reuse. Ordinary single-surface clients keep their limits.

The ordinary install includes [sophia_shell_panel.h](../src/sophia_shell_panel.h)
in the `sophia-desktop` package. The profile runs only on Linux x86-64. To
start, a client:

1. Checks the role and launch sockets with `sophia_session_pins_open`
   before sending anything on either, and keeps the pins until disconnect.
2. Signs in, then calls `sophia_ss_open_attached` or its staging variant
   with profile `SOPHIA_SF_BAR` and the `sophia_panel_hello` offer. No other
   bar offer or welcome at revision 19 is accepted, nor any on a bare fd.
3. Maps the launcher's source once with `sophia_panel_source_map`.
4. Calls `sophia_ss_panel_bind` after the bar grant.

`sophia_ss_panel` then owns the control file, the frame stream and the loan.
Session events still reach the caller, each already applied once. Wait for
`sophia_ss_panel_ready` before drawing. It covers the loan's status, return
and write reply in any order, but says nothing about the picture itself,
which still needs its retirement and ResourceReleased. `sophia_ss_panel_commit`
and `sophia_ss_panel_retire` check for queue room before changing anything.

After the child grant call `sophia_ss_panel_popout` and wait for ready. On
dismissal, `sophia_ss_panel_release_popout` ends permission to draw the
child. Commit the bar alone to retire the last shown child picture. Wait for
ResourceReleased before reusing that resource ID. The lower `sophia_panel`
calls are for a client that runs its own journal.

[`examples/panel/main.c`](../examples/panel/main.c) is a complete client: one
bar and one popout. Like the other examples, it is not installed.

`shell_panel_session_test` covers this path against a scripted Session, and
`shell_request_stream_test` checks that older profiles send the same bytes
as before. On 2026-12-31 the example ran against a live Session, built from
Sophia `d7aec6cc7` with `native-pixel-popout`, in a disposable virtual machine
with one 1280x800 output. It opened and closed its popout by click, by a press
outside it and by a lock, came back after unlock and left at logout.

Expect these from a live Session. It closes a frame stream whose credit goes
unused, so open the next one when a frame is ready
(`sophia_ss_frame_drained(&panel.stream)`). It cancels every frame while locked,
so wait before trying again. A press outside the popout arrives as an Action of
kind 2, to acknowledge.

`make check` includes `make check-panel-pair`. It tests the installable
headers and ordinary libraries with the golden records and a socket pair.
[Ownership and test limits](../src/st1/README.md#private-bar-and-popout-control)
describe what still needs a live Session.

## Shell revision 22 draft, selection, Limits and output bindings

Draft only. The [shell draft](../spec/sophia-shell-r22.md) gives one bar
connection a bar on every output. Two private codecs in `src/r22/` cover the
offer, the answer and the 360-byte Limits file, and the `OutputBindings`
object, kind 9. Only their tests and the private `OUTPUT_BAR=1` build contain
them. The ordinary libraries do not, and no ordinary client can select revision
22.

Selection covers the first Linux host's two choices: the base, alone or with
`TARGET_POINTER`. Limits accepts one to three sources, and exactly one panel
per output. Its envelope and body must name the same connection. An overlay, named
openings and popout keys cannot be offered, and their Limits fields must be 0.
`src/tests/shell_r22_selection.tsv` holds the cases, shared byte for byte with
the Rust SDK and written without either codec.

`src/tests/shell_r22_bindings.tsv` holds whole files, written from the layout
without the codec. Each row names the golden row it comes from, or `-`.

`make OUTPUT_BAR=1 check-output-bar` builds a private session that attaches at
revision 22, accepts `ObjectPublished` of kind 9 and reads
`output-bindings`. It tells publications apart by qid, because the facts
generation can repeat, and requires a higher `bindings_revision` for each new
qid. A repeated qid with other facts or another revision is refused. A file with a broken layout, another connection or content epoch, other
facts than announced or an old revision ends the session. Bindings newer than
the caller's `Outputs` are delivered; the caller waits until the two agree.
`src/tests/shell_r22_objects.tsv` holds the shared records. The test host is
scripted. Only Sophia's private trial host offers revision 22. This build cannot be
joined with `TARGET_POINTER=1`.

### A revision 22 bar in your own program

The installed interface is experimental and can change without notice:

```sh
make OUTPUT_BAR=1 PREFIX=/path/to/a/stage install
```

Give it a prefix of its own. The session struct has another size than in the ordinary SDK,
so the two sets of headers and libraries must not be mixed, and the install refuses a
directory that holds the ordinary SDK. An ordinary build and install contain none of this.

Include `sophia_shell_output_bar.h` and link `-lsophia-desktop -lsophia-9p`. No define is
needed, and C++ can include it directly. The staged `r22` and `shell_files` directories only
complete the layout of the session struct. Do not include them yourself.

The header adds the opaque `struct sophia_ob` to an ordinary session. It covers the offer,
the pixel sources, bindings, allocations, pictures, frame streams, commits, Actions, pointer
records with their target flags and acknowledgement, and `sophia_ob_activate` for an
indicator. An activation follows the answer that consumed the click, once for each of the
last 16. Session judges its deadline, and its outcome arrives as an ordinary event.

The library reports and the program decides. It tries nothing again, does not wait after a
lock and has no timer. `examples/bars` shows one policy and uses this header alone.
`make OUTPUT_BAR=1 check-output-bar` also installs into a stage and builds both example
programs and a C++ program against only that stage.

The example programs have run against a real Session in a guest, with software composition,
at the offers `0x430040781` and `0x470040781`. Session answered `0x430040783` and
`0x470040783`: it adds `WORK_AREA_RESERVATION`.

| Run | C programs | Sophia |
| --- | --- | --- |
| Fixed outputs | `8c2a298086` | `3403c0ffc` |
| Change of outputs | `be0387fb14` | `86610f359` |
| Layout | `be0387fb14` | `9c30720c3` |
| Lock, with idle bars | `be0387fb14` | `62ce7eb55` |
| Moved output | `be0387fb14` | `2060e61c7` |

Only scripted tests cover the programs as they are now, on the installed header, and these
parts: a cancelled loan, a frame that Session cancels, hover, press, drag, steps and
activation. Matrix rows m08, m09, m10, m16, m18, m22 to m24 and m26 to m28 are open.

The session tells `src/r22/client.c` of both feeds: each `ObjectPublished` once it is
decoded, each open when it is requested, and each whole `Outputs` and
`output-bindings` file before the caller gets it. A new bar may be asked for only
while both files are read, agree and are the last announced. A contradiction ends the
session and the file is not delivered, also when no event announced it. A file that
was opened before a newer one was published is still valid. The tests send these
bytes over a 9P socket pair, and the Rust SDK runs the same sequences.

The first Linux host uses the content epoch of `Limits` as its pixel channel. The
session takes it from there and never from `SP2D`. It opens `pixel-pull-v1` once and
reads `SP2D` after each new bindings file. Connection, grant and channel are each
compared. A wrong one, a malformed record or any error ends the session, and so does a
gap in the journal sequence.

`sf_r22_session_may_ask` and `sf_r22_session_may_change` say no while an event waits to
be taken, while part of one is buffered, or while `SP2D` is to be read. Taking events,
reading files and acknowledging go on. A publication that has not arrived cannot be
seen, and Session judges such a request by its binding generation.

`sf_r22_session_request` submits an `AllocationRequest`. The caller names a binding, a
parent or an allocation, and `src/r22/requests.c` fills in every identity and the request
id. A new bar, a popout and a change go out at once or are refused as busy. A release may
queue and waits for no file or event. One popout may be held or asked for on the
connection. Each `AllocationResult` must answer an unanswered request and repeat what it
asked for, and status 4 must name a held allocation. Any other result ends the session.
An image must fit `max_resource_bytes`, which the first Linux host sets to 2 MiB in a
source of 4 MiB. Each grant makes one read of `SP2D` due.
`src/tests/shell_r22_requests.tsv` is shared with the Rust SDK.

`sf_r22_sources_parse` reads `SOPHIA_PIXEL_SOURCE_FDS`, one to three inherited descriptors
in the order of their source numbers, and `sf_r22_sources_map` maps all of them or none.
One file given twice is refused. `sf_r22_pixels_attach` gives the mappings to the session,
which ends if their number is not `max_bar_sources`.

Each source has its own loan. The caller names an allocation, paints the whole image and
offers it, and the SDK picks the picture's id. A target is a source with a role, and has
two ids for the whole connection. The next picture uses the lowest one that has come back.
A bar and its popout take turns on one source. Files, events and `SP2D` reads hold no
offer, but one offer is written at a time. ESTALE ends the offers of that allocation
generation, and EINVAL and EAGAIN are told to the caller. No other popout can be asked for
until the last loan of a popout has settled and its last picture has come back.
`src/tests/shell_r22_names.tsv` is shared with the Rust SDK. Mapping needs Linux.

Each binding has its own frame stream with its own credit. `sf_r22_pixels_open`, `_commit`,
`_close` and `_retire` in `src/r22/pixels.h` send the records, and `src/r22/streams.c` fills
in every identity. Stream ids, candidate generations and transactions are three rising
series of the connection, and a refused number is not used again. A commit changes the bar's
picture, its popout's or neither, or takes the popout away, and it retires the picture that
it replaces. A commit that is refused or rejected changes nothing. Files, events and `SP2D`
reads hold none of these records.

What is shown belongs to the binding, so a new stream goes on from there. A bar that has
changed needs a new stream, and it cannot change while its popout is shown. A popout that
was released or ended stays shown until the next commit of its bar, which must take it
away. A picture that was never shown can be given back alone. Session must answer with every
identity that was sent, and any other answer ends the session.
`src/tests/shell_r22_streams.tsv` is shared with the Rust SDK.

`sf_r22_session_hello` offers the base, or the base with `TARGET_POINTER`. At both,
`src/r22/input.c` judges each `Action`, and with the extension each pointer record, by the
rules of revision 20. One state serves the connection, because those sequences run across
all outputs. A record also ends the session if it names an allocation or a candidate that
never existed, a held allocation with another output, or hover on a second output before the
first was left. Input for an allocation that has ended can cross and is answered.
`sf_r22_pixels_answer` and `sf_r22_pixels_ack` wait only for room in the queue. If Session
refuses an ack, the session ends. `src/tests/shell_r22_input.tsv` is shared with the Rust
SDK.

The session refuses every other submission and ends on any other event.

`examples/bars` is the program of the fixed trial: a bar of 24 pixels on every output and
one popout. `make OUTPUT_BAR=1 bars` builds `sophia-bars-c` and, with `TARGET_POINTER`,
`sophia-bars-pointer-c`. Neither takes arguments. They draw only after a grant or an input.
`src/tests/r22_bars_test.c` plays a scripted Session against them, and
`src/tests/shell_r22_bars.tsv` holds the pictures, shared with the Rust SDK.
`src/tests/r22_change_test.c` plays the sequence of changing outputs: output 2 comes, goes
with its popout, comes back, goes while its source is lent, comes back and is rescaled.
It also cancels the loan of a bar that stays bound. The bar keeps its last picture, offers
the same one once more, and after a second cancellation waits for the next click on it.
If Session cancels the frame instead, the bar keeps the picture for its next click.
If Session cancels the frame that takes a popout away, as at a lock, the bar tries again after
1000 ms, or once sooner after a click on it, as revision 20 sets it.

`src/r22/allocation.c` holds the codecs of `AllocationRequest` and
`AllocationResult` with `binding_generation`, 176 and 208 bytes with the
envelope. `src/tests/shell_r22_allocations.tsv` is shared with the Rust SDK. Each layer has its
own faults:

- The codec refuses a wrong size, a zero binding generation, a nonzero
  `opening_event_id`, role 4 and everything the older layout refuses.
- A foreign grant and a generation that was never issued decode. Session judges
  them, with the grant first. The test holds this SDK's reading of the draft's
  six lines.

The draft settles three points of a request. No wire value changes:

- Lines 3 and 4 look up the output by id alone. Line 5 compares its generation.
- Session checks that the request id rises after the grant and before line 1. A
  rising id is used up, whatever is decided then.
- Operation 2 keeps the allocation id and raises its generation by one. If that
  cannot rise, the change is refused with Budget.

- Reasons 7, 8 and 12 are the only ones named for status 4. The codec accepts
  any reason up to 12 there, as it does at earlier revisions.

`src/r22/discovery.c` decodes `SP2D`, the record that a read of
`pixel-pull-v1` returns at revision 22: 40 bytes and 64 for each bar, popout or
overlay. `src/tests/shell_r22_discovery.tsv` is shared with the Rust SDK. The
decoder refuses:

- a wrong size, count or reserved word, and a zero identity,
  generation, width or height
- a source outside 1 to 3, role 3, and role 4 or a fifth row without
  `CONTENT_OVERLAY`
- an allocation id twice, two bars with one output, source or binding, a second
  popout or overlay, and either of these without the row of its parent bar

A zero connection, grant or channel is refused, also when there are no rows.

`src/r22/matching.c` compares a decoded `SP2D` with `Outputs`, `OutputBindings`
and the grants a client holds. It changes nothing and decides nothing. Each row
is held, not granted to us yet, of a newer binding, stale, retiring or a
mismatch. Only a held row may be used. Three reports stand beside the rows:

- whether `Outputs` and `OutputBindings` have the same facts and agree
- held grants that have no row
- Bound bindings that have no bar yet, which is no mismatch

`src/tests/shell_r22_matching.tsv` is shared with the Rust SDK. The draft does
not say what a client does with a held grant that has no row.

`src/r22/record.c` accepts or refuses one `SP2D` record as a whole, and only an
accepted record gives rows to use. It keeps what the matching said of each row.
`src/tests/shell_r22_records.tsv` is shared with the Rust SDK.

- A record that does not decode, is of another connection, grant or channel, has
  one mismatched row of any role, or names a source above `max_bar_sources` is
  refused. Its good rows cannot be used either. A newer row with such a source
  counts too.
- Newer, ungranted, stale and retiring rows come from reads at different times.
  They refuse nothing and cannot be used. Held rows beside them can.
- The caller judges the record again after each new `Outputs`, `OutputBindings`,
  grant and end. A refused record stays refused. Another read replaces it, and a
  read that fails leaves nothing of the record before.
- A pixel loan starts only from a row of a judged record, for the same connection
  and number of sources. A refusal uses no loan number and no resource id.

`src/r22/client.c` joins `Outputs`, `OutputBindings`, the grants and the last
`SP2D` record of one connection, from the bytes that were read. It follows the
rulings for the private trial, which the draft does not contain yet. Five tables
are shared with the Rust SDK: `shell_r22_joined.tsv`, `shell_r22_client.tsv`,
`shell_r22_identity.tsv`, `shell_r22_identity_more.tsv` and `shell_r22_held.tsv`
in `src/tests/`.

- A proven contradiction ends the client for good: a refused `SP2D` record, two
  files that disagree under the same facts, a file or grant that is malformed or of
  another connection or grant, a publication that goes back, or a grant that breaks
  the draft's rules for ids, generations and bindings.
- `Outputs` with the same facts must list the same outputs with the same generation,
  size and scale. Their order and the transaction number do not count.
- Different facts are a race. While they differ, or while an announcement is newer
  than the file that was read, no new bar and no change of an allocation may be
  asked for. Offers on held bars, their settlement and releases go on. A file that
  was opened before the newer announcement is still valid.
- A binding generation has one source, one output and one output generation for
  life, also when no grant is held. A Retiring row keeps them while `Outputs` moves
  ahead. A generation that has retired never returns. It has retired when it is not
  above the highest in an earlier file and the last file does not list it, even if
  the client never saw it. Files and generations can be skipped.
- It keeps the last file, the highest generation and the newest binding seen on each
  source. An older identity is forgotten, and so is one that only an ended grant
  named. `SP2D` has no revision, so an older generation in it proves nothing.
- It holds one bar on an output, at most `max_bar_sources` bars, one popout, and one
  overlay if `CONTENT_OVERLAY` was selected and `max_overlays` is 1. That is four
  allocations, or five with an overlay. A lower `max_allocations_total` or
  `max_allocations_per_output` counts too, and both include the overlay. A grant
  beyond any of these ends the client.
- A change counts once. Only a release or an invalidation that names the held
  generation makes room. One that names another generation ends the client.
- `a-sixth-live-allocation` in `shell_r22_identity_more.tsv` is older than this bound.
  It held two popouts and ended only at the sixth allocation. The bytes are kept. The
  test checks its answers up to the third grant, and that the fourth, the second
  popout, now ends the client for good.
- It sets no time limit, sends nothing and closes nothing. After the end the caller
  closes the connection, and does not reuse a source whose loan had not ended.

Choosing which bar goes first is left to the caller.

`src/r22/frame.c` holds the codecs of `FrameStreamOpen`, `FrameStreamClose`,
`FrameStreamOpened`, `FrameStreamClosed`, `FrameCommit` and `FrameOutcome`. Their
layouts do not change. The field named `facts_generation` now carries the binding
generation, which the codecs take and return on its own. In the record that field
stays 0, and encoding refuses any other value, so the generation of `Outputs`
cannot be sent by mistake. `src/tests/shell_r22_frames.tsv` is shared with the
Rust SDK.

- A zero binding is refused. A retired generation and one that was never issued
  decode, because Session judges them. The test holds this SDK's reading of that.
- When an output is bound again to the same source, only the binding generation
  need differ. The table has such a pair for each record.
- A commit is a bar, or a bar and its popout. An overlay or an embedded image is
  refused. `FrameRefused` names no binding and keeps the older codec.

`src/r22/loans.c` holds the codecs of `SP1O`, `SP1Q` and `SP1R` and the state of
one pixel loan for each of up to three bars. `SP1O` keeps its layout, but its
topology field carries the binding generation. The replies name neither binding
nor source, so they are matched by loan number, resource and generation. The
records are in `src/tests/shell_r22_loan_records.tsv` and the scripted loans in
`src/tests/shell_r22_loans.tsv`, both shared with the Rust SDK.

- A source can be bound to another output while the last replies for the old one
  are still unread. Each loan keeps the row it was offered with, and that is what
  its result names. The source can be painted again only after `SP1R` and the
  write reply.
- A source takes another binding only after `ResourceReleased` for every picture
  that Session accepted from it. Other sources go on.
- A resource id belongs to the source that first had it accepted. Each accepted
  offer uses the next generation. A refused write uses none, but its loan number
  is not used again.
- After `ESTALE` the same allocation generation is not offered again.
- `max_resource_ids` counts each id once, when Session first accepts it.
  `max_live_resources` counts live pictures and open loans together. A refused
  write counts for neither.
- One `SP1O` write waits for its reply at a time. Every offer is for the whole
  image, and so is every `SP1Q`.
- Any reply that does not fit changes nothing and must end the connection.

Popout and overlay loans are refused: the draft does not say how their resource
ids follow a move to another output. No session calls this code.

## Shell revision 21 and admin version 2 drafts

The [shell draft](../spec/sophia-shell-r21.md) describes named openings
and keyboard input in a popout. The [admin draft](../spec/sophia-admin-files-v2.md)
describes requests for a named opening. Their layouts and golden tables
are included for review. This SDK implements neither draft. It does not
offer shell revision 21 or issue admin version 2 commands.

## Shell revision 20, selection, Limits, scenes and pointer records

The [revision 20 draft](../spec/sophia-shell-r20.md), its
[layout](../spec/sophia-shell-r20.kdl) and its golden tables
`spec/golden/sophia-shell-r20-*.tsv` are pinned copies. A private codec
in `src/shell_files/r20.h` is not installed.
It covers the four selections, the 296-byte Limits object and `TARGET_POINTER`:
target flags, the five pointer events, `PointerAck`, `Action` of kind 4, and what
a client keeps of hover, press, unacknowledged records and held actions. It also
covers the `FrameCommit` of a bar and its popout, with target flags and up to 128
targets. The tests use the selection and Limits tables, every field of the
pointer records in the layout, the target flags of every pointer row and the
scene rows without an overlay. No table row runs against a Session. Overlays have
no codec, and neither does a scene of three surfaces.

An ordinary build offers no revision 20, and no Sophia host accepts it.
`make TARGET_POINTER=1` builds a separate private library in
`build/target-pointer` whose panel session can offer exactly 0x70040781 at
revision 20. It cannot be installed. `src/r20/panel.h` has the calls: the offer,
a commit with 128 flagged targets, pointer records, `PointerAck` and the answer
to a held action. The session keeps the revision 19 records for everything else,
and ends on any other answer from the host. `make TARGET_POINTER=1
check-target-pointer` runs it against a scripted host, and the revision 19 panel
test in the same build. It has not run against a Session.
`build/target-pointer/sophia-slider-c` is the example panel with one slider that
takes the wheel and a drag, for a disposable desktop only. It prints each record
and ack.
