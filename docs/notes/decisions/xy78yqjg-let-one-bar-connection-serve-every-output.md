---
id: xy78yqjg
date: 2026-12-31
kind: adr
status: proposed
tags: [adr, shell, outputs, pull]
---
# Let one bar connection serve every output

## Context

niltempus requires a bar on every monitor, with the monitors stacked, side
by side or offset, of different sizes and at different scales.
[t543](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543)
tracks it. Source and contract references are to `a5cf22564`.

The protected pull path shows a bar on exactly one output. The
[pull profile](../../sophia-shell-pull-v1.md) fixes that number in three
places.

- Before the producer runs, the trusted launcher reserves "one source, two
  Session destinations per possible target, the helper and bounded
  outstanding work" and binds them to one protected launch (lines 27-35).
- The discovery record `SP1D` "describes one allocation and output" (lines
  48-51). The paired profile adds a popout "on the same output" and keeps
  "one connection, file, 4 MiB producer source, helper, outstanding loan
  and frame stream" (lines 78-88).
- The runtime joins a pull bar only when the connection holds exactly one
  panel (`crates/sophia-runtime/src/shell_transport/files/panel/listener.rs`,
  `join_panel_stream`).

The source is handed over once. `PullPanel::attach`
(`crates/sophia-runtime/src/private_transfer/pull.rs:80-94`) gives the
producer a fixed source on a single-use channel and notes that "the
producer may keep aliases, so no local retirement can refund the source or
its slot". No descriptor reaches a running producer afterwards.

Any change to the output facts ends a bar today. The frame key includes
`facts_generation`, the panel stops on any change of it
(`crates/sophia-session/src/shell_component_connections/panel.rs:155`), and
targets and credits compare it. A topology change is a rebuild that pauses
shell presentation and stops every component.

With two outputs at login, the independent clients and Lom read two rows in
`Outputs` and exit, and Session retries the slot at intervals that grow to
60 seconds. The
[investigation](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md)
records this as read from source. A sign-in with two rows has not been
observed.

The account is small. One shared 64 MiB account funds every component. A
paired bar takes five 4 MiB extents and overhead, and a launcher three
(`shell_component_connections/panel.rs:11-41,218-236`,
`private_transfer/pull/paired.rs:45-61`). Three bars of that shape and a
launcher exceed it. The 16 rows that `Outputs` may hold are not 16 funded
bars.

Much of what a second bar needs is already per output in the
[shell files contract](../../sophia-shell-files.md). `Outputs` lists up
to 16 outputs, each with an opaque identity, a generation, a local size and
a scale. An allocation request names its output. The limits allow one panel
and three popouts per output. A candidate, a standing demand and a frame
stream each name one output. A shell component is told the local size of an
output and never its place on the desktop.

The earlier transfer path joined one panel for each of one or two outputs on
a single connection. A desktop with two monitors still depends on it, which
is what keeps the old ring from retirement under t492.

## Decision

### 1. One connection, one bar for each logical output

A bar component signs in once and may hold one bar allocation on every
eligible logical output. A group of mirrored heads is one logical output and
has one bar. Session does not start one process for each output. A
capability bit selects this. No bit number is assigned here.

A shell written as one process, with one clock, one theme and one set of
services, then draws the same state on every monitor. Session keeps one
launch, one trust decision and one record of which component is the bar.

### 2. An output is an identity and a generation

The client names an output only by the `output_id` and
`output_generation` in `Outputs`. It is given no connector name, no
index it may rely on and no primary output. The order of the rows carries no
meaning. Text that tells outputs apart for a person belongs to the output
role and is not part of this decision.

### 3. Every coordinate is local

Sizes, anchors, placements and targets are local to an output or to a
surface on it, as they are today. The client is not told where an output
sits on the desktop.

Session already settles the arrangement. It moves a profile's negative
positions to a nonnegative origin before publication
(`crates/sophia-session/src/desktop_output_topology.rs:416-430,449-504`,
tested in `tests/native_output_topology.rs:275-356`), and applies resolved
layouts as well as the left-to-right default. Stacked, side-by-side and
offset arrangements, a gap and a negative X or Y therefore need no rule on
the client's side.

When an output moves, the client keeps its allocation. Session projects the
bar's reservation and its hit testing again at the new position. A popout
stays within the output of its parent bar and never crosses to another.

### 4. Each output has its own size and scale

A bar is drawn at the pixel geometry granted on its output. The client uses
the granted pixels and never rounds for itself. The thickness in the
desktop profile is in logical units and is scaled for each output, so two
outputs at different scales give two bars of different pixel heights from
one setting.

Placement requires an integer scale and exact divisibility today
(`metadata_shell/content.rs:907-944`). An output whose scale does not meet
that gets no bar and reserves no space, with a reason the client can read.
The other outputs keep theirs.

