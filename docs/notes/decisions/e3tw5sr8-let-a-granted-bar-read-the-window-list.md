---
id: e3tw5sr8
date: 2026-12-31
kind: adr
status: accepted
tags: [adr, shell, metadata, privacy]
---
# Let a granted bar read the window list

## Context

A retained bar needs an authorized source of windows for a taskbar. A bar
that shows only the focused label needs much less information. Source and
contract references are to `d7aec6cc7`.

The [descriptor profile](../../sophia-shell-descriptors.md) has two related
features. Neither covers every window.

- `Tabs` contains only the WM's tab groups. An output with a fullscreen
  window has no groups. A member cannot remain minimized. The shell
  returns a candidate that Engine draws. Session holds a single snapshot,
  candidate and activation for that connection.
- The switcher requests a candidate for the policy-managed surfaces in
  the layout. Only placed windows appear there. A minimized window and a
  window the WM placed on no output are both absent.

The two descriptor features use a 196-byte entry. Session assigns the
descriptor role to a sole component before negotiation. It cannot run
beside content components. On a content bar the descriptor bit is inert.

Session also has a policy scene. The snapshot it gives the WM comes from
planning and authority facts. It includes managed surfaces even when the
WM has placed them on no output. The bar can receive a projection of that
scene without learning the surface identities.

**The broker sets a ceiling.** The
[metadata broker](../../sophia-broker-files.md) holds a rule for each window:
`None`, `ClassOnly` or `Full`. Session applies the broker's rules and
descriptors, and raw application metadata has no route to the WM or a shell.

**A bar has one narrower feed, on older revisions.** The
[focused-window label](../../sophia-shell-files.md) gives a bar the
application class of the focused window on each output, never the title,
under `focused-label "class"` on that component. It exists at revision 10
and is reserved at revision 14. t043 is the deferred task to offer it with a
choice of class, title or nothing.

Revision 19 and the drafts of revisions 20 and 21 describe
[indicators](../../sophia-indicator-descriptor.md) for workspaces.
They deliberately exclude window identities. A taskbar needs a separate
grant for those facts.

## Decision

### 1. A grant on the component

A retained bar's profile can select `none`, `class` or `title`. The default
is `none`. The grant is per component and can be revoked without ending
the bar's surfaces. This decision covers only the retained bar.

### 2. A new read-only object from the policy scene

Session publishes a `Windows` object to a granted bar. Its rows are the
surfaces of the policy scene whose kind is Toplevel or Dialog, each joined
with the broker's entry for it. A row reuses the descriptor entry's fields
and adds the output, a focused flag and a minimized flag. The output is 0
for a window that has no current output, and a bar must accept that. The
slots, the recipient epoch and the labels are this bar's own. The object is
read-only. The bar submits no candidate for it and holds no credit for it.

Keep a window in the list even when the broker has no current entry.
Give it a local slot and generation, no label, unknown trust, no reported
attention and no action. It cannot be raised. Other rows remain usable.
Use the same absence of action if there is no current activation grant.
All fields of an absent action are zero together. A present action must
match the row, its generation, the broker issuer and this recipient. The
existing descriptor decoder requires a nonzero token, so the new object
needs its own validation.

It is an optional extension of a later shell revision. The
[allocation ledger](../../../protocol/sophia-shell-allocations.md) assigns
the bit, the object kind and the request below. Limits states the grant and
the bounds, which are this object's own and not those of tab groups.

### 3. The narrower of two limits decides each label

| Component's grant | Broker's rule for the window | Label |
| --- | --- | --- |
| `none` | any | No object at all |
| `class` | `None` | Absent |
| `class` | `ClassOnly` | The class |
| `class` | `Full` | Absent, because that text can be a title |
| `title` | `None` | Absent |
| `title` | `ClassOnly` | The class |
| `title` | `Full` | The broker's text |

This is the selection that the focused label already makes, and the same
code decides it. The label carries no mark that says whether it is a class
or a title, so Session reads the window's current rule beside it at each
publication.

The broker's files have no separate class under a `Full` rule. A bar granted
`class` therefore shows no text for any window whose rule is `Full`. A user
whose broker discloses titles gets an unlabelled bar unless the bar is
granted `title`.

Drop text the shell text rule refuses. A withheld or invalid label does
not explain its absence. The row remains visible and can still be used
when it carries a valid action.

Even without labels the list reveals window counts, output assignment,
focus, minimization and, where available, trust and attention. Granting
either `class` or `title` permits that disclosure.

### 4. One click on a presented row

When presenting a target in the bar or its popout, the component binds
that target to one row of the current object. Session retains this binding
with the presented target. The new request names the row's action token
and the `event_id` of a kind 1 `Action` for that target. The action must
still await acknowledgement on the same connection, before its deadline.
It authorizes one attempt. An unrelated click, a target rebound to a
different row, or a token substituted after the click cannot authorize it.

