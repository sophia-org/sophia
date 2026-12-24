---
id: 1qfs8k41
date: 2026-09-24
kind: investigation
status: open
tags: [investigation, x11, xts, events, input, conformance]
---
# The XTS event section on the host and on Xvnc

## Question

XTS5's Xlib11 section is the core protocol's events: thirty-three cases,
195 purposes, one per event type and per rule about who is told. The
adapter had run only the wire tests (Xproto), nine core cases and the
drawing sections. What does the event section say about the authority,
and which of its verdicts are the suite's own?

## Method

`xts_select.py --scenario events` over every case of `xts5/Xlib11`, run
through `xts.py` twice with the same manifest: on the conformance host,
and on TigerVNC's Xvnc 1.16.2 through a wrapper that starts it on the
adapter's display (`.artifacts/xts-events/`). Xvnc is the oracle for what
the suite can pass at all; a purpose both fail is the suite's, one only
the host fails is the authority's.

The first host run read every XTEST-driven purpose UNTESTED: the suite
probes the extension with `XQueryExtension` (`src/lib/extenavail.c`), and
the host advertises XTEST only when started with `--admit-xtest`, which
`xts.py` never passed. It now takes `--admit-xtest` and starts the host
with it; the profile gate's scenarios (all wire and drawing tests) do not
need it.

## Evidence

Xvnc: 121 PASS, 43 NOTINUSE, 22 UNSUPPORTED, 4 UNTESTED, 3 FAIL
(ButtonPress 10, and two MotionNotify purposes the suite itself reports
as "Path check error"), 2 UNRESOLVED. The host, XTEST admitted, before any
repair: 47 PASS and 76 FAIL. Every host-only failure fell into one of
these:

1. **WarpPointer moved nothing but QueryPointer's answer.** Every input
   purpose warps the pointer into its window before injecting a button, a
   key or motion; the injected event landed at the origin, on no window.
   ButtonPress 1-9, ButtonRelease 1-7, KeyPress 1-7, KeyRelease 1-7,
   MotionNotify 1 and 3-9, KeymapNotify 1 all read "Expected event, got
   none". Repaired: an accepted WarpPointer from a client that holds an
   XTEST injector is submitted through that injector as an absolute
   motion, so the routed pointer follows and the motion and crossing
   events a warp owes are the ones any motion owes. A client without an
   injector still gets what it got: the pointer is the Engine's, and a
   client that may not inject may not move it. A warp that lands where
   the pointer already is, or that the protocol makes a no-op (source
   rectangle not containing the pointer), reports nothing.
2. **InputOnly windows were exposed.** Mapping one reported
   VisibilityNotify and an Expose of its whole extent (Expose 1,
   VisibilityNotify 1). Repaired in the map paths: an InputOnly window
   changes map state and shows nothing.
3. **A saved window that was unmapped stayed unmapped.** The save-set walk
   re-mapped only what had been mapped, and skipped a window it had no
   reason to reparent (MapNotify 1). The protocol maps every unmapped
   save-set window, "even if it was not an inferior of a window created
   by the client". Repaired: the walk leaves every saved window mapped,
   and the router reports MapNotify (with VisibilityNotify and Expose
   when it became viewable) after the reparent events, if any.
4. **Events the authority does not generate yet**, each its own task:
   ColormapNotify on XSetWindowColormap (ColormapNotify 1);
   ConfigureNotify for a stacking change alone (ConfigureNotify 1-2);
   ConfigureRequest and ResizeRequest redirection (ConfigureRequest 1, 3,
   6; ResizeRequest 1); GravityNotify from window gravity on a parent's
   resize (GravityNotify 1-2); VisibilityNotify state transitions from
   occlusion (VisibilityNotify 2-3, 7-9); EnterNotify and LeaveNotify from
   a hierarchy change under the pointer, with their subwindow, detail and
   focus fields (EnterNotify 1, 3-4, 7-9, 12-13; LeaveNotify 1, 4-5,
   8-10, 14-15); KeymapNotify after EnterNotify and FocusIn (KeymapNotify
   1-3). Which of the crossing purposes stay red after the warp repair is
   read from the rerun below.

## The rerun hung, and why

With XTEST admitted and the warp repaired, every case that moved the
pointer read NORESULT: TET killed the client after its two-minute
allowance, each time right after "Generate ... event". A raw wire
client against the host reproduced it in one request: after a WarpPointer
(or a plain XTEST motion) the next QueryPointer never answered. The
conformance host's main loop accepted connections and reaped workers but
never called the broker's `route_pending`, nor shared the broker's input
authority with the runtime, which the production service and the routed
test fixture both do. An injection armed a completion nobody could
produce, and the injecting client waited on it for ever. The private
session host, which the XTEST probe profile exercises, drives routing;
the conformance host never had an injection completed until now. Fixed by
running the host on `run_x_server_frontend_routed_until_stopped`.

Unhung, the same client saw its pointer move (QueryPointer agreed) and
nothing delivered: an XTEST button or motion was planned against the
*focused* surface, and with none it was dropped, because which toplevel a
point falls in is the Engine's answer and the authority does not invent
one. On a host where clients place their own toplevels
(`with_client_toplevel_placement`, t189) the authority is the one that
placed them, so it now resolves the topmost viewable toplevel containing
the point (`client_placed_toplevel_at`) and plans pointer events against
it; a suite's plain, unfocused window is told of a press over it. In a
session nothing changes: there the Engine puts the focused surface under
the pointer.

## After the repairs

