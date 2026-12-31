---
id: ex9t6sny
date: 2026-12-30
kind: plan
tags: [plan, shell, protocol]
---
# Component contracts for a full native desktop shell

## Scope and exit

A native shell today can draw a bar, one popout, a launcher and a dock, and can
react to clicks on declared targets. It cannot follow the pointer, take text in
a panel, open a second popout, share a theme, be summoned by a key of its own,
or show a notice from an ordinary application. The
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

These rules bind every task here:

- Contracts stay generic. No task names a toolkit or a shell, and none adds a
  client-specific test to this repository.
- A wire change carries its layout, golden records and both SDKs in one change,
  with an independent C client and a Rust client reading the same records.
- Every grant is denied by default and revocable. A component learns nothing
  about another component, an application or the desktop outside its surface.
- Lom is the existing consumer. A minimal independent probe is enough to prove
  a contract. No task requires a new shell.

t535, t536 and t537 extend what the [content contract](../../content-shell.md#input-and-dismissal)
withholds on purpose. Each starts with a decision record that niltempus
accepts before any wire or code changes. For input the direction is already
written in [target-resolved input](../../target-resolved-input.md), so t535
chooses among specified parts and is not a new design.

This plan allocates no revision, capability bit or record number.

## Task details

### t534

**The pull path in both SDKs.** Owner: the shell role contract and the two SDK
repositories. Depends on t461.

The current pixel path is private in name. Lom already uses it from the public
Rust SDK as a source dependency. The C adapters are built only by special
targets with socket-pair controls. On the Session side the path is a
non-default Cargo feature and runs on Linux x86-64 only. The Nix default
package enables the pull feature; the popout is in a separate package.

A read on 2026-12-30 found that the pull bar presents on exactly one output.
The profile record names one output, the runtime joins one panel, and the
client refuses to start with two. A panel on every output needs a contract
change and is not part of this task. The same read found no independent C or
Rust client that presents a bar and a popout against a live Session: the
existing ones present a bar alone, or use a socket pair.
The [investigation](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md)
holds the references and names who must settle the second output for t101,
t081, t492 and stage 2 of t537.

Exit: the component pull profile is stated as supported or as replaced, with
its revision and masks, the hosts it runs on and whether Session ships it by
default. Both SDKs build and install it by default. A C client and a Rust
client each present a bar and one popout against a live Session in a
disposable desktop, from the installed libraries alone, and pass through a
lock, a dismissal and a logout. Sophia's pins follow.

### t535

**Pointer input on a component's own surface.** Owner: Engine input and Session
admission.

A component receives one coordinate-free action when the primary button is
released inside a declared target. It cannot highlight what the pointer is
over, tell a press from a release, see another button or follow a drag. Lom
documents the lack of hover styling.

The proposed record is [s41omo34](../decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md).

This is not a blank decision. [Target-resolved input](../../target-resolved-input.md#event-classes-pacing-and-failure)
already specifies three parts and lists continuous shell targets as open:

- a drag carries a value normalized to its target, with one stream for each
  seat, one replaceable pending value and reserved room for the final value;
- local coordinates need a separate revocable capability naming region,
  precision and rate;
- hover and pressed feedback is chosen by Engine among looks committed in
  advance, and the client is not told.

The decision is which parts to activate and which to amend. The third does not
fit the pull profile as written, which allows one placement for a surface. The
record must choose between amending that profile and telling the client about
enter and leave so that it draws its own feedback. The reviewer who knows the
pull path leans to enter and leave with a normalized drag and no raw
coordinates in a first version. A pull commit carries one changed picture
after a full repaint, so client-drawn hover needs a latency measurement before
anyone promises it.

The record must also settle:

- whether hover, press and modifiers are separate grants, since modifiers
  disclose keyboard state while an application has focus;
- one owner for scroll. t040 is deferred and covers wheel steps on indicators;
- what may change in a repaint during a drag without ending the capture.
  Capture survives only while target identity, generation, action, bounds,
  allocation and scale are equal, so a slider's track is the target, not its
  thumb;
- enter and leave when a surface appears, moves or leaves under a still
  pointer, bound to presentation and not to submission;
- cursor shape over a component, touch, and two seats, even if only to exclude
  them.

Motion cannot share the action journal, which is capped and expires on a
one-second acknowledgement. Other buttons are suppressed during a capture
today, so press and release for them is new Engine state.

Exit: an accepted decision, then a negotiated contract with its grants. Every
hover and press has an ordered end on leave, cancel, withdrawal, lock, output
loss and device removal. Tests cover denial, a stale target, a moved or
withdrawn surface during a drag, a flood that does not delay another
component, and a lock taken while a target is hovered and while it is pressed,
after which nothing looks active at unlock. A client in each SDK shows hover
and a drag in a disposable desktop, with the measured delay from motion to
picture.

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

Exit: an accepted decision, then the grant and its contract. Tests cover focus
taken and returned to the previous target, revocation while a key is held, and
refusal for a surface that is not presented. A client in each SDK edits a line
of text in a popout.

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

**Stage 1: an overlay and the existing limits.** A transient overlay takes no
input and no reservation. Engine must pass input through it. Today any
allocation takes the presses under it, and an open popout takes the next press
anywhere on its output and hides the application cursor across it. The
decision says whether an overlay can open without the bar, who ends it when
its owner hangs, and whether the pixel and target limits rise.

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

An outside press dismisses a bar popout and a lock withdraws it. A press
inside a launcher, dock or edge stacked above the bar does not.
`content_binding_at_point` searches from the top, stops at the first match and
checks only that binding for a popout. This is read from the code and no test
covers it. Nothing found in Session closes a popout when the launcher opens.

Exit: a stated rule for which transient surfaces may be open together and what
closes each, held by Engine. Components exchange no messages. Tests cover a
launcher opened over a popout, a press on another component, a press on the
bar itself while its popout is open, a press on another output, two popout
owners, Escape once t536 allows it, a popout whose owner has stopped
answering, and a withdrawal deferred by a busy renderer while the component
still runs.

A second finding from reading: while the launcher holds focus, pointer routing
considers only the launcher's surface, so an open popout stays up and no press
dismisses it. The first three gaps need no wire change, so this task can start
before t537. Proposed records, both on branch `t537/component-surfaces` at
`a4e15797a` and not yet on master: `p7n4xw9c` for this rule and `k3v8qd2m` for
stage 1 of t537.

### t539

**Theme and settings shared by components.** Owner: Session launch policy and
configuration.

Each component may read one `config` path. Its home is empty. Components that
should look alike have no common file to read, and a change cannot reach them
while they run. On Linux a bound file is expected to keep its old content
after an atomic replacement, which is not tested. Lom's first need here is
reload: a config file replaced by an editor is not seen today.

The [investigation](../investigations/eipak3w6-how-shell-components-can-share-a-theme-and-follow-its-changes.md)
of 2026-12-30 recommends that Session read one file named by the operator and
serve its bytes, unparsed, as a `theme` object in the
[services role](../../sophia-service-files.md). That reuses the reader grant
and version announcements, needs no file grant on macOS and leaves the shell
layout alone. It needs a new service revision and a size limit of its own,
since a service record is 1,024 bytes today.

This starts with a decision record, like t535 to t537. niltempus decides the
size limit, whether components may switch one after another, and whether
programs started by a recipe may read the theme. The record must compare the
recommendation with a read-only directory grant, and say what it does for a
component's own settings, which the theme object does not carry. It must also
settle the difference the investigation found between the launch code, which
accepts a directory for `config`, and the contract, which allows a file.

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

Exit: a component can advertise a bounded set of named openings. The profile
can bind a key to one, and an authorized caller can request one through the
existing control path. An opening carries no arguments beyond its name. Tests
cover an unknown name, a component that is not running, and a caller without
the grant.

### t541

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
are not repeated here. Background surfaces remain t049, the focused label and
a window feed t043, and idle observation the deferred part of t110.

The [concept note](../concepts/uy81of9i-separate-shell-processes-stay-consistent-by-sharing-modules-and-session-facts.md)
gives the reason for one process for each role. [todo.md](../../../todo.md)
alone owns task state and order.
