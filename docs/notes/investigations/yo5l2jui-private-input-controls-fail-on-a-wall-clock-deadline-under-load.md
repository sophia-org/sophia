---
id: yo5l2jui
date: 2026-09-19
kind: investigation
status: investigating
tags: [investigation, tooling, session]
---
# Private input controls fail on a wall clock deadline under load

## Question

`cargo xtask check` intermittently fails a private-input control that passes
alone and passes contained. Is the production code at fault, is the control at
fault, and was it introduced by the build-cost work that landed beside it?

## Evidence

Failures observed under `cargo test --workspace --all-features` with the gate's
own isolation (`XDG_CONFIG_HOME` redirected, `SOPHIA_SHELL_CONFIG` and
`SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE` removed), which is what
`check.rs:386` sets up:

| tree | runs | failures |
| --- | --- | --- |
| `master` at 92ca9b56 | 12 | 3 |
| build-cost branch at afda8c77 | 12 | 3 |

The same control, `a_control_refused_for_now_keeps_its_place_and_its_transaction`,
accounts for most of both. A second control,
`an_unreadable_surface_ledger_refuses_rather_than_reporting_an_empty_one`, failed
once. Run alone the first control passed 10 of 10; under the package's own lib
suite, 5 of 5; contained as part of the `private-session-lifetime` component
suite, 27 of 27.

**The rate is the same on both trees, so the build-cost work did not introduce
it.** `debug = "line-tables-only"` changes DWARF sections, not generated code,
so it can shift timing but cannot create a race.

### Mechanism

`private_input_session.rs` defines `WAIT` as 20 seconds and uses it as a
wall-clock deadline in **15 controls**, each shaped like:

```rust
let deadline = std::time::Instant::now() + WAIT;
while !delivered {
    let report = fixture.handle_mut().apply_committed(Duration::from_millis(50))?;
    // ... scan effects, set `delivered` ...
    assert!(std::time::Instant::now() < deadline, "...");
}
```

The loop pumps until the service thread redelivers. Under
`--workspace --all-features` the suite competes with several hundred other
tests across many binaries, and the service thread can be starved past the
budget. Nothing asserts that the system behaved wrongly; the control gives up
waiting.

### Why this matters more than an ordinary flake

These controls were written to kill named mutations — the first one exists to
kill M6, "discard retained bridge work". A control that fails on a timeout
reports the same outcome whether the mutation is present or the machine is
merely busy. That is the precise failure mode the M4 mutation exercise existed
to find: a control that passes or fails for reasons other than the defect it
names.

The assertion message compounds it. It reads:

```text
the deferred control was delivered under its original transaction
```

which describes the **success** condition, but only fires on timeout. A reader
is told the opposite of what happened.

### What the wait was first read as (2026-09-19)

Measured while adding three library tests for the XTEST injection policy, two
of which start a private input service. The run is
`cargo test -p sophia-session --features native-session --lib`, with `SOPHIA_*`
cleared, on the desktop host with a live session:

| library binary | wall time | outcome |
| --- | --- | --- |
| pristine `45aee143` | 4.06 s | 4 of 4 green |
| plus one non-starting test | 4.06 s | 2 of 2 green |
| plus a second service-starting test | 4.06 s | 2 of 2 green |
| plus a third, starting two more services | 20.1 s | failed 2 of 3 |

The two failures were not the same test: one was
`a_control_refused_for_now_keeps_its_place_and_its_transaction`, the other
`a_stop_counts_receipts_nobody_drained`. The 20-second runs are the failing
test spending its whole budget; the passing runs of the same binary finish in
4.06 seconds, so the cost is the deadline being waited out, not the suite
being slower. Cutting the added tests back to one service returned the binary
to 4.06 seconds and 4 of 4.

This was read, on 2026-09-19, as the wait being starved rather than stalled,
because the same binary passed or failed according to how many other services
were started beside it. That reading was wrong, and the next section says what
the silence actually was. What the measurement does still show is that the
margin is one service-start wide.

### What the silence actually was (2026-09-20)

The progress-reset wait was built first and measured under a deterministic
load: 64 CPU spinners on the 32-core host, session library suite only.