The rerun with the host unhung, pointer events resolved under the pointer
and keys under PointerRoot: 60 PASS, 64 FAIL, the rest the suite's own.
What stays red is device-event routing itself, not injection: a second
client selecting on the same window gets nothing, an unselected event
does not propagate to the ancestor that selected it, `subwindow` is not
filled, motion with a button held is not reported to Button<n>Motion
selectors, and a key carries no pointer coordinates (t220); crossing and
keymap events from hierarchy changes and visibility from occlusion
(t211); gravity (t199) and ColormapNotify (t210). Redirection (t198)
followed on the same branch: ConfigureRequest to the client managing the
parent, ResizeRequest to a ResizeRedirect selector, as MapRequest already
was.

## Selected by direction

The next rerun after the fan-out stood still at 78: the purposes that
wanted an event withheld (ButtonPress 4 and 6, ButtonRelease 3, KeyPress 3,
KeyRelease 3, each reporting `Got 1 unexpected events`) were still fed.
Two rules in the connection's selection table looked at one combined mask
where the protocol has two: `keyboard_delivery` asked for KeyPress or
KeyRelease together, so a client that had selected releases alone was
written the press, and `selected_pointer_target` did the same for buttons.
And the implicit grab a press activates was recorded for the surface's
owner with a mask of every event, so the input writer took it for the
owner's own grab and let the press through on the grab's terms instead of
the window's; only an explicit grab's mask decides delivery now. The
readiness wait that holds a key for a client still installing its masks
asks whether any keyboard selection decides the path, not the direction's
own, so a client that chose one direction is not held five seconds on the
other. The rerun read 83 passed; the five moved and nothing else did. Red
before the fix: `a_press_the_owner_did_not_select_is_not_written_to_it`
and `a_key_press_reaches_only_the_clients_that_selected_presses` in
`tests/x11_wire/xtest_admission_socket.rs`.

What the implicit grab is still not is the reference's: it belongs there
to the client the press was delivered to, with that client's selection as
its mask, and other clients hear nothing while it lasts (t230).

## KeymapNotify, and a crash the stray motion had hidden

The rerun without the stray motion read KeymapNotify 1 UNRESOLVED where it
had read FAIL: the suite's binary died of a SIGSEGV. Its check walks the
events after each warp expecting an EnterNotify then a KeymapNotify, and
when the EnterNotify is the last event it reports `Missing %s event` with
the event's type number as the string, which is the crash. Before, a
MotionNotify nobody had selected followed every EnterNotify and the branch
was never reached. A KeymapNotify is owed after every EnterNotify and
FocusIn to the clients that selected KeymapState on the window (t211's
item), and it is written now on both paths: the input writer's crossing,
and the FocusIn of the focus records and of the protocol routing pass,
which is the path a client's own SetInputFocus takes. It carries the keys
down as QueryKeymap reports them, less the bitmap's first byte. Red before
the fix: `a_keymap_notify_follows_an_enter_notify_and_a_focus_in`, which
crosses between two windows of one client, because a motion onto the root
reaches no writer of the client the pointer left and the return then
crosses nothing this layer can see; that gap stays with t211. The rerun,
made beside the full test suites, read 84 passed: KeymapNotify 2 moved and
KeymapNotify 1 read FAIL instead of a crash, `No events received` on four
of its five warps. The gate's own run on a quiet machine then passed it,
every warp answered with its EnterNotify and KeymapNotify before the XSync
reply: the load-only miss is the ordering race of t229, and the scenario is
declared from the gate's journal at 85 passed.

## The barrier that ended too early

KeymapNotify 1 then read PASS under one gate and FAIL under the next, on
one host build, `No events received` on some or all of its five warps. A
stderr trace in the host showed the order: the connection's FakeInput
wait printed `settled` before the input writer printed its write of the
EnterNotify. The barrier a FakeInput (and a WarpPointer from a client that
may inject, which becomes one) waits on is raised by the broker when the
routing is done, with the event queued for the writers and not yet
written; the next request, the XSync's GetInputFocus, was then read and
answered, and the suite found nothing pending after the reply. Loaded or
not decides only how often. This is t229's race with a face: the
injecting connection now takes a mark of what the registry has queued for
it once the routing is done and does not read on until its own writer has
drained to the mark (a watermark shared by the registry's senders and the
connection's writer, bounded at one second because the writer may be
parked on the keyboard readiness wait). A reply on any other connection,
and any physical event, is still unordered against the writer; that is
the general seam and stays with t229. Red before the fix, on a fraction
of its rounds: `an_injections_events_precede_the_reply_to_the_next_request`.

## The child field

Every core device event was written with `child` None. The protocol fills
it with the child of the event window on the way to the source: the source
itself when it is a child of the event window, the ancestor of the source
that is a child of the event window when the source is deeper, and None
when the source is the event window or not an inferior of it (as under a
grab elsewhere). The encoders cannot know it; the input writer can, from
the source window's ancestry it already walks to choose the event window,
and for a key from the pointer window's. It patches the record's bytes 16
to 20 after encoding, as it does the sequence. Ten purposes moved
(ButtonPress 8 and 9, ButtonRelease 5 and 6, KeyPress 5 and 6, KeyRelease
5 and 6, MotionNotify 15 and 16), the scenario reads 95 passed, and nothing
else changed. Red before the fix:
`a_core_events_child_is_the_event_windows_child_toward_the_source`.

## Propagation past the surface window

