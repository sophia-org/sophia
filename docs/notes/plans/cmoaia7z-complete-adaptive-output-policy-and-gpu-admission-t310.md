---
id: cmoaia7z
date: 2026-10-09
kind: plan
tags: [plan, milestone]
---
# Complete adaptive output policy and GPU admission (t310)

## Scope and exit

niltempus approved implementation on 2026-10-09, choosing safe fallback for
unsupported output preferences. This completes t310 beyond its accepted startup
port fallback. The exit is an installed desktop that survives ordinary output
loss, return and port movement while keeping workspaces reachable, restoring
their configured affinity when the preferred output returns, and never opening
a GPU excluded from the session. Deterministic checks and attended physical
acceptance remain separate requirements.

Session owns desired output policy and GPU admission. Engine owns hardware
activation, presentation and coherent topology publication. The WM receives
opaque output identities, geometry and policy keys. It owns workspace placement;
no client-specific behavior or new WM protocol is introduced here.

## Task details

### t310 policy

Use one pure resolver at startup, profile reload, hotplug, seat reacquisition and
native recovery. Keep the saved candidate separate from the committed realized
state. Strict profiles preserve settings and startup/reload refusal behavior;
runtime absence waits for the required display without choosing a fallback.
Adaptive profiles use
advertised safe settings when mode, refresh, scale, transform or VRR preferences
are unsupported. Prefer the advertised preferred timing; otherwise choose the
advertised timing nearest 60 Hz, then largest pixel area, with deterministic
ties. Never invent a timing or overwrite the saved preference.

Explicit output exclusions always win. Unnamed outputs remain off under
`inherit-sophia #false` except for the last-output fallback. Retain an eligible
current fallback; otherwise choose deterministically, skipping unusable heads.
An incomplete mirror group is unavailable as a whole. Keep valid positions;
if adaptive changes cause overlap, pack logical groups into a deterministic row.
Startup focus must not steal focus during runtime changes.

No eligible output produces a typed waiting state. Runtime retains application,
WM and workspace state, releases held input safely, and keeps session control
responsive. Startup waits before readiness and application launch. No invented
display is published. Returning hardware restores desired preferences through
the same resolver.

Add stable GPU exclusion to Session configuration, for example
`exclude-gpu "pci-0000:16:00.0"`. Match the exact udev `ID_PATH`; exclusions only
narrow the session's seat and tolerate absent hardware. Filter KMS, render
inventory, topology monitoring, image import, DRI3 export and shell GPU grants
before opening nodes, and revalidate identity and seat at open time. Carry GPU
and connector identity together; permit a GPU qualifier on named outputs and
refuse ambiguous bare connector names. GPU admission and output disablement
remain separate controls.

Configured policy keys, mirror membership, availability and GPU exclusions are
session identity. Decline identity-changing reloads before staging a replacement
WM. Hardware movement may transfer a realized key atomically, with one enabled
logical owner at a time. Reconcile capabilities before activation; never briefly
light every connected head. Publish geometry and realized keys at one topology
generation after the existing test/apply/rollback and presentation barriers.
Stale completions cannot publish. A failed adaptive startup activation gets one
bounded conservative attempt. Runtime refusals use the finite rescan backoff
series, retaining conservative settings through its remaining attempts.

For a replacement with no viable owner, that attempt keeps one admitted logical
group (the focused group, otherwise canonical connector order), with complete
mirrors, unit scale, normal transform and VRR disabled. It chooses an advertised
timing nearest 60 Hz, then largest pixel area, without changing desired policy.
Startup's allowance covers TEST refusal, construction and failed first activation.
Runtime hardware refusals use 250/1,000/4,000 ms retries before waiting for an
external trigger; success is a completed resume, not merely construction.
Unavailable outputs instead retain a five-second admitted probe after the short
series, while the seat is active. Waiting uses its own cadence count and does
not consume the finite refusal allowance. A failed probe or seat open is unknown
availability; it follows the slow cadence without spending or resetting that
allowance by pretending a monitor returned. A changed bounded failure identity
is reported without resetting cadence, so alternating probe errors cannot
create a permanent 250 ms polling loop.
The five-second period favors recovery latency and may keep a GPU with a
five-second autosuspend delay awake. Waiting is logged during the short series
and on entry to slow probing, then only after a notice or changed outcome.
A new topology, seat or profile notice can
resolve desired preferences again. In-place reloads retain their existing
known-working rollback target instead of tearing down a viable desktop.