### 5. A bounded set of sources, reserved before launch

Before the producer runs, the launcher reserves a bounded number of
independent sources, each with its destinations, and charges all of them to
this launch until they can safely be released. The number is the most bars
this launch can ever show. It is set from the account and the desktop
profile, and it is not the number of rows in `Outputs`.

A source is bound to an output only after any earlier use of it has settled,
and each binding has a fresh binding generation. No descriptor is added
later, over 9P or on the client's request. The contract must state the
bound, the bytes for each source, and how the paired popout is funded when
only one may be open on the connection.

When every source is bound, a further output has no bar and reserves no
space, with a reason. No output that has a bar loses its work area for it.

Each bound output has its own allocation, discovery row, loan, frame stream
and credit, so a cancelled or refused picture on one output does not stop a
picture on another. That is the whole of the independence. One journal
serves the connection: if it stalls, if the peer fails, or if custody of a
loan fails, every bar on the connection is affected.

Clicks, hover and popouts are scoped to the allocation they arrived on, and
an action names its output and binding.

### 6. A bar survives changes that do not touch its output

A bar under this capability is keyed to the binding of its own output, not
to the generation of the whole `Outputs` list. The contract defines that
per-binding generation, or an equivalent, and the frame key, targets and
credits compare it in place of `facts_generation`. A new order of otherwise
equal rows changes nothing.

When an output is added, the list changes and the client may ask for a bar
there if a source is free. The bars already shown keep their allocations,
pictures and streams.

When an output is lost, or its size or scale changes, Session does these in
order for that binding alone: it revokes input at once; it settles each
pending allocation, frame and loan exactly once; then it retires the
binding. Nothing is refunded or reused before that. A frame, credit or
action that still names the old binding is refused as stale, including after
the same output identity returns. The other bars continue.

A change of position alone leaves the client's allocation as it is (section
3).

A rebuild may pause physical scanout on every output while it runs. That is
separate from the logical bar: the binding, its pictures and its stream are
preserved across the pause and are not started again.

This replaces the present rule that any change of the output facts stops
the bar, for components that offer the capability.

### 7. A client without the capability keeps one bar

Negotiation is unchanged. The offer must still match the bar profile of the
Session build exactly: `0x30040781` on the default build and `0x10040781` on
the named `sophia-pull` build. There is no fallback between them.

Such a client receives exactly the launch shape it has today, decided before
negotiation: one source, the same descriptors and the same accounts. How
Session knows before the offer which shape to prepare is for the contract to
resolve; the component's profile entry is the likely place.

It is served on one selected output. That output is the one the desktop
profile names for the bar, when it names one; otherwise the committed
primary output. It is not chosen from pointer focus or from the order of
rows. The selection is pinned until that output is lost or the component is
launched afresh. If the named output is absent at launch, the committed
primary is used.

Session projects that one row consistently: the client's `Outputs` holds
only it, and allocations, discovery and input use the same projection. The
wire still carries one row when other outputs exist. The other outputs have
no bar and reserve no space. When the selected output is lost the bar ends
as it does today, and the next launch selects again.

### 8. Named openings and key leases

Under the revision 21 drafts, a named opening is bound once, at dispatch, to
one presented output and its binding. It is not moved when focus moves or
when that output is lost; it is cancelled instead. With one popout on the
connection, a press on another output's bar dismisses an open popout and is
not also taken as an activation there.

### 9. Limits of this decision

It covers the bar role on the pull path. It does not add a second bar on one
output, a surface that spans outputs, a different shell on each output, or
the transfer path's retirement. It keeps the surface counts of t537 apart:
more surfaces on one output is that task's question.

## Alternatives

- **Start one component for each output.** Rejected. Each process would hold
  its own clock, theme and service state and they would drift apart. A shell
  built as one process with a panel for each screen could not be used as it
  is. Session would hold several launches and grants for one role.
- **Tell the client the desktop arrangement.** Rejected. Nothing a bar draws
  depends on it, and local coordinates are what make every arrangement work
  without a client rule.
- **One shared source and one loan for all outputs.** Rejected. One
  cancelled picture would hold back every output, and the source would be
  sized for the worst set of monitors.
- **Add a source when an output appears.** Rejected. The producer is given
  its source once, before it runs, and may keep aliases to it. A descriptor
  that arrives later would have to come over 9P or at the client's request.
- **Keep stopping every component on a topology change.** Rejected for
  clients with the capability. Plugging in a monitor would blank the bar on
  the monitor already in use.
- **Leave it to the transfer path.** Rejected. That path is the one t492
  retires.

## Choices for niltempus

