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
synthetic device, no route lease and no delivery identity, submitted with a
completion to the application authority's routed input queue. That is the
record, the queue discipline and the completion the X injector uses. Nothing
is written to an application's event file directly, and nothing impersonates
a seat device. Target validation, the lock gate, the control epoch, the
reserved-chord refusal and contribution cleanup are the existing mechanisms at
that ingress; the 9P file adds none of its own.

**Injection is bound to its target.** The file names one window. A record is
applied only if that window is what Engine's presented state would deliver the
event to: the committed keyboard focus for a key, and the surface the hit test
resolves at that point for pointer input, or the surface an injected press
already holds. Otherwise it is refused and nothing is delivered anywhere. The
shared-seat X path cannot promise this, which is why it is desktop
administration; the 9P path can, and that is what lets a driver grant name
one namespace and mean it.

**One permission per namespace, held by the Session.** The Session owns a
single injection permission for each namespace: whether the namespace may be
driven, by which admitted callers, and under which generation. An X client
admitted into the namespace with XTEST and a 9P driver granted that namespace
are both callers under that one record. The global enable stays necessary and
is never sufficient. Revoking the permission, locking, or leaving the active
seat ends both kinds of caller at one commit boundary, and the injector limit
per seat counts both.

**The contract is named as passive records.** When this is implemented, the
grant, the acceptance and the refusal causes are named once in
`sophia_protocol::authority`, and the X injector uses them. No trait moves to
`sophia-protocol`. That discharges the injection clause
[t321](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t321) left
open. The keymap clause is separate and is not settled here: an injected key
carries the keycode `InputEventKind::Key` carries today.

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

*A separate 9P permission beside the X one.* Two records can disagree, and a
namespace an operator believes is closed to driving would be open through the
other protocol.

## Consequences

A driver cannot move focus, type into a window that is not focused, or click
through something that covers its target. Bringing the window forward is the
window manager's or an operator's act, under their own grants. A workflow that
needs both uses separate identities, as the one-core decision already says.

The application cannot tell an injected event from a physical one. The origin
stays in the authority and in the Session's journal and is never encoded into
the application's events.

The application authority must keep per-source contributions for injected
holds, as the principles require, before it accepts its first injected key.
The X authority keeps such a ledger in its private input authority. This
design did not establish whether the shared routed path the live XTEST
injector uses keeps one, so the 9P side must build the ledger and may not
assume the routed ingress supplies it.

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
