---
id: queue-13
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# Authority and lifecycle hardening

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-12-candidate-queue.md).



## t031

Stamp geometry, interaction, pointer-handoff, and WM-policy work queued across
an output-topology transition; revalidate it against typed authority epochs.

### Topology audit on 2026-12-24

Source review at `c2946c292`. The Session owner services controls on both
sides of the topology and WM phases. A pending control identifies the
client, transaction and surface. A surviving surface can keep all three
while its output geometry changes. The WM policy path waits for layout
and policy settlement. The hotplug path rebuilds the topology without
that same wait. Both paths advance the input epoch, reset focus handoffs
and cancel an active floating gesture.

The WM checks an output action against the output generation. For an
interaction it checks that the surface is still live. Cancellation removes
queued work from the same source. The open question is what happens to a
finished gesture or a delayed configure once the gesture is no longer
active. Trace the control from `sophia-session/src/session_control.rs`
through `live_session/owner_loop/physical_input_loop.rs` and
`live_session/wm/public_policy/requests.rs`.

Block the recipient, keep the surface alive and change its rectangle. Run
hotplug and WM policy changes separately. Cover queued begin, update and
end, a cancelled gesture, a delayed configure and a late acknowledgement.
Require either revalidation against the new geometry or explicit discard.
Check that a held pointer handoff cannot replay. Keep a stale output action
as the refusal control. Add an epoch only where a failing case shows the
existing checks are insufficient.

### Completed drag across output replacement on 2026-12-24

At `fb5a6d4e9`, a window survived the loss of its output. Its finished
drag was still queued. The next WM request named only the remaining
output and carried the old Begin at x=1288. Moving the original output
also left Begin, Update and End queued.

At `41b92a17a` the common work-area update compares the original
placement output’s bounds and generation before publishing the queue.
A change discards Begin and Update. End becomes Cancel in case policy
already received Begin. An existing Cancel survives. The other output’s
gesture stays intact even when the changed output held focus.

The two-output fixture supplies committed placements and captures the
outgoing cycle. It also replaces an output with unchanged bounds.
Removing the generation comparison broke that case. Seven focused tests
passed, as did 132 related tests with five ignored. Signed evidence on
Crunch is in `~/.local/state/t331/t031-queue.u4mgAufX`, manifest prefix
`6d1c02a22b19`.

The fixture enters at the common update. Exercise each owner path
separately for a delayed configure, late acknowledgement and pending
pointer handoff. The test supplies the transition and does not exercise
a physical hotplug or a running WM.

### Delayed configure and acknowledgement on 2026-12-24

At `d844f36ce` a probe supplied a rollback configure for the right
window to `SessionControlQueue` with dispatch held. It then allowed
dispatch after the work-area update. The queue sent the original x=1280
both when the right output remained and when only the 1280-wide left
output survived. A late acknowledgement for the first transaction did
not clear the second recovery on the same surface. The matching
acknowledgement did.

The probe supplied both recovery requests. It did not run the owner
loop or apply the command to a client. The queue alone cannot revalidate
the rectangle. Follow a staged resize through hotplug, expiration and
rollback before changing that queue. The WM policy path waits for
settlement, so exercise it separately. A discarded recovery must not
leave the owner waiting forever for its acknowledgement.

