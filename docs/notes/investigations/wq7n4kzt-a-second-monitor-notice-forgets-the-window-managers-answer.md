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

## Not settled

No guest has run with the change. Why one return gave two notices is not known.