| control | stall bound | runs | failed | at |
| --- | --- | --- | --- | --- |
| unrepaired | 20 s wall clock | 10 | 8 | ~21 s |
| progress-reset | 20 s stall | 10 | 7 | ~21 s |
| progress-reset | 150 s stall | 3 | 1 | 151 s |

Starvation and stall produce the same silence, so the repair could not tell
them apart, and at 150 seconds the awaited delivery had still not arrived on
a machine that finishes the test in 4.5 seconds otherwise. A probe that stops
the service on the first `Ended` and prints the stop then found the answer in
three failing runs out of six, identical each time:

```text
X11 route queue is full for client 1
```

**The service had died.** A bridge whose service has ended reports `Ended` on
every `apply_committed`, which is correctly not progress, so the wait sat on a
dead service until its bound expired and then reported the bound. The death
itself, a two-deep per-client control queue filled by a merely descheduled
client worker and a route error the private turn cannot survive, is a product
defect in `sophia-x-authority`, recorded in
[A full per-client control queue ends the whole private input service](1lv1gg5u-a-full-per-client-control-queue-ends-the-whole-private-input-service.md)
and filed as t130.

Also seen once in six under the same load, in a different family:
`policy_transport_worker_tests::rejected_profile_admission_fails_before_negotiated`
asserts `try_event()` is `Err` after the failure event and found another
event there. Filed as t132.

## Finding and resolution

Two defects, one in the controls and one in the product.

**The controls** bounded an asynchronous wait with a wall clock, on a budget
that suite concurrency can exceed, reported the timeout in language that
described success, and could not tell a starved bridge from a dead one.
Resolved 2026-09-20 in `private_input_session.rs`, all fifteen sites:

- One loop under two entry points, `wait_for` and `spin_for`, generates every
  failure message. A site names its goal as a noun phrase and supplies a
  `seen` closure that is evaluated only on failure, so the old shape, a
  sentence that reads as true, is no longer expressible.
- `wait_for` resets a 20-second stall bound on any movement of the bridge
  (`advanced`: batches observed, commits, a submitted effect, or a refusal
  that released its entry) and keeps a 120-second ceiling for a mutation
  that keeps the bridge busy without delivering. A deferred head's restated
  refusal is deliberately not movement. `spin_for` is for the waits with no
  signal at all (a delivery's terminal answer, a boundary row, an armed
  fault) and is bounded by a 60-second clock that says so.
- A bridge that reports `Ended`, or a service whose readiness is no longer
  `Ready`, is `Progress::Lost`: the wait stops the service and fails at once
  with the stop's own account. On this host that turned a 20-second silence
  into a 16-millisecond failure reading
  `the private input service ended while this waited; ... X11 route queue is
  full for client 1`.
- `Fixture::pump` now judges movement before it moves the effects into the
  harvest, and `Fixture::step` is the one pump-and-scan shape the sites use.

**The product** ends the private service on a full control queue. That is
t130, and until it lands the twelve-run bar below cannot be met: the controls
will fail at the recorded rate, but in milliseconds and by name.

## Validation and remaining work

- [x] Establish whether the wait is starved or genuinely stalled: neither.
      The service was dead, by the stop report of 2026-09-20.
- [x] Choose a resolution and apply it to all 15 deadline sites: progress
      waits with a ceiling, and `Lost` on a dead service.
- [x] Correct the assertion messages: generated, none written at a site.
- [x] Deterministic trigger before and after: 64 spinners. Before, 8 of 10
      failing at the 20-second bound with a message describing success.
      After, the same runs fail at once naming the route-queue death; on the
      quiet machine, 1 of 3 library runs, in 16 ms.
