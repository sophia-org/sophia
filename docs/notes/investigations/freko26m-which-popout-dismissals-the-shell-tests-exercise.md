---
id: freko26m
date: 2026-12-30
kind: investigation
status: investigating
tags: [investigation, shell, input]
---
# Which popout dismissals the shell tests exercise

## Current resumption

[Task t538](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t538)
remains open. Sophia `452bb3972` implements launcher precedence and outside
dismissal. Three of the eight cases in the exit have direct tests. In
particular, a reply to a late frame does not establish that the renderer
eventually removed the popout.

## What the tests show on 2026-12-30

The [decision](../decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md)
gives the launcher precedence across outputs. The
[shell contract](../../sophia-shell-files.md#negotiation-and-pacing-outcomes-normative)
requires Session to consume the outside press and keep the grant live when
it cancels a frame during withdrawal.

| Case | Evidence at `452bb3972` | What remains |
| --- | --- | --- |
| Launcher opens over a popout | The [Session test](../../../crates/sophia-session/tests/support/component_reconnect/dismissal.rs) checks withdrawal without an owner reply, allocation loss, refusal of a new popout and a live connection. | Covered in the harness. |
| Press on another component | The [Engine tests](../../../crates/sophia-engine/tests/content_stack.rs) exercise surfaces above and below the popout. The press dismisses the popout and activates neither component. | Covered in Engine. |
| Press on the bar that owns the popout | Presses on other components exercise a different binding. | Press a target on the same bar and check that it does not activate. |
| Press on another output | [Session routing](../../../crates/sophia-session/tests/support/transient_dismissal.rs) uses two headless outputs and presses on each. | Covered with synthetic input. |
| Two popout owners | Only the bar can own a popout today. | With [t537 stage 2](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t537), try a second owner while the first remains live. |
| Escape | The decision distinguishes component focus from application focus. | Exercise both after [t536](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t536) admits component focus. |
| Unresponsive owner | The [action tests](../../../crates/sophia-session/tests/support/content_actions/transport_tests.rs) preserve the deadline across a full queue and an acknowledgement. A lock can interrupt the wait. | Leave an outside dismissal unanswered through the deadline and observe withdrawal without a lock. |
| Busy renderer | The [late frame test](../../../crates/sophia-session/tests/support/component_reconnect/dismissal.rs) receives outcome kind 3, reason 11, while the connection stays open. The harness defers withdrawal without a native renderer. | Hold the renderer busy, then let it complete the withdrawal while the component continues running. |

## Test environment and limits on the published commit

The Linux check on Bean used tree `605ab018a3824f3908c49942a0ce5033f4bb3830`.
The first checkout had group-writable files. After correcting their modes,
three reviewed-program tests still rejected a group-writable ancestor.
A fresh checkout under the home directory with umask `022` passed on the
same commit. The three logs are `~/checks/t538-p7/gate{1,2,3}.out` on Bean.

The final run of `cargo xtask check` reported 12,174 tests passed and 387
ignored. The C SDK at `284eea153` passed `make check`. The Rust SDK at
`0bbd4a61b` passed 1,241 tests with one ignored. Both carry the contract
from Sophia `53264eb50`. Bean had no device for the buffer-age or GLX/EGL
pixel checks. These runs did not exercise a physical bar and launcher.

## Follow-up on 2026-12-30

The private tests at `d965e7e39` add the same-bar press, unanswered
dismissal and delayed completion cases. They also send a press over an
application window and check that neither press nor release reaches it.
The control click without a popout reaches the window. The Session cases
ran on Linux before the following Engine change.

An Engine regression test found a press held on a component above the bar
could still activate after a popout opened. At `0f04b9ccc`, the Engine
tests on macOS passed with a check for a different owner's popout on the
next pointer event. An unchanged target on the bar keeps its press. That
check alone can miss a popout that opens and closes between events. The
stationary case and the combined Linux run remain unproved. Neither
private commit is in the published result above.
