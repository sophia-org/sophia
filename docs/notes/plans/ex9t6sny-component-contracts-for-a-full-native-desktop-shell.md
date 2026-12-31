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
accepts before any wire or code changes.

This plan allocates no revision, capability bit or record number.

## Task details

### t534

**The pull path in both SDKs.** Owner: the shell role contract and the two SDK
repositories. Depends on t461.

The current pixel path is private in name, and its C adapters are built only by
special targets with socket-pair controls. A new client has nothing installed
to link against.

Exit: the component pull profile is stated as supported or as replaced, with
its revision and masks. Both SDKs build and install it by default. A C client
and a Rust client each present a bar and one popout against a live Session in a
disposable desktop, from the installed libraries alone. Sophia's pins follow.

### t535

**Pointer input on a component's own surface.** Owner: Engine input and Session
admission. Related: t040, which stays the task for wheel steps on indicators.

A component receives one coordinate-free action when the primary button is
released inside a declared target. It cannot highlight what the pointer is
over, tell a press from a release, see another button or follow a drag. Lom
documents the lack of hover styling.

Decide first how much of the pointer a component may see inside its own
presented surface: enter and leave for each target, position within a target,
press and release with the button and modifiers, capture until release, and
scroll. The decision must keep presented-target selection, rate and precision
bounds, and revocation. It must say what stays undisclosed, including anything
outside the component's surface.

Exit: an accepted decision, then a negotiated contract with its grant. Tests
cover denial, a stale target, a moved or withdrawn surface during a drag, lock
during capture, and a flood that does not delay another component. A client in
each SDK shows hover and a drag in a disposable desktop.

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

A bar may have one popout. Each component has one 4 MiB source, which a
launcher or cover for a large output may not fit. There is one component for
each of four roles, and no role for a transient overlay such as a volume
display.

Decide first which of these to lift and how they are bounded: popouts for
roles other than the bar, more than one target for a component, a source sized
to its granted targets, and a transient overlay that takes no input and no
reservation. Quotas, placement and the rule that a component cannot cover
secure UI stay with Session and Engine.

Exit: an accepted decision, then the admission and presentation changes. Tests
cover each new bound at its limit and one past it, output loss, and a refused
grant that leaves the component's other surfaces working.

### t538

**Transients across components.** Owner: Engine input and presentation.
Depends on t537.

An outside press dismisses a bar popout and a lock withdraws it. Nothing found
closes it when the launcher opens or when the user presses Escape, and one
reader inferred from `content_binding_at_point` that a press on a component
stacked above the bar leaves the popout open. That inference is untested.

Exit: a stated rule for which transient surfaces may be open together and what
closes each, held by Engine. Components exchange no messages. Tests cover a
launcher opened over a popout, a press on another component, Escape once t536
allows it, and a popout whose owner has stopped answering.

### t539

**Theme and settings shared by components.** Owner: Session launch policy and
configuration.

Each component may read one `config` path. Its home is empty. Components that
should look alike have no common file to read, and a change cannot reach them
while they run.

Exit: the desktop profile can grant several components the same read-only
theme source. A component learns of a new version without a relaunch. The
contract says whether components switch together or one after another, and a
test shows the stated behavior with two components. No write access and no
path outside the grant is added.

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

The [services role](../../sophia-service-files.md) supplies host facts and is
tracked under t110. Bluetooth, brightness, media and a tray follow there and
are not repeated here. Background surfaces remain t049, the focused label and
a window feed t043, and idle observation the deferred part of t110.

The [concept note](../concepts/uy81of9i-separate-shell-processes-stay-consistent-by-sharing-modules-and-session-facts.md)
gives the reason for one process for each role. [todo.md](../../../todo.md)
alone owns task state and order.
