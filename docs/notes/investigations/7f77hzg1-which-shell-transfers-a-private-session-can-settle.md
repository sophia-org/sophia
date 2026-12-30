---
id: 7f77hzg1
date: 2026-12-29
kind: investigation
status: investigated
tags: [investigation, rendering, session]
---
# Which shell transfers a private Session can settle

## A retained bar and one popout, 2026-12-30

The [paired profile](../../sophia-shell-pull-v1.md#a-bar-with-one-popout)
keeps one launch, 9P connection, source file and outstanding loan. The
helper can write one of four destinations. A bar tick needs no new
popout pixels. Closing the child uses a bar-only commit and the last
presented child resource. Removing the allocation stops new work for
that child without losing the identity needed to retire its picture.

Sophia `655147ed6` ran in a disposable Linux 6.18.71 guest with a
1920 × 1080 virtual output, CPU lock renderer and supplied authentication.
The producer was built from `2f1274364` with the Rust SDK sources later
signed as `df5a3ce8`. The C adapter at `0a3bbc2f` passed its separate
paired-file tests. The guest used the Rust producer.

The first two runs missed click targets. In the third, 10 calendar
openings at 340 × 280 and 10 control-center openings at 340 × 352
alternated on one bar process and connection. There were 97 bar and 33
child copy requests with 130 acceptances. Eighteen outside clicks and
two locks withdrew all 20 allocations. Both covers lasted about 14.7 s.
The same bar continued after each unlock. The helper census contained
two processes for the bar and launcher together. Both shell processes
reported failure after frontend shutdown started. Session exited zero
and the groups drained. This checks virtual presentation and lifecycle.
Hardware pixels and graceful component shutdown remain unproved.

The journal and replay checks are in `source461/surface8/guest/trial3`
on Crunch. The SHA-256 of `guest/receipt.sha256` is
`ec352dfda7b3758415d29bfa6f0b84365539da46f1869818395309335768a7e5`.

### Volume and clock updates

With two virtual audio sinks, a six-second sweep of 60 changes gave
60 child copy requests and 65 bar requests. The guest recorded 125
completed presentations over that interval. The control center and
volume views both reflected level changes. We observed the selected
device rows change in both directions with unequal levels and with
both devices set to 80%. These are virtual output checks.

An earlier default-device switch changed the audio server's state
without an observed child update. That run lacked an independent
measurement of the other sink's initial level. Repeating the order
with measured levels did not reproduce the missed update. Keep
`source461/surface8/volume/vol2` as an unresolved observation.
In the audio runs, the guest supervisor also had to reap an adopted
process after Session exited. The groups drained after cleanup.
The clean shutdown assertion from the first guest does not pass on
that evidence alone.

### Queue deadline and dismissal controls

A later test held both bar pictures while the producer offered a third.
With only the helper fd in the wait calculation, Session failed the
one-nanosecond-before-expiry check. The helper had no job to finish.
The owner now includes the waiting offer's deadline, without subscribing
to the helper until it issues the request. The test observes no request,
a cancelled status and source return at expiry, unchanged held bytes,
and successful reuse after releasing a reader. A companion test withdraws
a child before discovery, before issue and after issue. It checks the
same open fid, absence of a child lease and continued bar service.

To repeat these two controls, compile the runtime library tests with
`native-pixel-pull`. In a disposable Linux root with the matching
`/usr/bin/sophia-intake` and sufficient locked memory, run the test
binary with `--ignored --test-threads=1 pull_mixed::paired`.
Both passed on Linux. The one-target mixed test still settled 960
attempts, including 80 pre-request cancellations, and retained the
source debit when the writer receipt was lost.

## Cancelling a retained scene under the lock cover, 2026-12-30

On Crunch the installed bar lost its connection 5.602 s after the
lock covered the output. The journal recorded a wire error. Two
disposable lock cycles with the installed programs reproduced the exit
and replacement. The first exit reported a resource retirement timeout.

Two independent waits explained the failure.

1. The bar had lent an image, received acceptance and the source return,
   then named that resource in a retained commit. Cancelling the scene
   left the resource accepted. Only an image carried in the commit
   receives automatic retirement on cancellation. The bar must retire
   the unused image explicitly and keep its previous picture.
2. With only that client fix, the next offer timed out in the guest.
   The receiver tried to reclaim the older destination, still held by
   the displayed picture. The newer destination had already been
   released. Waiting for the displayed picture to retire prevented the
   very replacement that would let the reader drop.

The Runtime test
`cancelled_successors_reuse_only_the_released_panel_destination`
returned `Busy` before the fix. On Linux it now exercises three
successive retirements with the first picture held. It checks refusal
before the last reader drops and again before the release enters the
journal. It then checks the actual destination address, whole repair
for partial damage, stable budget and unchanged displayed bytes.
Only the panel store can authorize this reuse. A window retains its
latest picture even during a gap between readers.

With Sophia `1f5c5499f` and the isolated client fix `94b4e32f`, two
fresh stock Linux guests each completed two lock cycles of about
14.7 seconds. The bar and launcher kept their respective processes
and grants within each boot. The bar had 15 then 14 admissions during
each pair of covers, with no recorded shell frame binding or
presentation under the cover. All four unlocks had further completed
frames and an edited launcher opening. Each boot recorded 52 bar
and four launcher requests with matching admissions. Both components
reported failed exits after frontend shutdown began. Session exited
zero and the groups drained.

Crunch evidence is under `source461/lock8` in the retained t461
experiment directory. Compare `stock2`, `lomonly2`, `joined2` and
`joined3` with `joined-status.txt` and `joined.sha256`. The two
successful boots have 42 completed bar bindings after unlock in
Session. One client line for generation 20 in `joined3` is incomplete.
The first combined attempt `joined1` refused an unsupported optional WM launch flag before
startup. The successful runs used the default Bubblewrap launch.
They used a development bar binary, release Session binary, virtual
display, CPU lock renderer and a guest authentication fixture.
The result covers recovery in these guests. Physical login, visibility
and graceful shell shutdown remain separate checks for
[t461](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461).

## Common 9P intake on Crunch, 2026-12-30

The [stock userspace trial](nifmad90-which-pixel-storage-checks-pass-on-each-host.md#stock-userspace-intake-on-crunch) covers the common window and shell 9P
records, both SDK producers, retained transactions, producer death and
source limits. Keep the stream results below as historical controls.

## Large panel and queue lifetime on Crunch, 2026-12-29

A [disposable launch with a higher lock limit](nifmad90-which-pixel-storage-checks-pass-on-each-host.md#resident-panel-replacement-on-crunch)
completed the 120-frame resident check at 1920 × 512 and the replacement
test through the last reader. The [two-message queue experiment](nifmad90-which-pixel-storage-checks-pass-on-each-host.md#two-message-queues-on-crunch)
left simultaneous sends and the last writer outside Session's accounting.
Keep the private test path separate from host admission.

## Pixel listener and window checks on Crunch, 2026-12-29

At `35e4516b4`, a peer could connect to `pixel-v1.sock` before Session
had charged the panel budget. The regression test observed no debit for
the pending connection. In `fc392a59aa82bc0813e97126094b754e67a57246`,
Session reserves one queue allowance before binding the socket. The
listener closes on the first accept. The same reservation follows the
socket through the identity check, setup and teardown. Session checks
the amount and the accounts before reserving two images per target.

On Crunch the supplied allowance was 131,072 bytes and the resident
allowance was 212,992 bytes. Tests checked the debit independently before
the first allocation. They cancelled one attempt with a connected peer
and joined another with room for exactly the queue and two images.
A separate 777-byte reservation survived both attempts. Killing a
producer left exactly one image charged through its last reader.

Session refused to bind when the budget fell one byte short. A second
bind preserved the existing path. A second nonblocking connection
returned `EAGAIN` while the first was queued. Session refused EOF and
bytes already present at accept. An admitted child submitted a real
9P allocation while its parent held the pixel socket. Session refused
the different PID, removed the path and returned the reservation.
The older `SOPHIA_PANEL_HELLO` test now leaves the sibling socket
free for the foreign process. That test stayed disabled because this
Rust SDK lacks the separate peer it expects.

The [same SDK revisions](#revision-18-on-crunch-2026-12-29) passed
both joined tests in both builds, eight cases in all. The application
withheld the last byte of frame two through both panel presentations
and the release of the first panel image. The window kept frame one
through expiry. The resident build now uses [registered window destinations](btvms1il-when-a-native-window-stops-sending-pixels.md#resident-window-on-crunch-2026-12-29)
alongside the panel. The fixtures still supply admission, the window
clock and the display callbacks.

This fixes the timing of the debit. The [Linux queue counterexample](nifmad90-which-pixel-storage-checks-pass-on-each-host.md)
still applies. A sender queued 507,904 bytes against a receiver
allowance of 212,992. Backlog limits connections. The check at accept
only observes the queue at that instant. Neither establishes a bound
on aggregate kernel memory or scheduling delay. Host admission stays
closed.

The supplied and resident Runtime suites passed 358 and 373 tests
respectively. Session passed 11 and 12 focused tests before running
the two external SDK cases separately for each language.
With test support disabled, both Runtime builds refused both profiles
with `UnsupportedRevision`. Neither created a pixel listener or reserved
epoch bytes. The private queue and window checks change no SDK pin.
The default workspace run passed 7,413 tests with 133 ignored.
`cargo xtask check` passed on Crunch. See `host-default-final.log`
and `host-gate.log`.

Use the [revision 18 commands](#repeating-revision-18) below.
`host-red.log` captures the original failure. `host-rt-*.log`,
`host-joined-*.log`, `host-final-*.log` and `host-window.log`
record the focused runs. `host-admission*.log` records the four
non-test refusals. The two machines keep the same
`host-proof.sha256` in the evidence directories below.

## Revision 18 on Crunch, 2026-12-29

The [transfer profile](../../sophia-shell-transfer-v1.md) and
[retained frames](../../sophia-shell-transfer-frames-v1.md) now have a
joined Session test. The two SDKs use independent codecs. The owner and
each child must select the same profile. Neither the ordinary owner nor
an installed Session with experimental features can grant the test path.
The revision 17 sheet and revision 13 owned-ring negotiation stay separate.

| Private tree | Signed revision |
| --- | --- |
| Sophia transfer contract | `d888030ccdf443dffd9d3d8b29843229cb7b08c3` |
| Sophia frame supplement | `fe8664e383cab950f199212535ed4488cb630150` |
| Sophia owner and tests | `fdf0ee01ff4d9cc8e4ea011d6c88ef9c65992250` |
| C SDK | `bc527a8f16d04064759cbf575c82d58fe3daaa2b` |
| Rust SDK | `6bb8732545aca571ef852291300e00b9d45acdff` |

Each SDK pins both sets of contract text, KDL and golden bytes. The
transfer-only handshake requires `0x08000781`. The retained profile adds
bit 18 and requires `0x08040781`. Each welcome adds only bit 1. Single-bit
changes fail. The retained receiver accepts four request layouts from
the frame corpus and refuses both embedded ring offers. The transfer-only
receiver refuses all six. Revision 16 and its PT3 offers have no fallback.

| Producer | Storage | Partial window | Stalled revision 10 | Busy revision 10 | Retained scenes |
| --- | --- | ---: | ---: | ---: | ---: |
| C | Supplied | 120 | 200 | 50 | 2 |
| Rust | Supplied | 120 | 200 | 50 | 2 |
| C | Resident | 120 | 200 | 50 | 2 |
| Rust | Resident | 120 | 200 | 50 | 2 |

The first three counts are accepted full frames of 1920 × 24 with pixels
checked. The last column is a separate two-scene test. Each child holds
an accepted destination after source release. It opens a stream and
commits that destination. It then commits a replacement with a predecessor
retirement. Session verifies the pixels and supplies Prepared and Presented
callbacks. A reader holds the first image through the second presentation.
The peer requires the second terminal before the predecessor return and
waits for both that return and explicit stream closure. The current image
remains with Session until disconnect. A separate 9P peer receives a failed
second terminal. After dropping the test readers, Session can still acquire
the first resource and verify every pixel.

Two controls found mismatches in the initial peers. C accepted a missing
second credit. Rust accepted zero work-area or window-manager generation.
Both now require nonzero generations and renewed credit on both successful
terminals in this two-frame case. Both require zero credit on Prepared.

The Runtime tests also matched the revision 10 pixels for the 1920 × 24
bar in both builds and the 1920 × 512 bar in the supplied build. The
larger resident pair exceeds the existing lock allowance. The 60 Hz
and burst CPU comparisons for revision 18 remain unmeasured. A separate
caller linked the non-test Runtime library built with both experimental
features and no test support. Both entry points returned
`UnsupportedRevision` before creating a pixel listener or reserving bytes.

The tests supply authority, allocation and display completions. They cover
one target, equal launch epochs, full frames and the base frame profile.
They do not establish general desktop parity, a public application path,
physical presentation or a CPU or latency result. No host has all four
guarantees. Revision 10 removal remains gated.

### Repeating revision 18

Build the C peer with `make check-st1` in the C SDK. In the Rust SDK use
`cargo-slot sophia-desktop-sdk-rs cargo build --offline --locked -p sophia-shell-client --features experimental-panel-st1 --example private-panel-st1`.
Set `SOPHIA_PRIVATE_PANEL_PEER` to the absolute path of `build/st1-peer`
or `private-panel-st1` and repeat for the other producer. The Session
test supplies `--frames` only for the retained case.

```sh
for storage in experimental-panel-transfer experimental-resident-transfer
do
  features="$storage,experimental-native-frame-transaction"
  cargo-slot sophia cargo test --locked --offline -p sophia-runtime --features "$features" --lib
  cargo-slot sophia cargo test --locked --offline -p sophia-session --features "$features" --lib -- shell_component_connections::panel::tests --test-threads=1
  cargo-slot sophia cargo test --locked --offline -p sophia-session --features "$features" --lib -- --ignored sdk_retained_frames sdk_panel_with_window_and_neighbours --test-threads=1
done
```

On Crunch a resident Runtime run reported 20 failures and the first
workspace check reported 19. The fixture maps a failed destination
registration to `EOPNOTSUPP`. The same Runtime binary passed all 24
active panel cases on each of ten solo runs with three or six threads.
Running two copies concurrently failed in both processes on each of
three attempts. This isolates a conflict between simultaneous tests.
It does not establish which kernel limit caused it. Run one resident
test process at a time for conformance on this machine. Keep runtime
refusals and lock limits intact. A C portal check in the first SDK suite
failed at the child exit assertion. Three direct repeats and
both suites then passed without a source change. Its cause is unknown.

The directories below contain `frames-final-*.log` for the joined runs,
`frames-solo-*.log` and `frames-overlap-*.log` for the isolation controls,
`frames-admission.log` for the production refusal control and
`frames2-c.txt` and `frames2-rs.txt` for peer checks and digests.

## Earlier revision 16 result

On Crunch, two independent Linux producers sent full frames to the
[private CPU panel](../plans/xzv9dytc-keep-display-pixels-in-session-owned-storage.md#private-linux-rehearsal).
The panel progressed beside a window that withheld one byte. In the
reverse test the window progressed while the panel withheld one byte.
These tests use Session owners with supplied authority. No installed
session or physical display took part.

The [shell migration](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461)
at that point needed a distinct transfer contract and a qualified host. The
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

## Repeat the historical revision 16 build on Linux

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
