---
id: btvms1il
date: 2026-12-29
kind: investigation
status: investigated
tags: [investigation, session, rendering]
---
# When a native window stops sending pixels

## Common 9P intake on Crunch, 2026-12-30

The [stock userspace trial](nifmad90-which-pixel-storage-checks-pass-on-each-host.md#stock-userspace-intake-on-crunch) now exercises the authenticated window file,
including overlap with two SDK shell producers and another application.
The partial-byte trial below uses the earlier stream.

## Question

Can one window withhold the last byte of a pixel while a second window
on the same connection delivers a frame? The [ownership decision](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md)
requires Session to retain a readable image without further producer work.

## Finding

On Crunch, Session refused to publish the short frame. A second window
presented while the first waited. One nanosecond before the deadline,
the first lane still waited. At the deadline it closed. The second
window presented again at that same clock value, after Session handled
the expiry. The first window kept its previous image ID and every byte.

The CPU panel's `PanelReceiver` and the window fixture both use
`sophia_runtime::private_transfer::Receiver`. The fixture in
`crates/sophia-session/tests/support/application_receiver.rs` takes
the surface, grant, Engine instance and budget from `ApplicationImages`.
Each window has two charged destinations and one nonblocking stream.
A turn reads at most 64 KiB. The application supplies no display storage.

The tests in `crates/sophia-session/tests/support/application_transfer.rs`
use 9P Create, Configure and the channel handshake. The window export
checks the connection, grant, channel and delivered Configure before
receiving and again before publication. A revoked grant or retired
Configure stops even a complete frame. A reader retained across owner
shutdown keeps the image and its charge until the reader drops it.

The fixture supplies admission, the byte stream, backing receipt, queue
allowance, time and the decision to show an image in the Engine queue.
Offers are private calls. No public records, SDK pins or desktop settings
changed. There was no hardware presentation.

## Reproduction

Base `81b54b9980e766e0a4658c9d3040a63e16656f3e`, Git tree for `crates/`
`c8044406623f7c0923776bd143770157f63c54da` on both machines.
From the Sophia checkout on Linux run

```sh
cargo test -p sophia-session --features native-session --lib images::tests::transfer:: -- --include-ignored
cargo test -p sophia-runtime --lib panel_trial::
(cd tools/probes/t466 && sh check.sh "$HOME/dev/niltempus/tools/external-bar/common")
```

The shell controls include `interrupted_offer_never_publishes_a_partial_picture`
and `the_other_panel_draws_while_the_display_still_uses_the_first_image`.
The separate offline render peer was not used.

At 1920 × 1080, 2560 × 1440 and 3840 × 2160, the first two transfers
filled the two destinations. Frame three requested only a 64 × 64 patch
at (13, 9), or 16,384 bytes before framing. Skipping frame four forced
a whole receive on frame five. Every pixel matched, including a change
outside the reported patch. The separate snapshot and direct tests
passed all 30 software cases with the reference fill pinned in
`tools/probes/t466/README.md`.

Crunch logs are under `~/.local/state/sophia-mini-crunch/t533-window-81b54b998/`
in `transfers-moved.log`, `cargo-test-moved.log`, `check-final.log` and
`t466-software.log`. The mini keeps its logs and standalone manifest in
`~/.local/state/sophia-mini/t533/window-81b54b998/mac/`.
On macOS, `cargo test --locked -p sophia-9p-authority` passed 161 tests
with three ignored. The runtime test target pulls in Linux-only
`sophia-isb`. A separate harness importing
`crates/sophia-runtime/tests/support/private_transfer.rs` passed all 16
tests. These checks do not exercise the Linux Session on macOS.

## Resident window on Crunch, 2026-12-29

In `fc392a59aa82bc0813e97126094b754e67a57246` the private Session
fixture registered both destinations of a 9 × 5 window on Linux.
The receiver used the configured surface and the window grant's
budget. The fixture disabled descriptor passing before handing the
other socket to the test producer. A registration failure ends setup.

With two readers of frame one, the owner presented frame two.
Dropping one reader left frame three busy and the wake descriptor
quiet. Dropping the last reader on another thread notified the owner.
The test then retried frame three successfully. A reader retained
through shutdown kept all 180 bytes readable. After the disposal
worker drained, the grant and launch account still paid for that
image. The charge was 8,192 bytes on this host. The check takes the
larger of the accounting floor and the native mapping extent.

A fresh owner under the same launch account could not fund a
replacement while that reader lived. It still failed with one byte
withheld after the reader dropped. Restoring that byte admitted the
new grant, which displayed a different picture. After disposal the
account returned to zero. Run this test alone on Crunch.

```sh
cargo-slot sophia cargo test --locked --offline -p sophia-session --features experimental-resident-transfer,experimental-native-frame-transaction --lib -- resident_window_holds --ignored --test-threads=1
```

The [joined shell checks](7f77hzg1-which-shell-transfers-a-private-session-can-settle.md#pixel-listener-and-window-checks-on-crunch-2026-12-29)
used these destinations with a stalled window. Application admission,
the socket pair, offers and presentation decisions remain fixture
inputs. The wake test retries manually. The launched application
dispatcher still selects the existing ring. A public transfer grant,
SDK records and a bounded host channel remain open.

## Publication after authenticated dispatch on Crunch

On 2026-12-29 three protected recipe clients logged in over 9P,
created a window, read its Configure and joined the real image
channel. The [dispatch test](../../../crates/sophia-session/tests/support/dispatch_transfer.rs)
adopts the application through the existing role owner. It drives
the connection's poll loop itself to hold a completed transfer before
publication. It checks the applied admission through
`check_side_channel`, the channel's actual pixel grant, the window
surface and the delivered Configure serial. Each launch has a fresh
connection and one receiver for both frames.

All three runs put frame 1 on the Engine queue and kept a reader.
Each received the last byte of frame 2 before the final decision.
The four Configures had the same dimensions.

| Change before publication | Result |
| --- | --- |
| None, serial 4 still live | The queue advanced to frame 2 with the expected pixels. |
| Serial 4 replaced serial 3 while serial 2 was still unanswered | The login and serial 4 still passed. The completed reply to serial 3 failed. |
| The recipe owner revoked the grant after receipt against serial 4 | The window still reported serial 4, but the live login check returned `ESTALE`. |

Neither refused image reached the queue. All three readers kept
frame 1 intact and every launch account returned to zero. A second
Create on a distinct surface followed the fourth acknowledgment.
The worker observed the peer's exit handle still quiet after each
decision. The child then exited and Session reclaimed the launch.

Run on Linux with the native Session dependencies and Bubblewrap.
The outer test launches the ignored child three times. A run with
zero selected tests gives no evidence.

```sh
cargo-slot sophia cargo test --locked --offline -p sophia-session --features native-session --lib a_completed_transfer_cannot_outlive_its_recipe_or_configure -- --nocapture
```

See `source461/admit461/precise.log` under the [evidence directory](nifmad90-which-pixel-storage-checks-pass-on-each-host.md#evidence).
The test supplies the host grant template, the 9 by 5 images, offers
and presentation. A local byte cursor feeds the private receiver.
The test performs the publication checks on the serving thread.
The ordinary application dispatcher still uses the ring. Neither the
[guest driver](nifmad90-which-pixel-storage-checks-pass-on-each-host.md#protected-copy-slots-in-a-linux-guest)
nor an SDK transfer producer ran in this test.

## Application dispatch through a fixed slot

On 2026-12-29 the [guest test](../../../tools/probes/t461/README.md#application-dispatch-in-the-guest)
ran the publication controls above with the protected 9P client itself
supplying 1920 × 512 images. The test used the ordinary recipe startup,
Factotum registration, application owner and connection poll method.
It controlled the order of service and revocation. The grant template,
two full-frame offers, layout and display decisions came from the test.

The application read its window name, three channel epochs and Configure
serial over 9P. Before each copy it compared those values, frame and next
offset against the test owner's permit. The owner consulted the live
admission, grant, surface and Configure before issuing each permit and
again before publication. A separate test socket delivered the writer
and the permits. No descriptor or new record travelled over 9P.

Each complete transfer took 61 turns. The last turn carried 16 bytes
because the first included the private header. The queue selected
frame 1 in all four launches. Its original reader kept every pixel.
Only the first launch selected a second frame.

| Second transfer | Result at the Engine queue |
| --- | --- |
| Live serial 4 | Frame 2 matched the producer pattern throughout the image. |
| Complete on serial 3, then serial 4 at the same size | Serial 3 no longer qualified. Frame 1 stayed current. |
| Complete on serial 4, then recipe revoked | The serial still qualified. The live admission check returned `ESTALE`. |
| Recipe revoked with the first copy in progress | Closing the receiver cancelled the claim. Retirement failed while the claim was held. The resumed client saw `ECANCELED` and the owner delivered no bytes. |

The peer exit handle was still quiet at each verdict. A fixture marker
ordered local submission and the pending 9P read before teardown. It
proved neither the server's receipt of that read nor final file release.
The owner checked child test success, supervised exit, the empty leaf and
[writer retirement](nifmad90-which-pixel-storage-checks-pass-on-each-host.md#accounting-for-the-joined-guest)
separately. The first development run delivered the current frames but
lost the child test output during exit. Keeping the output socket open
through reap and ordering the last read resolved that failure.

## Progress on the application worker

On 2026-12-29 two fresh boots of the [diskless guest](../../../tools/probes/t461/README.md#application-dispatch-in-the-guest)
ran six protected applications each. The first three repeated the
current, superseded and revoked cases above. This time Session ran
`serve_application`, accepted the connections and polled them on its
ordinary workers. The guest adapter attached to the connection with
the image channel. Each visit could consume one 64 KiB chunk at most.

The fourth client delivered frame one and the first 65,536 bytes of
frame two, including the 16-byte header. The driver held the next
submission in `COPYING`. Two checks ran inside that interval.

1. A new connection to the same listener completed 9P2000.L version
   negotiation. It received no image channel. This checks service on
   the same worker through the version reply only.
2. A fifth application logged in, supplied two complete frames and
   retired. The Engine queue selected both frames in order. This
   application had its own recipe fixture, worker and Engine instance.
   The two applications shared the slot pool and parent account.

The fourth client still held the copy. The owner revoked the grant
before the deadline. The late copy returned `ECANCELED`. The client
kept frame one. The sixth client stopped after the same prefix and
kept its writer open. The owner closed the empty lane on the first
visit at or after the original two-second deadline. The two runs took
99 visits each during the wait. The owner confirmed closure 10,441
and 14,110 microseconds after expiry. Only then did the child submit
the suffix. It received `ECANCELED`.

Each boot yielded ten complete transfers and eight queue selections.
The owner refused reuse of frame one's destination for a third frame
while a reader held it. Every original reader survived application
exit and writer retirement with its bytes intact. See [the charges and
readiness checks](nifmad90-which-pixel-storage-checks-pass-on-each-host.md#two-active-applications).

The guest supplies the offers, turn permits and display decisions.
The primary parks before ordered revocation and drops its poll
interests. At removal the test checks the stale login while it can
still inspect the Configure. This leaves spontaneous revocation,
two authenticated draws on a single worker, physical scanout and
the public protocol unproved.

## Current resumption

For [t461](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461),
keep these controls when testing a deployable carrier. Require an
enforced bound for refused entries, aliases in transit, wakeups and
deferred cleanup before assigning a capability.

For [t466](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t466),
use the request, receive and publication steps in `check_repair` for the
transfer candidate. Match the reference fill and cadence to the snapshot
and direct cases. Measure producer, kernel, receiver, repair and display
costs separately. The supplied clock here cannot measure latency.

For [t444](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t444),
apply the [four evidence rules](../plans/xzv9dytc-keep-display-pixels-in-session-owned-storage.md#evidence-before-enabling-a-host)
to real backing and channel accounting on each host. Public negotiation,
C and Rust vectors and independent host qualification remain open.
The [current pixel contract](../../sophia-shared-pixel-memory.md) still applies.
