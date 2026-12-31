---
id: 207bij6b
date: 2026-12-31
kind: adr
status: proposed
tags: [adr, shell, input, text]
---
# Let a popout hold the keys while the user types in it

## Context

This is the decision for [t536](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t536).
Source references are to `d7aec6cc7`.

**Only the launcher can be typed into.** A launcher that has presented its
picture receives a focus lease. While it holds one, Engine takes keys before
they reach the focused window and Session sends the launcher `NativeInput`
records: committed text of up to 256 bytes, or one of sixteen named kinds
such as Left, Backspace, Next and Accept. No record carries a keycode, a
keysym or a modifier. Window focus does not move, and the WM is not told. No
other shell role has this path, so a search field in a bar's popout cannot be
used.

**The launcher's rules do not all carry over.** Four of them fit a launcher
and not a popout:

- A launcher gets its lease as soon as it is presented. The user asked for
  it with a key. A component can ask for a popout at any time, so a lease on
  presentation would let a timer take the keyboard.
- While the launcher holds a lease, an ordinary WM or session shortcut that
  needs a non-modifier key does not fire. The plan for t536 says that global
  shortcuts stay with the WM.
- A held key is delivered once. Holding Backspace deletes one character.
- A lock leaves the launcher's lease and its queued text in place. The plan
  requires a lease to end when a lock covers the surface.

**The text trial is not available.** The [native text files](../../native-text-files.md)
offer preedit, edits and optional key events, but bind to an application
surface that has Engine focus. A shell allocation has neither, shell roles
carry no grant for them, and no input method is installed.

**Passwords.** No contract marks input as secret. The lock provider is the
contrast: it never receives a character, only entry events, and Session keeps
the secret itself.

## Decision

### 1. A popout may hold a key lease, by grant

The profile may grant a component key input, off by default and revocable
without ending its surfaces. In this stage the grant applies to the bar's
popout. The bar itself, a dock, an edge provider and an overlay cannot hold a
lease. A surface that is always shown must not be able to keep the keyboard.

At most one lease exists on the desktop. The launcher's counts as that one
and takes precedence, as in the
[transient rule](p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md).

### 2. Only the user starts a lease

A component cannot take the keys. A lease begins in one of two ways:

- the user activates a target in the presented popout that the component
  marked as taking keys;
- the popout was opened by a [named opening](ei8cndcv-let-a-key-or-a-granted-caller-ask-a-component-for-a-named-opening.md)
  that a key requested, and it presents such a target. The lease then starts
  at presentation. A request from a caller on the control path does not
  count.

A popout opened by a click on the bar, or by the component on its own, gets
no lease until the user clicks inside it.

### 3. What the component receives

The records are the launcher's: committed text and the named kinds for
movement, deletion, next and previous, and Accept. There are no keycodes, no
keysyms and no modifiers. The component is told that the lease began and that
it ended, with a reason.

Two rules differ from the launcher's:

- **Repeat.** A held key repeats for text, movement and deletion, at the
  rate and delay of the keyboard settings. Accept does not repeat. Repeats
  that have not been sent are dropped when the lease ends.
- **Shortcuts.** A key that a profile binding claims is resolved as a
  shortcut first, as it is with no lease. The lease receives only what no
  binding claims. A key with Control, Alt or Logo that no binding claims
  produces nothing, as for the launcher.

Escape closes the popout. Engine takes the key, as the transient rule says,
and the component receives a dismissal and no key.

### 4. Where keys do not go

While the lease is held, the focused application receives no key that the
lease receives. Window focus does not change, the WM is not told, and nothing
is restored afterwards. Modifier keys are not captured, as for the launcher.
The WM contract does not change.

### 5. How a lease ends

