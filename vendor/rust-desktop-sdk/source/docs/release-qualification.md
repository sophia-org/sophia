# Desktop SDK qualification

## Private ring replacement checks

A fresh request can make one smaller attempt on a matching pre-grant
budget refusal. Use two slots at the exact configured size only if this
reduces capacity or the effective slot count. Continue on the old ring
until the new Ready. Order all events for a window, even after switching
rings. Only a confirmed return makes memory eligible for reuse on the
same connection. Preserve the source geometry and slot generations.
The active ring supplies the window's latest frame and receipt numbers.

Use `replace_by` once the replacement is ready. Route both rings'
records through `receipt_pair` until the earlier ring has no receipts
left. After `Writer::finish_return`, keep the old receipt state and
the returned mapping separately. A successful `claim` moves the mapping
into the claim. A local validation error leaves it in the original
token. Drop all state on channel loss.

The receipt transcripts exercise the SDK's part on external storage.
The two Linux joined tests use separate issuer and producer processes.
They do not enable this policy in a normal launch or qualify a host.

## Native windows in the draft application client

The launch owner gives `login` fresh role and relay streams. After login,
`Client::from_login` takes the authenticated role and returns the relay.
Poll with a budget and drain `Client::take` to None. Each result owns its
data. On loss or a malformed reply, drop the client and its pipeline.
Explicit cancellation also closes the stream.

The client opens `app-v1`, `keymap` and each window's `events` and `label`.
It allows one pending Create. A Retired answer for another window cannot
settle it. Read app-v1 while writing Retire. Acknowledge each transition
after handling it. Motion, scroll and End take no Ack. Read keymap data
in chunks of up to 1,024 bytes under the generation returned by the header.
On a stale generation, pin again. The caller orders events, interprets the
keymap, chooses deadlines and decides whether to retry a refusal. A fresh
connection starts a fresh login and replays nothing.

A window may retire while the client opens its events or label file.
If the walk ends at a directory, `ResultData::PartialWalk` gives the number of
directories reached. There is no new fid to clunk and no wire error
number. Other windows keep their state. A file where the walk requires
a directory remains a protocol error.

Both SDKs check the same 397 literal rows and use independent scripted
9P peers. These tests supply an admitted root. The separate Linux
`application_peer` launch fixture expects two NoPixelPath refusals.
Live admission and cross-host parity need separate results. The launch
fixture stops at refusal. It sends no pixels.

Build the separate colour test with
`cargo build --locked -p sophia-application-client --example application_colour_peer`.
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

`Grant::request_growth` is an optional alternative to asking for the exact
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
for outstanding releases and calls `resume_answered` to draw at the
last size Session accepted. A pending presentation still belongs to its
original frame. If an intervening draw overwrote the slot, repaint the full
image. The spent generation stays spent. If no size has been accepted,
wait for the next Configure. A refusal alone causes no redraw.

The Rust example drives `Growth` alongside input and frame replies.
It waits for the last release before replacing the writer. On Ready it
discards the old ring and fills the whole new image. A late Presented
still belongs to its original frame. Discard frees no source charge on
this host. The wire format and host permissions stay the same.
### Reporting application damage

`Producer::draw_with_damage` and `Writer::draw_with_damage`
take a rectangle in buffer pixels. Supply a complete image on every draw.
Include every change since the last admitted offer. If admission is
uncertain, follow the existing custody rules. Send full damage until an
Outcome accepts a frame for the current Configure, even when the size
stays the same. An empty rectangle inside the image means no change.
The original draw calls continue to report full damage. Session decides
how much it can safely copy.

### Native colour window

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

Build the Rust example from the SDK root.

```sh
CARGO_PROFILE_RELEASE_STRIP=symbols cargo build --locked --release -p sophia-colour-rs
```

The example is a separate executable. Its Linux adapter takes ownership
of the launch descriptor and the source supplied by Session. The SDK
client library keeps its existing rules for unsafe code.

The optional Linux test runs a scripted owner. It checks growth through
1080p, refusal of a larger allocation and drawing again after shrinking.
The first command uses the Rust executable. Set `SOPHIA_COLOUR_RS_PEER`
to select a cross-built Rust executable. The second command selects C.

```sh
cargo test --locked --release -p sophia-colour-rs --test native -- --ignored
SOPHIA_COLOUR_PEER=/absolute/path/to/sophia-colour-c cargo test --locked --release -p sophia-colour-rs --test native -- --ignored
```

### First application frame

Open `pixel-channel-v1` read-only at the root. Open `pixel-ring-v1` and
`frames` for reading and writing under the window.
Use `Client::read` and `Client::write_pixel`. A successful read returns
`ResultData::Pixel` with the whole record.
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

On Linux, `Namespace::image_channel` takes the advertised role path and
the endpoint leaf from the authenticated Channel. The caller owns the
nonblocking SEQPACKET socket. Both lookups use the pinned namespace.
There is no inspection pairing on this socket.

The default request fits the first image. Use `Grant::request_max` to
reserve the channel slot ceiling for later sizes. The owner can refuse
either request. Use `reconfigure` for a newer Configure of the same
window that fits the allocation and channel limits. The callback receives
only the active BGRA bytes. Fill them all. The mapping, generations,
in-flight slots and outstanding presentations survive resize.

