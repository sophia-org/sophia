---
id: 4cv3tvhj
date: 2026-09-19
kind: investigation
status: investigating
tags: [investigation, input, rendering, kms]
---
# Which other input paths carry the per-event and blocking-commit faults

## Question

Two faults cost a client frames under pointer motion: **per-event routing** to
the X frontend ([[c4x3drli-pointer-motion-reaches-the-x-frontend-one-event-at-a-time]])
and a **blocking cursor-only KMS commit**
([[0lamaqyi-a-blocking-cursor-only-commit-spends-the-vblank-the-next-frame-needed]]).
Both were repaired for the pointer. Does either shape exist anywhere else in
the input surface?

## Evidence

### The input surface is four kinds

`sophia_protocol::InputEventKind` (`packets/input.rs:25-39`) is the whole of
it: `PointerMotion`, `PointerButton { button, pressed }`,
`PointerAxis { horizontal_v120, vertical_v120 }`, `Key { keycode, pressed }`.
Nothing else reaches a client.

### Keyboard: not exposed, and must not be

Keys route one packet per event (`live_session/input.rs`, the `keys_routed`
sites), which is correct and cannot change: a keystroke is not superseded by
the next one the way a pointer position is, so latest-wins would drop input.
Rate is human, and synthetic repeat is bounded by the configured interval --
25 ms by default (`sophia-config/src/types.rs:229-230`), about 40 a second
against a 120 Hz frame. There is no pressure here to relieve.

### Scroll: the same shape, an order of magnitude smaller, and not fixable the same way

`PointerAxis` is routed per event and is **deliberately excluded** from the
coalescer: `coalescible_motion_key` (`sophia-engine/src/input/routed.rs`)
matches `PointerMotion` only, so an axis packet flushes as state-changing
input. That is the same per-event delivery the pointer had.

Two things bound the concern. Device rate is the report rate of a wheel or
touchpad -- on the order of 100-125 a second, against the 1000 a second a
gaming mouse produces -- so it sits near parity with a 120 Hz frame rather
than eight times over it. And the repair cannot be copied: each axis packet
carries a **delta**, so latest-wins would lose scroll distance. Collapsing
them means *summing* within a frame, which is a different operation with its
own semantics -- discrete notches versus continuous motion, and `v120`
fractions that clients accumulate themselves.

