---
id: z8946uhk
date: 2026-11-27
kind: investigation
status: closed
tags: [investigation, supervisor, wm]
---
# A failed authenticated WM replacement stops the Session owner while it is reaped

## Question

Can a supervised process stop make the Session owner thread sleep? The question
came from reading Triad pull request 14, which moves shell ownership out of a
daemon whose compositor thread could starve on a blocked child wait. niltempus
asked whether Sophia has the same exposure. This is t345.

## Evidence

Read at Sophia `162b91197`. `ProcessSupervisor::terminate`
(`crates/sophia-runtime/src/supervisor/process.rs`) signals the child and then
sleeps in 25 ms steps until it is reaped. A process-group child receives `TERM`
and is killed only after a two-second grace period. The supervisor also has a
nonblocking pair, `request_termination` and `poll_termination`.

The window manager is a process-group child and is launched with Factotum
authentication in production (`live_session/run.rs`). Its replacement is polled
on the owner thread from `owner_loop/wm_phase.rs`. When a replacement started
and a later step failed, the error arm of `poll_wm_authentication`
(`live_session/wm/public_policy/authentication.rs`) called `terminate` and then
released the launch lease. The owner could therefore sleep for up to two
seconds.

Other blocking calls were checked and left alone. The unauthenticated shell and
WM paths, including the five-second shell accept in `launch_and_negotiate`, are
not selected in production. `Drop` implementations and session shutdown may
block. Control restarts run on the `sophia-wm-restart` thread, and protected
spawns with their bubblewrap peer discovery run on the spawn worker
(`launch_authentication/spawn.rs`).

Two other concerns raised by the Triad change do not apply. Sophia stops a
child through the handle or process group it owns, never by name; a start is
refused while a child is held, a launch specification cannot be replaced until
the child is reaped, and an older launch generation is rejected. Every
supervisor deadline uses `Instant`.

## Finding and resolution

The error arm now calls `request_termination` and keeps the lease. Bubblewrap's
parent-death signal follows the spawning thread, so the lease must outlive the
child; it is released only after the child is reaped.

Two paths follow. When a desktop reload is pending, the arm requests a
transport restart, and `poll_public_restart` already waits for
`poll_termination` before it installs the next replacement, which then releases
the lease. When the WM becomes degraded, nothing restarts it, so
`poll_wm_authentication` reaps the stopped child on later owner visits and then
releases the lease. A failure before the first commit still returns the error
and ends the session, where `Drop` reaps.

The boundary is unchanged: the Session owns WM process lifetime, and the WM
remains a policy client that starts nothing. Hagia needs no supervisor.

## Validation and remaining work

`normal_wm_startup_and_both_replacements_require_fresh_authenticated_launches`
(`crates/sophia-session/tests/support/policy_transport_selection.rs`) now makes
a started replacement fail, then asserts that the failing visit leaves the
child unreaped with its lease held, and that a later visit reaps it and
releases the lease. Against the unchanged source the test fails on "the failing
visit must signal without reaping". The checks assert state and do not time
anything.

`cargo xtask check` ran from the candidate tree with devices and network hidden
and ended `exit=0`; `cargo xtask check layout` and `cargo fmt --all --check`
also pass. The green and red test logs and the gate log are retained under
`~/.local/state/sophia/development-evidence/t345-wm-stop-01/`.

No physical acceptance is claimed or needed; which processes start and stop is
unchanged. Two limits remain. A failure between the replacement's start and its
installation as the session's supervisor (a missing transport) still drops the
started supervisor on the owner, which blocks; that arm reports an internal
invariant failure and was not changed. `poll_termination` signals the process
group after it has reaped the leader; the identifier could be reused only
across a full PID wrap inside one call, and the reap path was left as it is.

## Connections

- [Architecture](../../architecture.md) assigns process lifetime to the session
  supervisor and keeps layout policy out of it.
- [Project Hagia](../../project-hagia.md) lists process spawning among the
  things the window manager does not do.