- [x] Re-measure over at least 12 runs under the gate's isolation once t130
      has landed, against the 3-in-12 baseline. Done 2026-09-22 on `03fd1437`:
      **12 runs, 12 green, zero failures**, against 3 in 12 on `92ca9b56`.
      Each run is `cargo test --offline --workspace --all-features` under the
      isolation `crates/xtask/src/check.rs:515` sets up -- a fresh mode-0700
      `XDG_CONFIG_HOME`, `SOPHIA_SHELL_CONFIG` and
      `SOPHIA_RUN_REAL_ATOMIC_SCANOUT_SMOKE` removed -- on the 32-core desktop
      host with no added load, which is the baseline's own profile. Logs are
      retained per run in `.artifacts/t115-wait-remeasure/`.

      The three controls the baseline named --
      `a_control_refused_for_now_keeps_its_place_and_its_transaction`,
      `an_unreadable_surface_ledger_refuses_rather_than_reporting_an_empty_one`
      and `a_stop_counts_receipts_nobody_drained` -- each report `ok` in all
      twelve, so this is twelve executions of the controls and not twelve
      suites that skipped them. Runs took 88 to 90 seconds, a two-second
      spread: the old shape spent its whole 20-second budget before failing,
      so a wall-clock give-up would have stood out in the duration alone.
      Between runs the executed count varies by one,
      `gbm_backed_platform::native_gbm_backed_platform_maps_open_failure_to_unavailable`,
      which depends on the host's GBM device and is unrelated to these
      controls.

      Twelve of twelve does not prove the rate is zero; it puts it below what
      twelve runs can resolve, against a baseline that failed three times in
      the same number.
