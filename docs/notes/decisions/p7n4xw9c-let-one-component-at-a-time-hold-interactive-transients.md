---
id: p7n4xw9c
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, shell, input]
---
# Let one component at a time hold interactive transients

## Context

[t538](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t538)
asks which transient surfaces may be open together and what closes each. Today
the answer follows from the pointer lookup. Reading it at `7021d8126` shows
four gaps:

- **A component stacked above the popout's owner.** The
  [lookup](../../../crates/sophia-engine/src/input/content_capture.rs) runs
  from the top and stops at the first match. A press on the dock, for example,
  goes to the dock and the bar's popout stays open. A press on an application
  or on the bar itself closes the popout.
- **The launcher.** While it holds focus,
  [pointer routing](../../../crates/sophia-session/src/live_session/input/routing/pointer.rs)
  considers only the launcher's surface. An open popout stays on screen and no
  press can dismiss it.
- **Another output.** The lookup uses the output under the pointer, so a press
  on a different output leaves the popout open.
- **Two popout owners.** An open popout claims the whole output. With two
  owners, the upper one would take presses meant for the lower one's popout.
  Only a bar can own a popout today, so this cannot happen yet.

## Decision

An **interactive transient** is a popout or the launcher. At most one component
holds interactive transients at a time, across all outputs. Engine keeps this
state and decides from it. Components are not told about each other.

An [overlay](k3v8qd2m-admit-an-input-transparent-overlay-and-raise-two-component-content-limits.md)
takes no input and is not an interactive transient. It neither closes one nor
is closed by one.

### Opening

| Request | Nothing open | Another component's popout open | Launcher open |
| --- | --- | --- | --- |
| Popout | Granted | Refused | Refused |
| Launcher | Opens | Popout closes, launcher opens | Unchanged |

The launcher takes precedence because Session opens it at the user's request.
A component can ask for a popout at any time, such as from a timer, so its
request cannot close what the user is using. Named openings under t540 are
also started by Session and follow the launcher's row.

A refusal says only that the allocation is unavailable. It does not say why or
name another component. Existing limits on popouts within one component stay.

### Pointer state when one opens

Opening a popout ends hover on everything outside it. It cancels a press or
drag held in another component. A press held on an unchanged target of the
popout's own component continues, as it does today. Opening the launcher ends
hover and cancels a press or drag in every other component. The
pointer records for this belong to
[t535](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535).

### Closing a popout

| Event | Result |
| --- | --- |
| Press outside it, on any output, application or component, including its own bar | It closes. The press is consumed and reaches nothing else. |
| Launcher or another Session opening | It is withdrawn at once, without waiting for its owner. |
| Lock | It is withdrawn at once, as today. |
| Its parent, output, grant or component ends | It ends with it, as today. |
| Escape while it holds keyboard focus | Engine takes the key and closes it. This applies once [t536](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t536) allows such focus. |
| Escape while an application holds focus | The key goes to the application and the popout stays. |

If a component has several popouts, an outside press or Escape closes the
topmost one, as an outside press does today. The other events close all of
them. A closed popout never returns by itself, including after an unlock or
after the launcher closes.

Engine must check for an outside press before it looks for the component under
the pointer. A press on another component then closes the popout but does not
activate that component. The user presses again. This matches what a press on
an application does today.

### An owner that does not answer

For an outside press or Escape, the owner has `action_ack_timeout_ms`, now one
second, to withdraw the popout. Then Engine withdraws it. A repeated press does
not extend the deadline. During that second presses outside the popout are
still consumed. A launcher opening or a lock does not wait.

A late answer has no effect and is not a fault. The withdrawal must not mark
the component as failed when the renderer is only busy. The present code has a
path that can do so, in `content.rs`, when a withdrawal is deferred past its
deadline. This work must close it.

The launcher keeps its own closing rules.

## Alternatives

- **Allow one popout for each component.** Rejected. Two would claim the same
  output, and one press would have to close both or choose.
- **Allow one transient for each output.** Rejected. A press on another output
  would leave the popout open, which is the stray popout this task removes.
- **Let the newest popout replace the old one.** Rejected. A component could
  close another's popout from a timer and learn when one was open.
- **Pass the dismissing press on.** Rejected. It would save a second press on
  another component, but the same press could also act on an application under
  the popout. The content contract consumes it.
- **Have components tell each other.** Rejected. It discloses one component to
  another and fails when one stops answering.
- **Close the popout on every Escape.** Rejected. An application with focus
  would lose a key it was meant to receive.

## Consequences

One press outside a popout has the same effect wherever it lands. Moving from
one component's popout to another's takes two presses. A refused component can
infer that some transient is open, but not whose.

The first three gaps can be fixed without a wire change and before any part of
t537. Stage 2 of t537 needs this rule before a second role may own a popout.

This record does not cover application menus, the window switcher or workspace
changes. Their present behavior stays.

Tests required before this is complete:

- a press on a component above the bar, on the bar itself, on an application
  and on another output, each closing the popout and reaching nothing else;
- the launcher opened over a popout, and the popout absent after it closes;
- a popout requested while the launcher or another component's popout is open;
- two components able to own popouts, with presses on each;
- a press held in another component and one held on the bar when the bar's
  popout opens;
- an owner that has stopped answering, for a press, a launcher opening and a
  lock;
- a withdrawal deferred by a busy renderer, with the component still running;
- Escape in both focus cases, once t536 allows it.

## Acceptance and connections

niltempus accepted this on 2026-12-30 with the choices as recommended. The basis is one model for the four component records of that day: what a component may learn or cover follows Sophia's accepted contracts, what the user sees follows the conventions that panel shells already follow, and sizes, counts and timeouts are defaults that may change without a successor record. The gaps come from reading the source and have not been reproduced
in a test. The first change should be failing tests for the first three.

Current contract: [input and dismissal](../../content-shell.md#input-and-dismissal).
