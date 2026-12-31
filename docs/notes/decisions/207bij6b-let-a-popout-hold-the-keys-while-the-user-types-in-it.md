---
id: 207bij6b
date: 2026-12-31
kind: adr
status: accepted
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

A component cannot take the keys. A lease begins in one of two ways.

**A click.** The user activates a target in the presented popout that the
component marked as taking keys.

**A key-requested opening.** The user's key requested a
[named opening](ei8cndcv-let-a-key-or-a-granted-caller-ask-a-component-for-a-named-opening.md),
and the popout that answers it presents a key-taking target. The component
receives the same record whether a key or a caller asked, so Session keeps
the link itself. When it sends a request that a key caused, it records one
association for that request, privately. The component's popout request
names the event id of the opening request that it answers. Session checks
that id against the one association it holds, and accepts it once, from the
same component and connection, after the acknowledgement and before a short
deadline. Order in time proves nothing: a popout request that names no id, a
stale id, an id already used or the id of a caller's request never starts a
lease. Any other popout request from the component in the meantime drops the
association, so a matching one that comes after it starts none either. The lease starts when that allocation is first presented.
Keys typed before then go to the application. The association is dropped unused when
the acknowledgement or the presentation is late, when another request
supersedes it, when the popout closes, at a lock and when the component is
lost. A popout that was already open, one that names no request, and one
the component opens later on its own collect nothing. A request from a caller on the control path
creates no association.

A popout opened by a click on the bar, by a caller, or by the component on
its own gets no lease until the user clicks a key-taking target inside it.

### 3. What the component receives

**Records of its own.** The lease does not reuse the launcher's records,
which carry launcher opening and catalog identities and close the launcher
when a deadline passes. It has a begin record, an input record, an
acknowledgement and an end record with a reason. A lease has one identity
from begin to end, and a repaint does not change it.

**The launcher's meanings.** Input is committed text of up to 256 bytes or a
named kind. The kinds are the launcher's for movement, deletion, paging and
Accept, with two more for moving between fields. There are no keycodes, no
keysyms and no modifiers.

| Keys | Delivered as |
| --- | --- |
| Text keys, with Shift or with AltGr | Committed text |
| Left, Right, Home, End, Backspace, Delete | Their kinds |
| Up, Down, Page Up, Page Down | Previous, Next, PagePrevious, PageNext |
| Tab, Shift+Tab | FieldNext, FieldPrevious (new) |
| Return | Accept |
| Control+Backspace, Control+U, Control+K | DeleteWord, DeleteToStart, DeleteToEnd |
| Any other key with Control, Alt or Logo that no binding claims | Nothing |

AltGr selects a level of the layout and produces text. Alt does not.

**Shortcuts come first.** A key goes through the protected chords and the
profile's bindings as it does with no lease. Only a key that this path has
finished with and not claimed goes to the lease. The launcher's own order
does not change.

- A key that the shortcut path claims never reaches the lease, also when no
  shortcut follows: a sequence that is abandoned or interrupted, or a hold
  released with no action. It reaches no one today without a lease either.
  The path does not replay keys, and no text or release from such a key
  arrives later.
- A key that was already held when the lease began belongs to whoever
  received its press. Its repeats and its release do not reach the lease.
- A key pressed during the lease and still held when the lease ends is
  finished by Engine. The application receives neither its repeats nor its
  release.
- The application's own held key stops repeating when the lease begins, and
  its release still reaches the application.
- Escape. The protected chords come first. A sequence that is already
  pending takes Escape to abort, and the popout stays. A hold that is still
  being decided is interrupted without firing. Otherwise a fresh press of
  bare Escape closes the popout, ahead of any ordinary binding, hold or
  sequence that begins with Escape, so that a popout can always be closed
  from the keyboard. Engine takes that press, its repeats and its release.
  Neither the component nor an application receives a key, and the
  component receives a dismissal. A repeat, and an Escape that was already
  held when the lease began, are not a fresh press. Without a lease Escape
  is routed as today.

  Clarified on 2026-12-31, while the contract was drafted: an undecided hold
  does not keep the popout open. A fresh bare Escape aborts the hold without
  firing its binding and closes the popout. Only a pending sequence takes
  the Escape and leaves the popout up.

**Repeat.** A held key repeats for text, movement and deletion, at the rate
and delay of the keyboard settings. Accept and the field kinds do not repeat.
At most one repeat is unacknowledged. The next is made only after its
acknowledgement, and repeats that fell due in between are skipped and never
made up. A slow client therefore sees a slower repeat, and a stopped one
sees none.

**Accounting.** Input records are counted apart from the action ledger. At
most 32 are unacknowledged. Session keeps one further place for the end
record. An acknowledgement names one record and settles every earlier one. A
late or repeated one does nothing. The deadline for a record runs from its
issue, and a repaint does not renew it. A fault in this accounting ends the
lease. It never stops the component, and it takes no place from clicks or
dismissals.

**The lease belongs to the allocation, not to a picture.** Queued input
survives a repaint. Between two pictures the lease still holds, and no key
goes to the application.

Keypad keys without NumLock count as the navigation keys they show. The
Control deletions follow the layout's letters, not key positions. Accept says
only that Return was pressed. It carries no row and no revision, and its
place among the text is its place in the order of records.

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
| The session locks | The lease ends before the cover. Queued text is discarded and nothing is kept for the unlock. A key held across the lock does not repeat and does not arrive afterwards. |
| The switcher, the reference sheet or a WM capture that takes keys opens | The lease ends. The popout stays. |
| The focused window changes, for any cause | The lease ends. The popout stays. Pointer motion that changes no focus does nothing. |
| A presented picture has no key-taking target | The lease ends. The popout stays. |
| The grant is revoked | The lease ends. The popout stays. |
| The component misses the deadline for an input record, or a real key arrives with 32 unacknowledged | The lease ends and Session withdraws the popout. |