The owner's walk from the source window up stopped at its own toplevel,
the surface window, so a client that had selected a press on the root and
nothing on its windows heard nothing from a press in them, while a peer
that selected on the root did (the fan-out walks the registry's ancestry
to the root). The walk now goes on to the root through the connection's
own table, stopped by a do-not-propagate mask or a selector, as the
protocol has it; ButtonPress 7 and ButtonRelease 4 pass and the scenario
reads 97. What stays open on t220 is that the owner's walk and the
fan-out decide separately: a peer selecting on the toplevel should stop
the owner's own delivery on the root, and does not yet. Red before the
fix: `a_press_propagates_to_the_root_and_stops_at_do_not_propagate`.

## Wheel buttons are buttons

XTEST dropped a FakeInput press of button 4 to 7 as a wheel step the
injector had no way to carry, so a motion with button 4 held never carried
Button4Mask and never reached a Button4Motion selector (MotionNotify 6
and 7). To the core protocol a wheel button is a button: pressed and held
until released, with its own state bit and motion mask. The XTEST plan now
gives buttons 4 to 7 evdev codes of their own above the device space, and
the pointer mapper holds them like any button; a device's wheel is an axis
and never arrives that way. The scenario reads 99. MotionNotify 13 is the
suite's own: purposes 10 and 11 end unresolved with Button1 pressed and
never released, so 13 finds Button1Mask where it expects nothing held, on
Xvnc as on the host. Red before the fix:
`an_injected_wheel_button_is_held_like_any_button`.

## The protocol's crossings

The crossing model was one EnterNotify of detail Nonlinear on the window a
motion was reported on, and nothing at all when the pointer left a
client's windows: the input writer compared the window it had last
reported on with the one it was reporting on now, and a motion over the
bare root went to the focus or nowhere. The writer now tracks the window
the pointer is in, this table's view (the deepest window under the
pointer, the root when the point is outside the surface window), and on a
change generates the protocol's crossings from the two windows' ancestries:
`to` an inferior of `from` (leave `from` as Inferior, enter the windows
between as Virtual, enter `to` as Ancestor), `to` an ancestor of `from`
(leave `from` as Ancestor, leave the windows between as Virtual, enter `to`
as Inferior), or through the nearest common ancestor, which hears nothing
(Nonlinear at the ends, NonlinearVirtual between); every leave precedes
every enter, each carries the child toward the pointer and coordinates in
its own window, and a KeymapNotify follows each written EnterNotify. A
pointer injection over no toplevel goes to the last toplevel's client, so
that client sees the pointer leave to the root. Eleven purposes moved
(EnterNotify 4, 7 to 9, 13; LeaveNotify 4, 5, 8 to 10, 15) and the
scenario reads 110, then 112 with three more: a window destroyed under
the pointer leaves it in the root for the next crossing (EnterNotify 3), a
peer that selected only crossings on the owner's window is told of the
motion so its writer generates them (KeymapNotify 3), and the crossing's
focus flag follows the focus projection, which the suite's EnterNotify 12
and LeaveNotify 14 still read as set after the focus was moved to another
window. What stays with t211: those two, a move between two clients'
windows, where the registry routes nothing to the client the pointer left;
the crossings a map, unmap or reparent under the pointer owes; and the
visibility purposes. Red before the fix:
`a_pointer_move_generates_the_protocols_crossings`.

## The reply side of the same race

XMapWindow 6 read FAIL once under the selected-core gate while a build ran
beside it: the MapRequest routed to the redirecting second client was
written after the reply to that client's XSync, and the client found
nothing pending. The protocol writer and the request loop are two threads
of one connection with nothing between them. The connection now takes a
mark of what the registry has queued for it when it reads a request and,
before writing that request's outputs, waits (bounded at a quarter second,
a stalled peer being its own failure) until its protocol writer has drained
to the mark: a watermark the registry's sender raises as it queues and the
writer as it finishes with each event, through a guard dropped on every
way out of its iteration. Two connections' requests are still dispatched
in parallel, so an event a peer's request queues after this connection
read its own is legitimately either side of the reply; the reference
serialises requests and never sees that half.

## Visibility from occlusion

VisibilityNotify was Unobscured on every map and never changed. The window
table now computes each window's visibility as the protocol reports it,
from the viewable siblings stacked above it and above each of its
ancestors, each clipped to its own ancestors, by rectangle subtraction:
nothing left is FullyObscured, everything left Unobscured, the rest
PartiallyObscured. InputOnly windows neither obscure nor report. The map
reports the computed state (a window mapped under a cover is obscured from
its first report), and every window request reports, after its own
events, what it changed for the windows some client selected
VisibilityChange on; the runtime keeps what each was last reported with.

The first cut computed every viewable window of the namespace on every
window request, and the suite showed why that is wrong: by the EnterNotify
case it holds seven hundred viewable windows from the purposes before, the
pass was quadratic at seventy milliseconds a call, twice a request, and
EnterNotify 9 starved its per-test budget (NORESULT). The pass now takes
the windows of interest as candidates, noted from the event masks the
dispatcher sees, with the stacking index built once per call. Four
purposes moved (VisibilityNotify 2, 7 to 9) and the scenario reads 116.
VisibilityNotify 3 stays: a hierarchy window mapped under its unmapped
parent gets no report of its own when the parent's map makes it viewable.
Red before the fix: `visibility_follows_what_covers_a_window`.

## Crossings from a hierarchy change