| Cause | What follows |
| --- | --- |
| The popout is withdrawn, dismissed, replaced by another allocation, or its owner ends | The lease ends with it. |
| A press outside the popout | The popout closes under the transient rule and the lease ends. |
| The launcher or another Session opening | The popout is withdrawn and the lease ends. |
| The session locks | The lease ends before the cover. Queued text is discarded and nothing is kept for the unlock. |
| The grant is revoked | The lease ends. The popout stays. |
| The component misses the acknowledgement deadline for an input record | The lease ends. The popout stays, and keys go to the application again. |
| The user activates a target that does not take keys | The lease stays. Only the causes above end it. |

A repaint keeps the lease, as it does for the launcher: each presented
picture gets a new lease value, and input continues.

### 6. Secrets

This decision adds no secret-entry mode. A component with the grant receives
what the user types into it, as an application does, and only while it holds
a lease. Session does not log the text, and it clears text it still holds
when a record is acknowledged and when the lease ends. A password prompt that
must not disclose its characters to the shell needs a design of its own, on
the lock provider's model.

### 7. Limits of this decision

- **No input method.** There is none installed. Composed text waits for the
  text contract to admit shell surfaces.
- **No raw keys.** A toolkit's own shortcuts inside a field, such as select
  all or copy, do not work. More named kinds can be added. Key events with
  modifiers would need a grant of their own.
- **One field at a time.** The component moves its own caret between fields
  with Next and Previous. Session knows of one lease, not of fields.
- **A new revision.** The target flag and the lease records for a bar need a
  negotiated shell revision or extension, assigned by the
  [allocation ledger](../../../protocol/sophia-shell-allocations.md).

## Alternatives

- **Give the lease on presentation, as for the launcher.** Rejected. A
  component could open a popout from a timer and take what the user is
  typing into an application.
- **Let the component ask for the lease.** Rejected for the same reason. A
  request is a claim, and a click is an act of the user.
- **Deliver key events with modifiers.** Rejected for now. It serves
  toolkits best, and it makes a granted popout a keyboard reader for as long
  as it stays open.
- **Admit shell surfaces to the text contract.** Deferred. It is the right
  home for composed text. It binds to application focus today and has no
  installed method to test against.
- **Suspend shortcuts during a lease, as the launcher does.** Rejected. The
  plan keeps shortcuts with the WM, and a popout is not a modal surface.
- **Move window focus to the popout.** Rejected. The WM would have to know a
  surface it does not manage, and focus would need restoring.
- **Let the bar itself hold a lease.** Rejected. It is always presented.

## Choices for niltempus

**A. Who starts a lease.** Recommended: the user only, by a click in the
popout or by a key-requested opening.

**B. What is delivered.** Recommended: the launcher's text and named kinds,
with no raw keys.

**C. Shortcuts during a lease.** Recommended: they keep firing. The cost is
that a bound key cannot be typed into a popout.

**D. Passwords.** Recommended: no special mode now. The grant discloses what
is typed into the popout to its component.

**E. The launcher.** This record leaves the launcher as it is. Its swallowed
repeat and its lease under a lock are separate questions.

## Consequences

Tests required before this is complete:

- a lease taken by a click and returned, after which the application
  receives keys again and its focus never changed;
- a popout presented without a click receives no key;
- a key-requested opening receives keys at presentation, and the same
  opening requested by a caller does not;
- revocation while a key is held, and no repeat after it;
- a lock while typing, with nothing delivered after unlock;
- a bound shortcut pressed during a lease fires and is not delivered;
- Escape closes the popout and delivers no key;
- a missed acknowledgement ends the lease and leaves the popout;
- refusal for a surface that is not presented, for the bar, for an overlay
  and for a component without the grant;
- a client in each SDK edits a line of text in a popout.

Not determined: whether Help or the switcher closes an independent launcher
today, and whether any test shows that ordinary chords are declined during
the launcher's capture. Both findings above are from reading code.

## Connections

[Transient rule](p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md),
[pointer input](s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md),
[launcher admission](f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md),
[shell files](../../sophia-shell-files.md) and
[native text files](../../native-text-files.md).