The first attended same-port cable test on `3ef3d5b77` failed on 2026-10-09:
reconnection produced a burst that retired the just-resumed owner, followed by
two immediate refusals and a black desktop. A subsequent VT return panicked
while closing an adopted replacement whose evidence owner was never opened.
The successor coalesces notifications for a bounded 250 ms before rebuilding,
uses the delayed runtime series, preserves bounded refusal codes, and pairs
with the evidence-owner ordering fix. Exact hardware refusal remains unknown;
another attended check is required after the combined gate and release.

The second physical check, release 219 at `28b76f7ef`, also failed. The GPU
runtime-suspended after the last unavailable probe and did not report the
reconnected DP-2 until the attended VT switch woke it. The replacement then
resumed, but later hotplug notices retired it and four preflights refused with
`stage=validation validation=rejected`. No evidence-owner panic recurred. The
preflight submitted connector/CRTC state without a primary plane, so its answer
depended on an existing framebuffer. The successor needs the slow availability
probe and complete-plane validation with its own resources and retained errno.
The source explanation and captured observations remain distinct; the rejected
kernel errno was not retained by release 219. Physical acceptance is still open.

### Persistent services and replaceable display attachments

This is the monitor slice of the [one-core public-role proposal](../decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md)
and [Plan 9 integration concept](../concepts/ernn0bkv-plan-9-integration-points-for-sophia.md).

niltempus approved this Plan 9-inspired continuity scope on 2026-10-09. Session,
application admission and window identities, desired layout and workspace
affinity, committed scene state, and retained images outlive a physical output.
The native owner and its presentation bindings do not: replacements have fresh
generations. Old input routes and output-bound grants are invalidated; they
cannot acquire a successor's authority by retaining a handle. An unplug does
not create a dummy monitor or complete a Present that did not occur. Existing
bounded service and custody failures retain their defined handling.

Public role connection epochs and physical output generations are distinct.
Existing pinned inspection snapshots remain immutable historical bytes; keeping
one open does not certify a currently attached or presented head. Output protocol
revision 1 requires at least one head, so runtime Waiting must not be encoded as
an invalid empty topology or as a fabricated lit display. The last presented
snapshot and current availability need separate descriptions.

The later t257 status surface should expose availability, recovery stage,
current owner generation, last presented generation, next retry and bounded
failure identity, updated on transitions and probes rather than per frame.
t318 composes role namespaces without silently rebinding retained fids; t319
binds capture grants to an output/presentation generation and defines stale or
revoked grants, including lock revocation. These interface extensions are
outside the next physical recovery gate. Existing metadata-shell presentation
grants still revoke and reconnect by their current contract; this repair does
not claim to preserve every output-bound role connection or add a 9P frontend.

The immediate implementation is admitted rediscovery, complete-plane validation
and bounded refusal reporting, with the existing publication and input barriers.
Fingerprint-based suppression of unchanged topology notices remains a follow-up.

### Integration and proof

The third physical candidate is prepared as release 222,
`niltempus-0f783c805f8040c77adc`, pinning signed Sophia `ada93fd4b` and signed
niltempus `edb449458`. Gate 221-02 passed 7,498 tests with zero failures and
101 ignored; CLOSURE is `a7c67ca0bb8e3b89104276bbc611ae3bf6f36e3d65d96fca68365e92e9ae21ff`.
Gate 221 remains stopped at SDK contract-copy drift. Its correction restored
the SDK-owned spec; the lifetime extension is recorded here and in the linked
9P notes. Runtime code is identical to `415bc88f0`.

