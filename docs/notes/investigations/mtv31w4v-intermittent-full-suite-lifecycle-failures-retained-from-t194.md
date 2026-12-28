---
id: mtv31w4v
date: 2026-10-13
kind: investigation
status: investigating
tags: [validation, tooling]
---
# Intermittent full-suite lifecycle failures retained from t194

## t194

**Merged into t458 on 2026-12-27.** The first pattern, the prepared runner, is explained and its test is fixed
(904169073). Nobody has shown that the other five have one cause.

The scope is fixed to the six failure patterns left open in the
[September inventory](#t194-history-moved-from-the-task-queue-2026-10-13)
and the original hang from t228. File a new task for a different failure.

| Failure | Tests in `sophia-x-authority` |
| --- | --- |
| Prepared runner reports unexpected turn counts | `a_prepared_runner_owns_state_before_exposing_its_real_producer` |
| Transaction IDs collide between invocations | `obligations_from_two_invocations_stay_distinct_after_their_frames_are_gone` |
| The worker's unsent raster item is missing on shutdown | `losing_the_command_channel_keeps_the_unsent_raster_envelope` and `an_ordinary_stop_keeps_the_unsent_raster_envelope` |
| The launch scope exceeds the unwind deadline | `an_unwind_after_a_worker_started_collects_it_through_the_guard` |
| Disconnect returns `NotAdmitted` | `a_recipient_disconnect` |
| Failed output or control credit under withheld custody | `withheld_generic_recipient_custody_keeps_failed_output_and_control_credit` |

For each pattern, record the cause and resolution under load. Keep isolated
reruns separate from full-suite results.

If the [original t228 hang](1qfs8k41-the-xts-event-section-on-the-host-and-on-xvnc.md#t228-history-moved-from-the-task-queue-2026-10-13)
recurs, name the blocked test and give its wait a deadline that fails the
test. Keep the bounded wire reader. An existing `MappingNotify` timeout
under load is a different observation.

### Prepared runner on 2026-12-24

The Bean workspace check of `cd4f080ae` failed in
`a_prepared_runner_owns_state_before_exposing_its_real_producer`.
One press was taken but the first turn reported one start instead of
three. Bean retained `~/.local/state/sophia/integrated-cd4f080ae.qwCEljt1/full.log`
(SHA-256 prefix `6f18d3bb89dc`). It did not record elapsed time for
that turn.

The runner stops a turn on overrun. The service budget allows 2 ms
of charged work in a 16 ms interval. Descheduling inside a step counts
against the allowance. Rolling into a new interval also resets usage.
Neither event is a failure to account for a press.

On the same source, a temporary 4 ms delay before execution accounting
finished reproduced one start, zero terminal steps and 2.506 ms overrun.
With the same delay and the fixture change, the turn charged 4.835 ms
and reported three starts, two terminal steps and one enqueue. These
isolated controls demonstrate a sufficient cause. The original delay
cannot be reconstructed. Bean retains both patches and results under
`~/.local/state/sophia/runner-charge.tqsl0VMR`.

The [fixture](../../../crates/sophia-x-authority/src/x11_socket/tests/private_runner.rs)
checks the planned budget before giving this accounting test a single
window that cannot expire during the turn. The start limits, cleanup
reservation, exact counts, recipient and idle next turn remain checked.
The production budget, watchdog and separate exhaustion test are unchanged.

The unmodified fixture also passed in the full Crunch check of
`a73535021`. On Bean the test-only change `904169073` passed the
X authority library with all features (1,404 passed, one ignored),
the input authority suite, formatting and layout. See
`~/.local/state/sophia/runner-fixture-904169073.zCebt9Hz` on Bean.
That was a focused check. The other five patterns remain open.

## t194 history moved from the task queue (2026-10-13)

Retained verbatim from the task description; dates and remaining-work claims
below describe that record, not a new validation run. Task state stays in
[the queue](../../../todo.md).

Capture and settle the prepared-runner turn counts under load: x11_socket::routing_tests::a_prepared_runner_owns_state_before_exposing_its_real_producer (private_runner.rs:115) failed once in a full 'cargo test -p sophia-x-authority --lib' run beside other suites and passed three times alone; it asserts the exact starts, terminal steps, cleanup starts and enqueues of one service turn after one submitted press, with no wait, so either a turn's accounting depends on how far the producer's threads got before the turn (an assertion to widen or a fixture to sequence) or the count is wrong under contention (a bug). Reproduced 2026-09-24 with four copies of the routing tests running at once (eleven of twelve runs failed): a_key_through_the_service read the delivery cell's answer before it was written (7 of 12; now waited for), c_exact_origin read the other origin's store before its refusal's release (5 of 12; now waited for), and once each: d_service_exit 'assertion failed: step.charged' (m3_acceptance_lifecycle.rs:545), obligations_from_two_invocations_stay_distinct and a_stalled_private_reader 'each frontend numbered its transactions from one: the numbers collide, TransactionId(5)' (private_service_egress.rs:706, private_stalled_reader.rs:331), an_unwind_inside_the_private_service (private_service_egress.rs:112) and private_service.rs:374, the store-untouched shape again. The prepared-runner turn count did not recur. Settle the remaining five the same way, or find the counter they share. Found 2026-09-25, twenty-four loaded runs (four copies of the routing tests at once, six rounds): the counter is the service budget's charged time, two milliseconds per sixteen-millisecond interval charged in wall-clock, which one slow step under load empties for the next, so the next step yields TimeExhausted and a test that expects a charged step fails (d_service_exit 'assertion failed: step.charged' twice in twelve, a_terminal_step_whose_watch_refuses 'an admitted visit reports a step, not a yield' once); the lifecycle acceptance's step_charged and the runner test now retry a budget yield after its retry_after, bounded at three seconds, as production does on its next tick, and d_service_exit did not recur in the twelve runs after. Seen once each and still open: losing_the_command_channel and an_ordinary_stop_keeps_the_unsent_raster_envelope 'the transport still holds the worker's item' (private_service_egress.rs:378, twice across the hunts), obligations_from_two_invocations 'the numbers collide, TransactionId(6)' (a second frontend continuing the first's count, so the rounds share state under load), b_shared_hold Saturated (the route queue full under load, m3_acceptance_keyboard.rs:296), an_unwind_after_a_worker_started 'the launch scope did not return within the harness bound', d_service_exit's waited_for on admission_pause_pending, and a_recipient_disconnect Runner(Admission(NotAdmitted)) (m3_acceptance_recipient.rs:74). A third hunt of eight loaded runs with both retries in place passed seven, the one failing run losing b_shared_hold and obligations_from_two_invocations again and withheld_generic_recipient_custody_keeps_failed_output_and_control_credit once; neither budget shape recurred. Settled 2026-09-26 (merged f01f554a): the full-gate lifecycle abort was the fixture actor-tracking leak (a78329c61, Drop retires its origin and joins are asserted outside the tracking locks); b_shared_hold now retries its documented Saturated answer within five seconds (58f66e08); the policy worker's rejected-profile case awaits termination instead of requiring a closed channel at once (3cfc9856). With these, five sequential X-authority library runs were clean and the full offline gate passed 5805/0/64. Still open: the prepared-runner turn count, obligations_from_two_invocations' TransactionId collision, losing_the_command_channel/an_ordinary_stop's held worker item, an_unwind_after_a_worker_started's launch-scope bound, a_recipient_disconnect NotAdmitted, and withheld_generic_recipient_custody.