Activating a target that does not take keys leaves the lease in place.

**A dismissal ends the lease at once.** On Escape or an outside press the
lease ends when Session decides the dismissal, not when the owner withdraws
the popout, which may take until the acknowledgement deadline. Repeats stop
and nothing more is delivered to the closing popout. The next fresh key is
routed as usual, to the application, even while the popout is still drawn.
A second fresh Escape in that time is an ordinary key: a binding may
take it, and otherwise the focused application receives it. It does not
extend the withdrawal. The repeats and the release of the Escape that closed
the popout stay consumed. This differs from the case below, where the component fell
behind and typing is held back.

**No key falls through.** When a lease ends, Engine finishes each key that
was pressed during it, tracked by seat, device and physical key: the
application receives neither its repeats nor its release. Releases owed to
an earlier owner of a key are still delivered. Fresh keys, shortcuts and new
captures work at once, with the modifiers that are down.

When the lease ends because the component fell behind, by a missed deadline
or a full count, more happens. Session withdraws the popout and consumes the
key that overflowed. Ordinary typing reaches no application until the
withdrawal is complete and every held key other than a modifier is released.
Nothing is replayed. Shortcuts, the switcher, the reference sheet, the lock
and a WM capture are never held back.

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
  on FieldNext and FieldPrevious. Session knows of one lease, not of fields.
- **No selection, copy or paste.** Shift with a movement key arrives as the
  movement alone. Paste is the lack a user will notice first in a search
  field.
- **A new revision.** The target flag and the lease records need a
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
popout or by a key-requested opening that Session itself ties to the popout.

**B. What is delivered.** Recommended: text and named kinds as in the table,
with no raw keys.

**C. Shortcuts during a lease.** Recommended: they keep firing. The cost is
that a bound key cannot be typed into a popout.

**D. Passwords.** Recommended: no special mode now. The grant discloses what
is typed into the popout to its component.

**E. Focus that follows the pointer.** Recommended: the lease ends whenever
the focused window changes, whatever caused it. Under a WM whose focus
follows the pointer, moving the pointer from the popout onto another window
then ends typing, and the next keys go to that window. This applies also to a
popout that a key opened. The other course keeps the lease when pointer
motion caused the change. It is kinder to that case. The WM contract names a pointer cause
for a focus request, and that does not prove the cause of each focus change
that is committed, so Session would need an exact link between the two. Both
reviewers recommend ending the lease.

**F. The launcher.** This record leaves the launcher as it is. Its swallowed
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
- a missed acknowledgement, and a real key at 32 unacknowledged, end the
  lease and withdraw the popout, and no other key reaches an application
  until every non-modifier key is released;
- a key held before the lease, and one held across its end;
- a key that begins a sequence, completed and abandoned, neither of which
  reaches the lease;
- a hold being decided when Escape is pressed, and a bound Escape with no
  chord credit free;
- a lease ended by the switcher's chord with its modifier held through the
  opening;
- a second Escape after an aborted sequence, which closes the popout, and an
  Escape held from before the lease, which does not;
- a key typed between a dismissal and the owner's withdrawal goes to the
  application; a second fresh Escape then goes to a binding or to the
  application and does not extend the withdrawal, while the repeats and the
  release of the closing Escape reach no one;
- the same moment after a timeout or an overflow, where typing is held back;
- a forced withdrawal while the renderer is busy;
- overlapping key presses at the end of a lease lose no shortcut;
- focus that follows the pointer, moved across a window during a lease, and
  pointer motion that changes no focus;
- bare Escape with a profile binding on Escape;
- a held key at the pending limit skips repeats and sends none later;
- a key-requested opening whose popout is late, one already open, and a
  later popout opened by the component alone, none of which gets a lease;
- a late and a repeated acknowledgement;
- AltGr text, Tab and Shift+Tab, and the three Control deletions;
- a repaint without a key-taking target ends the lease;
- a repaint while input is queued keeps the lease, loses no input and lets
  no key reach the application;
- the switcher, the reference sheet and a WM capture opened during a lease,
  and a shortcut that moves window focus;
- a popout request that names no opening request, a used one, an expired
  one and a caller's;
- an acknowledgement, then an unrelated popout request, then a late matching
  one, which gets no lease;
- a client that stops acknowledging while a key is held, after which the
  bar still runs;
- an application's key held when the lease begins, and a key held across a
  lock;
- Escape during a pending chord;
- refusal for a surface that is not presented, for the bar, for an overlay
  and for a component without the grant;
- a client in each SDK edits a line of text in a popout.

Not determined: whether Help or the switcher closes an independent launcher
today, and whether any test shows that ordinary chords are declined during
the launcher's capture. Both findings above are from reading code. A reading
of the launcher's code also suggests that a picture presented while input is
queued leaves it without focus for a moment, so that keys could reach the
application. That needs a test before it is called a defect. Whether
injected input can start a lease or type into one has not been traced.

## Acceptance and connections

niltempus accepted this on 2026-12-31 with choices A to F as recommended,
after two reviewers had read it against the source. The integration lead
relayed the acceptance. Choice E is accepted in its recommended form: the
lease ends whenever the focused window changes. Nothing was run for this
record. t536 stays open: the grant, its contract and the tests above follow.

[Transient rule](p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md),
[pointer input](s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md),
[launcher admission](f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md),
[shell files](../../sophia-shell-files.md) and
[native text files](../../native-text-files.md).
