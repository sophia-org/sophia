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

**The list exists, for one role only.** The
[descriptor profile](../../sophia-shell-descriptors.md) publishes a `Tabs`
object: groups by output, each with a selected entry and a focused flag, and
entries of 196 bytes with a slot, a generation, a trust level, an attention
level, an optional label of at most 128 bytes and one action token. No raw
application identity is disclosed, and the action token is scoped to its
issuer and its recipient. Session assigns the `descriptor` role before
negotiation. The profile selects a sole component for it, and it cannot be
mixed with independently owned content components. On an ordinary content
bar the descriptor bit is inert.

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

### 2. The existing object, unchanged

The bar reads the same `Tabs` object that the descriptor role reads, with
the same rows, bounds and validation. No second window record is defined.
It is an optional extension of a later shell revision, and the
[allocation ledger](../../../protocol/sophia-shell-allocations.md) assigns
its bit. Limits states the grant.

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

The third row follows the focused-label rule, which treats `Full` text as
a possible title. An entry with an absent label is still listed, so the bar
can draw a place for the window and the user can activate it. The bar
therefore learns how many windows each output has. An absent label does not
say why.

### 4. One action

An entry's token activates that window, as it does for the descriptor role.
The WM decides what activation means. The bar cannot close, move or resize a
window through this feed, and it learns no outcome beyond the existing
disposition.

### 5. The focused window

The group's selected entry and focused flag tell the bar which window has
focus on each output. With the grant at `class` or `title`, that gives
what t043 asks for, on the retained bar. This record proposes that t043 is
met by it for revisions 19 and later, and stays as written for revision 10.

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
- **Define a new window record for bars.** Rejected. Two shapes for one fact
  would drift, and the existing one already has redaction and scoped actions.
- **Grant the class to every bar.** Rejected. Which applications are open is
  private, and a third-party bar should have to be told it may know.

## Choices for niltempus

**A. The default.** Recommended: `none`. A bar shows no windows until the
profile says it may.

**B. Whether titles can be granted at all.** Recommended: yes, as a setting
the profile must name. A title can hold a document name, a site or a
recipient. Without the option a taskbar shows only application classes.

**C. Windows whose label is withheld.** Recommended: listed without a label.
The other course hides them, and then a window can exist that the bar cannot
show or raise.

**D. t043.** Recommended: count it as met by this feed on the retained bar.

## Consequences

Tests required before this is complete:

- a bar without the grant has no object and a walk to it is refused;
- each row of the table in section 3;
- a window whose rule changes from `Full` to `None` loses its label in the
  next object, and the bar keeps no newer text;
- revocation while the bar shows a list, and no object after it;
- an activation token from an older object, from another connection and
  after revocation, each refused;
- the selected entry and the focused flag follow a focus change;
- the bounds: 2048 entries and 1024 groups;
- a bar in each SDK draws a list and raises a window.

Not determined: whether the `Tabs` owner in Session can serve a content
role without change, which was read from the contracts and not from the
source; how the snapshot is charged to a bar's budget; how often the object
is republished while titles change; what an activation does under each WM;
and where icons come from.

## Connections

[Descriptor shell files](../../sophia-shell-descriptors.md),
[metadata broker files](../../sophia-broker-files.md),
[indicators](../../sophia-indicator-descriptor.md),
[shell files](../../sophia-shell-files.md) and the
[plan for component contracts](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md).
