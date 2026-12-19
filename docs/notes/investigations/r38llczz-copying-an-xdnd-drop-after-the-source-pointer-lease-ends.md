---
id: r38llczz
date: 2026-12-18
kind: investigation
status: resolved
tags: [investigation, x11, session]
---
# Copying an Xdnd drop after the source pointer lease ends

## Current resumption

Two independent clients copied the fourth allowed type through the
[Session portal](../../namespaces-and-portals.md#cross-namespace-xdnd-copy)
in a software guest. The [t361 check](../plans/queue-16-portals-and-confined-applications.md#t361)
used explicit proxy messages. The [signed candidate](#signed-candidate-december-18)
repeated the allowed, disabled and reverse-direction cases. Ordinary
toolkit progress across the input boundary and an installed desktop
run remain outside this result.

## Ordinary drag sources, December 19

At `534e9f3b8` leaving the admitted scope ends the source's pointer
lease. X authority ungrabs and clears the gesture that Enter needs.
The guest sent Enter during the press and already knew the test point.
A source that discovers destinations from grab motion and sends Drop
on release can lose both events before it discovers the root proxy.

Two [wire tests](../../../crates/sophia-x-authority/tests/x11_wire/xdnd_ordinary_source.rs)
against `40c86009f` reproduce the boundary with separate X connections and
the portal coordinator. They supply routed events in Session order, wait
for delivery receipts and release the lease the authority confirmed for
the press. They exercise neither a toolkit nor a physical seat.

1. The source received a press at (10, 10) and a motion at (60, 10).
   Its own window covered both points. After lease release the destination
   received motion and button release at (310, 10). The source received
   neither. A separate lookup at the test point found the root proxy, but
   Enter sent then reached no target.
2. When the source sent Enter before lease release, the target accepted
   copy. Only the target received the button release. Without Drop,
   conversions at CurrentTime and at the Position timestamp both failed.
   The source received no SelectionRequest and the target got no bytes.

All 20 focused Xdnd tests passed. Omitting lease release let the late Enter
through. Adding Drop let the conversion reach the source. Each change
failed its control. The first trace isolates discovery and the second
isolates completion. Forwarding just a button release would leave the
discovery problem open.

For [integrated acceptance](../plans/queue-16-portals-and-confined-applications.md#integrated-t046-exit),
trace the source's last in-scope motion, Enter, physical release and
result on the same gesture. A drop on chrome or a native surface may
never yield an X release. Do not infer release from selection ownership
or a timeout. The review established no permission to continue raw input
delivery, fabricate a pointer location or relax the presented-hit check.

## The input boundary

How can Session check the destination without disclosing a foreign
window or continuing to give the source pointer events?

The source owns `XdndSelection` and sends Enter during the grab begun
by a physical press. Session publishes one presented surface and point
to X authority. A position supplied by the source can match that point
or fail. It cannot query the rest of the scene. Capture, occlusion,
lock and input epoch changes invalidate the hit. The WM receives no
selection, type or data.

The X authority resolves the surface, checks the recipient, relays the
offer and waits for acceptance of copy on the latest forwarded position.
One conversion spends the drop. The [directional rule](../../namespaces-and-portals.md#configuring-confined-application-groups)
and both namespace capabilities are checked through the same portal
owner that serves X clipboard requests. A clipboard rule cannot grant
a drag. Revision 1 keeps the 64 KiB limit.

## One conversion

Session's `application_drag_targets.rs` tests check the point the
pointer actually occupies. The independent clients in X authority's
`tests/x11_wire/xdnd_copy.rs` use the routed frontend and 9P owner.
The tests in `xdnd_controls.rs` cover two simultaneous sources,
a local owner, a big-endian recipient, property pressure and
cancellation while the source stays silent.
When a timestamp cannot distinguish two drops, neither is spent.
After identifying a drop, even a refused conversion spends it.

Four failures during testing of `c81222a13` and the following fixes
led to the checks in `b4ed55c7a`.

* A failed conversion into another client's window allowed a retry.
  The retry looked refused because the silent source timed out two
  seconds later. The test now checks that the source sees no request.
* A client that reclaimed the source root between request and reply
  could still complete the transfer before the next sweep. Resolving
  the destination now checks that the source root still names its proxy.
* A Position after Drop extended the deadline even though the target
  never saw it. The original deadline now applies.
* The legacy property executor accepted a drop grant on a pending
  clipboard transfer with matching identities. The executor now also
  checks the grant kind. This was a direct executor test. The portal
  already checked the kind.

All 18 Xdnd tests passed. They include both sides of the 65,536-byte
limit with and without clipboard v2. X reuses the existing revision 1
offer and grant. No C or Rust SDK record or negotiation changed.
The mixed-endian test covered an opposite-endian recipient in a
different namespace. It did not cover clients of opposite byte order
sharing the source root.

## Guest exchange, December 18

On crunch, `~/.local/state/t331/t361-portal-BYEpoOaT/guest/` holds the
client source, QMP driver, build identities, logs and checks. The test
uses one 1280×800 virtual monitor, a virtual mouse and keyboard, software
rendering and no guest network. Session starts a shared source and a
secondary client in confined group 7. Each uses its own X connection.

The host presses the virtual left button at the lower right, moves to
the upper left and releases it. Session admits the press and ends the
source lease with `outside_scope`. The target sees the release. The
source sends a position at the fixture's known destination (0, 0).
The target checks four types in order after exclusion of a URI list.
It requests `application/json` and compares the resulting property
byte for byte. The source checks the root address and copy result.
It never receives the target's XID or the release.

The guest fixes the destination in advance. It does not show that a
toolkit relying on motion to discover a new drop site can reach that
site after leaving its input scope. Deriving a drop from selection
ownership alone would lose the link to a physical gesture.

## Shutdown while both clients are still mapped

The first fixture checked the action in the wrong word of Finished.
Run 01 reached the payload comparison but failed that client assertion.
Run 02 corrected the word and completed the copy. Both test clients
then asserted on normal X disconnect. The final fixture exits cleanly
on disconnect. Runs 03 and 04 ended the peers before the Session
deadline. They checked the two directions but missed the shutdown
condition. Run 06 kept both clients open and reproduced the timeout.

In runs 08–11 (`c2`), two clients stayed mapped through the runtime
deadline. All four runs reported an abandoned policy request, including
09 with Xdnd disabled. Three took 664–1,430 ms to quiesce. Run 11 hit
the native page-flip hard stall. The key drain slept and skipped the
rest of the owner pass while it waited for the WM. That pass polls the
WM and retires flips. The wait could last the full 500 ms allowed for
a flip. The records alone cannot assign every millisecond of the stall.

Session's deadline drain in `owner_loop/session_control.rs` now
continues that work with new physical input suppressed. It retains
the key deadline, the 500 ms flip bound and the final quiescence check.
The release used for runs 12–16 (`c3`, SHA-256
`d38547174e395c63882026bc63c372aad465af822d43e3abbd9249e24b75b208`)
corresponds to `0206f796a`. Its only Session change from `c2` is
`e8a915aed`. The client binary was identical across all nine runs.

| Run | Direction | Observed result | Quiescence |
| --- | --- | --- | --- |
| 12 | shared to confined | Fourth type copied | 104 ms |
| 13 | no rule | No proxy | 116 ms |
| 14 | shared to confined | Fourth type copied | 127 ms |
| 15 | confined to shared | All twelve positions refused | 90 ms |
| 16 | shared to confined | Fourth type copied | 83 ms |

All five settled without pending coordinator work or native failure.
The checker rejected 44 changed records across the runs. The elapsed
times describe these guests only.

In `key/`, the host pressed Shift without releasing it. In run 01
the client ignored the WM resize. A policy answer still timed out.
In runs 02 and 03 the client redrew on configure. Each observed one
press and one release. The Session ledger recorded one synthetic
release, zero outstanding deliveries and a cleared release barrier.
Both runs completed without an abandoned request.

## Signed candidate, December 18

The `c4` build from `899440d7f`, SHA-256
`f0732fd24a26e079a5d934ebbacbf2601455efe012d59bcdab8cc5c60b8a2030`,
ran the same two clients through the production Session. It includes
the cancellation and proxy cleanup from `c81222a13` and the
[conversion checks](#one-conversion).

| Run | Allowed direction | Observed result | Quiescence |
| --- | --- | --- | --- |
| 17 | Shared to confined | Fourth type copied | 125 ms |
| 18 | No rule | No proxy | 110 ms |
| 19 | Confined to shared | All twelve positions refused | 93 ms |
| 20 | Shared to confined | Fourth type copied | 97 ms |

The [guest exchange](#guest-exchange-december-18) ended with both
groups and all frontend workers gone in every run. The checker
rejected 34 altered records. The same release in `key/04` released
the held key once and drained the barrier. Its checker rejected all
five omissions. See `c4-check.log` in each directory. The guest
manifest `EVIDENCE.SHA256SUMS` covers 156 files. Its SHA-256 is
`c8c268b731d21686c460e04e824d63bacb84909fae5490e6de1a118a482e6491`.
