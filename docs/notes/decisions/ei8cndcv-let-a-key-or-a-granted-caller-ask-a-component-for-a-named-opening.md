---
id: ei8cndcv
date: 2026-12-31
kind: adr
status: accepted
tags: [adr, shell, input, control]
---
# Let a key or a granted caller ask a component for a named opening

## Context

This is the decision for [t540](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t540).
Source references are to `6b443d2c8`.

**A key can reach three fixed things.** A binding in the profile names
`policy:NAME`, `application:NAME` or one of ten fixed `session:` names.
Session resolves it. The launcher, the lock and the switcher are among the
fixed names. No target names a component, so no key can open a bar's
calendar.

**A bar opens its own popout.** It receives an `Action` for a click, then asks
for an allocation of role 2. The protocol does not require the click. Session
has no event that asks a bar, a dock or an edge provider to open something.
The nearest one, `NativeOpening`, exists only for the launcher and carries no
name.

**The control path cannot do it either.** A caller with the `host-admin` grant
reads a catalog of commands owned by `policy` or `session` and invokes one.
[Scripting](../../scripting.md) lists shell invocation as a future extension,
and says that script access must not turn a shell into a placement authority.

**The transient rule already has a place for this.** The accepted
[rule](p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md)
says that named openings are started by Session and follow the launcher's
row: another component's popout closes for them.

## Decision

### 1. A component advertises openings

A component may publish one list of openings on its shell connection. Each
entry has a name and a number that the component chooses. A name is 1 to 32
bytes from the alphabet of component ids: ASCII letters, digits, `-` and `_`.
A list has at most 8 entries, with distinct names and distinct nonzero
numbers. The component may replace the list while it runs. A list outside
these bounds is malformed.

Advertising needs no grant. A name gives the component nothing. Only a
binding or a caller can use it, and both are the user's.

### 2. A request is one record with no arguments

Session asks by sending the component an `Action` of a new kind, Opening. It
carries the entry's number in `action_id` and no target. It takes a place in
the action ledger, is acknowledged with `ActionAck` and has the usual
deadline, as an activation does.

The component then does what it would do for a click: it asks for a popout,
or closes the one that is open. Whether a second request toggles is the
component's choice. Session opens nothing itself, chooses no placement and
passes no text, number or coordinate.

At most one request is pending for a component. While one is pending, or
while the ledger is full, a further request is refused as overloaded. Nothing
queues.

### 3. What a request does to other transients

Session sends a request only after it has made room, as for the launcher.

| State | Result |
| --- | --- |
| Nothing open, or this component's own popout open | The request is sent. |
| Another component's popout open | That popout is withdrawn at once, then the request is sent. |
| Launcher open | Refused as unavailable. The launcher stays. |
| Locked | Refused as unavailable. Nothing is kept for the unlock. |
| Component not running, name not in its current list | Refused as unavailable. |

After the acknowledgement the component's popout request is judged by the
ordinary rule. Session reserves nothing for it. If the launcher opens in
between, the popout is refused as any other would be.

A component that ignores the request, or answers and opens nothing, has still
caused another component's popout to close. That cost is accepted: the user
pressed the key, and the profile chose the binding.

### 4. A key binding

The profile gains one binding target, `component:ID/NAME`, where ID is a
`shell-component` id in the same profile. An unknown ID is a profile error.
The name is checked for form only, because the list exists only while the
component runs. A binding whose name is not advertised when the key is
pressed does nothing, and Session logs it.

Session resolves the key. The WM does not see it and cannot delay it, as for
the lock key. The component learns that an opening was requested. It does not
learn which key, or whether a key or a caller asked.

Clarified on 2026-12-31: one case tells it apart. A component that holds
the key grant of [207bij6b](207bij6b-let-a-popout-hold-the-keys-while-the-user-types-in-it.md)
receives a key lease when a key asked and none when a caller did, so it
learns that much. It still does not learn which key.

### 5. A caller on the control path