The signed probe on Crunch is `~/.local/state/t331/t031-configure.ptqyntf3`,
manifest prefix `4fde015166fa`. The original seven focused tests passed
again without the probe. The [combined workspace check](../investigations/faon4eja-native-component-ownership-audit-and-reusable-c-wire-boundary.md#output-status-on-december-24)
covered the queued gesture fix at the same revision.

### Expired resize before dispatch on 2026-12-24

At `1605eedc9`, a staged resize expired while dispatch was held. Releasing
the queue sent the rejected 180 × 180 rectangle at x=1290 and then the
committed 100 × 100 rectangle at x=1280. Removing the right output before
expiry made no difference.

At `25f99153e` the rollback withdraws the unsent configure for the same
client, transaction and surface. Only the committed rectangle goes out.
If dispatch already happened, the original acknowledgement still counts
against its own transaction. It cannot finish the rollback. The queue
accounts for withdrawn resizes separately when checking that it drained.

The regression test failed before the change. Both staging cases then
sent one rollback. The test supplies a proposal and a deadline, holds
dispatch and calls the common work-area update for the removal case.
The three focused groups passed 77, 17 and 10 tests with the ordinary
sources. Signed evidence on Crunch is in
`~/.local/state/t331/t031-staged.RLbnqTTj`, manifest prefix `01138a4b5938`.

A separate X socket test replayed both command sequences after the root
shrank from 2560 to 1280 pixels wide. The client’s `GetGeometry` saw each
command, including the rollback at x=1280, just outside the remaining
root. A supplied placement at x=40 moved the window back in both cases.
The test supplied that move. It did not observe the WM choosing it.
Signed evidence is in `~/.local/state/t331/t031-wire.HVcjWNE4`, manifest
prefix `cbafc9c5ff92`.

Formatting and the workspace check passed on `25f99153e` with 896
successful test summaries. The replacement child reported a connection
reset during the deliberate WM failure. Its parent passed. The signed
log is in `~/.local/state/t331/t031-rollback-gate.BroLZy6s`, manifest
prefix `994b153c2261`.

Keep t031 open. Trace the next WM placement after size recovery in the
running owner loop. Check that the surviving window returns to a live
output and that held pointer work cannot replay. Exercise hotplug and
policy changes separately. Neither probe exercised physical output loss.

### The next policy cycle after expiry on 2026-12-24

A Session fixture at `bbd9378be` staged a resize on the right output,
held dispatch, removed that output and expired the proposal. The reducer
returned `RejectedStale`. Only the recovery configure went out. Its
acknowledgement cleared the recovery and the control queue drained.
When the worker signalled readiness, Session issued a generation 4
cycle for the surviving output. The fixture supplied an outer placement
at x=120. Session committed that placement and queued the content
configure at x=122, replacing the recovery position at x=1282.

The first fixture used outer sizes for the content and unexpectedly
resized both windows. The second omitted the worker readiness event.
The corrected fixture included the two-pixel inset and readiness.
All five original output-loss tests passed after removing the overlay.
The signed bundle on Crunch is `~/.local/state/t331/t031-follow.XYU4r1zK`,
manifest prefix `4f67cc87a381`.

This exercises Session's policy and control methods with supplied
messages. It leaves two checks for a running owner and WM. Confirm that
the WM actually chooses a visible placement and that the handoff cannot
replay. No recovery message was discarded in this test.

### A click waiting for focus across seat changes on 2026-12-24

The original hotplug and policy paths cleared the pointer handoff.
The requested VT switch and forced seat release advanced the input
epoch and cleared the keyboard handoff alone. When the seat returned,
the rebuild skipped the reset because the epoch had already advanced.
A click held for focus has no lease yet. Revoking leases cannot cancel
that click.

With the target still present and focus applied before timeout, the
Session routing fixture delivered both button edges after the epoch
change. At `4be741912` the shared epoch transition drops that handoff.
With no change of epoch the same click still produces one press and
one release. This leaves t390's treatment of a press already delivered
to an application unchanged. The test observes the routing queue and
does not switch a real seat.

At `24e831593` an in-flight reply to the start of a drag stages when
bounds stay the same. Moving the output without changing its identity
advances the scene and makes the same reply stale. A separate test
fills the policy queue. A refused update preserves the old scene and
output facts. The test makes room for one cause and retries successfully.
It does not establish whether the rollback caller retries a refused
work-area update when reservations change during quarantine.

The combined focused run passed 71 tests with 10 ignored. Signed evidence
on Crunch is in `~/.local/state/t331/t031-handoff.2y5408Jv`, manifest prefix
`f8f064ad8972`. The running WM's choice of replacement placement and
the rollback caller's handling of a full queue remain open.

Formatting and the workspace check passed on `4895b7ab1` without a
retry. The log includes 896 successful result summaries and a nested
`selected_transport_child` failure after a connection reset. Its parent
deliberately interrupts a WM replacement and passed its cleanup checks.
The signed log is in `~/.local/state/t331/t031-seat-gate.4GkB71Im` on
Crunch, manifest prefix `7e39f0a0e1ba`.

### Placement and retry after queue pressure on 2026-12-24

At `ac174e802` the protected Hagia executable from the installed
`niltempus-e0c40c629c30d0563944` release proposed a resize for two
occupied outputs in a private Session fixture. With dispatch held,
the right output disappeared and the resize expired. Recovery sent
the old content rectangle at x=1281. The same WM process placed both
windows on the surviving 1280 × 720 output in its next request.
Session committed the displaced window at (641, 1), size 638 × 718.

The first fixture expected a new queue entry while a relayout was
already in flight. The second observed placement but lacked the
retained admission and buffer history needed to settle. The third
supplied that history, the timeout, acknowledgements and matching
content. All seven original tests passed afterwards. The test ran
the actual WM and Session methods with simulated outputs. It did
not run the complete hotplug loop or observe native retirement.

A full queue exposed a separate loss. Session remembered a new
shell reservation before applying it. On the next pass the claim
looked unchanged, so a refusal could leave the old work area in
place indefinitely. Rollback also ignored a refused update.
At `354996072` the refusal remains pending. A moved-output test
then exposed a second problem. Retrying with the WM's old bounds
returned `Duplicate` after space became available. At `af131430a`
the owner passes the current bounds. The same test now observes
refusal while full and admission after one slot opens. The eight
output-loss tests passed. The tests make room directly and do not
force saturation inside a running topology rollback.

Signed evidence under `~/.local/state/t331/` on Crunch includes
`t031-actual.Bww9gxMN` (manifest prefix `7b0b62c86243`) and
`t031-retry.Qp0NvNsn` (`309f058ef142`). The remaining integration
check is to drive hotplug and WM-initiated rollback separately through
the running owner with pending work. Verify the final placement, the
applied reservation and that focus handoff does not replay.

The isolated workspace check on `e882f835b` passed with 896 successful
test summaries. The deliberately interrupted replacement child logged
a connection reset and its parent passed. The signed log is in
`~/.local/state/t331/t031-older-gate.A9kNSjun` on Crunch, manifest
prefix `06c178b5ffc6`.

### Running owner on a virtual connector change on 2026-12-24

Bean built the release binaries from `b61df350d`. One private guest on
Crunch ran Session, a protected generic WM and a 400 × 300 X client.
The WM fixture selected the last output on each cycle. The two virtual
outputs each measured 1280 × 800. The client saw x=1284 before removal,
x=4 on the survivor and x=1284 after return, with y=4 throughout.
The WM explicitly moved it back on return. Session committed both changes
and re-enabled input after each settled.

The one-return verifier passed with two DRM hotplug events. The placement
checker rejected six omissions of client coordinates or settlement records.
Signed evidence on Crunch is in
`~/.local/state/t331/t031-bean.y5NxYXK7` (manifest prefix `ec4c128a8b1a`).
The first image had a logging error and was replaced before the only boot.

This covers ordinary placement in the running owner. Still exercise
hotplug under queue pressure and a WM-initiated rollback with a pending
reservation and held pointer handoff. Neither physical cables nor a
particular desktop WM were part of this check.

## t032

On 2026-12-24 the input receipt path remained the testable question at
`63632cfcb`. Stop receipt consumption, fill the configured recovery capacity
and account for every producer. Show that admitted tickets and queued
terminal receipts stop growing at the bound. Resume consumption and require
exactly one terminal outcome per admission, zero discards and all credit
returned. A control that drops one receipt must fail the evidence check.

The [stalled reader check](../investigations/jxcqbd04-audit-remaining-topology-and-delivery-obligations-before-architecture-acceptance.md#stalled-input-receipts-on-2026-12-24-t032)
exercises the ledger and receipt channel, including the rejection race
fixed at `1088e72ab`. Session's routed input path relies on its ticket
limit. The channel itself has no capacity limit.

The [delivery audit](../investigations/jxcqbd04-audit-remaining-topology-and-delivery-obligations-before-architecture-acceptance.md)
traced the page-flip reader's retained batch. Commit `5e717c73d` (t330)
added the bounded route-lease outbox. The historical broker and
configuration entries have no identified current drop site. Reopen those
questions on a named path with a reproducible loss.


## t033

[Integrated and verified](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#protected-role-admission-on-2026-12-24)
at `8e1ec957d`. Every role checks the supervisor's declared domain role.
The endpoint no longer accepts a supervised PID by itself.

On 2026-12-24 the owner chose to require a protection domain at admission
as well as launch for the window manager, output policy and lock provider.
A host without Bubblewrap must refuse these launches. A supervised PID
alone cannot authorize a connection.

Carry the supervisor's protection evidence through assignment and transport.
Check that a missing domain or a domain for another role leaves the endpoint
unarmed. Verify correct-role admission, replacement and recycled PID refusal
through the same production path. Keep the blind roles' disclosure rules.


## t034

Bind lock and future security-authority takeover to the existing input epoch
barrier.

This owns the secure contract, not a lock-screen UI project. Required exit:
explicit privileged admission and trusted unlock authority, complete output
coverage across topology changes, revoked old input/focus, and fail-closed
provider loss/replacement. Controls must prove ordinary content cannot claim
locked state or receive unlock input, and stale completion cannot unlock a new
epoch. Worker exit or a full-screen shell image is not proof of a secure lock.

The implementation plan and its tasks t291–t297 are in
[the lock plan](8jcykhdc-secure-session-lock-authority-and-lock-provider-role.md).
t034 closed on 2026-10-07. The lock plan records how this exit was checked
and what stays open: t297's physical acceptance and t306's locked hotplug
failure.

## t157

The [t124 investigation](../investigations/4m65c17q-primary-selection-does-not-reach-another-client-from-xterm.md)
needed temporary XTEST probes to find the destination of a click under
Hagia. Under explicit `--verbose`, show the pointer origin, global
position, Engine hit surface and local position or miss and fallback,
and final recipient for each routed pointer event. Verify both injected
and physical routing paths. Use only positions and routing identifiers,
with no window content or typed text. Keep the detail out of retained
evidence and normal logs. Check the quiet and verbose modes separately.

The [route logging checks](../investigations/4m65c17q-primary-selection-does-not-reach-another-client-from-xterm.md#pointer-routing-under-verbose-logging-on-2026-12-24)
cover both routes and the console filter when `RUST_LOG=debug` is set.

## t410

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. Losing the notice shuts
its socket down, so a copy held by a forked child cannot hide it (8657d9e35); the test with such a copy passes. No
late commit was ever seen in a real session, before or after.

Session shows an operator notice and commits an approved command only
while that notice is on screen. The presenter told the commit check that
the notice was gone by dropping a Unix socket. A dropped socket closes
only when every copy of its descriptor is closed. A child that another
thread has forked and not yet exec'd holds a copy, so for that interval
the check does not see the loss.

One Session test failed once in this way and passed on the next run. A
standalone program with four threads launching processes missed the
close in 33163 of 35012 drops, and in none of 34873 with an explicit
shutdown first. That measures the mechanism under far heavier launching
than real use. No late commit has been observed in a session.

Shut the socket down when the installed notice is dropped, so the loss
is signalled whatever copies exist. Keep a test in which another process
holds a copy of the watch descriptor.

## t411

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. A rollback over two
cards settles on the last card (5f2c808cc), with a test that reports card by card. The two-card guests of t031 then
went on after the rollback. Never shown on real cards.

A guest with two cards ended its session during an output rollback with
"output rollback observation violated transaction order". Rollback
proceeds card by card. After each card Session asked the transaction
whether every applied head was back, and treated the correct answer for
a card that is not the last one as a violated order. A rollback over one
card is unaffected, because its heads arrive together. The apply path
already accepts both answers.

Accept each card's report during rollback and settle on the last one. A
last report that does not settle stays an error. Keep a Session test
that rolls back two cards one at a time; the existing tests pass every
head at once and do not reach this.

## t412

The X authority advertises the private `SOPHIA-PRESENT` request to every
client. Its response names only the pixmap, and its ticket is taken
before the runtime lock. A later draw can therefore patch a buffer that
Session has dropped, which ends the session. [t018](queue-06-4-exercise-real-development-workflows.md#t018)
made the next draw carry such a buffer whole, but a second connection
drawing to the same window can still arrive in the wrong order.

No client outside Sophia's own tests and proof commands was found
sending the request. Stop advertising and accepting it in live sessions.
Keep it available to the tests and proof commands that use it.

Result: done in `cbaf50d08`, merged in `254c482c2`. A server offers and
accepts the request only when its configuration asks for it, and live
sessions do not ask. The new wire test
`only_a_server_that_asks_for_the_private_present_request_offers_or_accepts_it`
covers both ways, and the core conformance profile, which no longer
expects the extension, passed 164 of 164. `9795ddf90` stops
`x-authority-present-pixmap-smoke` from waiting forever for an event the
server no longer sends. The full check passed on `cbaf50d08` (10579
passed, 0 failed, 290 ignored).

`live-session-composition-smoke` no longer hangs, but still exits 1 with
`AuthorityBatchNotCommitted`. That fault is older than this change. The
command was [retired](../investigations/c7mq4zsd-what-can-leave-the-session-crate-and-what-should-be-split.md#t372)
on 2026-12-26.

## t413

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. A window already drawn
at its new size moves when the layout commits (0f1b977ce); the in-process test with two windows failed before the fix.
The guest symptom itself was never repeated on purpose.

A guest run that unplugged an output left one of two windows at its old
place for the remaining 38 seconds. The composed frame held one window's
pixels where a passing run held two, and a click at the window's new
place found no target.

By reading: when a relayout resizes two windows, the layout waits for
both. The first window's new-size pixels are committed against the old
layout while it waits. When the second answers and the layout commits,
Engine declines to move the first window because its size also changed,
and waits for pixels that have already arrived. The window stays where
it was until it draws again. Nothing in this depends on an output
change. It has not been reproduced in a test, and timing decides it.

Reproduce it in process first: two windows, their answers in separate
batches, the second draw withheld. Then place the window when the layout
commits.

## t414

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. The race was reproduced
(the test's server died of SIGPIPE after an early descriptor) and fixed in the C SDK, pinned since d121dd085; the test
passed in the full check.

`tools/check_shell_c_wire.sh` failed a full check on an unloaded host at
`portal_handoff_test.c:773` in the vendored C SDK: the forked scripted
server did not exit cleanly. Every Rust test in that run passed, and the
steps after the script did not run. Two older logs show the same
assertion on other commits, and other runs pass.

By reading, not yet reproduced: in the early-descriptor case the test's
server sends a descriptor and then writes its reply. The library refuses
the early descriptor, as the test intends, and the test closes the
stream. A close that lands before the server's write kills the server
with SIGPIPE. The library is correct; the test's server is what dies.

Reproduce it first, with the child's wait status captured. Then let the
server tolerate a closed stream in that one case and keep every other
case strict. The fix belongs in the C SDK and reaches Sophia with a pin
move.

The fix is C SDK `97b45e0`, pinned since `d121dd085` (2026-12-25).

## t415

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. A version reset ends
the login verdict until a new attach commits (814d73b64), with tests for both. By reading, the old state was never
reachable.

`docs/sophia-9p-profile.md` says `Tversion` "notifies the admission owner
to invalidate attempts and verdicts". `RoleAuthentication::reset` releases
the current conversation and resets the authentication state, but keeps
`admitted`, the verdict of the last committed attach. `check_admitted`
then still returns it while the authority authorizes it.

By reading, this is not reachable today: the check runs for operations
on fids, `Tversion` frees every fid, and a new fid needs an attach, which
qualifies a fresh verdict and replaces the kept one. No caller was found
that consults the verdict without a fid. That was read in three files and
is not shown by a test.

The Darwin launch binding (t378) clears the verdict on reset under its
own platform condition, so the platforms now differ. Clear it on reset
everywhere. Keep a test in which a check after reset is refused until a
new attach commits, and one showing the transport's pinned principal and
custody survive the reset.

## t416

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. A rolled-back output
change schedules a repaint (55cd18cb2). The guest at 0f1b977ce, without it, got no click after the rollback; the guest
at 55cd18cb2 did. Virtual cards and injected input only.

With [t411](#t411) a rollback across two cards completes and the session
goes on. In the guest the next click then ended as
`button_suppressed reason=no_target`, and no frame was presented until
shutdown 28 seconds later.

By reading: the rolled-back transition rebinds the native topology, which
replaces the input projections with empty layers. Only a retired native
frame fills them again. A rollback is a blocking modeset and retires no
flip, the work areas end up unchanged so no relayout is asked for, and
this arm schedules no repaint. Input is reported enabled while Session
does not know what is on screen. The hotplug path schedules a repaint in
the same situation, with a comment giving this reason.

Schedule the same repaint after the scene is reconfigured. The owner loop
has no device-free driver, so the arm is covered by a source check, as
the neighbouring phases are; tests can show the mechanism, and only a
guest rerun of the t031 rollback scenario shows the cure.

## t417

**Merged into t452 on 2026-12-27.** The same fault in the same test.

`a_second_issuer_cannot_revoke_the_first_or_take_supervised_capacity`
failed once in a Session suite run and passed in the reruns. From the
log: its first child sent two issue requests at once and, after 0.91
seconds, received a complete, valid reply from Session's provisioning
service with no numeric `grant`. The other children then timed out
waiting for it. The test does not print the reply, so its status is not
known.

The change under test touched no grant, launch or authentication code,
and the test file is unchanged on master. A product race is not ruled
out. Print the whole reply in that assertion, repeat under load until it
recurs, then decide whether the fault is in the test or in provisioning.

## t418

A RENDER FillRectangles, a core rectangle or span fill, or a ClearArea on
a pixel background whose rectangles all lie outside the drawable is
answered with BadWindow. The paint clips correctly; the refusal comes
afterwards, when the damage is checked against the buffer and is empty.
A real X server draws nothing and reports no error. Text draws were
fixed for the same fault in `f8fef6d63`, in the caller only.

Clip in each remaining caller the same way and accept a draw with
nothing visible. Unknown resources, wrong kinds and buffer limits stay
errors.

Wire cases run against Xvfb 21.1.26 as the oracle (t420) show the fault is
wider than the three requests named above: PolyPoint, FillPoly and
PolyFillArc outside the drawable were refused too, on pixmaps as well as
windows. The same change accepts them, since they share the span fill.
Xvfb passes all six executions, master none, master with the change all
six. A guest whose terminals draw through RENDER reproduces t419 on the
unfixed build, so this is its cause.

Result: fixed in `c6627a08a`, with wire tests in `a557bed62` that fail
without it. The full check passed on `1d675a990`. The guest matrix with
RENDER terminals passed ten of ten on the release built from that commit,
and the hardware run recorded under t419 passed.

## t419

The first t018 run on real hardware (Crunch, DP-2 2560x1440 at scale 1
and HDMI-A-2 1920x1080 at scale 2, release built from `55cd18cb2`) failed
in all four layouts. Every xterm moved to the second output, eight of
eight, received BadWindow for RENDER FillRectangles within 10 to 30 ms of
its configure and exited. After five of them Session logged
`sophia_x11_raster_requirement status=refused error=UnknownResource`; that
line occurs nowhere else.

The same build passed the guest matrix ten of ten. The guest has the same
two modes and the same scale, and the identical move succeeds there with
the requirement satisfied. 208 other shrinks, on hardware and in the
guest, caused no error, so a shrink alone does not explain it. One
visible difference: the guest reports the pixmap texture export
capability unavailable, and hardware has it.

Evidence: `~/.local/state/t331/t018-hardware-tty4.84LaSW`. Find the
cause, fix it, and repeat the hardware run. t018 cannot close before
this does.

Result: the cause is t418. Crunch's X resources give xterm a RENDER font,
so after the move it filled a rectangle at its old size, outside the
shrunken window, and was refused. The guest's xterm used core fonts and
never sent that request; the texture export difference was not the cause.
A guest given the same font setting failed the same way on the unfixed
build.

The repeated hardware run, on the same two outputs with release
`niltempus-9ced241eaa24d4815573` built from `1d675a990`, passed all four
layouts with no X error: frame-tree and notion 18 steps each, i3 and
split-tree 19 each. niltempus watched both screens and reported that they
looked good. The input was injected, so this proves the software path
only. Evidence: `~/.local/state/t331/t018-hardware-tty4.I105lY`.

## t420

Two protocol faults of one kind reached real clients before anything
caught them: text outside a shrunken window, then fills and clears
(t418). The X Test Suite, compared against a real X server, lists such
faults in one run. yserver, another X server written in Rust, keeps such
a baseline and is a working example of the method.

Run the suite's protocol scenarios against the X authority, record the
baseline, and turn each difference that is a fault into its own todo.
No fix belongs to this todo.

## t421

UnmapSubwindows unmaps and notifies the children top to bottom
(`unmap_direct_subwindows` in `runtime/windows/lifecycle.rs`). The X
server works bottom to top, starting at the last child; the X Test Suite
states that order, and Xvfb 21.1.26 shows it. Clients therefore receive
UnmapNotify in the wrong order. No client is known to break.

The wrong order is repeated in the wire case `unmap_subwindows`, in
`tests/x11_wire/hierarchy_requests.rs` and in notes `3wbcpd5c` and
`1lyul4om`, so none of them caught it; the suite's own purpose for the
request passed. Found by running the core conformance profile against
Xvfb (t420): of 19 differing cases this is the one Sophia fault.

Reverse the order, correct the tests, comments and notes in the same
patch, and confirm against Xvfb.

Result: fixed in `8f0556730`, merged in `5bdabb728`. The corrected socket
test and wire case fail on the old code and pass with the fix, and the
wire case passes on Xvfb 21.1.26 in both byte orders. The full check
passed on `8f0556730` (10581 passed, 0 failed, 290 ignored) and on the
merged tree `5bdabb728`, on bean-void.

## t422

`x11_socket::routing_tests::m3_acceptance::d_start_failures` failed once
in a run of the X authority suite on 2026-12-26: "an empty slot with no
published join is a handle startup lost", left `InProgress`, right
`Joined` (`tests/support/m3_acceptance_lifecycle.rs:221`). The next run
passed, and eight repeats of the group passed.

The test accepts a slot whose handle is still held, or a join already
published. `private_worker_join.rs` documents `InProgress` as the state
between the two. So the suspected cause is a race in the test, not in
the product. That is read from the code and not yet proved.

Reproduce it first. If it is the test, let it wait for the join to be
published; change tests only. If the product can report a lost handle,
that is a different fault and gets its own todo. Log of the failure:
`~/.local/state/t331/t421/run-020dd3c35/x-authority.log`.

Result: it was the test. `a8b88d5b3` fixes it, merged in `e132fbaff`,
tests only. With the reclaim paused for 200 ms the old test failed 10 of
10 times before the handle was taken and 10 of 10 after it, the second
time with the message above; the new test passed all 20. It still fails,
6 of 6 times, when the idle reclaim is made to drop the handle. Without
the pause it passed 40 single runs and 3 runs of the group. The full
check passed on `e132fbaff` (10580 passed, 0 failed, 290 ignored).
Evidence: `~/.local/state/t331/t422`.

## t423

`clipboard_recipient_incr::incr_into_a_window_the_requester_does_not_own_is_refused`
(`sophia-x-authority`, test `x11_wire`) failed once in a full check on
bean-void on 2026-12-26: "no bytes for 8s with 0 of 32 read", at
`tests/x11_wire/support_extensions.rs:667`. The tree was a Mini branch
whose commits change nothing in that crate. The same test passed on that
host in the four checks before it and in a second run of the same tree
straight after.

Nothing is known about the cause. A reply that never arrives can be a
slow host, a test that reads before the reply is due, or a product path
that sometimes sends nothing. Reproduce it under load first, then decide
which. Logs: `~/.local/state/t331/mini-t378-20261225/gate16.log` (failed)
and `gate16b.log` (passed).

Result: it was the test harness, in two places. The server handles each
connection by itself, and `clipboard_delivery.rs` let one client rely on a
request of another that the server had not handled yet:

- The source's claim of the selection. The recipient could ask first. It
  was told that nobody owns the selection, and the source was never asked.
  This failed `both_incr_ends_preserve_the_full_text_at_the_v1_limit` in a
  full check. With 12 processes on two processors it failed in 62 of 1146
  runs. In all 62 the recipient held that answer, and the source owned the
  selection when the wait ended. With the claim delayed by 300 ms the test
  failed in the one run made.
- The other client's window. The recipient could name it before it existed.
  In 57 of 57 failures the recipient held BadWindow for it. That is the test
  named above, and it failed in 111 of 5116 runs.

Each now waits for one reply. After that the two tests passed 1949 and 5679
runs under the same load. No request was lost, and Sophia is unchanged. The
other socket tests that claim a selection already wait for a reply, for an
event that the claim causes, or stay on one connection.
Evidence: `~/.local/state/t331/t379-clipboard`.

## t425

On 2026-12-26 the t420 baseline run saw the X authority test host exit
in Xlib3 `XCloseDisplay` purpose 14 with "X11 dispatch ended with
unpublished authority effects". The next 51 purposes could not open the
display. Xvfb finishes that section. The host was built from
`fad5bd5e3`, which contains master `3245d241e`. It was seen once, while
a release build ran on the same machine.

The sequence uses core requests only:

1. A client sets `SetCloseDownMode(RetainPermanent)`, creates a window,
   a pixmap and a font, and disconnects. Its resources stay.
2. A second client draws on the kept pixmap. That is accepted.
3. The second client draws on the kept window. The connection breaks
   and the server ends.

This is a security fault if it holds in a live session: one local
client ends X for every other client.

### Read, not yet proved by a run

- The error is likely "accepted X11 surface has no frontend owner
  route" in `x11_socket/connection/dispatch.rs`. A disconnect removes
  the client's surface routes, although `RetainPermanent` keeps its
  windows. A later draw changes the surface and finds no route.
- `frontend/service.rs` forgives only errors marked as a client
  failure, a client disconnect or a shutdown. This one carries no mark,
  so the service ends.
- A second way in: the same unmarked error is raised when a request
  that needs a file descriptor arrives without one or with too many,
  for example MIT-SHM `AttachFd`. If so, one client with one request
  can end the server.

### Order of work

1. Run the two tests on branch `x11-retained-window-draw`: two clients
   with a retained window, and one client with a missing descriptor.
   Record the exact failing line and whether each fails every time.
2. Show whether a live session behaves as the test host does.
3. Fix the cause. No request a client can send may end the service;
   the client gets an X error or loses its own connection.

### Refused fences

`FenceFromFd` seals the client's file against shrinking and further
seals, requires room for a fence, and maps it once. If a step fails, the
client gets BadValue and the fence it just named is destroyed.

A failure of that destroy, `destroy_dri3_fence`, ends the service. A
client cannot cause one. The destroy runs only when the same request has
just created the fence, in the client's own namespace, and both happen
under one hold of the runtime lock. No other request can remove the
fence in between, so a failure means the runtime's own records disagree.

### Closed on 2026-12-26

Landed as `6a4338396` (bad descriptors, a draw on a kept window, the
DRI3 fence check with both seals, the Present watcher) and `3e265b0e3`
(the macOS build of the fence check, from the Mini). The merge
`233ad799d` passed the full check on bean-void with 10,643 passed, 0
failed, 289 ignored; the chain `07964a7d8` passed with 10,652 passed, 0
failed. The first run of an earlier merge, `9ee3f6b91`, failed one
Rust SDK test that this work does not touch (t433); its second run
passed.

The rule this task set: no request a client can send may end the
service. The further ways in found while doing it are t428 (client
ranges), t434 (a shrunk shared-memory file), t436 (descriptors and the
renderer's registry) and t437 (one Present that copies for a second).
No live session with a GPU has run this code yet.

## t427

On 2026-12-26 a guest split-tree session on the pin candidate
`d121dd085` passed all 19 steps and then failed at logout with
`sophia_live_session_runtime_fatal ... error="X Authority raster route
disconnected"`. Four reruns passed. It was the first sighting in 120
guest runs.

At logout the X frontend drains and both of its channels close.
`live_session/shutdown.rs` already treats the closed transaction channel
as the drain signal during quiescence. The raster route in
`owner_loop/authority_production.rs` has no such allowance: a
requirement still pending after the drain finds the route closed and the
session fails. The frontend drained after 55 ms in the failing run and
after 1 to 3 ms in the passing ones.

The pin branch changes no line in the owner loop, the shutdown code, the
X frontend or the routing code, and the fatal line dates from August.

Fix: once quiescence has begun, drop pending raster requirements.
Outside quiescence a closed route stays fatal. Add a test that closes
the route with a requirement pending.

### Closed on 2026-12-26

Fixed in `a3d3af40c`, merged as `cfae24e34`. The condition is that
quiescence has begun, not that the frontend has drained: the frontend
may close its end of the route before the owner sees it as drained.

Master `09f261623`, which contains the fix, passed the full check on
bean-void: 10,626 passed, 0 failed, 289 ignored. The release built from
`cfae24e34` then ran seven guest sessions (frame-tree, notion, i3,
workload, and split-tree three times) with no failure and a clean
logout each time. The failure had appeared once in five split-tree
runs before the fix, so three clean runs do not prove the race gone;
the test that closes the route with a requirement pending does that.

## t428

Found by reading on 2026-12-26 during t425, not yet proved by a test.

`next_client_resource_range` in `x11_socket/state.rs` only counts up. A
connection takes one range of 0x200000 ids and never gives it back, and
XC-MISC ranges use the same counter. The server can therefore admit
2047 connections in its lifetime. The next one gets an unmarked error at
setup, which is expected to end the service as the t425 errors do.

No attacker is needed. Every terminal, every short tool such as `xprop`
and every notification is a connection, so a long session reaches the
limit by ordinary use. One client that reconnects in a loop reaches it
quickly.

Order of work:

1. A test that shows connection 2048 is refused, and a second that
   shows whether the refusal ends the service or fails only the
   newcomer.
2. Decide when a range may be reused. A client that set
   `RetainPermanent` or `RetainTemporary` leaves resources behind, and
   its range stays taken until they are destroyed.
3. Reuse freed ranges. Exhaustion with every range truly in use must
   refuse the newcomer and leave the service running.

### Proved on 2026-12-26

- Connection 2048 is refused, and before the fix the refusal ended the
  service. On branch `x11-service-enders-fix` only the newcomer is
  refused, with an X setup failure.
- An XC-MISC range is of no use to its client. New resources are checked
  against the setup range alone, so a window made from the granted range
  gets BadIDChoice.
- One connected client that repeats `GetXIDRange` uses up every range.
  Every newcomer is then refused.

### Design: reuse the range that has been free longest

Decided on 2026-12-26: a freed range is given out again only when no
unused one is left, the one free longest first. An ordinary session
behaves as before, and old ids have the most time to go out of use.

A range is free when both hold:

1. Its connection has finished its whole departure without an error:
   resources, routes and subscriptions are gone. If a step failed, the
   range stays taken.
2. It is not kept by `SetCloseDownMode`. `KillClient` makes a kept range
   free, after its destroys have been sent.

XC-MISC answers from the client's own range, as X.Org does.
`GetXIDRange` and `GetXIDList` give ids there that name no resource now.
No client holds a second range, so there is none to record or to free,
and one client cannot use up the ranges.

Surface generations belong to the range. A `SurfaceId` is the window's
id and a generation that today starts at 1 for each connection. Session
remembers every retired `SurfaceId` and ignores routes for it, so a
reused range would give windows that never appear. A freed range keeps
one number, the highest generation any of its surfaces reached. The next
client's surfaces start above it. A range whose number is at its limit
is not reused.

Other state is named by raw id and can outlive its client: event and
Present selections other clients made on its windows, their save sets,
and pixmap memory a Present in flight still holds. Each must be gone
before the range is free, or be shown not to reach the new owner.

Tests, each shown to fail first:

1. Connection 2048 succeeds after an earlier client left.
2. A kept range is not reused. After `KillClient` it is.
3. With every range in use, only the newcomer is refused.
4. A new window in a reused range, with the same id as an old one, is
   live in Session.
5. An old selection, save set entry or Present on that id does not
   reach the new window or pixmap.
6. An id from `GetXIDRange` or `GetXIDList` is accepted when used.
7. Repeating either request takes no other client's range, and a
   newcomer still connects afterwards.

### Built on 2026-12-26

Branch `x11-range-reuse-code`, as designed, with these differences.

- A client whose own range is full gets start 0 and count 1 from
  `GetXIDRange`, not a count of zero. X.Org sends that
  (`GetXIDRange` in `dix/resource.c`), and xcb reads exactly that pair as
  "no ids left" (`xcb_generate_id`). A count of zero fails an assertion
  there and ends the program. `GetXIDList` answers an empty list.
- A client that connected and left during setup also lost its range for
  good. Nothing was made in it, so it now goes back at once.
- How a connection ended does not matter. A client dropped for a protocol
  error gives its range back too, if its departure finished.
- What other clients asked of the old windows is cleared when the range
  is given out again, not when the old client leaves. An earlier clearing
  could drop an event still owed to them. It covers core, XInput, RandR,
  XFixes, Present and visibility selections, passive grabs and save sets.
- Window backgrounds and graphics contexts keep their own copy of a
  pixmap's pixels, and a pixmap still held by a Present, a picture or a
  GLX pixmap moves to a key above the 32-bit ids. None of them can reach
  a new pixmap with the old id, in the same namespace or another.

The seven tests in `tests/x11_wire/client_ranges.rs` ran against the old
code first and all failed. With the surface generations, the save-set
clearing, the input clearing or the return during setup removed, one of
them fails each time. The XInput selections, a full range and a range out
of generations have unit tests only. Whether Session shows the new window
was not run in a whole session: the test shows that its `SurfaceId`
differs from every retired one, which is what Session compares.

Nothing here rests on a host feature. It is the same on Linux, macOS,
PureDarwin, the BSDs and Redox.

### Closed on 2026-12-26

Landed as `ecf5fcd79`, with a further test in `4a5013ab8`. The first
tip removed the test that showed a refusal costing only the newcomer,
and no new test held every range with live clients at once.
`with_every_range_held_by_a_connected_client_only_the_newcomer_is_refused`
restores that: 2,045 ranges held by clients still in setup and 2 by
served connections, since a socket for each would pass the descriptor
limit. The newcomer is refused, the bystander is answered, and the
next client gets exactly the range of the one that left.

The full check of `4a5013ab8` passed on Crunch with no failures, and
the new test ran in it. Not run: a whole session showing a window in a
reused range.

## t433

**Closed on 2026-12-27** at `e24e66331`, by reading. The pinned Rust SDK carries the fix: the clock of the test moves
only to the next retry, and at least one retry must happen (ec4800f27). It passed in the full check, and no later
failure is recorded.

The Rust SDK test
`snapshot_open_retries_do_not_extend_the_original_deadline`
(`crates/sophia-wm-client/tests/session.rs`) fails now and then. It
failed the first full check of the t425 merge `9ee3f6b91` on bean-void
on 2026-12-26, a change that touches no SDK code. An earlier
investigation saw 4 failures in 30. On Crunch, at the pinned SDK
`548651897`, it failed 1 run in 40 the same day.

The panic is in the test's own peer thread, at line 248: a write that
answers a snapshot open returns `BrokenPipe`. The session under test
reaches its deadline and closes while the peer is still answering, and
the peer unwraps that write. So the likely fault is in the fixture, not
in the client. That is a reading of the panic, not a proof.

Each failure costs a full check of ten minutes and delays whatever was
being landed. The fix belongs in the SDK repository and reaches Sophia
with the next pin move.

**2026-12-26, later.** It failed 3 of the 15 full checks whose logs reach
it, not one in thirty. The fault is in the test, but not where the text
above puts it: the test's clock ticked on every dispatch, so it could
reach the deadline while the peer was still writing its refusal, or
before any retry took place. Accepting the closed pipe would have hidden
that.

The Mini's Codex fixed it in the SDK, `7e314fe1e` on the pinned
`548651897`: time moves only to the next scheduled retry, at least one
retry must happen, and the peer's writes stay strict. As reported, with
the second reply delayed by 15 ms, 20 of 20 runs failed before and 100
of 100 passed after, on Linux and on macOS each; 1,000 plain runs passed
on each; a deadline made one tick longer fails the test. Bundle and logs:
`~/.local/state/sophia-mini-crunch/t433-deadline-548651897/`.

Open until the single SDK pin move brings it to Sophia. Until then a full
check can still fail on it, and is then run again, not counted as passed.

**2026-12-26, once more.** It failed in one of five runs of the Rust SDK
check at `d91b2e83d` on bean-void, now with `ConnectionReset` where the peer
reads its next request (line 206). By reading it is the same cause: the
session closed at its deadline with the peer's refusal unread. `7e314fe1e`
covers that too, because its clock waits until the refusal has been read.

## t434

Found on 2026-12-26 during t425 and proved by a test the same day. An X
client attaches its own file with MIT-SHM `AttachFd`, draws once, cuts
the file to 0 bytes and draws again. The process dies with SIGBUS, 20
runs of 20. The same steps with the file left whole pass 20 of 20. The
test is on branch `x11-shm-shrink` (`d2e3ce49c`), red by design, with
the failing part in a child process.

`sophia-sysv-shm` `DescriptorMapping::map` reads the file's size once.
Its comment says the length check stands in for a seal, but the check
uses the size from before the client shrank the file. X.Org catches
the signal instead.

Shown in the X service's test program, not in a live session. The X
service runs inside the session process, so the whole session is
expected to end, not only X. The fence work under t425 does not fix
this.

Two designs, neither tried:

- Seal and refuse, as for fences. Simple, but it refuses every program
  whose shared file cannot be sealed, such as one under `/dev/shm`.
  That is expected to hit more real programs than the fence rule.
- Do not map client files. Read and write them with `pread` and
  `pwrite`. A file cut short gives a short read, which becomes an X
  error for that client, with no signal. No program is refused and no
  signal handler is needed. The cost is one system call for each copy,
  more when rows are copied separately; measure it per frame before
  deciding.

### Decision on 2026-12-26

niltempus chose the second design: no mapping of files a client
attaches by descriptor, and one `pread` or `pwrite` for each copy.
System V attach keeps the mapped path, since such a segment cannot be
shrunk.

The copy step was measured alone on Crunch, one process on one core, as
a stage observation and not a bound. Median microseconds per frame,
mapped against one `pread`: 1080p 136 against 372 on a core with the
large cache and 287 against 584 on one with the small cache; 4K 1,448
against 2,570 and 2,128 against 4,272. Row by row was far slower, so a
copy must be one call. The frame had just been written by the same
core, so both paths look faster than with a real client. `pwrite` was
not measured. Numbers and source are in `~/.local/state/t331/t434/`.

Each attach by descriptor logs whether its file could have been sealed.
That count decides later whether to keep a mapped path for sealed
files, which would give back the speed at the price of a second path.

### The fix

On branch `x11-shm-shrink`. The rule in the code: only a file sealed
against shrinking is mapped, which leaves the segments `CreateSegment`
makes. A file from `AttachFd` is kept open and copied.

- PutImage reads with one `pread`, GetImage writes with one `pwrite`.
  Present reads from the first damaged row to the last in one call and
  drops what lies between the rows.
- `pwrite` past the end of a file does not fail, it grows the file
  back. GetImage therefore checks the size first.
- The client gets BadAccess with the segment's id. X.Org uses BadAccess
  when it cannot map a segment or may not write to it, and Sophia
  already answers it for an unknown segment. BadAlloc would blame the
  server's memory. On a truncated segment X.Org itself draws zeros,
  drops the segment and answers BadShmSeg from the next request on.
- Present copies after its request has been answered, so no error can
  name it. Its frame is skipped.
- System V segments stay mapped. The interface has no call to resize
  one. On Crunch an ordinary user could not open the segment as a file
  to truncate it, and removing the segment or punching a hole in it
  left it readable.
- An attached file now holds a descriptor in the session process, which
  has 4,096. Without a limit one client could use them all and end the
  service. `AttachFd` answers BadAlloc once three quarters are in use.

`pwrite` was measured the same way as the rest: 1080p 143 mapped
against 458 on the large cache and 154 against 474 on the small one; 4K
783 against 2,322 and 1,685 against 4,510.

### Closed on 2026-12-26

Landed as `4795eb732`. One `pread` for PutImage and Present, one
`pwrite` for GetImage, no mapping of a client's file; System V attach
is unchanged. A short file gives `BadAccess` with the segment's id. A
Present on a shrunk file is skipped, since it copies after its request.
GetImage checks the size first, because a write past the end would
grow the file back. The chain `07964a7d8` passed the full check with
10,652 passed, 0 failed, 289 ignored. `pwrite` was measured after the
decision: 1080p 143 mapped against 458, 4K 783 against 2,322, median
microseconds on the core with the large cache.

Not tested: a file on a filesystem its client serves, which could make
a read wait while the X service holds its lock. The mapped code had
the same weakness.

## t435

**Closed on 2026-12-27.** An unknown policy action costs its bind at login, and a reload with one is refused. A window
manager whose configuration is rejected every time ends after three restarts, and the error names the reason. In a
guest the mistyped profile gave a desktop, and a profile that is always rejected ended with its reason after four
starts. The build before looped at about 40 restarts a second. Giving up after the first layout has unit tests only.
What is left: t525 to t528.

Found by reading on 2026-12-26 and reproduced in a guest the same day.
A desktop profile that binds a key to a policy action the WM does not
register, such as a mistyped name, never reaches a desktop. The run
used the release built from `cfae24e34` and a copy of the guest profile
with one added line, `bind "Super+F9" "policy:no-such-action"`.

In about 60 seconds the session log holds 787 of these, and the WM was
activated 786 times:

```
sophia_live_wm_configuration schema=1 status=rejected reason="shortcut names an unregistered policy action"
sophia_live_wm schema=2 status=restart_requested reason=public_transport_failed error=invalid_configuration
hagia: Sophia rejected Hagia's policy configuration
```

That is about 13 restarts a second until something outside ends the
session. The log grew by 760 kB in that minute. Evidence is in
`u1-bad-action` under the t018 guest state directory.

Why it does not stop, by reading:

- Session, not the WM, finds the unregistered action
  (`wm/shortcut_resolution.rs`), after the WM has negotiated.
- A WM that negotiates resets the restart budget
  (`wm/public_policy/requests.rs`), so the limit of three is never
  reached.
- The first retry has no delay (`RestartPolicy::default`).
- The startup watchdog is optional.

Nothing catches the mistake earlier. `sophia config check` hands the
policy fragment to the WM's checker and does not resolve actions
itself, and `hagia config check` looks only at the characters of the
name (Hagia h027).

Nothing tells the user. The reason is in the log; no notice is drawn.
The same is true of a reload that is declined: the old profile stays,
which is right, and the reason goes to the log alone. Retained
diagnostics drop its `detail`.

To decide: a configuration the WM cannot fix by restarting should end
the attempt, not repeat it. The restart budget should not be reset by
a negotiation that is followed at once by a rejected configuration.
And the user should be shown the reason, at the least on the greeter
or a console.

### Correction on 2026-12-26

Hagia h027 does not protect a session from this. Under Sophia the
policy section Hagia receives holds no binds, so its new check never
sees them at start or on reload. A mistyped action in the desktop
profile is still first found by Session. Catching it before login
needs a change here: the preflight in
`crates/sophia-cli/src/commands/config/session_preflight.rs` hands the
WM's checker the policy fragment alone, and would have to hand it the
`policy:` bind targets as well.

### Decided on 2026-12-27

- The restart budget starts over when a configuration is accepted, not
  when the WM negotiates. A WM whose configuration is rejected each time
  ends after three restarts. Before the first committed layout this ends
  the login, and the error names the rejection. After it the desktop
  stays, without a WM.
- At login an unknown policy action costs its bind, and an unknown leader
  its whole sequence. A reload with one is refused. Unknown Session
  actions are refused when the profile is read.
- `sophia msg session` shows what was left out and why the last reload
  was refused.
- A notice on the screen is t525. The check before login is t526. A WM
  that is accepted and then crashes is t527.

## t525

**Also covers since 2026-12-27:**

- [t526](#t526): the config check

Split from t435 on 2026-12-27, without a date. A person who has not
enabled the control socket learns only from the live session log that a bind
was left out or a reload refused. A visible notice belongs to the shell and
needs a word in the shell contract. Until that is decided, the contract stays as it is.

## t526

**Merged into t525 on 2026-12-27** by decision of niltempus. The description below stays valid.

Split from t435 on 2026-12-27. `sophia config check` cannot tell that a
bind names an unknown policy action. The preflight in
`crates/sophia-cli/src/commands/config/session_preflight.rs` hands the
WM's checker only the policy fragment and discards what it prints.

- Sophia hands the checker the names of the policy binds and leaders, and
  keeps and shows what the checker prints.
- The WM answers which names it does not have. For Hagia this is h027.
- A checker that does not know the question must still pass as today.

## t527

Split from t435 on 2026-12-27, found by reading and not run. A WM whose
configuration is accepted and which then crashes restarts without end.
Each acceptance starts the restart budget over, so every crash is the
first one, and the first retry has no delay (`RestartPolicy::default`).
The code sets no lower bound between two starts: only the time that the
WM needs to start, authenticate, configure and crash limits the rate.
The rejected loop of t435 had the same path up to the configuration and
ran at about 13 restarts a second.

**Closed on 2026-12-28** at `3e18349e9`. Session restarts a failing WM
after 0, 0.5 and 1 second and then goes on without one. The count starts
over after a minute with an accepted configuration, or when somebody asks
for a restart. Without a WM, Session carries out the `restart-wm` and
`logout` keys of the last accepted profile itself, and `sophia msg` offers
the same two. `tools/check_control_protocol.sh --live-owner` runs a whole
session with a WM that crashes after each committed layout; the two keys
are covered by a unit test. Somebody who bound neither key and did not
enable the control socket has no way back from within the session.

## t528

**Closed on 2026-12-27.** The profile reader refuses a pointer bind that Session does not perform and names it, so
`sophia config check` finds it and a reload is declined. Session uses the same function. Unit tests only.

Found by reading on 2026-12-27 during t435. The profile reader accepts any
pointer bind on the left, middle or right button, but Session supports only
Super+left for `policy:move` and Super+right for `policy:resize`. Any other,
such as `pointer-bind Super+middle policy:move`, passes `sophia config check`.
At login Session rejects the configuration each time, so with t435 the login
ends after three restarts with "unsupported pointer shortcut".

Which pointer binds Session supports is known without the WM. The profile
reader should refuse the others and name the bind. Then `sophia config check`
finds the mistake before the login, and a reload is declined.

## t436

Found on 2026-12-26 during t434. Each DRI3 fence the service keeps
holds descriptors. A client that sends many fences uses up the
process's descriptors, and the service then ends for every client with
"unpublished authority effects". With a descriptor limit of 256 the
client was cut off at its 222nd fence and a bystander went down with
it. A real session has a limit of 4,096, so it takes more fences; that
was not tried. DRI3 pixmaps keep descriptors too and are expected to
behave the same; not tested. The fault is on master.

t434 met the same question for files attached with MIT-SHM and answers
it by refusing a new one with `BadAlloc` once three quarters of the
process's descriptors are in use. The rest stay free for what the
process cannot refuse. The small fix here is the same rule for fences
and pixmaps. A limit for each client would be fairer and is more work.

### Findings and fix on 2026-12-26

On branch `x11-descriptor-headroom`. The fault was worse than first
thought. Running out of 4,096 descriptors is not needed: the renderer
refuses earlier, and its refusal ended the session. Whole sessions
without a display ended in each of these cases before the fix
(`crates/sophia-cli/tests/client_resources.rs`):

- Two requests that name the same new pixmap. The second is refused, but
  the first buffer was registered again. A faulty program can do this by
  accident.
- The 257th live fence, or the 257th live pixmap, of all clients
  together.

257 waiting Presents ended the backend's cycle too. X allows a client 64,
so that takes five connections; it was shown in the backend only.

The renderer keeps its limit of 256 buffers and 256 fences. The X service
answers BadAlloc for a request that would pass it. It counts descriptors
that anyone still holds, because the renderer lets go of a buffer later
than the client does. A client that destroys and creates buffers quickly
near the limit can therefore be refused for a moment.

The rule of three quarters of the process's descriptors is now in one
place, for every request that brings one and for buffers allocated for a
client. No test covers it for allocated buffers.

Open: whether 256 for all clients is right. One program can still use it
up, and then others get BadAlloc for new buffers. A limit per client would
stop that. The number that real programs hold is not measured, since a
session without a GPU offers no DRI3.

### Closed on 2026-12-26

Landed as `5a5ea05a3`. The merge `4b55e3a07` passed the full check on
Crunch with 10,671 passed, 0 failed, 290 ignored.

On the GPU's render node, with no seat: the first-frame check and the
kitty smoke pass on master and on this change alike. The vkcube
admission smoke fails on both, six runs of six, because vkcube sends
one ChangeProperty with atom 0 and the smoke treats any X error as
fatal; that is older than this change and has no task yet. A new test
on branch `t436-gpu-check` (`bfdba17ac`, unmerged) ran real clients
through the real registry: kitty held 2 buffers and 2 fences for a
window, vkcube 3 and 3, the process's descriptors stayed flat over 300
to 900 frames, and the registry was empty after the clients left.

Not covered: page flips and direct scanout on the real card. Whether
256 for all clients is too low is not decided; at 2 or 3 buffers a
window it is about a hundred GPU windows. A limit for each client was
offered as half the total.

The ledger was marked closed one commit before the code landed
(`14f3d49a1`), by a command of mine that went on after a failed merge
of the note. The code followed in the next commit.

## t437

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. All three parts are on
master (fc0ea03f1, 8429fc753, 6afa5a449). In steady running no Present made another client wait over 16.7 ms on
bean-void. Some cases are up to 25 % slower than before; niltempus approved landing with that. Longer waits at the
start of a window are t462, other requests t441, freeing images t456.

Found on 2026-12-26 during t434 and timed the same day. A Present of a
shared-memory pixmap may list up to 2,048 areas, each a copy of up to
64 MB, and the copies run while the X service holds its runtime lock.
One Present listing 2,048 full 1080p areas made another client wait
1.1 s; 512 areas 338 ms; 128 areas 141 ms; one area 15 ms. One run
each, on a release build of the mapped code from before t434, timing
the other client's wait and not the lock. Script and numbers are in
`~/.local/state/t331/t436/present-areas.txt`.

This stalls every client; it does not end the session. It predates
t434. A bound on the bytes one Present may copy was considered and
rejected: it would refuse requests a correct program can send.

### Design

**What the areas mean.** The valid and update areas are regions, sets of
pixels. X.Org makes the set when the client creates the region
(`RegionFromRects` in `xfixes/region.c`), so a list that names a pixel
2,048 times still holds it once. A Present is then one `CopyArea` of the
pixmap with the update region as the clip (`present_copy_region` in
`present/present.c`). The valid area plays no part in that copy. The
protocol lets a server show more than the update area, up to the valid
area, but never less. Sophia keeps the list as sent and copies area by
area.

**Where Sophia works per listed area**, all under the runtime lock:

1. client file to private buffer, then buffer to the pixmap's backing
   (`runtime/present_pixmap.rs`). One read runs from an area's first row
   to its last, so a column one pixel wide reads the image too;
2. backing to the window's buffer, then the windows above it and the
   window's shape (`present_window_damage`). This also runs for pixmaps
   that are not shared memory;
3. the damage lists sent on, and the statistics.

**The change.** Walk the areas from top to bottom, in bands between
their edges, and within a band merge what overlaps. Each band is read
from the file once, from its first pixel to its last, and each pixel is
copied once per step. All bands together are at most one image, whatever
the list says. No request is refused for its size.

- `region_algebra::canonicalize` gives the right set but is not used
  here. For 2,048 staggered columns one pixel wide it took 1.9 s and made
  2.0 million rectangles, in one release-built run outside Sophia. The
  walk keeps no such list.
- The damage sent on stays exact for a short list. For a long one it is
  the cover the patch transport already makes, 32 rectangles at most. It
  may name more than was drawn, never less.
- The copy into the pixmap's backing is clipped to the pixmap only. A
  Present is the only thing that brings a shared pixmap's backing up to
  date, and a later CopyArea may read a part this window did not show.
  The copy into the window is clipped to the window too.
- An empty region copies nothing and completes as it does today.

**Hosts.** The walk needs nothing from the host. A file shrunk by its
client gives a short read and an X error on every host that reads the
file (t434); this change keeps that path.

**Then.** Time one full copy at 1080p, 4K and 64 MB as another client
sees it. If it is longer than a 60 Hz frame, the copy has to leave the
lock, and that is proposed with the numbers before it is built.

### The region part, built on 2026-12-26

`software/areas.rs` does the walk. The Present's read, the copy into the
window, the windows above it and the shape's mask all use it, so other
draws that list many areas gain too. The published update no longer
repeats pixels either: a short list whose patches would hold more than
the window is sent as the whole window.

How long another client waited, on release builds with other work on the
machine. Each is the median of seven Presents, but the 1,243 ms is one:

| One Present | Before | After |
| --- | --- | --- |
| 1080p, one full area | 5.1 ms | 2.2 ms |
| 1080p, 2,048 full areas | 1,243 ms | 2.3 ms |
| 1080p, 2,048 staggered columns | not timed | 8.2 ms |
| 4K, one full area | 17.7 ms | 35.7 ms |
| 4K, 2,048 full areas | not timed | 13.7 ms |
| 4K, 2,048 columns | not timed | 31.0 ms |
| 64 MB, one full area | 79.2 ms | 85.2 ms |
| 64 MB, 2,048 columns | not timed | 86.8 ms |

The rows for one full area copy the same bytes before and after; their
difference is the machine's other work. 600 generated lists show the same
pixels as copying each area in turn, in the window and in the pixmap.

### Copying outside the lock, built on 2026-12-26

One full copy is longer than a 60 Hz frame (16.7 ms) at 4K and at 64 MB,
and reading the file is the smaller part of it: 3.7 of 11.8 ms at 4K and
27 of 78 ms at 64 MB. So a large Present makes all of its result outside
the lock (`runtime/present_copy.rs`):

1. Under the lock: take the file handle, the region, and shared
   references to the pixmap's and the window's images.
2. On a worker thread: read the file, then make the new images and the
   update, with the same functions a copy under the lock uses.
3. Under the lock again: check, then replace the references. None of the
   Present's own pixels are copied. What others drew in the window's image
   meanwhile is carried over, up to 8 MiB. Every image no longer used goes
   back to the worker, which frees it: that takes about 10 ms for 64 MB,
   and the service also routes input.

The Present stays in the queue of prepared Presents all the while, so its
order, its bounds (64 for a client, 256 in all) and every way to cancel it
are the queue's own. There is no second queue.

**What step 3 checks.** The pixmap's image is unchanged; the window's
image is the same one, whatever was drawn in it; and the window has the size, the place in its
toplevel and the shape it had. If not, the images are made again, three
times at most, each time after the other clients' turns. Then the Present
ends as a Skip, for that client alone, and `sophia_x_present_copy` in the
log names the client and the window, once a second at most for each
client. A freed pixmap stays held by the Present, and so does its file
after the segment is detached or replaced: neither is a change. A shrunk
file gives a short read, no image changes, and the Present ends as a Skip
too. So does one whose worker could not start or died.

**What others draw meanwhile.** The image belongs to the toplevel, so
its owner and every window in it draw there. The store notes where
(`software/present_images.rs`), and step 3 copies those places into the
new image, except where the Present's own areas lie: the Present is the
later of the two. The result is what a copy under the lock at that moment
gives. More than 8 MiB of such drawing makes the copy start again.
**What remains:** an owner that redraws more than that of a large
toplevel during every copy can still cost a client embedded in it
frames. The table below has a measured case.

**What is large.** More than 8 MiB, counting 32 bytes more for each row
of each area, or an image of that size that must be made anew. An image
the worker is reading counts too, the window's or the pixmap's: changing
it would copy all of it first. One full 1080p image is just under the
limit and is copied under the lock.

**Whose turn it is.** There is one worker and it has one Present, so
at most one set of new images waits to be used. Next is the client that
has waited longest: since its last copy ended, or since it began to wait
if it had none. A client that comes back under a new number is behind
everybody already waiting, and a copy that must be made again waits like
any other. A window whose next Present waits takes no later one; other
windows go on. A client that resets a fence it already signalled loses
its turn, not the others theirs.

**How long one copy can take.** Its work follows the size of the images,
not the lists the client sent. The shape's mask looked at every rectangle
for every pixel; now it walks the rows once (`mask_to_shape`). When a
Present is cancelled or its client leaves, the worker is told and stops
at its next step: between two pieces of the file, and before the window's
image is made. A read of the client's file that never returns cannot be
bounded here, as on a network filesystem that hangs. It holds the worker,
and every large Present waits, while small ones and all other requests go
on. That is t450.

**Hosts.** A thread, a channel and the service's existing wake; no new
host feature. The file is read as t434 left it.

How long another client waited during one Present, over the loop a
session uses, with other work on the machine. Release build, nine
Presents each, median and worst:

| One Present | Under the lock | Now |
| --- | --- | --- |
| 1080p, one full area (just under the limit) | 3.5, 8.5 ms | 1.5, 7.4 ms |
| 1080p, 960 columns | 7.2, 15.3 ms | 0.1, 1.0 ms |
| 1920x1092, 960 columns | 7.1, 20.2 ms | 0.2, 2.5 ms |
| 4K, one full area | 38.5, 46.3 ms | 0.1, 1.0 ms |
| 4K, 2,048 full areas | 25.1, 36.8 ms | 0.1, 2.0 ms |
| 4K, 1,920 columns | 29.2, 49.7 ms | 0.9, 1.4 ms |
| 64 MB, one full area | 75.9, 88.6 ms | 0.6, 2.2 ms |
| 64 MB, 2,048 full areas | 50.5, 92.3 ms | 0.1, 2.0 ms |
| 64 MB, 2,048 columns | 84.7, 122.0 ms | 1.0, 11.3 ms |

The first row is copied under the lock still.

**When the toplevel's owner draws meanwhile.** Until the worker has
copied the part of the window's image that the Present leaves alone, a
draw there copies the whole image under the lock. A child presents 60
frames while the owner of the toplevel fills an area at about 60 Hz. The
longest that a third client waited, and the frames shown:

| Toplevel, child, and what the owner fills | No Presents | Presents | Shown |
| --- | --- | --- | --- |
| 4K, 3840x2000, a bar of 40 rows above it | 1.3 ms | 14.6 ms | 60 |
| 4K, 3840x2000, the 160 rows above it | 2.1 ms | 5.6 ms | 60 |
| 4K, all of it, a bar of 40 rows with IncludeInferiors | 44.3 ms | 64.4 ms | 60 |
| 4K, all of it, everything with IncludeInferiors | 64.2 ms | 70.3 ms | 1 |
| 64 MB, 4096x560, a bar of 40 rows above it | 1.5 ms | 36.3 ms | 60 |

The last row is over a 60 Hz frame because of this change: a small child
in a very large toplevel, whose owner draws. The rows with
IncludeInferiors are over it without any Present. The fourth row is the
case that costs the child its frames.

**What it costs.** A 4K client showing one frame after another, 100
frames, from its request to Complete: median 24.4 ms under the lock and
26.0 ms now, worst 30.7 and 61.3 ms. The new images are fresh memory each
time.

**One worker is a limit.** The same 4K client beside clients that each
keep eight 64 MB Presents waiting: median 130 ms and worst 191 ms a frame
beside one of them, 399 and 604 ms beside four. A frame waits for about
one hostile copy for each such client. Under the lock, beside one, it was
161 and 374 ms, and every other client waited as well. A bound on size
for each client, or a second worker, would be decided on these numbers.

### Other requests that loop over the client's list under the lock

Not fixed here. One request each on a 1080p window, release build, five
servers running at once; how long another client waited:

| Request | Wait |
| --- | --- |
| PolyFillRectangle, one full rectangle | 12.7 ms |
| PolyFillRectangle, 2,048 full rectangles | 9.4 s |
| One full fill of a window shaped by 2,048 rectangles, before part two of t437 | 7.0 s |
| XFixes union of 2,048 staggered columns with another region | 198 ms |
| MIT-SHM PutImage of one pixel from a 64 MB image | 48 ms |

- PolyFillRectangle draws each rectangle in turn, and so does RENDER
  FillRectangles (`render_fill`; read, not timed). For an operation such
  as Xor the overlaps count, so a union is not right for every request.
- The shape's mask tested each pixel against each rectangle. Part two
  above ended that for every draw. RENDER fills with a clip list still do.
- The XFixes operations, Copy among them, go through `region_algebra`,
  whose time grows with the square of the list and faster.
- PutImage from shared memory reads the whole image, then cuts out the
  part asked for.
- PutImage and CopyArea take one rectangle each. CopyArea from a
  shared-memory pixmap reads no file: it copies the backing as the last
  Present left it, so a client that wrote to the segment since sees old
  pixels. That is a fault of its own.

### Part one landed on 2026-12-26

The region part is on master as `fc0ea03f1`. The merge `35953130f`
passed the full check on Crunch with no failures. The task stays open:
one full copy still holds other clients up for about 36 ms at 4K and
85 ms at 64 MB. Part two is the section above on copying
outside the lock.

### Part two landed on 2026-12-26

The copy outside the lock is on master as `8429fc753`, which passed the
full check on bean-void: 10,726 passed, none failed. An independent
review cleared it twice over; its notes are in
`~/.local/state/t331/t437/`.

The task stays open for part three, after t455:

- The 36 ms row above: a small child in a very large toplevel whose
  owner draws. The plan is to copy the part that stays in short holds of
  the lock and never to share the image, with a yield between holds, and
  to measure that waiting clients do get in.
- Full-width and full-height lines cost more than before. At 4K, 18
  full-width or 25 full-height one-pixel lines drawn during one copy
  pass the 8 MiB limit and force another try; it took 49 and 43 before.
- Putting a copy in place walks all of the Present's areas even for one
  changed pixel. With 2,048 staggered areas at 4096x4096 that holds the
  lock for 14.6 ms in the median and 24 ms at worst; before, 5.0 and 12.

### Part three: nobody holds the images shown

Not landed. No Present makes another client wait over the goal in steady
running, but some cases are worse than before; see the tables.

The worker held the window's image and the pixmap's while it copied from
them, and whoever draws in an image that somebody else holds copies all
of it first, under the lock. Now the worker holds neither:

- The worker makes new images, touches their memory and works out which
  pixels it needs of the ones shown: in the window all that the Present
  leaves or that something hides, in the pixmap all that the client's
  file does not fill, or without a file what is presented.
- The service copies those pixels for it, at most 4 MiB and one row in
  one hold of the lock. If somebody waits for the lock, which it counts, it
  is left alone for 500 us after the slice, because it is not fair.
- Before each slice the Present is checked against what it began from. If
  that changed, the worker is stopped and the try is counted.
- What others draw in the window from the first slice on is noted, a bit
  for each pixel, and carried over when the images are put in place. A
  line costs what its pixels do, and the Present's areas are not walked
  again.

**Hosts.** Memory, a channel and the service's existing wake and
deadline; no new host feature. How soon a waiting thread gets the lock in
the pause is up to each host's scheduler. It was measured on Linux only.

**What a slice can cost.** By the code its work is bounded: 4 MiB, one
row more, and for the first slice up to 2 MiB of cleared memory for the
notes. A client's list of areas does not come into it.

**Memory.** The host gives a page at its first use, which took longer than
to copy into it. So the worker writes to each page before the service
copies, and reads a part of a client's file 256 KiB at a time: at 4K one
read of every second column took 32 MB and up to 8,100 page faults a frame.

Measured on bean-void (WSL2), release, without timers, in turn with master
168865e19, five runs each. How long another client waited, in milliseconds,
in steady running: the 99th percentile, the worst of each run, and how many
waits were over 16.7 ms:

| Case | Before | Now |
| --- | --- | --- |
| 4096x560 child in a 64 MB toplevel whose owner draws | 0.2, 33.3 to 48.1, 300 | 0.7, 3.0 to 3.4, 0 |
| One client flooding a 64 MB toplevel, whole frames | 40.1, 41.6 to 47.0, 484 | 1.3, 3.9 to 5.6, 0 |
| Four such clients | 0.2, 31.8 to 44.9, 6 | 1.4, 3.9 to 4.4, 0 |
| One with 2,048 staggered areas | 5.6, 39.2 to 46.1, 214 | 1.0, 6.2 to 8.3, 0 |
| Four with staggered areas | 0.7, 7.4 to 31.9, 1 | 1.3, 2.9 to 7.3, 0 |

From the start of the windows, waits up to 135 ms remain, before and now.
Runs with timers put those over 10 ms down to the two requests of t462.
Draws that include the children below hold everybody up as before: t441.

What a client alone needs for a frame, the mean of ten runs, and what the
flooding clients get done in four seconds, the median of five:

| Case | Before | Now |
| --- | --- | --- |
| 4K, whole | 31.5 ms | 31.6 ms |
| 4K, upper half | 27.8 ms | 27.4 ms |
| 4K, every second column | 54.3 ms | 51.2 ms |
| 64 MB, whole | 105.2 ms | 107.7 ms |
| 64 MB, upper half | 89.5 ms | **94.6 ms** |
| 64 MB, every second column | 171.1 ms | 142.4 ms |
| One flood, whole frames | 100 frames | **80 frames** |
| Four floods, whole frames | 115 frames | **86 frames** |
| One flood, staggered areas | 42 frames | **39 frames** |
| Four floods, staggered areas | 45 frames | **39 frames** |

One of the ten runs had one frame of 114 to 272 ms in every case, also in
those without slices; without it 64 MB whole takes 104.8 ms. No other run
had any. Its cause is not known.

## t438

**Closed on 2026-12-27.** Both functions are declared as the library has
them. A fence that cannot be triggered is now reported as an error, and
nothing is read after an unmap. No test makes a trigger fail, so the new
error path is unproven.

**2026-12-27:** still so. The value read after the unmap also decides whether a trigger reports a failure, so a failed
trigger can be missed.

`sophia-xshmfence` declares two functions of `libxshmfence` with the
wrong return types: `xshmfence_trigger` as returning nothing, where it
returns `int`, and `xshmfence_unmap_shm` as returning `int`, where it
returns nothing. A failed trigger is therefore ignored, and the value
read after an unmap means nothing. Found on 2026-10-04 during t289 and
still true on master.

Branch `wip/t289-xshmfence-loader` (`07861ec22`) holds that work as it
stood: the corrected types, a loader that keeps the library open, tests
and its investigation note. The crate has changed since, so use it as
a reference and not as a base. Keeping the library open saved 0.3 to
0.4 microseconds a call with the library already resident, which is
small; the return types are the reason to do this.

## t439

**Merged into t458 on 2026-12-27** by decision of niltempus. The description below stays valid.

`sophia x-authority-vkcube-admission-smoke` fails on Crunch's render
node, six runs of six, on master `d4dad2fee` and on the t436 merge
alike (2026-12-26). vkcube sends one ChangeProperty with atom 0, the X
authority answers BadAtom, and the smoke treats any X error as fatal.

A reading, not checked: vkcube looks up an atom that only a running
window manager creates, gets none, and uses the result anyway. First
find which atom it is, from the InternAtom before the ChangeProperty.
Then decide where the fault lies: the smoke may need a window manager's
atoms present, or it may need to accept the one error X.Org also
gives. Do not make the smoke ignore X errors in general; it exists to
catch them.

The smoke is the only check that follows a real client's fences, so it
is worth having back. Until then the test on branch `t436-gpu-check`
covers fences through the real registry.

## t440

**Closed on 2026-12-27.** Neither parent expected a panic. The window
manager peer now ends quietly when its parent drops the connection, and
still panics on any other failure. The bar's parent waits until the last
image is settled before it stops the bar. Five runs of each test had no
panic.

Two test children print a panic while their parent tests pass
(seen 2026-12-26 in full-check session logs).

- `live_session::reload::tests::desktop_launch_reload::policy_transport_selection::selected_transport_child`
  panics at `crates/sophia-session/tests/support/policy_selection_peer.rs:21`
  on `Wire(Io(ConnectionReset))`. It did so in 8 of 8 repeats, and the
  same line is in the t425 and t434 logs, so it is long-standing.
- `shell_component_processes::authentication::tests::custody::protected_custody_child`
  panics at `crates/sophia-runtime/tests/support/shell_sdk_image.rs:126`
  on `Pipeline(Poisoned)`. Seen once, in the t428 run.

Find out whether each parent expects its child to fail. If it does,
the child should end without a panic so that a real one stands out. If
it does not, the parent is passing without checking what it claims to.

## t441

**Also covers since 2026-12-27:**

- [t456](#t456): freeing large images
- [t462](#t462): copying whole images

Found while fixing t437 on 2026-12-26: other requests loop over a list
the client supplies while holding the runtime lock, and stall every
other client far longer than t437 did. One request each, at 1080p:

| Request | Everyone waits |
| --- | --- |
| PolyFillRectangle with 2,048 full rectangles | 9.4 s |
| One full fill of a window shaped by 2,048 rectangles, before part two of t437 | 7.0 s |
| XFixes union of 2,048 thin columns | 198 ms |
| ShmPutImage of one pixel from a 64 MB image | 48 ms |

Probes: `~/.local/state/t331/t437/others.py` (cases `fill-1`,
`fill-2048`, `union-regions`, `shape-2048-then-fill-1`,
`shm-put-1px-of-64MB`; run as `others.py HOST TMPDIR CASE` against the
release example `x11_conformance_host`), with output in `others.txt`.
RENDER FillRectangles and clip lists show the same pattern by reading;
they were not timed and have no probe.

The shaped window is done with t437: a Present to a window shaped by 960
rectangles takes as long as to one shaped by one. A fill was not timed
again. Measured since: a fill of 40 rows with IncludeInferiors in a 4K
window over a 4K child holds everyone up for 44 ms, and one of the whole
window for 64 ms.

The t437 fix is the model: make the cost follow the pixels changed and
not the length of the list, with the exact-pixel comparison against the
unoptimised result as the test. `region_algebra` took 1.9 s on 2,048
thin columns, so it is part of the problem and not the tool.

Added on 2026-12-26, measured by the review of t437: one fill of 40
rectangles with `IncludeInferiors` in a 4K window held every other client
for 44 ms.

## t442

Read on 2026-12-26, not run: CopyArea from a shared-memory pixmap does
not reread the segment, so it can copy pixels older than the client's
last write. No probe exists. First write the failing test: a client
writes to its segment, then copies from the pixmap without a Present in
between, and the copy must show the new bytes if X.Org's does.

## t449

**Closed on 2026-12-27.** It is the fault that [t425](#t425) fixed the next morning (`678a19dc7`). `475f87ff` below is the
digest of the program, not a commit, and that program was built before the fix. The rerun that passed had the fix, so it
was not timing. The step from the kept journal to t425's case was read from the test's source; the old program was not
run again. The line that ends the service stays, for a failure inside the service itself.

Seen once on 2026-12-26, during the XTS Xlib3 run for t420, on the host
built from `475f87ff`: the Sophia host ended with "X11 dispatch ended
with unpublished authority effects" (`server.rs:364`, the path a session
uses). It happened at XCloseDisplay purpose 14, where a client closes
and Xlib then reports a fatal I/O error. So one client ended the X
service for all. One rerun on the code of `d7eed33b3` finished 109 of
109 with the host alive, so it depends on timing. The cause is not
known and nothing is fixed. Evidence:
`~/.local/state/t331/t420/step3-sophia/t420-xlib3/host.log` and the
journal beside it. Next: repeat it under load with a host that names
the request, then decide whether effects left unpublished at a client's
close should end the service at all.

## t450

Left by t437 part two. A large Present is copied on one worker thread.
A client whose file is on a filesystem that never answers a read holds
that worker for good: a thread blocked in a positioned read cannot be
stopped on any host Sophia targets. Other clients' small Presents go
on; their large ones wait. `ClientFile::attach`
(`sophia-sysv-shm/src/lib.rs:321`) checks neither the file's type nor
its filesystem. Read, not run. Ways to bound it: refuse files that are
not anonymous memory, or give the read its own thread and let the
worker move on after a deadline, at the cost of one stuck thread for
each such client.

## t452

**Closed on 2026-12-27.** t479 (`20c4e6e42`) cured one cause of exactly
this fault: a grant asked for while Session started another program was
refused, and now it waits. With Session's launch holding the lock for
20 ms, the old lock failed 20 of 20 runs and master passed 20 of 20. In
those failures both requests were refused; in the recorded ones at least
one was. This is not proven to be the cause on the days it was seen: a
passed deadline or an asker that has gone gives the same answer. Two
earlier comparisons showed nothing: 240 runs under load, and 40 with the
lock held in `Pool::reserve`, where one issuer's requests never overlap.
If it comes again, the test prints the reply.

**Probably cured, 2026-12-27, by reading.** Before t479 (`20c4e6e42`) two requests at once collided on the shared
launch number, and the loser got a valid reply without a grant. All kept failures, those of t417 too, are older than
that commit. To settle it: run the isolation test under load on master, and again with only that lock put back as the
control. If the control alone fails, close this task.

sophia-session's `independent_observer_isolation_child` sometimes fails:
its first participant sends two `issue` requests at once on two
connections, and one result comes back without a grant
(`grant_isolation.rs` lines 153 and 154). The other participants then
time out at line 143 and the parent at line 79. Seen in
`~/.local/state/t331/t364-console-r1Gyq1qc/supervised-session.log`
(2026-12-21), `~/.local/state/t331/t040/session-3-with-t410.log`
(2026-12-25), `~/.local/state/t331/master-recheck-b63a717e6/log` and
`~/.local/state/t331/t447-ab-isolation/hostlayer-15.log` (2026-12-26).
The cause is not known. `Issuer::issue` in
`crates/sophia-session/src/namespace_launch/issuer.rs` returns `None`
from many places without saying which, so first make the refusal name
its reason, then repeat the test. If a real client can meet this, it is
a fault in Session and not in the test.

## t454

Seen on the wire on 2026-12-26: `ShapeRectangles` sends `ShapeNotify` to
the client that set the shape, although it never selected the event
(`dispatch/extensions/shape.rs`, `change_output`). Only clients that
selected it with `ShapeSelectInput` should get it.

**Closed on 2026-12-28** at `221ef219b`. `ShapeNotify` goes to every client
that selected it on the window, the one that set the shape only when it
selected it too, and a client's selections end with its connection.

## t455

Found on 2026-12-26 while fixing t437, and older than it: the same test
gives the same pixel counts on `d4dad2fee` and on `908dfedf0`. A Present
into a child window ignores the child's size, its ancestors, the windows
above it and whether it is mapped. The test is
`crates/sophia-x-authority/tests/present_child_clip.rs`. Before the fix
its control passed and five cases failed:

| Case | Pixels changed that should not be |
| --- | --- |
| Pixmap larger than its child | 1,300 |
| Negative offset | 1,144 |
| Child larger than its parent | 1,606 |
| A sibling above the child | 900 |
| Child not mapped | 1,800 |

Cause: the Present copy passes `XPresentStacking::default()`
(`runtime/present_copy.rs`), where ordinary draws pass
`present_stacking(...)`, which holds the clip and the windows above.

By reading only: the copy is cut to the toplevel's image and the window
must be in the caller's namespace, so one toplevel cannot paint over
another. It matters where one client embeds another. Also by reading
only: the DMA-BUF path publishes the child's buffer as the toplevel's
content with the child's extent, which needs its own test.

Fix: cut the areas to the child's visible region before the copy,
nothing if it is not mapped, and make that region one of the values
rechecked after a copy outside the lock. It lands before part three of
t437, which changes the same code.

Mapped children of the window must stay on top as well, not only the
windows above it: X.Org copies a Present with a fresh graphics context
(`present_copy_region`, `Xext/present/present.c`), whose default
`ClipByChildren` (`dix/gc.c`) selects the window's clip list
(`mi/migc.c`).

### What a Present changes, built on 2026-12-26

A Present copies its areas cut to what the window's ancestors leave of
it, without the parts that mapped windows over it or inside it hide
(`present_visibility`). Hidden pixels keep what the toplevel's image has:
they are not copied again from the other window's own buffer, which can
be older than what that window presented. An InputOnly window hides
nothing, and a shaped one only what is inside its shape. What is visible
is one of the values a large copy is checked against, so a window mapped
over it meanwhile costs a try and no wrong pixel.

A Present to a child of which nothing is visible publishes nothing. It
ends as a Skip, and the client gets its Complete and Idle events. A
toplevel that is not mapped yet still takes its Presents, as before.

Seven older tests, in `present_source.rs`, `present_cpu_damage.rs` and
`dri3_dispatch.rs`, presented to a child they never mapped and expected
to see it. The child is mapped now; what they check is unchanged.

**DMA-BUF.** The same gap is in that path, and only a part is closed
here. A buffer for a window nobody can see replaced the whole picture of
the toplevel; now it publishes nothing. What remains, by reading: a
partly visible or oversized child's buffer is placed at the child's
offset and cut only to the toplevel (`production_present_scheduler.rs`),
and it replaces the toplevel's content instead of lying in it. To close
that, the visible region has to reach the renderer with the submission,
and a surface has to show a buffer over its own pixels. Both are outside
the X authority; t459 holds them.

**Also not covered.** The child's own shape and those of its ancestors
below the toplevel do not cut a Present, as they do not cut an ordinary
draw today. The toplevel's shape does.

### Closed on 2026-12-26

Landed on master as `416f566e3`. The full check of that commit passed on
bean-void: 10,765 tests, none failed, 290 ignored. That host has no GPU, so
buffer age and GLX/EGL pixels were not proved there. The comparison with
master under load broke one of its own rules; t458 tells why. The DMA-BUF
part of the exit moved to t459.

## t456

**Merged into t441 on 2026-12-27** by decision of niltempus. The description below stays valid.

Found on 2026-12-26 by the review of t437. Dropping the last reference to
a large image gives its memory back to the kernel, and that takes time in
proportion to its size. Two places still do it while the runtime is
locked:

- A Present that is skipped or cancelled drops its images there. A
  Present that completes leaves that to its worker; these two have no
  worker left to take it.
- `free_pixmap` (`runtime/render_resources.rs`) drops the pixmap's
  software image there (`software_buffers.remove`).

Both are from reading the code. Measure first: one `FreePixmap` of a 4K
pixmap and one cancelled 4K Present, with another client's wait as the
result. If it matters, one way to hand images to be dropped outside the
lock should serve both.

## t457

**Merged into t458 on 2026-12-27** by decision of niltempus. The description below stays valid.

The X authority test
`cross_namespace_executor_installs_property_and_notifies_requestor`
(`tests/x11_wire/clipboard_frontend.rs`) hung for 50 minutes on
2026-12-26, on master, in one of the first two runs of the t455
comparison with 24 busy loops beside it. How often it happens is not known.

A second hang the same day, on the t455 branch and under load, was in
`listener_groups_transfer_clipboard_through_the_portal`. It had not ended
after 90 seconds and was stopped. By the t455 author's reading it runs the
same test body with listeners. That makes one hang on master and one on the
branch; the 60 paired rounds had no other. Evidence:
`~/.local/state/t331/t455/hang-branch-5`.

Both X clients were still connected with nothing unread on any socket.
The test thread and its server thread each waited on a futex. That fits
the two waits in the test that have no time limit,
`request_receiver.recv()` and `coordinate_receiver.recv()`: both wait for
the selection request to be reported. It is a reading, since no stacks
could be taken. Evidence: `~/.local/state/t331/t455/hang-master-1`.

One order the test leaves open: it sends `SetSelectionOwner` without
waiting for a reply and then lets the other client ask for the selection.
If the request is handled first, there is no owner and no report. The
requestor should then have had an unread refusal, and it had none, so this
does not explain everything seen.

Reproduce it under load with stacks. Give both waits a time limit, so a
hang names itself, but do not count that as the fix: first settle whether
the test or the authority loses the request.

## t458

**Also covers since 2026-12-27:**

- [t439](#t439): the vkcube admission smoke
- [t457](#t457): the clipboard test that hangs; the authority may lose a request
- [t477](#t477): a bwrap process that stayed behind
- [t508](#t508): tests that fail on a busy disk

From t194: five more tests failed under load, listed in its text. Look at each with the rule that is decided here.

The private runner charges each step against a time allowance and refuses
a step once it is used up. The time is read from the wall clock, so a step
also pays for the time its thread waited for a processor. A refused turn of
the service does nothing and a later turn tries again. Several X authority
tests take one step, expect its effect and do not look at the refusal, so
they fail on a busy machine.

Found on 2026-12-26 while comparing the t455 branch (`f02babbb5`) with
master (`bdb3209ad`). In 60 paired rounds these two failed 3 times each on
the branch and never on master, which broke the comparison's fifth rule.
That result stays recorded as failed:

- `a_routed_control_stays_charged_until_its_record_retires_and_then_exactly_one_credit_returns`
- `frozen_replacement_refuses_original_without_effect_and_handover_retains_waiting_rows`

Run alone, 300 pairs for each test, failures on the branch and on master:

| Setup | First test | Second test |
| --- | --- | --- |
| One core for both sides and 8 busy loops | 5 and 3 | 1 and 4 |
| One core for both sides, no loops | 98 and 88 | 101 and 96 |
| A free core for each side | 0 and 0 | 0 and 0 |

The second row was meant as the control and failed as one: two runs on one
core starve each other. The third is the control that replaced it, with
its rule fixed before the run. Every failure printed a refusal of this
allowance: `TimeExhausted`, or `CleanupTimeReserved` when only the part
kept for cleanup was left. So the cause is the allowance, on master as on
the branch. Evidence: `~/.local/state/t331/t455/bean`.

Settle two things:

1. Whether the tests should try again after `retry_after`, as the service
   does on a later turn, and which other tests ignore a refusal.
2. Whether charging time a thread did not run is what we want. It bounds
   how long other work waits, but on a loaded machine it refuses steps that
   did little. Per-thread processor time is a host feature: name what each
   supported system has before choosing it.

Do not raise a limit to make a test pass.

## t459

A client that presents a DMA-BUF to a child window can still change pixels
outside that child. Any DRI3 client with a mapped child window can do it:
GL and Vulkan programs that draw into a child, or a program embedded in
another's window. t455 closed only the case where nothing of the child is
visible. By reading, not shown by a test:

- The buffer is placed at the child's offset and cut to the toplevel, not
  to the child, its ancestors or the windows above it
  (`production_present_scheduler.rs`).
- It becomes the toplevel's content, so what the toplevel shows around the
  child is replaced and not kept.

It stays inside one toplevel: the target is cut to that surface's
geometry, and the window must be in the caller's namespace.

What the renderer must know with each submission:

1. The part of the child that can be seen: its rectangle, cut by its
   ancestors, without the windows above it and its own mapped children. The
   X authority has this already (`present_visibility`).
2. That the buffer lies over the toplevel's own pixels, so both are needed
   for a frame, and which of the toplevel's pixels are newer.

A window mapped or moved over the child after the Present changes the first
without a new buffer, so it cannot be fixed at submission. Direct scanout
has to refuse such a frame unless the child covers the whole toplevel.

First write the failing tests: a sibling over the child, a child larger
than its parent, and a toplevel that draws beside its child. Keep
`child_dri3_present_projects_onto_the_managed_toplevel` passing; Firefox
presents that way.

Done when those tests pass for DMA-BUF with the same pixels as the shared
memory path, and a run with a real GPU shows it.

## t462

**Merged into t441 on 2026-12-27** by decision of niltempus. The description below stays valid.

Found on 2026-12-26 while measuring part three of t437. Two ordinary
requests copy whole images while they hold the runtime lock, and every
other client waits. The goal is that of t437: another client waits less
than 16.7 ms. It is NOT met.

Measured with timers on bean-void, a WSL2 guest, release build, one run,
toplevel 4096x4096. The thread worked for nearly all of that time, and no
hold had a major fault:

| Request | Child 4096x3000 | Child 4096x560 | Minor faults, large child |
| --- | --- | --- | --- |
| Mapping the child, which has no background | 49.5 to 72.7 ms | up to 12.8 ms | 24,002 |
| The first draw in the toplevel after the child's first Present | 34.9 to 48.2 ms | not seen over 10 ms | 12,646 |

The timers name the lock and not the request. Which request it was
follows from the fault counts and from reading:

- **The map.** `retain_pixels_beneath_window` reads what the parent shows
  there into new memory and then writes that into the child's new image.
  That is two copies of 12,000 pages. A child with a background pixel or
  tile takes another way: its image is painted whole, and
  `overlay_mapped_children` copies what is seen of it into the toplevel's
  image. That was not timed.
- **The draw.** The toplevel's image is only as large as what was
  presented, here 4096x3160. A draw by the owner needs all of 4096x4096,
  so `present_window_damage` makes a new image and copies the old one:
  12,640 pages.

Neither is t437's: it copies for a Present, and part three changes
neither path. In a new 64 MB window without children the map and the first
pixels take 0.1 to 0.3 ms.

First steps:

1. Time each request by itself, on master, with and without a background,
   and confirm the two paths.
2. For the draw, see whether the image can have the toplevel's full size
   from the start, so that it never grows. The memory is not touched until
   something is drawn there.
3. For the map, see whether one of the two copies can go, and whether the
   memory can be made before the lock is taken.

Copying in slices, as t437 does, does not fit as it is: a request has to
be finished before the client's next one, so it would need several holds
of the lock with a check between them. Without the page faults the copies
themselves stay under the lock, an estimated 10 to 20 ms for the large
child, so step 3 alone may not meet the goal.

Evidence: `~/.local/state/t331/t437/part3-holds-4.txt`; the test is
`flood_into_a_large_toplevel` in `measure_large.rs` beside it.

## t464

From t471, 2026-12-27: when the focused window is destroyed, the private input path still ends with no focus, where
the ordinary path gives it to the nearest ancestor that stays.

Found on 2026-12-26 while closing the key delivery faults of t386. A real X
server decides once who hears a key, over the selections of all clients. We
decide for each client by itself.

Measured with keys sent through XTEST to Xvfb 21.1 and to our X authority
(0faffa0dd). Three nested windows, a > b > c, belong to client 1. Client 2
selects on a. Each case ran with the focus on a, b, c and PointerRoot, and
with the pointer in c, b, a and outside. "Core" and "XI2" are key press
selections:

| Client 1 | Client 2 on a | Focus, pointer | Xvfb | Sophia |
| --- | --- | --- | --- | --- |
| core on a | core | a, any | both | both |
| XI2 on a | XI2 | a, any | both | client 1 only |
| XI2 on a | core | a, any | client 1 only | both |
| core on a | XI2 | a, any | client 2 only | client 1 only |
| core on b | core | a, in b | client 1 only | both |
| core on c | XI2 | a, in b | client 2 only | nobody |
| core on a | core | b, any | nobody | client 2 |
| nothing | core | b, any | nobody | client 2, and each key is held up |
| nothing | XI2 | a, any | client 2 only | nobody, and each key is held up |

The rule in Xvfb: walk from the pointer's window up to the focus, then ask
the focus once more, as t386 does for one client. At each window ask XI2
first, over all clients, then core. The first window with a selection of
either kind ends the walk, and every client with that kind there hears the
key.

So a second client hears core keys it should not, among them keys for a
window below the one it selected on, which has the focus. It hears no key
it selected through XI2. And when the client that owns the window selects no
key, each key waits out the five-second allowance for a client that is still
starting. The last two cases reached the probe's time limit; they show the
rows above and were not run to their end.

Today the router sends the key to the owner's writer, and to others by their
core selections; each writer then does its own walk
(`connection/writers/key_target.rs`). The decision needs all selections at
once, so it belongs in the router.

Key releases, grabs and namespaces were measured the same way at bc5eddbae,
each case with the focus on a, b, c and PointerRoot and with the pointer in c,
b, a and outside. All of it is about clients of one namespace, except where
namespaces are named. The sets for one client and for namespaces ran once, the
others twice.

A release follows the rule above by itself, whatever its press did: with core
press on b for client 1 and core release on a for client 2, Xvfb gives each
client its half. Sophia has the same faults for releases as for presses. When
the owner selects no key at all, a client that selected XI2 hears nothing, and
the key is held up.

With a grab, only the client that grabs hears the key in Xvfb. In Sophia:

| Case | Xvfb | Sophia |
| --- | --- | --- |
| Passive grab, core or XI2; another client selects core releases | the grabbing client only | the other client hears the release (t467) |
| Client 1 holds the keyboard; client 2 has a passive grab on the key | client 1 | client 2 |
| Client 1 has a passive grab on the key; client 2 holds the keyboard | client 2 | client 1 |
| Passive grabs of client 1 on c and client 2 on a | client 2, the outer window | client 1, the owner |
| A core and an XI2 passive grab on one window | both accepted, XI2 hears | the second is refused with BadAccess |
| Owner events, client 2 grabs on a and selects on a, focus on b | the grab's own kind | the kind client 2 selected |

Two faults do not need a second client. With the focus PointerRoot and the
pointer over the root window, nobody hears a key: not a client that selected on
the root, nor one that holds the keyboard. And a passive grab on a window that
is neither on the way to the focus nor on the way from the focus to the
pointer took the key.

The second is done, and with it the nested grabs of two clients. A press now
takes the first passive grab from the root down to the focus and, when the
pointer is inside the focus, on down to the pointer's window. The router reads
the focus from a copy in the input authority. The runtime writes its own
record first and the copy second, both under its lock, so a key waits for no
request, and a key that races a focus change finds the focus from before it or
from after it. The private path sets its focus without the copy and routes its
keys by itself; it is unchanged. Against Xvfb 21.1, 14 of the 20 differing
cells of the one-client set are gone; the other 6 are the first fault. Of the
250 with grabs by both clients, 130 are left: a held keyboard against a
passive grab, core against XI2 on one window, and the first fault.

Found with it: when the window with the focus is destroyed and its revert-to is
Parent, the focus becomes None. Xvfb gives it to the nearest viewable ancestor.
Unmapping the window is right. That is t471.

The first is done for XTEST. With the focus PointerRoot and the pointer over
none of its windows, a key goes to the root window of the injector's namespace:
to the client that holds the keyboard, else to a passive grab on the root, else
to those that selected it there, through XI2 if any did. With the focus None,
only a held keyboard hears it. The namespace is the connection's own, no
request names it, and no other namespace hears the key. The reserved chord is
refused there as elsewhere, and a frozen keyboard holds the key back. The
one-client set matches Xvfb in all 160 cells; of the 250 cells with two grabs,
120 are left, none of them over the root. The private path refuses such a key,
as before.

A physical key is unchanged. With no window focused the Session drops it before
the X side sees it and counts it as `no_focus`, so over the empty desktop no
client hears a physical key, one that holds the keyboard included. This is from
the code and the engine's focus test. Which namespace should hear it is a
decision for the owner.

Two faults found with it are fixed. A motion onto the bare root was dropped
while the pointer had been over no window yet, so queries and the next XTEST
key went by the position (0, 0). It is now kept, and told to a pointer grab's
client or to those that selected motion on the root, in the injector's
namespace only. And where the Session places the windows, a key with the focus
PointerRoot goes to the window the last motion was in; it was dropped.

Left: a pointer grab that starts while the pointer is over the bare root, and
has been over no window, sends no EnterNotify to the grab window. Xvfb does.

The held keyboard is done. While a client holds the keyboard, by GrabKeyboard,
XIGrabDevice or a passive grab that took a key, it hears every key and no other
passive grab starts. A grab that ends while the key is down starts none either;
the next press does. Of the 120 cells with two grabs 30 are left, all of them a
core and an XI2 passive grab on one window. With the grab ending while the key
is down, 80 of 112 cells match. In the other 32 the focus is below a window
where the second client selected the release, and it hears it: the selection
fault in the first table, not the grab.

Which clients of another namespace hear anything is not part of this decision:
none do (t468).

An ungrab of the wrong kind ends a grab. In Sophia XUngrabKeyboard also ends
an XI2 grab and XIUngrabDevice a core one, and a release after it reaches other
clients. Xvfb ignores such a request.

First step: say where the router reads every client's selections and grabs and
under which lock, and what the startup allowance waits for when another client
has selected.

Done when a test with two independent clients gives Xvfb's answer in every
case above, no key waits when some client selected it, and no client hears a
key from another namespace.

## t465

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. A control for a surface
its client lacks, or whose client has left, is answered once and the service goes on (b43f79f1e, 32abe9396); each case
has a test. No caller outside tests exists yet.

Found on 2026-12-26 while settling a test failure of t386. A private control
names a client and a surface. `PrivateInputHandle::submit_action` checks that
the client is connected, not that it has the surface. No caller outside tests
was found, but the function is public.

What happened when the client did not have the surface, measured at
2d92e7981:

- Between the client's registration and the setting of its control source, the
  control was let in as if the check had passed. A `ClearFocus` took the focus
  from another client.
- Once the source was set, the check failed as a routing error, and a routing
  error ends the private service. Every client lost its connection and no
  acknowledgement came. A surface destroyed while its control waited to be
  routed did the same.

The router now looks for the surface in the client's own table before any
effect. If it is not there, or the source is not set, the control is answered
with `UnknownSurface` through its completion record. If the acknowledgement
channel is full, the answer stays owed on the record.

The same routing errors ended the service when a client simply left:

- A control waited for a client that disconnected before it was routed. It is
  now answered with `ClientGone` through its completion record.
- The focused client left and the focus then moved to another. The departed
  client stays the focused one until no client is connected, so this happened
  every time, not only in a race. It is now sent nothing, and the focus moves.

A control that already reached the departed client's writer is not answered.
Its record is held as abandoned until its cleanup, as before.

Done when each case above is answered once, for every kind of control it can
happen to, while another client stays connected and keeps its focus, and the
service then still routes controls.

## t467

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. The release of a key
taken by a passive grab reaches the grabbing client only, core and XI2, in both directions (bc4a992e2). An ungrab of
the wrong kind still ends the grab; that is already in t464's text.

Found on 2026-12-26 while measuring t464. A client takes a key with a passive
grab, as a shortcut does. Another client of the same namespace that selected
core key releases did not hear the press, but heard the release, and so learned
which key was used. It happened for core and XI2 grabs, whichever of the two
clients owned the window.

The router ended the grab before it asked whether a grab confines the event to
one client. It now uses the grab under which it resolved the key, for the press
and the release alike.

If the grabbing client ends the grab while the key is down, a core one with
UngrabKeyboard or an XI2 one with XIUngrabDevice, the release goes to the clients that selected
it, also to one that did not hear the press. Xvfb does this, and Sophia did
already. Taking back only the passive grab does not end the active one.

Not fixed here: in Sophia each of the two requests also ends a grab of the
other kind, and the release then reaches the other client. In Xvfb such a
request does nothing.

Done when a release under a passive grab reaches the grabbing client only, for
core and XI2 grabs in both directions, and a release after the grab was ended
goes where it goes in Xvfb. Which window's selection counts in that last case
belongs to t464.

## t468

Every namespace has the root window under one XID, so a window alone does not
say whose event it is. The registry keeps the namespace of the client with each
core event selection, and every lookup names the namespace in which the event
happened. The argument is required, and no caller passes a wildcard. Finding a
client that redirects a request uses the same lookup.

Guaranteed now, for core events: a client hears only what happens in its own
namespace, on the root as on any other window, and a redirect applies only to
requests of the namespace that selected it.

Tested on sockets with two Confined namespaces, each case also in one namespace
where the events must arrive: keys, buttons, motion, window structure, root
properties, SendEvent to the root, focus and keymap notices, the windows of a
departed client, and the redirect of a map, MapSubwindows, configure and
circulate.

The same review for what does not use this lookup, by kind:

- Within the namespace: KillClient, which finds a live client, a retained
  range, and with AllTemporary every temporary range, only in the requester's
  namespace, and answers any other resource with BadValue; every Present
  notice; the do-not-propagate mask; XI2 selections, core and XI2 grabs and
  GrabServer; XFixes selection and cursor notices; selection owners and their
  notices; MappingNotify; focus and pointer state; root properties and the root
  cursor; and the private path.
- To the requesting or owning client only: ShapeNotify, XKB notices. Bell sends
  no event, and there is no Damage extension.
- By a window or a client that belongs to one namespace: the clipboard's
  recipients, save-sets and window parents. The portal carries a transfer
  between namespaces on purpose, under its grant.
- To every client that asked, in any namespace: RandR's screen and output
  notices. They describe the outputs, which all namespaces share.

The lookup of the client that holds a resource requires the namespace too, as
do the lookups of retained ranges and Present selections.

Tested in the same way: KillClient of a live client, of a retained range and of
all temporary ranges, and PresentNotifyMSC on the root. The other Present
notices are tested at the registry, and so is the mask: nothing propagates past
the root, so a client cannot observe whose mask is on it.

Done when each kind of delivery is listed as filtered or not shared, with a
test for every one that needed a change.

## t470

Found on 2026-12-26 under t444, from a test that failed on a busy machine:
`a_stalled_private_reader_is_contained_while_a_healthy_peer_continues`.

The private input service keeps a record of each scroll and motion event it
has sent, in a store with `input_capacity` places. A later service step frees
a record once it has seen that the event was written, one record per step. The
sender is told before that and sends its next event. When the service has used
up its 2 ms for the interval, the steps fall behind and the store fills. The
next event is then taken, refused with `NoCompletionCell` and answered with
`RouteRejected`. The client loses that event and keeps its connection. A slow
client is not needed for this, only a busy service.

Measured at dee94406f under load, 48 runs each: with the test's four places
the event was rejected in 7 runs, always for this reason. With 256 places it
was rejected in none.

The live session does not reach this today, as far as reading the code shows.
It sends keyboard, pointer and XTEST input by the other route. Only the
`native_input_conformance_host` example and tests start the private service.
It has to be right before it carries real input.

A full store must answer `Saturated` before the event is taken, as `submit`
does for a full completion cell. More places would only hide the fault.

Done when a full store refuses the event before it is taken, the sender can
send the same event again and it arrives once, and the test above passes under
load without a rejected event.

**Done on 2026-12-26.** A full store refuses the event before it is taken, the
sender is told when to try again, and the event then arrives once. The test
passed 48 of 48 runs under load, where 22 of 48 had failed before.

## t474

Done on 2026-12-26, for the same store as t470. Every final answer to a motion
or scroll event frees its place, whatever the answer is.

## t475

Done on 2026-12-26, for the same store. One client holds at most a third of the
places. The limit counts the client that receives the event.

## t471

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. The focus of a
destroyed window goes to the nearest ancestor that stays (bda076260); 23 of 24 cases match Xvfb and the other differs
on purpose. The private input path still ends at None; that is in t464 now.

A window that had the focus and was destroyed left the focus at None when its
revert-to was Parent. No client hears a key then, and no passive grab fires,
one on the root included, until something sets the focus again.

The focus now moves before anything is destroyed, once, to the nearest
viewable ancestor that stays, or to the root. This holds for the window alone,
for a subtree, for DestroySubwindows and for the windows of a client that
leaves. PointerRoot and None as revert-to were right and are unchanged.

The Session covers a part of this on the desktop. When a window it had focused
closes and the window manager names another, it sets the focus there, and with
its own focus requests the revert-to is PointerRoot. This is from reading the
code, not from a run. It does not cover a client that gives the focus to a
window inside its toplevel, or to a second toplevel of its own, and then
destroys that one: the Session's focus has not changed, so it sends nothing.

Checked against Xvfb 21.1 with 24 cases. One differs, on purpose: when a client
leaves and the focus window has a lower number than its parent, Xvfb frees it
first, moves the focus to the parent, frees that, and ends at None. Here the
focus goes to the ancestor that stays.

Two things are left. The private path settles its focus inside the
destruction, one window at a time, and still ends at None with Parent; it needs
the same rule before it carries real input, as with t470. And
FocusOut and FocusIn come after DestroyNotify here, before it in Xvfb; their
windows and details are the same.

## t473

Synthetic pointer input reaches only the windows of the injector's namespace.
Over a window of another namespace, or of none, it acts as over the bare root
of its own: the position is kept there, and nobody abroad hears of it. Such a
window still covers what lies under it, so nothing is clicked through. A drag
stays with the window it began on until the last button is up. An injector in
the shared group is held to the same rule. Keys were already limited so.

XTEST is off unless a session is started with `--admit-xtest`, for one group.

Checked with two X clients in two namespaces behind the live session's own
injection policy and pointer scene: motion, key, click, drag, and a click after
a drag, with the focus on the window and on the root, for confined and shared
groups in each role.

## t477

**Merged into t458 on 2026-12-27** by decision of niltempus. The description below stays valid.

Seen once on 2026-12-26: a native session and CLI test run in
`~/dev/sophia-ledger`, started at 21:22, left a `bwrap` process behind. It had
started at 21:26:28 to run `/usr/bin/sleep 30` with `--die-with-parent`. At
22:42 it was still there, idle, with no child and with process 1 as its
parent. It was there a second after TERM, and KILL ended it. The run itself
had no failed test. Which test started it and why it stayed are not known. The
same suites left nothing behind in a run at 22:50. If it comes again, read its
`/proc` status and signal masks before ending it, and name the test.

## t480

`unchanged_projection_is_allocation_free_and_every_content_field_is_compared`
counts the allocations of its whole process, so one made by the test harness on
another thread at that moment counts too. On 2026-12-26 it failed in 22 of
24,000 runs. Count only the thread that runs the test, and keep a control that
allocates on it and must fail.

## t479

A launch, and a grant of an issuer, waits for its number instead of being
refused as if Session were full. Session and the issuers' workers take their
numbers from one counter, and a counter that was only busy for a moment
counted as no capacity. A full session is still refused, and cleanly.

Taking a number and queueing its command stay one step, because the login
owner accepts numbers only in rising order. Nothing in that step blocks: a
worker counts, puts one command in a bounded queue without waiting and rings
the owner. So Session's owner loop waits for no more than that. A test holds
the counter from another thread, once for a launch and once for a grant.

Seen once, in a session test run of 2026-12-26 beside another build.

## t482

On 2026-12-27, 19 of 20 drags in a guest with two mice ended early. On
2027-01-01 Mason reported intermittent selection in Kitty on the x13.
The session logged 38 refusals with `reason=device`. The log does not name
the devices or say which events accompanied the failed selections.

A button press owns its drag until the matching release or cancellation.
While the button is down, a second libinput pointer on the same seat can
move the selection. Keep the motion device in the event. Keep the original
device responsible for the button, including the release owed if it leaves.
A different device's button or axis still cancels the drag. Explicit grabs,
agent and XTEST input, output bounds, the presented target and application
scope keep their existing checks.

For [Sophia 0.1](queue-01-critical-path.md#sophia-01), demonstrate the split
press and motion in the X and native routes, including deferred motion,
a foreign button, a removed device and synthetic input. On the signed x13
build, hold the top left button and move a finger on the pad across known
text in Kitty. Release, copy and paste it, then repeat with the pad alone.
Record the build, gesture and pasted text match. An interrupted selection
or a stuck button keeps this task open. The [routing evidence](../investigations/u7chyvgb-text-selection-with-a-trackpoint-button-and-touchpad-motion.md)
separates the regression tests from the laptop check.

## t483

The last step of a login takes the namespace registry, and so do a launch and
the publication of its grants. Each was refused when another thread held the
registry at that moment, for example for an X client that connected. The
application then ended at its start.

They wait for the registry instead. So a holder may only read and change
memory: whatever can block, such as the wait for a grant's deadline, happens
before or after. The registry is always the last lock that a thread takes, and
the time spent waiting counts against the login's own limit.

Seen once in a guest on 2026-12-27, with two others running beside it.

## t484

With focus by hover, Engine's focus moves first and the client's follows. In
between, every button event was dropped. A quick click after the pointer entered
a window was lost. If the press went out just before, its release was dropped,
and an X client kept the button down.

A press over the window whose focus is on its way waits for it now, with any
button. A press that cannot wait is dropped together with its release, and a
client that has a press gets its release at once. Scroll events in that gap are
still dropped, each one whole.

Found on 2026-12-27 in a guest with the policy of the daily desktop. Of 72 quick
clicks over native windows 6 were broken before and none after. X windows have a
second cause, [t485](#t485): 19 of 72 before and still 17 after.

A native window has to acknowledge the end of its focus before the next one gets
its Focus. The press did not wait for that and came first, so an application that
acts only while focused ignored it. It waits behind the Focus now, and every
later step of the pointer waits behind it. If the focus moves on before the
window had it, the whole click is dropped.

## t485

A quick click between two X windows, with focus by hover, could go to the window
that the pointer had just left. That client got the press and never the release,
and the window under the pointer got nothing. The X side took the receiver from
the pointer's last window, which it recorded only when a client's writer had
handled the motion.

The registry records that window itself now, in the order of the events, from the
surface that Session chose. Passive key grabs use it too. It was always a window
of the same namespace.

In a guest with the policy of the daily desktop, 17 to 19 of 72 quick clicks were
wrong before and none after.

## t486

A login's agent without window inspection never got its grant. The owner saw the
review and the notice, and then the login said that the assistant is unavailable.

Session runs its private inspection service in every login with an agent. The
grant compared that service with the policy, so a service that nobody had asked
for counted as a mismatch. Nothing was ever granted too widely.

A policy without inspection now leaves the service alone: its agent gets no
inspection stream. A policy with inspection still needs the service, of exactly
the generation that the owner approved.

The login tests had started the service only for the focus agent, which has
inspection. They start it for every agent now, as Session does. Found on
2026-12-27 in a guest with the whole login.

## t487

When the pointer went from a window of one X client to a window of another, to a
native window, the bar or the empty desktop, the first client got no
LeaveNotify. A client's writer makes the crossings of its own client from the
events that it is sent, and it was sent nothing.

The registry now tells the clients that selected Leave, through core or XI2. The
detail is Nonlinear for another client's window of the same namespace. For
everything else it is Ancestor, as for the bare root, with the last position and
time that the namespace knew, so a client does not learn where the pointer went.
Under a grab the Leave waits until the grab is over.

Known limits: a client that selected no crossing on the root is not told when
the pointer goes on from another client's window to the bare root, so its next
Enter says Nonlinear where Ancestor is right. A move to no X window that meets a
grab in the registry is lost. Session's route leases should prevent that.

## t488

A held button does not carry an X client's input over another namespace, the
bar, a native window or the empty desktop: Session ends the lease there. The
client was not told and kept the button down, because the real release never
came to it.

The X side now ends such a drag for a client that holds the pointer only by its
press, as with a text selection, a slider or a button. The client hears that the
pointer left, then a release for each button that is down. Both carry a point
just outside the window, by its nearest edge. At the last point inside, the
release would click what is there, and without the Leave before it some toolkits
would click all the same. The real release that follows goes to nobody.

Nothing changes for a client with a grab of its own, by GrabPointer, GrabButton
or XIGrabDevice. It may be the source of a drag, and would drop on the last
window that accepted while the button is still down. That is t490.

Known limits: a second client that heard the press on the same window through
XI2 gets no release. If the end of a lease overtakes its own press in the
queues, the grab stays, as it did before.

## t489

An X client that had selected no keys got each key only after a wait of five
seconds, meant for a client that is still starting. Its other events stood
behind the key. The second key passed the limit of six seconds for a delivery,
and Session disconnected the client.

The wait is now 500 ms and happens once in a connection. It ends early when the
client selects keys. After it, a key that nobody selected is settled and not
written. A client whose first window never selects keys, a splash for example,
has then spent the wait. A second window that is still starting may lose its
first keys.

A client's input queue holds 64 events, and a full queue disconnects the client.
A moving pointer fills it in less than the wait. The writer therefore takes the
events off the queue while it waits, at most 1024, and writes them afterwards in
their order.

## t490

A client that drags holds the pointer by an explicit grab. When the pointer goes
to the bar, the empty desktop, a native window or another namespace, Session ends
the lease and the client hears nothing more. The drag hangs until the client is
clicked again. t488 gives the release only to a client with an implicit grab,
because a release alone does harm here.

What the toolkits do, read from the sources of GTK 3.24.52 and 4.24.2 and of
Qt 5.15.19 and 6.12.1, not run:

1. GTK 3 and 4 decide at the release by the last accepted action and target, not
   by the point (`gdkdnd-x11.c:3090`, `gdkdrag-x11.c:2130`). A release alone drops
   on the last window that accepted, for example moves a file into it. None of the
   four goes by the Leave event. Qt splits a release at a new point into a move
   and a release (`qguiapplication.cpp` 5:2151, 6:2393).
2. A motion to a point outside makes all four send XdndLeave to that window. A
   release after it drops nothing there.
3. While a client owns XdndSelection and drags between namespaces are enabled, the
   root names our proxy window through XdndProxy, so the empty space of the
   namespace is a target. GTK keeps its old action and Qt its old "can drop", and
   both send XdndDrop to the proxy. It lets nothing through, because a drop needs a
   target that accepted. But without an open drag it does not answer, and the older
   GTK 3 interface waits up to 300 seconds for XdndFinished (`gtkdnd.c:144`).
4. Qt keeps "accepted: move" after it left the target and then reports MoveAction
   although nobody took the data (`qxcbdrag.cpp` 6:175). A text field or an item
   view may remove what was dragged. By its source Qt does this on any X server
   when the button is released over the desktop. There the person let go; here they
   would only have touched the bar.

Plan:

a. At the end of the lease the client with the explicit grab gets a motion to a
   point where its namespace has no window, if its grab takes motion. The
   registry ends the gesture before it queues the motion; otherwise the XdndEnter
   that answers it could open a drag between namespaces.
b. The proxy without an open drag answers XdndPosition with a status that refuses
   and XdndDrop with a XdndFinished that failed. The refusal clears Qt's "can drop"
   and GTK's action.
c. The release follows when the person really lets go, or when the button can no
   longer be followed: lock, end of the control epoch, device gone, end of the
   client. Until then the button counts as down for this client alone. Normally
   the refusal of b has arrived by then.

Open: a root without our proxy sends no refusal, so Qt reports MoveAction there as
on any X server. What a client hears if the pointer comes back into its namespace
with the button still down has to be decided before c.

Tests, each with XGrabPointer and with XIGrabDevice, which is how both toolkits
hold the pointer:

- Over a window that accepted, then the end of the lease: the source hears the
  motion outside and no release. The release comes with the real one, once.
- The same with lock, epoch end and a departed device in place of the real release.
- A source that behaves like GTK and one that behaves like Qt: no XdndDrop reaches
  the last window, and both end cancelled.
- The motion opens no drag between namespaces, even if the source answers it at
  once with XdndEnter, XdndPosition and XdndDrop.
- The proxy answers a position and a drop without an open drag, and still answers
  nothing to a client that does not own XdndSelection.
- A grab that does not take motion hears none.
- Controls: without a, the GTK-like source drops on the last window; without b, the
  Qt-like source ends with "move".
- By hand at release acceptance: a real GTK and a real Qt program, dragged over a
  target to the bar and released there.

Also open, from the review of t488: a client that ungrabs during the press ends its
lease with Session at once. If the pointer then goes to the bar, no end of a lease
follows, and the button stays down in QueryPointer until its next click. A source
that drags without any grab counts as implicit in t488 and gets the release.

Also seen in a guest: a press in a native window, dragged to an X window and
released there. The native window hears the press and then the cancel, which is
right. The X window hears a ButtonRelease with state 0 and no press before it. A
release whose press went to no X client belongs to nobody. Test that drag, and
that the click after it arrives whole.

## t491

A native application closes its window, drops its connection and is still
exiting. If Session looks at that moment, it finds the connection's authority
gone and the process alive, calls the launch failed and sends the process a
termination signal. The desktop goes on and the window is gone, but the
application may lose what it was still saving, and a normal exit is recorded as
a failure.

Seen on Crunch on 2026-12-27, about 30 ms after a close, and before in guests.
Two other programs in the same login exited normally.

An application that ran and then disconnected gets a bounded time to exit. Its
grants and files stay closed during it. After the time, or at logout, Session
ends it as now. A launch that never became ready still fails at once.

Tests: a program that takes a moment after its disconnect exits with its own
status; one that never exits is ended when the time is over; neither can use a
grant or connect again in between.

## t493

A change of 64 by 64 pixels in a window sends the whole image to the graphics
card. At 2560x1440 that is 14.7 MB for 16 KB of change.

Every new CPU image gets a new pixel version. The renderer's texture cache knows
only "same version" or "other version", and for another version it uploads
everything.

| Path | What is known about the change | Where it is lost |
| --- | --- | --- |
| Native window | Engine gives the changed rectangle against the image used before, or none if that is not certain: `sophia-engine/src/window_image_queue.rs:111` | `sophia-backend-live/src/production_visual_runtime/window_images.rs`, `group`: the rectangle goes into the surface's content, while the pixels go to the registry as `Replace` without it |
| X window | The X side sends `PatchBatch`, up to 32 rectangles: `sophia-x-authority/src/software/presentation.rs`, `finish_presentation` | `sophia-renderer-live/src/cpu_buffer_registry.rs`, `apply_patch_batch`: it writes the patches into its copy, then gives the whole buffer a new version |
| Both | nothing any more | `sophia-renderer-native-egl/src/gl/cpu_cache.rs`, `draw_cached_cpu_layer`: the `tex_sub_image_2d` there always has the full width and height |

**Most of this has been written.** `f57bdec7c` and `f82b85320` on
`cpu/retained-cpu-texture-patches` (2026-11-27) do it for X windows. They stayed
out, because the saving on a real desktop was 0.69% and the limit was 5%. That
test changed 64x16 in a window of 512x512, a 1 MiB image at 30 frames a second.
The image here is fourteen times as large, at twice the rate. The result stands
for its workload and does not answer this one.

Take that change over to today's tree, and add native windows:

- A pixel version carries the version it was made from and the rectangle that
  covers every change since. The registry sets both, only after it has checked the patch.
- For a native image the registry does the same when the buffer has the same
  size, stride and format, and holds exactly the image that Engine's rectangle
  counts from. Otherwise there is no rectangle.
- The renderer updates a texture only if it holds exactly that earlier version in
  the same size and format. In every other case it uploads the whole image: first
  image, new size, skipped version, second output with an older texture, lost
  texture, a rectangle outside the image.

Several rectangles become the one that covers them. Two far corners then upload
nearly everything, as today.

An application that reports too small a change sees old pixels of its own
window. It sees nobody else's: the texture must hold its own earlier image.

This does not remove two other whole copies:

- **Native windows: the private copy at acceptance**,
  `sophia-runtime/src/window_image_copy.rs`. The contract allows a copy of the
  damage alone, with conditions of its own. That is [t494](#t494).
- **X windows: the registry's copy-on-write**, `apply_patch_region`, whenever a frame
  still reads the buffer. `cow_splits` counts it.

**Against niri this alone will probably not do for `small`.** In the t466 trial of
2026-12-27, one block, unscored, a small change cost snapshot 1575 us, direct 890 us and
niri 410 us per image. Direct already has no private copy, so about 685 us of
snapshot is that copy, and it stays. Only the copy of the damage alone removes it.

Hosts: the renderer uses desktop OpenGL, where the call and `UNPACK_ROW_LENGTH` belong
to the core, so no host needs its own branch. OpenGL ES 2 lacks the row length. A
renderer without it uploads the whole image, which is always correct.

Tests, each compared pixel by pixel with a full upload:

- native and X: change 64x64 at a corner, in the middle and at the last row and column,
  and check that the bytes uploaded are those of the rectangle;
- two changes between two frames, and a frame that was never drawn: whole upload or both changes;
- native: superseded, withdrawn and refused images, a new size, a new connection;
- X: replacement, change of format, a window behind another that comes to the front;
- two outputs that draw at different times;
- a context failure in between: the next upload is whole;
- a rectangle that is empty, negative or too large, and one that would overflow;
- `UNPACK_ROW_LENGTH` is back at zero afterwards, also after an error.

Measure before it lands: t466's runner without a screen, `small` and `fresh` at
1920x1080 and 2560x1440, before and after. `fresh` must not get slower. The runner
has to pass the fixture's rectangle on, which it does not do today.

Done on 2026-12-27. `small` at 2560x1440, without a screen and unscored: snapshot
1692 to 944 us per image, direct 821 to 169 us, and 16 KB uploaded where it was
14.7 MB. `fresh` is no slower. Several X updates between two frames still upload
the whole image. What is left of snapshot is the private copy, t494.

## t494

At acceptance Session copies the whole image of a native window into private
memory, even for a change of 64 by 64 pixels. In the unscored t466 trial of
2026-12-27 that was about 685 us of 1575 us per image at 2560x1440.

Copy only the changed rectangle when the reused private image holds exactly the
frame it counts from, under the conditions of the
[contract](../../sophia-shared-pixel-memory.md). In every other case copy the
whole image. An application that understates its change harms only its own window.

Needs [t493](#t493) to be worth its cost. Both come before the scored t466 run,
or its `small` series would have to be repeated.

Done on 2026-12-27. `small` on the snapshot path, without a screen and unscored,
server CPU per image: 534 to 167 us at 1080p and 1059 to 164 us at 1440p, with
16 KB copied in place of 14.7 MB at 1440p. That is about what direct costs. A
repeat of `fresh`, which copies whole images, showed no difference, on a busy
host. The runner copies in its own code by the same rule, so Session's own CPU was
not measured.

One difference from the contract's letter: whole copies end with the next accepted
image after a withdrawal, not with the next shown one. The pixels are right in both
cases, and nothing withdraws an image today. Settle it before anything does.

## t495

**Also covers since 2026-12-27:**

- [t496](#t496): the input guard

Retiring a used Assistant login refuses when the login was cut off and left its
X socket in `/tmp/.X11-unix`. Recognise a socket that this installation made and
that nobody listens on, name it, and go on. Any other socket still refuses.

If the Assistant login is deleted after [t472](rqyvas44-run-a-native-application-window-on-the-installed-crunch-desktop.md#test-the-demo-with-sophia-agent-on-crunch),
close this as dropped.

## t496

**Merged into t495 on 2026-12-27** by decision of niltempus. The description below stays valid.

The Assistant login's input guard gives up after 3 seconds. On a busy host,
opening the devices took up to 5.7 seconds on 2026-12-27, and one login ended
without a word. Give it a total deadline of at least 10 seconds, and print the
reason when it gives up. Test with a guard that is held for longer than the old
limit, and with one that never answers.

Dropped with t495 if the Assistant login goes.

## t497

**Pause done on 2026-12-28** at `e7f30b41d`: an agent waits while the person uses the desktop and for `quiet-seconds` after
it, and has to read `windows` again before it goes on. Passed in a guest with injected keys. Left: F3 and F4, the X windows.

Rule by niltempus, 2026-12-27, for the point left from t388: when the person uses the mouse or the keyboard, the agent
pauses, and it goes on when the person has stopped. Access itself does not end by that. The key, Pause, the time
limit, the lock and logout end it as today.

To settle in the design: how long the person must be still before the agent goes on; that keys and buttons the agent
holds are released at the pause; that the agent is told, and sees the desktop anew before it acts again, since focus
and windows may have changed; and that input which the agent sent before the pause is not played afterwards.

The owner wants one key to open the whole ordinary desktop to an agent, for
development, and not only the applications that t472 lists. It is an explicit
value in the desktop config, never the default. The lock, the greeter and other
logins stay out of reach.

Design first. X windows need a scope of their own, since a grant for a host
program shares native windows only. State what a program of the same user can do
while the access is on, and what cannot be kept out, such as a password typed in a
terminal. Name each public rule that this changes.

The owner approved the design on 2026-12-27: the whole desktop with terminals and
browsers, passphrase prompts kept out before X terminals can be reached, and the same
chord as t472, where the config decides how far it goes. The parts:

- **F1, done 2026-12-27.** With `reach="desktop"` an agent gets every native window, the
  start of every registered application, the window manager's named actions, and closing a
  native window by its name. A native recipe with `agent-access="never"` keeps its
  application out. The [limits](../../sophia-operator-security.md#the-whole-desktop) name
  what this does not hold back.
- **F2.** Screen capture, one image for each request, refused while access is off, under
  the lock, and while a window that is kept from agents is shown.
- **F5 done on 2026-12-27,** not installed. Part 1 keeps marked windows from an agent and from other X groups. Part 2 is
  `sophia passphrase` for gpg-agent. Both passed in guests with stand-ins. The real gpg-agent and pinentry have not run.
- **F5, before F3.** Pinentry started by Session with a recipe that keeps it from agents.
- **F3.** Keys and clicks to X windows, such as a terminal or a browser.
  Left as it is: an X program is not told when a native window takes the focus, so it may look focused meanwhile.
  Also left: after an agent's click, while the person's pointer is in no X window, the clicked program learns that the
  pointer left only when that pointer next enters an X window.
- **F4.** X menus, popups, scrolling and drags.

**On the critical path since 2026-12-28**, on niltempus's word: the `passphrase` entry on the desktop in daily use.
It needs a pinentry with a window of its own, installed by root, and gpg-agent set to `sophia passphrase`. A prompt in a
terminal cannot be kept from an agent. Try a common pinentry with a throwaway key in a guest first, and keep the old
setting at hand as the way back.

## t498

**Closed on 2026-12-27** at `c7fdb67e2`. Session asks Engine for images that nobody needs. A hidden window goes through
five sizes and shows the last (`application_rings.rs`).

The [contract](../../sophia-shared-pixel-memory.md) lets Session ask Engine to give an
accepted image back when a newer offer waits for its storage, or when a first answer is
outdated. `WindowImageQueue::withdraw` exists, and nothing in Session calls it. So a
hidden window that changes size is refused its third ring until it is shown. Its
picture stays and input goes on.

Call it in both cases. A withdrawal is also the first case in which the end of whole
copies after it matters, see [t494](#t494). Test a hidden window through five sizes, and
that it shows the last one when it comes back.

## t499

An agent account of its own on Crunch, with a graphical session that an agent drives,
apart from the owner's files, keys and desktop. The owner approved a written plan on
2026-12-27, and no account, root step or build. The plan is kept outside this
repository, since it is about one machine.

What Sophia would need: access that is on from login by a file which only root can
write, and which Session refuses for a process with supplementary groups. It comes
after t472 and before [t497](#t497).

## t500

Session sent a window's size and its input to the serving thread on two ways, and
the input could arrive first. An application then read Focus as the first event of
its window. Clients that insist on the size first quit at their start. In a test it
came first in 2 to 5 of 100 runs.

Done on 2026-12-27. The queue of a window gives nothing out before the window has a
size, and puts the first size before what waits already. The
[file contract](../../native-application-files.md) does not state this order. Settle
that with the SDKs.

## t502

Session scans the installed applications once in a login, beside the desktop. A
scan that took longer than five seconds, or that failed, ended the whole login. The
fault was found by reading. No login is known to have ended this way.

Done on 2026-12-27. A late scan is recorded once and waited for, and the launcher
and the dock start when it is done. A failed scan is recorded with a fixed cause,
and only the launcher and the dock stay off until the next login. Nothing scans
again within a login.

Two things stay as they are. The launcher key opens nothing while there is no
catalog, and only the log says so. A logout while a scan still hangs waits three
seconds and then reports a cleanup failure.

## t501

Two tests of the host check looked once whether a killed process was gone. On a busy
machine it could still wait to be reaped, and the test failed.

Done on 2026-12-27. The tests wait for up to two seconds and count a process that
only waits to be reaped as ended. The check itself did not change.

## t503

On 2026-12-27 one guest login of a release candidate ended by itself. Session's
owner loop returned an error before it had started the bar, and cleaned up. The error
text was not kept. That login began about 23 seconds after the guest did, where 6 to
10 are usual. Nobody knows what delayed it.

Its records exclude some causes. There is no page-flip stall ([t305](../investigations/3v4qwldr-rare-qemu-native-page-flip-hard-stall-after-successful-unlock.md#t305)),
no refused first picture and no mirrored output, and the scan of the installed
applications had not begun. More than 30 later logins, with a slow or a busy disk,
did not show the fault again. They did not repeat the long delay with the same mix of
release files either, so they do not show that it is gone.

Resume when it occurs again. Read `failure-cause` beside the session's journal first:
it holds the error text. The guest kit now prints it.

## t504

One folder below an application source that the user may not read made the whole scan
fail, and the launcher stayed off for the login. The fault was found by reading.

Done on 2026-12-27. The folder is skipped and counted in the log. Names that it could
hold stay masked in later sources. A source that cannot be read at all still fails
the scan.

## t505

On 2026-12-27 heavy builds kept the disk of an installed Sophia busy. The launcher's
first opening ended after 4.7 seconds without a picture, and its replacement took 16
seconds. Every further key press was refused meanwhile. A program chosen later was
not started, and the log gave no cause. That each launch scanned all applications
again is the likely reason; it is not proved.

Done on 2026-12-27. A launch checks only the chosen entry. An opening that is not
shown within five seconds is withdrawn, and the next key press starts afresh. A
launcher that keeps a closed opening is replaced. A refused launch records its cause.
The tests cover each rule. The installed desktop has not run this yet.

## t506

The tools that run the acceptance checks collect orphaned processes through Linux's
lists of child processes, and did not build on macOS.

Done on 2026-12-27. They build there and refuse such a run before it starts, as they
do on FreeBSD, whose own reaper does not list the children. Nothing changed on Linux.
FreeBSD was only checked by a cross build.

## t507

**Also covers since 2026-12-27:**

- [t511](#t511): Return without a match, and capitals

Session gives a launcher five seconds to release a closed opening, and then replaces
it (t505). That time starts only once the launcher has been sent the close. If the
launcher reads nothing and its outgoing queue is full, the close waits in Session and
the time does not start. The menu then stays closed until the launcher reads again or
its connection ends.

The fault was found by reading. No login is known to have met it. Give the unsent
close a limit too, and let it end in the same replacement. A test can fill the queue
as the tests for a deferred opening do.

## t508

**Merged into t458 on 2026-12-27** by decision of niltempus. The description below stays valid.

Two groups of tests can fail when the disk is busy. Each was seen once on 2026-12-27,
and every repeat on a quiet disk passed:

- the tests in `crates/sophia-cli/tests/client_resources.rs`, which give a whole session
  4 seconds;
- the `protected_popout_file_client` tests in
  `crates/sophia-backend-live/tests/support/lifecycle_tests/content_peer.rs`, which
  ended with `ContentCandidate(Stale)`.

The code under test had not changed, and other programs were using the disk. That the
load is the cause is likely and not shown. Find first which step was late in each. Then
wait for the state that the test needs, or give the wait more room, without
weakening what the test proves. If a stale candidate can also come from a slow disk
in a login, that is a fault of its own.

## t509

An observation, found by reading on 2026-12-27. No fault in a login is known from it.

A native window that grows out of its pixel ring asks for a larger one. Session can
refuse, for instance because the memory account of its recipe is used up. The client
knows this at once and goes on drawing at the size that it last answered. The layout
does not know. It waits for pixels of the new size until its four-second limit
(`SESSION_POLICY_RESPONSE_TIMEOUT_MSEC`), gives the change up and sends the old size
again as a new Configure.

Until then the screen keeps the old layout, also for other windows that the same
change would move or resize. No picture is stretched and input goes on.

**Open:** does a client need a way to say that it was refused a size? Session sends
the refusal itself, so it could also end the wait without a new record. But a client
may ask once more for a smaller ring, and may still draw the size in a ring that it
has. Measured in a
guest: the old size came back 4.0 s after the refusal, and other window manager requests waited as long. Any new record is a change to the
[file contract](../../native-application-files.md) and needs the SDKs.

## t510

**Also covers since 2026-12-27:**

- [t512](#t512): measuring the passes

An observer's capture copies the whole picture on Session's owner loop: `presented` in
`crates/sophia-session/src/live_session/application_launches/capture/backend.rs` makes a new
buffer from the frame's pixels. That is 14.7 MB for a 2560x1440 screen and 33 MB for a 4K one,
while input and every window wait. What it costs is not measured.

The frame already shares its pixels by a reference count, so a capture can keep the
frame instead of a copy. An agent's picture does that. Keep the retention budget exact:
what an image holds must count until its last reader is done. Measure the longest pass
of the owner before and after.

## t511

**Merged into t507 on 2026-12-27** by decision of niltempus. The description below stays valid.

Two faults in the launcher, both seen in a guest on 2026-12-27:

- Return with a text that matches no entry ends the launcher's connection. Session records
  `catalog_failed stage=input cause=wrong_activation`, stops the launcher and starts it
  again. The person sees it close. The next key press opens the new one.
- Matching looks at capitals: `slow` does not find `Slow`.

Return without a match should leave the launcher open, or close it cleanly. Neither
should cost the connection. Find first which side breaks the contract. Session gives
this cause for many refusals, and which one it was is not known. In bemenu,
`lib/renderers/sophia/files_events.c` answers an Accept that it cannot activate
as an ordinary edit. If that is allowed, the fault is in this repository, under
`crates/sophia-runtime/src/shell_transport/native_launcher/`. Test it with a launcher that has
an empty result list.

Matching is bemenu's own, in the repository `sophia-org/bemenu`. It already has
`BM_FILTER_MODE_DMENU_CASE_INSENSITIVE`, which `bemenu-sophia` does not select. Make it
the default there.

## t512

**Merged into t510 on 2026-12-27** by decision of niltempus. The description below stays valid.

The owner loop composes a frame for each picture that an agent asks for. The pixels are copied
on another thread. The passes were measured on 2026-12-27 in a guest, one run per size, with a debug
build that draws with the CPU. The longest pass, in ms:

| Phase | 1280x800 | 2560x1440 |
|---|---|---|
| Quiet, only the clock | 13.3 | 44.5 |
| Five windows opened and closed | 113.3 | 361.7 |
| Ten pictures | 16.7 | 71.5 |

At 2560x1440 two passes took about 70 ms while pictures were taken. Why is not known.

- Measure the same phases with a release build on a GPU.
- Look at whether the picture's frame and the clock's fall into one pass. If they do, decide
  whether one of them should wait for the next pass.

## t513

Find where a held drag loses its release when the pointer jumps to the neighbouring window.

Release niltempus-9a6b40e6 (Sophia 316cc778c), guest, injected pointer, a GTK 3 window beside a Kitty.

Facts:
- Button 1 is pressed 59 pixels inside the GTK window. After 0.3 s the pointer moves in two steps of 80 pixels. Both
  steps end over the Kitty. Then the button is released.
- Session logs both button events as routed to the GTK window (`button_routed target=6291459`), the release with the
  Kitty under the pointer (`under=2097165`). The lease is confirmed and released. No refusal is logged.
- The program logs the press, then neither motion nor release within 10 s.
- Same result in two runs, with focus-follows-mouse on (menu-hold-6) and off (drag-7).
- Control in drag-7: a drag of 40 pixels that stays inside the window logs its motion and its release.
- Not known: whether the X side sends the events. The runs did not log the recipient.

Guess: none yet. Next step: the same run with `--verbose`, which logs the X recipient.

Related, by the documented rule: a slow drag (steps of 20 pixels) ends at the gap between the windows.
- Session logs `sophia_live_input_lease status=refused reason=outside_scope`; the program gets a release while the
  button is still held.
- The window contents end at x=1275 and start at x=1285. The fourth step is at x=1284. That this step is the refused one
  is worked out from the positions, not logged.
- This is decided behaviour: t488 (docs/notes/plans/queue-13-authority-and-lifecycle-hardening.md) ends such a drag at the
  empty desktop and gives the client a release just outside its window, by the nearest edge. The logged release at x=-1
  fits that. The gap between two windows is empty desktop in this sense (`presented_application_scope` returns none).
- docs/target-resolved-input.md does not name the empty desktop or the gap; a sentence there would help.

Seen once, not explained: without the 0.3 s pause (menu-jump-5) the press itself was routed to the Kitty, though it was
made over the GTK window. The program logged no press.

Evidence: `~/.local/state/t331/visit-9a6b40e6/guest/runs/`
- jump: `menu-hold-6/work/menu/`, `drag-7/work/drag/`; press lost: `menu-jump-5/work/menu/`
- slow: `menu-3/work/menu/`, `menu-click-4/work/menu/`
- in each: `driver.jsonl`, `Left.menu.0.log` (the program), `state/sophia/*/untrusted-session-output.log` (Session)

Repeat: `VISIT_HOLD=0.3 VISIT_STEPS=2 LIMIT=170 guest/run.sh NAME drag`

Done when one drag past the window edge passes on an installed release. That was the open half of t060.

## t514

`vrr 1` is accepted but never switches variable refresh on.

Sophia 316cc778c, by reading the source; not measured on a monitor.

Facts:
- The profile's `vrr 1` becomes `OutputVrrPolicy::Automatic`.
- `topology_vrr_enabled` turns Disabled into `Some(false)`, Always into `Some(true)` and Automatic into `None`.
- With `None` the atomic request leaves out the CRTC property VRR_ENABLED, so the kernel keeps the value it had.
- The code that decides by capability and content exists but is not connected: `decide_output_vrr` is used by
  `observe_output_vrr_eligibility` (`runtime/assembly.rs`), which has no caller in `crates/`. Its other users are a
  hardware smoke and tests.
- No message to the user was found for this case. That was not searched exhaustively.
- t056 asks for `vrr 1` on the Dell with refresh intervals that follow the content. This release cannot pass it.

Guess: `vrr 2` would switch it on, since it writes the property. Not tried.

To decide: connect the automatic decision to the native output path, or refuse `vrr 1` until that exists.

Evidence, under `crates/sophia-backend-live/src/`:
- `production_session/native_scanout/persistent_native_scanout/topology.rs:404`
- `.../topology/semantic_startup.rs:86`, `.../topology/resource_preparation.rs:27`
- `drm/native_primary_plane/request.rs:171`, `runtime/assembly.rs:62`
- `crates/sophia-session/src/desktop_output_topology.rs:522`

Done when the [check of t056](queue-21-other-deferred-work.md#t056) passes on the Dell: variable refresh is on, and the measured
refresh intervals follow the content.

## t515

Accept a grab request that arrives between the X side's release and Session's.

Sophia 316cc778c. At the end of a click the X authority drops the click's automatic grab first and Session drops the
click's lease later. A grab request in between is refused because of a click that is already over on the X side.

Seen (guest, release 9a6b40e6, injected clicks of about 20 ms, Brave):
- Three rejected grabs: two in brave-5, one in final-8. Each stands directly after `confirmed=1` and directly before
  `released=1` of the click's lease.
- With clicks of about 80 ms: 25 grabs and no rejection, in each of two runs.
- The log names no reason for the three.

Read in the code, not seen in a run:
- `release_button` ends the automatic grab. After that the release event is routed to the client, and only then
  `AuthorityRouteLeaseUpdateKind::Released` is sent to Session. So a client that asks for its grab because of the
  release event can always fall into the gap.
- Session reads these updates and the grab requests in two separate phases, so an update that has already arrived may
  still be unread.
- In the gap the X side finds no active grab and sends `Prepare` with `replaces: None`. Session still holds the lease and
  `begin_provisional` answers `SeatAlreadyOwned`; the client gets AlreadyGrabbed.
- That the three rejections took this path is concluded from the code and the order of the records.
- Another client in the same namespace is refused in the same way, although on the X side the pointer is free.

Guess: a slow client or a busy machine can hit the gap with longer clicks too.

Places, under `crates/`:
- `sophia-x-authority/src/x11_socket/routing/registry/delivery.rs`: `release_button` (about l. 550), `Released` (l. 562),
  the event routed and the update committed (at the end of the same function)
- `sophia-x-authority/src/x11_socket/connection/dispatch.rs`: `replaces`, in the preparation before l. 159
- `sophia-session/src/live_session/input/explicit_pointer_grab.rs`: the `Prepare` arm, l. 100
- `sophia-engine/src/input/route_lease.rs`: `begin_provisional` l. 339, `frontend_release` l. 742
- `sophia-session/src/diagnostics/capture/records.rs`: the allowed reasons, l. 843
- Earlier repair, for the time while the button is down: note 744uylx4

Tests that would prove it, without any click length:
1. Session, with `GrabFixture` in `tests/support/application_lease_routing.rs`: begin and confirm a click's lease, send
   `Prepare` with `replaces: None`, run the owner once, then apply the exact `Released`, run it again. Today the first run
   answers `Rejected(AlreadyOwned)`. Wanted: `Prepared`, and one owner of the seat at every step.
2. X side, with the socket fixture in `tests/x11_wire/pointer_grab_lifecycle.rs`: route press and release, let the client
   ask for its grab once it has the release event, and hold back the `Released` update. This shows that `replaces` is
   empty at that point.
3. Controls that must stay refused: a request while another client's button is held; a release that never comes (refused
   at the deadline, seat unchanged); a changed control epoch.

Part of the fix: name the reason of every refusal in the log, for example `already_owned`, `stale` or `invalid`, and add
the new values to the allowed reasons. Today only the four anchor reasons are logged; the others are only counted.

Option: let the request wait for the release that is already on its way. Requests already wait for `after_observation` in
the same queue, with a deadline of 500 ms. Questions to settle first:
- How does Session know that a release is on its way? `replaces: None` with a click's lease present is not enough:
  - The X side looks only in the client's own namespace. A client of another namespace sends the same request while the
    button is really held. It must be refused at once and learn nothing.
  - After a new press Session may have the lease before the X side has the grab. Such a request would wait for a click
    that has only begun.
- What must another client's request do meanwhile? By X rules the pointer is free after the release and the first request
  gets it. So a second client of the same namespace may not overtake the waiting one, and gets AlreadyGrabbed once the
  first has the grab. If the first one gives up or ends, the second must not be lost.
- The waiting client's connection is blocked meanwhile. Is 500 ms acceptable for that?

Preferred option, examined on paper only: when a click's grab ends, the X side stores its lease and owner in the same
locked step, and `Prepare` carries it in a field of its own, `ended`. Session applies that release by the exact rule it has
today and then prepares the new lease; the normal `Released` comes later and counts as stale. No client waits. A client of
another namespace gets no `ended` and is refused as today, so it learns nothing. t516 comes first.

Evidence: `~/.local/state/t331/visit-9a6b40e6/guest/runs/` `brave-5`, `brave-7`, `final-8`, each with
`work/brave/driver.jsonl` and `work/brave/state/sophia/*/untrusted-session-output.log`; the reading in
`~/.local/state/t331/visit-9a6b40e6/t062-short-click.md`.

Done when Brave has no rejected grab on an installed release with a request placed in the gap. t062 left this open.

## t516

**Closed on 2026-12-27** for presses on the same client. A press that follows a finished click begins a lease of its
own, and the last button to go up ends the lease that the grab holds. The tests that failed before pass, and
`PointerClickLease.tla` covers the run with six negative controls. No real desktop run. A quick press on another
client of the same namespace is t519.

A second press can lose its lease when it comes before Session has heard of the first release.

Sophia 316cc778c, by reading. Not seen in a run: the three Brave logs count no late update (`stale=0`), their clicks are
0.4 s apart or more.

What happens (button 1 twice, same mouse; A is the first click's lease):
1. Session sends press 1 and release 1 under A and marks A as settled (`settle_boundary`). A stays until the X side's
   `Released` has been read.
2. If press 2 is sent before that, `application_route_lease_for_request` finds A, same button and device, and sends
   press 2 under A too. The settled mark is not asked.
3. The X side has ended A's grab. Press 2 starts a new automatic grab that carries A again, and reports `Confirmed(A)`.
4. Session reads `Released(A)` and drops A, then `Confirmed(A)`, which is stale. Button 1 is down, the X side has a grab,
   Session has no lease.

What follows while button 1 stays down:
- The client's own grab request names A (`replaces`), Session no longer knows A and refuses it (`Stale`). This lasts as
  long as the button is held, not only for a moment.
- The drag is not bound to the client. If it goes to the empty desktop, no lease ends, so the client gets no release
  (t488) and the real one has no target: the button stays down for the client.
- If the mouse leaves or the VT is switched, the release owed by t390 is not sent.

When:
- Press, release and press in one batch: always. Session reads the X side's updates once before a batch, not between its
  events. That needs one pass of the owner loop as long as the double click, for example after a stall.
- A double click on a window that does not have the focus yet: the presses wait for the focus and are then all sent in
  one go (`take_ready`, routing.rs:158). If the second press comes before the focus is there, always.
- Otherwise only if the X side answers more slowly than the second press comes.

Places, under `crates/`: `sophia-session/src/live_session/input.rs:203` (the lease of a request) and l. 302 (settled),
`sophia-session/src/live_session/input/routing.rs:158`, `sophia-engine/src/input/route_lease.rs:640`,
`sophia-x-authority/src/x11_socket/routing/registry/delivery.rs` (l. 509 and 562).

Tests that would prove it, without any timing:
1. Session: send press, release, press without reading updates. Then apply `Confirmed(A)`, `Released(A)`,
   `Confirmed(A)`. Today no lease is left. Wanted: one lease for the button that is down.
2. The same through the held presses of a focus change.
3. Then a grab request of that client: today `Rejected(Stale)`, wanted `Prepared`.
4. Control: button 1 down, button 2 down, button 1 up, button 1 down. The X side keeps the first grab all the time, so
   the lease must stay A.

Proved by tests on 2026-12-27 at ed8129b8b: test 1 fails as described. A second fault was proved beside it: X reports the
end of the grab only when the button that started it is released last, so with two buttons a lease can stay behind.
Control 4 is no longer wanted as written: the second press gets a lease of its own and X's running grab takes it over.

Direction, not a design: press 2 needs a lease of its own once A is settled. Control 4 is the difficulty: a settled A may
still be alive because another button is down, and Session does not count the buttons that are down (see the shortcut
comment in device_lifecycle.rs).

## t517

**Closed on 2026-12-28** at `dd52b48e4`: the monitors share 10 seconds for their first pictures, one without a picture is left
out, and the login goes on with the others, for `strict` and `adaptive` alike. The choice and the shared limit have tests; no
login with a really silent monitor was run. A rebuild in a running session, with its 2 seconds, belongs to [t518](#t518).

**Part one done on 2026-12-27:** at login a monitor has 10 seconds for its first picture, and a missing one is
recorded as `first_picture_timeout`. Unit tests with supplied time; no login with a held-back renderer was run. Left:
going on with the monitor that works, and the 2 seconds of a rebuild in a running session, both with t518.

A slow first picture must not end the login after 2 seconds.

Seen on 2026-12-27 on the real monitors, release 9a6b40e6 (Sophia 316cc778c), beside a full check with 8 jobs. The session
ended during its start with "semantic multi-head startup renderer deadline expired" and exit status 1. No desktop appeared.

Facts:
- The first picture for the HDMI monitor (second card) took 2437 ms. The limit is 2 s for each monitor, one after the other
  (`topology/semantic_startup.rs`, `Duration::from_secs(2)`).
- The picture was ready 0.4 s after the limit (`stall_recovered age_ms=2437`), and the start was ended all the same.
- The renderer has a limit of its own for a stall: it is given up after 10 s (`abandon_after_ms=10000`). The start does not wait
  for that.
- The other monitor was slow in the same start: 714 ms. The next three starts took 25 to 196 ms on the HDMI monitor. The
  longest of about 3400 recorded starts of a monitor was 238 ms (logs under `~/.local/state/sophia` and of t018; copies may be counted twice).
- The failure is recorded as `failure_code=unclassified`.

Guess: the full check slowed it down; it was also the first start of that run. The log does not show the cause.

To decide:
- How long the start waits. One rule with the renderer's 10 s would be simplest.
- What the person sees meanwhile, and what they see if it fails after all. Not known today: the run took no picture of the start.
- Whether one monitor can start while the other is still waited for.

Test without load or timing: a renderer that answers after the old limit and before the new one must give a desktop; one
that never answers must end the start with a failure code of its own.

Evidence: `~/.local/state/t331/visit-9a6b40e6/out/child`, `ANALYSIS-real-run.md` beside it.

## t518

[t305](../investigations/3v4qwldr-rare-qemu-native-page-flip-hard-stall-after-successful-unlock.md#t305) holds an
older case that this does not explain: one output stood still while the other in the same guest went on. A held host
with two outputs decides whether both are one fault.

When a page flip is not back after 500 ms, Session ends the login. `docs/architecture.md` documents that. It happened once
in a guest on 2026-12-27, most likely because the virtual screen was held up by the host's disk. The error was
`native page flip exceeded the 500 ms hard-stall boundary`, with `phase=authority failure_code=unclassified`.

Repeated by holding QEMU's main thread for a set time. Debug builds, few runs, so this shows the mechanism and not a rate:

| Build | Agent takes pictures | Hold | Sessions ended |
| --- | --- | --- | --- |
| ed8129b8b | yes | 700 ms | 1 of 2 |
| ed8129b8b | no | 700 ms | 2 of 2 |
| 316cc778c | no | 700 ms | 2 of 2 |
| ed8129b8b | yes | 400 ms, 10 times per session | 0 of 2 |
| ed8129b8b | no | 400 ms, 10 times per session | 0 of 2 |

- The flips had no late event; the completion fence was pending.
- The records of the 40 latest logins on the real desktop contain no such stall.
- Not tested: a real GPU and a release build.

Done on 2026-12-27: the last failure record keeps the name of the error over the cleanup. The error is
`page_flip_hard_stall`; two guest sessions with a held screen ended with that name in their last record. Still open: an
error that is turned into other text before it reaches the owner loop stays `unclassified`, for example in
`output_readback.rs`.

To decide: whether one monitor that does not answer may end the login at all. Other ways are to wait longer, or to stop
using that monitor and keep the session, its programs and the other monitor. [t517](#t517) is the same question for the
first picture of a login. Both need one rule.

Decided by niltempus on 2026-12-27, for t517 and t518: Sophia waits up to 10 seconds for a monitor, at login and while
running. Then it goes on with the monitors that work, and ends the login only if none does.

The wait must not hold the owner loop. Today a rebuild in a running session (hotplug, recovery) does: it waits up to
2 seconds for the first picture of each output, and meanwhile serves no input, no lock and no other monitor. When the
wait here no longer holds the loop, the rebuild gets the 10 seconds too.

First part, 2026-12-27: the limit for a page flip is 10 seconds instead of 500 ms. The owner loop only checks it on each
turn, so by reading nothing is held up; a guest with a held screen has still to show that. A commit that only moves the
cursor keeps its 500 ms. Left: the rebuild, and going on without the monitor.

Second part, 2026-12-28: a login, a rebuild and a running session go on without a silent monitor while another one works.
What its last picture uses is kept until that picture is reported. Left: a rebuild still holds the owner loop, up to 2
seconds for the old pictures and up to 2 seconds for the new ones.

Not measured: if the last picture of a silent monitor is never reported, closing its card at logout may wait in the
kernel for that picture. By reading the kernel source, one such wait is limited to 10 seconds, but several can follow
each other. No run with a really silent monitor was made.

Third part, 2026-12-28: an output number stays with its connector for the whole session (`74ffd5bf3`), and the window
manager chooses whether a monitor that returns becomes active (`686ccb4ab`). Hagia `f969e7b` lets a connected monitor
come up empty, and a workspace in use goes on where its windows go. That is Hagia's choice; Sophia only reports what
changed.

Shown in guests with two virtual monitors, `74ffd5bf3` with Hagia `f969e7b`:

| Case | Result |
| --- | --- |
| The active monitor goes and comes, 4 turns, then twice with an empty one active | The next key reaches the same window; no key lost |
| The same with a floating window larger than the other monitor | It stays inside the monitor it moves to |
| The same while the screen is locked | 1610 pictures, none shows the desktop; no key reaches a window |
| All monitors go, then one comes first, 3 turns | The first has all windows and the focus |
| Login with one monitor, a second one comes and goes | The same window keeps the focus |
| Output numbers over 7 set-ups | Each connector keeps its number; `1f41233a1` fails this check |
| Login with two monitors, 17 times where the kernel reported both | Both lit |

The guest's graphics driver can lose a plug event that comes while it handles another one. The kernel then reports the
monitor as disconnected, and Sophia leaves it dark. A probe without a login lost 1 of 15 pairs plugged at once, and 0 of
15 plugged 0.7 seconds apart. One failed login had this cause. An earlier one very likely had it too, but its run did
not record what the kernel reported.

Limits: QEMU took the monitors away. No real cable, real GPU, or second graphics card was part of this, and the output
number check ran with a build that also wrote that record to a file. Left: a rebuild still holds the owner loop, and a
monitor whose link fails while its cable stays in is not fully handled.

Such a failed link, by reading Linux 6.18 and Sophia on 2026-12-28, with no run: when link training fails, a driver can
set the connector's `link-status` property to bad and send a hotplug event. The screen may stay dark until a commit that
may set a mode sets the property back to good. Sophia answers the event with a rebuild that reads the modes again and
sets one, but never writes the property. Of the driver sources read, only Intel's (i915 and xe) set it to bad; amdgpu
never does, so writing it would change nothing on an AMD card. The guests' virtio driver does not set it either, so they
cannot show this case. XLibre's modesetting driver sets the current mode again once and logs a warning. Left for now.

Found on 2026-12-28: keys typed while the monitors are rebuilt are dropped. Shortcuts keep working. In one guest run with
injected keys, 11 keys in a row were lost in 2.4 seconds when a monitor was left out, and 2 at an ordinary change of the
output mode. By reading, every rebuild does this, since `input/routing/key.rs` passes no ordinary key on while topology
input is in quarantine, and the drop is not counted. To be looked at once a rebuild no longer holds the owner loop,
which makes the gap shorter and does not close it.

## t519

A quick press on another client of the same namespace can go to the first client or lose its lease.

By reading; not seen in a run. Until Session has read `Released` of a finished click, the click's lease still holds the
seat. A press on another client's window in that time
- has its target chosen under that lease, so it can go to the first client's target;
- gets no lease of its own. If X's grab for the click is over, X opens a grab for the second client, Session refuses the
  notice and then drops the click's lease: the button is down and no lease holds it.
To check with it: such a button stays down and a further button is pressed on the first client. Session then begins a
lease for the first client while X's grab belongs to the second. X's notices carry the second client's admission,
Session refuses them, and that lease can stay behind with no button down.
Simply letting the press follow the click is wrong: while another button keeps X's grab, the lease would name one client
and the grab the other (control PointerClickLeaseOtherClient).

## t521

**Closed on 2026-12-27** at `c7fdb67e2`. A frame of an older size is shown at the old place and no longer ends a resize.
Three tests fail without the change. In the guest the old size came back after a refusal, without a black strip.

A native frame of the old size completes a pending resize.

Seen in a guest on 2026-12-27. Session asked a window for 883 pixels in width and refused it the larger pixel ring. The
application drew on at 755, as the contract allows. Session took that frame as the answer and committed the layout, so
the window stayed 883 wide with a picture of 755 and a black strip beside it.

`live_transaction_observed_size` compares the picture with `presentation_extent` to notice an old one. For a native
window both values came from the picture, so it never noticed. The extent has to be the size of the window's place. The
same happened when a discarded picture was submitted again while a new size was pending.

An application that never draws the new size then holds the layout until the four-second limit, as the check intends.
The check compares pixels with the logical place, so a density other than 1 needs work there.

## t522

A native application gets no word before a logout ends it.

From the log of a guest run and by reading, 2026-12-27. At logout Session waits up to 2 s for its own work to drain and
sends SIGTERM to the process group of each application. The sandbox's outer process ends at once, and the application
is killed with it. It gets no CloseRequested, so it cannot save anything or ask. The 2 s that Session allows after
SIGTERM do not reach it. No document promises more today.

**Closed on 2026-12-27.** niltempus decided: a logout asks every program to close, waits up to 5 s for all of them
together, and then ends the rest. The desktop runs on meanwhile, so that a program can ask about unsaved work. A second
press of the logout key ends the wait, and nothing new starts once a logout was requested. It is the same for native and
X programs.

Ten logouts in a guest with injected input, one run before and one after. Before, no program was asked. After, all ten
went as wanted: two programs saved within 2.3 s, a save dialog was shown and answered with a key, a program that ignored
the request was ended after 5.0 s, a second key ended the wait after 1.5 s and a held key did not, and a locked screen
showed only the lock. With nothing open a logout takes about 0.75 s, as before. Not covered: another virtual terminal, a
large browser, and a startup program that ends during the wait.

## t523

Decide when the vendored SDK copies follow the published SDKs.

Since 2026-12-27 the SDK masters are ahead of the copies in `vendor/`:

| SDK | Published | Vendored |
| --- | --- | --- |
| C | `40a6ece00` | `e3ddf91a7` |
| Rust | `2ec815638` | `b80b26580` |

The difference is t481: clients ask for window memory by size, report damage, and handle a refused size and an early
close. No record of the wire contract changed. The approved client programs are built from the published SDKs, not from
these copies.

Moving a pin is one change with both SDKs, their manifests and a full check. It can wait for the SDK work of
[t461](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-files.md#t461), so that there is
one move and not two.

## t545

**Whole text and shortcuts during agent access.** Deferred at the owner's
request on 2026-12-31. First settle which text and key combinations an
agent may send under [t497](#t497). The [access review](../investigations/ka7wq3xd-what-an-agent-lacks-to-use-the-whole-desktop-as-a-person-does.md)
distinguishes the desktop command from the disposable test driver.

**Exit.** Record the decision and limits. If approved, test text and
shortcuts in a disposable session. Keep input synthetic. On focus loss,
human interruption, lock or expiry, finish held keys and discard pending
input. Show that a protected prompt receives nothing and that resuming
requires a fresh observation.

## t546

**Decide whether an agent may use the shell.** Deferred at the owner's
request on 2026-12-31. The [current grant](../../sophia-operator-security.md#the-whole-desktop)
excludes the bar, launcher and popouts. Review a separate opt-in for these
surfaces after the ordinary window work in [t497](#t497).

**Exit.** Record the owner's decision. If approved, specify the public
rule and tests before implementation. Require a fresh view and a check
of the visible target at delivery. Refuse a changed or protected target
without passing input through it. Keep the lock, greeter, prompts, access
controls and excluded applications out of reach, including through shell
actions. Cover takeover by the person and revocation during a gesture.