- [ ] The same wall-clock shape elsewhere is t131: `x11_socket/tests/routing.rs`
      (12 sites), `tests/support/m3_acceptance_c.rs` (9),
      `tests/connection_wait.rs` (6), the desktop comparison `workload.rs` (6),
      the xterm command (6), the shell launcher (5), and the fixed-step class
      such as
      `state_only_frozen_release_retains_original_request_then_applies_once_after_exact_thaw`
      in `tests/support/private_state_only.rs`, which pumps a fixed count and
      cannot say whether it waited long enough.

      **Routing slice, 2026-12-18.** `routing.rs` is now 36 files,
      `tests/support/routing_*.rs`, all mounted into one lib test module.
      I recounted them by what each wait does:
      - A: conditions polled against a 1–5 s clock (6 sites).
      - B1: fixed windows whose later assertion needs another thread to have
        reached a point (3 sites).
      - B2: fixed windows that only go vacuous when the point is missed
        (10 sites).
      - C: short positive `recv_timeout`s, not yet sorted into real waits
        and sends already made (about 30 sites).
      - D: absence checks (several sites).
      - E: generous socket and channel timeouts (about 25 sites).

      This slice moves A and B1 onto `wait_until` in
      `routing_places_and_homes.rs`, which:
      - names its goal and the last state it saw;
      - fails at once when the thread the goal depends on has finished;
      - is bounded by `waited_for`'s attempt cap. That cap is a count of
        polls, not an elapsed time.

      B1 now waits on the running writer and on the one claimed operation
      for the fixture's client and transaction. It reads both through
      `cfg(test)` `try_lock` probes, `writer_running` and
      `execution_claimed`, which never block.

      Two contractual bounds are unchanged:
      - `writer_join` keeps its 2 s bound, because stopping bounded is its
        claim.
      - `operation_work`'s 5 s shutdown bound stays as it was.

      `registry_records` now polls through `waited_for`, with no clock of
      its own. Its reads under the barrier don't panic, and its assertion
      still runs after the barrier is released.

      Evidence, with a temporary 400 ms delay before the writer records
      itself and before each router starts:
      - the old windows failed all three B1 controls, and the new waits
        passed them;
      - 30 runs of the seven touched controls, pinned to two CPUs beside
        four spinners, all passed.

      **C sorted, 2026-12-18.** Of the 30 short `recv_timeout`s, I first
      read four as absence checks and left them unchanged. I screened the
      other 26 by setting each to zero and running their 18 tests 20 times,
      single threaded, and then read every site that passed. They sort into
      three groups:
      - The four absence checks, which belong in D, not screened:
        `handover_endpoints` "a fence waits", `notice_passes` "no answer
        yet", `control_outcomes` "no outcome is invented", and
        `unreadable_endings`, whose timeout means "nothing published".
      - 21 sites in 14 tests read a message the test's own thread had
        already caused to be sent, or that a thread sent before being
        joined. They passed 20 of 20 at zero, and need no wait.
      - Five sites in four tests are real waits on another thread. They
        failed 20 of 20 at zero:
        - `a_writer_applies_a_control_and_its_credit_is_released_once`
          (1 s);
        - `a_claimed_control_is_not_cancelled_out_from_under_its_writer`
          (500 ms);
        - `a_writer_refused_the_claim_produces_no_effect_and_no_outcome`
          (1 s);
        - `pending_control_gets_the_next_output_lock` (2 × 1 s).

      Those five now go through `received`, which receives through
      `wait_until` and fails at once when the sending thread has finished.
      With a temporary 1.2 s delay before a writer emits its
      acknowledgement and before the control thread's send, the old
      timeouts failed all four tests and `received` passed them. A forced
      wait on two finished senders failed at once, reading "the thread it
      depends on finished first; last seen: Some(Disconnected)".

      `pending_control_gets_the_next_output_lock` keeps an unbounded spin on
      `control_pending`. It has no clock to replace, so it is out of this
      row.

      B2, D, E and the other files listed above stay open.

      **The rest of the row, 2026-12-18.**

      Files the row named:
      - `tests/connection_wait.rs` has no wall-clock wait. Its 50 ms
        deadline is the behaviour under test (`Deadline`, one poll round).
        The positive `woke()` calls follow a wake that was written
        synchronously, and the negative one is an absence check. Its 5 s
        deadlines back wakes that already happened, or the deliberate
        120 ms half-close wake, whose two poll rounds load cannot change.
      - `m3_acceptance_c.rs` has four real cross-thread waits on the
        service runner, each bounded at 5 s, and each already failing at
        once on a dropped sender. Their bounds are unchanged; their failures
        now say whether nothing arrived or the sender went first.
      - The desktop comparison `workload.rs` was deleted in `2d69924a9`.
      - The xterm command (`sophia-cli` `x_authority/xterm.rs`) and the
        shell launcher (most likely Session's `metadata_shell/launcher.rs`
        or its execution tests; the survey recorded no path) are production
        code, outside this test-only work, and stay open.

      The fixed-step class is wider than its named test. The private tests
      hold 61 `for _ in 0..N` loops, which sort into four kinds:
      - **Polls that sleep or yield and stop early.** These are already
        attempt-capped waits.
      - **Synchronous runner pumps of 2 to 16 steps on the test's own
        thread.** These are not waits. The named
        `state_only_frozen_release_...` belongs here. Pinning its unasserted
        steps would record scheduling, not a specified invariant, so it is
        left alone.
      - **Maintained-service pumps followed by an absence check.** About 14
        of these assert `Outstanding` or `!completed` after N steps. The N
        is the window under test.
      - **Maintained-service pumps followed by a positive state.** Each
        `final_custody_step` asks the maintenance thread for a step, waits
        up to 3 s for its reply, and sleeps 17 ms when it yielded. So a
        pump of N steps is a hidden clock, and it always spends all N.

      Most of the positive pumps also end in a proof that nothing more
      arrived, such as `acks.try_recv().is_err()`, which needs the whole
      window. Those stay as they are: cleanup `:149`, effect groups `:280`
      and `:419`, control peers `:122`, and control protocol `:271`/`:278`.

      Five `private_control_cleanup.rs` sites assert only a stable positive
      state: a retired record, or credits back to zero. They now use
      `drive_control_until`, which:
      - keeps the same N;
      - stops once that state holds, read without consuming anything;
      - fails with the goal and the last `ObservedStep`.

      The 3 s step reply and the 3 s `finish` and `Drop` waits keep their
      bounds.

      The sleeping polls in the private-service tests all stop early and
      assert what they reached afterwards, so they stay as they are:
      - `private_idle_reclaim` `:69`, `:115`, `:186` and `:246`;
      - `private_terminal_service` `:114` and `:175`;
      - `private_maintenance_scheduler` `:340`;
      - `private_service_egress` `:203`.
      The 50- and 200-step loops in `private_idle_reclaim` are absence
      windows.

      Two tests were the only test-thread waits with no bound at all:
      - `pending_control_gets_the_next_output_lock` spun until the control
        owner registered its priority;
      - `pending_control_gets_the_next_runtime_lock` did the same, then
        blocked on `recv()` for both owners.
      A control thread that panicked first left the suite hanging. Both now
      use `wait_until` and `received`, which fail at once when the thread
      they wait on has finished. The output-lock test's start handshake uses
      `received` too. Lock ownership, ordering and joins are unchanged.

      `a_cancelled_input_write_is_not_reported_as_flushed` never reached
      the write it is named for. It selected only PointerMotion and sent a
      key release, so the input writer waited in the keyboard-readiness
      loop (up to 5 s) and the stop after the 200 ms window landed there.
      With the Cancelled arm changed to report Flushed, it still passed 3
      of 3. It now selects KeyRelease too. Both writer tests in
      `routing_operation_work` (this one and
      `a_writer_parked_on_control_output_still_stops_when_told`) now wait
      on a per-wire test flag. The writer sets it inside the pending-control
      wait, after its stop check, and the test waits on it with
      `wait_until`, failing if the writer exits first. Each writer is put
      under `X11ClientWriters` before the wait, so a failed wait still
      stops and joins it. With each writer's start delayed by 600 ms, both
      tests waited for the park and passed. The input test now fails 3 of 3
      under the Flushed mutation. The old protocol test passed that delay
      without its writer ever reaching the park.

      The other eight sleeps (`routing_close_output` `:1164`,
      `routing_stop_and_wire` `:157`, `:307`, `:1047` and `:1136`,
      `routing_places_and_homes` `:378`, `routing_continuation_places`
      `:1083`, and `routing_operation_work` `:598`) all passed with their
      threads' starts delayed by 600 ms. That does not show they reach the
      state they test. At normal speed, the old `:294` passed, even under
      the Flushed mutation, without reaching its write. Only the delayed
      start made it fail, with ClientDisconnected.

      A reach screen then checked all eight on 462963987. Temporary probes
      recorded which stop exit answered and whether the held lock was
      contended. There was one mutation of the guarded code per test where a
      small one exists, and each test ran 3 times at normal speed and 3
      times with its thread's start delayed by 600 ms.
      - Six reach their state at normal speed and lose it under the delay.
        At normal speed they fail their mutation 3 of 3; under the delay the
        mutation passes, because the other thread arrives after the stop or
        release. They are `routing_close_output` `:1164`,
        `routing_stop_and_wire` `:157` and `:1136`,
        `routing_places_and_homes` `:378` and `routing_continuation_places`
        `:1083`, plus `routing_stop_and_wire` `:1047`. That last one is an
        absence window with no mutation; its home was contended at normal
        speed and free under the delay. These remain timing-dependent.
      - `routing_stop_and_wire` `:307` reaches the recheck under the guard
        in both modes and fails its mutation 3 of 3 in both. Under the delay
        the lock is not contended, so "blocked on the lock" is not
        established, but the assertions do not depend on it.
      - `routing_operation_work` `:598`, `a_writer_blocked_in_a_write_is_still_joined`,
        never reached a blocked write. The protocol writer admits into the
        bounded nonblocking spill (`output_spill.rs`, 16 MiB) and took the
        output lock for all 20,000 events within the window. No thread was
        in a write syscall afterwards; the writer waited in futex, and the
        test passed because the idle writer saw its stop. The spill
        (2593f1a56) postdates the test (80dfca25a). With the grace fallback
        shutdown removed, the old test still passed 3 of 3 in 0.31 s.

      That test is replaced by
      `a_cohort_shutdown_ends_a_write_no_stop_flag_reaches`. A test-only
      stand-in owned by `X11ClientWriters` writes raw bytes to a real
      UnixStream whose peer never reads:
      - the send side is prefilled nonblocking until WouldBlock, then made
        blocking again with a 10 s write timeout as a rescue;
      - the cohort has an independent clone;
      - the stand-in signals readiness before the write and never reads its
        stop flag; the readiness wait is bounded;
      - the test requires the write to end with BrokenPipe, one join, a
        successful outcome, and a return within the existing 5 s bound, with
        the peer still open.
      It passes in 0.25 s. With the grace fallback shutdown removed it fails
      3 of 3 after about 10 s, because the write ended in WouldBlock on the rescue
      timeout. It does not show that the thread was already inside the
      syscall when the socket was shut, or that any current protocol writer
      blocks.

      Two of the six timing-dependent tests now wait on a test-only record of
      reach instead of a sleep. Each record is per instance and set under
      `cfg(all(test, unix))`.
      - `routing_continuation_places` `:1083`: the body sets
        `entered_permit_wait` on its wake state just before its permit wait,
        under the lock that wait releases. The test waits for it with
        `try_lock` and `wait_until`, failing with the last readable state
        if the body exits first. The stopper still ends the body on failure.
      - `routing_close_output` `:1164`: the wire's `passed_control_wait` is
        set when a writer passes the pending-control wait without a stop,
        just before it acquires the output. The started signal and its
        unbounded `recv` are gone. The test polls with `waited_for`, records
        whether the flag was reached and whether the server finished first,
        then always sets the stop, releases the output and joins before
        asserting that record. A stop set after the flag can only be seen
        by the check under the acquired guard.
      With each thread's start delayed by 600 ms, both tests waited and
      passed. Their screen mutations (guard recheck disabled; permit wait
      skipped) now fail 3 of 3 at normal speed and under the delay, where
      the old tests passed them under the delay. The permit-wait mutation is
      caught by the reach wait itself, because the body takes the work
      without parking. An early exit forced before each reach point fails in
      0.01 s, naming the goal.

      The other four now record reach the same way. Each record counts or
      flags an attempt to take a held lock, not a kernel wait.
      - `routing_stop_and_wire` `:1047` and `:1136` and
        `routing_places_and_homes` `:378` hold one `PrivateOrderedHome`
        lock. The home's `lock_attempts` counts callers reaching it through
        `held` or `retaining`; poison handling is unchanged, and its other
        lock sites are not counted. Each test reads a baseline with the lock
        held, and only the thread under test touches that home before the
        snapshot.
      - `routing_stop_and_wire` `:157` waits on the wire's
        `awaiting_exclusion`, set when an ending of a part-written frame goes
        to acquire the output the writer inside still holds. Its holder-ready
        wait is a flag with a bound instead of an unbounded `recv`.
      Each test snapshots reach, early exit and its own while-held
      observation. It then always releases and joins every thread it
      started, and asserts reach, then the original claim, then that the
      thread had not finished while the lock was held. For `:1047`, absence
      means `TryRecvError::Empty`, and the report is read only after the
      join. For `:1136`, the initial store check is asserted after the
      release. The started signals and sleeps are gone.

      With each waiting thread's start delayed by 600 ms (and the `:157`
      holder's too), all four passed 3 of 3. The four screen mutations
      failed 3 of 3 at normal speed and under the delay, each on the test's
      own claim:
      - ending without exclusion: "exclusion was claimed before the writer
        already inside had finished";
      - a bind and retain that do not wait for a held home: "a binding does
        not complete", left `Ok(true)`;
      - the reader holding the store: "the store stays available";
      - the drive asking under the store: 0 of 8 acquisitions.
      An early exit forced before each reach point failed 3 of 3 naming
      reach. A forced `:157` holder exit failed with "the other writer held
      the output first" after its release and joins. Under the delay, the
      old `:1136` still passed its mutation.