Only after a definitive `ESTALE` on a new Offer write for a retired
Configure can the caller use `not_admitted` for that exact slot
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

Only a trusted host adapter can establish the safety conditions of
`SessionSource::from_session`. Pass the handle to `Request::bind_source`.
Send RingMapped, then pass RingReady to `PendingWriter::ready` to get a
`Writer`. Dropping it releases the mapping. The separate `bind`, `mapped`
and `SlotView` path remains available for externally managed storage.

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

Use `sophia_application_client::pixels` on hosts with atomic 64-bit words.
A callback returning false gives `Error::Abandoned` and no Offer. Run
`cargo test --locked -p sophia-application-client --test pixels`.

### Application pixels, version 2

[Version 2](../spec/sophia-application-pixels-v2.md) is off by default.
The current Linux path reports zero proved guarantees. Only reviewed
installed builds of the colour client and `sophia-focus-demo` on the
Crunch Linux desktop can use the zero minimum. Every other launch is
ineligible, whatever the word says.

The byte codec preserves the full guarantee word, including zero.
Bits 5 through 63 are invalid. Version 1 still accepts only 15 and
31. The application producer applies `COOPERATIVE_MINIMUM` after
decoding, before the first mapping. For the two eligible programs its value is zero.
The client may use `Settings::accept_stall_and_session_loss_v2` only after an
explicit choice for this connection. This accepts that the desktop
can stall and the desktop session can end. Never choose it on a retry
or carry the choice across reconnects.

Session must check the installed build, the allowed desktop and the
grant independently. Neither the guarantee word nor Hello gives
permission. Existing descriptor ownership, mapping lifetime and exact
release rules still apply. The v2 setup uses the same SAW1 channel
body and sends a version 2 Hello before Create. Each ring family
checks its own v2 magic. The application file client defaults to v1.

To choose v2 call `Client::accept_stall_and_session_loss_v2` once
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

## Capability parity

The t333 capability-parity audit passed on 2026-10-17 against Rust
`10ab5bb0b84c4ea58f39a4107326a20cfb95fcaa`, C
`f7873a8409814442bb62a82ce955f3f0a1fff066` and Sophia `c3c388955`.
This document records that source state; adding it changes documentation only.
It supersedes earlier statements that the release-wide audit is pending.
It does not turn historical checkpoint results into current qualification.

Both SDKs provide the supported shell, WM, output, lock, administration,
metadata-broker and portal recipient/requester capabilities. The versioned
operation maps describe their APIs, ownership, errors, custody, retries,
cancellation, revocation and explicit recovery. Naming, allocation strategies
and convenience wrappers differ; applications need no private wire fallback.
C remains independently usable through foreign-language bindings without Rust.

| Evidence | Result and scope |
| --- | --- |
| Independent SDK suites | Full Rust workspace and C `make check` pass. Strict Rust protocol Clippy and the standalone shell allocation probe pass. |
| Native C binding | Nim requester smoke passes empty, one-byte and 64-KiB uploads using public headers and the native static libraries. This is a thin binding check, not a full Nim client for every role. |
| Shell | Both independent peers pass metadata/content startup, retained publications, explicit fetching, recovery and ACK control against the real export. Admission is supplied. |
| WM | Both peers pass profile/configuration/snapshot exchange and protected authentication with idle revocation. |
| Output and lock | Both pass real export exchange and protected revocation. Lock also passes unfinished-upload retirement and explicit replacement with a fresh epoch. |
| Administration | Five production scenarios pass per SDK, including service/process loss, replacement without replay, stale catalogs and foreign-namespace denial. |
| Broker | Supplied and protected admission gates pass per SDK; scripted peers cover all five request kinds and immutable retries. |
| Portal | All 22 protected recipient scenarios and thirteen requester lifecycle cases pass per SDK. |
| Sophia | Full `cargo xtask check` passes, including imported SDK checks, all-features tests, Clippy, independent conformance and existing archive/pixel checks. |

The authoritative audit and final adoption revisions are in Sophia's
`docs/notes/plans/9cd1ie0x-publish-independent-sophia-client-libraries.md`.
Logs and executable hashes are preserved on crunch under
`~/.local/state/sophia/t333-sdk-release-c3c388955/`. They include two corrected
test-invocation errors: an accidentally selected admin child helper and a WM
run without the cargo-slot environment. Neither is counted as a passing gate;
the corrected SDK runs pass.

The lock contract remains experimental. A portal requester whose End was
refused can retry explicitly or close, but cannot cancel that End while keeping
the connection alive. Disconnected EndIssued means unknown execution, never
Completed or Revoked. No SDK automatically reconnects or replays uncertain work.
These limits remain part of the public contract, not hidden fallback behavior.

Qualification is for Linux x86_64. Physical desktop acceptance, other platforms,
engine optimization and the remaining transport cost gates are separate.
Zero-allocation query tests do not prove a faster session or zero allocations
throughout the SDK. See the role maps, the Rust SDK's [platform notes](https://github.com/sophia-org/sophia-desktop-sdk-rs/blob/master/docs/platforms.md) and the C SDK's [coverage record](https://github.com/sophia-org/sophia-desktop-sdk-c/blob/master/docs/coverage.md) for narrower limits.
