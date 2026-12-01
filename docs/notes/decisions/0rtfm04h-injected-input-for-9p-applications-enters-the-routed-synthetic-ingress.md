---
id: 0rtfm04h
date: 2026-11-30
kind: adr
status: proposed
tags: [adr, protocol, security, input, namespaces]
---
# Injected input for 9P applications enters the routed synthetic ingress

## Context

The [one-core decision](zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md)
says that the driver tier's mechanism for 9P applications is an input file on
an admitted window, and that injected events enter Engine's routing "at the
same seam as admitted XTEST injection". It left the seam unnamed and the
contract to t320. This record names the seam and amends that decision; it
does not supersede it. The contract's target text is in the
[application frontend document](../../sophia-9p-authority.md#injected-input-target).

The X side already has the seam. A live session's XTEST injector does not
write client events. It submits an `AuthorityRoutedInput` whose origin is
`Synthetic` to the same routed ingress the Session's own input phase uses,
with a synthetic device of its own and a completion that fires after the
frontend has applied the effect
(`crates/sophia-x-authority/src/x11_socket/routing/routed_xtest_injector.rs`).
The Session closes that ingress to synthetic input before a lock advances the
control epoch, and the frontend refuses a synthetic press that would complete
the reserved emergency chord. The
[synthetic input principles](htm85gg0-admission-ingress-and-provenance-for-synthetic-input.md)
are the authority for both.

Two things were not settled by either record. The X policy admits XTEST to
clients inside one nominated namespace, which is a property of the X listener
and has no meaning for a driver that is a 9P client in a namespace of its own.
And t321 left the injection contract under X names: two traits, an acceptance
record and five refusal causes.

## Decision

**The seam is the routed synthetic ingress.** An injected record from a driver
becomes an `AuthorityRoutedInput` with origin `Synthetic`, the session's
synthetic device, no route lease and no delivery identity, submitted to the
application authority's routed input queue under the control epoch current at
acceptance. That is the public record the X injector submits. Nothing is
written to an application's event file directly, and nothing impersonates a
seat device. The ingress supplies three things that exist today: the lock gate
on synthetic input, the control-epoch stamp, and the reserved-chord refusal.
It does not supply admission without blocking, an expiry for accepted
synthetic work, per-source holds or target validation. The expiry's
semantics are fixed in the target text: a deadline stamped at acceptance
competes with commit exactly once, and an expired record never takes effect. Those are new work,
listed in the target text, and belong to the owners named below.

**The owner that commits the effect decides.** The application authority's
delivery owner, the code that applies a routed record to an application's
event queue, makes the one authoritative decision for each accepted record.
At that moment it checks the driver's admission and grant generation, the
seat's control epoch against the stamp, the exact generational identity of the
target window, and whether presented state would deliver this event to that
window now. Acceptance at the file is an early refusal and nothing more: a
focus change, a new frame, a grab or a revocation between acceptance and
commit cancels the record.

**Injection is bound to its target, and so are its holds.** A record is applied
only if the named window is the committed keyboard focus for a key, or the
surface the hit test resolves at that point for pointer input, or the surface
an injected press already holds. A key or button a driver holds is a
contribution to that window's delivered state and to nothing else. It is not
part of the seat's modifier state, so it cannot alter a physical key delivered
to another window, complete a Session or window-manager shortcut, or open a
pointer grab over physical input. Inside the target window an injected hold
does combine with physical input: a physical key typed there while a driver
holds Shift arrives shifted. That is the proposed meaning of a driver grant
and is for niltempus to accept. The delivery owner keeps these holds in a
ledger of its own, by driver and grant generation, and retires them when the
grant, the focus, the epoch or the window ends. The public routed record
carries only `Synthetic` and the common device; the source identity stays in
the authority's private envelope, where the X authority keeps its completion.

**The policy switch is shared; the grants are not.** The Session owns one
injection switch for each namespace: whether that namespace may be driven at
all. An X client's XTEST admission and a 9P driver's grant both require it and
both end when it closes. They remain different grants with different scopes.
XTEST on a shared X display is desktop administration over that display, as
the principles say. A 9P grant reaches the windows of one namespace through
target-bound records. Neither implies, enables or widens the other, and a 9P
grant can never switch on XTEST. The global enable stays necessary and
authorizes nobody. The limit of 16 injectors per seat with one pending request
each, chosen in the [concrete X design](../plans/qoltxfr5-concrete-design-for-admitted-synthetic-input.md),
counts both kinds.

**The contract is named as passive records.** When this is implemented, the
grant, the acceptance and the refusal causes are named once in
`sophia_protocol::authority`, and the X injector uses them. No trait moves to
`sophia-protocol`. That discharges the injection clause
[t321](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t321) left
open; until then t321 stays open. The keymap clause is separate and is not
settled here: an injected key carries the keycode `InputEventKind::Key`
carries today.

## Alternatives

*Write to the application's event file.* It is the shortest path and it is the
one the principles forbid: it steps around committed focus, grabs, the control
epoch, recovery and the lock.

*A virtual seat per driver.* It confines effects by construction, but it gives
the driver a focus and a pointer of its own that no user sees, and it needs a
second arbitration path beside the one the
[target-resolved input contract](../../target-resolved-input.md) already
proves. Target-bound injection on the shared seat confines effects with the
existing path.

*Let injected keys follow focus, as XTEST does.* Then a grant on one namespace
reaches whichever namespace holds focus. That is the shared-seat
administrator mode, which stays an X-only, default-off capability.

*A separate 9P switch beside the X one.* Two switches can disagree, and a
namespace an operator believes is closed to driving would be open through the
other protocol.

*One grant covering both protocols.* Then granting a driver one namespace's
windows would also hand it XTEST, which follows focus across the display.
The switch is shared so that closing it closes everything; the grants are
separate so that opening one opens only itself.

## Consequences

A driver cannot move focus, type into a window that is not focused, or click
through something that covers its target. Bringing the window forward is the
window manager's or an operator's act, under their own grants. A workflow that
needs both uses separate identities, as the one-core decision already says.

The application cannot tell an injected event from a physical one. The origin
stays in the authority and in the Session's journal and is never encoded into
the application's events.

The application authority's delivery owner must hold the per-source ledger
and perform commit-time validation before it accepts its first injected
record. The X authority keeps a contribution ledger in its private input
authority; this design did not establish that the shared routed path the live
XTEST injector uses has one, and does not rely on it.

The live X injector submits with a queue send that can block. The 9P file
may not: its admission is a reservation that either succeeds at once or
refuses with nothing enqueued.

The design adds no file to `sophia-9p-authority`, no listener and no grant
issuance. The application API, its content format and its routed-input
encoding stay undecided; the target text constrains only how the injected
record relates to that encoding.

## Acceptance and connections

Proposed 2026-11-30 under t320. Not accepted. Acceptance needs niltempus's
review of this record and of the target text and test list in the
[application frontend document](../../sophia-9p-authority.md#injected-input-target).
Acceptance would authorize no implementation.

- [One-core decision](zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md)
  is amended by this record on the seam only.
- [Synthetic input principles](htm85gg0-admission-ingress-and-provenance-for-synthetic-input.md)
  and the [concrete X design](../plans/qoltxfr5-concrete-design-for-admitted-synthetic-input.md)
  hold the admission, provenance and cleanup rules this record applies.
- [Convergence plan](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t320)
  holds t320's scope and exit.