### Runtime supervisor exits, December 18

Three supervisor tests missed exits during the Session and runtime
all-features run on crunch. All 44 supervisor tests passed alone.
The three failures each used 100 polls with a 1 ms sleep for a
placeholder child. None checks exit latency.

In a private mount namespace, substituting a 400 ms sleeper for
the placeholder reproduced all three failures. The revised tests
stop on the observed event, keeping each broker's first result and
all authority health observations. They share the exit-status
helper's polling interval with a ceiling of 5,000 retries. All three
passed with the delayed placeholder. A 12 s sleeper exhausted the
ceiling in all three and each diagnostic named the missing exit.
Production supervision and termination deadlines are unchanged.

### Receipts and worker replies, December 19

The [delivery helper](../../../crates/sophia-x-authority/tests/support/m3_acceptance_c.rs)
still tested a five-second deadline before polling the receipt channel.
A receiver that resumed after that deadline could reject a receipt
already queued. The shared [channel check](../../../crates/sophia-x-authority/tests/support/routing_places_and_homes.rs)
now allows 100 unanswered polls of 50 ms each. It fails immediately on
disconnect. The next receipt must belong to the requested delivery.
Skipping a duplicate would defeat that check.

An isolated probe extracted the receipt functions from `e5132c4b9`
and the change. It used a real channel and stand-in receipt fields.
After the first empty poll it paused the receiving thread for 5.1 s.
The sender posted after 200 ms. The original loop reported no receipt.
The changed loop returned the expected outcome. Separate checks on the
unchanged helper body rejected a different delivery, a disconnected
sender and silence through the poll limit. See `wait-check.py` and
`wait-check.log` in `~/.local/state/t331/overnight-2cPxADUT/` on crunch.

