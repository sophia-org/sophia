---
id: btvms1il
date: 2026-12-29
kind: investigation
status: investigated
tags: [investigation, session, rendering]
---
# When a native window stops sending pixels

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

## Current resumption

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
