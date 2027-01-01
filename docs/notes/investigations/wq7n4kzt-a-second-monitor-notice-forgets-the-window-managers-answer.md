---
id: wq7n4kzt
date: 2026-12-31
kind: investigation
status: implemented
tags: [investigation, output, session, window-manager]
---
# A second monitor notice forgets the window manager's answer

## Question

Why did one monitor return under lock take eleven seconds when the others took
less than one?

## Evidence

A private guest with two heads on one virtual card, Sophia 39c4d44fd, in
`~/.local/state/sophia/development-evidence/t297-kleis-stale-image-b3de46f5/214029-fix1/console`.
The times are the guest's own.

- 02:41:16.409 Transition 7 is published with `policy_required=true`. The
  window manager's layout (transaction 9) commits directly after it.
- 02:41:16.661 Transition 8 has drained the old native owner. Its notice is the
  second for the same return, and the outputs are the same. Transition 7 never
  logged `policy_settled`.
- 02:41:16.784 Transition 8 is published with `policy_required=false`.
- 02:41:26.785 The wait ends with `reason=window_manager_silent`.

It was one of 64 monitor changes in four guests.

## Cause

Session asks the window manager for a layout when it publishes changed outputs,
and holds application input until an answer commits. An answer counts when the
commit serial has passed a baseline taken at publication.

A second notice takes the topology out of `Published`, and the wait is looked at
only in that phase. An answer that commits during the second rebuild is
therefore not seen. The next publication keeps the wait, as it must, but it also
moved the baseline past the answer. The same outputs ask the window manager
nothing, so no further commit comes and the wait can end only by its time.

## Change

Only a publication that asks the window manager moves the baseline. The ten
seconds for a silent window manager, and the rule that an answer for the outputs
before does not settle changed ones, stay as they were.

The tests are in `crates/sophia-session/tests/support/output_answer_wait.rs`.
They drive the real window manager owner and topology owner with a captured
transport and a given clock. The owner loop itself has no device-free driver, so
a source check covers the call in `topology_phase.rs`.

With the old rule the answered case waits the full time and reports the window
manager silent, as in the guest. With a baseline that never moves, an old answer
settles changed outputs. Each of the two breaks exactly one test.

## Linux checks

On Bean, Sophia `59bf3325a` passed strict workspace Clippy, layout and the
offline gate. The log contains 12,515 Rust passes across 1,039 groups
(including helpers), 422 ignored and no failures. The 24 Python runs cover
306 tests, with 21 skipped. All four tests above passed. Gate log SHA-256
`1962b59b432029cd0cb56de40bb1e0cc6c28a39eb2c7e4bcfe3ad85d627f249e`.

On Crunch the same 29 panel tests failed on both `39c4d44fd` and
`59bf3325a`. All 29 passed on Bean. Replaying those binaries on Bean with
both memory lock limits set to 1 MiB in the child still passed. At 256 KiB
all 29 failed. This shows sensitivity to the limit, but leaves the difference
between hosts unexplained.

## First combined guest

Sophia `187534e37` joins this change with the lapsed frame demand fix
`056906348`. Its 89 focused Linux tests and strict Clippy passed. The
read-only agent kit started and stopped with one virtual output and two
surfaces. It cannot exercise a monitor change under lock.

The scratch release `niltempus-f019f9d54a3c76d9cc28` paired that join with
Kleis `b3de46f53`. Guest one of three **failed** and the series stopped.
The evidence on Crunch is
`~/.local/state/sophia/development-evidence/t297-joint-187534e37-failed`.
Its SHA256SUMS digest is
`e67d7e79eff52312241fa8aa7ed2964173e0f9008e0179f976be54eb10c1beb0`.

All 16 changes on two virtual heads settled with a layout answer. The
longest return took 0.762 s. No lock connection ended and no picture
stood still. Every publication asked for a layout, so this run did not
repeat the second notice in the original failure.

On the first unplug, head 2 left and Kleis reported a refused record for
output 1, allocation 1, generation 2. Head 1 changed picture 21 times in
the next three seconds. The log identifies neither the record kind nor
the generations Session published. The startup policy advances output
generations, while a fresh scan projects every group at generation 1.

The guest rejected the wrong password and unlocked with the right one.
The driver judged the refusal before checking the restored wallpaper or
asking for logout. It stopped the guest on failure, so the missing clean
exit does not establish a logout fault.

## Not settled

Why one return gave two notices is unknown. The combined run leaves
recovery and logout open. The attended checks for t297 still need the
installed release and physical monitors.
