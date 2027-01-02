---
id: ex9t6sny
date: 2026-12-30
kind: plan
tags: [plan, shell, protocol]
---
# Component contracts for a full native desktop shell

## Scope and exit

A native shell can draw a bar, one popout, a launcher and a dock, and can
react to clicks on declared targets. Components can now follow a shared
theme under a service grant. Pointer feedback, text in a panel, a second
popout, named openings and application notices remain open. The
[investigation](../investigations/itav5tja-what-native-shell-components-lack-for-a-toolkit-drawn-desktop-shell.md)
found nine gaps. niltempus asked on 2026-12-30 for all nine to be on the
critical path, on the ground that Sophia needs them for any full shell.

| Gap | Task |
| --- | --- |
| 1. A stable pixel path | [t461](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461), already critical |
| 2. That path in both SDKs | [t534](#t534) |
| 3. Pointer input on a component's own surface | [t535](#t535) |
| 4. Keys and text outside the launcher | [t536](#t536) |
| 5. More and larger surfaces | [t537](#t537) |
| 6. Transients across components | [t538](#t538) |
| 7. Shared theme and settings | [t539](#t539) |
| 8. Summoning shell UI | [t540](#t540) |
| 9. Notices from ordinary applications | [t541](#t541) |

The plan is complete when a native client can do all nine without a private
protocol, a toolkit type on the wire or a wider sandbox than its grants name.

On 2026-12-31 niltempus also requested [window lists](#t542),
[a bar on each output](#t543) and [reloading one desktop part](#t544).
The original nine exits stand. The [Linux 0.1 scope](queue-01-critical-path.md#sophia-01)
identifies the checks needed for that release. The full shell plan also
covers later work.

These rules bind every task here:

- Contracts stay generic. No task names a toolkit or a shell, and none adds a
  client-specific test to this repository.
- A wire change carries its layout, golden records and both SDKs in one change,
  with an independent C client and a Rust client reading the same records.
- Every grant is denied by default and revocable. A component learns nothing
  about another component, an application or the desktop outside its surface.
  For [t542](#t542), the exception is limited to the window facts that the
  profile explicitly grants and the broker allows.
- Independent clients can prove the contracts. Linux 0.1 also requires
  the [Konche launcher](#t550) and bar in the selected desktop. Keep Lom
  and Bemenu available for separate compatibility checks.

t535, t536 and t537 extend what the [content contract](../../content-shell.md#input-and-dismissal)
withholds on purpose. Each starts with a decision record that niltempus
accepts before any wire or code changes. For input the direction is already
written in [target-resolved input](../../target-resolved-input.md), so t535
chooses among specified parts and is not a new design.

This plan allocates no revision, capability bit or record number.

## Task details

### t534

**The pull path in both SDKs.** Owner: the shell role contract and the two SDK
repositories. Depends on t461. Assigned on 2026-12-31 to the agent that
published the SDKs for t539.

On 2026-12-31 Sophia imported the two SDKs in `2e1aee010`. The installed
C library and the Rust SDK with its default features support the revision
19 bar and popout profile on Linux x86-64. Both independent clients passed
the [guest comparison](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md#independent-bar-clients-on-2026-12-31).
The [developer guide](../../building-on-sophia.md#a-bar-with-an-optional-popout)
lists the exact masks and the Session build each requires.

The first guests used a cross-built Session with `native-pixel-popout`.
The SDK import left both Cargo and Nix defaults unchanged.

A read on 2026-12-30 found that the pull bar presents on exactly one output.
The profile record names one output, the runtime joins one panel, and the
client refuses to start with two. A panel on every output needs a contract
change and is not part of this task. The same read found no independent C or
Rust client that presents a bar and a popout against a live Session: the
existing ones present a bar alone, or use a socket pair.
The [investigation](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md)
holds the references and names who must settle the second output for t101,
t081, t492 and stage 2 of t537.

niltempus decided on 2026-12-31 that the default package serves the bar with
its popout. A read of the source that day found that a Session build accepts
exactly one bar profile and compares the offered mask for equality. The
change therefore replaces the profile that the default package serves: it
accepts `0x30040781` and no longer `0x10040781`, and a client that offers
only the older mask is refused. niltempus approved it in that form.

The separate [Nix package comparison](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md#nix-package-comparison-on-2026-12-31)
at `1ab08e86e` met this exit on 2026-12-31. Both examples passed on
the default package. The same bar-only client was refused there and
presented its bar on `sophia-pull`. The change leaves Cargo defaults and
the desktop profile alone. The physical checks and two outstanding
[t538](#t538) cases remain separate.

Exit: the component pull profile is stated as supported or as replaced, with
its revision and masks, the hosts it runs on and whether Session ships it by
default. Both SDKs build and install it by default. A C client and a Rust
client each present a bar and one popout against a live Session in a
disposable desktop, from the installed libraries alone, and pass through a
lock, a dismissal and a logout. Sophia's pins follow.

### t550

**Ship the Konche application launcher.** Use the existing protected
revision 19 launcher contract in both SDKs. Publish a supported C interface
and matching Rust API for the shared pixel source, drawing, presentation,
cancellation, close and reopen. Preserve the C client layout and the
existing bar API. Check the allocation against discovery on every bind.
A change of output, scale or topology needs a fresh protected launch.

Build [independent consumers](../investigations/c6z62h49-native-launcher-sdk-audit-exposes-timing-and-generation-assumptions.md#public-launcher-clients)
against the installed C SDK and the published Rust revision. Exercise
cancellation, late release, generation reuse,
wrong grants, mismatched discovery and reopening while a loan is in flight.
Compare the wire results. The release build must use public interfaces.

**Exit.** Pin the reviewed pair in the desktop build. Start Konche as the
application launcher alongside its bar with separate grants. Compare the
two launchers for [early typing](#t548) before the switch. Verify catalog
filtering, typing, Enter, click, Escape, focus return, lock, replacement
and clean logout on the selected package. Refuse a stale Lom or Bemenu
selection. Keep both alternatives out of the default closure. Retain
[package verification](1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t101)
and the installed checks as separate exits.

**Result, 2026-12-31.** Niltempus master `931b0d4cb` selects Konche
for both roles. The [package and guest results](../investigations/c6z62h49-native-launcher-sdk-audit-exposes-timing-and-generation-assumptions.md#konche-in-both-roles-on-niltempus-master)
cover the two public SDK consumers, independent role restarts, launcher
input and closure checks. A configured program that cannot start still
holds typing for the opening deadline. The operator's login, multiple
monitors and rollback remain separate release checks.

### t535

**Pointer input on a component's own surface.** Owner: Engine input and Session
admission.

At revision 19 a bar receives one coordinate-free action when the primary button is
released inside a declared target. It cannot highlight what the pointer is
over, tell a press from a release, see another button or follow a drag. Lom
documents the lack of hover styling.

The accepted decision is [s41omo34](../decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md).

This is not a blank decision. [Target-resolved input](../../target-resolved-input.md#event-classes-pacing-and-failure)
already specifies three parts and lists continuous shell targets as open:

- a drag carries a value normalized to its target, with one stream for each
  seat, one replaceable pending value and reserved room for the final value;
- local coordinates need a separate revocable capability naming region,
  precision and rate;
- hover and pressed feedback is chosen by Engine among looks committed in
  advance, and the client is not told.

The decision calls for client-drawn feedback, target identities and
normalized drag values. Hover, press and drag have separate grants. Wheel
steps come with press. The measurement used a click to trigger a repaint.
It supports the choice of client drawing. The motion-to-picture check in
the exit still needs the pointer records.

The pointer contract must preserve capture only while target identity,
generation, action, bounds, allocation and scale stay equal. A slider uses
its track as the target so the thumb can move. Recompute hover when a
surface appears, moves or leaves under a still pointer at presentation.
Modifiers, client-selected cursors, touch and a second seat stay outside
this grant. The decision folds the wheel steps from t040 into t535.

Motion cannot share the action journal, which is capped and expires on a
one-second acknowledgement. Other buttons are suppressed during a capture
today, so press and release for them is new Engine state.

Exit: an accepted decision, then a negotiated contract with its grants. Every
hover and press has an ordered end on leave, cancel, withdrawal, lock, output
loss and device removal. Tests cover denial, a stale target, a moved or
withdrawn surface during a drag, a flood that does not delay another
component, and a lock taken while a target is hovered and while it is pressed,
after which the client is told that nothing is hovered or pressed. A look
drawn before the lock may show until the bar's first changed picture after
unlock, as the decision accepts. A client in each SDK shows hover and a drag
in a disposable desktop, with the measured delay from motion to picture,
including once across an unlock that withdrew a popout.

[Shell revision 20](../../sophia-shell-r20.md) defines the draft records.
The [build instructions](../../building-on-sophia.md#pointer-input-for-a-bar-and-its-popout)
cover the opt-in pointer path. The [input investigation](../investigations/ulo6gcgm-how-bar-input-and-button-releases-survive-a-new-picture.md)
separates the guest traces from the motion-to-picture requirement.

### t548

**Typing while the launcher opens.** The [two-launcher guest trial](../investigations/c6z62h49-native-launcher-sdk-audit-exposes-timing-and-generation-assumptions.md#typing-during-launcher-startup)
found letters in the previously focused window. The window manager first
commits the action. Session then accepts the opening (`open_requested`).
Until acceptance, typing follows its usual route. A profile with a bar but
no application launcher cannot accept this request. Session leaves
typing and repeat with the application. When the profile selects a
launcher, Session can accept a request before that launcher connects.

From acceptance until the first `NativeFocus` or the end of the opening,
Session consumes new ordinary key presses, including an unbound Escape.
Neither the application nor the launcher receives them. Escape leaves the
opening in progress. Presentation alone does not grant focus.

Engine tracks the seat, keyboard and key until release. It stores no text
for replay. An application that received a press still gets its release.
Session consumes the repeats and release of each withheld press, even
if focus changes. Acceptance stops application repeat. Protected shortcuts
keep priority. Modifier, click and wheel routing stay unchanged.

The first request must be sent within five seconds of acceptance. Session
allows five seconds from sending to first focus, including presentation.
If the first launcher exits early, Session can try one replacement.
Neither attempt can extend the ten-second limit from acceptance.

If a later picture invalidates focus, the same input rules apply again.
Session allows five seconds from that loss to restore focus for the
current picture. Repaints, retries and a full event queue cannot extend
the wait. Lock takes over the keyboard without pausing a running deadline.
At expiry Session closes only the matching opening on that grant. The
desktop can route fresh typing even if the close record must wait.

For the exit check, hold back presentation, then hold back focus. Test
typing before acceptance, in both waits and after focus. Verify release
and repeat on two keyboards, protected shortcuts, failure, dismissal,
lock, replacement and timeout. Repeat with both launchers in a disposable
session and report any typing before acceptance separately.

### t536

**Keys and text for a component outside the launcher.** Owner: Session focus
admission and the [text contract](../../native-text-files.md). Follows t535.

Text and focus are tied to a launcher opening. A search field or a password
field in a bar popout has no path. The general text trial closed under t111
without a grant for shell roles.

Decide first whether a presented component surface may hold a revocable focus
lease, and what it then receives: committed text and edits, named keys such as
Escape and the arrows, or key events with modifiers. Global shortcuts stay with
the WM. A lease must end when the surface is withdrawn, covered by a lock or
replaced.

The accepted decision is [207bij6b](../decisions/207bij6b-let-a-popout-hold-the-keys-while-the-user-types-in-it.md).
The [revision 21 draft](../../sophia-shell-r21.md) describes the grant.
The [lease tests](../investigations/4nde1mkl-what-the-revision-21-host-and-key-lease-tests-prove.md)
cover routing and accounting. The grant and records still need to be
connected to a working client.

Exit: an accepted decision, then the grant and its contract. Tests cover focus
taken and returned to the previous target, revocation while a key is held, and
refusal for a surface that is not presented. A client in each SDK edits a line
of text in a popout.

Run the lease cases in the [two-output matrix](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#test-matrix)
with independent C and Rust clients against a live Session in a guest.
For m22, moving focus from A to B clears any pending key claim and ends
an active lease with reason 6. For m24, acknowledge a key-requested
opening on A as consumed, then request a popout on B with its event id.
The popout opens without keys and the claim cannot be used again. Also
start with a lease on A and verify that Session closes and settles A's
popout before granting B's. Record both cases alongside [t540](#t540).

### t537

**More and larger component surfaces.** Owner: Session admission and Engine
presentation. t109 closed with the edge provider and has no successor.

Under the pull profile a bar may have one popout, and a component has one
4 MiB source. The [shell files](../../sophia-shell-files.md) allow less for an
accepted image when all four roles are selected. A popout is refused above
1,024 pixels and the bar and its popout share 64 targets, limits that already
restrict Lom. There is one component for each of four roles, and no role for a
transient overlay such as a volume display.

The work has two stages, in one task.

**Stage 1: overlay and existing limits.** The
[decision](../decisions/k3v8qd2m-admit-an-input-transparent-overlay-and-raise-two-component-content-limits.md)
admits one input-transparent overlay for a granted pull bar. It reserves no
space. Session bounds its lifetime even if the owner stops answering.
The same stage raises the popout extent and the scene target limit.

**Stage 2: more popouts and sources.** Popouts for roles other than the bar,
more than one target for a component, and a source sized to its targets. This
stage waits for t538. A binding with a popout matches its whole output, so
with two owners the upper one would take presses meant for the lower. The
source is fixed and sealed before launch and each possible target reserves two
destinations within a 64 MiB account, so a larger source means a maximum
declared at launch or a relaunch. The 4 MiB figure is written into the funding
and reservation code as well as the contract. More targets would still share
one loan and one changed picture for each commit unless the record changes
that.

Quotas, placement and the rule that a component cannot cover secure UI stay
with Session and Engine.

Exit: an accepted decision for each stage, then the admission and presentation
changes. Stage 1 tests: a click through an overlay reaches the application and
its cursor still shows, an overlay never appears over a lock cover and is not
replayed at unlock, and each pixel and target limit holds at its bound and
refuses one past it. Stage 2 tests: a second popout refused while the first
keeps working, output loss, and a refused grant that leaves the component's
other surfaces working.

### t538

**Transients across components.** Owner: Engine input and presentation. Needed
before stage 2 of t537, or in the same change.

The [decision](../decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md)
gives the launcher precedence. At `452bb3972`, opening the launcher withdraws
the popout without waiting for its owner. An outside press on any output
dismisses the popout and activates nothing underneath. The
[test review](../investigations/freko26m-which-popout-dismissals-the-shell-tests-exercise.md)
records which cases still need proof. The task remains open.

Exit: a stated rule for which transient surfaces may be open together and what
closes each, held by Engine. Components exchange no messages. Tests cover a
launcher opened over a popout, a press on another component, a press on the
bar itself while its popout is open, a press on another output, two popout
owners, Escape once t536 allows it, a popout whose owner has stopped
answering, and a withdrawal deferred by a busy renderer while the component
still runs. Two of these cannot be shown yet: two popout owners wait for
stage 2 of t537, and Escape waits for t536.

### t539

**Theme and settings shared by components.** Owner: Session launch policy and
configuration.

A component's private `config` file cannot by itself keep several running
components on a shared theme. The
[decision](../decisions/x755bnfr-serve-a-shared-theme-and-component-settings-through-the-services-role.md)
uses service revision 6 to deliver a shared theme and separate settings.
Each reader switches when it has a whole version. The same decision calls
for a separate launch check that rejects a directory as a component's
`config` file. The theme delivery test does not exercise that check.

Exit: an accepted decision, then the desktop profile can grant several
components the same read-only theme source. A component learns of a new
version without a relaunch. The contract says whether components switch
together or one after another, and a test shows the stated behavior with two
components. A bad or missing file keeps the last good version. No write access
and no path outside the grant is added.

Closed on 2026-12-30 at master `959f1ae7f`. Evidence is in the
[investigation](../investigations/eipak3w6-how-shell-components-can-share-a-theme-and-follow-its-changes.md)
and the [decision](../decisions/x755bnfr-serve-a-shared-theme-and-component-settings-through-the-services-role.md):
service revision 6 in both SDKs, a guest run with two confined components
following four theme versions, and the full gate at `6d9b90f4d`. Not shown in
a guest: a lock, a stalled reader and a C client. Not shown at all: a physical
desktop.

### t540

**Summoning shell UI.** Owner: WM bindings and Session control.

A key can open the launcher, the lock and the window switcher. No binding or
command reaches a named surface of another component, such as a bar's popout.
[Scripting](../../scripting.md) lists shell discovery and invocation as future
extensions.

The accepted decision is [ei8cndcv](../decisions/ei8cndcv-let-a-key-or-a-granted-caller-ask-a-component-for-a-named-opening.md).
The [revision 21 draft](../../sophia-shell-r21.md) describes the records.
The [private Runtime checks](../investigations/4nde1mkl-what-the-revision-21-host-and-key-lease-tests-prove.md)
cover base negotiation. Named openings remain disabled.

Exit: a component can advertise a bounded set of named openings. The profile
can bind a key to one, and an authorized caller can request one through the
existing control path. An opening carries no arguments beyond its name. Tests
cover an unknown name, a component that is not running, and a caller without
the grant.

Run m22 and m23 of the [two-output matrix](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#test-matrix)
with independent C and Rust clients against a live Session in a guest.
Dispatch an opening to A, then move focus to B. The opening stays
pending on A and loses its key claim. In a separate run remove A while
the opening is pending. Session must cancel it once with the same event
id, invalidate its claim and send nothing to B. [t536](#t536) covers
the active lease and the attempt to use A's claim on B.

### t541

Phase 6 of [Sophia 0.1](queue-01-critical-path.md#sophia-01). Verify the
default profile on the signed candidate before the release review. A trial
presenter receiving a synthetic record alone leaves the application path open.

**Notices from ordinary applications to a native presenter.** Owner: portal
admission and Session. Related: t045, which accepts the portal group on a
signed release and does not cover this.

The [notification files](../../portal-notification-files.md) are a trial and
are off by default. Applications post notices through the desktop's usual
notification interface, and no bridge from it was found.

Exit: an ordinary application's notice reaches a granted presenter in a
default profile, with its actions resolved against what was presented. The
contract states the bounds on senders and live notices, what a presenter
learns about the sender, and what happens with no presenter. History and
do-not-disturb stay client features unless a contract is needed for them.

Follow [the Konche interaction target](../milestones/fscc1gbq-select-konche-for-the-niltempus-bar-and-launcher.md#how-notices-work).
Show two notices from the same application. Click an action on one and
verify that only that notice settles. A click outside both cards must
reach the application. Check replacement, expiry and a late click.
Post during lock and verify that no text or action is exposed until
unlock. Present only notices that are still current.

### t542

**A window list for a granted bar.** The
[decision](../decisions/e3tw5sr8-let-a-granted-bar-read-the-window-list.md)
was accepted on 2026-12-31. Session projects eligible top-level windows
and dialogs from the policy scene, including minimized and unplaced
windows. The broker and the component grant both limit disclosure.
Only a fresh click bound to the corresponding presented row can request
focus. The WM chooses whether to restore a minimized window.

Keep [t043](queue-14-native-wm-and-shell-product.md#t043) independent. A
bar showing just the focused label needs no list, trust or activation.

First test a minimized dialog and an unplaced top-level window with one
broker entry missing. Both rows must appear, only the authorized one may
request focus, and its click must fail on the other row.

**Exit.** Specify bounds, publication rate, read lifetime and budget.
Deliver the contract, layout, fixtures and both SDKs together. Exercise
the decision's disclosure table, lock, revocation, broker restart,
stale snapshots and action checks. Show independent C and Rust clients
reading the list and requesting focus against a live Session. Record
what the WM actually did and verify the focused-label grant alone
cannot open the list.

### t543

**A pull bar on every output.** A desktop may stack monitors vertically,
place them side by side or offset their edges. A bar belongs to the output
it serves. Its work area, pointer targets and popouts must follow that
output through a layout change. The [one-output finding](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md#one-output)
applies to revision 19, including the paired Nix build. The second surface
in that build is a popout.

On 2026-12-31 niltempus accepted [one bar connection for every logical output](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#acceptance).
The [revision 22 draft](../../sophia-shell-r22.md) describes the proposed
wire layout. The 0.1 desktop should select a bar on every eligible output
by default. Each mirror group counts once. Only one popout may be open
per bar connection.

Work in three steps for Linux 0.1.

1. The [first step](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md#one-bar-on-a-desktop-with-several-outputs)
   gives a revision 19 or 20 pull bar one logical output for its launch.
   Use the preferred connector when present and the committed primary
   otherwise. Ambiguous names fail. A launcher joins on the output of
   its opening even when Session publishes several outputs. Verify the
   preference with a supervised bar and keep physical evidence separate.
2. Run one revision 22 connection on two fixed outputs. Before exec,
   reserve both source sets in full or refuse the launch. Verify the
   [account](../../sophia-shell-r22.md#sources-and-bytes) with the
   launcher present. If a later output has no free source, report the
   reason and leave the funded bars alone. Check both SDKs with and
   without pointer input. Each output must be able to make progress
   while a copy on the other is delayed.
3. Keep the connection through a display change. Add the second output,
   unplug it during a copy, then return it under the same output ID.
   Verify that the first stream survives, a late completion cannot reach
   the new bar, and every reader finishes before its source is reused.
   Include a scale-only change, a cancelled press and an open popout.
   Keep stale pictures inert throughout the transition.


Keep the surface counts in [t537](#t537) separate. The per-output cases
in t101 and t081 and the retirement check in t492 need this evidence.

**Exit.** Publish the contract, wire layout, fixtures, both SDKs and
Sophia. Publish matching Quickshell and Konche revisions and pin them
in Niltempus so the default profile requests a bar on each eligible
output. Verify the nested Quickshell and SDK revisions in the build.

Account for all 33 rows of the [test matrix](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md#test-matrix).
For each result name the check, kind of evidence, exact revisions,
log digest and limits. [t540](#t540) and [t536](#t536) own m22–m24
for 0.1. Keep those rows open until their own guest runs pass.

For every other row run independent C and Rust clients against a live
Session in a guest, with only the following exceptions. Each exception
needs a named test of the behaviour it claims.

| Rows | Required evidence |
| --- | --- |
| m16 | Both real clients read a reordered bindings file from a scripted peer. Pair this with the Session check that binding identity follows the output when its position changes. |
| m18 | Exercise rollback on both sides of publication through Session and Runtime, including the wire record order and one settlement. |
| m26 | Exhaust the launch budget before the first source. Check refusal before launch and release of the reservation. |
| m27, m28, m30 | Offer the incompatible masks over 9P. Check refusal without fallback and the applicable source accounting through teardown. |

Run the [combined unplug sequence](queue-01-critical-path.md#first-two-output-candidate)
side by side, then stacked with offset edges and different scales.
Include a negative origin in the layout tests. Supplement guest results
with named tests for outcomes the clients cannot force, including an
unconfirmed copy in m13 and stale commits, credits and acknowledgements
in m14. A stale click alone does not establish these outcomes.
For m10, distinguish the two funded sources on the Linux host from
the three in the golden example. Record both the exhaustion result and
the difference in counts.

Repeat the visible sequence on the selected desktop with Konche as bar
and launcher. Exercise the supported single-output profile on the final
revision, including an absent preference with a known primary (m31).
Compare the public pins with the tested sources and rerun affected
checks. If Session, Runtime or either SDK differs, repeat the combined
unplug runs and the single-output checks. Keep physical acceptance on
the [release checklist](queue-01-critical-path.md#first-two-output-candidate).

The [packaged Konche guests](../investigations/dia1s2co-can-one-packaged-konche-serve-two-screens-independently.md)
confirmed independent clicks and lock coverage on one and two virtual
cards with fixed outputs. After the shutdown fix the guest init reaped
only the two sound helpers. The strict check still refused those records.
The [combined unplug guests](../investigations/0bs396sd-what-the-two-output-bar-tests-prove-across-unplug-and-return.md)
passed with both independent clients. The [packaged connector change](../investigations/dia1s2co-can-one-packaged-konche-serve-two-screens-independently.md#packaged-return-and-second-launcher-opening)
passed on private pins. The strict checker refused the planned
launcher replacement. Compare the final public pins, repeat the
combined unplug pair and check the single-output profile including
m31. Keep the separate shutdown finding visible.

### t544

Parallel design work for independently released desktops. The first
deliverable is a reviewed decision covering release selection, authority
and recovery. The Linux 0.1 exit does not require live reload.

**Reload one desktop part without logging out.** Decide how to reload
the bar, launcher or window manager from the release the administrator
selected. Keep the window manager and its profile together because the
profile binds shortcuts to its actions. Start with a bar restart from the
same release.

Before changing the selection during a session, separate installation and
selection from login preparation, which needs an empty login group. Audit
deferred application launches and helpers that follow `current`. Pin each
running part to its verified release and retain the old release for recovery.

The proposal lets a trusted shortcut or an explicitly granted caller name
one part. Session resolves the selected release once. It refuses caller
paths, wider grants, a different Sophia revision, and requests during a
lock, replacement or cleanup. Revoke the old input targets before stopping
the old owner. Give the replacement a fresh grant and connection. Bound
the time a missing bar can retain its work area.

**Exit.** Agree on a readiness check and deadline for each part. Show a
first presented bar, a working launcher and a window manager restored from
a copy of its last committed checkpoint. Exercise a failed start, a timeout,
a lock and a selection change during reload. Show that owners never
overlap, recovery tries the pinned old part at most once, and a failed
trial cannot replace the saved checkpoint. Keep applications, window
positions and unrelated parts intact. Report the release running each part.

## Held for release acceptance

niltempus decided on 2026-12-31 that these are checked in one sitting at the
next release, not in sessions of their own:

- t538 on real hardware: a launcher opened over a popout, an outside press on
  another component and on another output;
- a second monitor: a pull bar when a second output is present at login and
  when one is added while it runs, as read in
  [ldrcw6um](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md);
- hover across an unlock that withdrew a popout, once a host offers
  revision 20.

## Connections

A review on 2026-12-30 by the agent that built Lom's pull client corrected
t534, t535, t537 and t538. It gave this order of need for Lom, as its reading
of Lom's accepted steps: the reload half of t539, then t535, then stage 1 of
t537, then t538 and t540. It found no accepted Lom step that needs t536. It
also named three wants that sit outside this plan: the focused label (t043),
the session actions already decided under t110, and a stable output name for a
different bar on each screen.

The [services role](../../sophia-service-files.md) supplies host facts and is
tracked under t110. Bluetooth, brightness, media and a tray follow there and
are not repeated here. Background surfaces remain t049. The focused label is
t043, the window list is [t542](#t542), and idle observation remains
part of t110.

The [concept note](../concepts/uy81of9i-separate-shell-processes-stay-consistent-by-sharing-modules-and-session-facts.md)
gives the reason for one process for each role. [todo.md](../../../todo.md)
alone owns task state and order.
