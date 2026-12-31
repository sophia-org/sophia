---
id: k3v8qd2m
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, shell, protocol]
---
# Admit an input-transparent overlay and raise two component content limits

## Context

This is stage 1 of [t537](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t537).
It covers what a component can gain without a second popout owner or a larger
source. Source references are to `7021d8126`.

**No surface can be shown without taking input.** Session grants an ordinary
component a panel (role 1) or a popout (role 2). Engine's
[lookup](../../../crates/sophia-engine/src/input/content_capture.rs)
(`content_binding_at_point`) gives a component every point inside its
allocations, even where it declares no target. An open popout claims the whole
output, so that a press outside can dismiss it. The application cursor uses the
same lookup, so it gives way to the configured cursor across that output. A
brief volume display made from a popout would therefore take the next click and
change the cursor.

**The popout extent limit binds before memory does.** `max_popout_extent_px`
is 1024 for each axis. The limit was added because a popout
[was otherwise unbounded](6ndjwffd-content-capability-design-for-sophia_shell_v1.md).
A 1024 by 1024 picture is exactly 4 MiB, the size of the pull source. A tall,
narrow popout reaches the axis limit while using much less. A popout 320 by
580 logical units is refused above about 1.77 scale, at about 2.2 MiB.

**The target limit binds before the record does.** A scene may declare 64
targets, shared by the panel and its popout. A `FrameCommit` record may be
8192 bytes.

## Decision

One new negotiated revision with three changes. The
[allocation ledger](../../../protocol/sophia-shell-allocations.md) assigns its
number, capability bit and role value when the work is accepted. Existing
revisions keep their limits. They must, because the SDK's
`ContentLimits::validate` refuses any value above its own prototype.

### 1. An overlay surface

An overlay is a new allocation role. It shows a picture for a short time and
never takes part in input.

| Property | Rule |
| --- | --- |
| Permission | Off by default. The desktop profile grants it to a component by name. It is revocable without ending the component's other surfaces. |
| Who, in stage 1 | The bar, on the pull profile. |
| Count | One for the component. It may be open together with the bar's popout. |
| Size | At most 1024 pixels on each axis and 1 MiB of pixels. It also counts toward the 50 percent coverage limit. |
| Placement | The component asks for an edge and margins. Session centers the overlay along that edge, inside the area left by reservations on the bar's output. If it does not fit, Session refuses it and never clips it. |
| Reservation | None. |
| Order | Above the bar and its popout, in the bar's existing layer. The dock, an edge provider and the launcher stay above it. |
| Input | None, as defined below. |
| Lifetime | Session withdraws it a set time after the last presented change to its picture. The profile sets the time from 1 to 10 seconds, 5 by default. The component may withdraw it sooner. |
| Lock | A lock withdraws it. A request during a lock is refused. Unlock does not bring it back. |

**No input is Engine's rule, not a promise by the client.** Engine leaves the
overlay out of the allocations, targets and popouts it uses for lookup. Pointer
events and the cursor resolve as if the overlay were absent. A scene that names
a target on an overlay is malformed. An overlay cannot hold focus. A press
does not dismiss it. Opening or closing one does not cancel a press already
held on an unchanged target.

**It needs the bar.** The frame stream belongs to the bar and every commit
names the whole scene. If the bar's allocation ends, so does the overlay.

**Session ends it if the owner hangs.** The deadline needs no
acknowledgement. Its default and range are a judgment about how long a brief
display is useful, not a measurement, so the profile can change the value. The invalidated allocation is the only notice. The deadline
protects against a stuck client. It does not stop a granted component from
repainting to stay visible, which it can already do with a popout. Revoking
the grant does.

**It is never above UI that Session or Engine draws.** The lock cover and
Session notices keep their precedence. An overlay is drawn over applications,
including a passphrase prompt that is an ordinary X program. Clicks pass
through it, so a hostile component could paint a false label over a real
button. The permission, size limit and coverage limit reduce this risk
but do not remove it. The profile documentation must say so.

### 2. Popout extent

Raise `max_popout_extent_px` from 1024 to 2048. The bounds on bytes remain and
become the ones that matter:

- the picture fits `max_resource_bytes`: 4 MiB, or 3 MiB with all four roles;
- the panel, the popout, any overlay and one replacement for the largest of
  them fit `max_resident_bytes`;
- the popout lies wholly on its output and inside the coverage limit.

This helps tall or wide popouts only. The 320 by 580 example then opens up to
about 2.3 scale with a 4 MiB limit and about 2.0 with 3 MiB, if the resident
limit allows it. A 1024 pixel square gains nothing. Going further needs the
larger source in stage 2.

