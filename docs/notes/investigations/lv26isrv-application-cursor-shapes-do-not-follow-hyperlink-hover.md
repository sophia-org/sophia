---
id: lv26isrv
date: 2026-09-07
kind: investigation
status: resolved
tags: [investigation, x11, rendering]
---
# Application cursor shapes do not follow hyperlink hover

## Current resumption

On 2026-12-01, niltempus confirmed the hand cursor appeared on repeated
link hovers in Brave and the appropriate cursor returned on leaving the link
and moving to another window. The running browser on crunch identified itself
as Brave Origin 158.1.100.59. The live Sophia processes ran from release
`niltempus-ce87c9a756beab5e0769`, built from Sophia `8952303ec` and desktop
integration `572b17160`. This completes the installed-session check for t067.

On the candidate commit, 5,219 tests passed in the five affected crates with
all features, and 6,691 passed in the default workspace. The complete X11
profile passed native input (40), XTEST (44), selected-core XTS5 (76 passed,
23 declared), and x11bench (60). The report is
`.artifacts/x11-profile-8952303e-t067-complete/report.json` on crunch.
Its SHA-256 is `f3669eab72071b98d67e581083516f25fc9397aa989a93447ae7655dcf425ce6`.

## Question

Why does the pointer fail to change to the application's hand cursor when
hovering over a hyperlink?

## Evidence

On 2026-09-07, the user reported that the live desktop does not show the hand or
link pointer over hyperlinks. The report followed Brave testing in installed
Sophia `a44d1e163ceb7188edfebefc9871e1517576f07b`. This records a visible symptom;
it does not establish whether the client requested the shape, the frontend
published it, or the Engine selected and presented it.

## Investigation boundary

