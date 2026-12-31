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

The protected pull path shows a bar on exactly one output. Three things fix
that number.

- The discovery record names one allocation and output, or a bar and its
  popout "on the same output"
  ([pull profile](../../sophia-shell-pull-v1.md), `SP1D`).
- The runtime joins a pull bar only when the connection holds exactly one
  panel (`crates/sophia-runtime/src/shell_transport/files/panel/listener.rs`,
  `join_panel_stream`).
- The profile keeps "one connection, file, 4 MiB producer source, helper,
  outstanding loan and frame stream", and a change of output or topology
  "requires a fresh protected launch".

With two outputs at login the independent clients and Lom read two rows in
`Outputs` and exit, and Session retries with a backoff. A topology change
stops every component. The
[investigation](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md)
records both as read from source. No two-output run of the pull path has
been observed.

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

### 1. One connection, one bar for each output

A bar component signs in once and may hold one bar allocation on every
output that `Outputs` lists. Session does not start one process for each
output. A capability bit selects this. No bit number is assigned here.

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
sits on the desktop. Stacked, side-by-side and offset arrangements, a
negative desktop origin and a gap between outputs therefore need no rule on
the client's side: Session and Engine place each bar from the output's own
position. A popout stays within the output of its parent bar and never
crosses to another.

A client that needs to know which output is above or beside another has no
source for it under this decision. No bar reviewed for it needs that.

### 4. Each output has its own size and scale

A bar is drawn at the pixel size granted on its output, from that output's
scale in `Outputs`. The thickness in the desktop profile is in logical
units and is scaled for each output. Two outputs at different scales give
two bars of different pixel heights from one setting.

### 5. Each output has its own grant and its own pace

Each bar has its own allocation, discovery row, pixel source, outstanding
loan, frame stream and credit. A bar that is slow, cancelled or refused on
one output does not hold back another. Clicks, hover and popouts are scoped
to the allocation they arrived on, and an action names its output and
generation.

Session funds each output's source from the same account as today and
refuses a further bar when the account is spent, with a reason the client
can read. The contract must state the bound on outputs served and on bytes
for each, and whether one output may hold a larger share than another.

Whether a popout may be open on two outputs at once is choice C below.

### 6. Outputs come and go without ending the bar

When an output is added, `Outputs` changes generation and the client may
ask for a bar there. The bars on the other outputs keep their allocations,
pictures and streams.

When an output is lost, Session invalidates that output's bar, popout,
targets, loans and stream, each with a reason. A target or action from the
lost output is refused as stale and cannot reach another output. The other
bars continue.

A change of position alone, such as moving one monitor from the right to
above, changes nothing the client holds. A change of size or scale ends that
output's allocation and the client asks again.

This replaces the present rule that a topology change stops every component,
for components that offer the new capability.

### 7. A client without the capability keeps one bar

A client that offers a present mask is served on one output and is shown
one row in `Outputs`, so that it starts instead of exiting. Which output
is choice D. The other outputs have no bar and reserve no space. Its wire
format, its 4 MiB source and its restart on a topology change stay as they
are.

### 8. Limits of this decision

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
- **One shared source and one loan for all outputs.** Rejected. One stalled
  output would stall the rest, and the source would be sized for the worst
  set of monitors.
- **Keep stopping every component on a topology change.** Rejected for
  clients with the capability. Plugging in a monitor would blank the bar on
  the monitor already in use.
- **Leave it to the transfer path.** Rejected. That path is the one t492
  retires.

## Choices for niltempus

- **A.** One connection serves every output (section 1), or one component
  for each output. Recommended: one connection.
- **B.** A bar on every output by default once the client offers the
  capability, or only on outputs the desktop profile names. Recommended:
  every output, with a profile setting to leave one out.
- **C.** One open popout for each output, or one for the whole connection.
  Recommended: one for the connection at first. An outside press is settled
  against a whole output today, and one popout keeps that rule simple.
- **D.** For a client without the capability, serve the output that takes
  focus at startup, or an output the profile names. Recommended: the
  startup-focus output, unless the profile names one.
- **E.** When the account cannot fund a bar on a further output, show no
  bar there and keep the rest, or refuse the component. Recommended: keep
  the rest and report the output that was left out.

## Test matrix

Each row runs with independent C and Rust clients against a live Session,
and again with a client that lacks the capability.

| Case | Outputs | What must hold |
| --- | --- | --- |
| Side by side | two, equal | a bar on each; each reserves only its own work area |
| Unequal | two, different width and height | each bar has its output's width; neither is cut or stretched |
| Stacked | one above the other | the upper bar does not take presses meant for the lower |
| Offset | edges not aligned | a click reaches the target under the pointer on its own output |
| Negative origin | one left of or above the origin | as side by side; no client-visible difference |
| Mixed scale | scale 1 and scale 2 | pixel heights differ, logical thickness matches |
| Three or more | three, mixed | budgets hold; the bound in section 5 is reported at its limit |
| Add | one, then a second | the first bar is not interrupted; the second appears |
| Remove | two, then one, popout open on the lost one | its popout and targets are invalidated; no stale action is accepted; the other bar continues |
| Rearrange | two, moved while running | nothing the client holds changes |
| Resize or rescale | one output changes mode or scale | only that bar is re-granted |
| Lock and unlock | two | both covered, both return without input |
| Memory pressure | two | a cancelled picture on one output is retried without stalling the other |
| Legacy | two, client without the capability | one bar on the chosen output, no bar and no reservation on the other |

Guest runs cover the software path. A physical second monitor, plugged and
unplugged, stays on the release checklist.

## Open questions for the contract

- The output role's snapshot rule says logical positions are nonnegative. A
  negative-origin row in the matrix needs that rule read again, in the
  output role and not here.
- Whether the live session places outputs only from the profile, or also by
  the Engine's left-to-right default, was not read.
- What a user sees today when the pull bar refuses two outputs is not
  determined, and is the behaviour section 7 replaces.
- The bound on outputs and bytes in section 5, and the reason codes for an
  unfunded output.
- Whether hover and drag (revision 20) and named openings and key leases
  (revision 21 drafts) need a per-output statement beyond "scoped to the
  allocation". An opening by name must say on which output it presents.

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
