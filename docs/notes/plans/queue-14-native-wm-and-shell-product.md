---
id: queue-14
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# Native WM and shell product

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-12-candidate-queue.md).



## t035

**Fixture retired, 2026-12-18.** The
[current content criteria](../../content-shell.md#acceptance-and-remaining-design-work)
replaced the Quickshell adapter with Lom. Retire the isolated
Quickshell diagnosis without claiming a popup repair. The panel and
popout workflow and the independent C client remain required under
those criteria. This disposition supplies no acceptance evidence for
either client.

Original scope follows.

Before admitting a content prototype, characterize Quickshell's retained
popup-movement failure with an isolated display backend. After the CP-15
coherence gates, separately admit one panel/popout workflow and require an
independent C content client against the same public shell contract. The
[audit](../../shell-reference-client-audit.md) owns feasibility evidence and the
[proposal](../../content-shell.md) collects the behavioral requirements. Transport,
pixel semantics, numeric bounds, wire design, modeling, and a conformance
corpus remain prerequisites; documenting them admits no runtime implementation.


Previously completed evidence: [Implement the bounded session-owned control v1 endpoint and sophia msg: startup-only session.control "host-admin", disabled by default, socket-derived pidfd and user/mount/PID namespace admission,…](../sources/2026-09/todo-cutover-completed.md#legacy-done-019).


## t036

Optional short installed control smoke: discover, invoke a safe registered
action, restart WM, and observe continued input/rendering. Automated endpoint
and supervised-owner evidence is separate; do not restart the 36-row gate.

The [October 15 installed smoke](../milestones/eh89zpqc-administrative-commands-accepted-on-the-shared-9p-core.md)
on `niltempus-b7f017d6e4cdb2056faa` satisfies this exit. The retained
catalog lists both commands. The safe action `focus-next` committed
and `restart-wm` completed. The old WM exited, Session survived and
niltempus confirmed continued desktop, keyboard and mouse operation.


## t037

Verify owner recovery and complete control-endpoint settlement before
advertising or dispatching `reload-profile` through scripting.
Keep shell commands, delegated grants, parameters, queries, and subscriptions
behind separately specified contracts. Linux admission does not attest
arbitrary third-party sandboxes sharing the host namespaces.

**Scope clarified 2026-09-10.** The bounded shortcut-driven launch/profile
transaction landed in `17134504`; [t076](1agxbuuf-application-commands-in-the-desktop-profile.md)
owns its installed acceptance. Its 21 reload/registry regressions passed again
at `1f193b35`. This does not complete the scripting endpoint: its catalog
advertises only the Session `restart-wm` operation, and its dispatcher rejects
other Session names. Session and CLI tests explicitly require `reload-profile`
to remain absent. The [control contract](../../sophia-control-v1.md) now states
that distinction consistently.

The remaining gate is owner-semantic validation, checkpoint restoration and
rollback to a usable policy, followed by bounded endpoint dispatch and truthful
completion across the operation's own catalog/WM replacement. Reuse the
existing reload machinery; do not widen it into a general seven-authority
transaction. Shell, input, broker and non-launch Session settings retain their
documented deferrals. This remains candidate work requiring promotion before
implementation; t075/t076 physical acceptance is separate.

**Promoted and implemented 2026-09-26** (operator decision, for the t250 scripted
recovery rehearsal) as control revision 2: `reload-profile` and `logout` are
advertised to revision-2 connections and dispatched through the same owner-loop
requests as their bindings. A control reload settles on the reload owner's own
outcome (unchanged, declined, applied, or a required WM replacement that commits
or rolls back to the prior profile at a fresh epoch); a hand-off alone never
completes it. Revision-1 connections are unchanged.


## t038

Retired by owner decision on 2026-12-24. [t106](ptil1ejw-modular-native-shell-components-and-independent-launcher-critical-path.md#t106)
owns the existing lifecycle checks. The review at `63632cfcb` identified
no remaining failing transition for this conditional task. This retirement
adds no evidence about stale issuers or physical acceptance. Track any
future reproduction under a fresh ID.

Harden the implemented issuer-scoped action checks and reservation/work-area
coordination only against a named remaining lifecycle gap; preserve existing
offline conformance and distinguish it from signed physical acceptance.

The [capability map](../../native-desktop-capabilities.md#what-a-developer-can-use)
points here for issuer and reservation limits. A reference alone
does not identify a defect. First name the failing transition and
check whether [t106](ptil1ejw-modular-native-shell-components-and-independent-launcher-critical-path.md#t106)
already covers it.


## t039

The [new candidate's reference guest](../investigations/4ub1pu74-admission-pressure-and-native-calendar-guest-checks-on-sophia-d9a0ab32e.md#descriptor-reference-t039-t101)
passed both epochs and six negative controls. The [installed reference
visit](../investigations/4ub1pu74-admission-pressure-and-native-calendar-guest-checks-on-sophia-d9a0ab32e.md#installed-descriptor-recovery-t039-and-t101)
on December 25 also passed. Both heads completed, the old peer retired,
and the new peer restored switcher activation at epoch 2.

After CP-15.1 and CP-15.2, verify the minimum shell lifecycle on the
[9P descriptor contract](../../sophia-shell-files.md). The former
`sophia_shell_v1` transport has retired.

The [descriptor migration](../investigations/1lty2tzb-what-ipc-code-remains-after-the-desktop-moved-to-9p2000-l.md)
proved the 9P contract offline. The [t252 run](jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md#t252--join-and-accept-the-shell-path)
exercised whole-release rollback without selecting Narthex. Neither
discharges the signed installed requirement here. The
[December check](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#installed-descriptor-client-december-18)
identifies an installed executable that authenticates in isolation.
The [December 25 guest checks](../investigations/pyoghtg5-guest-evidence-for-descriptor-recovery-and-the-two-component-desktop-on-sophia-59997fe69.md)
found and repaired a Narthex startup exit when an object changed before
open. The packaged client passed the isolated two-epoch check both
before and after that fix.

In the [separate reference session](../milestones/a3j8o6g0-desktop-acceptance-retargeted-to-lom-and-bemenu.md),
bind the release, selected profile, executable hash and signed source
revisions to one session. Observe descriptor negotiation, revocation,
retirement and recovery at a fresh epoch. Verify that the WM receives
no shell metadata. A t018 reference run or t101 rollback can supply
matching observations if it actually selects that signed installation.
Each retains its own exit. Use the [shared release checklist](queue-16-portals-and-confined-applications.md#one-release-visit).


## t040

**Decision, 2026-12-24.** Deliver wheel steps to the presented shell
target. Lom's `workspaces` module is the first consumer. Scrolling
over it switches workspaces on the corresponding output. Drag inside
shell content remains outside this change.

**Progress, 2026-12-24.** Revision 10 bar bit 21 is
reserved in `protocol/sophia-shell-allocations.md`.
On separate branches, Bean checked the discovery prototype at
`bdefb4642` with the original refusal cases and the wheel owner
at `b273f2530` across a lock. The signed record is
`lock-acceptance.EkJVMgle`, manifest prefix `92bcbaee03ef`.
Delivery still needs a negotiated mapping from the WM. A display slot
alone does not say which workspace comes next. Require the operator's
opt-in and reject a step whose presentation or permission has expired.
No wheel extension is active in the desktop.

**SDK, 2026-12-26.** The wheel codecs and WM indicator steps are finished in
both SDKs and pinned since `d121dd085`: C `f07e9e1` and `d207a87`, Rust
`3c7af93` and `37c7768`. The exit below is still separate work.

**Source review at `ac174e802`.**

| Original part | State | Evidence |
| --- | --- | --- |
| Move and resize | Done for floating application windows. | `live_session/input/floating_pointer.rs` captures the gesture and `wm/session.rs` sends Begin, Update, End and Cancel. Tests: `floating_pointer_gesture_is_captured_until_one_atomic_completion`, `public_pointer_updates_replace_only_the_latest_matching_update` and `public_security_cancel_purges_stale_values_and_preempts_unrelated_work`. |
| Launcher scrolling | The Engine fallback handled wheel selection. Session consumed it over the menu until [t394](#t394). | `chrome/launcher_capture/native.rs`. Test: `pointer_targets_precede_modal_fallback_and_wheel_does_not_cross_focus`. |
| Wheel delivery to applications | Not part of this task. [t121](../investigations/4cv3tvhj-which-other-input-paths-carry-the-per-event-and-blocking-commit-faults.md#t121) keeps individual deltas. | That trial's guest run. |
| Drag inside shell content | No client asks for it. Provlita lists drag and drop as deferred. Lom has no draggable control. | Provlita `01035e6` `ARCHITECTURE.md`, Lom `dd1f45a` `src/config.rs`. |
| Wheel over a bar, dock or edge provider | Missing. `content_capture.rs` consumes the event and the client receives nothing. | `resolve_content_pointer_event` returns `Consumed` for wheel events over shell content. |

The WM wire also reserves Drag and Scroll interaction kinds. Session
sends neither, and no WM has asked for them.

**Exit.** A negotiated event reports whole wheel steps for the exact
presented target without coordinates or raw deltas. Demonstrate workspace
switching in both directions in Lom. Keep Sophia independent of the
component implementation. Update the contract, both SDKs and fixtures
together. Tests cover the following cases.

- Partial steps accumulate for one target and clear when its identity,
  transform, grant or presentation changes.
- A step never crosses a button press or release.
- A stalled reader holds one bounded pending count per seat. It cannot
  delay button events or a neighbouring component.
- Reversing direction is preserved in the count.
- Revocation sends nothing further, and the application underneath
  never receives the wheel event.

**Smallest first test.** In `crates/sophia-engine/tests/content_capture.rs`,
send two half steps over one target and expect one step. Repeat with the
target replaced between them and expect none. This needs no wire change.
Do not copy the launcher's accumulator as it stands: it discards any
remainder and emits at most one step per event.

### Original scope

Add bounded target-resolved move, resize, drag, and scrolling interactions.

The [capability map](../../native-desktop-capabilities.md) places this
work in native shell content. As of `c2946c292`,
`sophia-engine/src/input/content_capture.rs`
checks the grant, output, transform and target before activating on a
matching release. It consumes other events during capture. Floating WM
gestures and X wheel delivery exercise different paths.

Start with a named shell consumer and one gesture. Specify how motion
can be replaced or scroll deltas accumulated without crossing button
transitions. Bound the queue and test a stalled reader. Replacing the
target, changing its transform or revoking the grant must end capture
without activating the old target or passing the gesture to its neighbour.

## t041

User promoted the named workflow on 2026-09-11: new child applications launched
from Kitty retain origin output/workspace while the user switches away, and
Triad-derived floating/dialog regressions cover geometry, stacking, and focus.
The approved implementation and evidence are recorded in the
[owning investigation](../investigations/bwffe5lv-triad-floating-regressions-and-child-launch-origins.md).
No swallowing, metadata rules, or existing-instance forwarding is admitted.
Exit requires both contributor gates and separate installed two-output acceptance.

### Placement checks

- **Software.** On two simulated outputs, check placement on the originating
  view, unchanged focus and the dialog's geometry, stacking and focus.
  The recorded contributor checks already cover origin placement with real
  X clients and Hagia.
- **Physical.** Repeat the installed two-output procedure on the signed pair
  during the [release visit](queue-16-portals-and-confined-applications.md#one-release-visit).

**Real monitors, 2026-12-27.** Release `niltempus-9a6b40e6` (Sophia 316cc778c), two monitors, injected input,
so this shows the software path only. The dialog passed on both: centred on its
parent, on top, focused, moved, closed, focus back. The control, the same dialog as a window of its own, was refused.
In that run the session for the child window ended during its start
([t517](queue-13-authority-and-lifecycle-hardening.md#t517)). A second run, on a quiet machine, passed. A delayed Kitty child
opened on its parent's monitor after the focus had moved to the other monitor. With another workspace shown, it stayed out of
view and stood beside its parent afterwards. The control, the child expected on the wrong monitor, was refused. This closes t041.
No installed run covered a dialog while its parent scrolls, is maximized or is fullscreen, or sibling and nested dialogs.
That is policy without a monitor in it, and Hagia tests it in `tests/support/dialog_placement.nim`. A dialog resized by hand
was not run either.

## t042

**Result, reconciled 2026-09-10.** The proposed public per-head framebuffer
handles were superseded by `5efa438e4d0d340483ac410c85fd195243bd0e8a`.
The legacy CRTC framebuffer lookup remains appropriate for standalone use.
The redundant live-session apply was removed: the output-authority transaction
already quiesces presentation, prepares each head and rollback state, applies
the topology, and confirms presentation before publication. Profile reload now
submits candidates through that same authority. No new public framebuffer-handle
API was introduced.

The live diagnostic is now
`sophia_live_native_topology_apply schema=2 status=owned_by_output_authority`.
The old `status=declined reason=heads` line described the redundant path, not
proof that the authoritative transaction had failed. A command/keybinding-only
reload constructs no output candidate.

**Evidence and limits.** At `1f193b35`, 24 output-topology owner tests and 11
native-output topology tests passed with `--features native-session`. They
cover unchanged-output reloads, unsupported modes, exact mode selection,
publication identity and rollback ordering. The retained frame-fed archive
`0001` in [validation](../../validation.md) separately proves its historical
startup apply/rollback candidate. These checks do not establish this seat's
current DP-1 refresh rate. The original 120-Hz-request/60-Hz-observation is
unresolved historical evidence, not a continuing defect inferred from the old
diagnostic. Installed startup/output acceptance remains under t012 and t076;
this reconciliation retires the obsolete implementation proposal only.


## t043

**Decision, 2026-12-24.** Configure focused-window labels per component.
Each granted bar can show the application class (default), the full
window title or neither, separately for each output's focus. A component
setting cannot widen the broker's disclosure ceiling. Without a grant
the bar gets no label.

**Progress, 2026-12-24.** The reservations in `protocol/sophia-shell-allocations.md`
are bit 22 and object kind 8 for a revision 10 bar. The first planned
delivery covers class only. Withhold publication and clears from lock
start through applied unlock. A previously opened file keeps its pinned
bytes. Before enabling this, show how an unlocked clear reaches a stalled
reader without consuming room reserved for control replies. Titles
remain separate work under the disclosure ceiling.

**SDK, 2026-12-26.** The label codecs are finished in both SDKs and pinned
since `d121dd085`: C `baefe55`, Rust `d64f630` and `5c2128d`. The exit below
is still separate work.

**Source review at `ac174e802`.**

| Original part | State | Evidence |
| --- | --- | --- |
| Layout feed | Done in r6. Each output status carries the WM's layout name. | `ShellOutputStatus`. Test: `output_status_fields_are_carried_verbatim`. |
| Output focus | Done in r6. The snapshot names the active output and says whether each output has a focused window. | `ShellIndicatorSnapshot`. Test: `an_active_output_survives_with_no_indicators`. |
| Window list and activation | Done for the descriptor component through the switcher and tabs. | `metadata_shell.rs` and `metadata_shell/tabs.rs`. Test: `descriptor_generation_change_revokes_an_old_presented_action`. |
| Focused-window label for a bar | Missing. A bar receives none of the descriptor feeds, and a descriptor component cannot run beside a bar. | `shell_transport/negotiation_policy.rs`, `select_legacy_negotiation`. |
| Running windows for a dock | Missing, and no client asks for it. Provlita puts it outside its first milestone. | Provlita `01035e6` `ARCHITECTURE.md`. |

**Driving client.** Lom's `focused` module uses fixture text "until an
authorized feed exists" (`dd1f45a`, `src/config.rs`). Lom t011 owns the
client work.

**Scope.** Publish at most one read-only label per output. Bind it to
the connection epoch, publication generation, output and output generation.
Use the committed focus from `PolicyOutputProjection` and the current
broker descriptor. Send no window identity, list, icon, trust level or
action. Test two components with different settings against the same
focus. Clear stale text immediately when disclosure falls or focus changes.

**Exit.** The shell contract states who may receive the label, when it
clears and what `None`, `ClassOnly` and `Full` each allow. The bit needs
an operator grant and is denied by default. Contract, both SDKs and
fixtures change together. Lom and one minimal client in another language
read it. Tests cover a denied bar, a redacted label, a lowered rule,
focus moving to another window or to none, a closed window, output
replacement, broker and bar restart, and a stalled reader keeping only
the latest label. The WM receives no label.

**Smallest first test.** A Session test with two windows on one output
and a synthetic broker view. Move focus to the window whose descriptor
has not arrived. The projection must clear the label instead of keeping
the previous one. Then supply the descriptor and expect its label once.

A running-window feed or actions for the dock need a separate decision.

Labels drawn over WM previews are separate work under
[t282](kgo1ugnz-held-capture-and-blind-wm-capabilities-for-niri-parity.md#t282).

### Original scope

Specify the remaining bounded redacted window/layout/focus feed and authorized
actions for native consumers. Workspace indicators already exist in shell r6;
their WM-owned tokens are not broker window metadata. The persistent app catalog
does not identify running windows. Reuse descriptor/tab issuer/recipient scope
instead of exposing raw XIDs, namespace/PID data or unrestricted inspection.

Source review at `c2946c292`. [WM inspection](../../sophia-wm-inspection.md)
requires administrator authority. Session’s `metadata_shell/indicators.rs`
exposes workspace state and `metadata_shell/tabs.rs` uses
recipient-specific member slots. The [dock](../../sophia-shell-files.md)
pins catalog entries. Before extending any of these, identify a consumer
that cannot use the existing views and name the minimum extra fields,
action and lifetime it needs.

Exit: publication/disclosure policy, generation/revocation and action semantics
documented; independent minimal consumer; denied/redacted/stale/foreign action,
restart and bounded-update tests. No dock/window-switcher UI is required.

An advertised Session operation slot can carry an implemented action without
reopening the frozen WM layout, but does not itself implement a service or
authorize its disclosure. Lock remains t034, capture/prompts t046, background
t049, and external-service access t113. Their owning contracts must be settled
before advertising an operation; adding an enum/string alone is insufficient.

## t393

A press on a shell target belongs to the device that began it. Removing
that device must cancel its capture even when no button release arrives.
Exercise the Session route with a different device and with a reused device
ID. A release alone must never activate the abandoned target. Fresh clicks
must work on the bar and in an application. Removing an unrelated device
must preserve the original capture. Keep the application lease rules from
t390 unchanged. Injected removal covers software only.

The Session tests at `d40e41259` cover removal during normal and locked
input. Without cleanup, a new device lost clicks and a reused ID could
complete the old click. The tests supply a removal without the usual
release. They do not establish how often a real device loses its release.

## t394

The [launcher guide](../../application-launcher.md) promises wheel
selection. Route through Session with a presented native launcher. A
vertical wheel step must select once beside the menu, over its background
and over a row. Test both directions, partial steps and horizontal input.
Keep held clicks, revoked content and application-owned input out of this
path. No wheel event may activate a row or reach the window underneath.

The routing test at `29619f202` failed over the menu with the original
code. It passed after Session let the focused launcher handle wheel
selection over its own content. Removing the held-click or revoked-content
check independently broke the corresponding case.

Both input fixes passed the offline workspace check at `0fd0537b5`.
The signed Crunch record is `t393-t394-gate.wwfpyNVi` with manifest prefix
`486eb175c240`. These are software checks with injected events.

## t396

A partial update for output nine can add one indicator to the 256
already retained on eight other outputs. Each proposal fits on the wire
but the resulting bar snapshot exceeds its limit.

**Exit.** Count the complete candidate after replacing affected outputs.
Accept exactly 256, including a replacement in place and space reclaimed
in the same update. Refuse 257 atomically. Preserve the layout, serial
and published indicators. Keep the per-output and wire limits.

The nine-output test at `1cd7afa75` committed 257 before the fix.
At `154e80778` Engine refuses the excess after replacement. The same
test checks the committed placement, publication and serial. Both
replacement cases still fit at 256.

## t397

The [WM file contract](../../sophia-wm-files.md) groups `RejectedInvalid`
with disconnection. Session's rearm decision only rules out replaying the
failed work. Establish what the next independent cause does on the same
connection.

**Exit.** Exercise a committed cycle, a well-formed proposal rejected by
Engine and a later successful cycle on the same epoch. Check that rejection
preserves the publication and schedules no automatic retry. Distinguish a
malformed submission, configuration failure and a disconnected peer.
Update the contract, the owner comment and both SDK copies together.

A scripted peer exercised Session, the worker and Engine at `3ae102ecf`.
Engine refused 33 indicators on one output. The peer received
`RejectedInvalid`, stayed connected and committed the next independent
cycle. A malformed submission instead received `EINVAL` and the peer
corrected it within that cycle. The test supplies the layout commit.
It does not run an installed WM.

The [WM contract](../../sophia-wm-files.md) and architecture now distinguish
projection refusal from a failed configuration or disconnection. The C
and Rust SDK pins at `c2d67b785` carry the same text. The wire and client
implementations are unchanged.

## t398

The control writer and request thread number a window's metadata under
the property lock. If they release the lock before enqueueing, a newer
candidate can reach the broker first. Session treats a broker refusal as
fatal.

**Exit.** Force the two sends to contend and show ordered delivery.
Check both paths for lock ordering and nonblocking admission. A full
queue must remain a client failure. Verify that another client keeps
working and that broker refusal handling stays intact.

On Bean, the fixture at `9a858164e` received generation 2 before 1.
At `bd0ea86ab` two real senders contend at a test barrier. Restoring
the old control writer reversed only the first pair. Restoring the old
request path reversed only the second. With a full queue, only the
client whose property changed lost its connection. An independent client
could still publish. These tests establish ordering under contention,
without estimating how often the race occurs.

## t399

Trace a wire-valid one-pixel placement through the owner and geometry
checks. Determine whether the owner propagates a geometry error before
the reducer can refuse the proposal.

**Exit.** Exercise a too-small placement and a valid control. If the
proposal alone causes the failure, preserve the last layout and check
that a later independent cycle can succeed. Keep errors in Session's own
output state distinct.

The scripted peer at `2192d723d` reached an owner error with a 1×1
placement. At `a586cd8f4` only a proposal whose frame leaves no room
for content takes the ordinary `RejectedInvalid` path. The next cause
succeeds. An unusable output area remains an owner error. When the
presentation cause is also stale, this earlier refusal takes precedence.
An oversized application minimum is [separate](#t400).

The combined offline workspace check for t396 through t399 passed at
`aeae8c363`. The signed Crunch record is `wm-rejection.gZcwekpQ`
(manifest prefix `402e88888829`). The Bean checks and controls are in
`bean-metadata-order.O8C0dwRw` (manifest prefix `18b8b0eebe32`).
These are software tests without an installed session or physical display.

## t400

The test-only revision `2a12d8b79` on Bean staged a 400×200 minimum.
With 1600×200 on a 1280×720 output, the owner returned an error and
lost its WM state. The signed record is `placement-minimum.JTWhp4dv`,
manifest prefix `a92fa566a020`. The fixture stops at staging.

On the separate t400 branch, `6fc7bd963` staged the oversized placement
and preserved the requested position. At `d5f436572` the native backend
clipped a partly visible window on its own output and excluded it from
the neighbour's display and input lists. The signed Bean checks are
`overhang.QgfWH5nJ`, manifest prefix `75243f24242a`. They exercise
display lists and per-output hit tests. The headless input path, final
pointer routing and rendered pixels remain outside this evidence.

A client can declare a finite minimum larger than the available work
area. The [WM placement rules](../../sophia-wm-api.md) permit windows
that extend beyond it. Check the owner's reconciliation before assigning
a refusal to policy.

**Exit.** Test an ordinary oversized minimum with a matching placement
and a control that fits. Preserve the client's minimum and the WM
connection for a representable overhang. Verify that only the visible
part receives input and paints on the output. Keep arithmetic overflow
and invalid output bounds distinct.

**Closed 2026-12-24.** At `0cb6689b9` the full workspace check
passed, including the two-output routing cases from `6e5454968`.
With an overhang from output one, its last column delivered to the
window. The next column either delivered to the neighbour or had no
target. A physical-route drag crossing that edge requested one release
and delivered no further events to either window. The signed record is
`overhang-gate.y7GPmuwS`, manifest prefix `1336b20e8b77`.

The tests use simulated events and inspect the clip passed to the
renderer. They do not measure pixels, hardware input or the installed
session. Extreme dimensions, incompatible bounds and XTEST are outside
this result.

## t401

Bean reproduced two wrong hits at `187319302`. A synthetic pointer
on the second output hit an overhanging window from the first output,
both on an empty second output and above its own window. At
`e3bbb70b7` all nine selection tests passed. These use a scripted
scene. An empty hit retains the planned focus fallback, which can
name the same window. The tests distinguish it by its local point.
A synthetic drag keeps its initial target across the boundary.

The single-output headless selection, overshoot and menu runs passed
on Bean at `e3bbb70b7`. The two self-tests rejected seven mutations.
The signed record is `pointer-outputs.7VqLOuhC`, manifest prefix
`3478b854ec66`. Follow changes to the input region separately in
[t403](#t403) and [t404](#t404).

**Exit.** Demonstrate selection by position with an overhang, an empty
neighbour and a neighbour with its own window. Check freshness after a
flip on either output. Preserve the existing grant, budgets, wire and
single-output behaviour. Track the focused-window fallback explicitly.

**Closed 2026-12-24.** The full workspace check passed at
`0e98b7b83`, including both pointer suites. The signed record is
`input-projection-gate.VGXx0zST`, manifest prefix `327cc368b046`.
On the same tree Bean passed 11 backend cases, 11 routing cases and
the single-output client checks with their controls. See
`joined-output-checks.HQw0yoSj`, manifest prefix `e1317f22c304`.
Only the simulated scenes cover two outputs. A point outside every
output keeps the focus fallback. XTEST remains opt-in.

## t402

Check activation in the shared bar and metadata shell path before
calling the WM. While the session lock covers the desktop, including
during draining, consume the event ID and answer Stale with reason 0.
Retrying a pending answer must never repeat admission. Keep publishing
indicators under the existing rules. Leave grants unchanged.

With ordinary content input, lock revokes outstanding actions. The
first fresh press after unlock must work without an extra cycle.

For direct activation, record the connection's open interval when
Session accepts a submission. A lock ends that interval even if the
whole lock and unlock fall between service passes. Open the next
interval only when the new indicator set and its announcement commit
together after unlock. Require both the submission's interval and the
connection's last publication for that interval to match the latest
lock epoch. A queued request cannot become valid by predicting the
new generation before publication. Keep the original stamp on retry.

Use checked numbering per direct connection and track the policy
generation separately. A rotation gets a fresh number even with
unchanged contents. On exhaustion end the connection. While a
rotation is owed, retry journal saturation at most once per service
pass and keep admission closed. Preserve all other errors and the
existing stalled-reader limit.

Session observes acceptance. The client’s send time is unknown.
After rotation an unread request naming an old set is stale. An unread
request that guessed the new number can be indistinguishable from a
new request. A send-time guarantee would require a different protocol.

**Exit.** Specify the lock boundary for every grant mode, including
draining and queued requests. A refused activation must never enter WM
admission or replay after unlock. Require an observable boundary for
pending requests and account for unread socket data. Check that a fresh
unlocked activation succeeds. No change to grants.

**Development, 2026-12-24.** At `8dcc5847c` both direct paths
queued one WM cause under lock. This checks Session admission without
running a WM process. The signed Bean record is
`bar-lock.mRQBGR6q`, manifest prefix `7425337271f4`.
The first guard on the separate branch (`882f32e9d`) passed 174 tests
with two ignored. Removing the lock decision and the spent-ID check
restored both failures. See `bar-guard.1m7t4uH3`, manifest
prefix `57bc85ab9c5d`. Requests taken after unlock need their own
checks before integration.

**Closed 2026-12-24.** The [activation contract](../../sophia-shell-files.md)
and the two SDK snapshots now define the interval and the direct
event ID rule. At `37fd98382` all 16 focused cases, the Session and
Runtime suites and the shell file oracle passed. Six changes that
removed individual checks each failed a test. See
`bar-interval.X6SI7UCQ`, manifest prefix `0423e71cba26`.

The full workspace check passed on the combined source and both SDK
snapshots at `ffa0544af`. See `bar-integration.fIdmNZys`, manifest
prefix `4c62be498970`. An additional test at `a7f705feb` checked
ordinary input across a lock and unlock between passes. It exercised
both acknowledgement orders, a missing acknowledgement, replay and
a fresh click. Removing revocation let a stale action reach the WM
queue. All 11 lock tests passed with revocation in place. The signed
Bean record is `lock-acceptance.EkJVMgle`, manifest prefix
`92bcbaee03ef`. These tests exercise the service and simulated
presentation. They do not establish client send time or physical
lock coverage.

## t403

A committed input region can change where a window accepts a pointer
without moving its rectangle. At `7b7a5d7b0` on Bean, both committed
and presented lists changed but their epochs stayed the same. Rebinding
an output in one pass did advance the epoch. An injector that caches by
epoch can continue using the old region.

**Exit.** Advance the affected output's epoch when the effective region
changes. Check committed and retired frames, unchanged repaints and the
return of an output. Keep the existing rules for revalidating captures.

**Closed 2026-12-24.** At `cbb7debcb` both changed-region
cases and the output replacement case passed on Bean. Repainting the
same region preserved its epoch. See `shape-epoch.SYS1VjmV`,
manifest prefix `8b24340579cc`. The full [t401](#t401) integration
check also passed. A new region must reach the backend for this
invalidation to take effect.

## t404

At `7b7a5d7b0` the dispatch test in the [t403](#t403) Bean run
received no response to an input shape change. A subsequent draw
carried the region. Test the region observed by Session independently
of the mechanism used to publish it. A shape change does not imply a
new drawing operation.

Bound the retained region consistently with the drawing path. A
deferred draw must never restore an older shape. Check reuse of a
window ID and withdrawal of the surface.

**Exit.** Publish an input-only change without waiting for another draw.
Verify the new hit region and retained pixels for CPU and GPU windows.
Keep a bounding shape distinct from an input shape and preserve the
current behaviour for unchanged regions.

**Closed on 2026-12-28** at `36fe6d4cc`. The X service sends a changed
input region by itself, and Session gives it to the frame on the screen:
no pixels, no frame, and a new input epoch only when the region differs.
Session keeps the newest region of each surface from its arrival, so a
drawing that waited does not bring an older shape back, and drops it with
the surface. Tests cover windows drawn by the CPU and by the GPU, a reused
index and a window that shrinks between the shape and its drawing. A
changed bounding shape or border no longer shows the old background of a
window that presents its own buffers.

A new region starts a new input epoch on its output, at most one in an
owner cycle. The native text trial compares that epoch, and Session does
not run it yet. Before it does, a binding should end only when its own
layer changes or something above it overlaps it. A cover that comes and
goes between two checks needs a counter.

## t405

Check when the [shell journal](../../sophia-shell-files.md) can
publish a control response that already has credit. Trace the queued
response, its journal entry and the reader's acknowledgement separately.
A queued output snapshot may hold later responses behind it. Entries
already published can still occupy space until the reader catches up.
The focused-label proposal must account for both before reserving a
clear.

**Exit.** Exercise a blocked output snapshot and journal occupancy in
the default build. Check image holds, ordering, recovery on acknowledgement
and the existing stall deadline. Reconcile the contract with observed
admission and publication, including how actions and allocation
invalidation are counted. Do not infer loss from a delayed reply.

**Closed 2026-12-24.** The [journal contract](../../sophia-shell-files.md#events-snapshots-and-acknowledgement)
now distinguishes the output queue's credit from the journal's retained
records. A credited action can wait behind `Outputs` even with the reserve
free. Published actions and cancellations can occupy all 256 places while
the queue has all its credits back. At equal occupancy an allocation
invalidation could use the reserve while `Outputs` waited. A read alone
freed no room. The tests observed delay and recovery on acknowledgement.

On the ring wire, admitted copies kept both holds until the queue could
publish `Outputs` and the status in order, followed by the slot release.
Refusing an offer at admission took a different path. Its stale status
and release reached the reader first, leaving 194 records. Only the
third acknowledgement made room for the new `Outputs` announcement.
These checks cover the transport and ring owner. They do not establish
how often Session reaches these states.

The signed Bean records under `~/.local/state/t331/` are
`credit-wait.9PODxeqK` and `credit-controls.lIJJt6mj` for the queue,
`credit-stall.GdnMLhN1` for the deadline, and `credit-ring.NnjvHHe2`
and `credit-admission.t9RRbxQM` for the ring and allocation cases.
At `5622a4f76` the default runtime library passed 197 tests with one
ignored child fixture. The nine selected cases also passed with
`panel-control-ring` and with all features. The workspace check at
`87851fb50` includes both SDK copies of the contract. See
`journal-integration.9lfFzVSv`, manifest prefix `09fcd56f9a5e`.

## t406

**Closed on 2026-12-27.** One clock starts when a record or an owed object first finds the journal full. An advancing
acknowledgement restarts it, another try does not, and only a visit that served input judges it. A bar whose ordinary
indicator set finds no room is no longer closed at once. Tests cover each point of the exit below with supplied time.
No such stall was ever seen on a real desktop.

The [t405](#t405) deadline tests started with 192 unacknowledged
records. With an empty queue a visit at 120 seconds still succeeded.
The first blocked visit at that same time returned
`ContentQueueSaturated`. Only an advancing acknowledgement restarted
the 2000 ms clock. These tests supplied the time and observed the
transport result.

Check a different starting state. A reader acknowledges every record,
then remains idle for at least 2000 ms. Can a burst block the queue and
trigger revocation before the reader gets a chance to acknowledge new
work? Account for owner visits, socket service, direct journal writes
and both byte and record bounds.

Also check direct indicator publication. At `87851fb50`,
`LiveIndicatorState::service_publication` retries
`ActivationQueueSaturated` only while opening a direct activation
interval. An ordinary update propagates the error. A failed attempt to
publish an object need not put anything in the queue that triggers
the timeout check. Verify both paths with the component owner.

**Exit.** Reproduce the burst or establish the bound that prevents it.
Compare a caught-up reader with a stalled one. Test ordinary indicator
publication and the first set after unlock, including a fresh
acknowledgement and an empty queue. Evaluate a full 2000 ms from the
first blockage or the most recent advancing acknowledgement, whichever
is later. Test one clock per connection. A role visit may record
blockage, but only a visit that services input may judge the deadline.
Retrying cannot extend it. A direct obligation ends when the set is
published or no longer owed. Clear the clock only when neither path
is blocked. Preserve publication order and keep the activation interval
closed until publication succeeds.

## t407

[December 25 guest results](../investigations/4ub1pu74-admission-pressure-and-native-calendar-guest-checks-on-sophia-d9a0ab32e.md#simultaneous-startup)
show ten clean exits, nine passing centre samples and one failed pixel check.
The shown-first control passed. A separate 80×24 early fill reproduced the
white centre on enlargement with the original pixels preserved. The nine
sustained runs, the bounded two-window test at `e2c6ac44f` and the
settlement checks on `d9a0ab32e` satisfy the development exit. The
remaining repeated layout work is a separate performance question.

The [reference rehearsals](../investigations/pyoghtg5-guest-evidence-for-descriptor-recovery-and-the-two-component-desktop-on-sophia-59997fe69.md#three-terminals-starting-together)
ended before the switcher test. Trace the first placement and visual
retirement of each window across Session and Hagia. Establish why the
two unassigned windows keep drawing and why the WM keeps committing.
Compare launching together with launching after each first presentation.

**Exit.** Exercise three terminals in one frame-tree cell. Keep two
hidden before their first presentation, then change their contents
at least 300 times each. Verify that the session remains responsive,
pending storage stays bounded and selecting each tab shows its latest
complete contents. Include a control where all three have presented
before hiding. Preserve transaction boundaries, exact Present pairing,
buffer and fence lifetimes. Coalesce only compatible CPU backing updates.
Bound outstanding Present work per window. Exhaustion must isolate the
affected owner and settle all obligations. Identity mismatch remains a
terminal error. Update the [saturation rule](../../dod.md) with the
implementation and check both CPU and Present paths.
Repeat the simultaneous startup in
the two-output guest. A staggered reference run leaves this case open.

## t408

[The installed reload check](../investigations/4ub1pu74-admission-pressure-and-native-calendar-guest-checks-on-sophia-d9a0ab32e.md#component-catalog-after-reload-t101-and-t408)
launched the original terminal command through a replacement menu after
the shortcut had switched to the new command. Decide the lifetime of
registered catalog commands under profile reload. Distinguish a launch
already queued from a new opening after reload. Cover a changed or removed
entry, a surviving peer and a replacement peer. Align the configuration
contract and implementation, and retain exact generation and receipt checks.

## t430

Found on 2026-12-26 while comparing Hagia with Triad (Hagia h026).
Triad can bind the XF86 multimedia keys and binds them by default
(Triad `a7c99a1`, `53851ec`, `53870a1`). No XF86 key name appears in
`docs/configuration.md` or in `sophia-config`; that is a search, not a
test.

First show what a bind on `XF86AudioRaiseVolume` does today. Then accept
the key names, and bind volume, brightness and media keys in the default
profile.

By reading on 2026-12-27: such a bind passed `sophia config check`, and the
login then ended with "shortcut trigger has no evdev identity". Now the names
in [the configuration](../../configuration.md) are known, an unknown one is
refused with its name when the profile is read. The compiled profile binds none
of them: a command registered there would make every session without a profile
file a normal desktop session. The configuration page has the lines to copy. Two
limits stay: a held key does not repeat its step,
and no bind works while the session is locked, where Triad allows volume and
brightness. Hagia's own default profile is h026.

**Closed on 2026-12-28** at `437945978`. A profile may mark a volume, mute,
microphone or brightness key `while-locked=#true`, and a volume or
brightness key `repeat=#true`, at most ten steps a second. In a guest
login with a virtual keyboard, a held volume key took 28 steps in three
seconds, unlocked and locked. Under the lock an unmarked key did
nothing, a marked command's window stayed off the screen until the
unlock, and a password with volume keys pressed in the middle of it was
accepted. A physical keyboard was not part of the run.

## t431

Corrected on 2026-12-26, the day it was written. The first version asked
whether a bind stops firing after a switch of keyboard layout, which was
Triad's fault (`c726aed`). Sophia binds by evdev keycode
(`desktop_shortcut_evdev_keycode` in
`crates/sophia-config/src/shortcut_candidate.rs`), so a layout switch
cannot stop a bind.

What that leaves open is the other side of the same choice. A bind
written as `Super+q` names a position, so on a Dvorak or AZERTY layout
it fires from the key in QWERTY's Q position, not from the key that
types q. Decide whether that is intended, say so in
`docs/configuration.md`, and add a test with a second layout that pins
the behaviour.

## t432

Withdrawn on 2026-12-26, the day it was written. Sophia already accepts
key sequences: `bind "Super+w k" "policy:y"` with two to four steps, a
`leader`, and `sequence-ms` (`docs/configuration.md`, the shortcut
section). I added the task from a comparison that had read Hagia's
profile check and not Sophia's grammar. The gap is in Hagia, whose
profile check and Triad migration take one chord for each bind; it is
tracked there under h026.
