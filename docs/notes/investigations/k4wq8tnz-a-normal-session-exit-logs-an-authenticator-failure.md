---
id: k4wq8tnz
date: 2026-12-23
kind: investigation
status: investigating
tags: [investigation, session, lock, diagnostics]
---
# A normal session exit logs an authenticator failure

## Question

A private two-output guest locked and unlocked with Kleis, then logged
`sophia_live_session_lock schema=1 status=authenticator_failed error=Closed`
50 ms after `bounded_complete`. Is that a lock problem or only teardown?

## Evidence

- Source: Sophia `5ad5884a3`, read on 2026-12-23. Guest log:
  `~/.local/state/t331/normal-t364-Y6Gj66il/trials/kleis.log`, synthetic input
  and software display.
- The same agent refused the wrong password and accepted the right one, then
  ran 24 more seconds without an error. Cleanup was clean and the session
  returned 0.
- `SupervisedAuthenticator::drop` closes the launch service before its fields
  drop. That invalidates the queue and wakes the supervisor thread, which polls
  the agent before it looks at the attempts channel. It sees `Closed` and
  reports a failure instead of stopping quietly.
- A lost agent reads differently: `error=Transport(...)` or
  `error=agent_exited`.
- `37e2cc90a` added the wake. Lock logs from 17 December, before it, do not have
  the line.

## Finding and resolution

This is teardown, not a lock failure. The log does not record what closed the
queue, so the cause comes from reading the source. It is not reproduced by a
test yet.

## t380

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. Session closes its own
unlock agent without a failure line (79e500006); tests cover the quiet close and that a queue closed while Session
runs is still reported. The two-layout lock guests of t386, which contain the fix, lock, unlock and end cleanly
without the line. A start that fails still prints it, which is outside this task.

Stop quietly when Session itself closed the launch service. Keep reporting
every other failure, including a `Closed` queue while Session still runs.

Done when:

- a test drops an idle authenticator and finds no `authenticator_failed`, and
  fails without the fix;
- a test invalidates the queue while Session still holds the authenticator, and
  still finds the failure and a replacement agent;
- one existing guest lock run ends without the line.