The command catalog gains a third owner, `component`. Each advertised opening
of a running component appears as one command named `ID/NAME`. A caller
invokes it as any other command, with the existing outcomes: `completed` when
the component acknowledged, and `unavailable`, `overloaded`, `timed-out`,
`indeterminate`, `stale` or `denied` otherwise.

Clarified on 2026-12-31, while the contract was drafted: `timed-out` keeps
its existing meaning, a deadline that passed before the request was
dispatched. A request that was sent and not answered is `indeterminate`,
because the component may have acted, and a caller must not repeat it. An
acknowledgement that declines the request is `unavailable`. The
[admin draft](../../sophia-admin-files-v2.md) has the full order.

`completed` means that the component was asked and answered. It does not mean
that anything is shown.

The grant is the existing `host-admin` control grant. A caller without it is
denied, as today. This record adds no narrower grant. One that allows only
component openings can follow under the operator files if a use appears.

### 6. Limits of this decision

- **Keys inside the popout.** A popout opened by a key still has no keyboard
  focus. Moving within it by keys waits for
  [t536](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t536).
  Until then it closes by an outside press or by the same key, if the
  component toggles.
- **Which output.** The component decides where its popout goes. A bar on
  one output opens it there.
- **Other roles.** Only a bar may ask for a popout today. A dock or an edge
  provider may advertise openings and will be asked, and can act on them once
  [t537](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t537)
  stage 2 gives it a popout.
- **A new revision.** The list and the new action kind need a negotiated
  shell revision or extension. The
  [allocation ledger](../../../protocol/sophia-shell-allocations.md) assigns
  it. Both SDKs change together.

## Alternatives

- **Name openings in the profile instead of advertising them.** Rejected. The
  profile would repeat what each client knows, and a caller could not find out
  what a running component offers.
- **Have Session open the popout.** Rejected. Session would choose an anchor
  and a size for a surface it does not draw.
- **Pass an argument.** Rejected. The exit forbids it, and an argument turns a
  request into a command language for each component.
- **A new event instead of an Action kind.** Rejected. The ledger, the
  acknowledgement and the deadline would be built twice.
- **Leave another component's popout open and refuse the request.** Rejected.
  It contradicts the accepted transient rule, and a key that does nothing
  because some other popout is open looks broken.
- **Hold a place for the popout after the acknowledgement.** Rejected. It
  would keep the launcher out for a component that may never ask.
- **Require a grant to advertise.** Rejected. It would add a profile line for
  every component and guard nothing.

## Choices for niltempus

**A. Whether a request closes another component's popout.** Recommended: yes,
as the transient rule already says. The other course refuses the request.

**B. Whether a caller needs a new, narrower grant.** Recommended: no, use
`host-admin`. A narrower grant can follow.

**C. Whether a binding to a name that is not advertised is a profile error.**
Recommended: no. It cannot be known at login, so it does nothing and is
logged.

**D. The bounds.** Recommended: 8 openings for a component and names of 32
bytes. These are defaults and may change without a new record.

## Consequences

Tests required before this is complete:

- an unknown name, from a key and from a caller;
- a component that is not running, and one that stopped after advertising;
- a caller without the grant;
- a request while the launcher is open, and while locked;
- a request that closes another component's popout, and a component that
  then opens nothing;
- a second request while one is pending, and one with the ledger full;
- a list with 9 entries, a repeated name, a repeated number and a name of 33
  bytes;
- a list replaced while a request for a removed name is pending;
- a request to the component whose own popout is open.

Not determined: whether commands on the control path are held during a lock
today, and what the catalog's limit of 259 commands leaves for components.
Both are read before the contract is written.

## Acceptance and connections

niltempus accepted this on 2026-12-31 with choices A to D as recommended.
The integration lead relayed the acceptance. The record rests on a reading
of the source and on no run. t540 stays open: the contract, its revision and
the tests above follow.

[Transient rule](p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md),
[pointer input](s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md),
[admin files](../../sophia-admin-files.md),
[shell files](../../sophia-shell-files.md) and
[scripting](../../scripting.md).