Worker startup tests use the same bounded channel check. Where the
test owns the other thread, the routing checks use its completion as
an early failure signal. Checks after synchronous delivery or a join
read immediately. The second cleanup visitor must finish while the
first still holds the record. The test drops the parent lock and
joins both threads before asserting that observation.

All 1,380 X authority library tests passed. Deliberate absence windows,
the synchronous frozen-release steps and production launcher and xterm
deadlines are unchanged. The ledger still names those command paths.

Open work is tracked as t115, t130, t131 and t132 in `todo.md`.

### Half-close and remaining timeouts, 2026-12-24

The December 18 assessment missed a race. A delayed test thread can
first poll after the 120 ms notification and return before observing
the half-close. At `acc56efcc` the test first requires a deadline
and the half-close latch with at most two polls. Only a wait that
made zero polls can be armed again, at most eight attempts in all.
A synchronous notification must then wake the same waiter. The test
still reads the buffered data. Claude reported that disabling the
latch exceeded the poll bound and that forcing the first deadline
to expire before polling exercised the re-arm.

The five-second deadlines in
`crates/sophia-session/src/live_session/metadata_shell/launcher.rs`
bound the worker, presentation and peer in a running desktop. Keep
those timeouts. The external xterm smoke commands already check
channel loss and child exit while waiting for pixels. In
`crates/sophia-cli/src/commands/x_authority/xterm.rs`,
`wait_for_two_xterm_change` and `wait_for_xterm_cpu_state` still
report a pixel timeout without the last state. Retain a finite bound
for the external process. Check a stalled client and one that exits
early before closing the remaining diagnostics work.

