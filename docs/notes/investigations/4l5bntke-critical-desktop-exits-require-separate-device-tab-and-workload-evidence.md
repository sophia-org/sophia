---
id: 4l5bntke
date: 2026-09-25
kind: investigation
status: investigating
tags: [investigation]
---
# Critical desktop exits require separate device, tab and workload evidence

## Evidence to collect together, December 18

Review of the 33 IDs below t100 at `5a1ec4b65`. The
[queue](../../../todo.md) owns priority. Eight of those IDs already
contribute to critical work. No new prerequisite follows from sharing
a machine or session.

* [t097](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t097)
  covers explicit shell GPU access and retirement. The component
  desktop needs the exact t101 package before
  [t081](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t081).
  [t069](../plans/6tewvlbh-universal-device-negotiation-across-sophia-clients.md)
  separately tests device choice by ordinary applications.
* [t046](../plans/queue-16-portals-and-confined-applications.md#t046)
  and t324 gate [t045](../plans/queue-16-portals-and-confined-applications.md#t045)
  for confined daily use. The portal work exceeds the scope of a
  launcher or panel check.
* [t018](../plans/queue-06-4-exercise-real-development-workflows.md#t018)
  requires the reference tab matrix. [t020 and t021](../plans/queue-07-5-close-milestone-14.md#t020)
  require the wider development evidence review and milestone record.

### Short installed checks

With an approved installed candidate, record the release, session,
outputs and observations once. Score each check independently. Keep
interactive checks outside timed workload samples. None of these
parallel checks gates starting t081.

| Check | Smallest useful observation |
| --- | --- |
| [t062](744uylx4-explicit-pointer-grabs-must-replace-their-own-click-lease.md) | Confirm continued Brave interaction across repeated clicks and explicit grabs on a build containing `bed135eaa`. Check for repeated rejection of the client's own grab. |
| [t060](knjco01f-pointer-queries-must-share-admitted-namespace-state.md) | Check visible menu placement and a drag. Namespace coordinates were observed. Record any missing pixels separately. |
| [t061](ce2b55uy-blank-thunar-menus-and-frozen-brave-need-separate-pixel-and-delivery-evidence.md) | Removed from the visit on December 23. Niltempus no longer sees blank menus in ordinary use. The deliberate installed check was never performed. |
| [t041](bwffe5lv-triad-floating-regressions-and-child-launch-origins.md) | Allow two outputs and more time. Launch a fresh child from Kitty while switching away. Check origin on return, then parented dialog geometry, stacking and focus on both outputs. |

The [input survey](wq3n8fkz-which-physical-acceptance-rows-a-virtual-device-could-drive.md)
describes shared input needs. It does not merge these acceptance
criteria. The linked investigations retain the full checks.

The [installed menu check](37xvg0y7-qt-menus-fail-to-open-while-pointer-leases-are-rejected.md)
on `8316414f` covered input delivery and dismissal. It left placement,
drag and Thunar's remaining pixel checks unobserved. The
[December Brave check](lv26isrv-application-cursor-shapes-do-not-follow-hyperlink-hover.md)
on `niltempus-ce87c9a756beab5e0769` covered link hover and cursor
restoration. It did not exercise the click and grab sequence.

## Installed descriptor client, December 18

The [October comparison](lvlbjomq-qualify-the-shell-file-path-against-current-owners-and-independent-clients.md#authenticated-clients-and-current-pair-october-15)
found that packaged Narthex `56d513fa` failed authentication.
On crunch, release `niltempus-46d9a61cdf97118866fa` now contains the
[authenticated successor](../milestones/k4f1hsl4-authenticated-launch-admission-meets-the-t317-exit.md#sdk-and-client-integration)
`11eb0332`. The release checksum list passed. Its manifest and the
lockfile at integration `f9b201f4f` agree on Narthex and Sophia
`8c62e2d09`. All three source signatures verified. The installed
Narthex SHA-256 is
`9ec637d5f7b4d152e4767e6681a9e63b7aedef354d82c7d76c7cf8d54507ddfa`.

I ran Session's `supplied_descriptor_client_authenticates_and_recovers`
twice with that binary, hiding devices, network, home and the running
session.
The test Session authenticated two fresh epochs in each run, checked
idle liveness, revoked authority and reaped both children. The client
logged `stale code=-1` at shutdown. The repeat logged revision 8
readiness at both epochs. The fixture checks cleanup without requiring
a successful voluntary client exit.

The fixture used the Session test build at `21782cdd4`. It runs
no WM and checks no presentation. The
[t039 installed check](../plans/queue-14-native-wm-and-shell-product.md#t039)
still needs a selected reference session. Evidence on crunch is in
`~/.local/state/t331/t039-reference-WFVD6bHc/` under `identity`, `fixture`,
`repeat` and `EVIDENCE.SHA256SUMS`.

## Question

Which observations can support the six critical tasks below t100 without
confusing a component test, a reference-shell run, and acceptance of the personal
desktop? niltempus requested this scope on September 25. The review baseline is
signed Sophia `caca7e3770bee2ee87d2b4fda070708ac6df036e`.

Task state remains in [todo.md](../../../todo.md). This note reconciles evidence
for t069, t097, t081, t018, t020 and t021; it does not create new task identities
or relax their exits. No install, reload, physical input, device probe or GPU
execution was performed for this review.

## Device evidence has two different owners

The [universal negotiation plan](../plans/6tewvlbh-universal-device-negotiation-across-sophia-clients.md)
requires normal unmodified clients without a device-selection recipe. A
connection-pinned DRI3 device and successful server transfers do not establish
that an independent client video allocator used it. Earlier override-assisted
browser success remains a control, not this exit. A render-node basename also
cannot substitute for retained device and PCI identity across boots.

The [t097 GPU admission contract](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t097)
instead requires explicit, exact shell GPU permission. It can reuse a successful
contained GPU render even when a later desktop run failed, provided the original
binary, grant, device and evidence match. Its current proof runner labels its
first completion `presented_synthetic` and reports `native_presentation=false`.
Those labels are substantive: real Vulkan rendering and resource-credit
collection do not prove native frame retirement. Likewise, the t100 backend
fixture exercises real owners with simulated copy/flip completion. Neither is
evidence of a physical KMS completion or a hard VRAM quota.

The agents' current device investigations retain the normal-client allocator
boundary and prepare a bounded exclusion proof separately. Device execution
requires a concrete pinned command and separate authorization; a device-hidden
build or test does not supply that authorization.

## Tabs: reference shell and component desktop

At the review baseline, `config/arguments.rs` selects `shell_process=None` when
independent shell components are configured. It refuses an explicit legacy shell
alongside them. `run.rs` constructs `LiveMetadataShell` only from that optional
process. In `owner_loop/physical_input_loop.rs`, `service_tabs` runs under this
legacy owner; the separate `service_components` path has no tab descriptor join.
The component transport's ability to negotiate a capability does not implement
that service.

Lom `ad349869a8ce3f9eff77c6b91465b80cb54198b6` consumes indicators and content in
`src/service.rs`; it does not implement the tab descriptor workflow. Its t020
still owns combined descriptor launcher/switcher support. The personal desktop
profile inspected for this review selects a Lom bar and a Bemenu launcher.
Neither this profile nor the presence of a packaged Narthex binary establishes
an active tab descriptor peer.

The [t018 contract](../plans/queue-06-4-exercise-real-development-workflows.md#t018)
already specifies a separate Hagia/Narthex reference run. Its implementation and
offline evidence need not be rewritten as a missing Lom feature. That run can
establish physical tab behavior, while t081 remains dependent on the combined
workflow/package exit in t101. Running Narthex concurrently with the personal
components is not the proposed solution.

After this baseline review, niltempus
[retargeted t081 and t101](../milestones/a3j8o6g0-desktop-acceptance-retargeted-to-lom-and-bemenu.md)
to the selected Lom + Bemenu desktop. That supersedes the combined-client
prerequisite described above; it supplies no missing tab service or physical
observations. The reference-session distinction remains.

### Prepared operator sequence, not an executed run

Use one frozen Sophia/Hagia/Narthex pair in a separately authorized test session,
with native scanout and an explicit legacy-shell profile. Retain source and
binary hashes, the exported profile, output topology/scales, control catalog and
the session record. Keep the personal component profile and rollback separate.
Select actions from that session's catalog; an IPC commitment is not proof of
visible pixels or correctly aligned input.

| Layout or transition | Observation required |
| --- | --- |
| `layout-frame-tree` | Create empty and occupied sibling frames; move/focus/resize across them; empty bars have no activation. |
| `layout-notion` | Group multiple windows, activate a hidden member by its visible tab, and confirm focus and client pixels move together. |
| `layout-i3` | Nest split, tabbed and stacked containers using `split-tree-layout-tabbed` and `split-tree-layout-stacking`; verify parent/child navigation. |
| Profile spelling `split-tree` | Verify the documented alias of `i3`; it is not a separate IPC action or implementation. |
| Both outputs | Repeat with different output scales where available; confirm bar geometry and pointer targets use the same presented allocation. |
| Title change and shell recovery | Labels update; old descriptor actions cease immediately; neutral bars during loss acquire no authority; fresh actions follow actual replacement presentation. |
| Fullscreen and floating occlusion | Fullscreen suppresses bars; an overlapping floating client prevents activation of the covered target; restoration requires current presented state. |
| Teardown | Ordinary logout returns to the display manager, input remains recoverable, and submitted native work and source leases drain. |

The existing physical gate launcher is not yet an approved entrypoint for this
matrix. A read-only inspection found a reference to undefined
`recorded_hagia_shell_sha256` where it records `recorded_narthex_sha256`, and
directory-only `.git` checks reject worktrees. No unused launcher was repaired
or run during this review. The final launch command must be prepared and checked
before asking for the physical session.

## Disposable tab probe, 2026-12-24

Claude reported a software run on `sophia-release.9uzZ8jXd` with Hagia
from `niltempus-22323d2dc94f5acfaffd`, a 1280×720 output and commands,
inspect and invoke grants. All four layouts started. Frame-tree and Notion
showed one visible and one parked window. The scroller focus control
worked. The tab and grouping commands returned `refused_or_unconfirmed`.
The snapshot exposed no group identity or selection.

I repeated the installed baseline with those pins. The scroller control
committed. All four tab commands ended observation with
`refused_or_unconfirmed`. The baseline cannot establish their effects.

At `debc34180` the disposable session reports membership and selection
with the scene in one pinned read. A definitive rejection leaves the
observer connected. I ran five fresh desktops on crunch with the same
Hagia and the kit built on Bean. Each had two windows and one allowed
command. All five stopped cleanly.

| Layout | Command | Result and next snapshot |
| --- | --- | --- |
| scroller | `focus-column-prev` | Committed, focus changed |
| frame-tree | `frame-tab-next` | Rejected, same two members and selection |
| notion | `focus-next-in-group` | Rejected, same two members and selection |
| i3 | `group-windows` | Rejected, no group before or after |
| split-tree | `split-tree-layout-tabbed` | Rejected, no group before or after |

All five sequences advanced. Only the first focus changed. For a delegated
command, [stage_policy](../../../crates/sophia-session/src/live_session/wm/commit.rs)
requires synchronous settlement with unchanged geometry, requested sizes
and presentation states. Switching a parked member into view changes
geometry. The rejection record combines several causes, so it cannot
identify which check fired in any individual case.

The [guest shortcut checks](#tab-switches-through-hagia-on-2026-12-24)
exercise the normal WM path with the delegated command boundary intact.
Hidden-member activation, stale actions after
title changes or shell restart, fullscreen and floating occlusion remain
unverified. These observations cover software only. Reduced records, pins
and the comparison are in
`~/.local/state/sophia/development-evidence/t018-bean.YYd5B8j5`
(`layouts.sha256`, `verify_layouts.py`).

The offline workspace gate on Bean passed at `debc34180` with no
graphics or input device exposed. Log `~/.local/state/sophia/gate-debc34180.kwGDEq`
on Bean has SHA-256
`603bdbb95ce00ab3cccd43581cd2a6af180b997b3ee22e2856a4cd28ec9702aa`.
The gate leaves device-dependent pixel checks open.

### Tab switches through Hagia on 2026-12-24

Three series of four isolated two-output guests ran Sophia, Hagia and Narthex
binaries from `niltempus-e0c40c629c30d0563944` at `eb3bf797c`. Each
started two xterms. Their readers wrote fixed identifiers and guest
times on receiving an empty line. Both outputs presented startup
frames. Each guest confirmed two redacted surface descriptors and
a protected revision 8 shell.

The first four attempts missed the initial input. Frame-tree and Notion
delivered only the second and third lines. On i3 and split-tree the
tabbed layout command never committed. Focus moved with two placements,
so those runs cannot prove a tab switch. A second series waited longer
and sent one extra Enter before the sequence. All four then passed.

The [reference sheet](../../../crates/sophia-engine/src/chrome/reference_capture.rs)
consumes a dismissal key and its release. In the final four boots the
driver waited for a visible sheet, sent Escape and required confirmed
withdrawal before testing the shortcuts. The first two series did not
retain sheet outcomes, so the cause of the original misses is inferred.

| Layouts | Committed actions after dismissal | Terminal receiving each line |
| --- | --- | --- |
| frame-tree, notion | Next tab, previous tab | Right, Left, Right |
| i3, split-tree | Tabbed layout, focus next twice | Left, Right, Left |

Each switch committed one placement. Applied focus moved to the other
surface and back before the corresponding reads. The split layouts
started with two placements and changed to one on the tabbed command.
All twelve guests ended cleanly. The checker initially used the first
layout, which can be empty before the applications arrive. It now checks
the last layout before the first action. Both versions and the original
records remain in the signed Crunch bundle
`~/.local/state/t331/t018-keys-eb3.hz5OSFLy`, manifest prefix
`45e17d05d508`. Run `python3 -IB verify.py` there to check the results
and 60 refused mutations.

These runs establish keyboard switching and focus delivery. They leave
tab pixels, membership snapshots in the guest, pointer activation,
empty and nested groups, shell restart, title changes, fullscreen,
floating occlusion and physical acceptance open.

### Tab clicks through Narthex on 2026-12-24

A click on a hidden member exposed two faults in the reference desktop.
The [shortcut checks](#tab-switches-through-hagia-on-2026-12-24) bypassed
both. The first guest used the installed release at `eb3bf797c`.
The following guests kept its Hagia, Narthex, two 1280 × 800 outputs
and two xterm readers. Only the guest ran the rebuilt Sophia.

* The first press ended Session with `InvalidCandidate`. The tab bar
  used its presentation generation where capture checked the descriptor
  named by the broker grant. Commit `de56bd5fc` carries both identities.
  Replacing the bar still cancels a press against its predecessor.
* On that revision the press succeeded. Release went to the switcher
  and failed its presentation check. Session also timed out at teardown.
  A diagnostic build showed the action matched the pending tab candidate.
  All four commands matched the first head. Neither the rectangle nor the
  label for the empty group matched the second head.
* Commit `075e7aed3` compares rectangles and labels in each head's pixel
  coordinates. It waits for all the bars before enabling input and keeps
  hit testing in desktop coordinates. The simulated flip test holds back
  the second output. The Engine test covers an offset, scaled viewport,
  a stale generation and a changed label.
* The next guest changed focus. The driver then blocked opening a second
  QMP connection for Enter. The final four guests used the existing
  connection. The Sophia binary stayed the same across those five runs.

| Layout | First click | Second click | Terminal receiving each empty line |
| --- | --- | --- | --- |
| frame-tree, notion | Left | Right | Right, Left, Right |
| i3, split-tree | Right | Left | Left, Right, Left |

Each guest dismissed the reference sheet. The split layouts entered
tabbed mode with Super+w. All four button edges went to chrome. Focus
moved to the other surface and back before the corresponding reads.
All four sessions reported clean teardown and returned zero. Frame-tree
reported tabs unavailable at shutdown after the final read.

The signed Crunch bundle `~/.local/state/t331/t018-clicks-eb3.3CfiUGvH`
contains all eight attempts. Manifest prefix `b1b69f91d6e1`.
Run `python3 -IB verify.py` there to check the four completed runs and
64 rejected mutations. The production diff matched `075e7aed3`. The
build used no PGO profile. These clicks exercised the first head with
the second enabled. Installed acceptance and physical alignment remain
open. The ordinary Lom/Bemenu desktop used neither of these Narthex
click paths.

### Holding a tab press across replacement on 2026-12-24

Three frame-tree guests used the same program hashes as the completed
[pointer checks](#tab-clicks-through-narthex-on-2026-12-24). After a
click on Left, the driver pressed Right and held the button down.

| Change while held | Evidence before release | Who received Enter after release | Who received Enter after a fresh click at the same point |
| --- | --- | --- | --- |
| The focused terminal changed its title | The broker committed a new redacted descriptor for Left | Left | Right |
| The guest stopped Narthex | A protected replacement connected at epoch 2 | Left | Right |

The title change replaced a sibling descriptor in the same group.
The first restart attempt saw the new connection but waited for
`ready` instead of `reconnected`. The guest returned zero without
the release. That attempt is incomplete. The next driver required
`reconnected` with the same revision, protection and epoch checks.

Both completed runs consumed all six button edges in chrome, changed
focus only on the first and final pair, cleaned up and exited zero.
The signed Crunch bundle `~/.local/state/t331/t018-stale-075.f6EHtpSm`
keeps all three attempts. Manifest prefix `b213ca432d3c`. Run
`python3 -IB verify.py` there for both outcomes and 24 rejected
mutations. These runs did not test a title change on the pressed member,
physical input, nested groups, fullscreen or floating occlusion.

A separate run changed the title of Right itself while its tab was
pressed. Both outputs presented. The broker committed a third redacted
descriptor for Right between press and release. Left still received
Enter after release. A fresh click at the same point moved focus to
Right. The terminal acknowledgements were Right, Left, Left, Left,
Right. Both the driver and the guest exited zero.

The signed Crunch bundle `~/.local/state/t331/t018-member.mTs10MO6`
uses the same `075e7aed3` binary and virtual input. Manifest prefix
`f3737e7a4901`. Run `python3 -IB verify.py` for the order checks
and 12 rejected mutations. This adds only the pressed-member case
on frame-tree in the guest.

### Fullscreen tab routing on 2026-12-24

Five two-output guests used the [pointer test](#tab-clicks-through-narthex-on-2026-12-24)
build at `075e7aed3` and the same Hagia and Narthex. In fullscreen,
the application received both button edges at the tab position. Enter
still reached the same terminal. After the second fullscreen toggle,
the tab bar received both edges at the same point.

| Layout | Terminal before fullscreen | After each fullscreen click | After each restored click |
| --- | --- | --- | --- |
| frame-tree, notion | Right | Right | Left |
| i3 | Left | Left | Right |
| split-tree, paired positions | Left | Left, Left | Left, Right |

The first split-tree check failed. It assumed Left had focus. Right
received all three lines, so the driver could not show a focus change.
A separate guest exercised both positions in each phase regardless
of initial focus. All five guests and drivers returned zero.

On Crunch, `~/.local/state/t331/t018-fullscreen.WemLaOgA` has signed
manifest prefix `d28f84cd618b`. The first checker keeps the failed
expectation. Run `python3 -IB verify.py` for the four completed sequences
and 58 rejected omissions. These records establish hit testing on the
first output. Bar pixels and physical alignment still need inspection.

### Second output and floating occlusion on 2026-12-24

The guest used Sophia `7f3867e0f` (binary SHA-256 prefix
`e20d5b0e155d`) with the Hagia and Narthex executables from
`niltempus-e0c40c629c30d0563944`. Both virtual outputs used the
same scale. The initial split-tree setup selected the second output
at startup. None of eight button edges reached chrome or a client.
The startup primary and the WM's initial active output are chosen
separately. That could explain the miss. The records do not locate
the windows in that run.

A separate guest for each layout moved both terminals with WM
actions before clicking. In frame-tree, notion, i3 and split-tree,
all four fullscreen button edges reached the application. After
restoration all four counted as chrome events. That count includes
consumed events. It shows the first click stayed out of the client.
Only the second click demonstrably changed tabs, with Enter following
focus. The committed moves and pointer path from the right edge identify
the second output indirectly.

In another frame-tree guest a floating terminal covered the first
output. Both clicks at the tab positions went to the client and
both Enters went to the floating terminal. After moving it away,
both clicks counted as chrome events and each remaining terminal received
one Enter. This checks routing under full occlusion and after
restoration. It cannot show whether the bar was drawn underneath
or what happens before the uncovered frame presents.

Signed evidence on Crunch under `~/.local/state/t331/` follows.
Each manifest and signature verified. The passing checkers also
rejected each listed omission of a required record.

| Guest | Directory | SHA256SUMS prefix | Omissions rejected |
| --- | --- | --- | --- |
| Inconclusive startup | `t018-output2.P6JbXcVh` | `7dcd4ec9da59` | — |
| Split-tree | `t018-output2-moves.Kr4GLRM2` | `94bbc2ec5365` | 22 |
| Frame-tree, notion, i3 | `t018-output2-layouts.DVYW0pxU` | `9c36bb2526ce` | 21, 21, 22 |
| Floating terminal | `t018-floating.H5yHyI64` | `fb3384c673a6` | 19 |

The guests used injected input. The installed check remains open.

### Second output scale control on 2026-12-24

Split-tree passed with scale 2 configured on Virtual-2 and zero
adjustments reported. After restoration the driver clicked 160 and
480 units from the right edge. Enter reached Left and then Right.
The checker rejected 22 omissions. In a separate control the same
programs and motion, with only the scale directive removed, sent both
Enters to Left. The ordinary checker refused that run as planned.

This supports the configured scale taking effect if pointer motion
was comparable. Neither log records the applied scale. One of three
pointers reported an unsupported setting. The only requested setting
was flat acceleration and the record does not identify the driven device.
Signed manifests under `~/.local/state/t331/` on Crunch are
`t018-output2-scale2.G6vkJAeS` (`32ca16fae6ea`) and
`t018-output2-scale1-control.vNNCwRUK` (`fdd115db4930`).

### Tab coverage between frames on 2026-12-24

A window covering part of a tab disables the whole tab. In the
Session fixture a click on the exposed part was consumed without
capture, activation, focus or client delivery. The window received
both edges over its own area. The adjacent tab activated once.

Moving the window changed the active tab targets only after the
replacement frame presented. Removing it immediately withdrew its
input layer. At `1f963666c`, republishing the still-visible old frame
then enabled the tab too early. The backend now tests overlap against
the surface rectangles in each head's presented frame. The removed
window stays ineligible for input. The tab becomes clickable after
the covering pixels retire.

At `dc0961b5d` the regression passed among 597 backend library
tests with two ignored. Session passed 65 lease-routing tests with ten
ignored. The first fixture tried to complete a flip on an idle
output. The corrected test republishes directly while the other frame
is pending. It simulates presentation on two independent outputs.
Timing on physical displays and lagging mirrors remains unmeasured.
Signed evidence on Crunch under `~/.local/state/t331/` is
`t018-cover.UQw4h9XW` (`1e8d8644056f`).

The eight Hagia tree tests passed on source matching `3a3e0ecfd`,
including empty sibling preservation, frame resize and nested movement.
This covers policy logic. Installed interaction remains open.
See `t018-tree.FYfOjUUq` (`c0b145d3f709`) in the same directory.

The isolated workspace run on `dc0961b5d` passed formatting and
`cargo xtask check` with 896 successful test summaries. The deliberately
interrupted WM replacement child logged a connection reset. Its
parent test passed. The signed log is in
`t018-occlusion-gate.we2vq34r` (`1c93b202d5c7`) on Crunch.

### Workspace checks for the tab fixes on 2026-12-24

Crunch ran `cargo fmt --all --check` and `cargo xtask check` once on
`e182c7fdc`. Both passed, including both Session grant-isolation tests.
The production code and tests match `075e7aed3`. The sandbox hid the
network, graphics and input devices. The signed Crunch bundle is
`~/.local/state/t331/t018-gate.x8e0atrR`, manifest prefix `c2fb96970ba4`.

Two earlier workspace checks on Bean failed in the Session library.
At `de56bd5fc` the pending-grants test failed. At `075e7aed3` the
second-issuer test failed. In both runs the first child expected a
numeric grant at `sophia-session/tests/support/grant_isolation.rs`
line 153. Its peers waited for coordination files and the parent timed
out. The response was not captured. The cause remains unknown.

The two tests passed together in a focused all-feature Session run
on Bean at `075e7aed3`. The full Bean gates remain failed. The Crunch
bundle records the verified Bean manifest hashes and outcomes in
`bean-results`.

## A retained session supports a narrower t020 conclusion

Stopped session `00000001790357699798-2dcc9871-919f-4d23-b98d-81a997a4d95b`
records Sophia `9ee301e74ef22a065dcb112dc1873c7e458dfec4`, executable SHA-256
`821feac5cd0c82d235e17c287be8986363f08341a635c4aa40eb8322de2b2d13`, and profile
root hash `acf9c23840b44bcae3e8addf2baf25d2aebc86ed781a206aa13979804f0dfb78`.
Its loaded effective profile digest is
`f140b725dbc4d315acdaee626577f942ddaedec10d187bab2819f3e67632e5da`.
The manifest explicitly says component private configuration was not observed.
WM epoch 1 and 2 have different executable digests; this was not one immutable
WM workload throughout.

The lifecycle records a return to the display manager with `exit_status=0` and
`emergency=false`. The terminal native-resource record has zero snapshot entries,
snapshot bytes, import-cache entries and leased frame slots. These are positive
teardown observations, rather than an inference from the absence of errors.
Both logical outputs have terminal native-head records, without pixel checksums.

The sampler reports 840 samples at five-second intervals. The retained files
contain 673 consecutive samples, sequence 168 through 840, from uptime 840,092
through 4,200,475 ms. The first part of the recording rotated away. Recorder
health is `storage_errors=0`, `discarded=220`, `suppressed=1012988` and
`rotated_bytes=15728538`; this prevents whole-session absence claims.

| Retained interval | RSS, first → last (KiB) | Other observations |
| --- | --- | --- |
| 840–1,795 s | 229,208 → 229,612 | CPU registry bytes stay zero; 4–6 frame slots, 4–5 snapshot entries, 7–9 imports. |
| 1,800–2,995 s | 229,612 → 226,160 | CPU registry bytes stay zero; imports remain 8. |
| 3,000–3,595 s | 226,160 → 247,012 | WM replacement occurs in this interval; imports range 2–12. |
| 3,600–4,200 s | 247,012 → 247,188 | CPU registry bytes stay zero; 2–3 frame slots, 4–5 snapshots, 9–12 imports. |

This is useful bounded-counter and teardown evidence. It does not establish
zero steady-state allocation growth: the workload has no fixed-state markers,
RSS changes, and RSS does not identify retained allocations. The terminal
cursor maximum is 65 ms motion-to-submit against a recorded 16,666 µs scheduler
interval. There is no retained percentile distribution or attributable trigger
for that maximum. It cannot be presented as passing refresh-relative latency.

The sampler, resource-summary owner, completion owner and physical-input-loop
files have identical Git blobs at `9ee301e7` and `caca7e37`; their reported
semantics remain comparable. The newer component reconnect grant allocation
changed, so this earlier session does not accept that new recovery path.
The [retained cursor investigation](0lamaqyi-a-blocking-cursor-only-commit-spends-the-vblank-the-next-frame-needed.md)
supplies separate, measured before/after latency evidence on its stated builds
and workloads, not a fresh percentile result for this session.

Evidence is copied and checksum-verified at
`~/.local/state/sophia/development-evidence/critical-sub100-caca7e37`.
Its 15-file manifest digest is
`a72a65133f76f166337701899ccdc6aac5bec25574231f98f7af78e803885d95`.
It contains sanitized event segments, identities, health, terminal records,
resource samples, the disposable analysis, and exact owner-blob comparisons.
Application stderr was not read or copied. The installed `session list` returned
these records before encountering an unrelated directory-permission refusal;
this audit selected and validated the explicit stopped record directly.

## Retained sessions on crunch, 2026-12-24

Claude reviewed 21 sessions across 11 builds. Eighteen recorded clean
handoff, one returned 143 and two lacked a terminal record, including
the running session. In a 62-minute session on `5ad5884a`, RSS was
246,416 KiB at the midpoint and 245,912 KiB at the end. The maxima
were four frame slots, five snapshots and 32 import-cache entries.
No markers identify a warmed workload.

Sixteen sessions had accepted X Present submissions and ready Complete
deliveries that could be paired by client, window token and serial.
At an 8,333 µs refresh interval, typical observed server-side p50 was
5.0–6.6 ms and p95 about 9 ms. These figures describe partial records.
Delivery budgets generally ran out early, and serial reuse could
produce a false match. The records cannot establish physical latency.

The cluster near two seconds is consistent with the 1 Hz background
clock. The records lack clock source and visibility, so the exploratory
900 ms cutoff cannot establish which windows were hidden. Check the
two-field delay and 400–900 ms outliers. For acceptance, record the
clock source, sample across workload phases on one candidate and
verify the joins and terminal resource counters. Keep t020 open.

### Transaction joins on the installed release

For t020 I read the event segments of session
`00000001798128906109-7dc77902-8596-4bba-bf0a-b2555bcfd0fc` on Sophia
`63632cfcb`. The signed sample pins the length and hash of each prefix.
The session was still running. Across 636 consecutive resource samples
the refresh interval was 8,333 µs. RSS at the midpoint and end of this
sample was 200,908 and 202,424 KiB. Peak counts were four leased frame
slots, four live snapshots and 19 import-cache entries. No workload
markers identify a warmed phase.

Matching the transaction number across submission and completion gave
zero pairs. [Timed Present execution](../../../crates/sophia-x-authority/src/x11_socket/connection/timed_present.rs)
allocates a fresh transaction and transfers the reservation. Of 3,562
matched pairs, 31 had numbers more than one apart. Adding one to the
preparation number would misidentify them.

I required a unique client, window token and serial tuple on each side,
monotonic timestamps and exactly one retirement for the completion
transaction. There were no repeated tuples in either retained stream.
Of 22,952 accepted submissions and 3,563 ready completions, 3,562 paired.
Observed submission-to-ready times had p50 6.007 ms, p95 16.247 ms,
p99 23.558 ms and maximum 270.790 ms. No duration cutoff was applied.

The four equal quarters of the submission time span yielded 1,794, zero,
zero and 1,768 matches. Both record budgets ran out. Gaps can hide serial
reuse, and the records lack the clock source. These server timings cannot
establish visible latency or represent the whole workload. Collect paired
samples across all phases and retain a link from preparation to execution.
See `~/.local/state/t331/t020-transaction.PjCNANk3` on Crunch, signed
manifest prefix `92b696acbcf2`.

### Completed session on Crunch on 2026-12-24

The [earlier sample](#transaction-joins-on-the-installed-release) on
`63632cfcb` now has a terminal record. The installed session returned
to the display manager with status zero and no emergency. All 1,392
resource samples survived rotation in sequence, 5,000 to 5,020 ms
apart. There were no workload markers.

| Gauge | Third quarter | Last quarter | At completion |
| --- | --- | --- | --- |
| Resident memory, KiB | 230,676–231,268 | 227,700–230,676 | Unmeasured |
| Leased frame slots | 2–4 | 2–4 | 0 |
| Snapshot entries | 3–5 | 3–5 | 0 |
| Import cache entries | 31 | 31 | 0 |

The recorder suppressed 471,497 records. The final four segments yielded
7,099 unique submission and completion pairs with retirement out of
57,326 accepted submissions. Matches appeared in all four quarters,
but in only 16 of 117 one-minute bins. The longest gap between matches
was 2,220 seconds. This supports the teardown check. It cannot establish
a representative latency distribution or growth under a fixed workload.

On Crunch, `~/.local/state/t331/t020-completed.miakuO52` has signed
manifest prefix `f284bbdec5de`. Run `python3 -IB finish.py` and
`python3 -IB strict.py` while the pinned records remain available.

### Paired Present samples on 2026-12-24

The daily recorder allowed the fields of `sophia_x_present_execution`,
but the CLI did not forward that debug event. Even a third full-rate
stream could lose the link when one record name spent its share of a
segment. At `7f3867e0f` the pending reservation carries the original
transaction and acceptance time through execution.

`sophia_x_present_timing` records both transaction IDs, both monotonic
timestamps in microseconds and the bound clock class. Subtract
`accepted_monotonic_usec` from `ready_monotonic_usec` for the interval
from acceptance to the point just before subscriber delivery. Each X
registry samples at most once per second per class. The first eligible
completion after that interval wins. Skips, lost bindings, legacy
completions and presentations without a completion subscriber do not
qualify. A clock class describes the binding. A hardware binding can
still use a retained observation.

Two software Present clients in one guest exercised the binary journal
and its text reader. The first boot ran out of space unpacking the image.
The same image booted with 8 GiB instead of 2 GiB. Both Session and the
export returned zero. The recorder reported zero discarded records,
suppressions and storage errors. Of 240 accepted and 240 ready events,
22 pairs were sampled across 21.85 seconds, all `unclocked`. Each pair
matched its original acceptance time and the new execution transaction.
The full records agreed on client, window token and serial. Eight changed
traces failed verification.

The launcher printed two GPUs for one virtual card driving two outputs.
The captured argument was `virtio-vga,max_outputs=2`. At `2c2e5bdf0` the
launcher and verifier distinguish the selected card count. Argument
checks and verifier fixtures exercised both configurations.

On Crunch the signed bundle `~/.local/state/t331/t020-timing.CkE4B5I8`
has manifest prefix `e70cd404e1ac`. Run `python3 -IB verify.py` there.
This guest checks the correlation and sampling path. The sample favours
the first completion in each interval. Use a named installed mode and
marked phases for a refresh-relative review. Report coverage and clock
classes separately. These timestamps end before the completion reaches the client.
They do not measure display latency.

The first workspace check at `2c2e5bdf0` failed. A protected
notification peer reported unavailable where the test expected a grant.
The same binary passed ten isolated runs. A separate control failed
because the sender could start before the presenter reported ready.
This demonstrates a missing ordering guarantee. The failed log cannot
establish why the grant was unavailable.

At `4422c2a9f` the test waits for the existing readiness marker within
its original deadline. All seven notification cases passed. Neither
admission nor the retry policy changed. The isolated workspace check
at `02cad6c36` passed with 894 successful test summaries. The WM
replacement child reported a connection reset in the test that
deliberately withdraws its endpoint. The parent verified that it
signalled and reaped the failed replacement.

Signed records under `~/.local/state/t331/` on Crunch include the
failed check `t020-gate.3GhpJ8zL` (`6fc1e3e4a83b`), the control and
focused tests `t020-check.l7YBkORG` (`c655f5d7acd9`) and the passing
check `t020-gate2.zCdfphtA` (`c832d2d947ee`). Each prefix identifies the
SHA-256 digest of the corresponding manifest.

### Warmed tab workload on 2026-12-24

Two guests used the [pointer test](#tab-clicks-through-narthex-on-2026-12-24)
programs at `075e7aed3`. Two xterms shared a frame-tree group on the
first of two outputs. After a baseline Enter, eight alternating clicks
warmed the session. Two more phases each issued twelve clicks. Enter
after each click identified the terminal receiving input. The guest
marked the phases at the first button edge and recorded the last edge.

The first run failed the intended delivery check. The checker also
missed the baseline Enter in its expected count. The guest stopped
Narthex on the release of click 20. No focus change followed before
click 21. After reconnection, Left received the line intended for Right.
That run remains separate from the resource comparison below.

The second guest waited for the terminal to record line 21 before
stopping Narthex. Its protected replacement connected at epoch 2 after
1.10 seconds. All 32 clicks delivered the next line to the alternating
terminal. Both Session and driver exited zero.

| Gauge | Before replacement, 6 samples | After replacement, 7 samples |
| --- | --- | --- |
| Resident memory, KiB | 317,368–317,376 | 316,968 |
| Registry buffers and bytes | 2 and 7,913,376 | 2 and 7,913,376 |
| Leased slots | 2 | 2 |
| Snapshot and import cache entries | 0 and 0 | 0 and 0 |

All 23 scheduled samples were present, including warm-up, recovery
and the quiet tail. No leased slots, live capture buffers, snapshots
or import entries remained at completion. This short workload shows
bounded live counts across one restart. It cannot establish allocation
growth over a full development session or installed display latency.

Both signed records live under `~/.local/state/t331/` on Crunch.
`t020-warmed.7SlFA2KW` (manifest prefix `13021a0b54ef`) keeps the
failed sequence and its retrospective check. `t020-phases.1YOaUbAB`
(`40de253a91f4`) keeps the second plan, results and six omission
controls. Run `python3 -IB verify.py` inside each directory.

### Present workload across a shell restart on 2026-12-24

One private guest ran the signed `7f3867e0f` Session build and its
Present workload with the installed Hagia and Narthex programs.
Two clients each requested five presentations per second for
85 seconds after five seconds of warm-up. Guest Narthex stopped
at uptime 52.04 s. The protected shell connection advanced from
epoch 1 to 2 at 53.079 s. The reduced journal retained the new
epoch without a status field. The first checker expected that field.
The revised checker requires both protected epochs in order across
the stop. It rejected six omissions on the unchanged recording.

| Observation | Uptime 25 to 50 s | Uptime 60 to 85 s |
| --- | ---: | ---: |
| RSS in KiB | 244,948 to 244,952 | 245,176 |
| CPU registry | 2 buffers, 614,400 bytes | 2 buffers, 614,400 bytes |
| Leased frame slots | 2 | 2 to 3 |
| Live snapshot and import entries | 0 | 0 |
| Unclocked pairs | 24 | 24 |
| Largest sample gap including edges | 1.192 s | 1.193 s |
| Accepted to ready, observed range | 7.981 to 20.392 ms | 8.473 to 28.302 ms |

The client reported completion. Session and journal export returned
zero. The final native record showed zero leased slots and zero live
capture, snapshot and import entries. The health record reported zero
discards, suppressions and storage errors. The short intervals show
the sampled inventories across one replacement. They cannot bound
all allocations or prove that the replacement drew a frame.

Nineteen cadence records reported 13,333 µs. Of 88 paired samples
across the run, 87 were unclocked and one used a fake clock. None
establishes latency against a native display refresh. The measured
ranges describe sampled server completions only.

The first guest used an incompatible process-accounting option and
depended on live records redirected to the journal. It yielded only
seven timing samples and no restart marker. The second used a timed
restart, checked the workload's JSON result and exported the journal
after shutdown. Both signed records are on Crunch in
`~/.local/state/t331/`. The first is `t020-clocked.TiG3stnr`
(manifest prefix `feb52fcbb613`) and the second is
`t020-wm.2SWzDdot` (`3be13e6af99d`).

## Evidence review is not milestone completion

The [t020/t021 plan](../plans/queue-07-5-close-milestone-14.md) requires an evidence
review before updating product claims. The accepted operator login/logout and
emergency recovery in [t013's investigation](6q35cl9y-normal-login-arms-recovery-without-a-keyboard-rehearsal.md)
remain accepted; a stale earlier paragraph does not require another rehearsal.
The retained session above adds a specific successful teardown and sampled
resource observation.

Missing tab observations, combined Lom descriptor support, exact workload
resource/latency acceptance and the normal-client device boundary remain
separate limitations. A useful next measured workload must record a stable
topology and workload phases, distinguish maximums from distributions, and show
the applicable content/native inventories drain after replacement and logout.
No arbitrary number of clean days replaces those observations, and no milestone
completion is recorded by this audit.

## Joined development gate, September 25

Signed candidate `7c607975515551986da97f52792341d2b80433bd` joins the t069
startup-bundle lifetime correction, the t097 proof-only observer, and this
evidence review. The frontend now transfers its configured device bundle to the
registry once; real connection leases still retain old generations, and the
registry collects an unleased superseded generation on the next install.
The [contained-proof note](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md)
records the observer and its separate, unexecuted hardware command. No normal
session GPU permission or device-loss admission semantics changed.

The candidate includes niltempus's documentation commit
`0e06505b0dd55086972153d766aac8c391207e2c` unchanged. The initial clean-tree
check detected that commit before any stash or checkout; no stash was made.
Its protocol-frontend and 9P documents are preserved independently of this work.

All main-tree checks ran with devices and live sockets hidden, two build jobs,
and exclusive disk caches. Formatting, whitespace, metadata and layout passed.
The default workspace suite passed 4,497 tests, with zero failures and 37
ignored, in 200.835 seconds. The real protected harmless-child CLI fixture and
the proof-verifier corpus passed. The native protocol-family gate passed all
eight phases in 345.769 seconds, including the two pinned Lom lifecycle tests
and `lom_content=complete`.

The frozen peers were Hagia `97ed593e7b6829054f7143cf621ae5fd789bded6`, Narthex
`50b9014d96f675f515b5e092c071427fb8e34423`, and the Lom diagnostic at
`97b6f6345176841ebf0398df468015febe59fd6c`, binary SHA256
`bf32e46e5955131c41aac60f942ce7df69e9ae29c612b18beb4bc6efd2948b04`.
Every repository stayed clean at its signed identity; start and end identities
and the Lom binary hash are identical. This family diagnostic is distinct from
the newer Lom executable pinned for the unexecuted GPU proof.

The 37-file gate bundle is checksum-verified at
`~/.local/state/sophia/development-evidence/critical-sub100-7c607975-main`;
its `SHA256SUMS` digest is
`44cf1f4726e2de3498769b1155f49656c35e1be1b6edf6f1d8dfdad8dcad409d`.
It retains commands, logs, exits, family report, source and peer identities,
cache allocation and the user-document preservation record. These are
development integration results. No GPU proof, live install, reload or physical
acceptance occurred, and no task is closed by this gate.

## Desktop preparation integration, September 25

Signed candidate `5c2dcfeb5707802fe2bc2b4b36f28203a16e6abf` joins the
[t101 component preflight correction](v45ldzp0-two-component-desktop-acceptance-separates-package-preparation-from-attended-retirement.md)
and the [t018 launcher identity repairs](4z5k4d2u-t018-reference-gate-identity-and-tab-profile.md).
CLI preflight now checks each selected component executable and resolves its
optional private config before either WM policy outcome. Private config contents
remain client-owned. The Hagia proof wrappers now bind Narthex correctly,
accept actual checkout roots including worktrees, reject mutable symlink
profiles, pin Cargo's output directory, and pass the hashed Sophia executable
to the native runner. These changes prepare acceptance; they do not execute it.

The candidate preserves niltempus's strategic-roadmap commit `2d654992` and
control-bus documentation commit `97ced0f6` unchanged. Initial main preconditions
stopped when uncommitted documentation appeared; no stash or overwrite occurred.
The inherited 9P crate needed rustfmt only, recorded separately as `93d2b627`.
No 9P behavior was changed by this preparation work.

The main-tree `cargo xtask check` passed in 190.260 seconds with devices and live
sockets hidden, two build jobs and nice level 19. Its all-features workspace
suite passed 5,552 tests with zero failures and 61 ignored; strict workspace
Clippy, formatting, metadata, layout, C wire controls, profile validation,
launcher controls and offline verifier checks passed. It also reverified five
native-session, nine mirror-group and six direct-scanout archives under their
original identities. The hardware pixel proofs explicitly remained unproved
because devices were hidden.

The default workspace suite passed 4,503 tests with zero failures and 37 ignored
in 208.890 seconds on isolated candidate `93d2b62732191efe31ac874396bde905162a42a7`.
All 2,209 Rust workspace/configuration entries are mode/type/blob-identical to
the main candidate; intervening changes are documentation and gate scripts.
The two new native-session preparation controls passed again on the exact main
candidate, as did the separate policy matcher. All repository identities and
the frozen peer binary stayed unchanged through the run.

The earlier isolated canonical attempt passed its all-features tests and
Clippy but stopped at profile binary discovery: the exclusive Cargo target
needed an explicit `SOPHIA_BIN`. The main run supplied that exact built binary.
This setup failure and the earlier formatting failure remain in the evidence;
neither is counted as a full passing gate.

The checksum-verified 51-file bundle is
`~/.local/state/sophia/development-evidence/desktop-preparation-5c2dcfeb`.
Its `SHA256SUMS` digest is
`318ae08636bd5894bfe06c13f7aab3395a691282bee27831d3e47b6457684133`.
It retains command vectors, logs, exits, source/peer identities, the explicit
profile-check binary hash, and the default-suite reuse proof. The t018
reference-capture mode is a separate, unmerged follow-up. No GPU proof, live
install, reload, TTY takeover or task closure occurred.

## Installed component evidence on 2026-12-24

The [t101 package](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t101)
on Crunch is `niltempus-6d4478cbb9fc8c248593`. Integration `95ebc288e`
selects Sophia `63632cfcb`, Hagia `3a3e0ecfd`, Lom `dd1f45adb` and
Bemenu `c5c7be160`. The session build record pins the role binaries.
The signed package record includes the source lock comparison and the
two runtime features, `native-session` and `experimental-native-frame-readback`.
Lom reads a separate user-owned mode 0600 KDL. Its contents remain mutable.

All four running executables matched their installed paths in session
`00000001798128906109-7dc77902-8596-4bba-bf0a-b2555bcfd0fc`. Both outputs
were mapped by 2,188 ms. The launcher negotiated by 2,036 ms. The sample
covered 974 subsequent retirements and no launcher failure.

| Role | Revision | Connection / content grant | Requested GPU | Negotiated GPU |
| --- | --- | --- | --- | --- |
| Lom bar | 13 | 1 / 1 | direct | direct, grant 1 on device 226:128 |
| Bemenu launcher | 10 | 2 / 2 | denied | denied, grant 0 |

Each component had a distinct PID and mount namespace, separate from
Session, and `NoNewPrivs=1`. These observations establish separation and
negotiated permissions. They cannot establish GPU use or every admission
rule. In six guest trials the bar exited before or after disconnection.
The old endpoint retired and its replacement presented on both outputs.
The guests used software graphics. The [launcher check](#launcher-replacement-on-2026-12-24)
covers loss of the other component and tracks the surviving bar.

On scratch copies the installed policy checker refused a wrong Hagia
binary digest and a missing default KDL. Profile preflight refused a
second bar, the retired GPU quota with migration guidance, and a
group/world-writable profile. The first fixture lacked the C SDK manifest
and failed before the mutations. Restoring the manifest made the baseline
pass. Both baseline checks and all five diagnostic checks then passed.
Bean passed 42 desktop profile tests, 10 component tests and 13 application
diagnostics tests on the same Sophia source. The latter include private
stderr, flood and blocked storage, launch accounting and a catalog spawn
without display I/O. A later sample of this login recorded two application spawns. Only
aggregate counts were retained, with no private application names or
stderr. A spawn does not prove that a window appeared. A terminal change
by reload in the installed session remains unverified.

### Install, normal login and rollback on Crunch

In the signed package directory verify `./deploy --check-only`. With
explicit approval and the desktop logged out, use
`./deploy --install && ./verify-installed` in a local terminal. Select
the normal desktop at login and check `./verify-live`. These steps passed.
The initial timing run left two frames ambiguous. Full history resolved
all 2,120 and the steady guest missed no slots over 2,000 intervals.

To roll back this pair, log out and check `./integration-root/tools/desktop status`.
Confirm the current ID above and previous ID `niltempus-2262cad91e7bbfa6aaf1`
before authorizing `./integration-root/tools/desktop rollback`. Check status
again for the swapped IDs, verify the active release's SHA256SUMS from its
directory and use the normal login. Both packages use Lom and Bemenu.
We verified both installations without switching back. A separate Narthex
profile and run are still needed. The packaged artifact is `11eb03328`.
Never select it alongside the two components.

Signed evidence under `~/.local/state/t331` on Crunch

| Directory | SHA256SUMS digest prefix | Scope |
| --- | --- | --- |
| `normal-63632cfcb-jJwUCQ81` | `a44f418ffbff` | Package, role hashes, rollback base, guest results |
| `t101-startup.cY74wbYm` | `c43636318da3` | Installed paths and startup counts |
| `t101-grants.KZFzFThK` | `2620deaf3b56` | GPU grants and namespace observations |
| `t101-launch.Maob9K3p` | `56e66708284a` | Installed application spawn counts |
| `t101-offline.PgZCFmRv` | `d1d1b516eee0` | Offline checker, diagnostics and Bean results |

### Terminal change and descriptor startup on 2026-12-24

One isolated two-output guest booted the installed component binaries.
Two guest profiles differed only in the executable for the terminal
binding. The first command wrote a marker and installed the second
profile. After the reload shortcut, Session reported profile and launch
generation 2. The terminal shortcut then ran the second marker program.
The original bar presented on both outputs and the original launcher
presented on one without a second negotiation. Four altered records
failed verification. This covers command selection with synthetic input
and guest programs. The installed login still needs a real terminal
change. Its configuration stayed untouched.

Session returned zero and recorded clean cleanup. Bemenu reported a
service failure at 20.81 seconds, the timestamp of bounded shutdown.
The no-reload guest had the same line at its own deadline. The cause
remains unconfirmed. See `~/.local/state/t331/t101-reload.8fYAujNG`
on Crunch, signed manifest prefix `f2575040bf52`.

The separate Narthex profile passed policy preflight. Its guest failed
at startup because the test command retained the daily component frame
options. [Frame transaction validation](../../../crates/sophia-session/src/live_session/config/frame_transactions.rs)
requires an independent bar and excludes descriptor clients in that mode.
The guest process returned 1 even though QEMU returned zero. The original
check failed on the missing negotiation. No second boot was attempted.

The argument-only check reproduced the refusal. It accepted the same
standalone profile after omitting `--experimental-native-frame-transaction`,
`--experimental-native-frame-terminal-only` and
`--experimental-native-frame-lean` together. The profile, checker and
failed result are under `~/.local/state/t331/t101-narthex.69Bo789Q`,
signed manifest prefix `55062fbe8110`. Use the descriptor settings only
for a separate reference login. The daily component profile is unchanged.
That run established no Narthex negotiation, presentation or recovery.

### Descriptor negotiation and tab profiles on 2026-12-24

One new guest omitted the three component flags. The seven program hashes,
kernel, guest base and profile matched the failed run. Narthex negotiated
revision 8 on protected connection 1 and Session returned zero with clean
cleanup. **The presentation check failed.** Both native startup modesets
preceded negotiation. Neither output had a visible descriptor candidate.
The unchanged verifier rejected the empty set. No second boot followed.

The fixture had no startup clients and only a logout binding. It never asked
for a switcher. The [switcher action](../../../crates/sophia-session/src/live_session/owner_loop/policy_input_phase.rs)
requests the initial candidate. The request in the
[service loop](../../../crates/sophia-session/src/live_session/owner_loop/physical_input_loop.rs)
follows an activation. A future check needs eligible windows, an explicit
switcher action on each output and a fresh connection after shell loss.
The signed records are in `~/.local/state/t331/t101-descriptor.XXL2gTJ8`
on Crunch, manifest prefix `b12c4ac3dc89`.

For t018, four scratch profiles declare two xterms, a switcher binding
and the ordinary WM tab shortcuts. The installed Sophia and Hagia accepted
`frame-tree`, `notion`, `i3` and `split-tree` in policy and argument checks.
Hagia refused each copy with an unknown layout. The checks ran offline
without starting a desktop. This leaves tab behavior, t039's installed
recovery and the t101 rollback demonstration open. See
`~/.local/state/t331/t018-profiles.D79hXWl9`, signed prefix `056cad4ff6d1`.

### Narthex switcher recovery on 2026-12-24

One isolated two-output guest used the same seven programs, kernel and base
image as the [empty desktop](#descriptor-negotiation-and-tab-profiles-on-2026-12-24).
The i3 profile started two xterms. The broker committed two distinct
redacted descriptors before the first shortcut. Both outputs presented
startup frames.

Narthex presented the switcher on output 1 at 8.51 s. Session triggered
the controlled restart with pixels retained. A new protected revision 8
process connected at epoch 2. One injected click produced no activation.
Its location does not establish a hit on a retained target. The next
shortcut presented on output 1 at 10.66 s. Session reported clean
teardown and exited zero.

**Recovery passed. Two-output presentation failed.** The
[shortcut handler](../../../crates/sophia-session/src/live_session/owner_loop/policy_input_phase.rs)
requests the candidate on Session's primary output. Moving the pointer
alone does not retarget that request. To test the other head, first
establish which output the request names after a primary output change.
This guest supplies no installed rollback, tab matrix or device evidence.

The initial evidence filter dropped the protection flag and the checker
failed at admission. Reprocessing the same serial log restored only three
`protected=true` fields. The checker changed only its input filename.
It rejected all seven altered copies and failed the final output-set
assertion on the actual run. Both verdicts are in the signed Crunch bundle
`~/.local/state/t331/t101-switcher.QgY4zunb`, manifest prefix
`289a9ab1e406`. No second boot followed.

### Launcher replacement on 2026-12-24

A separate two-output guest ran the eight pinned component-trial binaries.
After the first launcher presentation, the guest killed only its picker.
Session recorded disconnection at the action stage and released the old
endpoint. The replacement negotiated connection and content grant 3.
A second open presented on that grant. The bar continued presenting on
both outputs with its original connection and grant 1.

The single catalog entry ran a marker once. It exited zero before window
admission, which Session recorded as a failure. Dispatch was observed.
Mapped-window focus and stale-action refusal were not exercised. Bemenu
again reported a service error in the same 10 ms tick as bounded shutdown.
Session returned zero and reported clean cleanup.

The first checker failed because it expected a space where reduction left
a newline after `bounded_complete`. A separate checker used the unchanged
records, also required the disconnection and process start, and rejected
six mutations. Both verdicts remain in
`~/.local/state/t331/t101-launcher.EWmP1f0Z`, signed prefix `da87f9cdd23d`.

The offline workspace check at `4e47ab7e3` passed the launcher controls
for exact prepared and presented identity, superseded generations, and
refusal of an old target after the launcher lost its output. The
[coordination test](../../../crates/sophia-session/tests/support/component_reconnect/coordination.rs)
also required a fresh press to reach the surviving panel. Its fixture
supplies protection evidence. The guest tested actual peer processes.
Neither establishes focus on a newly mapped catalog application.

### Installed desktop and reference guests at eb3bf797c

On 2026-12-24 Crunch ran `niltempus-e0c40c629c30d0563944` with Sophia
`eb3bf797c` and integration `41f5b4e7b`. The running Sophia, Hagia, Lom
and Bemenu executables matched the package. Both outputs committed.
Lom negotiated direct GPU access at grant 1, device 226:128. Bemenu
negotiated at grant 2 with GPU access denied. The live check saw 267
retirements after launcher negotiation. It did not observe a launcher
opening. The preceding release matched its rollback store.

**Launcher startup remains unexplained.** In the first package guest
Session recorded the WM action at 4.79 s, both bars at 4.80 s and no
launcher frame. Its filter omitted `sophia_native_launcher`. A separate
guest waited for both bars and saw a launcher frame 10 ms after the action.
In three original panel loss cases, launch revocation preceded process
exit. The wire case failed its required disconnect ordering. All three
retired their endpoint and the new bar drew on both heads. A separate
suite killed the panel only after the launcher drew. It passed the
unchanged exit and lock checks, including 32 altered logs. The forced
process-first case required two attempts within its four-attempt bound.

Four diagnostic boots retained launcher outcomes. One sent the shortcut
on negotiation, three at scheduled offsets of 0, 15 and 30 ms after
negotiation and both initial bar preparations. The WM action preceded
both bar presentations every time. Each request had one send, one
`open_presented` and a corresponding launcher frame, 30–60 ms after
the action at 10 ms clock resolution. The checker rejected 16 mutations.
This rules out requiring both bars to have drawn. Keep the original
failure open and retain the fixed launcher outcomes on future trials.

**Focus after replacement passed.** A separate guest killed Bemenu after
its first presentation. Session retired the endpoint, kept Lom on grant 1
and presented the replacement on grant 3. The only catalog entry started
an xterm with a line reader. After a surface focus commit, a virtual Enter
produced two routed key edges and one empty line inside that terminal.
Both bars continued presenting. Ten altered records were refused.

**Terminal reload passed in the guest.** The terminal command started an
xterm on each side of the reload. The two child programs reported distinct
markers in order across profile and launch generation 2. Both original
connections persisted. Both bars and the launcher presented after reload.
Four changed logs failed. The host preflight needed host copies of the
paths to the roles and their configuration files. The guest retained its
own paths. Offline checks on this release also rejected the five package
and profile mutations listed above.

**Narthex followed the selected head.** Two separate i3 guests started
two xterms with Narthex as the only shell. Their profiles differed only
in which output set `focus-at-startup`. On each head, a protected revision
8 peer presented, was replaced, then a different process on epoch 2
presented on that same head. Each verifier refused seven altered logs.
The intervening click produced no activation. Its position does not
establish a hit. This covers each startup selection separately. It leaves
a change of target within one session untested.

The following signed bundles are under `~/.local/state/t331/` on Crunch.

| Evidence | Directory | SHA256SUMS prefix |
| --- | --- | --- |
| Release and original failures | `normal-eb3bf797c-6aho3pFL` | `edbdcf6a00de` |
| Live login | `live-eb3bf797c.tdfr5tv4` | `07e214bcdf19` |
| Startup diagnostics | `t101-startup-eb3.xuZC0kEp` | `8f59652adb96` |
| Replacement and focus | `t101-focus-eb3.XUJUZZt6` | `ce6198d856fe` |
| Reload and offline checks | `t101-reload-eb3.8Qc1mmRt` | `875a7773b112` |
| Virtual-1 | `t101-target1-eb3.S814EUu4` | `d71b0210d175` |
| Virtual-2 | `t101-target-eb3.1A64nIyp` | `50c3135a13d6` |

The guest runs used virtual input and software graphics. The installed
login still needs a real terminal reload and a separate Narthex rollback
demonstration. Its profile and active components were left untouched.

## Protected role admission on 2026-12-24

The first t033 gate at `cc72658bc` failed to compile three protected
launch tests. They had substituted declared test evidence for the real
supervisor and called a helper shadowed by the domain variable. Its seat
guest passed but did not exercise lock or output admission. The signed
failure is in `~/.local/state/t331/t033-blind-role-domain.NTIRaOo6`
on Crunch. Commit `3e6a54006` restored the three protected tests and
labelled the unprotected transport fixtures explicitly.

The signed integration `8e1ec957d` passed the offline workspace check on
Bean with 894 passing result summaries. It covered absent and wrong
role evidence, dead assignees, queued connections from dead peers,
protected lock and output reauthentication and lock replacement.
The log is `~/.local/state/sophia/integrated-8e1ec957d.TQR1JNOp/full.log`
on Bean, SHA-256
`5fe5e5fee61cfbcbec10e4c6c50e7d5f7f3b2972de0914242af299d7db86e66b`.
This gate had no render node. Optional external peer tests require
their own binaries.

On Crunch a separate test patch against `3e6a54006` launched two
protected output authorities against the same service. Replacing the
first cut off its retained read. A stranger was refused. The second
connected at epoch 8 after epoch 7, and revocation left zero admissions.
The first client did not attempt a new connection. The experiment passed
once and in 30 repeats of the built test. The patch and results are
in `~/.local/state/t331/t033-output-replacement.KRgRMTQ6`, signed
manifest prefix `f42782210e46`. The patch is separate from the merge.

The [role socket](../../sophia-policy-ipc.md) checks a role in evidence
provided by a trusted supervisor. This prevents silent omission of the
domain. A host without Bubblewrap was not exercised directly.