The [December comparison](#t121) measures axis delivery separately from motion.

### Touch and tablet: not routed at all

The libinput poller counts touch devices (`policy.touch_devices`,
`input/libinput/native.rs:182`) and nothing routes a touch event, because the
event surface above has no variant for one. This is not a performance question
but a missing capability: a touchscreen is inert under Sophia today. Tracked
as t122, on a Lenovo X13 that has one.

Worth noting for whoever implements it: touch motion has the pointer's shape,
not the keyboard's -- a contact position is superseded by the next one, at
device rate. It should arrive with per-contact latest-wins coalescing on the
frame boundary from the start, rather than repeating this repair later.

### The blocking commit has no sibling at pointer rate

Every `.blocking()` atomic commit in the backend:

| site | path |
| --- | --- |
| `native_primary_plane/request.rs:404` | the cursor-only commit, now gated |
| `native_primary_plane/multi_head_submit.rs:90,129` | topology change (modeset) |
| `native_scanout/prepare.rs:439` | applies a policy; blocking only for `blocking_modeset` |
| `hardware_validation/mirror_probe.rs:354` | startup probe |

Modesets and probes are rare and expected to block. The cursor-only commit was
the only one reachable at the rate a hand moves a mouse, which is why it was
the only one that cost frames.

## Finding and resolution

**Answered.** The keyboard is not exposed. The blocking-commit fault has no
sibling: every other blocking commit is a modeset or a probe. Scroll deltas keep their original order
after the [guest comparison](#t121).
Touch is not routed at all, which is a capability gap rather than a
performance one (t122), and should be built with frame-boundary coalescing
rather than acquiring it later.

## t121

**Keep individual scroll deltas.** The measured wheel rate reached
Session without a backlog of expired input waits. Combining notches
could erase direction changes. This trial gives no reason to change
that behavior.

One normal-mode guest on Crunch ran Hagia with i3 and one xterm on
2026-12-24. The pointer stayed over the terminal. After idle, QMP sent
alternating relative motion and then alternating wheel notches, 3,750
commands in about 30 seconds per active phase. The guest had a seat
and a 13.33 ms frame interval. Six periodic samples bracketed about
25 seconds within each phase.

| Phase | Routed events | Input waits selected | Input waits expired | Owner CPU, one core |
| --- | ---: | ---: | ---: | ---: |
| Idle | 0 | 0 | 0 | 0.23% |
| Motion | 1,557 | 20,453 | 18,893 | 3.24% |
| Wheel | 3,127 | 0 | 0 | 1.34% |

Each five-second wheel interval counted 625 or 626 axis events. Motion
had 311 to 313 routed events per interval. The totals count routes
accepted by Session. They do not confirm delivery to the application.
Input receipt waits are separate. None expired. No cadence repaints
were counted in these windows, so the comparison cannot establish frame
cost, physical device performance or a cost per wake.

The signed bundle `~/.local/state/t331/t121-guest.erS1hkVo` on Crunch
has manifest prefix `bc2924463f26`. Its analysis reproduced byte for
byte. One predeclared boot completed with clean teardown. The plan
names `cc3cb12f7`, which added the sender to the actual Session build
`7962a29e9`. A development image failure, a missed readiness marker
and a successful rehearsal are separate. The original sender skipped
the lateness check after sleeping. Disregard its zero lateness claim.
The counts and elapsed times still give about 125 Hz on average.
`5e6b3868e` fixes timing for future runs and includes three clock
tests. The guest was not repeated.


The integrated workspace check of `a73535021` passed on Crunch.
The [t157 record](4m65c17q-primary-selection-does-not-reach-another-client-from-xterm.md#pointer-routing-under-verbose-logging-on-2026-12-24)
identifies the shared gate and its limits. [t389](#t389) owns the
excess motion waits.

## t389

On 2026-12-24, four five-second windows on Crunch with no presented
frames used about 2–3% of one CPU on the owner thread. Session attributed
1,829–2,228 waits to input per window, including 1,605–1,984 expirations.
The observation in `~/.local/state/t331/t121-live-scroll.wr5ka5mR` mixed
wheel use and scrollbar drags. Its initial interpretation of the counts
as packet wakes, and the resulting cost per wake, do not hold.

With a physical seat, the [wait plan](../../../crates/sophia-session/src/live_session/owner_loop/wait_plan.rs)
caps the wait at 1 ms for pending work. Input wins ties. `selected_input`
counts turns assigned that cap, and `expired_input` counts waits that ran
to the deadline. Any ring can end a wait early. The [held work](../../../crates/sophia-session/src/live_session/owner_loop/owner_held_work.rs)
could be repeat, pending keys, buffered motion, a focus handoff, input
held for a lease, policy work, a floating gesture or cursor enlargement.
The retained records do not identify which.

Use t121's normal-session guest as the baseline. Proof sessions with a
physical seat impose their own 1 ms cap even when idle. Compare idle,
motion and wheel separately at matched rates and duration. Record admitted
events, selected and expired waits, owner CPU and frame timing. Identify
the outstanding work before changing scheduling. Retain aggregate counts
only.

Show fewer unnecessary expirations for the identified case with the same
workload. Verify prompt delivery, repeat, release, focus handoff and
frame deadlines, including a held event with no subsequent input. Check
for lost events and spinning. If a safe reduction cannot be demonstrated,
keep the current wait and record the limiting case.

## Validation and remaining work

- [x] Measure wheel delivery and decide whether to sum axis deltas (t121).
- [ ] Route one touch contact as the pointer. Keep the last motion per
  contact at each frame boundary. Check release, cancellation and device
  removal without transferring a press to another contact (t122).

## Connections

- [Pointer motion reaches the X frontend one event at a time](c4x3drli-pointer-motion-reaches-the-x-frontend-one-event-at-a-time.md) —
  the per-event fault, repaired for motion.
- [A blocking cursor-only commit spends the vblank the next frame needed](0lamaqyi-a-blocking-cursor-only-commit-spends-the-vblank-the-next-frame-needed.md) —
  the blocking-commit fault, which this audit finds has no sibling.
