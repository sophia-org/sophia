---
id: 7f77hzg1
date: 2026-12-29
kind: investigation
status: investigated
tags: [investigation, rendering, session]
---
# Which shell transfers a private Session can settle

## Result

On Crunch, two independent Linux producers sent full frames to the
[private CPU panel](../plans/xzv9dytc-keep-display-pixels-in-session-owned-storage.md#private-linux-rehearsal).
The panel progressed beside a window that withheld one byte. In the
reverse test the window progressed while the panel withheld one byte.
These tests use Session owners with supplied authority. No installed
session or physical display took part.

The [shell migration](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461)
still needs a public transfer contract and a qualified host. The
[allocation ledger](../../../protocol/sophia-shell-allocations.md)
reserves revision 14 and bit 23 for a mapped ring. [Section 9](../../sophia-shared-pixel-memory.md#9-versioning-and-negotiation)
excludes frame transactions from that revision. The [storage
decision](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md)
requires a distinct transfer capability and preserves the frozen fields.
An internal frame test cannot satisfy the public negotiation requirement.

## Sources and storage

Count one source per funded target. Two reusable destinations serve that
source. The registered slot keeps its account through replacement.
The private limits are 16 per component and 32 per Session. At two
destinations each, 32 sources use the 64 places in one release worker.
The actual CPU panel accepts one or two outputs. The 16 and 32 checks
reserve accounts directly. They do not exercise a desktop with 32 outputs.

The source tests cover a denied sibling, a reconnect and a reader held
through disconnect. The earlier fault injections detected both an early
refund and omission of the parent account.

In `abf3396b6` one 64 MiB private receiver account covers all attempts,
including retiring destinations and one queue allowance per channel.
It remains separate from the ordinary content store. Previously each
attempt started with a fresh 64 MiB. The resident build now shares one
release worker. A service pass or final account drop reports the first observed
worker failure for the pool. A fault after the last observation may
go unreported. Tests filled the last byte from
a second slot and refused one more byte after replacement. Killing a
producer left one content lease. The separate pool retained at least
one frame's worth of storage through final release.

The [host review](nifmad90-which-pixel-storage-checks-pass-on-each-host.md)
records a separate problem. Linux accepted 507,904 bytes with a receiver
allowance of 212,992. Charging that allowance cannot establish a kernel
queue bound. No host has evidence for all four properties.

## Private producers

Sophia `132b02ee1` pins the [profile](../../../crates/sophia-session/tests/support/private-panel-pt3.kdl)
and [four records](../../../crates/sophia-session/tests/support/private-panel-pt3.tsv).
C SDK `0c41a1c82d8f1ff79811525760ee77706e5894bc` and Rust SDK
`90d512f7d565a671c599bb5b5ec80f4eb068e790` check the same bytes.
The Session fixture varies only the assigned epochs and event positions
in those first-frame examples. Both private SDK branches are
`t461/private-panel`. The vendored pins stay unchanged.

Each child uses its own 9P connection and byte stream, one fixed
1920 × 24 bar and one source loan at a time. It negotiates the private
revision 16, reads discovery and sends full damage. It checks the
request, accepted status and producer release before reusing the
source. It retires the resource separately and waits for all destination
returns before exit. Neither release proves presentation.

| Peer and storage | Partial window | Stalled revision 10 neighbour | Busy revision 10 neighbour |
| --- | ---: | ---: | ---: |
| C, supplied | 120 | 200 | 50 |
| C, resident | 120 | 200 | 50 |
| Rust, supplied | 120 | 200 | 50 |
| Rust, resident | 120 | 200 | 50 |

Counts are accepted panel frames with pixels checked. An isolated C
producer changed byte 100,000 in frame 7. Both builds caught that
frame and exact offset. The separate
[window fixture](btvms1il-when-a-native-window-stops-sending-pixels.md)
uses 9P Create and Configure, supplied offers and time, and the Engine
queue. Its last accepted image stayed readable at expiry. In the
reverse test a private panel held back the last byte of frame 2 while
the window advanced through frame 20. The window then held back a byte
of frame 21 while the panel reached frame 22. The window expired and
kept frame 20. The panel drew frame 23. The harness alternates owners.
It does not establish fairness of an installed scheduler.

## Frame transactions

The internal `PanelFrameLane` joins a private upload to the existing
frame ledger. The test supplies response room, a live allocation,
clock values and presentation callbacks. It checks the destination
address through renderer submission. A failed journal write for
Presented holds the previous retirement and keeps the new image
private. Successful retry promotes the image and starts retirement.
The last reader and the release receipt still govern reuse.

Controls cover missing response space, a changed allocation, an unused
upload, an invalid final alpha byte, both deadlines, authority loss,
and a different store with the same IDs. Revocation returns the
original debit. Three controls failed on the first implementation.
A regressed clock stranded the upload, a revoked substitute could
cancel it and a retry could publish Presented into the wrong store.
The lane now binds both owners on the first accepted upload and checks
the pair through publication. Clock regression closes admission and
uses the last valid time to settle the failed copy. A blocked terminal
can still drain exactly once. The SDK producers do not send these internal
commits. The installed revision 13 transaction path remains separate.

## Comparison with the earlier workload

Commits `48d679a11`, `257a08994` and `deb8cf1fe` record the earlier
private replay beside the [revision 10 workload](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t448).
The supplied test checked 120 frames each at 1920 × 24 and 1920 × 512.
The resident test checked the smaller size. The larger pair exceeded
the host lock allowance. In 960 mixed attempts, 560 succeeded, 160
stale offers issued no request, 80 failed format, 80 expired and 80
cancelled before issue. The owner checked 800 statuses and producer
releases. A settled panel slept for 500 ms and woke for frame 13.
A producer killed after 20 accepted frames left one reader charged
while another component completed at least 200 more frames.

The supplied and resident builds differ in backing. The Session panel test
keeps one previous reader and the revision 10 neighbour test keeps two.
The totals establish neither matching CPU cost nor a latency threshold.
The [t466 decision](../milestones/oqwiva5r-keep-private-snapshots-and-defer-pixel-performance-qualification.md)
defers performance qualification.

## Cutover

On 2026-12-29 niltempus confirmed that Sophia has one user. Plan a
coordinated change of Session, the shell and both SDKs. No independent
client needs a compatibility period. The comparison build still needs
the revision 10 workload. Distinguish the new storage permissions at
negotiation and test the replacement for frame transactions before
[removing the old carrier](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t492).

## Repeat on Linux

In the C SDK run `make check-pt3`. In the Rust SDK run
`cargo-slot sophia-desktop-sdk-rs cargo build --locked --offline -p sophia-shell-client --features experimental-panel-pt3 --example private-panel-pt3`.
Use the absolute path of each executable in turn as
`SOPHIA_PRIVATE_PANEL_PEER`. From the Sophia development checkout run

```sh
cargo test --locked --offline -p sophia-runtime --features test-support,experimental-panel-transfer,experimental-native-frame-transaction --test shell_content_candidates
for feature in experimental-panel-transfer experimental-resident-transfer
do
  cargo test --locked --offline -p sophia-session --features "$feature" --lib -- shell_component_connections::panel::tests:: shell_source_limits_survive --test-threads=1
  cargo test --locked --offline -p sophia-session --features "$feature" --lib -- sdk_panel_with_window_and_neighbours --ignored --test-threads=1
done
```

Crunch keeps the logs under
`~/.local/state/sophia-mini-crunch/t444-t466-bc63bcfb5/source461/`.
Use `ct-joined-*.log` for the four runs with the shared budget,
`ct-incorrect-*.log` for the altered pixel and `ct-settle-red.log`
and `ct-settle-green3.log` for the retry and clock controls.
The Mini copy is under
`~/.local/state/sophia-mini/t444-t466-bc63bcfb5/source461/`.