The half-close check passed in the full workspace run on crunch at
`b097a794e`. The deliberate absence intervals and synchronous
frozen-release steps retain their original meaning.

### Xterm wait audit, 2026-12-24

At `3dfc40773` the two pixel timeouts now report buffer counts,
generation and previous generation, plus route presence or client and
route counts. The single-client wait also reports whether it saw pixels.
Both waits retain the existing finite deadline, channel disconnect
check and child exit check. A later generation alone cannot satisfy
the changed-pixel test.

On Bean the [new test](../../../crates/sophia-cli/tests/support/xterm_wait.rs)
held a channel open without progress and kept two child processes waiting
on pipes. It then closed their inputs and checked that both waits reported
the exit. The initial test failed on the old timeout. The first layout
run refused the test attribute in the source module. Moving the test
condition to the support file kept the rule intact. The final six CLI
binary tests, layout, format and CLI all-target Clippy with warnings
denied passed. The children were stand-ins. This did not exercise a
real terminal or change any external deadlines.

## Connections

- [A full per-client control queue ends the whole private input service](1lv1gg5u-a-full-per-client-control-queue-ends-the-whole-private-input-service.md) --
  what the silence was.
- [M4 private Session acceptance and what mutation showed](../milestones/pq4wr7xn-m4-private-session-acceptance-and-what-mutation-showed.md) —
  records the controls these deadlines belong to, and why a control that can
  pass or fail for the wrong reason is the specific risk that milestone
  addressed.