### 3. Targets

Raise `max_candidate_targets` from 64 to 128 for the whole scene. The record
limit stays at 8192 bytes. The largest scene the other limits allow is
`72 + 8 x 64 + 32 x 32 + 128 x 48 = 7752` bytes, under the 8144 a commit can
carry. This figure was corrected on 2026-12-31: the record first gave 7720,
from a 40-byte prefix that is not the wire one. The limit and the decision
are unchanged. The panel and its popout keep sharing one count. The component decides
how to divide it.

### Memory

Keep one source, one outstanding loan and one frame credit. Each commit still
changes at most one picture. The overlay adds a third target with two private
destinations of 1 MiB each, reserved before launch and only when the profile
grants the overlay. The bar's reservation grows from five 4 MiB extents to
about 22 MiB. A launch that cannot reserve them fails as it does today.

The component takes turns among surfaces that need a new picture, starting
with one that has just opened. An overlay can therefore wait for one popout
picture, and the reverse.

### Refusals

A refused overlay or popout leaves every other surface and the frame stream
working. The refusal uses the existing allocation error. It does not end the
connection.

## Left to stage 2

Stage 2 needs the [transient rule](p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md)
first and a record of its own. This record sets no limits for it. Two
constraints are known now:

- **Popouts for other roles.** The dock profile accepts exactly one panel
  surface, and Session delivers dismissals only to a bar. Both change.
- **Larger sources.** The source is sealed before the program starts, and its
  allocations come later. It cannot follow them. Its size must come from a
  maximum declared in the profile and charged at launch, or from a relaunch.
  Each relaunch uses one of a finite set of launch groups.

## Alternatives

- **Let a popout ignore the pointer with a flag.** Rejected. A popout means
  an anchor, an outside press and an acknowledged dismissal. A flag would make
  each of those conditional.
- **Let the client declare an empty input region.** Rejected. Input would
  depend on a client's claim, and a wrong one would take clicks.
- **Give the overlay to a fifth component.** Rejected for stage 1. It needs
  another process, connection, source and share of the 64 MiB registry to
  show one small picture. It would allow an overlay without a bar.
- **Share the popout's target.** Rejected. It saves 2 MiB, but no overlay
  could appear while a popout is open.
- **Draw the overlay above the launcher.** Rejected. One grant would occupy
  two layers, and a component could cover the launcher.
- **Have Session draw the overlay.** Rejected. Session would then own the
  look of ordinary shell UI.
- **Remove the axis limit.** Rejected. Byte limits alone would allow a strip
  thousands of pixels long. 2048 also fits the source's fixed 3840 by 2160
  bounds.
- **Give each surface its own target count.** Rejected. One count already
  bounds the record and the lookup.
- **Raise the target limit further.** Rejected. 128 is the largest power of
  two that fits the record. More would need a larger record as well.

## Consequences

Both SDKs, the layout, golden records and contracts change together. An older
client negotiates an older revision and sees no difference. Every scene with
an overlay names three surfaces, so discovery and commit order need a third
entry.

Tests required before this is complete:

- a click, scroll and drag through an overlay reach the application, and the
  application's cursor stays;
- an overlay over a popout leaves the popout's targets and dismissal working;
- a press held on the bar survives an overlay opening and closing;
- 2048 and 2049 pixels, 128 and 129 targets, 1 MiB and one row more;
- a refused overlay leaves the bar and popout updating, and a refused popout
  leaves the bar and overlay updating;
- the owner stops while its overlay is shown, and Session withdraws it;
- a lifetime of 1 and 10 seconds is accepted, and 0 and 11 are refused;
- a lock while it is shown, a request during the lock, and unlock;
- output loss and revoked permission while it is shown;
- a component without the permission is refused.

## Acceptance and connections

niltempus accepted this on 2026-12-30 with the choices as recommended. The basis is one model for the four component records of that day: what a component may learn or cover follows Sophia's accepted contracts, what the user sees follows the conventions that panel shells already follow, and sizes, counts and timeouts are defaults that may change without a successor record. He accepted the risk stated above of a picture over a real control: on Hyprland any program can open a click-through overlay of any size, and this one needs a grant and is bounded. The findings above come from reading the source. No test
was run for this record.

Current contracts: [content surfaces](../../content-shell.md),
[shell files](../../sophia-shell-files.md) and the
[pull profile](../../sophia-shell-pull-v1.md).
