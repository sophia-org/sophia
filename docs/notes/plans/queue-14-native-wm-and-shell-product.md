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

After CP-15.1 and CP-15.2, verify the minimum shell lifecycle on the
[9P descriptor contract](../../sophia-shell-files.md). The former
`sophia_shell_v1` transport has retired.

The [descriptor migration](../investigations/1lty2tzb-what-ipc-code-remains-after-the-desktop-moved-to-9p2000-l.md)
proved the 9P contract offline. The [t252 run](jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md#t252--join-and-accept-the-shell-path)
exercised whole-release rollback without selecting Narthex. Neither
discharges the signed installed requirement here. The
[December check](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#installed-descriptor-client-december-18)
identifies an installed executable that authenticates in isolation.

In the [separate reference session](../milestones/a3j8o6g0-desktop-acceptance-retargeted-to-lom-and-bemenu.md),
bind the release, selected profile, executable hash and signed source
revisions to one session. Observe descriptor negotiation, revocation,
retirement and recovery at a fresh epoch. Verify that the WM receives
no shell metadata. A t018 reference run or t101 rollback can supply
matching observations if it actually selects that signed installation.
Each retains its own exit.


## t040

Add bounded target-resolved move, resize, drag, and scrolling interactions.

The [capability map](../../native-desktop-capabilities.md) places this
work in native shell content. As of `c2946c292`,
[content capture](../../../crates/sophia-engine/src/input/content_capture.rs)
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

Specify the remaining bounded redacted window/layout/focus feed and authorized
actions for native consumers. Workspace indicators already exist in shell r6;
their WM-owned tokens are not broker window metadata. The persistent app catalog
does not identify running windows. Reuse descriptor/tab issuer/recipient scope
instead of exposing raw XIDs, namespace/PID data or unrestricted inspection.

Source review at `c2946c292`. [WM inspection](../../sophia-wm-inspection.md)
requires administrator authority. [Indicators](../../../crates/sophia-session/src/live_session/metadata_shell/indicators.rs)
expose workspace state and [tabs](../../../crates/sophia-session/src/live_session/metadata_shell/tabs.rs)
use recipient-specific member slots. The [dock](../../sophia-shell-files.md)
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
