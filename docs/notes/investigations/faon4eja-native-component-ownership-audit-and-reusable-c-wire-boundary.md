---
id: faon4eja
date: 2026-09-17
kind: investigation
status: investigating
tags: [shell, native-components, protocol, validation]
---
# Native component ownership audit and reusable C wire boundary

## Current resumption

The [December decision](../decisions/f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md#three-component-decision-december-17)
sets the admission rules for all three roles and the exclusive descriptor
profile. The [two-client pressure test](#two-client-pressure-december-17)
complements the [retry and replacement checks](#retry-and-replacement-december-17).
The [placement and focus checks](#placement-and-focus-december-19)
now cover a late panel frame and a launcher that stops acknowledging
input. The [edge trial](#edge-provider-december-19) retains these
controls and exercises a fourth owner. A separate
[two-output guest](#edge-replacement-december-19) now starts an edge
beside the frame bar and launcher, then replaces it. The
[inside-edge check](#inside-edges-december-19) adds the dock and
exercises all four roles across output removal and return. The
[open launcher runs](#open-launcher-and-provider-recovery-december-19)
keep an application active and interrupt the dock and edge separately.
The [December 20 repeat](#placement-and-input-december-20) checks the
[t106 software exit](../plans/ptil1ejw-modular-native-shell-components-and-independent-launcher-critical-path.md#t106)
on the [accepted lifecycle candidate](../milestones/ri9ra3bi-defer-physical-hdmi-recovery-after-shell-software-checks.md).
The [edge review](#edge-admission-december-20) confirms admission and
replacement with the same four roles. The [conformance audit](#conformance-audit-december-20) covers
progress during both crashes and the remaining service measurements.

## Output status on December 24

The [output status file](../../sophia-output-files.md#status) at
`2541c65e4` pins the admitted process's epoch, selected mask and
unacknowledged journal occupancy. The pre-negotiation value is
`none`. The output API still needs a way to discover the offered
capabilities before negotiation.

The [C client](https://github.com/sophia-org/sophia-desktop-sdk-c/commit/64ef7f17d68dc78b1a22c1efa9e7897d014d7304)
and [Rust client](https://github.com/sophia-org/sophia-desktop-sdk-rs/commit/456a1c872cd6863bbcfedc9e363a385b6935809b)
each ran in a protected process against the production service. Both
read epoch 7 and the observe mask after acknowledging topology event 3.
Each saw zero unacknowledged records and bytes. Revocation ended the
connection and the admission count returned to zero. The test supplies
the topology. It does not exercise physical outputs or exhausted tags.

The two protected tests use adapted peers in `~/.local/state/t331/t257-output.DpwzFME3`
on Crunch, signed manifest prefix `0d026bb4fca1`. The official imports at
`62b5906c8` pin both signed revisions. At `d844f36ce` formatting and the
isolated workspace check passed with 896 successful summaries. A separate run supplied the external Rust
peer and passed all 19 output export tests with no skips. The
signed gate record is `~/.local/state/t331/t031-t257-gate.0Kgq3em8`, prefix `d99291fb5d1d`.

## Shell status on December 24

At `e46d3fb8e` the [shell status file](../../sophia-shell-files.md#status)
pins a view of one attach when opened. The file checks cover a read
across acknowledgement, reopen, revocation and a deferred event
that becomes readable only after publication.

The [C client](https://github.com/sophia-org/sophia-desktop-sdk-c/commit/f0ad47267e45226fcc6b29b883e7cec5b5176ce2)
and [Rust client](https://github.com/sophia-org/sophia-desktop-sdk-rs/commit/a9c054e5d266adfb5c85455a908a7c76396ee253)
read the file over the production transport before reporting ready.
Each ran as bar, launcher, dock, edge and descriptor, first at launch
and again after replacement. Both checked the connection epoch and
selected capabilities. The first Rust check failed because it compared
the result to the requested minimum. The descriptor required 1 and
negotiated 3. The corrected check compares with the welcome.

All four protected launch tests passed, along with 104 file tests,
38 wire tests and 11 journal tests. Crunch passed formatting and the
full workspace check with the network and devices hidden. The signed
record is `~/.local/state/t331/t257-shell.9G0ymbkA`, manifest prefix
`11dfd4dc8012`. These checks cover the shell portion of t257.

## Edge admission, December 20

The [t109 trial](../../sophia-shell-files.md#edge-provider-trial-t109)
met its software exit at `330941e9d`. The host ran 64 selected tests
with all features and repeated the exact edge offer test with default
features. Both protected SDK clients negotiated fresh grants after
replacement. The pinned C SDK at `444bdc45` passed its edge profile test.
Rust `3e6eb9e1` passed 175 client tests across four suites.

* [Configuration](../../../crates/sophia-config/tests/shell_components.rs)
  refused a second provider, conflicting reservations and direct GPU
  access. The [ring budget test](../../../crates/sophia-session/tests/support/component_ring_budget.rs)
  kept the frame bar and edge within 64 MiB. A retained ring blocked
  replacement until release.
* The [four peers](../../../crates/sophia-session/tests/support/component_reconnect/edge.rs)
  refused foreign resource use and stale targets. The bar progressed
  at the edge action limit. Losing one output preserved the other
  allocation. Replacing a stalled edge preserved launcher focus.
* Admission and work-area models explored 167,912 and 12,278 distinct
  states respectively. Five controls caught conflicting reservations,
  early release, lost dismissal, stale focus and focus given to the edge.

The [three guest runs](#placement-and-input-december-20) used the same
sources and SDKs. Replaying the signed evidence reproduced the results.
During the edge stall the two outputs received three and four panel
receipts respectively. Each received another before replacement.
These counts establish progress only. They do not measure latency,
qualify an installed provider or grant trusted prompt authority.
See `~/.local/state/t331/t109-close-GVUlbiqk/` on crunch.

## Placement and input, December 20

At `0e2e450d3` the [component checks](../../../tools/check_native_components.sh)
passed 23 initial cases and 62 cases on each of three fresh passes.
With devices hidden, 37 Engine tests and 1,332 Session library tests
passed. The library run skipped 83 opt-in or helper cases.
Both protected-process tests passed separately. The first filter also
ran their child directly, which failed without its parent's socket.
The repeat selected only the two parents.

The [two-peer tests](../../../crates/sophia-session/tests/support/component_reconnect/coordination.rs)
exercise unequal scale and a negative origin with simulated completions.
Removing the left launcher invalidated its target. Releasing over the
right panel did nothing, then a fresh click worked. The retained image
stayed charged until the last reader let go. With the input queues full,
Escape, outside dismissal and receipt expiry each restored fresh input
to the application. Revoking the stalled launcher preserved the panel's
reservation and let its submitted frame finish once.

Three fresh QEMU boots used the [same four roles](#repeating-the-four-roles-december-19)
with Sophia `e5132c4b9` and the pinned SDKs. The production sources,
manifests and SDKs matched `0e2e450d3`. Each boot started an application,
removed and restored a virtual output with the launcher open, then
dismissed a new opening with Escape. Only fresh keys reached the
application after each change. In separate boots the edge and dock
stalled and exited. Only the failed role restarted. Both outputs
received panel updates during each stall and before replacement.

All 271 panel receipts matched. Each of 482 completed frames had a
guest kernel timestamp and a matching release. All 69 screenshots
passed. Replay rejected altered input, grants, accounting, timestamps,
frame ownership and missing progress on the second output. Each output
had one virtual head. Physical timing, HDMI recovery and installed
desktop acceptance remain separate.

On crunch, see `~/.local/state/t331/t106-close-kaEnwIzt/`. Check the
signed `SHA256SUMS` and run `bash verify` there to replay the results.

## Conformance audit, December 20

The [repeat check](../../../tools/check_native_components.sh) ran the
Session library three times but left the real file peers and process
scheduler to the full workspace suite. It now requires seven more
passing cases on every pass. These exercise alternating first contact,
a stalled launcher, foreign and stale acknowledgements, retained bytes,
independent wakeups, reaping and bounded retries. A pass that skips
the stalled launcher must fail even if every other test succeeds.

The [four-role runs](#repeating-the-four-roles-december-19) supply a
separate test of progress. For both the edge and dock crashes, the bar
kept connection and content epochs 10 and 10. Each output had three
panel receipts during the pause, one between the crash and replacement
negotiation, then 29 more. Each receipt matched a native binding with a
kernel timestamp and a released frame. Removing the second output's
receipts failed the check in each run. These are counts within guest
log intervals. They do not measure input latency or physical scanout.

The [t107 exit](../plans/ptil1ejw-modular-native-shell-components-and-independent-launcher-critical-path.md#t107)
remains open. The [handshake](../../../crates/sophia-session/src/shell_component_connections.rs)
rotates the first visit, and [Session](../../../crates/sophia-session/src/shell_component_processes.rs)
caps negotiation at 64 KiB per connection. Neither that limit nor the
64-record pressure fixture measures the [32-record service target](../decisions/f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md#three-component-decision-december-17)
during ordinary dispatch. Count work per connected peer during a busy
round and repeat on the accepted t106 candidate. The
[Engine test](../../../crates/sophia-engine/tests/frame_service.rs)
checks idle outputs in isolation. Exercise one idle neighbor while the
other output is busy in the joined test. Both clocks were active in the
crash trials.

On crunch, `cargo xtask check` at `1bcea629e` passed with devices
hidden. The expanded script on that tree passed 23 initial tests,
then 55 library tests, five file peer tests and two process tests on
each of three passes. Skipping the stalled launcher case failed on
the first pass. See `~/.local/state/t331/t151-153-kgrQ7c8c/` for
`check.log`, `expanded.log`, `missing.log` and `per-output.py`. The
replay reads the earlier guest logs below.

## Work per round and component loss, December 24

These headless checks start from `182cb673b`. Page flips are simulated and the
service calls are the ones Session makes. They say nothing about latency or a
physical display.

**The 32-record target is not met.** The target is 32 inbound records in
aggregate for each connected component in a service round. Session has no
aggregate limit. A panel that stayed inside its granted limits collected a
backlog while the desktop was covered. The first visit afterwards is a
counterexample:

| Class | Records | File record bytes each | Total bytes |
| --- | ---: | ---: | ---: |
| Image retire | 16 | 72 | 1,152 |
| Allocation request | 8 | 160 | 1,280 |
| Frame demand | 16 | 98 | 1,568 |
| Total | 40 | | 4,000 |

The panel's limits were 16 frames per service tick, 8 pending allocation
requests, 16 allocations, 16 outputs, 64 live resources, 64 control records and
8,192 candidate bytes. The tick limit applies to each class separately.

A presented launcher consumed 32 records in one visit, 16 input acknowledgements
and 16 image retires. Those two limits are also separate. From reading the code,
action acknowledgements and activations add to both totals.

The [service target](../decisions/f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md#three-component-decision-december-17)
stays at 32 in aggregate. No limit changed here. Connected components are visited
in a fixed order. Only the handshake rotates its first visit, as the December
decision says.

**The bytes read in each round were not measured.** No counter exists for them.
From reading the code, each server turn stops reading at the negotiated message
size, at most 65,536 bytes. The test sees only answers, which gives three
different quantities:

- Bytes read: answers are a lower bound. Over 64 rounds with one socket kept
  full, the framed requests answered never exceeded 65,536 bytes for each round
  so far. Slack from earlier rounds could hide one round that read too much.
- Framed request bytes: one round answered 65,628. That alone is no breach,
  because an earlier round may have read part of a request.
- Payload work: that same round carried four writes of 16,384 bytes, exactly
  65,536. The other 92 bytes are 9P headers.

The 40 records above were accepted in earlier rounds. Their 4,000 bytes are
payload work, not bytes read in that visit.

New tests cover what the December 20 audit left open:

- [Idle neighbor](../../../crates/sophia-session/tests/support/component_reconnect/idle_neighbor.rs):
  eight frames on one output leave the other's displayed frame, allocation and
  image unchanged, with no new permit or submission. The idle output can then
  update while the busy one waits for its flip.
- [Mixed backlog](../../../crates/sophia-session/tests/support/component_reconnect/round_budget.rs):
  a later component is served in the same visit as the panel's backlog, and
  each queued record settles once, matched by identity. The test does not assert
  the total of 40.
- [Bytes per round](../../../crates/sophia-session/tests/support/component_round_bytes.rs):
  the launcher's request is answered in every round while the panel's socket is
  full. It does not prove a limit on the bytes read in one round.
- [Protected loss](../../../crates/sophia-session/tests/support/authenticated_component_custody.rs):
  a bar and launcher run in separate protection domains. With the launcher
  frozen, then killed, the bar keeps its process and connection and uploads
  three more images each time. Only the launcher is reaped. Its remaining bytes
  are freed when their last reader ends.

Each test failed under a matching fault: an extra submission on the idle output,
a skipped role visit, a skipped input turn and a frozen bar. The
[component script](../../../tools/check_native_components.sh) now runs all four.
The tests are commits `7f499e0ba` and `25da6d088`. The assertion that fails at
40 records is `panel-over-32.patch`, which applies to `25da6d088`, in
`~/.local/state/t331/t107-round-2avSwWyR/`.

The offline workspace check passed on Bean at `b8f389cd5` with devices
hidden. The log contains passing results for all four tests above.
Its directory is `~/.local/state/sophia/gate-b8f389cd5.YP3wrNO7` on Bean.
The SHA-256 of `full.log` is
`acb355ab173aac1a67960dac4a1b73cd2544ad64c02e1404d823bc46d128a303`.

That check enables all features. A separate default-feature compile of
`shell_component_connections_files` failed at `cfe6fc46b` with E0432.
The full-socket test imported a fixture that requires `native-session`.
Commit `c7eabcf81` applies the same condition to the test. The affected
test binary then passed on Crunch with default features (11 passed,
one ignored) and all features (18 passed, one ignored). The default
Session check across all targets, formatting and layout passed too.

The [t107 exit](../plans/ptil1ejw-modular-native-shell-components-and-independent-launcher-critical-path.md#t107)
stays open. The separate patch still demonstrates the aggregate overrun.
Keep the service and latency evidence distinct.

## Repeating the four roles, December 19

The [component checks](../../../tools/check_native_components.sh)
now repeat device loss, lock, negotiation refusal, bundled copies,
two- and three-role replacement and [saturated reconnect](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#reconnect-with-a-full-reply-budget-december-19).
The 23 initial checks and three passes of 55 Session checks passed.
Skipping just the revision 13 pressure test failed the gate with
54 passing tests, even though the other budget tests still ran.

Three software guests used the release build of Sophia `e5132c4b9`
with C SDK `444bdc45`. Each change began with the launcher open.
The application received the next key after each change. The
baseline, edge crash and dock crash matched
92, 92 and 89 bar receipts. Each of the 483 completed frames had a
release. Each binding matched the retired head and target generation.
All 69 screenshots passed. Each reduced grant accounted for its old
image within both the source and backing limits.

In the first attempt, negotiation preceded topology settlement by
four log lines. The driver missed it and typed into the next opening.
The corrected driver waits for both records after each output change,
in either order. The fault checks require an abnormal exit, the role's
disconnect and release of its endpoint before recovery. Both a signal
and a failure status occurred. Eleven altered logs failed replay.
See `~/.local/state/t331/overnight-2cPxADUT/four/` on crunch, including
`early/` for the failed attempt. The installed checks remain open.

## Open launcher and provider recovery, December 19

Run the [component checks](../../../tools/check_native_components.sh)
from the checkout with `cargo-slot sophia tools/check_native_components.sh`.
They check configuration, work areas, the integrated descriptor client
and independent C file clients once. Three passes then create fresh
Session connections for placement, dismissal, budgets, authentication,
replacement and [text focus](k1opar43-presented-text-focus-and-scoped-composition.md#joined-checks).
Each selected group must report a passing test in each pass. With the
display and input devices hidden, 23 tests passed once and all 40
Session tests passed on each repeat.

The [four-role test](../../../crates/sophia-session/tests/support/component_reconnect/edge.rs)
leaves an edge action unanswered, presents the launcher and disconnects
the edge. The bar presents again. The replacement receives a new grant
while the dock stays connected and launcher focus stays with the same
presentation. After shutdown, the last four bytes remain charged until
the test drops the held image. These checks supply admission and frame
completion. The protected SDK tests exercise authentication separately.

Three software guests ran Sophia `2e70328f2` with Lom, Bemenu and two
C SDK peers. The launcher started a keyboard probe. The last completed
frame on output 1 before each removal and return still carried the
launcher's updated candidate. The probe received the next letter after
each change and after Escape. It received the Super presses that began
the shortcuts, and none of the letters typed in the menu.

| Run | Provider paused before acknowledgement | Bytes still charged on replacement | Bar receipts | Completed frames released |
| --- | --- | ---: | ---: | ---: |
| 02 | Neither | — | 90/90 | 165/165 |
| 03 | Edge | 102,400 | 90/90 | 173/173 |
| 04 | Dock | 163,840 | 90/90 | 187/187 |

In each fault run, the provider waited 2.8 seconds and killed itself.
The bar kept presenting during the pause. Only the failed provider
reconnected after the crash. Its retiring allowance fell by the
outstanding charge. The replacement presented and acknowledged its
frame, and the launcher opened again. No scanouts were abandoned.
All 69 screenshots kept the strips on output 1.

The first driver assumed a fixed connection order and missed the
launcher. Run 01 has no input verdict. Runs 02–04 follow the negotiated
epochs. Seven changes to copies of the logs made the verifier reject
leaked input, an unreleased endpoint, a missing storage charge and
missing acknowledgements, frame releases, bar progress or negotiation.
See `~/.local/state/t331/t107-VgoiU1us/` for the external peer source,
driver, hashes, screenshots, verifier and controls. This checks recovery
in a guest. Installed latency and physical acceptance remain open.

The separate C sanitizer run exposed a record restoration bug at SDK
`be4c6d4`. With GCC 14, assigning the saved offer back to the caller
changed padding after its slot number. A test that filled the unused
offer with a fixed byte caught the change even on a busy queue.
SDK [`444bdc4`](https://github.com/sophia-org/sophia-desktop-sdk-c/commit/444bdc45af4fbd9ed94d72c1a23adcf4f694594c)
restores the header and offer with `memcpy`. All 87 C file tests passed
with AddressSanitizer and UndefinedBehaviorSanitizer under GCC and
Clang. The mapped-buffer
test expects a child to die by SIGSEGV, so the sanitizer left that
signal to the kernel. The three guests used the earlier SDK. Sophia
now pins the signed fix.

## Inside edges, December 19

Two 1280 × 800 virtual displays exposed a fatal error in the installed
desktop at `37e2cc90a`. On the left display, two C SDK clients presented
a 32-pixel bottom dock and a 32-pixel right edge. Session then rejected
the right display's work area before the first unplug. The edge depth
includes the distance to the desktop boundary. Dropping the output ID
made that depth cover the entire right display.

The [Engine regression](../../../crates/sophia-engine/tests/shell_work_area.rs)
reproduced the empty neighbor. Shell reservations now keep their output ID
through reduction. X11 struts still apply across outputs. The
[WM check](../../../crates/sophia-session/tests/support/output_realization_policy.rs)
also covers a display starting at a negative coordinate.

Two software guest runs each negotiated the Lom bar, Bemenu launcher,
dock and edge on two displays, one and two again. Each retired all eight
superseded endpoints. Both C peers acknowledged their presentation in
each layout. All 20 screenshots placed the strips exclusively on the
first display, with the edge covering the shared corner. Both transitions
drained in each run with zero abandoned scanouts.

| Guest | Bar receipts matched | Completed frames released |
| --- | ---: | ---: |
| 02 | 90/90 | 113/113 |
| 03 | 86/86 | 109/109 |

The launcher stayed closed. Old clients reported stale or closed
connections during teardown. Session finished with no pending outcome
acknowledgements and clean shutdown. These runs used development builds
and software scanout. See `~/.local/state/t331/t106-four-AgnRR8jB/` for
the installed baseline (01), both reruns (02 and 03), the final source
diff (03), hashes, screenshots and `verify.py`.

## Edge provider, December 19

The [contract](../../sophia-shell-files.md#edge-provider-trial-t109)
at `0dc554871` gives one additional CPU provider an explicit reservation
and discrete input. Sophia `24cd2d9cb` pins Rust
`9c3c1730bdbc5897fb3551f507665065c3b938c9` and C
`e1566d2a566c607819231aaa110ab3de14065474`. Both require the
authenticated edge role, revision 10 and mask `0x8182`. Existing
selections keep their grants. With all four selected, stores and image
slots reserve at most 63 MiB plus ring headers under the same 64 MiB
ceiling. Transport scratch has a separate budget.

The [four-peer test](../../../crates/sophia-session/tests/support/component_reconnect/edge.rs)
uses the Session owners and independent Rust SDK clients. Protection,
authentication and the native flip are supplied. The provider could
reserve four pixels on its right edge only after presentation. A
foreign connection could not lease its admitted pixels. Removing a
head preserved the other allocation. A replacement paid for the four
bytes still held under its predecessor's grant and refused the old
target even with the same local target number.

An edge that filled its sixteen action credits used to stay full
after acknowledging an action. It waited for an indicator effect it
could never request. Now only the matching receipt returns that
credit. The bar continued to receive actions during the stall.
The [model](../../../validation/tla/ShellComponentAdmission.tla) explored
167,912 distinct states. The five controls broke conflict refusal,
resource custody, dismissal ownership of a release, current focus and
the restriction of focus to the launcher.

The [C peer](../../../crates/sophia-runtime/tests/shell_files_c_roles.rs)
used supplied authority and crossed the owned image ring, presentation
and one exact action acknowledgement. A separate
[protected launch check](../../../crates/sophia-session/tests/support/authenticated_shell_sdk.rs)
authenticated both SDKs on each role, revoked each registration and
negotiated a fresh grant. Both SDK exports passed. The four affected
host packages with all features and the CLI preflight suite reported
4,374 passing tests and 162 ignored. The default runtime also refused
cross-role grants. Clippy, formatting and the layout audit passed.

The final software guests ran the preceding desktop selection with
Sophia SHA-256
`d0587a098b4cf6339008c0dedc85759d52c3fd16d534a3d896584d606cee307f`.
Both settled two heads, one and two again. A 450 ms pause left 86 of
86 receipts matched. A deliberate 2,150 ms pause left 85 of 86 with
the outstanding acknowledgement recorded at the 2 s limit. Both
drained and abandoned no scanouts. See
`~/.local/state/t331/t109-RF1FOoTP/`, especially `host-final.log`,
`v109-final.log` and `virtual-final/`. No guest selected a fourth
component. An installed edge provider and the physical t106 gate
remain unverified.

## Edge replacement, December 19

A two-output KVM guest ran a revision 13 bar, a revision 10 launcher
and a separate C edge process. The process authenticated, read both
outputs and obtained a 1,280 × 32 allocation on the bottom of output 1.
It submitted an image through the owned ring, received Prepared and
Presented, then acknowledged the journal through Presented. This
exercised a live reservation and one target. Nobody selected the target.

On `40c86009f` the first edge could start, but its replacement could
not. The first process exited just after the acknowledgement. Session
retired its endpoint and kept charging 163,840 bytes for the image.
The bar had registered **two** full image slots. The original calculation
allowed for one. The remaining 3,886,080 bytes fell short of the
4,194,304 needed for an edge grant at each of the next three attempts.
Even without a retained image, an earlier rejected candidate left
only 4,049,920 bytes available.

At `8168b77a3` Session [budgets the second slot](../../configuration.md#independent-shell-components)
before any component connects. All three fresh boots admitted grant 4
after grant 3 exited. Each replacement received 5,079,040 bytes,
including 1,933,312 for retirement. Its predecessor still owed the
same 163,840 bytes. Session and the client agreed on the new presentation
epoch, the client acknowledged it, and the bar continued presenting
on output 2. All three guests ended with clean Session shutdown and
zero native submission or retirement failures.

The [registry test](../../../crates/sophia-session/tests/support/component_ring_budget.rs)
also starts the edge first with all four roles, holds the old ring
through a refused attempt and releases it before retrying. The
[model](../../../validation/tla/ShellComponentAdmission.tla) checked
167,912 states. Restoring the old bar allowance with two slots broke
`InitialBudget` for the launcher, edge and bar. All five existing
negative controls still failed on their intended invariants.

The guest used the C export at `be4c6d4` and the
[launcher candidate](vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#launcher-startup-december-19)
at `954d031`. In `~/.local/state/t331/launcher-portal-CY5G9VyE/edge/`,
`python3 verify.py` checks the saved serial records and input manifests
for `present`, `reconnect` and `fixed1` through `fixed3`. The fixture,
configuration, kernel and launcher were the same for both sides of
the replacement test. The old host was packaged and the new one was
a Cargo release build. The registry test also failed on the old source.
The guest had no dock, physical GPU, operator input or portal issuer.
Installed acceptance remains open.

## Placement and focus, December 19

At `1f105bb08`, [two private 9P peers](../../../crates/sophia-session/tests/support/component_reconnect/coordination.rs)
use Session's component owner, image intake and presentation queues.
The test supplies process identity, the authentication verdict and
the catalog. It simulates native submission and completion.

* The left head starts at −64. The right head has scale 2. Session
  used to omit space left of zero from the root. Engine also replaced
  the validated scale with 1 in every damage snapshot, so the backend
  rejected the second head. The test now checks the right reservation,
  a cross-head release and removal of the launcher's output while a
  reader holds its image. The old target no longer acts. A fresh press
  on the right reaches the panel. The last four bytes stay charged
  until the reader releases them.
* Preparing the launcher gives it no focus. After presentation, 16
  inputs await receipts and 16 more wait to be sent. Escape, an outside
  primary press and receipt expiry each end the lease. An outside press
  used to disappear without dismissing the launcher. The application
  now receives only the next fresh key. Removing it leaves no recipient.
* Lock coverage cancels the third panel candidate while the second
  waits for completion. Revoking only the stalled launcher preserves
  the panel's grant and reservation. Its second candidate presents
  once. After unlock a fresh click works and shutdown leaves no charge.

The [admission model](../../../validation/tla/ShellComponentAdmission.tla)
explored 7,232 states. Four negative controls failed as intended. In
the new one the launcher closed on a press, lost its grant and restarted
before release. Forgetting the press on replacement violated
`DismissalOwnsRelease`. Engine retains the consumed sequence across
both changes.

Two software guests used Sophia `4386fe81…` and the existing panel
`7f635ecd…`. Both went from two outputs to one and back. At a
450 ms pause all 89 presentations matched their receipts. At 2,150 ms
the guest published 86 outcomes and the reader saw 85. Session reported
the outstanding acknowledgement at the 2,000 ms deadline. Both retired
all scanouts and shut down cleanly. The guest measures software output
recovery. The unequal scales and independent revocation above are
separate device-hidden tests.

See `~/.local/state/t331/t106-K7qq3njl/` on crunch. The first combined
run lacked a private runtime directory for three tests and also missed
a policy wake. The four isolated reruns and the complete four-package
rerun passed. Clippy, format and source layout checks passed. The final
focus rerun also covers replacement before release. No hardware or
installed release changed.

## Two-client pressure, December 17

At `65523eed3` a [private 9P launcher](../../../crates/sophia-session/tests/support/component_raw_files.rs)
withheld reads. Session accepted 32 opening and close pairs, then refused
opening 33 at the 64-record limit. The bar read its own unchanged grant
before the launcher read any events. The launcher drained every pair in
order, acknowledged each record and saw no extra event. Retrying opening
33 succeeded exactly once. Both owners closed with no retained charges.
Repeating transaction 1 in place of 2 failed the ordering assertion.

Both native and all-feature builds passed 16 connection and seven process
tests, including the fragmented negotiation, foreign acknowledgement and
replacement cases. Two protected process controls ran separately. The
[descriptor tests](../../../crates/sophia-runtime/tests/shell_file_descriptor_negotiation.rs)
preserved metadata-only negotiation and hid ungranted files. Config
refused conflicting profiles before launch. See `pressure2.log`,
`duplicate.log`, `protected.log`, `focused.log` and `check.log` in
`~/.local/state/t331/t100-integrate-adVkk64u/` on crunch.

This fixture supplies peer identity and exercises the production queue
and socket owners. It measures neither throughput nor input latency.

## Contract verification, December 17

At `29b5ae0d4` the December contract uses the existing role masks, startup
selection and image options. No SDK export, configuration key, capability
number or default profile changed. The C and Rust SDK checks passed at
`60830238b` and `7de7dd077`. The C wire suite, 53 runtime and conformance
tests and seven frame negotiation tests passed. The admission model
visited 4,049 states. Its three controls caught a conflicting profile,
stale focus and early release. The GPU, presented action and outbox
models passed too. See `roles.log` and `models.log` under
`~/.local/state/t331/t100-integrate-adVkk64u/` on crunch.

## Retry and replacement, December 17

At `f4e3acce1` an authentication timeout and a refused bar negotiation
each left the failure count at zero. The first test advanced the launch
clock with no authority available. The second requested tabs on a private
r10 bar endpoint while a launcher held a separate grant. The server
correctly returned `MissingCapability` but the scheduler missed the refusal.

Session now counts failed starts, unexpected exits and service errors
together for each component. The delay doubles from one second
to a minute. A minute of healthy service resets the count on the next
failure. A requested stop clears the start time, as does a recorded
failure, so reaping the child cannot charge a second failure. This is
Session policy. Neither SDK nor the wire format changed.

The two refusals used different grants. The launcher retained its service
through both. A separate test launched a protected client twice through
Factotum and verified that a deliberate stop preserved the first eligible
restart time. The private-socket test supplies the peer identity and
authentication verdict. The protected test uses a real child.

A raw 9P peer read a launcher opening, then tried to acknowledge it with
the bar's connection epoch. After replacement it also replayed the old
launcher's acknowledgement with the same sequence number. Both returned
`ESTALE`. The event remained readable byte for byte until the current
launcher acknowledged it. The bar kept its grant. A second protected test
kept the bar running while Session stopped and replaced the launcher.

The saturation test exposed a second error. When retained images prevented
a new reservation, the slot still named its previous grant. Session queued
that grant for cleanup again and blocked new starts until settlement.
The [launch owner](../../../crates/sophia-session/src/live_session/metadata_shell/component_session.rs)
now records cleanup on a failed start only if the slot acquired a new
grant. The [budget test](../../../crates/sophia-session/tests/support/component_reconnect/budget.rs)
checks that refusal leaves no pending revocation, preserves the displayed
reservation and pixels, and allows replacement after a consumer lets go.

The device-hidden `cargo xtask check` passed. Its workspace tests began
before the last two controls and the cleanup fix. Rerunning the Session
library on the final sources passed 1,117 tests with `native-session` and
1,262 with all features. Both runs also passed the 22 connection and
process integration tests. The two protected tests above ran explicitly.
Commands, source hashes and logs are in
`~/.local/state/t331/t105-roles-d5WD70Ua/` on crunch. These runs did
not exercise a physical display or measure service fairness under load.

## Role negotiation, December 17

On December 17 the [t104 review](../plans/ptil1ejw-modular-native-shell-components-and-independent-launcher-critical-path.md#t104)
found a mismatch at `568533d67`. A bar could require tabs, receive a
successful 9P negotiation and then find no tabs file. The export already
checked the role on lookup and submission. The failure was a promise the
server could not keep. No disclosure was observed.

The shared negotiation policy now restricts bits 2–6 to the descriptor
path after dispatching the separate launcher and dock profiles. The
[three-component decision](../decisions/f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md#three-component-decision-december-17)
records the grant matrix.

## December 17 implementation and evidence

| Boundary | Owner and check |
| --- | --- |
| Startup | Sophia Config rejects duplicate identities and roles, mixed descriptor selections, transient reservations and conflicting edges. Session freezes the role set before reserving the first attempt. |
| Negotiation | Each component has a supervised endpoint. The shared transport checks the reserved store profile before selecting the role mask. A bar's compatibility bit 0 conveys no descriptor authority. |
| Delivery | Bar indicators, persistent dock catalog and transient launcher input enter distinct services. The catalog can serve two clients without sharing their acknowledgement or launch identities. Session matches presented input to a connected grant. |
| Replacement | The connection registry issues new epochs. The runtime keeps retired stores charged while consumers hold pixels. A lost GPU grant revokes only affected roles. See the [device-loss checks](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md#current-resumption). |

The new Rust test failed on the original server with `invalid grant
admitted`. Five offers now fail on the bar endpoint, including dependent
families offered with their prerequisites. The descriptor path still
accepts them. A protected C peer requiring tabs on an authenticated r10
bar gets `MissingCapability` at the host. Tests of the r10 selector and
opt-in r13 path cover the same boundary. No file layout, public SDK API,
capability number or pin changed.

The [component model](../../../validation/tla/ShellComponentAdmission.tla)
checked 4,049 states. Disabling role checks admitted a conflicting profile.
Matching by slot let an old completion restore focus after replacement.
Dropping the charge on revoke lost custody before completion. This model
has one candidate per attempt and one replacement. It does not model byte
counts, child shutdown, real input timing or native completion.

The default workspace run passed, as did 53 focused conformance and
runtime tests and seven frame negotiation tests. The C wire suite and
SDK checks passed at C `60830238b` and Rust `7de7dd077`. The focused
TLA+ run included component and GPU admission, presented actions and
the content outbox. Source hashes, commands and logs are under
`~/.local/state/t331/t104-roles-Kj09nSYK/` on crunch. The component
fixture supplies peer identity. The protected C run supplies the afid
verdict and renderer outcome. Neither run establishes desktop latency.

The full `cargo xtask check` passed with devices hidden and `umask 022`.
The first invocation inherited `0002` and the bootstrap verifier rejected
its group-writable fixture. The rerun changed only the test process's
umask. Six stored direct-scanout runs verified. The gate reported no new
buffer-age or GLX/EGL pixel proof.

## Scope

Source audit starts at published `89074209`. This records why a second shell
socket alone does not implement the approved Bemenu-plus-Lom design. No display,
device, installed profile, input branch or native owner was changed by this slice.
The [t104 decision](../decisions/f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md)
was still a proposal at that checkpoint.

## Actual single-owner boundaries

| Owner and source | Observed assumption | Required join before enablement |
| --- | --- | --- |
| [Config components](../../../crates/sophia-config/src/types.rs), [parser](../../../crates/sophia-config/src/session_candidate.rs) | One `shell_client`/config and one set of shell permission fields | Validate the complete startup component list; normalize legacy single-shell; reject mixed forms, duplicates and exclusive launcher conflicts before spawning |
| [Session config](../../../crates/sophia-session/src/live_session/config.rs), [owner loop](../../../crates/sophia-session/src/live_session/owner_loop.rs) | One `Option<LiveMetadataShell>` drives input/content/launcher/recovery | Bounded component inventory; provider routing and fair visits; failure/recovery names one owner |
| [Metadata shell](../../../crates/sophia-session/src/live_session/metadata_shell.rs) and [launch](../../../crates/sophia-session/src/live_session/metadata_shell/launch.rs) | Connection counters, catalog, GPU policy, supervisor, transport and reservation coordinator all belong to that object | Retain per-component owners but mint connection identities from one Session issuer; no duplicated epoch tuple or role-global restart |
| [Role endpoint](../../../crates/sophia-runtime/src/policy_socket.rs) | `shell.sock` under an exclusively created private parent; protected peer required | Reuse the endpoint under a separate Session-created parent per component, exposing only that parent's endpoint to the child; no UID-only or client-selected component admission |
| [Transport negotiation](../../../crates/sophia-runtime/src/shell_transport.rs) | Requires descriptor bit 0 and automatically grants work-area bit 1; highest negotiated revision is 6 | Preserve legacy behavior for legacy peers. New launcher revision must admit its explicitly permitted capabilities without mandatory descriptor disclosure or automatic reservation permission |
| [Epoch pool](../../../crates/sophia-runtime/src/shell_content/epochs.rs) | `active: Option<ContentEpoch>`; each transport constructs a separate 64 MiB pool even though the type documents Session-wide accounting | Move the actual pool to Session; bound its active inventory and address stores by exact grant. Share byte/backing/dead-epoch accounting, not an aggregate counter disconnected from actual stores |
| [Content session](../../../crates/sophia-session/src/live_session/metadata_shell/content.rs) | One presented candidate per output, one action ledger, and allocation IDs owned by that shell | Keep per-grant semantics; projection must merge components rather than replace a neighbor's output state; focus and catalog actions must remain scoped |
| [Visual runtime](../../../crates/sophia-backend-live/src/production_visual_runtime.rs) and [intake](../../../crates/sophia-backend-live/src/production_visual_runtime/compositor_graphics/shell_content.rs) | `shell_content` is keyed only by OutputId; a later shell replaces the prior map entry; retirement debt records one grant per output | Extend the existing owner with component/grant-qualified content and all exact retirement claims represented by a composed native frame; neither numeric freshness nor another client settles an old claim |
| [Compositor identity](../../../crates/sophia-engine/src/compositor_graphics.rs) | Shell node identity contains output/candidate/surface/placement, no component or grant | Include authoritative component/grant scope before combining independently numbered candidates; retain it through lowerer caches, native metadata and presented input |
| [Descriptor launcher](../../../crates/sophia-session/src/live_session/metadata_shell/launcher.rs) | One opening/query/catalog worker and Engine-rendered menu; its busy/capture state lives inside the same shell | Reuse authorized catalog/execution policy; custom content needs its own negotiated presented-text/binding records, not reinterpretation of descriptor candidate or request-generation fields |
| [Input owner phase](../../../crates/sophia-session/src/live_session/owner_loop/physical_input_phase.rs) | One shell receives launcher input and indicator/content actions; launcher failure recovers that shell transport | Explicit provider selection, focus arbitration, exact client dispatch and isolated revocation. Keep WM-owned global shortcuts and current presented-transform rules |

These are source observations, not reproduced multi-client failures. In particular,
instantiating two current transports would reserve two independent pools, and the
current output map cannot represent two clients on the same logical output.

## Budget decision for the next contract revision

Keep the existing shared **64 MiB logical and 64 MiB backing ceilings**. The first
modular profile proposes the existing bar's 8/16/16 MiB staging/resident/retiring
maxima (40 MiB reservation), plus launcher 4/12/8 MiB (24 MiB reservation). Backing
reservation is resident+retiring: 32+20=52 MiB. Keep the existing 4 MiB per-resource
ceiling for both; the renderer must negotiate/clamp dimensions before allocation.
The Bemenu raster's separate 16 MiB local ceiling does not authorize a 16 MiB
upload.

Live reservation plus actual dead-epoch usage must remain under the same common
ceiling. With both complete reservations occupied, a replacement requiring the
same full reservation must wait until its prior epoch drains; a held old consumer
cannot be ignored to make a reconnect succeed. The peer's grant remains stable.
Unused reserved credit is accounting, not allocated pixels. Keep the 16 retained
epoch limit global, not 16 per new component. Failed setup returns its reservation
only after its exact owners are disposed; nothing here is a GPU VRAM quota.

This is a proposed profile, not an implemented budget change. The actual pool
refactor and accounting controls remain t105. It is now numerically possible to
admit the two intended components without multiplying the Session ceiling.

## Identity and negotiation decisions

Session should issue globally unique nonzero connection epochs within its live
session. Component names select configuration only and are not authorization.
The implementation plan now mints both connection and content-grant epochs
globally. This supersedes the initial local-grant-counter option: it preserves
the actual pool's strict two-field admission watermarks without a second replay
ledger. Compositor and retirement identities still
need the complete grant; connection minting alone does not repair output-only maps.

The existing descriptor-required revision-6 negotiation remains unchanged. A new
custom-launcher revision must remove automatic descriptor/reservation authority
for that mode. It must define a transient role (the current content validator
accepts only panel/popout), focus/text lease, atomic candidate-to-catalog binding,
activation and exact outcomes together. No packet IDs/bits are allocated by this
slice, and no new wire support is advertised. Welcome remains exactly 28 bytes
for revisions 1–6.

## Implemented C foundation

The public [C wire API](../../../bindings/c/README-shell.md) supplies allocation-free
bounded envelope I/O and typed revision-1–6 negotiation. It borrows a caller-owned
fd and two disjoint buffers, owns a queued frame through partial writes and holds
one received frame until explicit consumption. It does not create a socket,
perform admission, change fd flags, close the descriptor, infer a display or link
the Rust ABI. There is no message-payload or semantic lifecycle acceptance hidden
inside a successful envelope parse.

Real private socket controls cover one-byte fragmentation, retained incoming FIFO,
partial writes, mutation of the caller's original payload after enqueue, occupied
outbox refusal, actual kernel EAGAIN, truncation/EOF, oversize-before-body-read,
wrong direction and BrokenPipe without SIGPIPE. Wrapped-syscall controls cover
repeated EINTR and zero byte budget. The independent corpus reader checks 70
Rust-produced envelope round trips, with typed base hello/welcome checks only.
The 54-kind direction/transaction inventory is compared with the published KDL.
New C files have a 1,000-line ceiling, with a cohesion notice at 800.

The canonical `xtask check` and `tools/check_shell_protocol.sh` now call the bounded
C gate. `xtask check layout` remains unchanged and hardware-free. Full content
lifecycle, paired ACK/action reservation, negotiation state/replay, Session
admission, focus, native presentation and application execution remain open.

## Evidence

Retained outputs live under `.artifacts/shell-c-wire/`. The device-hidden C gate
passes: seven private-socket/codec groups, one mocked EINTR/storage group, 70
corpus frames and the 54-kind schema/layout inventory. The same gate passes with
Clang AddressSanitizer and UBSan, without disabling sanitizer categories. Four
separate compiled mutations fail their intended behavioral assertions: replacing
an occupied outbox, losing the partial-write offset, ignoring required capability
agreement and exceeding the syscall budget. Mutations affect only the disposable
snapshot; each source is restored afterward. These are author-run controls, not
an independent review. Exact-source canonical validation is recorded separately
once the signed checkpoint exists.
All private sockets in these tests are freshly created pairs. No live Session
endpoint, display, render node or input device is accessed.

## Subsequent ownership work

The [shared-store checkpoint](r3b9n7cf-native-component-storage-and-compositor-identity.md)
introduces an exact-grant two-owner registry and scopes compositor node identities.
The single-transport facade delegates its actual stores to that owner. Session
still constructs one facade per transport; moving the shared registry to Session
and joining multiple component projections remain outstanding. This record must
not be read as current two-client admission.
