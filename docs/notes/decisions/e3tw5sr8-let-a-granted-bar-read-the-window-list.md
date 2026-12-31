---
id: e3tw5sr8
date: 2026-12-31
kind: adr
status: proposed
tags: [adr, shell, metadata, privacy]
---
# Let a granted bar read the window list

## Context

A bar that draws its own pixels cannot show which windows are open. A
taskbar, a window list and the title of the focused window all need that.
Source and contract references are to `d7aec6cc7`.

**No feed lists the windows.** The
[descriptor profile](../../sophia-shell-descriptors.md) has two nearby
things, and neither is a window list.

- `Tabs` holds the tab groups that the WM put in its projection. A window
  the WM did not group is not in it, and a WM that sends no groups gives an
  empty object. Groups also follow rules that a list must not: an output with
  a fullscreen window has none, and a minimized member is refused. Its flow
  runs from Session to the shell and back as a candidate that Engine draws.
  Its owner holds one snapshot, one candidate and one activation for one
  connection, so it cannot serve a second reader as it is.
- The switcher asks for a candidate over every surface that policy manages
  in the layout, with the broker's label, trust, attention and action token
  for each. It is built on request for the descriptor role and is not
  published as an object. It also misses windows: the layout holds only what
  the WM placed, so a minimized window, and one the WM placed on no output,
  are absent from it and cannot be focused through it.
- The policy scene, the snapshot that Session gives the WM, has every
  surface with its kind, its current output if it has one and whether it is
  minimized. It is built from planning and authority facts and not from the
  layout. This is the set a taskbar wants.

Both use one entry layout of 196 bytes. Session assigns the `descriptor`
role before negotiation, to a sole component that cannot be mixed with
content components. On an ordinary content bar the descriptor bit is inert.

**What is disclosed is the broker's choice.** The
[metadata broker](../../sophia-broker-files.md) holds a rule for each window:
`None`, `ClassOnly` or `Full`. Session applies the broker's rules and
descriptors, and raw application metadata has no route to the WM or a shell.

**A bar has one narrower feed, on older revisions.** The
[focused-window label](../../sophia-shell-files.md) gives a bar the
application class of the focused window on each output, never the title,
under `focused-label "class"` on that component. It exists at revision 10
and is reserved at revision 14. t043 is the deferred task to offer it with a
choice of class, title or nothing.

**The retained bar has neither.** Revisions 19 to 21 carry the WM's
[indicators](../../sophia-indicator-descriptor.md), which is how a bar draws
workspaces. That contract keeps identity out on purpose: "a taskbar needs
window titles and icons; those come from the metadata broker under separate
authorization."

## Decision

### 1. A grant on the component

The profile may grant a bar the window list, with one of three settings:
`none`, `class` or `title`. The default is `none`. The grant is per
component and can be revoked without ending the component's surfaces.

In this stage it applies to the retained bar. A dock or an edge provider can
receive the same grant once it has a content profile of its own.

### 2. A new read-only object from the policy scene

Session publishes a `Windows` object to a granted bar. Its rows are the
surfaces of the policy scene whose kind is Toplevel or Dialog, each joined
with the broker's entry for it. A row reuses the descriptor entry's fields
and adds the output, a focused flag and a minimized flag. The output is 0
for a window that has no current output, and a bar must accept that. The
slots, the recipient epoch and the labels are this bar's own. The object is
read-only. The bar submits no candidate for it and holds no credit for it.

A window with no current broker entry is listed with no label and no token,
so it can be shown and cannot be raised. One such window never holds the
whole object back.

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

A label that the shell text rule refuses is dropped, so that a window title
can never end the bar's connection. An entry with an absent label is still
listed, so the bar can draw a place for the window and the user can raise
it. An absent label does not say why.

**What a bar learns without any label.** How many windows each output has,
which is focused and which are minimized, and the trust and attention level
of each. The grant is what permits that, at `class` as at `title`.

### 4. One request, tied to a click

Today nothing lets a bar send an entry's token. The bar gets a new request,
on the pattern of indicator activation. It names a row's token and the
`event_id` of an `Action` of kind 1 on one of the bar's own targets, in the
bar or in its popout. Each such `Action` serves one request, and only before
its acknowledgement deadline. A bar therefore cannot raise a window without
a click from the user.

Session resolves the token with the broker, checks the window against the
policy scene and queues the existing focus request. It does not use the
layout check that guards a pointer click on a stale window, and that check
is not loosened. Whether a minimized window is restored is the WM's choice.

The bar cannot close, move or resize a window, and it learns only whether
the request was taken or was stale.

### 5. The focused window

The focused flag follows each output's committed focus and is not set for a
window that cannot take input, as the focused label does today. With that,
the object gives the retained bar what t043 asks for.

Two rules of the existing focused label differ from this record and have to
be settled in the contract: it defaults to class once granted, and it treats
withdrawal as the end of the connection. This record proposes a default of
`none` and revocation that leaves the surfaces alone.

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
- **A wholly new entry layout.** Rejected. The descriptor entry already has
  redaction, trust, attention and a scoped token, and both SDKs decode it.
- **Grant the class to every bar.** Rejected. Which applications are open is
  private, and a third-party bar should have to be told it may know.

## Choices for niltempus

**A. The default.** Recommended: `none`. A bar shows no windows until the
profile says it may.

**B. Whether titles can be granted at all.** Recommended: yes, as a setting
the profile must name. A title can hold a document name, a site or a
recipient. Without it a taskbar shows application classes at best, and no
text at all for a window whose broker rule is `Full`.

**C. Windows whose label is withheld.** Recommended: listed without a label.
The other course hides them, and then a window can exist that the bar cannot
show or raise.

**D. t043.** Recommended: count it as met by this object on the retained
bar, once the focused flag is defined as above.

**E. A click for every activation.** Recommended: yes. A bar may raise a
window only in answer to a click on itself.

## Consequences

Tests required before this is complete:

- a bar without the grant has no object and a walk to it is refused;
- each row of the table in section 3;
- a window whose rule changes from `Full` to `None` loses its label in the
  next object, and the bar keeps no newer text;
- revocation while the bar shows a list, and no object after it;
- a request with a token from an older object, from another connection,
  after revocation and with no fresh click, each refused;
- a fullscreen window, a minimized one, one in no tab group and one on no
  output are listed, and each can be asked for;
- a window with no broker entry is listed without a token and the rest of
  the object is published;
- the same `Action` named in two requests, refused the second time, and one
  named after its deadline;
- a title that the text rule refuses is dropped and the connection stays;
- the focused flag follows a focus change and is absent for a window that
  cannot take input;
- the object's own bounds;
- a bar in each SDK draws a list and raises a window.

Not determined: the object's bounds and how its snapshot is charged to a
bar; how often it is republished while titles change; what each WM does
with a focus request for a minimized window; and where icons come from.

The switcher, which reads the layout, cannot show a minimized window today.
That is present behaviour and a separate question.

Reviewed twice against the source on 2026-12-31. The first draft proposed
the `Tabs` object and the second the switcher's source. Each loses windows. Nothing was run.

## Connections

[Descriptor shell files](../../sophia-shell-descriptors.md),
[metadata broker files](../../sophia-broker-files.md),
[indicators](../../sophia-indicator-descriptor.md),
[shell files](../../sophia-shell-files.md) and the
[plan for component contracts](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md).