At admission Session checks the live grant, object generation, row and
presented binding, resolves the token with the current broker and checks
membership in the policy scene. It can then queue a focus request to the
WM. Preserve the layer check for ordinary pointer focus. The WM decides
whether to restore a minimized window. An admitted request promises no
focus change. The bar learns only whether the request was taken or stale
and gains no ability to close, move or resize a window.

Lock ends outstanding activation authority and stops publication. Serve
no more list bytes or requests under cover. After applied unlock, require
a fresh snapshot and a fresh click. Never replay an old request. Revoking
the grant withdraws the object and invalidates reads and actions without
ending the surfaces. A lower disclosure ceiling clears obsolete labels
and invalidates the old snapshot before any new read. A broker restart
invalidates its tokens. No withdrawal can erase bytes already delivered.

### 5. The focused window

Use committed per-output focus. Clear the flag when the window can no
longer take input. The [focused label](../plans/queue-14-native-wm-and-shell-product.md#t043)
remains independent. Its reader receives at most one read-only label per
output, with no list, identity, trust or action. An operator can grant
that label without granting a window list. This decision neither changes
the focused label's defaults nor completes t043.

### 6. Limits of this decision

- **No icons.** An icon needs a link from a window to a catalog entry, which
  discloses identity in another way. It needs its own decision.
- **No thumbnails or previews.** Those are pixels of another client.
- **No workspace model.** Indicators stay the only source for workspaces.
- **No titles by default.** A profile must ask for them, for each component.

## Alternatives

- **Run the descriptor role beside the bar.** Rejected. The profile allows a
  sole descriptor component and forbids mixing it with content components,
  and a second connection would still have to pass its data to the bar.
- **Add titles to the indicators.** Rejected. The indicator contract excludes
  identity so that every status bar does not gain the right to read it.
- **Build the object from the switcher's source.** Rejected after review.
  The layout drops minimized and unplaced windows.
- **Serve the bar the `Tabs` object.** Rejected after review. It lists the
  WM's tab groups and not the windows, loses windows that are fullscreen or
  minimized, and its owner serves one connection.
- **Copy the descriptor entry unchanged.** Rejected. Reuse its disclosure
  rules and checked fields, with an explicit form for a row that carries
  no action.

- **Grant the class to every bar.** Rejected. Which applications are open is
  private, and a third-party bar should have to be told it may know.

## Acceptance

On 2026-12-31 niltempus approved the following choices subject to the
integration lead's review. The lead reviewed the corrections and agreed
on the same day. The original suggestion to close t043 was withdrawn.

- **A.** Default to `none`. A bar sees no window list without a grant.
- **B.** Allow titles only with an explicit `title` setting, subject to
  the broker's rule for each window.
- **C.** Keep rows whose labels are withheld. Missing tokens prevent
  activation without hiding the window.
- **D.** Keep t043 independent of the window list.
- **E.** Require a fresh click on the corresponding presented row for
  each request to raise a window.

This accepts the design. [t542](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t542)
tracks the contract, implementation and evidence. No wire number is assigned.

## Consequences

Before completion, show all of the following.

- A bar without the grant cannot walk to the object. A focused-label
  grant alone discloses no list.
- Exercise every row of the table in section 3. A change from `Full` to
  `None` prevents further reads of the old text even by a stalled reader.
  Invalid text is dropped without losing the connection.
- Lock and grant withdrawal stop reads and requests. Unlock restores only
  a fresh publication for a still-granted bar. A connected bar survives
  revocation, and a broker restart cannot revive an old token.
- Include fullscreen, minimized, ungrouped and unplaced windows. Admit a
  focus request for each with a valid token. Keep the other rows usable
  when one lacks a broker entry. Reject a partially populated action.
- Reject clicks on another row, targets rebound since the click, repeated,
  cancelled, acknowledged and late actions, and tokens from an old object
  or a different connection. Exercise clicks in both bar and popout.
- Follow committed focus and clear the flag on loss of input eligibility.
- Check the object's bounds. Have independent C and Rust clients draw a
  list and request focus, and distinguish admission from the WM's response.

The contract must still set bounds, a snapshot budget and a publication
rate for changing titles. Each WM's response to a focus request needs
testing. The switcher's handling of minimized windows is a separate
question. No implementation or runtime test accompanied this decision.

## Connections

[Descriptor shell files](../../sophia-shell-descriptors.md),
[metadata broker files](../../sophia-broker-files.md),
[indicators](../../sophia-indicator-descriptor.md),
[shell files](../../sophia-shell-files.md) and the
[plan for component contracts](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md).