Release checksums, source/profile preflight, unchanged non-Sophia pins and
graphics closure were verified. Install and explicit recovery commands are in
`~/.local/state/sophia/development-evidence/t306-01/222-bare-metal-release/READY.txt`.
The default rollback after installing 222 returns to physically failed 219;
READY also names the still-installed pre-t306 release. niltempus installed it
and relogged before source promotion.

The first two attended checks on release 222 returned the display in the same
Session: same-port unplug/replug, then a live move from DP-2 to DP-1. Session
`00000001791584192075-efb96437-173b-4184-9372-57e199d4edcf` and PID 7778 remained
live on the release executable. The first replacement presented with fallback;
the second committed with zero adjustments and presented at 120 Hz. The
preserved logs show no seat transition or runtime fatal during either test.
These are display-return and session-survival observations, not completed
KVM input, pointer, lock/unlock or workspace-affinity acceptance. Those checks
remain, as does the same-topology realization-publication gap described in the
[investigation](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#release-222-attended-cable-return-and-port-move-2026-10-09).
Evidence: `t310-runtime-20261009/physical-return-03`, manifest
`32683bb2d2857ac0b89710d12ebce238c73eca1007f02b4d5245b042fabcf852`.
No t306/t310 closure or master promotion follows from these two checks alone.

niltempus then confirmed normal pointer and keyboard shortcuts and reported
survival of the requested locked cable-return test. Owner 4 resumed in the same
Session with lock epoch 1 recorded before loss and after return; application
presentation continued. The retained log omits lock status and coverage fields,
so it is not an independent proof of coverage for the replacement topology.
The snapshot and limits are recorded in the linked investigation. A subsequent
unlocked KVM away/back also survived: the log records removal of eight input
devices, their replacements, a new display owner and post-return routed keys.
The subsequent locked KVM/USB return also survived through unlock in the same
Session. This completes t306's attended recovery sequence on this desktop;
its exact evidence is in the [KVM investigation](../investigations/kdleagg3-kvm-output-and-usb-loss-returns-the-desktop-to-greetd.md#release-222-physical-acceptance-2026-10-09).
t310 remains open for qualification of the same-topology ledger/capability
publication repair and its broader workspace-affinity/policy exits; t297 retains
its wider lock checks. The repair compares the replacement authority payload
with the published snapshot at the current epoch. Equal payloads settle the
new owner's realization after its presentation barrier without republishing;
changed advertised modes, VRR or mappings advance the epoch and publish. The
CPU evidence is in the [investigation](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#same-topology-publication-repair-2026-10-09).
Same-topology lock coverage also
needs an owner-aware evidence identity; its present dedup key omits the native
owner, so the earlier cover cannot prove the replacement owner's presentation.

The test must recover without a VT workaround. A separate read-only follow-up
found that requesting a VT switch while already Waiting with no native owner
overwrites a held renderer-image handoff with `None` in `lifecycle/seat.rs`.
Its content consequence and repair need their own regression under
[t322](../investigations/kdleagg3-kvm-output-and-usb-loss-returns-the-desktop-to-greetd.md#t322-zero-output-vt-handoff); it is not fixed
by 222. Evidence: `t306-01/followup-seat-vt-handoff-01.txt`, SHA-256
`10d81b19e05c17bc919f1daa17627fb25aa219d997ca86cd65952cd7f332110f`.

Implement configuration and admission independently from master. Integrate runtime
changes on the gated t306 continuity candidate. Claude owns retained images,
suspend/resume, lock coverage and t306/t307 evidence; coordinate before editing
`owner_loop/topology_phase.rs` or `output_topology_owner.rs`.

Device-free tests cover strict controls, safe settings, unavailable and unusable
heads, exclusions, sticky fallback, return restoration, mirrors, deterministic
placement, policy-key uniqueness, focus, GPU renumbering and foreign seats,
identity-changing reloads, no-output waiting and stale completion rejection.
Exercise session transitions and lock barriers on the combined candidate; run
the full isolated repository gate and layout checks. Keep bounded output-policy
diagnostics durable. Client-specific workspace checks belong in the desktop
integration repository.

On 2026-10-09 niltempus removed QEMU qualification from the t306 release gate.
After the renderer-content repair and its failing-without-fix CPU regressions,
run one full isolated gate on the combined recovery candidate, build its matched
desktop release, and perform the attended physical KVM loss/return check. Capture
the AMD driver, Mesa identity and session log. The separate t307 virgl/Mesa work
does not block this path; the stopped 211, 213 and 215 guest records retain their
original dispositions. The physical check supplies the remaining continuity
evidence for this desktop, without asserting that the QEMU environment qualifies.

Release the profile and Sophia pin together in niltempus, preserving the seat1
rule and HDMI exclusion as defense in depth. Record exact installed and rollback
identities. Attended acceptance covers between-boot port moves, runtime loss and
return, every head absent, locked transitions and workspace migration/restoration.
Only then close t310. EDID monitor following, docking presets and display
confirmation UI are outside this task.

### Remaining policy qualification (2026-10-09)

Release 222 supplies the accepted cable, port-move and unlocked/locked KVM
continuity evidence. The subsequent installed `96cb6d6d8` release also survived
zero-output Waiting, a requested VT away/back, and reconnection with working
keyboard and pointer. That sequence committed the replacement under authority
epoch 3 after startup epoch 2; it does not demonstrate the equal-snapshot
commit-only branch. The publication repair's deterministic controls establish
equal-snapshot settlement and changed-capability republication separately.

The remaining workspace-affinity check requires two admitted logical outputs.
The daily niltempus profile assigns all six workspaces to policy key 1, so a
single-display recovery cannot establish migration to a surviving display.
Prepare a temporary qualification profile with two explicit connectors on the
admitted AMD GPU, keys 1 and 2, and workspace sets 1–3 and 4–6. Preserve the GPU
exclusion, disabled HDMI-A-2, component pins and accepted rollback. Identify the
second monitor's actual connector before preparing the profile; no connector
is guessed and no excluded GPU is enabled. Adding a policy identity requires a
separately prepared profile/session, not an identity-changing live reload.

Put recognizable windows in both workspace sets. Removing the key-2 display
must leave its workspaces and windows reachable on key 1; returning it must
restore the configured affinity without duplicate ownership, lost windows,
broken input or startup-focus theft. Also bind a same-port return without a VT
transition to its actual replacement owner, publication epoch and committed
record. If a physical capability-change claim is made, preserve the changed
advertised snapshot; a reconnect alone does not establish that difference.

Existing Sophia controls cover safe settings, sticky fallback, preferred return,
exclusions, mirrors, coherent keys/geometry, focus and publication. The installed
Hagia source has workspace assignment and unplug/replug checkpoint tests; this
inventory is not a new Hagia test run. Client-specific acceptance belongs in
niltempus/Hagia. The old niltempus output-topology shell runner counts excluded
connectors and assumes fixed epochs, so it cannot verify this profile unchanged.
Do not relax admission or reuse its counts as proof.

The read-only boundary and source inventory are frozen as
`t310-policy-acceptance-01`, manifest
`6bef029a11cf0e22b93d4c87edcc5fd176975a4fe074e2a6b04116aa325fbed4`.
No new hardware run or installation is claimed. QEMU/private Mesa work and
repetition of accepted KVM survival are not prerequisites for this policy check;
t297's broader lock matrix remains separate.

#### Two-output profile prepared

niltempus connected the second monitor. Read-only sysfs and udev records show
DP-1 (2560×1440) and HDMI-A-1 (1920×1080) on admitted GPU
`pci-0000:03:00.0`; HDMI-A-1 remains disabled under the current one-output
profile. Signed niltempus candidate `7fec163d047f4556635c0e27f5fc9cb62e39f65d`
changes only the desktop profile: DP-1 keeps key 1 and workspaces 1–3, and
HDMI-A-1 gains key 2 and workspaces 4–6, at scale 1 to the right. Both selectors
name the admitted GPU. The other GPU exclusion and HDMI-A-2 disablement stay.

The temporary release `niltempus-642f4b984163c5317d49` built successfully offline
and passed Sophia/Hagia profile preflight. All ten packaged executable files
are byte-identical to the installed release; every component pin, including
Sophia `96cb6d6d8`, and the Mesa/libdrm closure remain unchanged. The accepted
runtime's gate remains the code evidence; this is a configuration-only build,
not hardware or workspace acceptance. The newer passive diagnostics are not
included. The branch is local and the daily profile is not promoted.

Frozen `t310-two-output-release-01` has manifest
`035b58ab815169401ba4675e36bc2cddea3cecfe8f94a631107633f3bce5b180`.
Its `READY.txt` names the store artifact, first-login checks, workspace loss/return
sequence and explicit rollback to accepted `niltempus-01fa4c74950b5a998db9`.
The release is prepared, not installed; the new output and workspace identities
require a fresh login. First verify both outputs, then remove only HDMI and
check that its workspace set remains reachable on DP before testing restoration.

The temporary profile was subsequently installed and reached both outputs,
but the first workspace check ended the session before the requested unplug.
The recorded fatal is stale click-focus admission after an empty layout commit;
see the [diagnosis and CPU repair](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#two-output-workspace-check-stopped-on-stale-click-focus-2026-10-09).
Preserve that failed run. Gate the narrow Session repair, prepare a matched
successor, then verify ordinary workspace switching before continuing the
two-output loss/return sequence. t310's physical exit remains open.

Signed repair `a41140cfdc52ffd874f9bb813e943ee22bae181e` passed one full
device-hidden gate: 538 Rust summaries, 7,520 passed, zero failed and 101 ignored,
with the remaining tooling checks passing. The tests establish stale-request
admission and held-click discard; the physical workspace sequence still needs
the matched successor release. Frozen `t310-stale-click-focus-01` has manifest
`5c4ce90be5ba7bab0df383cf12a1b4d08657039d707372a9bba5b4854f9aa287`
and CLOSURE `cdcda8668e851fea6a63d6becc79a8443730f8d774dcbcc6e490aefea1cc96da`.

Matched successor `niltempus-8d6e5625f4bb8dec290e` is built and verified,
not installed. Signed niltempus qualification `29592f781c18763b3646516d1b2dbaae209ed741`
moves only the Sophia lock node from the failed profile candidate; the profile,
peer executables and Mesa/libdrm paths are unchanged. The new Sophia executable
is `f3d620153eb5ba96c97cb7e2d184ef91fef457211b818c74a31739983add58e7`.
Release checksum and profile preflight checks pass. Frozen
`t310-stale-click-focus-release-01` has manifest
`bf4e8d1de6938c71a4e9ad2e5083b8336a31dbcc28069e08ea1b5a2db1aadbc8`;
`READY.txt` gives installation, the initial workspace-only check and explicit
one-output recovery. Installing over failed `642f` makes automatic rollback
point at that failed candidate, so recovery names accepted `01fa4` explicitly.
The niltempus qualification branch stays separate from its daily master.

That successor was installed, but the workspace baseline stalled while admitting
a new terminal on the smaller output. The retained first frame exceeded that
output's bounds; reconciliation requested smaller pixels before the client
received its first Present completion. Closing only the new terminal with
niltempus's approval restored layout progress, and niltempus confirmed keyboard
recovery after Super+1. The session remained alive, and no cable test followed.
The [incident and CPU repair](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#two-output-first-frame-admission-blocks-workspace-input-2026-10-09)
keep source-derived causality distinct from the bounded live capture.

Gate the exact-candidate admission repair, prepare its matched two-output
release, and repeat the ordinary workspace baseline first. A retained ordinary
first frame may temporarily exceed its assigned display and be clipped there;
only its real retirement releases the temporary extent and permits the standing
resize. This grants no sibling-output authority and changes no fullscreen rule.
Physical workspace migration and restoration remain t310's open exit.

Signed repair `61fbd1aa8` passed the full isolated gate (7,528 Rust tests,
zero failures, 101 ignored, plus lint/layout/tooling) and is on Sophia master.
Frozen `t310-oversized-admission-01` records the valid old-path regression and
the gate; its CLOSURE is
`9ed2fb45ecc5a25e3edef910689edc61c69982e332957fdf740489b6dfc8c95c`.
The qualification pin moves only Sophia on the same two-output profile; daily
niltempus master remains the accepted one-output configuration.

The matched release `niltempus-9244cd92794032e23aa3`, signed integration
`be9bb1e54`, is ready but not installed. Package checksums, source identity,
profile preflight and unchanged peer/graphics checks pass. Frozen
`t310-oversized-admission-release-01/READY.txt` names the exact artifact and
accepted `01fa4` recovery; its package manifest is
`064b75f5df6bfac1eb0ebc575c078770cf5908a6716735f6e593fa2236054995`.
Leave both monitors connected for the first check of workspace switching and
new-window admission. A passing CPU gate does not close physical t310 acceptance.

The `9244` release was installed and passed the workspace/typing baseline on
both monitors. Removing HDMI then ended the session during replacement topology
publication; this is a failed loss test, preserved as
`t310-two-output-attended-03/hdmi-loss-01`. The
[occupied-output scene diagnosis](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#occupied-hdmi-output-loss-rejects-the-replacement-scene-2026-10-09)
has a matching `InvalidOutput` regression: retained windows still named the
removed display in the new scene. Keep those windows unassigned for policy,
gate the narrow repair and build the same two-output profile with only Sophia
updated. Physical migration and restoration remain unaccepted; no new cable
test is needed on the failed release.

The repair and the separate lock-test timing correction are now on signed
Sophia `adfecd4e1`, merged and pushed. Successor gate
`t310-output-loss-scene-02` passed (7,530 reported Rust passes, zero failures,
101 ignored, plus SDK/lint/layout/tooling). Matched
`niltempus-9d9413c9aeb19a0bdace`, integration `80bf27e1d`, is built and verified,
not installed; `t310-output-loss-scene-release-01/READY.txt` gives the exact
install and accepted one-output recovery commands. Its manifest is
`20210e42f18ab02c3e4bcb78f775fa81c517f5514aecef26feed0a2a584b5aa2`.
Start a fresh session with both displays connected, verify ordinary input,
then resume the attended HDMI-loss and workspace migration check. t310 stays
open until that physical sequence succeeds.

The installed `9d9413` then passed ordinary two-output use and occupied-HDMI
loss: niltempus reached workspace 4 on DP and typed in the migrated window.
HDMI return failed with missing workspace labels and held input. Native heads
readied, but Hagia restarted repeatedly before replacement publication. The
approved stop returned Crunch to greetd; niltempus can continue from the X13.
The [return diagnosis](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#occupied-hdmi-loss-passes-return-restarts-policy-2026-10-10)
records the distinction between the real checkpoint, supplied return snapshot
and unavailable original client error.

Hagia h018 repairs stale fallback focus history when windows return to their
preferred output. Signed `ed2f30060` passes both failing-without-fix regressions,
the retained-checkpoint cases and its full device-hidden gate. Keep Sophia
`adfecd4e1`, the two-output profile and all other integration inputs fixed when
building the successor. First confirm normal labels and input; then repeat
occupied-HDMI loss, use the migrated workspace on DP, switch back to workspace
1, and reconnect HDMI. Acceptance requires the same window and workspace
affinity on HDMI with keyboard and pointer usable and no policy restart loop.
Keep the two-output profile off daily master until that return succeeds.

The matched successor `niltempus-66f68ee2cef161b3829d`, signed integration
`a8067a043`, is ready and not installed. Frozen
`t310-hagia-output-return-release-01/READY.txt` gives the exact install and
accepted one-output recovery commands. Only Hagia changes among the ten
executables; profile geometry, keys, graphics libraries and Sophia remain fixed.
The release manifest is
`54ce8a704ba10a47ed6b03e52bd2ec4258bb4869a64350c644fd37c199c3e80b`.

Installed `66f68` passed the baseline and occupied-HDMI loss. Return reached
Hagia's committed restored layout without a restart, then Sophia exited with
the recorded error `forced repaint waits for an existing distinct retirement`.
The [forced-repaint diagnosis](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#restored-policy-commits-forced-repaint-ends-the-session-2026-10-10)
preserves that failure. Runtime topology must schedule its observation repaint
through ordinary cadence so existing retirement custody can finish; scheduling
alone never counts as presentation. Keep the new Hagia pin and profile fixed,
as in the matched successor `niltempus-d59a72c27a32a2c05e27` (Sophia
`6fd66325b`, integration `dc57e532`), now built and uninstalled. The full isolated
gate passed 7,533 tests with zero failures; two negative controls fail without
the call-site and scheduling repairs. `t310-topology-repaint-release-01/READY.txt`
holds the install and explicit accepted recovery commands. Physical return
remains open: first establish the fresh-session baseline, then repeat the same
occupied-HDMI return. Crunch can stay at greetd while niltempus uses the X13.

### Final workspace-affinity acceptance (2026-10-10)

Installed `niltempus-d59a72c27a32a2c05e27` passed the remaining two-output
sequence: a workspace-4 window remained reachable on DP-1 after occupied HDMI
loss and returned to HDMI on reconnection. niltempus confirmed session survival,
workspace labels and working keyboard/mouse on both monitors. The
[acceptance record](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#occupied-hdmi-migration-and-return-accepted-2026-10-10)
joins the unchanged processes, gated source, same surface and committed
replacement owners; its frozen receipt is
`t310-two-output-attended-06/acceptance-01`, manifest
`8b02d63a6b4517aa848261c22b07ab756d5eddcd7ace37edba66ef3a791ff13a`.

Combined with the prior continuity and deterministic results above, this meets
t310's scoped exit. Publish the accepted Hagia repair and exact niltempus
integration `dc57e532`, keeping the installed Sophia/Hagia pins `6fd66325b` and
`ed2f30060`. A newer docs tip is not a reason to repin or rebuild. The accepted
one-output recovery remains rooted. The broader lock matrix, QEMU/virgl issue,
performance measurement and 9P qualification keep their own task exits.

### t552

**DisplayLink and other display-only cards.** On 2027-01-01 Mason
requested the dock display on the x13. The laptop has a rendering GPU
and a connected evdi card without its own render node. The original
profile left the dock dark. Mason added the dock to the
installed-session checks for [Sophia 0.1](queue-01-critical-path.md#sophia-01).

The Linux backend owns buffer allocation and scanout. An admitted
rendering GPU supplies a linear buffer for the display card to import
and present. Keep render eligibility and connector
eligibility distinct. Respect the session's device selection. If no
eligible renderer, compatible allocation or working test commit exists,
report the reason and keep the laptop panel usable.

**Exit.** Test selection, allocation and import failure, including a
card excluded from the session. Use the signed package and managed
login on the x13. Show distinct content on the panel and the dock,
move the pointer between them, confirm flips on each and cover both on
lock. Unplug the dock and keep using the panel. Reconnect it and verify
that the external picture and pointer return and both screens lock.
Record the devices, modes, buffer path and cleanup. A missing or
incompatible dock must leave a working login and a working panel.

The [second physical dock login](../investigations/8d8pgfzt-why-did-the-display-only-guest-keep-just-one-screen.md#second-physical-dock-login)
showed a working external desktop. A later [login on `7231040bd`](../investigations/8d8pgfzt-why-did-the-display-only-guest-keep-just-one-screen.md#cursor-and-reconnect-on-the-x13)
survived a cable cycle. The pointer worked with the lid closed and
after reconnect. The signed-package check still needs lock coverage on
both screens before and after reconnect, per-screen flip evidence and
a clean end to the login.

## Connections

- [Proposed admitted-discovery boundary](../decisions/nrdadhet-resolve-admitted-output-preferences-before-constructing-native-owners.md)
- [t310 investigation and accepted startup fallback](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md#t310)
- [t306 recovery investigation](../investigations/kdleagg3-kvm-output-and-usb-loss-returns-the-desktop-to-greetd.md#t306)
- [t307 retained image investigation](../investigations/r2m9cx6v-static-retained-dma-buf-images-can-sample-black-before-hotplug.md#t307)
- [Continuity qualification plan](u9rtb0ml-qualify-mesa-lifetime-repair-and-kvm-hotplug-recovery.md)