A window unmapped, mapped, destroyed, reparented, configured or restacked
under the pointer changes the window the pointer is in with no motion to
carry the news, and the writers' crossing model rides on motion. After
such a request the connection takes the pointer's position and the
surface now under it, under the request's own runtime lock, and once the
request's outputs are out routes them again through the registry on its
own thread, as a motion of no distance from the seat and device the
pointer last arrived on: each writer re-derives the window the pointer is
in and writes the crossings from where it was, and a motion that moved
nothing is written to nobody as MotionNotify. Routed on the caller's
thread rather than the broker's queue, the event is in every writer's
queue when the call returns, and the connection waits for its own to
drain before it answers another request, as after an injection.
EnterNotify 1 and LeaveNotify 1 pass and the scenario reads 118. Red
before the fix: `unmapping_the_window_under_the_pointer_crosses_to_the_one_beneath`.

### What the hierarchy replay covers

Source review at `50bb776f4`, 2026-12-23, for [t211](#t211-history-moved-from-the-task-queue-2026-10-13).
The replay above needs a surface under the point. In the X connection
dispatcher, `client_placed_toplevel_at` returns none when no client
toplevel is hit or when Engine owns placement. The XTS host lets
clients place toplevels. Its passing crossings between windows leave
the transition to empty space untested.

In Session, `application_cursor_phase.rs` checks the stationary pointer
against presented layers. A new `PointerCursorContext` reaches the X
registry, which updates cursor state and returns before input delivery.
Hierarchy changes can also invalidate that cursor inside the authority.
Neither action delivers a crossing. A child can disappear under the
pointer without changing Session's target surface.

Keep the no-toplevel case open. This review found no client trace or
live reproduction of a missed crossing with Engine placement. Check
that case separately if a client needs it. A useful control unmaps the
child under a stationary pointer and checks for unmap, leave and enter
in order without a motion event. Keep cursor queries free of input effects.

## The flags byte, the peer's leave and the remapped subtree

EnterNotify 12 and LeaveNotify 14 read "Focus set to 1, expected 0" after
the focus was moved to the event window's sibling, and the wire tests
that mirrored the sequence, through injected motion and through
WarpPointer, both passed. There is no X protocol tracer on the machine,
so a byte-stream proxy between the suite and a fresh host recorded the
run: the host wrote the second enter with a flags byte of 1. The
protocol's encoding is 0x01 focus and 0x02 same-screen; the encoder had
them swapped, so every crossing on the same screen read as one with the
focus, and the first half of each purpose passed only because both bits
were set. The wire tests asserted the swapped bit too. The proxy and its
parser are `xproxy.py` and `xparse.py` beside the job's `trace_case.sh`.

LeaveNotify 2 selects LeaveWindow on a window from a second client after
the pointer is inside it. That client's crossing writer had nothing to
leave: its table knew the window by id alone, without geometry, and had
sent the pointer nowhere. A selection on an unregistered window now
records the window's parent and geometry from the runtime, and a
selection of crossings or motion seeds the table's pointer window from
the runtime's pointer position when the table has not observed the
pointer. The runtime is read before the selection lock is taken: the
input writer holds the input authority while it takes the selections,
and the runtime's pointer query takes the authority, so the first cut
deadlocked the wire suite (a t228 shape, found by the suite's own
sixty-second notice).
The registration's second cut caught the root: an observer that selects
on the root's substructure had the root registered with a parent of
None, and the session's departure witness lost its second round's key
to a rejected route (the authority suites never select on the root).
The runtime reports no parent for the root, and a window without one is
not registered; a wire test now selects on the root and reads its key.

VisibilityNotify 3 unmaps and remaps every child of the guardian and
expects a VisibilityNotify before an Expose on every window below. The
map reported the mapped window alone, and the occlusion pass could not
stand in: a window forgotten at its unmap reads as Unobscured again on
its remap, which is no change. After a map that makes the window
viewable the dispatcher walks its mapped inferiors top-down and reports
each that is not InputOnly, recording the occlusion so the pass after
the request does not report it twice.

Each purpose was run alone against a fresh host before the scenario
rerun; the scenario reads 122 passed, 73 declared. Red
before the fixes: the flags assertions in the crossing tests,
`a_peer_that_selects_leave_while_the_pointer_is_inside_is_told_of_the_leave`
and `remapping_a_window_reports_visibility_and_exposure_on_its_viewable_inferiors`.

## The passive grab from the root down

ButtonPress 2 sets a passive grab on Button1 on a window, its child and
the child's child, warps the pointer into the innermost, presses, and
expects the outermost window's EnterNotify with mode NotifyGrab and none
on the two below: "the X server activates a passive grab for the first
ancestor of the source window, searching from the root window down",
and the activation is a warp as far as the crossing events tell it. The
authority took the first matching grab in GrabButton order whatever its
window, and its activation crossed nothing.

The search needs the source window, which the registry did not know:
each connection's writer resolves the window under the pointer from its
own table, and the registry routes to surfaces. The surface owner's
writer now records the window it resolved in the input authority, and
the press path walks that window's ancestry through the registry's
parent map, root down, to the first window with a matching grab; a
press with no such ancestor activates the implicit grab as before. The
walk happens before the authority is held, since the parent map is its
own lock.

The crossing rides on the routed event: the delivery marks a press
that activated a passive grab on another window than the pointer's
with the grab window and NotifyGrab, and a release that ended one with
NotifyUngrab, and the writer crosses from the window it last sent the
pointer to into the grab window and back, with that mode, where it
would otherwise cross on the pointer window's own moves. The scenario
reads 123 passed, 72 declared. Red before the fix:
`a_press_activates_the_ancestor_most_passive_grab_with_grab_crossings`.

What the seam left, GrabPointer's own crossings, landed the same day:
after a GrabPointer that took the grab, or an UngrabPointer that ended
one, the request path replays the pointer's position with the crossing
the grab owes, NotifyGrab into the grab window and NotifyUngrab back to
the pointer's window, through the registry's pending grab crossing that
the replayed motion carries to the recipient and, unconfined for that
one motion, to every peer selecting crossings on the path; it is routed
and drained before the request's outputs, so the crossings precede the
grab's reply as the reference has them. The wire guards are
`a_pointer_grab_crosses_into_the_grab_window_and_back_when_it_ends` and
`a_peer_selecting_on_the_grab_window_is_told_of_the_grab_crossing`, red
on master 97a6b6f6.

## The implicit grab's client

The authority activated the implicit pointer grab on every press, for
the surface's owner, with a mask of every event, and the fan-out to
selecting peers went on under it: a peer that selected ButtonRelease
but not ButtonPress on the owner's window was told of the release. The
reference activates the implicit grab only when a ButtonPress was
delivered, for the client it was delivered to (the last one tried at
the window: the window's own client first, then the other clients,
oldest last), with that client's selection on the event window as the
grab's mask and OwnerGrabButton as its owner_events, and while it
lasts TryClientEvents refuses every other client (t230).

The press path now finds the first window up from the source window
with a ButtonPress selection in the registry's subscriptions, takes the
oldest client other than the surface's own there, or the surface's own
when no other selected, and hands the authority an implicit grab with
that client, window and mask. A press nobody selected activates no
grab in the reference; here the surface's own client holds one, marked
undelivered, because the Engine's route lease for the click is held by
the grab until the release or an explicit grab replaces it (the
explicit-grab lifecycle test reads `replaces: Some(click)` from it), and
such a grab confines nothing, so the release routes by position as
before, which is what the multi-client release purposes of the events
scenario press with. The fan-out is confined by the grab that was
active before the event when it is explicit or a delivered implicit
one, so the press that activates a grab still reaches every client that
selected it, and nothing after it reaches a client that is not the
grab's. The surface's own client keeps the surface window as its grab
window with owner events, so its writer resolves and propagates from
the surface as for every routed event; a peer is routed to the window
the press reached. XI2 selections do not yet count as deliveries. The scenario reads 123 passed, 72
declared, unchanged. Red before the fix:
`the_implicit_grab_belongs_to_the_client_the_press_was_delivered_to`, and the
fan-out test's release assertion, which had encoded the wrong behaviour.

## The input writer's drain, for every connection

The injecting connection waited for its own input writer before
reading its next request, and every connection waited for its protocol
writer; a connection that did not inject still had nothing ordering
its input writer against its replies. A peer that selected motion on
the owner's window is told of the owner's injection through the
fan-out, on the routing thread, before the owner's own writer has
drained; if the peer's barrier is read in that window its reply could
go out ahead of the MotionNotify. The same holds for physical input on
any client's writer.

The request thread now takes the input watermark's mark beside the
protocol watermark's when it reads a request, and before the outputs
are written waits, bounded at a quarter second, for the input writer
to drain what was queued before the read. The injector's own wait
stays, and covers the keyboard readiness the writer owns. That alone
was not enough: the registry routed the recipient's own copy first and
the peers' after, so the recipient's writer could drain, and the
injection return, before a peer's copy was queued, and the peer's
barrier read in that window took its mark too early. The peers' copies
are now queued before the recipient's own. The socket guard
`a_peers_reply_follows_the_event_fanned_out_before_its_request` has the
injector sync before the peer's barrier goes out, as the suite's clients
do, and holds the order twenty times over; a peer's barrier sent before
the injector's sync races the injection itself, which no server orders,
and that is the parallel dispatch the row still names. What remains of the row is the parallel
dispatch of two connections' requests, where an event a peer's request
queues after this connection read its own is legitimately either side
of the reply.

## The ordering contract t229 closes on

The contract: an event queued for a connection before one of its
requests is read is on the wire before that request's reply, on both of
the connection's writers, for every connection. Its parts and where
they live:

- The injecting connection does not read its next request until its own
  input writer has drained everything routed to it, through the
  per-client input watermark (`X11InputWatermark`, raised by the
  registry's `route_input` and lowered by the writer), bounded at one
  second: `connection/xtest.rs` (`await_drain`), merged as add24421.
  Guard: `an_injections_events_precede_the_reply_to_the_next_request`.
- Every connection's request thread takes the protocol watermark's mark
  (`X11ProtocolWatermark`) when it reads a request and waits, bounded at
  a quarter second, before the outputs are written: `connection/dispatch.rs`,
  merged as 63cf47e8. Guards: `x11_socket/tests/protocol_watermark.rs`
  and `an_event_routed_before_a_request_precedes_its_reply`.
- Every connection's request thread takes the input watermark's mark
  beside it and waits the same way, and the registry queues peers'
  copies before the recipient's own (`registry/delivery.rs`), merged as
  48d2f54c. Guard: `a_peers_reply_follows_the_event_fanned_out_before_its_request`,
  which holds the order twenty times over once the injector has synced.

What the row still named after that, two connections' requests dispatched
in parallel so that an event a peer's request queues after this
connection read its own may land either side of the reply, is the
reference server's behaviour too: no server orders a request against an
event that did not exist when the request was read. The three purposes
the events gate had read out of order under load (ButtonPress 5 and 10,
ButtonRelease 7) have not recurred across the day's runs
(`.artifacts/xts-events/run-drain2`, `run-implicit`, `run-grabwindow`,
`run-grabcross`, each 123 passed, 72 declared, and the gated runs on
4629cca8, 17c0adf2, b6fc3365). The row closes on 2026-09-25 without a
further ordering change.

## One propagation walk for every recipient of a button

The owner's writer walked its own table from the pointer window up and
delivered at its nearest selecting window; the fan-out walked the
registry's subscriptions from the surface window up and told the peers
selecting at the first window it found. Two walks, two answers: a peer
selecting ButtonPress on the child under the pointer while the owner
selected it on the toplevel was never reached by the fan-out, which
started above the child, and the owner was told at the toplevel where
the reference stops the press at the child.

The registry now decides the propagated-to window once per button
event, from the pointer window the owner's writer resolved for the last
motion up to the first window any client selected the button on. The
owner's route carries it as the propagation stop and the writer
delivers only where its own selection is that window or nearer; the
fan-out starts from the same source window. A grab that moved the
writer's base off the surface decides delivery by its own rule and
carries no stop.

The limits, stated rather than hidden. A motion keeps each writer's
own walk from the surface: the pointer window the registry knows is the
one the owner's writer resolved for the previous event, and a motion is
what changes it, so a stop decided for a motion from that window stopped
the owner's first motion into a child at the parent (the border
guard `border_pointer_events_use_the_same_interior_as_pixels` read
that). A table's do-not-propagate mask is per connection and not in the
registry, so a peer's do-not-propagate below the owner's selection does
not stop the owner. A press routed before the motion that moved the
pointer was resolved carries a stop from higher up, or off the path: the
owner's writer keeps a selection of its own that is nearer, and ignores
a stop off the path, while a peer nearer than that start is missed for
that press. XI2 selections are not among the subscriptions the stop is
decided from. Guards:
`a_peers_nearer_selection_stops_the_owners_delivery_farther_up` (red on
0bc1d4f0: the peer's press never arrived) and
`selectors_on_the_same_window_are_all_told_there`.

## The windows scenario, in the authority's area

The pane ran Xlib4 and Xlib5 (408 purposes) the same way and handed over
the classes in this area. Read against Xvnc, the host-only rows were:
the redirect and border-width families above (t198, t221); a zero width
or height accepted where the reference answers BadValue, and a sibling
refusal that read BadWindow where the protocol says BadMatch (t222,
t223); ConfigureWindow on the root answered BadWindow instead of doing
nothing, an unknown window with a zero size answered BadValue before
BadWindow, an InputOutput child of an InputOnly parent was created, an
InputOnly window reported depth 24, and the attribute reply's
backing-planes read 0 where the default is all ones (t224); DeleteProperty,
SetSelectionOwner and ConvertSelection accepted atoms the table did not
know, ConvertSelection accepted a requestor that named no window, a
SetSelectionOwner earlier than the last change took the selection, and
RotateProperties moved values the other way round from Xorg (t225); and a
selection taken from one connection with another client's window
survived that connection's departure, because ownership was cleared by
window rather than by the client that took it (t226). After those the
host passes 214 of the scenario's purposes where Xvnc passes 277; what
remained in this area was border geometry and the pane's attribute, gravity
and pixel work. The [paired border acceptance](nwse35zs-window-borders-separate-outer-geometry-from-drawable-origins.md)
records t214/t227's interior origins, raster clipping, matching input coordinates
and the windows scenario at 244 passed, 60 declared. Border painting remains
outside the compatibility contract.

## Event-section acceptance on 2026-09-25

The fresh device-hidden gate on signed, clean
`9ee301e74ef22a065dcb112dc1873c7e458dfec4` started and completed all 195 event
purposes: 123 passed and 72 matched their declared outcomes (43 NOTINUSE,
22 UNSUPPORTED, four UNTESTED, two UNRESOLVED and one FAIL). All 44 XTEST
profile checks also passed. Layout passed, the source identity stayed unchanged,
and the harness collected all 83 tracked XTEST descendants. The wrapper hid
DRM/input devices, runtime sockets and inherited live-session variables.

The retained Xvnc journal has 121 passes. Comparing it with the new host journal
finds only ButtonPress 10 and LeaveNotify 2 different: both pass on the host and
fail on Xvnc. No reference pass fails only on the host. The declarations remain
explicit suite/reference limitations, not 195 claimed passes. This reran the
host; it did not rerun Xvnc or exercise physical input.

Exact reports, both journals, their comparison and hashes, the source archive
and invocation records are checksummed in
`~/.local/state/sophia/development-evidence/todo-closure-9ee301e7`.
The original report is
`/home/niltempus/dev/sophia/.artifacts/todo-closure-9ee301e7-57kctrdv/events/report.json`.
The earlier `31b53195` gate retains its own identity and is not substituted for
this result.

This satisfies t196's event-section comparison and declaration exit. The
separately described hierarchy case in t211 and private-key/propagation gaps
in t220 still require their own production controls; the current XTS scenario
does not expose them. t228's unidentified original hang is not closed by this
run either. No install, reload or live-session change accompanied acceptance.

## Historical implementation checkpoint

The repairs are on `xts-events/t196` with wire tests that were red on the
tree before them, and the scenario is declared: `xts_expected_events.json`
(123 passed, 72 declared after the selection-by-direction, KeymapNotify,
subwindow, propagation, wheel-button, crossing, visibility,
hierarchy-crossing, focus-flag and passive-grab reruns; 60 and 135 at the section's first declaration) from `xts_reasons_events.json`,
every authority row naming its task, run under the gate with
`--xts-admit-xtest=yes`. Each seam that lands re-declares it.

## t211 history moved from the task queue (2026-10-13)

Retained verbatim from the task description; dates and remaining-work claims
below describe that record, not a new validation run. Task state stays in
[the queue](../../../todo.md).

Report visibility from occlusion and crossing and keymap events from hierarchy changes: VisibilityNotify is Unobscured on map and never changes when a sibling covers or uncovers the window (XTS VisibilityNotify 2-3, 7-9); unmapping, mapping or reparenting a window under the pointer generates no EnterNotify or LeaveNotify (EnterNotify 1, 3; LeaveNotify 1), and no KeymapNotify followed an EnterNotify or FocusIn selected with KeymapState (KeymapNotify 1-3; done 2026-09-24 on both paths, the input writer's EnterNotify and the FocusIn of the focus records and of the protocol routing pass, carrying QueryKeymap's bitmap; the suite's KeymapNotify 1 binary segfaults on its own 'Missing %s event' report whenever an EnterNotify is the last event it reads, so on a quiet machine the purpose passes and is declared so; beside a full test suite it reads 'No events received' on four of its five warps, the t229 race). Done 2026-09-25 for pointer moves within a client's own windows and out to the root: the input writer generates the protocol's crossings from the pointer window's path (leaves up to the common ancestor, then enters down, with Ancestor, Virtual, Inferior, Nonlinear and NonlinearVirtual details, the child toward the pointer and coordinates in each window), a pointer injection over no toplevel goes to the last toplevel's client so it sees the pointer leave, and a KeymapNotify follows each written EnterNotify (EnterNotify 4, 7-9, 13 and LeaveNotify 4, 5, 8-10, 15 pass). The same day: a window destroyed under the pointer leaves it in the root for the next crossing, a peer selecting only crossings on the owner's window is told of the motion so its writer generates them, and the crossing's focus flag follows the focus projection (EnterNotify 3 and KeymapNotify 3 pass). The crossings from a hierarchy change under the pointer landed 2026-09-25: after a map, unmap, destroy, reparent, configure, circulate or subwindow request the connection routes the pointer's position again on its own thread, to the surface now under it, as a motion of no distance that every writer turns into the crossings it owes and no MotionNotify, and waits for its own writer to drain before the next reply (EnterNotify 1, LeaveNotify 1 pass). Later on 2026-09-25: the crossing flags byte was encoded with focus and same-screen swapped (0x01 is focus, 0x02 same-screen), so Xlib read every same-screen crossing as one with the focus (EnterNotify 12, LeaveNotify 14 pass); a client that selects a crossing on another client's window while the pointer is inside has its table register the window's parent and geometry and seed its pointer window from the runtime, so its writer can leave it (LeaveNotify 2 passes); and a map reports VisibilityNotify and Expose on every mapped inferior it makes viewable (VisibilityNotify 3 passes). What remains: a hierarchy change with the pointer over no client toplevel (nothing to route to). ButtonPress 2 (the passive grab from the root down and the NotifyGrab crossings its activation owes) is t220's. VisibilityNotify from occlusion landed 2026-09-25: the window table computes Unobscured, PartiallyObscured or FullyObscured for the windows some client selected VisibilityChange on (a stacking index built once per call; computing every viewable window was quadratic and starved the suite once it held seven hundred), the map reports the computed state, every window request reports what it changed after its own events, InputOnly windows neither obscure nor report (VisibilityNotify 2, 7-9 pass). Read the post-repair rerun in the note for the crossing purposes the warp repair already settled before scoping the seam.

## t220 history moved from the task queue (2026-10-13)

**December 24 update.** In `21f452ff3` a window's core button
do-not-propagate mask stops both owner and peer delivery and the
implicit grab search. Either client can change or clear it. Destroy
and reuse must drop the mask, including when a peer has a local
selection for that window. This does not establish general cleanup
of foreign table entries. The tests first settle motion so the owner
has resolved the source window. Retain the stale-pointer limitation.

On crunch `cargo xtask check` passed at `b097a794e`, including both
setter directions, both clear directions and all three XID reuse tests.

Keep t220 open for private key direction, motion propagation and XI2
selection in the implicit grab decision. Claude's separate XI2 probe
reported no peer delivery. Require a client trace before extending
the served XI2 behavior.

Retained verbatim from the task description; dates and remaining-work claims
below describe that record, not a new validation run. Task state stays in
[the queue](../../../todo.md).

Deliver core device events as the protocol routes them: every client that selected the event on the event window or an ancestor is told (done 2026-09-24: ButtonRelease 2-6, KeyPress 2-7, KeyRelease 2-7, MotionNotify 1 pass; and the same evening a press or key is selected by direction and one nobody selected on the path is no event at all, the implicit grab no longer standing in for the owner's own: ButtonPress 4 and 6, ButtonRelease 3, KeyPress 3, KeyRelease 3 pass; the private native key path still selects both directions by KeyPressMask, private_native_key_routing.rs selected_key_at); an event no client selected on the source window propagates to the nearest ancestor that did, stopped by do-not-propagate (done 2026-09-25 for a client's own windows up to the root: the owner's walk no longer stops at its surface window; ButtonPress 7 and ButtonRelease 4 pass; what remains is that the owner's walk and the fan-out to peers decide the propagation separately, so a peer selecting on the toplevel does not stop the owner's own delivery on the root); subwindow names the child of the event window on the way to the source (done 2026-09-25: the writer fills the child from the source's ancestry, for keys from the pointer's; ButtonPress 8-9, ButtonRelease 5-6, KeyPress 5-6, KeyRelease 5-6, MotionNotify 15-16 pass); and motion with a button held is reported to Button<n>Motion selectors (MotionNotify 3-9; done 2026-09-25 for the wheel buttons, which XTEST had dropped as wheel steps and now presses and holds as buttons with their own state bit: MotionNotify 6 and 7 pass, and 3-5, 8-9 already did); MotionNotify 13 is the suite's own (Button1 left pressed by its unresolved purposes 10 and 11, on Xvnc too); a key event now carries the pointer's root and window coordinates (KeyPress 1, KeyRelease 1 done 2026-09-24). The events gate read ButtonPress 5 FAIL once under load ('Expected ButtonPress event, got none') and PASS on the rerun, and ButtonPress 10 and ButtonRelease 7 the same way, each once, while a full test suite or another scenario ran beside the gate: the injected purposes are timing-sensitive under load, and the deterministic answer is this row's routing, not a wider allowance. Later on 2026-09-25: a press activates the passive grab of the first ancestor of the source window searching from the root down, over the ancestry of the window the surface owner's writer last put the pointer in (before, the first matching grab in GrabButton order took it, whatever its window), and the activation crosses the pointer to the grab window with mode NotifyGrab and the release back with NotifyUngrab, the routed event carrying the crossing to the writer (ButtonPress 2 passes). GrabPointer's activation and UngrabPointer's end landed 2026-09-25 as well: the request path replays the pointer's position with the crossing the grab owes, NotifyGrab into the grab window and NotifyUngrab back, routed before the request's reply and told to every client selecting crossings on the path, grab or no grab, as DoEnterLeaveEvents does (wire guards: a grab across sibling toplevels crosses out of the pointer's window and into the grab window and back on the ungrab, and a peer selecting EnterWindow on the grab window is told). The owner's walk and the peer fan-out deciding propagation separately landed 2026-09-25 as one decision for button events: the registry walks from the pointer window the owner's writer resolved for the last motion up to the first window any client selected the button on (its core subscriptions), the owner's route carries that window as the propagation stop, its writer delivers only where its own selection is that window or nearer, and the fan-out starts from the same source, so a peer's nearer selection stops the owner farther up and is reached at all (before, the fan-out walked from the surface). Limits, stated: a motion keeps each writer's own walk from the surface, the pointer window the registry knows being the one resolved for the previous event, which a motion changes; a table's do-not-propagate mask is per connection and not in the registry, so a peer's do-not-propagate below the owner's selection does not stop the owner; a press routed before its motion's pointer window was resolved carries a stop from higher up, which the owner's nearer selection overrides while a peer nearer than that start is missed for that press. What remains of the row: XI2 selections counting as deliveries for the implicit grab, the private key path's direction, motions in the shared decision, and the do-not-propagate masks shared across tables. Read the post-repair rerun in the note before scoping.

## t228 history moved from the task queue (2026-10-13)

On 2026-12-23 [t194](mtv31w4v-intermittent-full-suite-lifecycle-failures-retained-from-t194.md#t194)
absorbed the remaining obligation if the original hang recurs. The blocked
test remains unidentified.

Retained verbatim from the task description; dates and remaining-work claims
below describe that record, not a new validation run. Task state stays in
[the queue](../../../todo.md).

Name the x11_wire test that can hang: a full 'cargo test -p sophia-x-authority' on the pane's t199 branch (rebased on 34b78d63) had the x11_wire binary blocked for 22 minutes at under 1% CPU until killed, the quiet output naming no test; a rerun of all 495 tests finished in seconds, as did a second full suite. The likely shape is a routed-socket test waiting on a peer that never answers, the same family as t194's one-offs. Run the suite under a timeout with --test-threads=1 or per-test timing when it recurs, name the test, and give its wait a deadline that fails instead of parking. Seen again 2026-09-25 on xts-events/t229-protocol: a full 'cargo test -p sophia-x-authority --all-features' ran past its 1800-second budget; the rerun printing each binary, and each of the lib, x11_wire and authority binaries alone, passed in seconds, so the binary is still unnamed. And x11_socket::routing_tests::m3_acceptance::b_shared_hold (m3_acceptance_keyboard.rs:296) failed once in a full lib run on xts-events/t211-visibility and passed three times alone, 2026-09-25. Hunted 2026-09-25 through fourteen full iterations of every authority test binary under a deadline with a stack dump (/proc, no gdb): no hang; the day's three real parks were all wire tests reading a record that never came with no socket timeout (two of them new tests, one under a lock-order deadlock the input writer's authority-then-selections order exposed when a dispatcher read the runtime's pointer under the selection lock), named only by libtest's sixty-second notice. Done 2026-09-25: the wire record reader sets its twenty-second default on any socket that has no read timeout, so a wait ends in a panic naming the test and how much of the record arrived; what remains is naming the original full-suite hang if it recurs, now impossible to park. The core probe's set_pointer_mapping (little) case, which only sets a mapping and reads two MappingNotify events, timed out twice on 2026-09-25 (on the t228 hunt's tree and on b6fc3365), passing on every rerun; the probe's own bound names it, and the shape is a MappingNotify broadcast late under load, not a park.
