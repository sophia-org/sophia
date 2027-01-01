---
id: u7chyvgb
date: 2027-01-01
kind: investigation
status: closed
tags: [investigation]
---
# Text selection with a TrackPoint button and touchpad motion

## Result

[Task t482](../plans/queue-13-authority-and-lifecycle-hardening.md#t482)
passed on the x13 on 2027-01-01. The signed desktop includes
`9d9890f5fc088cd10b6907511a264e571710cdb5`. The isolated change on
`master` is `530c1963990465e65221f8930e07d5b6563bb814`. The seven
routing and test files are identical on both builds.

## What failed

A guest with two mice lost 19 of 20 drags on 2026-12-27. The
[earlier laptop login](uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md)
also showed a device refusal during selection. On 2027-01-01 the user
reported that selecting text in Kitty on the x13 was unreliable. The saved
session contained 38 refusals with `reason=device`. It did not record which
device pressed the button or which event caused each refusal. These are
counts of log records, not counts of failed selections.

One explanation is that the TrackPoint provides the button while the
touchpad moves the pointer. Session had required a single device for both.
A press can therefore establish a valid drag and the next motion can end
it before the application receives any movement.

## What changed

The [physical router](../../../crates/sophia-session/src/live_session/input/routing/pointer.rs)
and [presentation checks](../../../crates/sophia-session/src/live_session/input/lease_routing.rs)
now validate the original button owner for motion on its seat. The client
still receives the motion device. The same check applies when replaying a
buffered motion and looking up the cursor on a new scene. This applies only
to button drags with libinput identities. It leaves explicit grabs, agent
and XTEST devices, button releases and application boundaries unchanged.

## Evidence

On Linux x86-64, run the Session library tests from the checkout.

```sh
cargo test --locked --offline -p sophia-session --features native-session --lib application_lease_routing
```

With only the new tests on `f7fcc581b`, three failed. Motion disappeared
from the X route, the native window and the held queue. The check for a
second button and synthetic motion already passed. All four passed on
`9d9890f5f` in a Linux container on the Mini. The cursor and foreign-seat
assertions were added after the failing run.

The broader filter on Bean at `9c5cbf6f2b26421f49b7d9b8c05b15a1f9caa19f`
passed 165 tests with 9 ignored, including all four regressions and the C
and Rust exchange through real files. The SHA256 digest of
`gate-9c5cbf6f/gate.log` is
`cfbce77edaf976cf2ca85aca9df3eda86f60715ea87e5aff135d1b2d417ee65a`.

The full locked, offline `cargo xtask check` on Bean passed at
`1f3880c2f38a60147e2fe93390d74d62ca703a79`. Its log includes a pass
for each of the four split pointer tests. The SHA256 digest of
`gate-1f3880c2/gate.log` is
`884d5567716042b4edd58bf8e7821201c2421ac99a24aa0f70322c711727d17d`.
This revision predates the login guard changes.

## ThinkPad x13

Mason confirmed both copy and paste methods on release
`niltempus-1e115aa4e0b5202087bd`, Sophia
`22c94ef2d26b09ca1305f4747883b232896f1ecb`. The check asked for
selection in Kitty using the top left button with motion on the pad,
then the pad alone, comparing the pasted text each time. Mason reported
both methods working and explicitly confirmed the t482 pass. This is
operator evidence. No selected text, clipboard contents or gestures
were captured.

Two sessions on that build each logged zero refusals with
`reason=device` through the reading at 12:32 EST. One was still running
and the other lasted only a few minutes. The counts support the report
but do not identify the devices used for a particular gesture. The
SHA-256 of `x13-t482-receipt-20270101.txt` is
`124dc4b3151b99b068e9dd2875e5870e10f18aed6d932c7781d33d38e0c6060b`.