The integration lead reviewed these on 2026-12-31 and agrees with each
recommendation as worded here.

- **A.** One connection serves every output (section 1), or one component
  for each output. Recommended: one connection.
- **B.** A bar on every eligible logical output by default once the client
  offers the capability, one for a mirror group, or only on outputs the
  profile names. Recommended: every eligible logical output, with a profile
  setting to leave one out.
- **C.** One open popout for each output, or one for the whole connection.
  Recommended: one for the connection at first.
- **D.** For a client without the capability: the output the profile names
  when it names one, otherwise the committed primary, pinned until that
  output is lost or the component is launched afresh. Never pointer focus or
  row order. Recommended as stated.
- **E.** When no source is free for a further output, show no bar there and
  keep the funded ones, or refuse the component. Recommended: keep the
  funded bars and report the output that was left out.

## Test matrix

Each row runs with independent C and Rust clients against a live Session.
The legacy rows run with a client that lacks the capability, on the build
whose mask it offers.

| Case | Outputs | What must hold |
| --- | --- | --- |
| Side by side | two, equal | a bar on each; each reserves only its own work area |
| Unequal | two, different width and height | each bar has its output's granted pixels; neither is cut or stretched |
| Stacked | one above the other | the upper bar does not take presses meant for the lower |
| Offset | edges not aligned | a click reaches the target under the pointer on its own output |
| Negative X and negative Y | profile positions below zero | published origin is nonnegative; behaviour as side by side and stacked |
| Gap | outputs not touching | as side by side |
| Mixed scale | scale 1 and scale 2 | pixel heights differ, logical thickness matches |
| Unsupported scale | one output at a scale placement refuses | no bar and no reservation there, with a reason; the other keeps its bar |
| Mirror group | two heads mirrored, one separate | one bar for the group, one for the other |
| Sources exhausted | more outputs than reserved sources | funded bars stay, the rest report a reason, no work area is lost elsewhere |
| Add | one, then a second | the first bar is not interrupted; the second appears |
| Remove | two, then one, popout open on the lost one | input revoked at once; popout, targets, frame and loan settled once; the other bar continues |
| Unplug during copy | loan outstanding on the lost output | the loan settles exactly once; no early refund or reuse of the source |
| Replug with the same identity | lost, then returned | a fresh binding; a stale frame, credit or action is refused |
| Move | two, repositioned while running | the client's allocations are unchanged; reservation and hit testing follow the new position |
| Reordered rows | same outputs, new order | nothing changes |
| Resize or rescale | one output changes mode or scale | only that binding is settled and granted again |
| Rollback | an output change that is rolled back | bindings are as before; nothing is settled twice |
| Lock and unlock | two | both covered, both return without input |
| Memory pressure | two | a cancelled picture on one output is retried without stopping pictures on the other |
| Press across outputs | popout open on A, press on B's bar | A's popout is dismissed; B takes no activation from that press |
| Named opening | two, opening dispatched to A | it presents on A; it is cancelled, not moved, if A is lost or focus moves |
| Legacy on its build | two, legacy client, matching build | one row in `Outputs`; one bar on the selected output; no bar or reservation on the other |
| Legacy on the other build | two, legacy client, other mask | refused as today, with no fallback |
| Legacy, preferred output absent | two, profile names an absent output | the committed primary is selected |
| Legacy, selected output lost | two, the selected one removed | the bar ends as today; the next launch selects again |
| Legacy, other output added or lost | change to an unselected output | the client's one row and its bar are unaffected |

Guest runs cover the software path. A physical second monitor, plugged and
unplugged, stays on the release checklist.

## Open questions for the contract

- How Session decides, before negotiation, whether to prepare the present
  launch shape or the set of sources (section 7).
- The number of sources, the bytes for each and the popout's funding within
  the 64 MiB account, and the reason codes for an output left without a bar.
- The form of the per-binding generation and which records carry it.
- What a user sees today when the pull bar refuses two outputs. It has been
  read and not observed, and section 7 replaces it.
- Whether hover and drag under revision 20 need a statement beyond "scoped
  to the allocation".

## Consequences

t101, t081 and the second stage of t537 can state their per-output exits
against one rule. t492 can retire the transfer path once a two-monitor
desktop has a pull bar. Both SDKs gain a session that holds several bars,
and their panel examples lose the check for exactly one output. No wire
number, layout, fixture, SDK or runtime change accompanies this proposal,
and nothing here has been run.

## Connections

[Pull profile](../../sophia-shell-pull-v1.md),
[shell files](../../sophia-shell-files.md),
[multi-monitor composition](../../multi-monitor-composition.md),
[output files](../../sophia-output-files.md),
the [investigation of outputs on the pull path](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md)
and the
[plan for component contracts](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md).