The [X11 readiness record](../plans/queue-11-parallel-production-readiness.md#t059)
already identifies authority-to-engine cursor plumbing as a limitation shared
by XFIXES cursor operations and stored RENDER ARGB cursors. That is a starting
point for investigation, not a confirmed diagnosis of this report.

Trace application cursor selection through frontend state and Engine cursor
presentation. X11 cursor semantics belong in the frontend; physical cursor
selection and rendering belong in the Engine. The WM should not infer cursor
shapes from application identity or pointer position.

## Acceptance

On 2026-10-14, niltempus promoted this work before Engine optimization after
the [Kitty protocol review](u399qgtv-kitty-protocols-as-interoperability-evidence-for-sophia-portals.md).
First audit the current implementation; the historical report does not prove
the defect persists. Reuse accepted evidence where it covers these exits.
Generic tests must cover shape replacement, leaving a target, focus/window
changes and owner teardown without retaining another client's cursor. Kitty's
OSC 22 stack and restoration are external interoperability probes: the terminal
owns that stack, and Sophia presents the resulting application cursor.

In an installed session, hovering over a hyperlink that requests a hand cursor
must show that cursor. Leaving the link must restore the cursor appropriate to
the new target. Repeat the transition and move between application windows to
check that a previous target's shape does not persist. Record the tested build
and application; protocol or state tests alone do not prove visible acceptance.

## Trace, December 1

Read at `f88fdeb3b`. The defect holds by construction, and the first missing
transition is publication.

The X frontend receives the request. A window's cursor attribute reaches
`set_window_cursor` (`runtime/window_cursors.rs`). RENDER `CreateCursor`
stores the image as premultiplied BGRA with its hotspot, capped at 128 on an
edge, which is the Engine's `CursorAsset` form (`runtime/render_glyphs.rs`).
Core `CreateCursor` and `CreateGlyphCursor` are validated and then recorded
as a resource identifier alone: the bitmaps, the font and the glyph index are
discarded (`runtime/render_resources.rs`, `create_cursor`). RENDER
`CreateAnimCursor` and the XFIXES cursor requests are not implemented.

Ownership is implemented. `window_effective_cursor` takes a window's own
cursor or its nearest ancestor's inside the namespace, and `cursor_under_point`
takes the deepest viewable window at a root point.

Nothing leaves the authority. The only readers of the effective cursor are
the XTEST cursor comparison requests, and the only readers of a stored image
are two wire tests. `sophia_protocol::authority` has no cursor record. The
Session already has the receiving half: it resolves a theme cursor at startup
and replaces it live on a configuration reload with `set_cursor_asset` and
`replace_hardware_cursor_asset`.

One lifetime defect was found on the way. `free_cursor` removes every window
attribute naming the freed cursor. In X11, `FreeCursor` ends only the
identifier's association; a window or a grab that holds the cursor keeps it
until its own reference ends. The reference server counts references for
this (`dix/cursor.c`, `RefCursor` in `dix/grabs.c` and `dix/events.c`). A
client that sets a cursor and frees its identifier at once, which is
ordinary, would lose its cursor here, and a reused identifier must not be
confused with the cursor the window still shows.

### What a Chromium-family client sends

Brave is not installed on the development machine, so Chromium 158 stood in
for it. Three runs on a private Xvnc display (X.Org 21.1.16, RENDER and
XFIXES present) through `xscope`, with a temporary profile, a local page
holding one link, no network and no devices. The pointer was moved onto the
link, off it, on and off again. The package is
`~/.local/state/sophia/development-evidence/t067-cursor-wire-01`.

| Run | Cursor theme known to the client | On hover | On leave |
| --- | --- | --- | --- |
| 1 | none | `CreateGlyphCursor` glyph 60 of font `cursor`, then the window's cursor attribute set to it | attribute set back to a glyph 68 cursor |
| 2 | `XCURSOR_THEME` in the environment only | as run 1 | as run 1 |
| 3 | `Xcursor.theme` in the root `RESOURCE_MANAGER` property | 24 by 24 depth-32 pixmap, `PutImage`, RENDER `CreatePicture`, RENDER `CreateCursor` with hotspot 7,5, then the attribute set to it | attribute set back to an earlier RENDER cursor |

In every run the cursor assigned on hover was created by the request
immediately before the assignment, on the same connection, and the same two
identifiers alternated on the second hover and leave. The attribute was set
on the client's top-level window. No `FreeCursor` was sent while the page
was open.

So the client's choice of family depends on whether the root window carries
a cursor theme resource, which this trace cannot settle for the installed
desktop. Both families are real. Glyph 60 is `hand2` and glyph 68 is
`left_ptr` in the standard cursor font.

### Scope of the first slice

Both observed families, end to end: ARGB cursors from RENDER, and glyph
cursors from the standard `cursor` font resolved to the Session's own cursor
roles, so that a hand is the configured theme's hand. Core bitmap cursors,
animated cursors and XFIXES stay out until a capture shows a client needs
them.

The authority publishes what the pointer should show only when that changes,
never per motion event: the window under the pointer changed, that window's
effective cursor changed, or the cursor was replaced. The image travels once
for each cursor, bounded by the existing 128-pixel cap, and later changes
name it. A cursor is identified by an authority-issued number, not by its
X identifier, so a freed and reused identifier cannot alias the cursor a
window still shows. `FreeCursor` is corrected to reference counting in the
same slice.

The Session selects by the presented target under the pointer, the same
target input routing resolves, so a window that appears or leaves under a
stationary pointer changes the cursor without motion. Its own cursor takes
priority over chrome, the root, the lock and window-manager interactions;
an X pointer grab's cursor is the authority's matter and arrives as an
ordinary publication. Teardown of a client or surface drops what it
published.

Tests required by the acceptance above, device-free: replacement, leaving a
target, focus and window changes including a stationary pointer, owner
teardown, and set, free and reuse of one numeric identifier while the old
window still shows its cursor. The installed-session hover check stays a
separate attended step.

### First commit: cursor lifetime in the X authority

A cursor is now an object shared by its holders
(`runtime/cursor_objects.rs`). The identifier table and each window
attribute hold a reference, and `FreeCursor` ends the identifier alone. Each
object carries an authority-issued identity that is never reused, so a freed
and reissued identifier is a different cursor from the one a window still
shows. The XTEST cursor comparison compares those identities.

`CreateWindow` honours the cursor attribute. A cursor that does not exist
refuses the request with a Cursor error before anything is created.

A glyph cursor is given a name only when both its source and mask fonts were
opened by the name `cursor`, the source glyph is even, the mask is the glyph
after it, and the pair is in a short table of standard glyphs. The font
record keeps one bit for this, set at `OpenFont`. A name is a role: it says
which cursor is meant. The configured theme decides how that role looks, and
the cursor font's own pixels and the request's colours are not reproduced.
Every other glyph cursor and every core bitmap cursor is kept without an
appearance, and will show the Session's fallback.

Cursors are counted while anything in the authority holds them, so a
cursor that is freed and still shown counts. Four bounds apply, each
refused with an Alloc error before anything changes:
`X_CURSOR_MAX_OBJECTS` (65,536) cursors of every form in the authority and
`X_CURSOR_MAX_NAMESPACE_OBJECTS` (16,384) in one namespace;
`X_CURSOR_IMAGE_MAX_TOTAL_BYTES` (about 4 MiB, sixty-four cursors of the
largest size RENDER may create here) of image in the authority and half of
that in one namespace. A RENDER cursor is checked against the byte bounds
before its pixels are read. The charge ends when the last holder inside the
authority lets go. Pixels the Session copies or keeps for the cursor it has
installed are the Session's to bound and are not charged here. The four
numbers are choices, not measurements.

A cursor's identity is issued by checked addition. If the counter were ever
spent, creation would be refused with an Alloc error; an identity is never
issued twice. No test reaches that refusal.

Cursor attributes are kept per namespace, the root's included: each
namespace has its own root cursor. Reading what a window shows checks the
window and every ancestor on the way against the asking namespace before
any attribute is read. A namespace's root cursor lasts while the namespace
has a connection or a retained range on the listener. The socket state
counts both per namespace under the client-lease lock: a connection adds
one when it is registered, a retained range inherits its connection's, and
the count falls when the range's resources are destroyed. At zero the root
cursor is forgotten, under the runtime and lease locks together, so a
connection admitted to the same namespace is either counted first and keeps
the root or begins a new lifetime after it. Another namespace on the
listener neither keeps the cursor nor loses its own.

The hold ends exactly once, when a range's resources are destroyed
(`release_x11_client_range`), before the control receipt is written, so a
receipt that fails is reported and leaves no hold behind. A range that is
kept is stored before its receipt (`retain_x11_client_range`), so the hold
always has a range a KillClient can find. The properties of destroyed
windows are removed before a refused receipt is returned, and the control
receipt is left unmarked. If destruction itself fails it may have gone part
of the way; the hold is left as it is and the error is returned, as it was
before this work. The range is not offered for another attempt, because the
partial release and the save set are lost with the failure. The routed X
frontend is the terminal owner of that state. On a client's own disconnect
the unclassified error leaves its worker, is not absorbed when the worker
is reaped (only client failure, client disconnect and service shutdown
are), and ends `drive_routed_service`; the runner then cancels ordered and
generated egress, shuts down and collects every other worker, and returns
the error. On KillClient of a retained range the failure is inside a
request that already changed the runtime, and the runner ends on that
request's unpublished effects. Two tests drive both through
`run_x_server_frontend_routed_until_stopped` with a second client
connected and a failure injected after the first of two windows is
destroyed: the runner returns the error, the other connection is ended,
and nothing listens afterwards. This is the runner's boundary only; what
the Session does when its X frontend returns an error was not examined. KillClient AllTemporary attempts each range once; if one fails,
the ranges not yet attempted go back with their holds and modes
(`free_x11_retained_ranges`). A release that finds no hold for its namespace is
an error and resets nothing. A duplicate client registration is refused
without replacing the lease or taking a hold. This lifetime is the X
authority's own, for its cursor state; it says nothing about Session
admission.

A namespace's account is forgotten when its last cursor goes, whichever
holder lets go last: the identifier, a window, the root, or a window's
destruction. Only namespaces holding a cursor have one. A publication holds
the image, not the cursor object, so no publication keeps an account or a
charge alive; what it holds is one image per pending publication.

`CreateWindow` checks its cursor last, after the identifier, visual, class,
attribute and size refusals that were already there, and before anything is
created. The reference checks the parent, size, class and visual first too.
The cursor found by that check is the one installed, so an accepted window
cannot lose it. Interest in visibility is recorded only once the window
exists; it used to be recorded before the identifier was even checked.

Not in this commit: publication, the grab rule, and the Session's selection.

### Second commit, X side: answering what the pointer shows

The Session says which of the authority's surfaces the pointer is over; the
authority says which cursor that surface asks for there. Neither keeps a
copy of the other's state.

The Session's side of the exchange is a routed input in a new mode,
`AuthorityRoutedInputMode::PointerCursorContext { generation }`. The route
registry takes it before any delivery work
(`registry/delivery.rs`, `route_engine_input_admitted`): no client hears of
it, no focus moves and no lease is taken. It records the context (seat,
surface, generation) and the point inside the surface
(`registry/pointer_cursor.rs`, `XPointerCursorDemand`). Physical motion
delivered to the same surface on the same seat moves the point. Synthetic
motion does not, because it did not move the presented pointer. Nothing is
resolved on that path.

A flag says the answer may have changed. It is set by a new context, by
motion that moved the point, by a pointer button, and after any request
that can change the window under the pointer, a cursor attribute or a grab
(`connection/dispatch.rs`: core opcodes 1, 2, 4, 5, 7 to 13, 26, 27, 30 and
the XInput major). The input authority also gives a signal wherever the
active pointer grab is installed or ended (`XPointerGrabSignal`): the press
and release a client writer applies, GrabPointer and UngrabPointer, an
owner's teardown and a security epoch. The last press or release therefore
needs no later motion. The first mark rings the service wake.

The service thread resolves the answer when the cursor's place in the
ordered stream is free (`connection/private_service.rs`, the third
generated-egress slot, `XGeneratedEgressKind::Cursor`). What is wanted is
therefore coalesced as a flag before a ticket exists for it, and admitted
envelopes are never replaced. The three generators are admitted in rotation.
The flag is taken before anything is read, so a change made while the
answer is being read finds it clear, sets it and wakes the service again.
`XAuthorityRuntime::pointer_cursor_at` finds the deepest viewable window at
the point inside the surface's top-level window and reads its effective
cursor. An answer is published only if its context or its cursor identity
differs from the last one given a ticket, so a new generation is always
answered and unchanged motion publishes nothing.

Each answer is complete in itself
(`sophia_protocol::AuthorityPointerCursor` on
`AuthorityObservedTransactionBatch::pointer_cursor`): the context, the
identity, and either the shared image, a standard name, or `Unresolved`.
There is no definition cache to fall out of step. The image is the same
allocation the cursor object holds.

A grab decides the cursor only where the request was kept. Core
`GrabPointer` now decodes its cursor field, and it, `ChangeActivePointerGrab`
and `XIGrabDevice` record whether they named one
(`XGrabCursorChoice`). An automatic grab and a grab that said None follow
the protocol's None rule: the ordinary cursor inside the grab window, the
grab window's outside it. A grab that named a cursor, a passive grab once
activated, and any grab made by a path that does not keep the field answer
`Unresolved`, so the Session shows its own cursor and not whatever the
application was showing before. Showing a grab's own cursor is follow-up
work, for core and XInput alike.

A test runs the routed service with one client and a pointer that never
moves after the Session's context: a changed window cursor, a GrabPointer
naming its own cursor and the UngrabPointer after it each produce one
answer in the ordered stream.

## Second commit, Session side: choosing and installing

`live_session/application_cursor.rs` holds the state and the decisions and
has no I/O. The owner loop keeps one `CursorService` and drives it from
`owner_loop/application_cursor_phase.rs`, included in `lifecycle.rs` after
the shake detector, once per pass and after the pass's whole input drain.

Where the pointer is comes from two places. A pass with pointer motion uses
the router's own account: `input/routing/pointer.rs` records, for the last
motion of the pass, the application surface and local point it built a
routed request for, or that the motion went to no application
(`PhysicalInputRouteReport::pointer_cursor_target`). An application's grab
therefore keeps the target the router gave it. A pass without motion uses
`presented_cursor_target`, a read-only lookup made only when what it
depends on changed: the output the pointer is on, that output's own
projection revision (`input_projection_for_pointer`, not the first head's),
the lease on the seat and whether it is ready. It uses
`presented_application_scope` and the ordinary hit test; tab chrome is below
applications there, as it is for the router. Under a lease it asks
`ApplicationRouteLeaseState::would_authorize`, the checks of `authorize`
with nothing recorded, over the same evidence
(`presented_lease_evidence`): readiness, control epoch, authority session,
initiating device, bound output, the presented anchor, its owner and the
scope. Then it applies `grab_routed_surface`. Anything refused gives no
application cursor.

`CursorService::pass` applies precedence after the drain, whatever the
router reported: lock or a routing mode other than `Full` clears; a chrome,
descriptor, reference or launcher capture, a WM presentation over the point
(`PolicyPresentedInputRouting::pointer_hit`, unless a lease holds the
sequence), a floating gesture, a pending pointer focus handoff, and shell
content's capture or quarantine (`ContentCaptureState::holds_motion`, the
router's own quarantine test) clear as well. So motion followed in the same
drain by a press that starts a capture leaves no application's cursor
behind. A visit also ends when its surface is not input-eligible
(`layout.input_eligible`, the mapping and parent-chain fact), has no
admitted client route or is not in the pointed output's layers; the lookup
may not select such a surface either. A hidden surface keeps its route and
can linger in the old projection, so `release_surface_input_standing!`, the
existing hide, remove and disconnect boundary, ends a visit to that surface
at once (`CursorService::surface_ineligible`) and leaves any other alone.
`lifecycle/seat.rs` calls `CursorService::invalidate` where the seat is
found inactive and at the terminal switch, because that path can leave the
pass early and the seat can still read active. `invalidate` also forgets
what the last lookup was made against, as a protected pass does, so the
pass after it looks again though nothing changed. Every such end raises
the generation, so a reply from before it is refused.

The context is sent as one routed input in `PointerCursorContext` mode
with `try_send`: it never waits for room, a refused one is not counted as
told, and the latest is offered again on a later pass. Within a visit the
authority follows delivered motion itself and nothing is sent while the
pointer moves. Motion marks the visit unsettled, because delivered motion
is coalesced and can be deferred or dropped. On the first pass with no
motion and none still held for the frame, the final point is sent once in
the same generation, whether or not it equals the point of the first query,
and the authority answers only if the cursor differs.

`owner_loop/authority.rs` hands each batch's `pointer_cursor` to
`CursorService::answer`. It is used only if its context equals the visit
held now, seat, surface and generation, and the surface still has an
admitted client route. `batch.client` plays no part.

`install_cursor` is the one writer of `set_cursor_asset` and
`replace_hardware_cursor_asset`. Startup calls it directly; the pass calls
it when `CursorService::wanted` differs from what is installed. Reload,
shake and a rebuilt native owner only change what is wanted. An asset the
hardware says it cannot take by size is declined before any upload. A
refusal on upload gives `FellBack` when the configured asset went back on
every head, and `Unknown`, with both errors, when it did not or when the
configured asset itself was refused; some heads may then show the declined
asset. Either way the asset is not offered again on that hardware. A
reload or a replacement native owner (`reconfigured`) forgets the refusal
and installs afresh.

A reload keeps the new theme and size even when the arrow's pixels did not
change (`reload_cursor`), and `ApplicationCursor::retheme` draws the named
role that is showing again at once. An application's own image is not the
theme's and stays.

Named roles go through `sophia_renderer_live::resolve_application_cursor`
with the configured theme and size. `sophia_engine::x11_core_hand2_cursor`
is glyphs 60 and 61 of the X cursor font, decoded from `cursor.pcf`
(sha256 `ad72bdd05b8baf48fd988dd08ee64a7b9ab4e04c3c72db3c4bc74ae01b7a6246`
in a local yserver checkout) and checked bit for bit against that decoding.

Limits. The per-pass block that gathers the facts is owner-loop glue and
has no test of its own; `CursorService::pass` and the lookups under it are
tested over scripted facts. A query refused for lack of room is retried on
the next owner pass, which needs something else to cause one. A point
repair sent while a focus handoff still holds older motion can be followed
by that motion; the handoff clears the visit while it is pending, so the
next visit starts from a fresh context.

## Connections

`t067` is recorded in the [December completion ledger](../../../done-2026-12.md). This cursor-shape report is
separate from the [t066 input and redraw investigation](37xvg0y7-qt-menus-fail-to-open-while-pointer-leases-are-rejected.md):
successful clicking does not establish correct cursor appearance.
