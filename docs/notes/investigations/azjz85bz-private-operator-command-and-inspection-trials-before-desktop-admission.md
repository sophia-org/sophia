---
id: azjz85bz
date: 2026-12-20
kind: investigation
status: awaiting-physical-acceptance
tags: [investigation]
---
# Private operator command and inspection trials before desktop admission

## Current resumption

Use the [shared command](#shared-development-command) on crunch,
`~/.local/bin/sophia-agent`, for disposable development. The
[current installation](#disposable-development-update-on-crunch-2026-12-23) matches
`ede5d5085`. Codex and Claude [exercised separate enrollments](#enrolled-development-on-crunch-2026-12-22)
with scripted consent. Keep build and edit outside the desktop.
Use synthetic data. The outer programs trust the same Unix account.
Use [bounded waits](#waiting-for-a-wm-change-on-crunch-2026-12-23)
on the granted inspection stream after the first snapshot.
Use [agent-kit](../../agent-context.md#comparing-an-installation-with-the-checkout)
to run one probe against both versions.

**Personal access.** In [session 61](#active-withdrawal-on-crunch-2026-12-23)
the owner saw the indicator on both screens before focus moved from
right to left. Session recorded withdrawal while the grant was active.
[Session 55](#attended-withdrawal-on-the-signed-candidate-2026-12-23)
covered idle withdrawal. Both returned to the original greeter.
Leave both one-use entries spent. The
[supervised withdrawal check](#supervised-withdrawal-on-crunch-2026-12-23)
covers the separate restart requirement. The [physical recovery visit](#physical-recovery-on-crunch-2026-12-23)
verified terminal restoration. [Held input during interruption](#held-input-during-interruption-on-crunch-2026-12-23)
passed on a disposable seat. Physical interruption remains open.
Do not repeat the focus or Pause drills to test recovery.

**Ordinary login.** The [installed desktop on crunch](#ordinary-login-on-crunch-2026-12-23)
passed both installation and live checks on `5ad5884a3`. Use the
ordinary greeter entry. The [recovery checks](#takeover-and-recovery-on-crunch-2026-12-23)
confirmed the physical guard was armed. Only a guest triggered it.

**Remote access.** Keep it disabled. The [registered relay](#registered-relay-on-crunch-2026-12-23)
now has a [private tty manager and two guest profiles](#locked-login-on-virtual-kms-2026-12-23).
The first gives a verified human input and frames. The second requires
that human to stay connected while a separately enrolled agent gets
frames alone. Neither profile is part of the ordinary desktop login.

The [managed VT switch](#remote-access-and-vt-return-2026-12-23)
restored the locked guest. A forced switch interrupted the login.
The [repaint candidate](#locked-frame-repaint-on-crunch-2026-12-24)
at `dea4c444b` passed software qualification. It remains uninstalled.
The [window trial](#window-trial-on-crunch-2026-12-24) reached a grant
once on crunch. None of the four starts proved interruption. The owner
stopped the special tty8 visits. [t387](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t387)
owns the remaining release checks. [t381](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t381)
owns real remote verification, physical privacy and recovery.

## Window trial on crunch, 2026-12-24

The [first guest failure](#disposable-window-consent-on-crunch-2026-12-24)
came from packaging. Without `native-session`, the CLI lacked
`session input-guard`. The guard could not arm after PAM. The fix in
`3a628a084` enabled that feature. At `4a7b16228` both the single-head
and two-connected-head guest suites passed with one projection enabled.
The installer at `37bf6cbda` packaged this trial separately from the
ordinary login.

The owner installed the trial on crunch with DP-2 enabled and HDMI-A-2
disabled across two GPUs. The guard armed. These are the four spent starts,
in order, from signed bundles under `~/.local/state/t331`.

| Start | Revision | Result | Evidence directory |
| --- | --- | --- | --- |
| 1 | `37bf6cbda` | The owner approved twice with F12. The witness held a key and saw release 2.04 s later. There was no pointer movement. Expiry fits the timing but the observer could not identify the reason. | `t364-hardware-window.wUQytphP` |
| 2 | `37bf6cbda` | Enrollment was the last review marker. No grant. | `t364-hardware-window.wUQytphP` |
| 3 | `37bf6cbda` with a one-off external launcher | The virtual keyboard attempt ended before the witness appeared. No input, approval or grant. The launcher was abandoned. The cause was unobserved. | `t364-agent-consent-refused.SnSXZFFq` |
| 4 | `e9b3109a0` | After the owner replaced the package, enrollment was again the last review marker. The witness became invalid after 7.3 s. No grant or pointer motion. The reason was unobserved. | `t364-hardware-untimed.hluV2NKs` |

For the fourth start the trial allowed 90 seconds overall, retaining the
30-second review and two-second pending-input limits. It distinguished
interruption, lock and expiry after admission. Both guest suites passed
seven cases each on `5cf482a10`. Its workspace gate failed the broker wake
test (`t364-consent-untimed.820GBnFn`). With the broker test correction,
`e9b3109a0` passed both suites and the workspace gate
(`t364-consent-untimed2.jo6QZrZA`). The signed manifests for these two
runs and all four starts verified. Integration is `545f7ae3b`.

On 2026-12-24 the owner withdrew the stopped trial and subsequently
removed the service directory and both retired packages, including the
local state of the four spent starts. The service link, service directory,
active trial and both retired directories were absent on recheck. All
three signed bundles above still passed signature and checksum checks.
All four starts remain spent.
These observations establish neither local interruption nor lock cleanup
on hardware. They do not qualify two active outputs. No personal release
was promoted.

### Software exit and later diagnostics

The owner moved remaining hardware acceptance to t387 and real remote
verification to t381. The t364 software result uses the full qualification
at `dea4c444b` and the separate window trial at `e9b3109a0`, integrated
at `545f7ae3b`. The workspace check at `debc34180` also passed on Bean.
No later build inherits a hardware result from these checks.

A subsequent diagnostic change at `331225455` added a short-hold control
and fixed review reasons. Both eight-case guest suites passed. The
workspace gate failed because `admission.rs` grew to 1,004 lines.
The signed bundle `t364-review-reason.Mq4ApfCS` verified. That result
stays separate from the qualified trial and cannot explain a past start.

## Disposable window consent on crunch, 2026-12-24

**Blocked before enrollment.** Signed revision `8fc274907` adds an
independent one-use tty8 trial. The single diskless run reached the
first account prompt for `key-motion`. The manager exited before the
supervisor recorded `enroll`. The observer reported
`stopped-before-enroll` and exited 1. It cannot distinguish a failure
of PAM or guard startup from a handoff, Session, presentation or
supervisor failure. The host sent no F12 confirmation. No grant, interruption, lock, expiry or
recovery result follows from this run. There was no retry.

The next diagnostic needs fixed startup milestones from the manager,
supervisor and Session. Distinguish PAM completion, guard arming,
keyboard handoff and selection, witness presentation and review.
Keep all frame contents, input, credentials and free-form errors out
of evidence. Do not relax the scope or approve on behalf of the owner.

The first modeled test failed because a disposable seat could not
bind the keyboard. The new entry requires a root parent on a private
socket and a pinned keyboard directory. The unprivileged Session
checks the chosen device and requires a fresh local F12 hold and
release at enrollment and admission. A supervisor reply alone cannot
approve. The ordinary login still refuses window input. The two
focused tests passed. The projection check refuses zero or two heads,
including duplicate projections. A second committed window or an
unretired frame also fails the exclusive target check. Keep multiple
outputs and mirrors outside the admitted scope.

The [package builder](../../../tools/remote_login/seat-kit.sh) produced
ten files. All ten hashes matched the guest overlay. The package has
no state, credentials, account, keyboard selection or service. It is
held outside the repository under the build path in the evidence.
No installation or rollback was performed. Discarding the inert build
requires no host change. Any later installation needs its own review
of the tty8 launch and return to the existing greeter. Leave tty7,
the ordinary login, prior one-use entries and remote policy unchanged.

The workspace suite included passing checks for notice coverage on
every retired mirror, loss on change, window substitution, withdrawal,
retirement and refusal to revive a grant on reopen. Those tests do
not demonstrate a replacement Session on this entry or any operation
on release hardware. The earlier software qualification remains tied
to `dea4c444b`.

`cargo xtask check` exited 0. The sandbox exposed no render device.
Buffer-age pixel equivalence, GLX/EGL first-frame pixels and pixmap
export remain unproved. The signed evidence is in
`~/.local/state/t331/t364-consent.MnSQXjiw`, manifest SHA-256
`21e2c1f35e389cb8acc5d9e31c80a92d5abee0cf1e90977d132fe45ad5d771b3`.

## Hardware preflight on crunch, 2026-12-24

**Stopped before a visit.** Session 68 on tty7 was still the ordinary
`5ad5884a3` login. DP-2 and HDMI-A-2 were connected and enabled.
Read-only 9P discovery matched the installed Session and input guard.
The catalog offered 188 policy actions and three Session actions
(`logout`, `reload-profile`, `restart-wm`). No action was invoked.

The disposable launcher passed its hash checks. Its command and
inspection grant returned one command, one output and two surfaces.
The desktop stopped. My observer then tried to put structured surface
IDs in a set. The comparison failed before reaching the candidate.
An equality check passed three offline controls. No retry was made.

The [attended package](../../sophia-operator-security.md#attended-focus-check)
cannot hold a key or drag on a window. The [native seat check](../../validation.md#disposable-input-on-a-native-guest-seat)
requires a dedicated test boot and privileged supervisor. Its automatic
approval stays in the guest. No separate trial service was installed.
Before requesting another visit, prove a consented disposable seat
path with the same grant, interruption causes and release witness.
Keep the ordinary login, spent entries and all four observations intact.

The signed record is in
`~/.local/state/t331/t364-seat-preflight.N6i4btaE`, manifest SHA-256
prefix `59a87d521061`.

## Locked frame repaint on crunch, 2026-12-24

**Reproduction.** A controlled 9P publication during the last color
hold caused the C and Rust peers from `b0c3f4dd3` to report
`changed_image` even though the repaint was valid. The two earlier
activity failures remain unexplained. Neither log identifies the
peer's reason or proves the grant was live at the missing sample.

**Change.** Signed `dea4c444b` checks every pixel in the notice
area of the original pin. If the serial advances, the peer requires
the same topology, scene, output and dimensions. It repeats the color
and notice checks and requires a stable final header. Both peers
passed the repaint and quiet cases and rejected a notice, wrong
color, route change and withdrawal. The guest reports bounded failure
categories. A stream that remains open cannot establish grant liveness.
A bad sample still fails immediately without acknowledgement. Eleven
observer tests passed. Session's production path did not change.

**Virtual seats.** Four remote boots completed 16 logouts and 12
terminal prompts. The host confirmed activity before each of the five
loss and revocation cases. On the native guest seat, local motion and
host-requested lock each interrupted a held key and a drag. Expiry
failed the interruption check as required. A managed VT switch released
the held key while away and returned locked. The forced case confirmed
73 active samples over 800 ms before switching. It released the key
while away and interrupted the login. Recovery of the same login
after forced removal and visible wake on virtio-gpu remain unresolved.

**Qualification.** The first workspace run printed the success
report. Editing its active launcher to lift the resource limits lost
the exit code. Keep that run inconclusive. With the owner's approval,
one uncapped rerun on the same clean revision returned zero. The
original build and guest results were reused. The rerun reported
10,344 Rust passes including nested tests, no failures and 284 ignored.
The 59 installed-kit regressions, protected relay, C and Rust contracts,
locked holders and XTEST selection controls passed.

The independent matrix passed all 116 cases in one run. The four
pinned admin cases passed separately. Disposable desktops and enrollment
commands ran in private network namespaces. Guests had no network
adapter. Outer matrix drivers had no enforced network isolation.
Enrollment uses local identities. No external accounts were changed.
The [earlier limits](#x11-retention-on-crunch-2026-12-23) on copied
streams, joint rollback and hardware authentication still apply.
Virtual input and guest approval do not demonstrate physical takeover
or human verification.

See `~/.local/state/t331/t364-repaint.Mv3eKeba/uncapped/checks.md`.
The parent manifest covers both workspace runs (SHA-256 prefix
`f503f007104f`). The independent matrix is in
`~/.local/state/t331/t364-R116b.J8V5WsCr` (`dae943dcef81`).

## X11 retention on crunch, 2026-12-23

**Controlled order.** On `d697ad771`, adding diagnostics and letting
500 ms pass between the verified timeout and the stop reproduced the
[earlier failure](#observed-loss-on-crunch-2026-12-23). The retained
owner was present. Its close counted one already answered delivery,
zero new answers and zero deferrals. That explains how the assertion
can fail. The original log did not record the counts.

**Two paths.** When no client worker is active, live reclamation can
close a departed connection and consume an already answered delivery.
The later charged output visit preserves an incomplete frame when no
close has been established. The [M3 test](../milestones/nywg1vat-m3-integrated-acceptance-checkpoint-and-remaining-c-controls.md)
needs to reach that visit with the second frame still in hand.
Keeping another private connection open until stop prevents the idle
reclaim. Both clients must finish. The same delayed case passed.
The committed test has no added delay and leaves both production paths
unchanged. It checks the committed first frame, the untouched second
frame, a single timeout answer and no resend across the visit. It does
not require live reclamation to preserve an already answered frame.

**Build.** All 1,401 X11 library tests passed without the diagnostic
delay. Signed `b0c3f4dd3` passed the ten standalone observer controls.
A missing empty artifacts directory prevented the sandbox from
starting the build. After creating it, the 20-file kit matched
`507efc14502c` and both pinned peers built.

**Qualification.** The full `cargo xtask check` passed including
`c_indeterminate_send`. Four remote guest boots completed 16 logouts
and 12 prompts. All five loss and revocation cases observed activity
before removal. The native seat passed four interruptions and its
expiry control. The managed switch released the key while away and
returned locked, with 55 black samples before return and 40 after.

**Forced case failed.** After the last color marker the host saw 35
good samples. At 392 ms in that stage the 1280×720 display was entirely
black. No application pixels were visible in that sample. The host
had yet to read the held marker or acknowledge the hold, so the guest
could not have requested the forced switch. A planned switch overtaking
the observer cannot explain this failure.

The C peer pauses 300 ms after that marker, checks the remote image
for the local notice and reads its header again before reporting the
hold. A new frame serial alone can cause the peer to exit with
`changed_image`. The witness clears the window before drawing stripes
below the rows the color check reads. Separate publications of those
two steps could change the serial. The log does not show whether that
happened. The host filters out the peer's failure reason and checks
the display before reading the next marker.

Keep the failure open. Before another authorized run, report only
known peer failure categories, device and grant state and pending
stage markers. Distinguish a peer exit from an early loss of authority
or a missing indicator during live access. Keep the image and activity
checks intact. Never record raw peer output, frames or input.

**Scope.** The guest has no network adapter. The kit uses
`bwrap --unshare-all` for the disposable desktop and enrollment verbs.
The outer matrix drivers do not enforce that boundary. Local enrollment
takes no external account identity. No external account switch was
exercised. The prompt tests cover a missing request and short or zero bindings.
Those controls cannot establish a hardware authenticator's behavior.
The [acceptance checks](../../sophia-operator-security.md#acceptance-checks)
retain two limits. A copied live stream does not identify its holder.
Rolling back both policy and receipt together can evade detection.

**Stopped.** The separate installed regressions, relay, contracts and
independent matrix did not run. Keep the earlier results tied to their
revisions. See `~/.local/state/t331/t364-retention.KXTw4Ie0/checks.md` and its
signed manifest (SHA-256 prefix `016e51d04748`).

## Observed loss on crunch, 2026-12-23

**Guest ordering.** On signed `3c6fb213f` the guest waited for the host
to see the held key or watching agent and confirm active scanout over
the serial console. Only then did the guest check its witness and peers
again and trigger the requested loss. For human device loss the host
recorded 58 active samples over 601 ms before removal. All five loss
and revocation cases followed this order. The [earlier failure](#seat-and-terminal-checks-on-crunch-2026-12-23)
remains unexplained. The acknowledgement prevents a planned removal
from overtaking the observer. Samples cannot rule out a flicker between them.

Ten standalone controls passed. They cover the wait, stale or missing
confirmation, wrong answers, bad samples, premature loss, short writes
and marker order. During development a stale line leaked into the next
check on a shared test terminal. Each control now uses a fresh terminal.

**Virtual devices.** The [remote guest](../../validation.md#private-remote-login-in-qemu)
completed four boots, 16 logouts and 12 prompt checks. The native
seat completed four interrupted holds and an expiry control. Managed
VT return stayed locked. The forced switch followed 78 samples over
805 ms and ended with release on tty9 and an unfinished login.
Forced return in place and visible recovery after virtio-gpu suspend
remain unresolved.

**Workspace failure.** The device-hidden `cargo xtask check` stopped
at `sophia-x-authority --lib` with 1400 passes and one failure.
The labelled interruption in `c_indeterminate_send` was deliberate.
In `focus-notification-left-unread` the test verified the delivery's
`TimedOut` receipt and the answer in its completion cell. After stop
and close, `held_capsule` returned `None` at
`m3_acceptance_c_handover.rs:1048`, before the charged output visit.
An empty home and a serving owner with no in-flight or unanswered
delivery produce the same result.

Live idle reclaim may have handled the already answered delivery
before the stop took effect. The log cannot confirm that order.
First distinguish the two missing states and record the close counts.
Then control the order of reclaim and stop in a separate test, keeping
the retained-frame and no-resend assertions. X11 code had not changed
since `29dd898c5`. Its earlier pass cannot qualify this build.

**Stopped after one attempt.** The fresh 20-file kit matched the
previous manifest (`507efc14502c`). The pinned peers built and their
hashes checked. The kit regressions, protected relay, contracts and
independent matrix including the separate pinned cases did not run.
Neither the installed desktop nor the shared development launcher changed.
See `~/.local/state/t331/t364-observer.DY6ALdNM/checks.md` and its signed manifest
(SHA-256 prefix `98b560ceb4d3`).

## Seat and terminal checks on crunch, 2026-12-23

**Candidate.** Signed `29dd898c5` passed the full device-hidden
`cargo xtask check`, the independent SDK contracts, 59 installed-kit
regressions and the protected relay checks. The kit manifest starts
with `507efc14502c`. It took an extra setup step to create the missing
empty output directory for the pinned build. The kit was rechecked
before building either peer. Neither the installed desktop nor the
shared development launcher changed.

**Diskless guests.** The [five seat logins](#native-held-input-on-crunch-2026-12-23)
passed with both interruptions, both lock cases and the expiry control.
The managed VT check returned to a locked screen. Forced removal to
tty9 released the held key and ended the login with the unfinished
marker. Use the managed switch for a return to the desktop.

**Remote check failed.** The [remote guest](../../validation.md#private-remote-login-in-qemu)
used the device account's dedicated terminal and `sophia-prompt`.
Seven logouts completed across the first two boots. During
`human-loss`, the observer received `color 3`, then failed with
`no activity line` before it observed `held`. The rest did not run.
The independent matrix was neither prepared nor started.

The assertion at `exercise.py:90` combines a missing 1280×720 sample
and an all-black top band. It checks the sample before reading the
next marker. In `guest.py` the supervisor reports the hold and waits
600 ms before ending the device, without waiting for the observer.
The log cannot establish which happened first. It does not establish
a privacy breach or a harmless timing race. Keep the failure and
the activity check. Before another authorized run, separate the two
failure messages and require observer confirmation of the active
hold before triggering device loss. Record only stage order and
bounded results. Do not store frames, credentials or typed input.

**Failures kept.** Three earlier full checks stopped at different tests.

- `59b33840b` lost the test stream before the owner finished pumping.
  Returning the wire through the thread join keeps the last turn live.
- `3003f2065` read the command list after the test dropped its peer.
  Retaining a duplicate reproduced this result. The cause of the
  original delay is uncertain. The test now requires a hangup within
  two seconds before the single operation that must fail. A retained
  duplicate still fails the test.
- `fbc9a388b` dropped the new `seat_check` source from reduced lock
  records. The reducer now admits that literal. All five lock
  diagnostics tests passed.

**Limits.** The checks supply no physical consent, lock shortcut or
continuous scanout evidence. Visible recovery after suspend remains
unresolved on virtio-gpu. The installed 6.18.68_1 and 6.18.70_1 modules
lack the optional virtio freeze and restore callbacks that are present
for virtio-input. That observation alone does not explain the failed
wake. Keep the earlier QXL result separate. No visit, installation
or remote entry was authorized by these results.

**Evidence.** Under `~/.local/state/t331/t364-native-seat.1iEf8VcL`,
see `seat-source/checks.md` and its signed manifest (SHA-256 prefix
`9cd771a5ac66`). The failed checks are in `release`, `final` and
`qualified` in that order. The corrected matrix runner stays on hold.

## Held input during interruption on crunch, 2026-12-23

The [window driver](../../../crates/sophia-session/tests/support/window_driver.rs)
gave each independent C and Rust client a 9P input grant for one
window. The [X11 client](../../../crates/sophia-session/tests/support/x_fixture.rs)
observed a held key with release pending or a held button with motion
pending. Each client was still running when Session received a supplied
local pointer motion or entered lock. Local motion remained available
for routing. The lock case simulated cover on both outputs and rejected
one unlock attempt.

In each case the target received exactly one cleanup release before
the original deadline. In the lock case the application observed it
while Session still held input. The journal recorded `GrantEnded` for
the pending action. The sibling received nothing. A successful unlock
and fresh approval did not replay input. The mailbox control delayed
its next commit until after unlock. The separate expiry case required
`Expired`.

Both clients passed the mailbox and socket tests. The stalled frame
reader test also passed. See `~/.local/state/t331/t364-lock-hold.JHlGhaGq`
on crunch (manifest prefix `f69956bf8844`). The `preemption` directory
identifies the four test files over `a1828acff` and the test executable
(`bd7fc9907903`). These checks supplied the input, presentation and
unlock verdicts. They exercised no physical device, login or personal
Assistant grant.

## Physical recovery on crunch, 2026-12-23

**One physical visit.** Session 65 used the revocation candidate's
personal package (`login.zip` SHA-256 prefix `12bb95afdc01`).
The one-use greeter replaced session 63 with 64. The owner signed
in on tty7. DP-2 and HDMI-A-2 were both enabled. Session recorded
two reviews and an indicator covering both heads, one grant and
one `CommandReceived` for the only permitted action,
`focus-column-prev`. The owner reported another pass.

**Interruption unconfirmed.** The observer saw `GrantEnded` about
ten seconds after `CommandReceived`, followed by `End`. There was
no `InputInterrupted` before grant end. The guide and the observer
returned 1. The record supplies order and the observer supplies poll
times. Neither identifies the cause of grant end or the exit chord.
The test spent its single command on focus. It had no window input
grant and could never observe the release of a held key or button.
Leave all three visits spent.

**Verified recovery.** The original greeter returned as session 67.
The startup file kept its inode and digest. The manager had started
and cleared its unfinished marker. No pending handoff or trial
process remained. The greeter had the same tty7 text mode, Unicode
keyboard mode, echo and canonical flags as before. These results
establish terminal recovery on this exit. They leave emergency
triggering and interrupted startup as separate observations.

**Ordinary login.** The installed release and rollback passed their
checks. Session 68 passed the live check at `5ad5884a3`. Both outputs
were mapped. The input guard reported 19 devices and armed. The
recovery log was empty. The release check identifies the supervisor
first. The separate 9P check matched the private host-admin listener
to the installed `session run` child. Read-only `msg api` and
`msg commands` returned 188 policy actions and three Session actions
(`logout`, `reload-profile` and `restart-wm`). None supported lock,
suspend or physical takeover. No action was invoked on this login.

The 35 files under `~/.local/state/t331/t364-physical.xWfofHER`
have a `SHA256SUMS` digest starting `437aba75bfa4`. Run
`python3 -ISB result.py` there to verify the saved observations and
five altered controls without opening a session.

## Revocation and release checks on crunch, 2026-12-23

**Builds.** The 20-file kit (manifest SHA-256 prefix `bbbc78788ea7`)
and full `cargo xtask check` used signed `fa5fd6ed5`. The check exited
zero with 10,342 reported passes, zero failures and 282 ignored across
890 summaries including child processes. It ran without GPU devices.
The remaining checks verified that the only change in `5579f013e`
was the t379 plan. The personal package, remote build and disposable
kit have different features. None replaced the ordinary installation
at `5ad5884a3` or the shared disposable launcher at `ede5d5085`.
Sessions 55 and 61 retain their original builds.

**Independent matrix.** The first run failed at enrollment setup.
The runner created the empty key directory with mode `0775` under
a private parent. The enrollment tool refused it before starting
a desktop. The other 83 cases passed. A second run exercised only
enrollment with that directory changed to `0700`. Both runs checked
48 inputs before and after. All 116 checks passed across the two runs.

| Check | Result |
| --- | --- |
| Separate rights, SDK restart and locked SSH | 25/25, 46/46 and 12/12 |
| Enrollment | 0 of 33 exercised initially, then 33/33 passed separately |
| Private admin programs linked to current SDKs | 4/4 command and observation cases in C and Rust |
| Held key, held drag and pending command | 12/12 across Pause, motion, revocation and lock entry |
| Disposable tools | 4 remote, 42 desktop and 13 X11 application checks passed |
| Admission and delivery | 69 admission, 19 window, 17 locked holder and 18 t320 checks passed, plus both driver contracts and three XTEST refusal controls |

The private client programs came from C `b225327` and Rust `2e5655c`.
The four extra cases rebuilt the admin programs against vendored
C `3ae556b2` and Rust `fb4b2375`. The public programs lack these
inherited stream modes. The window clients remain private. Hagia's
digest starts `f353547a`. The [earlier runs](#software-release-checks-on-crunch-2026-12-23)
remain 90/91 on `406b9d040` and 91/91 on `475ace968`. The cause of
the first expiry failure remains unknown.

**Disposable development.** Inspection, wait, renewal, read-only
refusal, typing, click, drag and separate clipboard directions passed.
Scroller and tile each delivered a capture and two frames with both
windows. The resize comparison matched seven repairs and one unchanged
control. It collapses adjacent equal window counts and keeps the size
history. This checks client readback and Expose events.

**Registered access.** The [revocation commands](../../sophia-operator-security.md#private-remote-login)
record the selected public key. A missing record directory refused
startup. Watching the directory stopped a running relay. A separate
test first showed that review could survive revocation before SSH
started. Checking the launcher's connection during review fixed that
case. A repeated revoke syncs the same record. Restoring policy,
resuming, starting enrollment again and changing roles could not
restore a retired key. The relay check passed 15 stages and seven
pair tests.

The [private login guests](../../validation.md#private-remote-login-in-qemu)
completed 16 logins and two more for managed VT return. They covered
human and dependent enrollment, cancellation, local takeover, loss
of either participant, lease timing and revocation during access.
A second virtual display ended access. Both heads were black in 20
samples each. Local motion interrupted a drag and released the button
at the last point. The held key was released before password entry
and stayed released after unlock. The expired credential stopped
entry before local PAM. This last check covers startup only.

For the Rust peer the streams closed within the six-second lease
test window. Only the separate holder test observes the deadline
reason. When the C device was killed, the witness release and the
withdrawn notice established the effect in Session. The device's
own socket closure could not show that. The managed VT switch
returned to a covered lock. Forced VT removal remains unresolved.

**Recovery.** Eight supervised scenarios and 27 login tool tests
passed. A client that exited before Pause failed the withdrawal
check as expected. The personal guest used a fresh package
(`login.zip` SHA-256 prefix `12bb95afdc01`) with guest accounts
and virtual devices. Motion, lock, emergency exit, interrupted
startup, mirroring and display removal passed. Emergency exit
restored tty7 and an interrupted startup blocked reuse.

On two QXL displays with software rendering, suspend ended the
grant. The desktop returned visibly, locked and unlocked. The next
login waited for a fresh request under standing consent. After
active withdrawal a third login expired without approval. All three
restored the terminal. The harness exited QEMU after the last check.
Guest poweroff and the earlier virtio-gpu wake failure remain
separate. These observations do not qualify physical suspend.

Each of the two isolated render nodes on crunch passed 15 checks,
including GLX and EGL first frames, pixmaps and a 40-frame buffer-age
run with 32 partial updates. The tests had no display or input devices.
Scanout samples in the guests cannot demonstrate continuous physical
privacy. Keep [seat acceptance](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#remaining-release-acceptance)
open and remote entry disabled.

**Local evidence.** Under `~/.local/state/t331/`, see
`t364-remaining.Z76mg4ZL/release/checks.md` for per-check counts
and log hashes. Its parent evidence directory has 321 files in
`SHA256SUMS` (digest prefix `5921cdefe033`). The 128-file matrix
in `t364-R116.Qg0MwHrc` (prefix `97121b202622`) retains both results.
Apply `release/matrix/prepare.patch` to a fresh copy of the runner
before the next run.

## Active withdrawal on crunch, 2026-12-23

**Physical seat.** Session 61 was one local post-PAM login on tty7
with both DP-2 and HDMI-A-2 enabled. The fresh one-use package
(`login.zip` SHA-256 prefix `1be00b9b98ff`) used signed `500409634`
and Hagia `f353547a`. Agent 1 could inspect and invoke only
`focus-column-prev` while unlocked. The
[takeover client](../../sophia-operator-security.md#attended-focus-check)
held its two 9P streams open after the single command. The lease
remained ten seconds.

The owner saw the Assistant indicator on both screens before focus
moved from the right pane to the left. The account-writable status file
recorded two reviews on two heads, enrollment, approval and then
`IndicatorPresented heads=2`, `Granted`, one `CommandReceived`,
`Withdrawn`, `GrantEnded` and `End`, in that order. This meets the
active Pause check. The observer first saw the command at 22:25:10 UTC,
withdrawal and grant end in one poll at 22:25:14 and logout at 22:25:22.
The record orders the stages. Polls cannot time a key press or a frame.
No typed content or screen image was collected.

The stock startup file returned with its original digest and inode.
Greeter 63 was back on tty7 at 22:25:24. The prior registration was
archived under root ownership. The new installation matched all eight
readable files. No trial process or pending switch remained.
The ordinary installation and rollback both passed verification again.
Use the normal login. Neither attended check needs repeating.

**Software checks on this revision.** The full repository check passed
with 10,344 Rust passes, zero failures and 282 ignored across 892
summaries including child processes. Three supervised client cases
and 27 Python tests passed. The short client failed the active test
because its grant ended before Pause. The evidence checker rejected
five altered status sequences including the idle order.

**Isolated guests.** Nine checks passed using the packaged Assistant
programs, a guest PAM adapter, synthetic input, CPU shell images and two
virtual heads. The test layout used two inert windows. Counts of test
colors checked the notice and the focused border. Only the guest used
these samples.

- Pause, motion, lock and a managed VT round trip ended the grant.
  Focus stayed left after control returned, including after local unlock.
  The mirrored pair showed the same focus and indicator on both heads.
  Removing one head ended the grant. The desktop returned on both
  without the indicator.
- The emergency chord ended the grant and exited cleanly. Reopening
  tty7 showed the initial video mode, keyboard mode and terminal settings.
  A second login after withdrawal required a fresh review and expired
  without a grant. A separate forced startup failure kept its unfinished
  marker and refused a second login after the missing launcher returned.

**Suspend remains open.** In separate deep sleep and suspend-to-idle
guests, Session reported `InputInterrupted` and `GrantEnded`. Local
logout restored tty7. The tests cannot distinguish the effect of sleep
from the wake input. Neither restored the desktop picture. Deep sleep
also exceeded the VM shutdown deadline. A Linux text console without
Sophia reproduced the same nearly black primary display after deep
sleep. Alternate display drivers could not supply an X11 render device
in the diagnostic sessions. These results leave the cause unresolved.
Require a visible return and fresh admission on release hardware.

Evidence on crunch is in `~/.local/state/t331/t364-active.iSOohGVl`.
See `README`, `checks.log`, `seat-acceptance.txt`, `seat/` and `guest/`
for the retained observations, controls and unsuccessful attempts.
The SHA-256 prefixes are `3a3ccfa366ff` for `SHA256SUMS`,
`d9bb003a2c25` for `seat/SHA256SUMS` and `c5166edd2dc0` for the
status record. Keep the
[remaining physical checks](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#remaining-release-acceptance)
separate from these guest results.

## Remote access and VT return, 2026-12-23

The [private entry](../../sophia-operator-security.md#private-remote-login)
requires an explicit administrator switch in a protected `remote.kdl`
since `6e2812350`. Missing or disabled policy must refuse before login or
spending creation. The old manager failed the missing-policy test.
The first guest check tried to read the echo flag after the manager
hung up its terminal. Since `858e15d7d` it checks that a refusal exits
with status 1 and leaves no pending login. Both guest profiles refused
before enrollment and again after disabling the entry. The protected
relay suite and both profiles passed. All eight enabled logins ended
cleanly. The same eight logins passed again with the VT test support
present and the default guest settings. No policy was installed on crunch.

The repository check at `50bb776f4` passed with 10,343 Rust passes and
280 ignored across 891 summaries, including child runs. The following
checks used the same product source with a diskless guest, virtual keys
and a single software display. The VM had no network or host seat.

**Managed switch.** The [VT check](../../validation.md#private-remote-login-in-qemu)
switched from tty8 to tty1 with the Session shortcut during a held key.
Both streams closed. With tty1 active the application had received its
release. A blank tty1 made stray pixels observable. All 55 samples before
the return signal and 40 after it were black. Local unlock worked with
the full password. The release state persisted across two samples and
logout succeeded. Offline controls rejected a skipped sampling interval,
a missing release, a wrong stage and visible pixels before, at or after
return.

Earlier guests without the authorization service stayed on tty8.
They withdrew access and allowed local unlock. The first packaged VT
fixture created the polkit account too late for D-Bus to recognize it.
Creating the account before starting the bus allowed the stock policy
to work. An unblanked console had left its own text visible at the
transition. Separate development runs with a blank console also passed
with a held drag and a faster return. Only the held key is in the
repeatable VT check. Samples cannot establish continuous privacy.

**Forced removal.** An external `chvt` away from the guest Session
bypassed the managed switch. The streams closed and the witness reported
release. Returning quickly did not recover the desktop. A diagnostic
build recorded forced detach followed by an invalid libseat transition.
In the runs with a plane submission failure, no release-pending event
was recorded first. Those runs cannot tell us whether delaying dispatch
during release would help. The logs did not preserve the kernel error
number. No workaround shipped. A separate forced removal without return
confirmed manager exit 1 with the unfinished marker. This verifies an
interrupted login only. Recovery with unresolved
[display ownership](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t100)
remains open. Keep the refusal to reuse that display without retirement.

Evidence on crunch is in `~/.local/state/t331/t364-complete.SCDKn2yZ`.
See `final-gate.log`, `kdl-relay.log`, `kdl-final-guest.log`,
`managed-vt.log`, `lateuser.log`, `managed-final.log`,
`managed-regression.log`, `vt-controls.log`,
`vt-black-drag.log`, `vt-rapid.log`, `vt-diag.log` and `forced-check.log`.
The diagnostic changes stayed outside the checkout. Rebuilt binaries
matched the unmodified guest hashes.

## Normal desktop candidate on crunch, 2026-12-23

The signed local integration pin `ed5a40aa0` selects `5ad5884a3` for
`niltempus-2262cad91e7bbfa6aaf1`. Only the Sophia lockfile entry changed.
The sole new executable is the profile-trained Session (`9924aff8c64b`).
Hagia, Lom, Narthex, Bemenu, Kleis and the two Factotum programs match
the installed release. Profile paths follow the new release ID. The
package excludes the private login, Assistant and operator trial.
Keep `niltempus-22323d2dc94f5acfaffd` for rollback. The disposable
launcher also uses its Hagia by absolute path.

Three training guests preceded the optimized build. The strict ordinary
check returned 1 on the first run because the first two submissions
each had two possible display timestamps. Full history matched all 2,120.
With a guest-only 300 ms startup delay the steady check recorded 2,120
completions, 2,119 releases and no missed slots over 2,000 intervals.
Packaged smoke recorded 879 consecutive panel frames. The packaged X11
check exercised a menu, submenu dismissal, dialog reuse and drag. The
control without XTEST admission refused input.

Eight two-output guests checked the eight executable digests, including
the installed Hagia `f353547a`. All passed on the first attempt. Both
bars and the launcher appeared. Six panel exits covered both process
and peer loss first. Replacement bars arrived on both outputs in
1,050–1,150 ms. Kleis drew on both outputs in software, rejected the
wrong password and unlocked with the correct one. The bars and
launcher worked again. The verifier rejected all 22 changed lock logs
and 10 changed exit logs. The [unlock supervisor warning](k4wq8tnz-a-normal-session-exit-logs-an-authenticator-failure.md)
came 50 ms after bounded completion. Cleanup and exit succeeded.

The signature, package, host libraries, launch arguments and activation
base passed the pre-install check. On crunch see
`~/.local/state/t331/normal-t364-Y6Gj66il/RESUME.md`, manifest
`27e881c0` and `trials/RESULTS.sha256` (`38495617`). These guests cannot
qualify the physical displays, direct GPU operation, power use or privacy.

### Ordinary login on crunch, 2026-12-23

After activation, `verify-installed` verified the current release
`niltempus-2262cad91e7bbfa6aaf1` and the previous release for rollback.
Two `verify-live` reads of the same login matched the expected Session
digest and running Sophia, Hagia, Lom and Bemenu executables. Startup
committed both outputs with zero adjustments. The native heads were
ready and independent. DP-2 and HDMI-A-2 were connected and enabled.
The shell mapped 2560×1440 and 1920×1080. The bar negotiated direct
GPU access. The bar and launcher each connected once. The unlock
authenticator reported ready.

Retired frames recorded after launcher startup increased from 348 to
2,251. The later health sample showed zero discards and storage errors.
The recorder suppressed 3,349 records under its per-event budget for
`sophia_x_present_delivery`. These counts do not measure refresh rate.

The pinned disposable agent separately returned a ready two-window
snapshot, listed the requested command and stopped. The checking shell
received neither live socket. The profile opts into host administration
and leaves WM inspection disabled. No live action, screenshot or input
was requested. This confirms ordinary startup only. Physical takeover,
visible coverage and lock recovery still need separate evidence.
See `~/.local/state/t331/t364-normal-live.fLJKY81g` on crunch
(`SHA256SUMS` digest `fef1f1b9`).

### Separate render node checks

At `5ad5884a3` the checks ran once per isolated GPU on crunch,
`03:00.0` and `16:00.0`. Each passed 15 checks covering buffer age,
GLX and EGL first frames, DRI3 layout, pixmaps, implicit synchronization
and the separately selected damage journal. Each journal run covered
40 frames including 32 partial updates. These used the render devices
without card or input devices. They did not exercise physical scanout
or the optimized package.

The first sandbox lacked the X11 socket directory and stopped after
buffer age. A command from the wrong directory stopped before testing.
The corrected sandbox created the private directory. See
`render-node-ready2.log` and `render-node-journal.log` in
`~/.local/state/t331/t364-complete.SCDKn2yZ`.

## Takeover and recovery on crunch, 2026-12-23

**Physical seat.** During the [one-use login](#attended-withdrawal-on-the-signed-candidate-2026-12-23)
on `b0e3b7078`, session 55 still reported `GrantEnded` at 19:57:55 UTC.
It reported `Withdrawn` at 19:57:58 and `End` at 19:58:02. The stock
greeter was back on tty7 at 19:58:05. These poll times establish the
recorded order. The owner confirmed the physical Pause press separately.
The polls cannot establish the guide's 16-second deadline.

The stock greeter, configuration and startup file still matched the
preflight hashes. The startup file and Assistant directories kept their
recorded identities. No swap was pending. The [ordinary login](#ordinary-login-on-crunch-2026-12-23)
in session 58 passed the installed release, rollback and live checks
again. The same four desktop processes were running. Both heads were
enabled. The guard reported 19 devices including 15 keyboards, armed
before graphics takeover and stayed running. The recovery log was
empty. The recorder reported 4,350 discards and zero storage errors.
Use direct checks for current state.

Only `seat0` was available. The checking shell had neither live 9P
socket. The disposable catalog listed `focus-column-prev` on a separate
desktop. It gave no control over the physical seat. Leave the one-use
entry spent.

**Isolated checks.** These used synthetic input or stand-ins.

- All 12 combinations of command, key and drag with Pause, motion,
  removal and lock entry passed on the signed `b0e3b7078` kit. Each
  held input got one release. No queued command ran after cancellation.
  The lock cases ended at lock entry, before cover or unlock.
- Seven private runit cases restored the original startup inode.
  All 25 manager, guide and retirement tests passed.
- Virtual KMS used the installed `5ad5884a3` Session and Factotum pair.
  The emergency guard triggered and cleanup left no pending input or
  actions. The lock rejected the first password, withdrew the test
  notice from both heads on local input and accepted the second
  password. The [supervisor warning](k4wq8tnz-a-normal-session-exit-logs-an-authenticator-failure.md)
  followed bounded completion. In separate boots we removed one display
  and then both. Each time the desktop returned to two settled outputs.
- The keyboard test first lacked its DRI3 client, then failed allocation
  on software graphics. With Virgl on the render node at `16:00.0`,
  guest device 256 was removed and input reached the client from
  replacement 262. These ordinary desktop guests had no operator grant.
- Three private remote guests at `3215e640b` used local Pause during a
  held key, pointer motion during a drag and attachment of a second
  head during a held key. In each case both streams closed within one
  second. The application received its release before local unlock.
  After attachment the guest confirmed two enabled heads. All 20
  samples per head were black before unlock. Sampling began after the
  change and cannot rule out a flash during it. All three unlocked,
  showed the released state twice and logged out cleanly.

See `~/.local/state/t331/t364-seat-accept.W3kcTmXi` on crunch
(`SHA256SUMS` digest `f0af976a`). The [remaining seat checks](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#remaining-release-acceptance)
need a disposable physical login and independent recovery.

## Attended withdrawal on the signed candidate, 2026-12-23

One physical login on crunch used signed `b0e3b7078`, package
`1e592dd3` and Hagia `f353547a`. The one-use manager archived the
spent installation intact before creating a fresh registration.
Agent 1 could inspect and invoke only `focus-column-prev` while
unlocked. The two test windows started in adjacent columns. The
personal entry exposed no external control socket. The 9P checks
used a separate disposable desktop.

Seat session 55 recorded two reviews reporting two heads,
`Enrolled` after the first and `Approved` after the second. Session
reported `IndicatorPresented heads=2` before `Granted`, then one
`CommandReceived`, `GrantEnded`, `Withdrawn` and `End`, in that
order. The guide accepted the finished record. These stages are
written to a private, account-writable file. They carry neither a
physical key history nor the time at which pixels became visible.

The owner saw the window selection move and confirmed pressing Pause
after the move and before logout. This covers idle withdrawal. The
grant had already ended when Session recorded withdrawal. The order
of the indicator and move was unconfirmed for this login. The separate
[active check](#active-withdrawal-on-crunch-2026-12-23) established that
order in session 61.

After logout the original startup file matched both digest and inode.
The stock greeter was idle on tty7 in session 57. No trial process or
pending startup change remained. The archive was root-only, both
installation identities had changed and the eight readable files
matched the package. Leave the one-use entry spent. Evidence on crunch
is in `~/.local/state/t331/t364-complete.SCDKn2yZ/seat` (status digest
`49062745`, checksums `7af01299`). No screenshots or typed content
were collected.

## Signed candidate on crunch, 2026-12-23

The build and package checks pinned `b0e3b7078`. They ran offline.
Keep the ordinary desktop, the one-use personal login and the private
remote guest separate. The disposable launcher still points to
`ede5d5085`. None of these checks enables remote access on crunch.

| Check | Result | Limit |
| --- | --- | --- |
| Independent matrix | 25 rights cases, 46 SDK cases with restart, 12 locked cases and 33 enrollment assertions passed. The 83 desktop cases recorded 154 commits, 154 health and cleanup results and 155 stops. The two-agent case accounts for the extra stop. | One run each, no retries. Supplied input, simulated heads and lock, fixture PAM and public test keys. |
| Disposable work | Inspection, a focus action, waits, renewal, clipboard directions and their refusals passed. X11 and native clients each confirmed 15 transitions. Both window layouts delivered capture and frames. | The X11 resize check used client readback. It accepted consecutive samples with the same window count. Seven observations distinguished the repair and one was unchanged. |
| Interruption | All 12 combinations of held key, held drag or queued command with Pause, motion, removal or lock passed. Seven supervised cases included withdrawal and a restart requiring new approval. | The disposable lock cases stop at entry. |
| Private login | The human guest enrolled, cancelled a prompt and took over during a held key. The paired guest enrolled both parties and ended the reader on takeover, human disconnect, agent exit and expiry. All eight logins ended cleanly. Local authentication still worked. | One virtual output, known window and disposable guest account. Sampling cannot prove continuous physical privacy. |
| Recovery | A separate guest run used a drag witness. The application saw release at the last motion before local unlock completed. The two-output lock notice and emergency recovery guests also passed. | The drag fixture was a local variation on the human guest. The keys, screens and display controller were virtual. |

The private SDK peers came from C `b225327` and Rust `2e5655c`.
They predate the vendored WM status pins. The matrix used Hagia
`f353547a`. Both copies of the 20-file kit matched manifest
`7ca4fe10` before and after. On crunch see
`~/.local/state/t331/t364-release116-nPo2RS` (checksums `3eb9df95`)
and `~/.local/state/t331/t364-complete.SCDKn2yZ` for the build and
companion checks. The [earlier matrix](#software-release-checks-on-crunch-2026-12-23)
retains the 90/91 run at `406b9d040` and 91/91 at `475ace968`.
Neither later run identifies the cause of the first expiry failure.

The first full check found that the Session sandbox inventory omitted
the new agent. The agent already received the configured Bubblewrap path.
Test commit `5ad5884a3` counts that path and also bounds the wait for
EOF on both revoked toggle streams. An unrelated child can briefly
retain the sockets between fork and exec. Revocation must still be
immediate and the first read must return no data. Both focused tests
passed. Rebuilding from this commit produced the same 20 files byte
for byte. The full `cargo xtask check` passed on `5ad5884a3`,
including both tests and all six retained scanout archives. Its Rust
summaries totalled 10,342 passes and 280 ignored, including nested
runs. The sandbox had no GPU devices. The
[separate render node checks](#separate-render-node-checks) covered
buffer-age equivalence and GLX/EGL pixels on both GPUs.

The XTEST checks initially could not write evidence on the read-only
checkout. Both passed with a private output directory, including the
negative controls. The first software focus rehearsal stopped before
invocation on a fixed position check. With the same two windows and
unchanged sizes, the next rehearsal observed focus change from right
to left in 9P inspection and in the composed borders before logout.

## Locked login on virtual KMS, 2026-12-23

The [private login check](../../validation.md#private-remote-login-in-qemu)
starts the tty manager, the installed Session and the protected relay
in a diskless guest. The local and remote PAM services check a guest
account. The device and the human prompt run on private connections.
Keep the [profile and custody rules](../../sophia-operator-security.md#private-remote-login)
separate from the personal Assistant and its enrollment.

Development records on crunch are under
`~/.local/state/t331/t364-complete.SCDKn2yZ`.

- `merged-holds.log` exercised a pending command, held key and drag
  against Pause, motion, removal and lock entry on `9ee4ddfba`.
  All 12 supplied-input cases passed. The lock cases stop at entry.
- `guest-join2.log` reached clean logout seven times over two boots.
  The human path covered enrollment, interruption at the verifier and
  takeover during a held key. The witness confirmed release before the
  rest of the local password. The paired path required both enrollment
  reviews, then observed fresh 9P frames and loss on local input, human
  disconnect and agent exit. The confined reader got no input stream.
- `qp07.log` covered five paired logins including the added
  expiry case. Closure occurred in the expected six-second lease
  window. This times the observation. The holder tests distinguish
  expiry from a refusal for another reason.
- `relay-review.log` covers the protected relay and seven paired tests,
  including the independent signer, the stream handoff, review deadlines,
  the device receipt and refusal of a mismatched registration.

The first agent exited before Session could hand it a descriptor.
Waiting for readability before the nonblocking receive fixed that
failure. The guest also had to wait for launch before identifying the
reader. During enrollment the human transport must survive both reviews
and the final echo. Abandoning the exchange discards the provisional
records. On a later login the human and agent proofs share the original
lease, even when verification takes time.

The guest uses virtual keys, one output, a known X11 application and
throwaway credentials. Screen samples can miss a transient disclosure.
They cannot establish physical privacy, hardware takeover or suitability
of the PAM policy for a real account.

## Disposable development update on crunch, 2026-12-23

The shared command uses `~/.local/share/sophia-release.9uzZ8jXd`
from signed revision `ede5d5085`. Hagia (`f353547a`) and the default
`scroller` layout are unchanged. This 13-file development kit omits
the extra SDK peers and SSH fixtures from the earlier 19-file matrix.
It changes no live login, permissions or protocol.

**Verify the baseline** before [starting an experiment](../../agent-context.md#disposable-development).

```sh
pins="$HOME/.local/state/t331/t370-forward.iLIcQMpu"
sha256sum --quiet -c "$pins/launcher.sha256" &&
  (cd "$HOME/.local/share/sophia-release.9uzZ8jXd" &&
   sha256sum --quiet -c "$pins/installed.sha256")
```

**Two quiet windows.** One diagnostic on `875a6a7bb` reached an active
grant and published a frame before the grant ended. A 1280 by 720
image needs 900 reads. At four reads per owner turn, an idle 25 ms
wait between turns can exceed the reader's four-second deadline.
The [reader](../../../crates/sophia-session/tests/support/operator_desktop_frame.rs)
now wakes the owner between chunks for picture-only grants with two
windows. The approval, coverage and time limits are unchanged. The
[quiet-window test](../../../crates/sophia-session/tests/support/desktop_control.rs)
failed before `bfa45e36e` and passed 20 repeats afterwards. See
`~/.local/state/t331/t364-capture/diagnostic.json`. The earlier success
with `scroller` does not establish which other work kept the owner awake.

**Comparison.** The same `tile` probe got refusals for `capture` and
`frames` on `475ace968`. On `45cabd2bb` it got one complete capture
and two full frames with increasing serials. Each contained both
windows' colors. The same comparison checked
[early drawing at placement](id869143-x11-drawable-readback-and-an-operator-capture-path.md#t367).
See `merged-compare.log` under `$pins`.

**Candidate acceptance.** In the single candidate pass, inspection found
two windows. One approved `focus-column-prev` produced focus history
A, B, A. Inspection moved from sequence 10 to 11. Both idle waits
timed out as expected, one after renewal and a fresh inspection.
The X11 application's release mark appeared alongside its initial
mark, with 2,400 ink pixels and 455,684 background pixels. Each of
`scroller` and `tile` returned a capture and two successive frames with
both windows visible. A capture request with only inspection permission
was refused.

The last tool, the [resize comparison](id869143-x11-drawable-readback-and-an-operator-capture-path.md#t369),
exited 2 after seeing an intermediate size. We accepted the recorded
WM and client observations after independent review and a stricter
offline pixel check. The original result remains undecided. See
`candidate-acceptance.log`, `acceptance-original.sha256` and
`acceptance-review.log`. There was no desktop retry.

**Integration.** The first workspace run exposed the [private input
regression](id869143-x11-drawable-readback-and-an-operator-capture-path.md#t367).
The next uncovered a collision between the comparison shell and two
tests that account for all child processes. The three tests passed
20 times with the shared lock. The layout check required moving the
lock back to test support. See `full-check.log`, `workspace-gate.log`,
`workspace-final.log` and `xt-pair-layout.log`. The full
`cargo xtask check` passed on the signed kit revision `ede5d5085`.
It verified six direct scanout archives. Ignored tests and skipped
fixtures remain outside this result. Devices were hidden, so the
buffer-age and GLX/EGL pixel checks remain unproved. See `full-pass.log`.

The log includes a child panic on `ConnectionReset`. Running the
[WM replacement test](../../../crates/sophia-session/tests/support/policy_transport_selection.rs)
alone reproduced it at the sixth launch, when the parent deliberately
withdraws the service. The parent verified refusal and reaping.
See `replacement-check.log`.

**Promotion.** The resize tool stopped the acceptance script before
its final hash check. The full check and an independent review verified
all 13 files against the build manifest. We replaced the launcher
atomically. The installed command advertised `wait`. Inspection found
two windows with one focused, and the desktop stopped cleanly.
Both kits still matched their manifests. See `candidate-build.log`,
`installed.sha256`, `launcher.sha256`, `rollback-control.log` and
`promote.log`.

This is evidence for private software desktops
with synthetic input. The previous [release matrix](#software-release-checks-on-crunch-2026-12-23)
remains tied to `475ace968`.

**Rollback.** Keep the previous kit and its launcher. To return to
`475ace968`, verify both sets of pins and replace the wrapper atomically.

```bash
(
  set -eu
  state="$HOME/.local/state/t331"
  sha256sum --quiet -c "$state/t370-forward.iLIcQMpu/launcher.sha256"
  (cd "$HOME/.local/share/sophia-release.E2LVHuji" &&
    sha256sum --quiet -c "$state/t364-promote.9ABDWvRX/installed.sha256")
  agent="$HOME/.local/bin/sophia-agent"
  tmp=$(mktemp "$agent.XXXXXXXX")
  trap 'rm -f -- "$tmp"' EXIT
  install -m700 "$HOME/.local/share/sophia-agent-rollback.475ace968" "$tmp"
  mv -T -- "$tmp" "$agent"
  sha256sum --quiet -c "$state/t364-promote.9ABDWvRX/launcher.sha256"
)
```

The previous kit requires another `inspect` in place of `wait`. Its
two-window picture reads can still time out.

## Comparing disposable builds on crunch, 2026-12-23

The installed `475ace968` kit and a checkout build at `6ea0f5088`
with the kit changes each ran the same probe. The WM hash began
`f353547a` and the layout was `scroller`. Each run listed one allowed
command, inspected, moved focus once, inspected again and stopped.
Both recorded sequence 10 then 11 and X11 focus A, B, A. The checkout
also passed the wait and renewal check below. The ordinary desktop
checker built a private kit and verified focus A, B, A, B. Neither run
touched a personal session.

Under `~/.local/state/t331/t370-forward.iLIcQMpu`, see `pair.py` and
`agent-kit1.log` for the probes and build hashes. The documented
read-only comparison found two ready scenes. An existing directory
survived a refused build and the temporary kit was removed after a
failed probe. The first layout check flagged printing and test placement
in xtask. After moving the output to the CLI and the test attribute
to the test file, layout, Clippy and formatting passed. See
`agent-doc-test.log` and `agent-doc-recheck.log`.

## Waiting for a WM change on crunch, 2026-12-23

A private build from `5afbe3716` with the wait changes used the ordinary
disposable WM grant. The agent listed one allowed command, inspected at
sequence 10, invoked once and received `changed` at sequence 11. The
separate focus check also succeeded. The X11 witness recorded A, B, A.
An idle wait timed out, renewal retired both streams, another inspection
returned sequence 11 and a final idle wait timed out. Stop confirmed
seven requests and the launcher exited zero.

The 9P service test covered independent cursors, a flushed read,
evicted history, loss before a replacement snapshot and WM replacement.
A 180 ms delay exposed a failure to reopen the snapshot after loss.
The reader now retries only the snapshot within the same deadline.
No action is repeated. The test and 42 Python launcher checks passed.
See `~/.local/state/t331/t370-forward.iLIcQMpu` for `watch.py`,
`watch-integration.log`, `watch-installed.sha256`, `loss-slow-before.log`,
`watch-check.log` and `py-wait.log`. All observations were headless.

## Earlier trials by component

The [t364](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364)
private Linux trial now authenticates locally enrolled human devices and
confined agents through Factotum. The
[identity decision](../decisions/ko9z3np7-enroll-operator-and-agent-principals-under-local-control.md)
excludes vendor identities. The [security protocol](../../sophia-operator-security.md)
defines the signed statement, channel checks and private control records.
The [installed trial](#installed-trial-on-crunch-2026-12-20) and the
[registered Assistant check](#registered-assistant-startup-on-crunch-2026-12-21)
use disposable sessions. Ordinary login issues no grants. Keep the task open.

The [installed bridge](#renewable-control-on-crunch-2026-12-21)
now supports up to five explicitly requested grants on one disposable
desktop, each with up to eight discovery, inspection and approved
command requests. Codex and Claude each exercised a
separately authenticated launch. Input works with either editor or a
compatible host-selected application. Capture and each clipboard
direction still require separate grants. The
[X11 development checks](#x11-development-on-crunch-2026-12-21)
cover pointer delivery to child windows and one screenshot of a
host-selected application on a fresh desktop. The
[same-window check](#checking-an-input-effect-on-crunch-2026-12-22)
now captures the result of a preselected gesture under a second
approval without restarting the application. A
[separate inspection grant](#choosing-an-action-on-crunch-2026-12-22)
now lets the caller choose the gesture after seeing the running
window's geometry. The [first-frame fix](#initial-x11-backgrounds-on-crunch-2026-12-22)
also includes the mapped background in the first software frame.
[Repeated operation and independent enrollment](#repeated-operation-and-enrollment-on-crunch-2026-12-22)
keep one running application for up to five cycles. Each disposable
client can retain approved identities across launches. Both clients
[used those identities for development](#enrolled-development-on-crunch-2026-12-22).

The [two-agent restart](#two-agent-restart-on-crunch-2026-12-21)
now removes Writer with a command pending. Both streams closed and
the X11 application saw no late action. The installed checks include
both SDKs and simulated loss of the indicator. Keep physical acceptance
separate.

The [existing desktop entry](#desktop-entry-on-crunch-2026-12-21)
has a separate opt-in build. The [confined focus client](#registered-focus-client-on-crunch-2026-12-21)
now uses two independently scoped 9P streams in a disposable Session.
The host trial registered only this focus client. The owner still
controls enrollment. No general agent client has been registered.

**Release gate on crunch, 2026-12-21.** Seat 0 was at the `_greeter`
login on tty7. The installed `niltempus-22323d2dc94f5acfaffd` entry
runs the ordinary desktop script after the account switch. Neither
a shell nor a 9P client can provide the [post-PAM handoff](../../sophia-operator-security.md#executing-the-supervisor-after-pam).
The [managed route](#managed-seat-on-crunch-2026-12-21) now supports
the owner's eligible keyboards on the authenticated seat. It needs
a protected caller with a trusted source of requests. The
[optional greetd build](#greetd-handoff-on-crunch-2026-12-21) now
reaches the supervisor before the account switch using local review.
That separate kit is staged in `/opt/sophia-assistant-login`. Stock
greetd still owned tty7 at that check. No keyboard selection or
separate VT is part of this route. Leave the
[old attended kit](#attended-login-kit-on-crunch-2026-12-21) inactive.
The Assistant route permits reviewed commands and inspection only.
The test relay and test PAM configuration cannot be installed as
remote access. Qualify the actual locked display, local stop and
recovery across output changes on a physical seat before enabling
interactive control. No amount of headless replay establishes those
[release observations](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364).

The [private login launcher](#private-login-launcher-on-crunch-2026-12-21)
accepts a manager handoff after PAM. The disposable manager used the
launcher with a supplied seat and revoked a pending command by disconnecting.
The [Assistant key](#local-assistant-invocation-on-crunch-2026-12-21)
now lets the owner initiate review or invoke one registered Assistant
without per-request manager instructions. The [supervisor](#assistant-supervisor-on-crunch-2026-12-21)
starts the isolated signer and sends the handoff. Its
[private mounts](#launcher-mounts-on-crunch-2026-12-21) now hide the
three storage directories before the launcher starts. A manager
can now [execute both helpers](#standalone-manager-entry-on-crunch-2026-12-21)
without linking Session. A [single-action requester](#one-action-per-invocation-on-crunch-2026-12-21)
can run one selected WM command per invocation. The installed greeter
has no such integration.

The [approval checks](#approval-continuity-on-crunch-2026-12-20)
now bind one presentation and pin the approved enrollment source.
The [window driver](#private-window-driver-on-crunch-2026-12-20) has a
separate private file service and both SDK clients. The
[signed grant](#single-window-approval-on-crunch-2026-12-20) limits
discovery and delivery to one named window. Read its limits
before treating a mailbox delivery as evidence about a desktop.
Both SDKs now reach a [two-window X11 client](#driver-to-x11-on-crunch-2026-12-20)
through the signed trial. The [installed X11 check](#installed-window-input-on-crunch-2026-12-20)
uses the WM's focus and a real headless CPU composition. The
[installed native check](#installed-native-input-on-crunch-2026-12-21)
now exercises the same grant with an independent native 9P witness.
The [native delivery check](#native-delivery-at-commit-on-crunch-2026-12-21)
binds the application's event queue to the grant at commit. The
[native frontend](#native-window-binding-on-crunch-2026-12-21) now owns
the surface mapping, control acknowledgements and delivery decision.
Both kinds of application now [verify edits and interruption](#application-editing-and-local-preemption-on-crunch-2026-12-21).
The X11 application also checks [XTEST discovery](#xtest-discovery-on-crunch-2026-12-21)
on its own connection after the first delivered key press.
The [expiry check](#request-expiry-and-log-review-on-crunch-2026-12-21)
withholds commit from a release while the grant remains active.
Separate [lock checks](#held-input-across-unlock-on-crunch-2026-12-21)
exercise delayed delivery and fresh approval.
The [indicator display checks](#indicator-display-changes-on-crunch-2026-12-21)
now run through output replacement and suspend with simulated device facts.
The general application frontend and physical acceptance remain open.

The [clipboard check](#one-clipboard-transfer-on-crunch-2026-12-21)
uses a separate signed window grant for each direction and the common
portal owner. The [installed native application](#installed-clipboard-on-crunch-2026-12-21)
can now send or receive one text value on its own supervised stream. The [semantic check](#one-accessible-toggle-on-crunch-2026-12-21)
uses separate signed read or activation approval for one opt-in toggle.
The [installed native witness](#installed-native-toggle-on-crunch-2026-12-21)
now supplies the toggle in the same process that owns the focused window. The
[desktop stream check](#desktop-streams-on-crunch-2026-12-21) now covers
separate rights, two output projections, a stalled reader and stop
during a drag. The [installed reader](#installed-frame-reads-on-crunch-2026-12-21)
can verify a real X11 paint on one headless CPU output. A
[single screenshot](#one-screenshot-on-crunch-2026-12-21) now has a
separate grant from streaming. The
[input-only check](#desktop-input-without-frames-on-crunch-2026-12-21)
discovers the completed scene over 9P without a frame grant. The
[combined check](#desktop-input-and-visual-feedback-on-crunch-2026-12-21)
also drives that application and verifies its repaint at the requested
pixels. A [mid-drag interruption](#interrupting-a-desktop-drag-on-crunch-2026-12-21)
drops a submitted motion and releases the held button at its press point.
A [separate launch approval](#confined-application-launch-on-crunch-2026-12-21)
can start one fixed registration without input or frames.
The [remote verification check](#remote-verification-on-crunch-2026-12-21)
authenticates one preapproved human device. The [locked activity check](#locked-activity-on-crunch-2026-12-21)
now requires the retired indicator on every simulated mirror before
issuing input and frame streams to the test peers.
The [dependent agent check](#dependent-agent-on-crunch-2026-12-21)
binds a narrower grant to both a remote human and a protected launch.
The [direct handoff](#direct-agent-handoff-on-crunch-2026-12-21)
now reaches both SDK readers inside that launch.
The [installed remote check](#installed-remote-application-on-crunch-2026-12-21)
also drives a real X11 application over two 9P channels on one SSH
transport while the simulated console stays locked. A
[local interruption](#locked-takeover-on-crunch-2026-12-21) now
ends a remote drag before the submitted motion can commit.
[Replacing the locked display](#locked-display-replacement-on-crunch-2026-12-21)
now ends the same drag even if all simulated heads recover.
Keep personal desktop and remote-only access disabled.

The [disposable desktop check](../../sophia-operator-security.md#disposable-desktop-check)
drives a real external WM and observes focus in X11. Both
[SDK peers](#sdk-snapshot-pairs-on-crunch-2026-12-20) can now run a
single advertised focus action and read both inspection snapshots
there. A [supervised agent](#supervised-desktop-agent-on-crunch-2026-12-20)
signs inside its own sandbox. The launcher checks the fixed test identity,
launch source and scope. Session accepts explicit decisions
on the [bound owner console](#owner-console-on-crunch-2026-12-20) and
checks the [presenter process](#presenter-lifetime-on-crunch-2026-12-20).
Use it for bounded navigation regressions. Keep the application witness separate from
the agent's 9P observations. The [owner checks](#owner-display-and-stop-on-crunch-2026-12-20)
exercise display loss and stop. Personal console approvals also require a
[local gesture](#local-review-on-crunch-2026-12-20). The launcher must
still establish keyboard custody and qualify human input and visibility.
The [personal presenter](#personal-presenter-on-crunch-2026-12-21)
now verifies the exact signed attempt in a separate disposable process.
For [local enrollment](#protected-assistant-selection-on-crunch-2026-12-21)
the launcher now reads a separate protected selection. After restart
the presenter can read the committed scope and consent before handing
off to Session. An [isolated signer](#isolated-assistant-signer-on-crunch-2026-12-21)
holds the key across Session replacements. The
[personal proof exchange](#personal-proof-exchange-on-crunch-2026-12-21)
now runs on the Session admission loop. It required fresh proof after
unlock and fresh review after a catalog change. A supplied Pause
withdrew standing consent across Session replacement.
The [standalone signer](#protected-signer-control-on-crunch-2026-12-21)
now receives one instruction at a time from the protected test launcher.
The launcher supplies intent and owns the temporary store. Session now
starts the registered requester and checks its identity. The signer
can follow a local withdrawal without waiting for the next login.

A trusted owner chooses a key and scope, then confirms enrollment only
after verifying possession. Each invocation requires a separate fresh
SSHSIG proof, including an Assistant with standing consent. The default
is to ask. Stop also withdraws standing consent while idle. Reapproving
scope or consent requires fresh proof and confirmation. It preserves
the original key expiry and advances the generation. Lock ends
access, and unlock cannot restore a grant. The seat refuses entry while
locked. A protected launch must still have its original registration,
Factotum connection and supervisor custody. The supervised WM trial
checks the grant at commit. Only projections that need no frontend
negotiation qualify.

The private launcher keeps a separate locked receipt across a
[desktop restart](#desktop-restart-on-crunch-2026-12-20).
[Checkpoint selection](#owner-startup-on-crunch-2026-12-21) now binds
that receipt to an owner, policy authority and desktop type. Interrupted
ownership disables restoration. A trusted personal launcher still needs
to assign those numbers, provide independent protected roots, choose
the owner's keyboard and integrate the private handoff.
The [owner loop](#owner-loop-presentation-on-crunch-2026-12-20)
now waits for the [compositor](#presentation-and-restart-on-crunch-2026-12-20)
on every output. Next, qualify protected presenter custody, human decisions
and takeover during output changes. The [signer restart check](#signer-and-driver-replacement-on-crunch-2026-12-20)
uses test keys in a private tmpfs. The
[SSH desktop trial](#ssh-desktop-on-crunch-2026-12-20) carries both
SDK streams over the admission transport. Its
[checked-in relay](#disposable-ssh-relay-on-crunch-2026-12-21) now
supports both the focus and locked desktop trials. The earlier
[SSH trial](#relay-lifetime-on-crunch-2026-12-20)
checks the end of the authenticated transport independently of process
exit. The [disconnect check](#retained-streams-on-crunch-2026-12-20)
holds copies of both Session streams across that loss.
A copied descriptor remains usable during its original grant.
The test cannot identify who holds a copy. Neither remote-only control
nor physical privacy follows from these results.

## Attended desktop login on crunch, 2026-12-22

The owner authorized one login using the existing desktop menu entry.
The [candidate](#release-candidate-on-crunch-2026-12-22) from
`5b8dbf2bc` ran through the protected post-PAM path on seat 0, tty7.
The owner confirmed reaching the desktop. The installed profile permits
the confined focus client to request inspection and
`focus-column-prev`. Enrollment and invocation require local input.
Startup alone establishes neither consent nor control.

The owner ran the one-use launcher over SSH and authenticated to sudo
at the terminal. The launcher checked that the stock greeter was idle
before staging and again before the switch. It installed the verified
archive under `/opt/sophia-assistant-desktop`. The existing runit service
started the trial once. Its temporary startup script restored the
original `run` file before executing the candidate. The greeter menu has
a 30-minute limit to start login. The desktop has no such limit.
After logout the trial menu refuses a second start so runit can restart
the stock greeter. This is separate from the interrupted-login marker
and from the 24-hour registration lifetime. The ordinary release, PAM
policy and the earlier `/opt/sophia-assistant-login` kit stayed in place.

Evidence is under `~/.local/state/t331/t364-switch.6W9KNHlx` on crunch.
The SHA-256 of `login.sha256` is
`a97de7cde52afeeb56127612a4922755180899e31bfe26e957bf257177154108`.

- `preflight.sha256`, `inert.log` and `bootstrap.log` identify the
  launcher, archive and stock files and record the isolated checks.
  Seven private runit tests with stand-in login processes covered
  logout, failure, interruption, stale or absent arming and a changed
  seat (`test.log`). Each restored the original startup file.
- `handoff.log` and `login.log` record the change from stock greeter 14
  to trial greeter 22 and local X11 user session 23 at 22:03 UTC.
  `live.log` identifies the manager, input guard, supervisor,
  `_assistant-session`, Factotum, WM, bar and confined focus client.
  Session requested native scanout and the 9P WM transport on `:77`.
  `after.log` compares seven readable payloads with the archive.
  Only metadata was independently visible for four root-only binaries.
- `connectors.log` records DP-2 and HDMI-A-2 connected and enabled.
  It cannot establish displayed pixels, indicator coverage or privacy.
  The administrative 9P catalog request returned `not-invoked` because
  the shell had no opted-in control socket (`catalog.log`). No public
  agent grant or remote control was enabled.

The startup observation leaves local approval, visible effects,
withdrawal, physical recovery and the return to the stock greeter to
be established separately.

### Scroll Lock recovery on crunch, 2026-12-22

The owner saw the review once and reported that further Scroll Lock
requests gave no visible response. The desktop stayed active.
At 22:11 UTC the protected supervisor had only the launcher as a
child. The signer and the two approval threads were gone. Session
and the confined focus client were still running. Process metadata
cannot tell which event ended the review. No keyboard events or
desktop contents were collected.

In an isolated copy of the login path the launcher started its
30-second clock before Session. An unanswered review could outlive
the launcher's wait for the result and end approval for the whole
login. Interrupting the review sooner could consume the selection
before the owner confirmed it. A new hold failed in both cases.
The tests used the real signer, launcher and confined focus program
with a supplied keyboard, display and WM catalog.

The [button path](../../sophia-operator-security.md#assistant-key)
now keeps time for the result and returns a pending selection only
after a definite decline. Each fresh hold starts another attempt.
The requester receives a complete challenge with its intent. A hold
after cancellation wakes the presenter even if the canceled attempt
never reached the display. A failed connection stays closed. When
Session detects a terminal failure it shows a three-second status
message. Pointer motion leaves it readable and still cancels access.

A separate kit was built from `63fdb43e4`.
Evidence on crunch is under `~/.local/state/t331/t364-scroll.REXAdX2s`.
The SHA-256 of `SHA256SUMS` is
`2db22431c93d09f46e07c228ca82750cbd0b04b6288461f27d0ae8a2c9dd89be`.

- `processes.log` and `seat-recheck.log` record the live failure.
  `before-timeout.log` and `before-interrupt.log` reproduce the failed
  retry. The initial 25-second test limit was shorter than the review.
  `before-harness-timeout.log` is excluded.
- `supervised.log` records 55 admission tests and six executable
  checks. The focus test interrupted ten attempts across enrollment,
  standing invocation and an invocation after Pause. It let two
  reviews expire in real time. Each miss spent one attempt, kept
  the previous credential state, and left no grant or command.
  Later holds succeeded, including after a clean restart.
- `source.sha256` identifies the tested changes. `final-quality.log`
  covers formatting, all-feature admission tests, Clippy and the
  Session documentation build. `pack.log` covers the inert installation.
  The WM, login entry, scope and desktop configuration are unchanged.
- `closing.log` records a passing `cargo xtask check` with a private
  runtime directory. The first sandbox omitted that directory and
  failed the lifecycle check. The final run verified six archived
  scanout cases. It skipped 13 Python cases and had no device for
  buffer-age or GLX/EGL pixel checks.
- `preflight.sha256` pins the new launcher and package in
  `~/.local/share/sophia-login-retry.04j2xB3W`. The launcher needs an
  idle stock greeter and explicit administrator action. It archives
  the previous installation intact, including any unfinished marker,
  before provisioning a new registration. It never resumes a spent
  receipt. `paired.log` covers both packages in a private namespace
  with a fresh key, authority and empty store. `retire.log` covers
  ten preservation checks. `handoff.log` covers seven runit cases
  with stand-in login processes. The read-only seat check refused
  the active desktop (`seat-guard.log`). At 22:54 UTC session 23
  was still active with the original runit startup file in place.
  The return to the stock greeter remains unobserved.

### Replacement login on crunch, 2026-12-22

The owner activated the one-use kit from `63fdb43e4`. Greeter 26
started on tty7. The original runit startup file was back in place.
The owner reached desktop session 27 at 23:13 UTC and reported no
visible review after holding Scroll Lock. The signer, both approval
threads and the focus client remained alive. This differs from
session 23. The failed stage is unknown. No enrollment or focus
change was established.

Evidence is under `~/.local/state/t331/t364-attended.8tZXxoHG`.
`handoff.log` and `approval.log` record process status. Seven readable
payloads matched the kit. Four root-only binaries were checked by
metadata alone. The shell had no 9P administration grant.

This left no way to distinguish a missing request from a display failure.

### Attended preflight on crunch, 2026-12-23

Revision `1020a35ca` adds [private stage reporting](../../sophia-operator-security.md#attended-focus-check)
for the [one-login check](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#one-attended-assistant-check).
The owner ran `~/.local/share/sophia-login-check.XOy7aXGt/start` from
an interactive SSH terminal. That launcher is spent. The kit limits
Session to five minutes and starts two colored columns with
focus-follows-mouse disabled. The observer
checks the order of requests, decisions, coverage of both heads, a single
grant, withdrawal and expiry. It never supplies input. Stop at the first
mismatch or a missing prompt after five seconds. Confirm the normal
greeter on exit. No repeat login.

Evidence is under `~/.local/state/t331/t364-preflight.TxJVtoZ8` on crunch.
`preflight.sha256` pins the launcher, archive (`ec18018c59aed4ff`) and
stock startup files. `source.sha256` identifies the implementation.

- `quality.log` records 57 admission tests and six explicitly selected
  supervised cases. A delayed mirror produced no coverage or grant.
  `cargo-slot sophia cargo xtask check` passed (`workspace.log`).
  It skipped the installed X11 suite and private bubblewrap case.
  Devices were hidden. All six existing scanout archives passed.
- The shell had no personal 9P grant. In an isolated software Session
  we enabled temporary administration and inspection, omitted the
  hardware output assignments and shell, and used the kit's Session,
  configured WM and startup applications. The first terminals exited early.
  With `xterm -hold`, inspection showed focus on the right, then on
  the left after one committed `focus-column-prev`. Session exited
  cleanly at the shortened runtime limit (`columns-final.log`).
- `install-final.log` and `paired-final.log` cover private installation
  and fresh provisioning. Ten preservation checks and seven runit
  handoffs passed with stand-ins (`retire-final.log`, `handoff-final.log`).
  The observer rejected traces with missing stages, a missing head
  or a grant after withdrawal (`guide-final.log`).

The stock greeter was idle on tty7 in session 29. Both heads were
connected. The Smurve80 advertised the three keys. These preflight
checks supplied no evidence of physical key delivery or approval.

### Attended result on crunch, 2026-12-23

**Stopped before the first review.** The owner completed one test login
with the [preflight kit](#attended-preflight-on-crunch-2026-12-23)
from `1020a35ca`. Session recorded exactly `Ready`, `RequestRejected`,
`End`. No enrollment, grant or Assistant focus action occurred.

In that build the owner could send an instruction only after
`Requested`. Its absence puts this rejection in
[`cancel_button`](../../../crates/sophia-session/src/operator/admission/owner/button.rs)
with a press accepted from a selected keyboard. The complete hold
never reached the owner. A rejected release, other input, an interrupted
seat or shutdown with an unfinished hold all fit the record. It cannot
distinguish them. We stopped after one login.

At 00:29 UTC the stock greeter returned on tty7 as session 33. The
startup file had its original inode and digest. No trial processes or
pending startup swap remained. Eight readable installation files
matched. Five root-only files were checked by metadata alone. The
previous registration archive was present and accessible only to root.
See `~/.local/state/t331/t364-attended-result.NbCSTkSO/check.log`
on crunch.

The [hold diagnostics](../../sophia-operator-security.md#attended-focus-check)
added after this login distinguish timing, interruption and service
loss. They preserve the original hold, freshness and cancellation rules.
In the same evidence directory, `admission.log` records 59 admission
tests and six supervised cases. The owner continued to service
the seat and agent during a two-second hold. Access stayed closed
before release. In a separate case one pointer motion cancelled
an otherwise valid hold.
This shows one possible explanation only. Two isolated owner tests
passed in `control.log`. These checks used no seat devices.

Keep the next physical observation with release acceptance. Use a
fresh kit. `observer.patch` updates the SSH guide's accepted labels.
`observer.log` shows that each stops the check and unknown text stays
private. Do not reuse the spent launcher or relax input cancellation
based on this trace.

### Attended F9 preflight on crunch, 2026-12-23

Revision `2c924ff93` reserves **plain F9** for the
[attended focus check](../../sophia-operator-security.md#attended-focus-check).
The owner used `~/.local/share/sophia-login-f9.m6Zofp1V/start` on crunch for
[one login at release acceptance](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#one-attended-assistant-check).
The launcher is spent.
The five-minute limit, two columns, approval scope, F12 confirmation
and Pause withdrawal are unchanged. The cause of the earlier rejection
remains unknown. Other input still cancels the hold.

Evidence is in `~/.local/state/t331/t364-f9.nIQ266uD`.
`preflight.sha256` pins the guide, launcher, archive (`491bfa2e99a8144c`)
and stock files. The launcher must still compare five root-only payloads
before it can replace the old registration.

- `quality.log` records 61 admission tests and six supervised checks.
  The supervised focus test used modeled F9 events. Ctrl+Alt+F9 reached the
  VT 9 handler in one batch and across batches. A modifier on another
  keyboard also left F9 available to the desktop. Seven routing tests
  and two isolated owner cases passed (`routing.log`, `control.log`).
  `cargo-slot sophia cargo xtask check` passed (`workspace.log`). It
  skipped the twelve installed X11 application checks and one private
  bubblewrap case. All six existing scanout archives verified.
  As in the previous run, a WM test child logged a connection reset.
  Its parent test passed.
- The installer selected F9 only for the attended kit. The ordinary
  Session ignored the private switches, and the protected entry refused
  startup without a handoff (`profile.log`, `ordinary.log`). Ordinary
  argument validation accepts unused flags, so we checked a running
  Session for the absence of the private status file. The first profile
  checks lacked the shell binaries or their configuration in the test
  namespace. The final check mounted both read-only.
- The shell had no personal grant. In the isolated software Session,
  9P inspection showed focus move right to left after one committed
  `focus-column-prev` (`columns.log`). The fresh registration preserved
  the previous one in a private namespace. All ten retirement cases
  and seven runit handoffs with stand-ins passed (`paired.log`,
  `retire.log`, `handoff.log`). The guide stopped on every rejection
  label, missing stage or missing head (`observer.log`, `guide.log`).

The stock greeter stayed idle on tty7 in session 33. Both displays
were connected. Two Smurve80 interfaces advertised F9, F12 and Pause.
No host activation, physical key delivery or review took place.

### Attended F9 result on crunch, 2026-12-23

The [F9 kit](#attended-f9-preflight-on-crunch-2026-12-23) reached
the enrollment review. Session recorded `Ready`, `Requested`,
`WaitingForOwner`, `ProofStarted`, `ReviewQueued`,
`ReviewPresented heads=2` and `Expired`. The owner confirmed seeing
the red review on both displays and let it expire.

The owner held F9 again and saw no response. Session recorded
`HoldTooLong` and `End`. It received the release but judged it past
the five-second limit. The record gives neither an exact duration nor
a cause. There was no second request, enrollment, grant or command.
The owner ended the check. F12 approval, the indicator, one focus
change and idle withdrawal remain open.

The stock greeter returned on tty7 as session 37 with the original
startup inode and digest. No trial process or pending swap remained.
The previous registration archive was root-only. Eight readable files
matched the kit and five allowed only metadata checks. Evidence on
crunch is in `~/.local/state/t331/t364-f9-seat.6p7EWJMV`
(`check.log`, `observation.txt` and `SHA256SUMS`).

### Release cue on crunch, 2026-12-23

After the [second hold](#attended-f9-result-on-crunch-2026-12-23),
the owner offered one more check. Revision `66c71ea13` adds
[release guidance](../../sophia-operator-security.md#attended-focus-check)
to that kit. It changes no hold limit, approval rule or recorded stage.
The cue asks for release after one second and disappears before the
five-second cutoff. It supplies no coverage for a review. The SSH
guide asks the owner to release after two seconds if no cue appears.
`start --help` and `start -h` exit before activation.

Evidence is under `~/.local/state/t331/t364-release-cue.a4nRpds2` on crunch.
The kit digest starts with `ae6280abbb29e344` (`preflight.sha256`).
Formatting, Session Clippy, 62 admission tests, seven routing cases
and two isolated owner tests passed. The first supervised check
expected two heads in a fixture with four including mirrors. Correcting
only the test expectation gave six passes (`cue-quality.log` and
`cue-final.log`). The physical guide still requires two heads.
The paired install, ten retirement cases, seven simulated handoffs
and the isolated 9P focus change passed (`paired.log`, `retire.log`,
`handoff.log` and `columns.log`). The workspace gate was last run
on the preceding F9 implementation.

### Attended focus result on crunch, 2026-12-23

The owner ran the [cue kit](#release-cue-on-crunch-2026-12-23)
once. Session recorded three requests. Each reached
`ReviewPresented heads=2`. The first expired without enrollment.
The second reached `Enrolled` without a grant. The third reached
`Approved`, `IndicatorQueued`, `IndicatorPresented heads=2`,
`Granted`, `CommandReceived` and `GrantEnded`. The owner confirmed
that focus moved from the right column to the left exactly once.

Session then recorded `Unavailable` and `End`. The check stopped.
The trace records no withdrawal and no further request. It cannot say
why the Assistant stopped, whether its own inspection confirmed the
change or whether a physical Pause reached Session. Keep idle withdrawal,
fresh approval after withdrawal and the remaining seat checks open.
The indicator evidence is Session's coverage report.

The original startup file and digest were restored. The idle stock
greeter returned on tty7 as session 41. No trial process or pending
swap remained. The previous registration archive was root-only.
Eight readable files matched the kit and five allowed only metadata
checks. Evidence on crunch is in
`~/.local/state/t331/t364-cue-seat.ekrebCO8` (`revision.txt`,
`scope.log`, `check.log`, `observation.txt`, `final.log` and `SHA256SUMS`).
The entry was single-use.

### Focus confirmation after the grant on crunch, 2026-12-23

The [physical result](#attended-focus-result-on-crunch-2026-12-23)
establishes one visible change. The old status file cannot explain
`Unavailable`. A successful client also closes both streams. Session
can record `GrantEnded` before it notices that a client has exited.

The [attended status file](../../sophia-operator-security.md#attended-focus-check)
now distinguishes an unconfirmed invocation, a failed inspection and
a client that saw a commit but could not confirm the change. Any other
supervised exit gives `ClientExited`. Session also reports input while
it still holds the grant. This establishes ordering only. No new label
allows a grant, retries a command or keeps a failed client running.

Offline evidence is in `~/.local/state/t331/t364-aftergrant.3TtAt9aj`
on crunch. The display, key gestures, catalog and publication were
supplied in the supervised checks. No live desktop was used.

- The previous kit's isolated software Session committed one 9P command
  and changed focus from right to left. Its inspection records met the
  client's continuity and focus checks (`columns.log`). This path used
  temporary host administration and one software output.
- A private command and inspection pair exercised the client's focus
  routine with the approved fields supplied by the fixture. The previous
  and updated routines both confirmed publication delays from zero to
  720 ms. A revoked stream and an unchanged view both failed
  (`delayed.log`, `results.log`). No case issued a second command.
- The unmodified supervised test suite passed all six cases, including
  the restart and withdrawal path. Session Clippy, formatting and 64
  admission tests passed (`grant-check.log`).
- A separate harness mounted two modified test fixtures inside the
  sandbox. With the real signer and supervised focus executable, it
  denied the command, interrupted a grant after commit or left focus
  unchanged after commit. Each case produced the expected client label,
  one command and one grant end (`supervised.sh`, `supervised.log`).
  The shortened fixture omitted
  the missed-review cases and emitted two unused-code warnings.
- The guide replay accepted the complete success sequence. It stopped on
  the four client labels, input interruption and unrecognized text before
  or after `GrantEnded` (`guide-replay.py`, `guide-replay.log`). Add the
  four labels to the next guide's allowlist. The spent entry stays retired.
- `cargo xtask check` passed without compiler or Clippy warnings
  (`workspace.log`). It skipped twelve installed X11 cases and one
  private Bubblewrap check. All six existing scanout archives verified.
  The gate ran without hardware access.

Keep withdrawal and fresh approval in grouped release acceptance.
There was no new physical login or deployment for these diagnostics.

### Focus failure reporting rehearsal on crunch, 2026-12-23

Signed revision `a99e29b8c` supplied the new Session and focus client.
The single-use kit digest starts with `b7b5f2233272a6d3`. The WM,
desktop profile, privileged manager, greeter and approved scope match
the [cue kit](#release-cue-on-crunch-2026-12-23). This shell had no
personal control socket, grant issuer or inspection socket.

The guide now recognizes the four [client exit labels](#focus-confirmation-after-the-grant-on-crunch-2026-12-23).
It gives a client exit arriving just after `GrantEnded` one second to
cancel the Pause instruction. This affects only the guide. The rehearsal
caught an immediate failure and a delayed failure, suppressed unknown
text and asked for Pause once after an uninterrupted grant end.

The private installation and replacement checks passed with a fresh
key and empty policy store. All ten retirement cases and seven simulated
greeter handoffs passed. One 9P command moved focus right to left in
the isolated software Session. The stock greeter on tty7 was session 41
before activation. The rehearsal used no physical input or display.

Evidence on crunch is in `~/.local/state/t331/t364-focuscheck.9qekQWX4`
(`revision.log`, `preflight.sha256`, `observer.log`, `paired.log`,
`retire.log`, `handoff.log`, `columns.log` and `SHA256SUMS`).

### Attended withdrawal result on crunch, 2026-12-23

The owner used the [single-use kit](#focus-failure-reporting-rehearsal-on-crunch-2026-12-23)
once. Session reported full review coverage on two heads, expiry,
then enrollment on a fresh request. Two more requests each reached
`IndicatorPresented heads=2`, `Granted`, `CommandReceived` and
`GrantEnded`. The first grant ended without a client failure report.

The next stage after the first `GrantEnded` was `Requested`. There
was no `Withdrawn`. The owner was unsure whether they pressed Pause.
The file records outcomes and omits keystrokes. It establishes that
standing consent was still in effect, but cannot explain why. The
guide stopped on the mismatch. It could not prevent the second grant.

After the second command, `ClientFocusUnconfirmed` means the client
received a commit but could not confirm a change. Session reported
`Unavailable` and `End`. No human verdict on focus or the indicators
was collected for this login. The original startup file returned and
the stock greeter was idle on tty7 as session 45. No test process
or pending startup swap remained.

A separate software Session used 9P and the same WM and two terminal
columns on one output. The first command moved focus from right to
left. The next `focus-column-prev` also committed. The record advanced
with unchanged loss generation and the left column retained focus
in three reads. This reproduces a possible cause of the warning.
It cannot establish the physical layout or whether Pause arrived.

Evidence on crunch is in `~/.local/state/t331/t364-focus-seat.9PLMeg3e`
(`revision.txt`, `check.log`, `observation.txt`, `final.log`,
`columns.log` and `SHA256SUMS`). Keep the kit retired. Physical
withdrawal stays open for grouped release acceptance.

### One command in the attended profile on crunch, 2026-12-23

Session now spends the [F9 check](../../sophia-operator-security.md#attended-focus-check)
allowance before forwarding a command. A repeated hold after the
first command cannot reach the owner even when standing consent still
exists. Only `Withdrawn` establishes a change in that consent. End the
physical check after Pause and read the result from the log.

In the isolated [supervised test](../../../crates/sophia-session/tests/support/operator_registered.rs),
the second hold without Pause gave `Requested`, `RequestRejected` and
`End` after the first grant ended. The attempt number and credential
were unchanged. After restart with the ordinary Scroll Lock profile,
the first grant used standing consent. Idle Pause withdrew it. A short
confirmation and an expired review each gave no grant. A fresh review
and confirmation then authorized a command.

The native Session build check, formatting, Session Clippy, 64 admission
tests and six supervised checks passed. The keyboard and displays were
simulated. No new login or deployment took place. Evidence on crunch
is in `~/.local/state/t331/t364-attended-limit.2gENI1Fo`
(`attended-check.sh`, `attended-check.log`, `sources.sha256` and
`SHA256SUMS`). The full workspace gate last ran before this change.

## Relay handoff on crunch, 2026-12-23

The disposable [relay and Session](../../sophia-operator-security.md#remote-relay)
were rebuilt together over `a303da8b1`. The relay creates the watch.
Session checks the process and account on that socket, the device and
host pins, the requested purpose and the SSH session identifier. A
report cannot substitute for a proof or an owner's decision.

Two Linux socket tests and 68 admission tests passed. They include
wrong pins and purpose, malformed reports, a closed or busy watch,
reused transport identifiers and loss while a proof was pending.
Formatting, Clippy for both crates and the native Session check passed.

The installed C desktop peer lost both streams on disconnect while
the relay remained alive and Session held copies. The Rust desktop
peer stopped cleanly and lost its grant on expiry during a drag with
the relay still live. The focus client passed disconnect and restart
with two committed checkpoints. All four ran with network and devices
isolated. The keys are public fixtures. The locked tests used simulated
outputs and a test PAM policy. No personal access was enabled.

On crunch, `~/.local/state/t331/t364-relay-handoff.tAyjt72v` contains
`handoff-gate.sh`, `handoff-gate.log`, the four `final-*.log` files,
`installed.sha256`, `sources.sha256` and `SHA256SUMS`.

## Separate remote verifier on crunch, 2026-12-23

The [locked trial](../../sophia-operator-security.md#remote-application-over-ssh)
over `291d85633` now starts the installed Factotum executable on a
dedicated socket before the owner loop. It uses the same startup
checks as the local unlock agent. The two have separate processes,
services and clients. The private `sophia-lock` policy denies access.

The first run failed before activation. The PAM helper could not
resolve `trial` in its namespace. Only the SSH client saw the test
account file. Giving the helper the same read-only file let it check
the caller. The account and both PAM services belong to the disposable
namespace. A refused admission closes the test agent's wire. The agent
now reaps its SSH child and exits without panicking.

All three installed verifier cases ran. A protected permit policy
allowed one grant. A group-writable policy failed the agent's startup
check before review. With a deny policy the request reached submission,
then failed without activity or streams. This last observation does
not distinguish a specific PAM verdict from another refusal after
submission. The fixtures used synthetic data and a simulated lock.

The rebuilt C peer passed SSH loss with two retained streams and local
takeover with a drag pending. The Rust peer passed expiry with a live
relay. The focus client passed disconnect and restart. A separate
owner test closed the verifier's reply channel during an active grant.
Both streams reached EOF before any further service while SSH remained
live and the console stayed locked. The local supervisor tests passed.

The first workspace check timed out reading an X11 clipboard reply in
`incr_into_a_window_the_requester_does_not_own_is_refused`. On the same
binary the case passed three times and all 14 recipient INCR tests
passed. The first log does not establish the cause. No clipboard code,
test assertion or timeout changed. See `workspace.log` and `clipboard.log`.
The complete `cargo-slot sophia cargo xtask check` rerun passed
(`workspace-final.log`), including the same X11 test. The kit-dependent
cases above ran separately. Devices were hidden. Archive checks provide
no new physical evidence.

Evidence on crunch is in `~/.local/state/t331/t364-verifier.pOACeAtX`.
See `verify-compile.log` for the first refusal, `installed.sh` and
`installed.log` for the rebuilt kit, `verifier-loss.log` and `local.log`
for the owner checks, and `sources.sha256`, `installed.sha256` and
`SHA256SUMS` for the recorded inputs and results.

## Quiet-window focus on crunch, 2026-12-23

On the [one-command login](#one-command-login-on-crunch-2026-12-23)
the owner first saw the focus move at logout. A software reproduction
with the same WM and two quiet terminals found a delay between the
focus change and the next composition. The WM and X focus changed
promptly. The runtime recorded no chrome change for three seconds
until an unrelated draw. That record also included a late placement
change. It cannot tell us exactly when the physical borders changed.

- `ac98e6551` runs an empty production cycle when the framed focus
  lags the committed focus. Both software runs recorded the new focus
  two milliseconds after the move. The other window still moved late.
- `a90cf87a1` moves quiet windows of unchanged size without waiting
  for new pixels. `84447fc45` settles the deferred position after
  rejection as well as retirement of the window's own Present. A resize
  still waits for client content.
- `0b2f5ae80` keeps a repaint pending when a GPU Present fails to draw
  the change on every output. A frame already in flight keeps its own
  baseline. A partial repaint can cost one extra frame.

The baseline had one valid run in three attempts. The other two
failed during setup. See `~/.local/state/t331/t364-focus-ring.V1Xn6Xry`,
`t364-focus-fix.DU13wLuK` and `t364-quiet-move.GHrGjVC6` on crunch.
These are internal composition records. They do not prove physical
presentation, indicator order or a Pause press.

On signed `73f03a838`, the [attended package](../../sophia-operator-security.md#attended-focus-check)
passed its inert installation check and the guide passed 13 tests.
The packaged Sophia (`92fe10bb`) ran with the same WM and two held
terminals on one software output. The private profile disabled the
shell and physical input and enabled admin and inspection for the
[Python client](../../../examples/scripting/sophia_script.py).
One `focus-column-prev` changed inspection from x=636 to x=8.
The runtime recorded the focused border on the left and both frame
positions at x=9 and x=645 without a client draw. They stayed there
for another 2.6 seconds. The temporary package was removed.

The installed `9uzZ8jXd` kit and the checkout separately passed the
same disposable 9P check. Both listed the requested command, invoked
it once, observed focus move from x=640 to x=0 and returned a timeout
on the next wait. The X witness reported A, B, A. Both desktops
stopped and the 13 installed hashes still matched. The supervised
focus and withdrawal tests passed with the real signer and client,
including a restart requiring fresh approval after supplied Pause.
See `package.log`, `compare.log` and `rehearse.log` in the
[integrated check](#registered-relay-on-crunch-2026-12-23).

## Registered relay on crunch, 2026-12-23

The opt-in [private login](../../sophia-operator-security.md#private-remote-login)
keeps enrollment separate from later admission. The first startup
output transaction used to end the waiting owner. The registered
test reproduced that loss through the live control state. A seat
change before any review now preserves the unstarted operation.
The same change during review ends it before the SSH exchange.

The [check](../../../tools/check_operator_relay.sh) uses a private
namespace, test keys and PAM fixtures. It restores enrollment with
a different WM catalog generation. It holds approval while the lock
cover is already visible but the input epoch has yet to apply, and
while the shortcut keys are still down. After a fresh device proof,
remote PAM and the activity line, a C reader checks the fixture frame
and a Rust client sends a key pair through the device. The X application
checks the delivered events. The simulated console remains locked.

The launcher substitutes a child test for the authenticated login.
The test supplies keyboard events and a display, and drives admission
directly after startup. It exercises neither a real login manager nor
the complete native owner loop. No account, endpoint, PAM policy or
release profile was installed.

The signed `73f03a838` checkout passed all 15 relay cases and the
protected metadata broker test. The ordinary CLI and Assistant
launcher omitted the remote entry. The workspace check exited zero.
Its 890 result lines include child processes and report 10,335 passes,
zero failures and 276 ignored. A WM helper printed `ConnectionReset`
in the failed-replacement exercise. The parent checked refusal and
cleanup and passed. The isolated rerun produced the same reset and
passed. The separate holder test kept the console locked. The six
view tests passed with only the remote feature selected.

The ordinary native build (`44a74266` in the guest) passed both
QEMU exercises. The local lock showed and withdrew the activity
line on two virtual outputs before unlocking. The independent
emergency recovery exercise passed. Neither guest ran a remote
holder. Physical privacy, local takeover of a real remote grant and
the dependent-agent release check remain open.

See `~/.local/state/t331/t364-remote-native.fb7c57uo` on crunch.
`source.commit`, `workspace.log`, `relay-signed.log`,
`final-local.log`, `guest.log`, `guest/` and `SHA256SUMS`
identify the build and checks. All 107 files matched the manifest
(`1538add590e4`). The earlier `relay-before-*` logs preserve refusals
on the way to the fix.

## One-command login on crunch, 2026-12-23

**Incomplete.** The one-use entry ran signed `774bb66be` in seat
session 50. Its Sophia binary matched the private rehearsal
(`54244cef`). Both reviews and the active indicator reported coverage
on two heads. Session recorded `Enrolled`, then `Approved`,
`IndicatorQueued`, `IndicatorPresented heads=2`, `Granted`,
`CommandReceived` and `GrantEnded`. The observer saw `GrantEnded`
before logout. The next and final record was `End`.

The owner reported seeing focus move left when pressing Ctrl+Alt+Delete.
The guide requires a visible move before the Pause step. The record
does not establish when the move became visible, whether the indicator
preceded it on both displays or whether a Pause press reached Session.
The finished guide rejected the missing `Withdrawn`. No second attempt.

The [retirement tool](#desktop-retirement-on-crunch-2026-12-23)
preserved the previous installation under a root-only archive. The
new installation has fresh directory identities. After logout the
original greeter startup file matched its hash and inode, seat 0 was
back at the ordinary tty7 greeter (52), and no trial process or pending
startup swap remained. The everyday desktop release stayed unchanged.
Do not reuse this one-shot kit.

See `~/.local/state/t331/t364-visit.b4AG3c8C` on crunch. The package
and preflight pins are in `package.log` and `preflight.sha256`.
`after.log` records the status digest, stages and recovery.
`columns.log` records a separate software check with one committed
command and a right-to-left change in the 9P snapshot. That check
cannot establish when either physical display showed the change.

## Attended preparation on crunch, 2026-12-23

The [five-minute run sheet](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#one-attended-assistant-check)
uses the tracked guide. The old guide requested another action after
Pause, which the one-command profile would refuse even without
withdrawal. Require focus on the right before both requests and
record whether the owner actually pressed Pause.
The personal seat exposes no host control or inspection grant to
a development agent. Its private status file reports stages and
coverage counts. The owner can edit the file.

On `ede5d5085` all 13 guide tests and the two supervised cases passed.
The withdrawal case used real signer and focus processes with
simulated input, display and WM state. It required
`GrantEnded`, `Withdrawn` and `End`, then a fresh review that expired
on restart without F12.

The first packaging attempt correctly refused the WM. The outer
build namespace reported UID 65534 for root-owned `/opt`. Packaging
as the build account with the host ownership visible passed the
unchanged check. The package used the pinned patched greetd
(`87b4964e` before stripping), two-window profile (`cc8ba121`)
and Hagia (`f353547a`). Inside a private root, the installer
provisioned the attended profile. Session accepted its 17 arguments,
the manager refused a launch outside its VT and a second install
was refused. The temporary package was removed.
See `attended-rehearsal.log`, `attended-dry.log` and `attended-package.log` under
`~/.local/state/t331/t370-forward.iLIcQMpu`.

No installation, registration or login took place on the host. Recheck the
exact build, devices, profile, recovery path and fresh registration
before a visit. The one-shot focus client releases its grant immediately.
Keep interruption during a grant, physical output changes and recovery
in the [grouped release checks](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#remaining-release-acceptance).

## Supervised withdrawal on crunch, 2026-12-23

The previous guide expected another request after Pause. The attended
profile already spends its only command before Pause. Use the
[tracked guide](../../../tools/assistant_login/guide.py) for the next
grouped check. After `GrantEnded` it looks only for `Withdrawn` and `End`.
It reports the first mismatch without printing unrecognized file content.

The [supervised case](../../../crates/sophia-session/tests/support/operator_manager.rs)
ran a protected manager, signer and focus client with supplied input,
catalog and presentation receipts. It required enrollment, one command
and idle withdrawal in that order. After a clean restart the same
request reached review and expired without F12 or a grant. In the
control, omitting Pause and its expected label failed the restart
check. The original focus case still tests the single-command limit.

The two supervised cases and 13 guide tests ran offline. See
`~/.local/state/t331/t364-integration.UJTHTF86/{withdraw,supervised,guide}.log`
and the independent control in
`~/.local/state/t331/t364-withdraw.fEGocokG/control.log`.
The personal entry exposes no host 9P file for consent. These checks
cannot establish a hardware Pause, a visible indicator or a clean
physical logout. They required no new login or activation.

## Desktop retirement on crunch, 2026-12-23

The [installer](../../../tools/assistant_login/install.py) records the
two directory identities before provisioning. A private copy of the
prior attended archive with this installer passed the inert installation
check. The original archive stayed unchanged. The stock run file hash
and greeter fields matched the read-only local observations.

The [retirement tests](../../../tools/tests/assistant_login_retire_test.py)
ran in private namespaces with a stand-in greeter and supplied seat.
They covered checking without a move, intact and partial installations,
processes still using files, changes during the checks and refusal of
incorrect identities. Three controls detected reads of state files, an
omitted process check and a missing parent directory sync. The recovery
run passed eight manager, four retirement and 13 guide tests. See
`~/.local/state/t331/t364-integration.UJTHTF86/{retire,recovery}.log`.

No installed tree moved. These checks leave real power loss, emergency
stop, terminal restoration and recovery on the physical seat open.

## Protected relay on crunch, 2026-12-23

The [isolated check](../../../tools/check_operator_relay.sh) used
four identities in a private namespace. The parent pinned the worker,
device and host and passed the open host key only to the relay.
The desktop could open neither registration nor key. A new device
authenticated on one SSH transport for each operation. The
[Session test](../../../crates/sophia-session/tests/support/operator_relay_service.rs)
received a synthetic bound response. Dropping the process guard and
ending just the launching thread each closed the exchange.

The launcher refused the desktop account as the worker and a changed
binary digest. Wrong device and host pins failed. Two more cases
completed SSH authentication before the desktop rejected the wrong
account or purpose. Enrollment and admission used different
transports. The device sent a test proof. No admission or 9P grant
followed from these nine cases.

In the separate installed trial an independent request now carries the
response through SSH to Session. Session never substitutes a response
for a marker. Both readers refused malformed responses. The C peer
passed disconnect and local takeover. The Rust peer expired with the
relay still live. Command disconnect and restart passed. All three
verifier checks ran, including the denial fixture after submission
with no streams. This exercised the signed proof, disposable service
and supplied PAM policy. It did not verify a person.

Evidence under `~/.local/state/t331/t364-integration.UJTHTF86`
includes `isolated-relay.log`, `transport-build.log`,
`transport-core.log` and the logs and hashes in `transport/`.
There was no listener, login, host service account or persistent key.

## Covered application composition on crunch, 2026-12-23

The [renderer checks](../../../crates/sophia-backend-live/tests/support/lifecycle_tests/locked_offscreen.rs)
used one output with two simulated heads. A separate picture included
the expected application pixels and matching routes. The head frames,
cover proof, queue, retained raster count and local input projections
stayed unchanged. Incomplete scenes gave no frame. A changed lock
receipt, target or owner ended the view.

All three checks passed in the integrated checkout. See
`~/.local/state/t331/t364-integration.UJTHTF86/window-owner.log`.
The same backend patch passed 1,005 tests with ten ignored before
integration. Eleven guard changes each broke a check. See
`~/.local/state/t331/t364-offscreen.tkvNu7QF/{full,mutants}.log`.
This check used no physical output or remote client.

## Offscreen window input on crunch, 2026-12-23

The [broker and binding checks](../../../crates/sophia-x-authority/tests/support/routed_window.rs)
ran with ordinary synthetic input closed. Seventeen tests passed.
A live offscreen window received its key. XTEST stayed inactive and
the normal window binding refused delivery. Dropping the owner with
one queued request and one answered ticket left only the reserved
release. The prior epoch and an opened seat both refused input.

The installed C peer passed explicit stop, SSH disconnect and local
takeover. The Rust peer passed rebind and expiry. The command case
survived a restart with a fresh transport. All three verifier cases
and the remote holder tests passed. The latter used C and Rust peers
on a separate X socket. These checks used a simulated console and
a supplied PAM verdict. The application runtime still ran separately.

See `window-owner.log`, `window-delivery.log` and the `covered/`
directory in `~/.local/state/t331/t364-integration.UJTHTF86`.

## Locked application runtime on crunch, 2026-12-23

The [headless owner](../../../crates/sophia-session/src/live_session/owner_loop/locked_trial.rs)
now locks the Session that runs the X application. Enrollment and
permission for the next lock still use scripted decisions. After that
handoff, a single output has two simulated heads. Session waits for
the retired cover and the applied X epoch before admission. The
activity line retires on one head first. The owner must wait for
the other before opening either 9P stream. The application and the
cover share one runtime and have separate compositions. A gap in
the application view invalidates the earlier projection even if
the same windows return.

The C and Rust desktop peers exercised six endings between them.
Explicit stop, SSH disconnect, supplied local takeover, expiry, rebind
and suspend left Session locked. During a drag, motion remained
uncommitted and B got its release at the press point. An early
expiry run checked the relay after closing the streams, by which
time it could be gone. The owner now samples it before the turn
that rejects the expired lease. The motion still has time remaining.

The [installed fault case](../../../tools/tests/operator_remote_test.py)
removed the cover proof, advanced the input epoch and kept the X
output busy through a cleanup turn. The application reported exactly
one release. The first run also exposed a panic in the agent when
stop confirmation never arrived. The agent now reaps its SSH client
and refuses. Cleanup can finish without accepting a new press, relying
on a lost proof or reporting a successful run. In the
[X check](../../../crates/sophia-x-authority/tests/support/routed_window.rs)
the real selection lock caused two busy returns before one release.
Forgetting the hold on the first busy return failed that test.

See `~/.local/state/t331/t364-integration.UJTHTF86` on crunch.
`lock-v4b.log` records the six endings, three backend checks and
three verifier cases. `busy-retry.log` records the corrected refusal,
two positive controls, Clippy and 18 X tests. `holder-joined.log`
records four installed checks, 41 checker tests and SSH disconnect
with restart. My final discovery command in that script omitted
the command list and was refused. `quick-agent-joined.log` records
the two approved names and the independent focus change.
`same-runtime/` contains the installation hashes and per-run logs.
The X control is in `~/.local/state/t331/t364-busy.GVle`.

This exercises software composition, supplied PAM outcomes and
synthetic input. The trial refuses native scanout, a personal seat,
real input devices and a lock provider. It supplies head completions.
The protected worker, native entry, physical privacy and local
recovery still need separate qualification.

## Shared lock entry and guest recovery on crunch, 2026-12-23

The [native owner and disposable trial](../../../crates/sophia-session/src/live_session/owner_loop/session_lock_phase.rs)
now use the same seat transition. Both require an authenticator and
locked input memory. Both stop ordinary injection, advance the input
epoch, revoke captures and pending shell actions, and clear client
keys before installing the fill. The headless trial still requires
an isolated seat and simulated display. The installed C client
completed a remote stop with that transition.

With the [QEMU harness](../../../tools/qemu_session_harness.sh), the
same source ran the native path on two virtual outputs. The guest
locked before accepting either PAM attempt, rejected the first and
accepted the second. The first run then stalled after GTK submission.
The host now waits for the routed selection before sending Return,
as in the provider test. Both subsequent runs returned the expected
application text, cleared the session and powered down. These runs
show the ordering works. They do not identify the original stall.

In a separate guest the Session and its independent guard both
detected the emergency chord. Cleanup left no native work pending.
The old verifier rejected the extra numeric `open_usec` field on the
two readiness records. The corrected verifier accepted the original
record and a fresh run. The verifier fixtures reject malformed times.

See `~/.local/state/t331/t364-integration.UJTHTF86` on crunch.
`common-lock-1.log` records the installed trial, `timed-recovery.log`
the verifier checks, and `guest/` the image and source hashes, first
attempts, `session-lock.log` and `emergency-recovery.log`. The guest
used virtual KMS, QMP input and a disposable account. It ran no remote
holder. No host display, seat input, login policy or greeter changed.

## Protected relay streams on crunch, 2026-12-23

[Run the check](../../sophia-operator-security.md#protected-relay-process)
with `cargo-slot sophia tools/check_operator_relay.sh`. In a private
user and network namespace, the launcher, protected worker, Session
and SSH device run under four identities. The launcher supplies the
public test credentials and starts a worker for each transport.
Session runs two Factotum processes. The local one verifies signed
statements. The remote one uses the PAM helper on a synthetic account.
Only the remote policy changes between refusal and permission.
Local unlock remains configured to deny.

All 14 cases passed. In the five paired cases the device enrolled,
then signed a fresh admission on a different SSH connection. An
altered challenge produced no prompt. Loss after the response
ended the attempt before PAM. With the transport still present,
denial ended it and permission reached the activity notice under
the cover. The device could open no frame channel in those cases.

In the last case the [C and Rust peers](../../../crates/sophia-session/tests/support/window_driver.rs)
ran as children of the test Session. They held only the device ends
of the two stream pairs. C checked the independent CPU frame. Rust
sent a key down and up. The private X connection observed both
events and the owner committed exactly two results. Ending the
admission worker gave EOF on the exchange and both device channels.
The next turn refused service with the lock and cover intact.

See `~/.local/state/t331/t364-integration.UJTHTF86/protected-processes.log`
for the binaries, Go checks, case results and Session Clippy run.
Factotum reported locking current pages only. The first stream run
in `protected-joined.log` used in-process verification. The final
run used the supervised local agent, standalone remote agent and
PAM helper with the private service directory and no test-mode flag.
The local decision and display are simulated. The test uses a public
fixture response, a generated frame and a private X connection.
It proves no fresh human decision or privacy on native displays.

### Pinned remote view

The protected relay stream case now runs the same
[view](../../../crates/sophia-session/src/operator/admission/remote/view.rs)
that the `remote-login` library builds. It binds the whole X destination
set and checks the current projection before serving each turn. The
first complete frame fixes the output, topology and window admissions.
A changed layout on an old scene epoch ends the view even with new pixels.

All 14 protected relay cases passed on crunch. The separate supervised
holder test passed with the C and Rust peers in both orders and a
confined frame reader. Six focused checks cover cached frames, routing,
grabs, changed membership and release of a held button. See
`~/.local/state/t331/t364-remote-login.L9CLf6Fb/` for `relay-view.log`
and `paired-view.log`. The tests supply the keyboard, lock and display.
They do not force initial X binding contention. There is still no
personal login entry for this service.

## Native lock activity on crunch, 2026-12-23

The [QEMU session lock](../../validation.md#session-lock-in-qemu)
showed a local-only line after the first rejected PAM attempt. The
host waited for Session to confirm the same owner, cover and notice
on both virtual outputs. The next virtio input closed the notice
watch. Each head then retired a plain fill under the original lock
epoch before PAM checked the second attempt. The correct password
worked and zenity saw only the post-unlock text. The emergency
recovery guest also passed.

Evidence under `~/.local/state/t331/t364-integration.UJTHTF86/`
includes `notice/session-lock.log`, `notice/emergency-recovery.log`,
`notice-lint.log` and `notice-controls.log`. The verifier refused
a missing watch closure, a single head, missing or duplicate clearance,
reversed withdrawal and clearance, and the previous guest log. The
guest logs an authenticator channel closing after bounded completion.
The same teardown diagnostic appeared before this change.

The two outputs each have one virtual head. This exercises native
presentation and local lock input with no remote peer, provider or
grant. The separate disposable trial covers withdrawal of actual
remote authority on simulated heads. Physical takeover remains open.

## Expiry at a turn boundary on crunch, 2026-12-23

The first release pass at `406b9d040` passed 25 installed rights cases,
46 SDK cases, 33 enrollment assertions and 11 of 12 locked cases.
The Rust drag on expiry reported an early refusal. Window B received
the cleanup release and Session shut down cleanly. The log cannot
identify which check denied that turn. Preserve the first result in
`t364-step7-matrix-YZoHdd/locked/rs-expire.log` under
`~/.local/state/t331/`. The enrollment record is
`t364-step7-enroll-Eo0Vi0/run.txt`.

The checker sampled the clock before the relay and holder checks.
A private source overlay delayed that turn across the deadline.
It reproduced the failure with the original check. The decision
now carries the timeout from the [authenticated holder](../../../crates/sophia-session/src/operator/admission/remote.rs)
or [input lease](../../../crates/sophia-runtime/src/control/operator.rs).
The idle trial callback cannot supply its own timeout. A successful
turn must still begin before expiry. A refused one must end within
500 ms after the lease deadline and before the pending motion can
time out. No deadline changed.

Separate delayed builds crossed the deadline at each check. Both
passed with only the reserved release at B. The lifetime test also
confirmed that earlier revocation and relay loss remain refusals at
the deadline. See `before-crossing.log`, `after-crossing.log`,
`input-crossing.log` and `expiry-check.log` under
`~/.local/state/t331/t364-integration.UJTHTF86/`. Use unmodified
builds for the release results.

## Software release checks on crunch, 2026-12-23

Signed candidate `475ace968` passed the software checks after the
[expiry correction](#expiry-at-a-turn-boundary-on-crunch-2026-12-23).
Claude's independent run passed 90 of 91 checks on `406b9d040`.
On this revision all 91 passed once without retries. These are the
last three rows below. The first run's log cannot identify the
cause of its one failure.

The shared development command remains on `5b8dbf2bc`. No seat, host
service, login configuration or registered desktop changed.

### Installed matrix

The installed checks ran with vendor services unreachable. The two
runners verified all 19 files against the same manifest. The Hagia
digest starts with `f353547a`. The private SDK binaries are unchanged
from [the earlier release](#release-candidate-on-crunch-2026-12-22).

| Check | Result on this revision |
| --- | --- |
| Separate permissions and two-agent restart | 25/25. Writer's pending stream closed before checkpoint. After restart the retired identity and key were refused. Reader needed a new proof. |
| C `b225327` and Rust `2e5655c` SDK peers | 46/46. X11, both native applications, commands and inspection. Includes 24 rebind and suspend cases. |
| Locked SSH with the in-tree C and Rust desktop peers | 12/12. Stop, disconnect, takeover, expiry, rebind and suspend in both languages. Each case reported ordinary synthetic input disabled and the console locked on one output with two simulated heads. |
| Enrolled clients in overlapping disposable desktops | 33/33 assertions. Pinned keys, late capture enrollment, restart, revocation of one client with the other unchanged, then fresh enrollment. |

The first three rows account for 83 cases, 154 committed rounds with
clean health and cleanup, and 155 stops. The extra stop belongs to
the two-agent case. In both expiry cases the relay was live at the
start of the turn that ended the lease. Window B received the cleanup
release without the pending motion. The tests used controlled SSH
transports, a fixture PAM policy and synthetic input. They used no
real user credentials.

The disposable client discovered both focus commands and observed
two committed focus changes across renewal. A renewed read-only
client was refused `focus-column-prev`. Both editors confirmed 15 synthetic
transitions for typing, click and drag. Copy and paste required their
own permissions. The four verifier checks included refusal before
review, refusal after proof and cleanup through a busy release.

### Login and lock

The attended package used the same KDL snapshots, desktop entry
and approved command as the last focus check. Nine patched greetd
tests passed in each build configuration. The package passed private
installation, profile and argument validation, off-VT refusal and
refusal to replace the registration. Earlier build attempts lacked
root ownership visibility or a required native frame feature. See the
[desktop build](../../sophia-operator-security.md#existing-desktop-entry-on-void-linux).
Cargo reported no `operator-trial` feature for either packaged Session
or the supervisor. The remote proof domain appeared in the trial
positive control and was absent in both packaged programs.

Seven supervised cases and 25 guide, manager and retirement tests
passed. The F9 case required one command, a closed grant and Pause
withdrawal. The first request on restart expired without F12.
The test supplied the keyboard and display. Physical withdrawal
remains open.

The [guest proof](#native-lock-activity-on-crunch-2026-12-23)
and emergency chord passed on two virtual outputs. The first image
build exceeded its five-minute limit. Repackaging the same hashed
binaries completed. The tests used their original deadlines. After
bounded completion the guest again logged `authenticator_failed`
with `error=Closed` before clean shutdown.

### Controls and evidence

The focused checks passed 69 admission cases, 12 window cases,
three remote cases, 30 served-root cases and 18 t320 controls.
The independent C and Rust drivers passed over both the mailbox
and the X socket. Both in-tree peers
passed replacement, namespace and reconnect checks using the vendored
general 9P clients. XTEST admission and its negative controls passed.
The [protected relay](#protected-relay-streams-on-crunch-2026-12-23)
passed all 14 modes, including both desktop streams, with a private
PAM service. No network listener was involved.

Formatting, Session Clippy with warnings denied, rustdoc and
`cargo xtask check` passed. All six direct scanout archives verified.
The isolated build hid the GPU and input devices. Buffer age, GLX/EGL
first-frame and pixmap export pixel checks still need hardware.

The evidence is under `~/.local/state/t331/` on crunch.

- `t364-integration.UJTHTF86/qualified/` for the signed revision,
  installed manifest, desktop feature check, rights logs, independent
  controls and round counts. See `rc-*.log` and `rc-vm/` in its parent
  for the gates and the two guest records.
- `t364-qualified-matrix-tFkAbD/` and `t364-qualified-enroll-DDWVRW/`
  for the independent run. The [earlier result](#expiry-at-a-turn-boundary-on-crunch-2026-12-23)
  remains separate.

These SHA-256 digests pin the five evidence manifests for both runs.

```text
0ad3dce167a42b5d830a2ce630bfdf2841eaa39e901aeef69e06acf3513ada71  t364-step7-matrix-YZoHdd/SHA256SUMS
3d8cc2f1a690bfa3509ccfc2b348b5b51007254de2f81cc1c7b069e1060c6586  t364-step7-enroll-Eo0Vi0/SHA256SUMS
a7b6cf223006be3da4a6049facaabf314ea01b107fedddbb33d1f8066ebd41c6  t364-qualified-matrix-tFkAbD/SHA256SUMS
088893bb8b82dafd914eb105b3cb19435ee7dd26c7d94e4b1120802ece969b23  t364-qualified-enroll-DDWVRW/SHA256SUMS
643fa22a2d557ba34406f9c9326db9a441de1a8fa1eddc5938eca9f2b2a7e39f  t364-integration.UJTHTF86/SHA256SUMS
```

The temporary kits and guest images were removed. Keep the spent
desktop registration disabled. Follow [desktop retirement](../../sophia-operator-security.md#desktop-retirement)
before a fresh registration. The [seat checks](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#remaining-release-acceptance)
and production remote entry remain open.

## Release candidate on crunch, 2026-12-22

Use the [disposable client](../../sophia-operator-security.md#disposable-agent-bridge)
for development on the supported X11 and native targets. The
[enrolled development runs](#enrolled-development-on-crunch-2026-12-22)
used separate clients to reproduce, fix and verify a rendering defect.
At candidate build time the personal and remote routes were disabled. The
[seat checks](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#remaining-release-acceptance)
remain open.

The software candidate is `5b8dbf2bc`. Paths below are relative to
`~/.local/state/t331/` on crunch. In `t364-release.SIT7M3gd`,
`revision`, `build.sh`, `build.log`, `installed.sha256`, `wm.sha256`
and `sdk.sha256` identify the build and peers. The 19-file kit is
`~/.local/share/sophia-release.57xhNVY1`. It uses the scroller layout,
a private software desktop and a network namespace with no vendor
access. The host chooses the executable and permissions. Use synthetic
data only. The outer programs trust the same Unix account.

`cargo-slot sophia cargo xtask check` passed (`full.log`). The gate
skips the installed application suite without the three kit variables.
We ran it separately on this candidate. The six verified scanout
archives provide no new physical evidence for t364.

`quickstart.sh` and `quickstart.log` show read-only discovery of the
two approved focus commands on this kit. For an edit loop, choose one
host-selected X11 executable and use
[repeated inspection and input](../../sophia-operator-security.md#inspecting-an-x11-application-before-acting).
The client stays bound to that focused surface. A screenshot covers
the whole disposable output. A correct delivery journal alone cannot
prove what the application drew.

### Shared development command

On crunch, `~/.local/bin/sophia-agent` originally selected this kit and the absolute
WM release path. Each caller supplies the permissions. The
[launcher recipe](../../sophia-operator-security.md#disposable-agent-bridge)
shows how to replace it. In `t257-disposable.o1STplBl`, `kit.check` and
`agent.sha256` identify the 19 checked files, launcher and WM.
`disposable.txt` records inspection, refusal without permissions, a
focus change with sequence 10 to 11 and a separate application launch.

Claude used the same launcher on a two-panel X11 application. Inspection
gave a 640 by 720 surface. Clicking (480, 360) turned the right panel
green while the left panel stayed blue. Repeating the request without
capture permission returned exit 1 and no picture. This was synthetic
input. The temporary fixture and image were discarded.

The owner also ran `~/.local/bin/sophia-agent --allow inspect` over SSH
from x13 to crunch. The reply reported a ready disposable desktop using
`wire=files`, sequence 10, two 640 by 720 columns on a 1280 by 720 output,
focus on the right and `stopped=true`. This confirms remote access to the
disposable launcher only.

#### Disposable promotion on crunch, 2026-12-23

The first promotion today selected `~/.local/share/sophia-release.E2LVHuji`.
All 19 rebuilt files match the [qualified manifest](#software-release-checks-on-crunch-2026-12-23).
Hagia and the scroller layout stayed the same. The staged command
discovered both focus actions and refused inspection without a grant.
After atomic replacement, inspection saw two disposable surfaces with
focus and the desktop stopped cleanly.

After restoring this launcher with the [current rollback steps](#disposable-development-update-on-crunch-2026-12-23),
verify the launcher, saved launcher, WM and all 19 kit files against the
promotion records. The installed Sophia source revision was `475ace968`.

```sh
pins="$HOME/.local/state/t331/t364-promote.9ABDWvRX"
sha256sum --quiet -c "$pins/launcher.sha256" &&
  (cd "$HOME/.local/share/sophia-release.E2LVHuji" &&
   sha256sum --quiet -c "$pins/installed.sha256")
```

The old kit remains at `~/.local/share/sophia-release.57xhNVY1`.
To roll back this promotion, verify the launcher and old kit, then
stage the saved copy beside the command for an atomic rename.

```bash
(
  set -eu
  state="$HOME/.local/state/t331"
  sha256sum -c "$state/t364-promote.9ABDWvRX/launcher.sha256"
  (cd "$HOME/.local/share/sophia-release.57xhNVY1" &&
    sha256sum -c "$state/t364-release.SIT7M3gd/installed.sha256")
  agent="$HOME/.local/bin/sophia-agent"
  tmp=$(mktemp "$agent.XXXXXXXX")
  trap 'rm -f -- "$tmp"' EXIT
  install -m700 "$HOME/.local/share/sophia-agent-rollback.5b8dbf2bc" "$tmp"
  mv -T -- "$tmp" "$agent"
)
```

Claude used the promoted command to develop an Xlib timing chart.
Adding a [motion selection](../../sophia-operator-security.md#disposable-agent-bridge)
made drag work. The measured views exposed a wrong median for an
even sample count and a lost selection when the drag left the plot.
Five gestures and captures then completed in one Session.

Codex used a separate disposable Session to check the chart. Clicking
the first pixel of the second bar highlighted its neighbour. Matching
hit testing to the rounded drawing boundaries made both the edge and
centre select columns 22–33. Guarding a zero scale also let an all-zero
range and a mostly zero series display and zoom. All three corrected
runs stopped cleanly. These were private development builds with
synthetic data and input. The application sources, changes, counts
and hashes are in `t364-dev-spans-Hmgj1w/` and `t364-promote.9ABDWvRX/spans/`
under `~/.local/state/t331/`. No frames are in those directories.

The same command reproduced [early drawing](id869143-x11-drawable-readback-and-an-operator-capture-path.md#t367)
in `t364-promote.9ABDWvRX/early/qualified.log`. Drawing immediately
after mapping yielded a 302 by 202 surface. Waiting for exposure gave
640 by 720. The later t367 comparison records the repair.

#### Disposable X11 cancellation reports on crunch, 2026-12-23

Two applications gave the same generic error on the promoted kit. One
selected only the press and received it. A passive grab blocked both
transitions in the other. In a private copy with the trial and both Python
tools from `194be42e6`, each exited 1 with `driver_cancelled` set to
`not_targetable` and no picture. Only a terminal result for the current
window and grant in the owner's journal can supply a cause. It describes
one transition. Never infer that an earlier press failed or replay it.

The new regression failed on the promoted kit. All 13 X11 application
tests passed on the private copy, including successful captures and a
generic refusal after replacement. The Rust operator filter passed 69
tests with 43 ignored. See `before.log`, `kit-final.log` and `lint.log` in
`~/.local/state/t331/t364-window-cause.ttgW1NPd`. Input was synthetic.
The shared launcher and its installed kit stayed unchanged.

### Installed trials

All 83 cases passed. The 71 restart cases each committed two rounds.
The 12 locked cases each ran once. `verify.py` checked 154 clean
checkpoints and 155 stops across the logs (`verify.log`). Reader and
Writer each stopped in the first two-agent round. The approval
console, input, display loss, physical heads and PAM answers were
simulated.

| Cases | Exercise | Evidence |
| --- | --- | --- |
| 25 | Two agents from one executable, plus C and Rust runs of input, capture, frames, combined desktop, launch, takeover, both clipboard directions, semantic read and activation, SSH command and observation with disconnect | `rights.py`, `rights.log`, `rights/` |
| 46 | Four command and observation runs, 14 X11 and 28 native runs with the C and Rust peers. The 24 display changes are included. The X11 cases ran without XTEST. | `t364-final-matrix-fijmOr/sdk-results.txt` and per-case logs |
| 12 | Each locked SSH peer stopped, disconnected, lost control to local input, expired during a drag, lost a display binding and suspended in separate runs | `t364-final-matrix-fijmOr/locked-results.txt` and per-case logs |

The independent command and window peers came from the private C SDK
`b225327` and Rust SDK `2e5655c`. We reused the verified binaries. The
desktop and semantic peers in the kit use the vendored SDKs' general
9P clients. The SSH relay uses public fixture keys and no network
listener. The relay built with lease support has SHA-256 prefix `b497b7aa`.
See `t364-expiry.4MptnO4Z` for the focused expiry runs.

All 12 cases in `tools/tests/x11_application_test.py` passed
(`x11.log`), including repeated inspection and action, persistent
roles, a late child, one wheel step, registered launch and separately
approved frames. `bridge.py` and `bridge.log`
check the installed JSON interface. Two focus changes committed across
renewal. The independent witness saw A B A B. The inspection sequence
was 10, 11, 11, 12. The first check incorrectly expected a new
publication on renewal. The two snapshots at 11 were identical.
A renewed read-only client could not invoke. Each supplied editor
confirmed the effect of 15 synthetic transitions covering text, click
and drag. Each clipboard direction worked with its own permission and
failed with the opposite permission.

### Admission and automation

The [acceptance rows](../../sophia-operator-security.md#acceptance-checks)
below refer to the installed runs and focused software checks. The
release directory contains `core.sh`, `admission.log` (54 passed),
`ssh-fixtures.log` (two), `supervised.log` (six) and `locked.log` (two).
Some ignored tests are subprocess entry points. The standalone peers
and fixtures ran separately from the default suite.

| Check | Observation and limit |
| --- | --- |
| Independent identities | `rights/two-agents.log` shows Reader and Writer active in turn. Removal cancelled Writer's pending action. After restart the old key, a replacement under the retired principal and the old key under another principal were refused. Reader needed fresh proof, approval and an indicator for its original narrower scope. We used no external accounts and did not switch live accounts. |
| Old proof or verdict | Substituted channels and replayed signatures failed. Lock or display loss retired pending review. A delayed accepting PAM helper could not activate an expired attempt. |
| Authentication | Wrong SSH endpoint keys, changed purpose and wrong binding failed. An agent could not start a locked remote session. No hardware authenticator or real SSH login was exercised. |
| Replacement and expiry | A retired key could not enroll again. Wrong launch, expired credentials and changed protected intent failed. |
| Scope | Reapproval changed scope without extending key lifetime. A changed catalog invalidated standing consent. |
| Display | A delayed head held up approval. Replayed confirmation and lost coverage blocked the pending command. Rebind and suspend interrupted held input. |
| Local priority | Local interruption, Pause while idle and withdrawal of the selected Assistant's consent ran with supplied input. No physical keyboard was involved. |
| Custody and interruption | The SSH command became unavailable before relay exit. Both retained streams stopped on disconnect. The tests do not establish who held a copy during a live grant. |
| Persistence | Restart restored enrollment without live streams. An interrupted checkpoint disabled that store. Restoring only the policy failed. Joint rollback of policy and receipt by the trusted host account remains undetectable. |
| Remote holder | The dependent agent lost access with the holder. The locked trials used two simulated outputs and four heads. At expiry the relay was still live, four events had landed, the queued motion failed and only cleanup released the drag. The console stayed locked. |

The separate overlap run passed 33 assertions
(`t364-final-enroll-nrFSQv/run.txt`). A script drove two named clients
concurrently, each with three pinned keys. A second launch and revocation
of a busy client failed. Revoking the idle client left all seven files
of the other unchanged. That client restarted with fresh approvals.
Re-enrollment allocated new principals and keys. The scratch stores and
keys were removed.

The t320 controls passed 18 cases (`t320.log`). `socket.log` has 30
passes. It supersedes an empty filter in `socket-empty-filter.log`.
Both in-tree contract peers separately exercised the ignored namespace,
replacement and reconnect case (`contract-c.log`, `contract-rs.log`).
The old open returned `ESTALE` and no pending result or input replayed.
`windows.log` covers 12 Session cases including a stalled reader, lock
and unlock, hold cleanup, target checks and separate rights.
`window-c.log` and `window-rs.log` exercise both mailbox and X socket.
The independent XTEST check used real xterms on a private display.
Blank selection, missing admission and missing paste all failed as
required (`xtest.log`, `xtest-refusals.log`).

### Login and rollback

The [opt-in entry](../../sophia-operator-security.md#existing-desktop-entry-on-void-linux)
was packaged separately at the same revision in
`~/.local/share/sophia-login-rc.rXatce5q/ready`. `pack.log`,
`profile.sha256`, `daemon.sha256` and `kit.sha256` identify the inert
installation check. The profile selects one focus command and inspection.
The supervisor tests reused standing consent after a clean restart
with an unchanged catalog. Each invocation still required a fresh
request, proof and visible indicator. The supplied manager tests
covered startup, interruption and terminal restoration. See
`t364-login.2kdwghbS` for the zero-fuzz greetd patch, nine tests in each
build configuration and eight manager tests. The manager tests used a
supplied VT and login service with stand-in guard and supervisor.

An unfinished protected login leaves a marker. The next login selects
the ordinary desktop when the marker exists or cannot be checked.
An administrator must retire the inactive registration and provision
a new one. Never delete only the marker or restore a spent receipt.
Failures before the marker can recur until expiry or administrative
recovery. Process termination tested interruption. Power loss and
physical terminal restoration remain unverified.

`seat.log` records the stock greeter on tty7 and the absence of an
opted-in 9P control socket. The catalog request returned
`not-invoked`. No login, daemon, account or seat configuration changed.
Neither a post-PAM handoff nor a production remote verifier is available
over this interface. Keep the trial PAM policy and relay out of service.
`after.log` confirms the greeter and package hashes after cleanup.
The manifest `t364-release.SIT7M3gd/SHA256SUMS` covers 76 files.
Its SHA-256 is
`8a30fe254e3c37c388caa5497fee09b81b572c6563e3b472058fd666a5d8f654`.

## Renewable control on crunch, 2026-12-21

The [renewal check](../../sophia-operator-security.md#reusing-the-disposable-desktop)
in `109ab1bef` keeps the application and supervised key alive. It
closes both 9P streams before the client signs again. A fresh console
review checks the same Session, credential, key, generations, expiry
and exact commands, with new attempt and receipt values. Stop, loss,
refusal and timeout end the run. A read-only grant has no command
submissions even after renewal.

The installed trial used `~/.local/share/sophia-renew.ojqfBMfA` and
the same external WM as the [previous installation](#disposable-control-on-crunch-2026-12-21).
See `~/.local/state/t331/t364-renew.4lLalYpy` on crunch.

- `fast.log` records inspection before and after renewal, the same
  focus across that boundary and a second command returning focus.
  X11 observed A B A B.
- `matrix.py` and `fast/results.txt` cover five grants with 40
  confirmed focus switches, a single grant, read-only renewal, denial
  of invocation after read-only renewal and both the default and
  configured renewal limits. The five-grant case took 5.1 seconds
  after adding shutdown when the agent and witness finish. The first
  build waited for its entire runtime limit of 51 seconds.
- `delayed.py` and `delayed.log` cover three grants over 13 seconds
  on one desktop and rejection after an idle interval over seven
  seconds. `pending.log` repeats the two-agent restart check.

The console, display indicator and input remain simulated. Each
invocation uses a fresh key and isolated temporary custody. There is
no unattended extension of an expired lease or registration on the
installed personal desktop.

## Enrolled development on crunch, 2026-12-22

Codex and Claude used their separate disposable registrations to
diagnose and verify [the late-child fix](id869143-x11-drawable-readback-and-an-operator-capture-path.md#t368).
Each client inspected a running X11 application, applied synthetic
clicks and examined independently approved captures. Edits and builds
ran outside the desktop grant. Both used the scroller layout.

Codex's 40 by 20 child had zero background pixels on map and only
25 ink pixels on the next click. The fix showed all 800 pixels on
map, then 775 background and 25 ink. No parent repaint was needed.
The independent application checked a larger child against Xvfb.
Both registrations were revoked and no role keys remained.

Under `~/.local/state/t331/t364-late.9IXtJGWN`, see `use.py`,
`before.log`, `after.log`, `final.log` and `cleanup.log`. The first
and final kit hashes are in `first.sha256` and `installed.sha256`.
The wire regression failed before the fix and passed after it. The
wire suite passed 656 cases with one ignored. All ten installed
application tests passed on the final kit. The repository gate passed
(`full.log`). Reproduce the child case with
[the application suite](../../../tools/tests/x11_application_test.py)
and the three kit variables in its header. These checks used scripted
approvals, software composition and private desktops.

## Repeated operation and enrollment on crunch, 2026-12-22

[The client](../../sophia-operator-security.md#inspecting-an-x11-application-before-acting)
in `5c4391356` can run up to five inspection, input and optional
capture cycles on one X11 application. Each role keeps its own
supervised peer. Before another proof that peer checks EOF on the
previous grant. The console pins the key per role, the service
generations and every decision receipt. Session checks the original
admission, surface and approved input records through delivery.

Evidence lives under `~/.local/state/t331/` on crunch. With the scroller
layout, `t364-cycles.B8WXjvbm/loop.log` covers two captures, five
cycles with intermittent capture and an early stop. The last permitted
input ends the conversation. The preceding kit refused the new mode.
The eight installed application cases and 39 Python tests passed. That
build included concurrent work on the enrollment library.

[Independent disposable enrollment](../../sophia-operator-security.md#keeping-disposable-application-identities)
in `604509fbb` stores role credentials for each name under a separate
custodian. Session receives one signer channel per role and hands each
used channel to its confined peer. The launcher covers custody with an
empty mount in Session. The outer same-user programs are trusted.
Restoring policy and receipt together can defeat rollback detection.

- Claude's `t364-enroll-overlap-QOC3zi/run1.txt` records 33 checks on
  the initial kit in `t364-enrolled.kPtXW1QU/first.sha256`. The two
  desktops overlapped, with six different keys, two clicks each and no
  cross-client pixels in returned pictures. Simultaneous use or revocation
  of a busy name failed. Independent store decoding after restart showed
  credentials 1, 3 and 5 unchanged and attempts advancing from 9 to 15.
  Claude deferred capture until the next launch. Revoking Codex left all
  seven Claude files unchanged. Claude restarted, and re-enrolling Codex
  issued new keys and principals.
- A refused screenshot initially disabled the store. The corrected host
  distinguishes a failed request from an unclean Session shutdown.
  `t364-enrolled.kPtXW1QU/installed.sha256` identifies the corrected
  kit. `x11.log` covers nine installed checks including refusal, reuse,
  adding capture and revocation. `crash.log` covers terminating the
  dedicated supervisor after inspection, refusal on restart and recovery
  under a new identity. The Rust admission suite passed 54 tests,
  including the nested signer and client processes. The two Python suites
  passed 50 tests. The final reader changes for malformed JSON and
  isolated Python startup came after the kit run. The 11 enrollment
  tests passed again. These are private launcher changes. No public
  protocol or SDK pin changed.

All approvals here use the scripted owner on network-isolated
disposable Sessions. This demonstrates fresh approval checks and
synthetic delivery. Physical acceptance and post-PAM custody remain
separate.

## Initial X11 backgrounds on crunch, 2026-12-22

The [panel exercise](#choosing-an-action-on-crunch-2026-12-22)
exposed a rendering fault. On the previous installation the app had
to clear its own window to see the white background it had already
specified. The same app on Xvfb needed no clear.

For a managed window, the map request can precede placement. In
`5c520f79a` Sophia paints the newly visible subtree at the size assigned by the WM.
A defined background on the top-level window joins the first software
draw, including a first draw on a child. Painting the backing alone
fixed `GetImage` but still left the presentation black outside the
small drawing. The fix composes the whole window on that first draw.
A window that never draws still supplies no frame. The change adds
no approval, input or capture rights.

Use `~/.local/share/sophia-paint.l0c2UzvU` on crunch with the
[existing WM](#disposable-control-on-crunch-2026-12-21). See
`~/.local/state/t331/t364-paint.P3h7Kbgr` for the following checks.

- `sources.sha256` and `installed.sha256` identify the patch and kit.
  The wire regression failed first on readback (`red.log`), then on
  presentation (`store-only.log`). Both passed in `green.log`, including
  a first draw through a nested child.
- `x11-before.log` caught a black pixel beside the marker on the old kit.
  All seven installed checks passed in `x11-final.log`. The marker
  retained its 5,400 pixels and both windows showed white around it.
  The panel had 208,966 white background pixels with or without an
  explicit clear (`background.log`).
- `first.c` and `first.py` checked readback and counted captured pixels
  after a change to the background attribute. Existing pixels kept
  their colour. A subsequent clear changed only the requested 81
  pixels. The control without drawing received no screenshot.
- `slider.log`, `approval.log`, `results.txt` and `restart.log` repeat
  the gesture exercise, nine withheld console decisions, six renewal
  cases and revocation of one of two agents across a Session restart.
  The guide example passed against the slider (`guide.log`).
- Workspace Clippy with warnings denied and `cargo xtask check` passed
  (`preflight.log`, `full.log`). The gate also verified buffer age,
  GLX and EGL first frames and pixmap export on the host render node.

Claude independently checked a private copy. See
`~/.local/state/t331/t364-inspect-act/paint/`. All 50 application
cases and 14 X11 restart cases with the private C and Rust peers
passed (`run50.txt`, `sdk-results.txt`). The fixed panel passed for
all three buttons. The original defect still produced 27,456 incorrect
pixels (`panel.txt`). The colour and tiled cases recovered all 456,884
undrawn pixels, and the child recovered all 4,800. The control with
no background stayed unchanged (`bg-old.txt`, `bg-new.txt`).

Keep three separate cases open. In `bg-new.txt`, a client drawing
before placement could still produce a 300 by 200 capture despite a
638 by 718 configure event. A child mapped later lacked its background
until drawing covered it. In `split-new.txt` a WM resize gave no new
exposure event and the next draw could erase retained content.
The disposable checks used synthetic input. The render-node tests
do not cover the panel under GPU Present or physical scanout.

## Choosing an action on crunch, 2026-12-22

In `974653e1f`, [the X11 conversation](../../sophia-operator-security.md#inspecting-an-x11-application-before-acting)
uses three separate grants on one disposable Session. The host
selects the executable and allowed gestures. Session binds the
window before inspection, checks the returned surface ID and
generation against that binding and stops inspection. The caller
sees the redacted snapshot and has seven seconds to choose one
gesture sequence or stop. The driver receives only the approved
records. One explicit screenshot can follow. Each client verifies
closure and exits before the next review. The optional capture
client gets no grant if the caller omits capture.

Use `~/.local/share/sophia-choice.I2ySk8el` on crunch with the
[previous WM](#disposable-control-on-crunch-2026-12-21). The
evidence directory is `~/.local/state/t331/t364-choice.eFS27e0U`.

- `installed.sha256` and `sources.sha256` identify the kit and source.
  The guide example ran against the slider. All 41 launcher and
  witness tests and seven installed X11 tests passed (`unit.log`,
  `x11-final.log`). A fragmented reply test left the next private
  channel intact. Workspace Clippy with warnings denied and
  `cargo xtask check` passed (`preflight.log`, `full.log`).
- In `final/approval.log`, the simulated console withheld each of
  nine decisions in turn. Inspection and input refusals delivered
  no click. Refusing capture left exactly one click and no image.
  With both lines queued, each next enrollment saw the preceding
  stop and successful client exit. The first build refused correctly
  but some test clients panicked on a closed stream. The final run
  had no such panic.
- `slider.py` chose a drag from the inspected 640 by 720 layout.
  A fixed 300-pixel denominator filled the entire bar instead of
  75 percent. After using the actual window width, the frame showed
  75.08 percent. A click gave 25.08 percent and a key selected the
  whole bar (`slider.log`). New builds used new disposable desktops.
- `pending.log`, `results.txt` and `final/smoke.log` repeat the
  two-agent restart, six WM renewal cases and six one-shot operations.

Claude's independent results are in
`~/.local/state/t331/t364-inspect-act/`. All 50 cases in `run3.txt`
passed on the final kit. A five-second choice worked. Eight seconds
and silence failed. Focus loss, replacement, unmap and an additional
presented window during the choice ended control. Stop and EOF left
the app untouched. An omitted capture request returned no picture
even with permission. See `two.txt` for the exact nonzero exits on
silence and missing capture permission. Earlier harness runs are
superseded.

In `exercise/` Claude chose panel buttons from the inspection geometry
and diagnosed a shortened lamp from the pixels before reading the
planted change. Correcting its height reduced incorrect control
pixels from 27,456 to zero. A separate background check still found
208,966 black pixels where the app specified white. An explicit
clear restored them. The slider and panel tests used synthetic input
and simulated approvals. They establish neither persistent client
enrollment nor physical acceptance.

## Checking an input effect on crunch, 2026-12-22

The [launcher](../../sophia-operator-security.md#checking-an-x11-build)
accepts one bounded input sequence and an explicit request for a
screenshot of the same disposable output. The console reviews the
window. Session retires the input grant and waits for the agent to
check closure and exit. A second confined launch has its own key and
namespace and receives no input file. Enrollment and admission use
attempts 3 and 4 with credential 3. The console pins the same
Session, catalog and expiry and requires fresh receipts. Session
retains the original surface and application admission across the
handoff and checks seat focus through capture.

On crunch use `~/.local/share/sophia-effect.Wj6za1vZ` with the
[previous external WM](#disposable-control-on-crunch-2026-12-21).
See `~/.local/state/t331/t364-effect.o9YRpfmA` for these checks.
From the repository root, run `bash "$ev/reproduce.sh" "$dir" "$wm"`
with that evidence directory, installation and WM executable to repeat
the button and console tests. The rerun passed (`reproduce.log`).

- `buffered.sha256` identifies the final installation. The only
  difference from `installed.sha256` is the Python console reader.
  The first review now leaves any bytes belonging to the next key
  on the socket. Queuing both reviews together fails without that
  fix (`no-buffer-control.log`). All 39 launcher and witness tests
  passed (`unit-final.log`).
- `x11-retest.log` covers 13 installed Sessions. After a click the
  child case changed 5,400 pixels, the top-level case kept its
  color and replacing the window returned no image.
- `switch.c`, `exercise.py` and `exercise.log` cover six runs with
  twelve distinct keys. The button drew 120 pixels wide but its
  hit test covered only 60. The same click reached both builds.
  The first kept all 7,200 pixels red. With the corrected hit test
  all 7,200 turned green. A click just outside, a drag and two
  typing cases produced the expected states. Images stayed in memory.
- `refuse.py` withheld enrollment, admission or activation in turn
  for each agent. All six runs returned only the error. The first
  three delivered no clicks. The other three recorded exactly one
  release and a clean input stop before capture was refused.
- `closing/pending.log` repeated the two-agent restart.
  `closing/results.txt` covered the six renewal cases including 40
  focus changes across five grants. `closing/smoke.log` covered
  both editors, inspection, invocation and both native clipboard
  directions.

Claude independently ran 44 cases against the final kit. See
`~/.local/state/t331/t364-oneshot-b8oNBZ3l/final/run.txt`. Replacement
including a new connection under the same PID, exit, additional
presented windows and observed seat focus changes blocked capture.
No returned frame contained the other window's marker. The first
harness expected an undrawn popup to count as presented. It did
not. Drawing the popup caused refusal. Clearing X keyboard focus
alone left the Session surface focused. A requested resize did not
change the WM allocation. Changes after capture can leave an earlier
valid frame in the reply.

In `foreign/run.txt`, 24 more cases with a second X connection
met the expected results. A separate presented top-level or popup
during the check blocked capture. In two additional cases the other
connection drew a child **inside** the original top-level, in the
same sandbox. Both captures included all 5,400 child pixels. The
grant covers the whole disposable output. The surface identity
check gives no per-client attribution of its contents. These cases
did not use an application outside the sandbox.

The implementation is `1e972ccdf`. Workspace Clippy with warnings
denied and `cargo-slot sophia cargo xtask check` passed. See
`preflight.log` and `full.log`. The GPU checks covered buffer age,
GLX and EGL first-frame pixels, pixmap exports and native implicit
modifiers. They establish no physical operator acceptance.

All approvals and input were simulated. This check gives the caller
one frame after delivery. It cannot guarantee the application has
repainted or let a caller choose the next gesture from that frame.
The separate inspection and command conversation, personal desktop
and physical acceptance remain distinct.

## X11 development on crunch, 2026-12-21

The [installed X11 checks](../../sophia-operator-security.md#checking-an-x11-build)
use the renewable kit above. Run the tests with the external WM and
layout from the previous installation. All inputs are synthetic.

In `c2acadb04` the original application and connection remain the
boundary for pointer events. Each child has a creation number. A
press follows the selection chain from the deepest mapped child to
the approved top-level. Motion and release follow the instance that
took the press. Local coordinates follow movement of that child.
Replacing it, even with the same XID, cannot redirect the release.
The first design used the whole tree revision and lost the release
on an unrelated change. The installed probe now moves the child and
maps a sibling while the button is down.

Claude's independent results in
`~/.local/state/t331/t364-xapps-Vuw1zXMB` include the earlier failing
kit, three runs of eight disposable Sessions, the routing tests and
eight deliberate changes caught by those tests. Core events on one
connection are the limit. XI2-only and other-connection children
remain outside that coverage. Passive grabs still prevent delivery.
The calculator trial reached a child button but its missing symbol
font produced two protocol errors. The launcher still requires zero.

The screenshot grant in `07aefcad1` covers one ordinary output. A single-window
application can stay static after startup. The headless trial requests
a fresh CPU composition after approval, checks the target, focus and
projection before publishing, and services the private 9P reads even
without further damage. The client can have four immutable reads of
the pinned image outstanding. A second window fails the trial. This
adds no input or streaming permission.

See `~/.local/state/t331/t364-renew.4lLalYpy` for the following checks.

- `capture.log` records the original static failures. With a fresh
  frame and owner wake, `retest.log` shows 7,200 marker pixels in
  each expected color. A paint application still timed out with
  serial reads. In `pipeline.log` both the paint application and
  viewer returned a frame, as did the original two-window fixture
  under its own policy. A substituted two-window program was refused.
- `final/results.txt` and `final/delayed.log` repeat the renewal
  matrix and expiry check. `final/smoke.log` covers inspection, a
  focus command, both input editors and both clipboard directions.

During a second development exercise a bar with zero progress
triggered `BadWindow` on an existing backing. Xvfb left the existing
pixels unchanged. Sophia's authority discarded the empty region and
then treated the missing paint result as a missing resource. The
[regression test](../../../crates/sophia-x-authority/tests/pixmap_core_drawing.rs)
failed before `342cfe14a`. Empty fills now succeed after drawable, GC
and depth validation. The installed X11 probe separates an empty
fill from a real draw with `XSync`. The old kit failed this case.
The new kit passed all five installed checks, including exact color
coverage and refusal of an extra window. See `empty/old-backed.log`,
`empty/rebuilt.log`, `empty/x11.log` and `empty/installed.sha256`.

In `progress/`, the initial unconfirmed capture during the build
also failed after the load dropped. The diagnostic run isolated the
empty draw. Skipping that draw in the test application exposed the
actual calculation defect. The four widths were 210, 150, 30 and
0 pixels, each the complement of the requested width. The diagnosis
in `diagnosis.txt` preceded reading the selected implementation.
After correcting the calculation the widths were 30, 90, 210 and
240. With the fixed X authority, `original-rebuilt.log` and
`fixed-rebuilt.log` reproduce both outcomes without skipping the
empty draw. Counts went from 11,880 incorrect pixels to zero.
Each run reported a different key and confirmed stop. Only counts
and the test sources were retained for the image comparison.

The empty-fill kit also repeated the renewal, idle, one-shot and two-agent
checks in `empty/`. In `long.log` the client kept one key over 31
seconds with four explicit renewals and ten read-only requests. In
`results.txt` it made 40 focus changes in 4.9 seconds on a different
launch. Both approval limits and read-only invocation refusal passed.

Claude ran the installed restart matrix against a hash-checked copy
of that kit. All 46 cases exited successfully with two stops and two
committed checkpoints each. The private C and Rust SDKs at `b225327`
and `2e5655c` covered 14 X11 cases, 28 native cases and four command
or observation cases. Display loss was simulated. These are regression
checks. The separate application probe exercises empty fills. See
`~/.local/state/t331/t364-sdk-empty-IQS0uCXk/results.txt` and its
sibling logs for the individual results.

After the owner-loop lint fix in `f3bee564c`, `closing/installed.sha256`
records the rebuilt kit. The installed X11 suite, both progress
builds, renewal and idle trials, one-shot operations and two-agent
restart passed again. See `closing/` for the results. The five-grant
read-only run lasted 31 seconds. Claude repeated the SDK matrix
against those exact executable hashes. All 46 cases passed again,
including all 24 simulated display changes. See
`~/.local/state/t331/t364-sdk-closing-JpAtlKHn/results.txt`.

The first full gate caught a source layout limit. We separated
the disposable driver turn. A later run timed out in the runtime
lock cancellation test. It passed three isolated repeats and the
next workspace run without a change to that test or its timeout.
Clippy then caught an unnecessary outer block in the extracted turn.
The final standalone workspace lint check passed with warnings denied.
The complete `cargo-slot sophia cargo xtask check` passed at
`f3bee564c` with umask 022, eight build jobs and eight test threads.
See `full.log`. The gate verified all six scanout archives and proved
buffer-age equivalence, GLX/EGL first frames and pixmap export on this
host. Those checks do not establish physical operator acceptance.

Claude also ran a separate build and review in
`~/.local/state/t331/t364-exercise-Mu3oHEX5`. The recorded diagnosis
identified swapped colors in the first two bars before revealing the
selected defect. After correcting the color lookup, the count of
incorrect pixels fell from 4,800 to zero. Each image used a fresh
launch. A missing capture permission was refused. A separate
two-grant command run kept its key and focus across renewal.

These exercises compare application builds across isolated launches.
The common client still needs separately reviewed operations on the
same running application, including scrolling. Client registration
under independently retained policies and the personal and remote
release gates remain open on the [critical path](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364).

## Disposable control on crunch, 2026-12-21

The installation at `~/.local/share/sophia-control.ln53RmI3` uses the
same external WM as the [two-agent restart](#two-agent-restart-on-crunch-2026-12-21).
The agent, trial and X11 witness were rebuilt on top of `b65cd4c64`.
See `45dc6f7f1` for the queued-command check and `a4d4b79bb` for the
bridge. The [in-tree driver peers](../../sophia-operator-security.md#replacement-and-reconnect)
landed in `0b12c9b0d`.
See `~/.local/state/t331/t364-control.jSSBKoVN/installed.sha256` for
the executable and script hashes. Launches used simulated heads and
console, temporary custody, hidden devices and isolated networking.

The following files are in that evidence directory.

- `pending.log` records the [two-agent command](../../sophia-operator-security.md#disposable-desktop-check).
  Writer moved focus twice. Its third ticket entered the policy queue
  before the trial owner removed Writer. The client saw refusal or loss
  of its connection and checked both streams before stop confirmation.
  X11 observed A B A B A in the first Session. The next Session refused
  Writer and observed A B A after Reader's fresh proof and review.
  Both checkpoints committed with zero outstanding work.
- `check_session.py` and `session.log` cover the
  [request loop](../../sophia-operator-security.md#reusing-the-disposable-desktop).
  A caller used discovery, an initial snapshot and three pairs of action
  and inspection. It checked unchanged Session, WM epoch, generation and
  key, increasing record sequence, three focus switches, an independent
  A B A B A history and final shutdown. Read-only EOF succeeded and an
  invocation under that scope failed. `unconfirmed.log` also records
  expiration, an unknown command, a ninth request and an extra field.
- An initial attempt to send requests on the approval channel lost the
  indicator. The working design preserves the quiet-channel check and
  gives the approved agent a separate socket. A second experiment saw
  commit before inspection advanced. Now only snapshot reads repeat
  during a bounded wait for a switch. A write is never retried.
- `seven.log` covers the original seven independent workflows, including
  an X11 screenshot and both native clipboard directions. The runner
  is `~/.local/state/t331/t364-budget.VgYnVUD6/check.py`.
  `x11.log` covers 13 synthetic transitions and the editor's state check.
  `paint.c`, `paint-debug.log` and `paint.log` cover a host-selected
  single-window Xlib drawing client. It reported four key presses and
  two strokes. The host-selected `viewer.c` opened a generated image
  in the installed `feh` viewer. It received two synthetic transitions
  (`viewer.log`). The C native client received five transitions in
  `other-native.log`. The launcher reports only delivery for substitute
  applications. XClock, XCalc, xev, xlogo and xeyes did not pass.
  XCalc also recorded two X protocol errors. An arbitrary application
  may not accept the selected events or implement the native surface
  protocol.
- `admission.log`, `operator.log` and `units.log` record 53 admission
  tests including restart, display interruption and command budgets
  zero, one and eight, five operator tests and 33 Python tests. The
  trial feature passed Clippy with warnings denied.

Claude independently ran both SDKs on the installed kit. See
`~/.local/state/t331/t364-sdk-final-GmyUeLI1/results.txt` and
`session-client/result.txt`. All 46 cases passed with two stops and
two checkpoints each. The 22 command, observation, edit and interruption
cases used X11, Rust native and C native applications where applicable.
The 24 display cases supplied rebind or suspend with a key or drag held.
All 14 X11 input cases required XTEST absent on the driven connection.
The separate client read the catalog, chose an action, observed the
change from sequence 10 to 11 and stopped. Its fresh key differed
from the Codex run. The process holding the key is the confined trial
client. These are separate desktops and ephemeral keys. Neither tool
name grants authority.

`~/.local/state/t331/t364-sdk-nzCjlYhZ` holds the initial matrix,
independent XTEST selection checks, malformed input checks and the
[replacement and reconnect](../../sophia-operator-security.md#replacement-and-reconnect)
results. The in-tree peers passed 25 repetitions per language with
the pinned 9P clients. Separate peers using the private C `b225327`
and Rust `2e5655c` driver APIs also passed 25 each. This test uses a
namespace grant on a driver service. It is separate from the installed
single-window trials. A reconnect requires a new admission and cannot
recover the pending release. `replay.log` in the control evidence records
an independent rerun with both in-tree peers. None of the simulated
display changes, synthetic input or foreground evidence establishes
physical takeover or privacy.

The first repository check found a private trial paragraph in the lock
provider contract. Its content now lives with the
[remote activity trial](../../sophia-operator-security.md#remote-activity-under-lock).
The layout check also required moving two login test helpers to test
support. Neither change alters the installed login.

In `gate-disconnect.log` one parallel presentation test assumed that
dropping a descriptor disconnected its socket immediately. Another
test can fork with a temporary copy. The fixture now shuts down the
relay explicitly before checking refusal. The original assertions
remain in place. The test passed 20 consecutive times in
`disconnect-repeat.log` and passed in the full suite. The final
all-features run is in `admission-final.log` and `clippy-final.log`.

The development-seat bootstrap rejected its group-writable test bundle
under the shell's `umask 0002` (`gate-umask.log`). The bootstrap tests
passed with `umask 022` (`bootstrap.log`). No host setting was changed.
With that umask, `cargo-slot sophia cargo xtask check` exited zero
(`gate.log`). The Session library passed 1,398 tests with 125 ignored.
The development-seat suite skipped one test. All six direct scanout
archives verified. Buffer-age equivalence and GLX/EGL first-frame
and pixmap-export pixel checks passed on this host.

## Two-agent restart on crunch, 2026-12-21

The [disposable launcher](../../sophia-operator-security.md#disposable-desktop-check)
ran two copies of the same installed executable with separate keys,
launch registrations and confined namespaces. The network and devices
were hidden. The external WM and X11 application ran in each Session.

```sh
dir="$HOME/.local/share/sophia-restart.4Wl3721T"
wm=/opt/sophia-niltempus-desktop/releases/niltempus-22323d2dc94f5acfaffd/target/release/hagia
python3 -I "$dir/check_operator_desktop.py" --installed "$dir" \
  --wm "$wm" --layout scroller --restart --two-agents focus-column-prev focus-column-next
```

The evidence directory is `~/.local/state/t331/t364-budget.VgYnVUD6`.
`installed.sha256` records the WM, scripts and installed programs,
including the shared agent
`882c43126d5325c4d77798baa4f96e5275d417566eaf1dd505cbdd05f8967184`
and trial
`3e3791453774b4efdb78fab067d99ff77c8759152833c3c36899eb4fbf62371f`.
The installation links unchanged helpers from the
[bridge installation](#disposable-agent-bridge-on-crunch-2026-12-21).

The first experiment (`pair1.log`) removed Writer before enrolling
Reader. It could not show that removal preserved an existing enrollment.
The corrected run (`pair-verified.log`) checked the following sequence.

1. Reader enrolled on attempt 1, proved possession on attempt 2 and
   ran the previous-column command. Stop closed its command and
   inspection streams while preserving its enrollment.
2. Writer enrolled on attempt 3 and obtained a wider grant on attempt 4.
   It ran next and previous. The owner removed Writer during its grant.
   Both streams closed. The X11 witness reported A B A B A.
3. A new Session opened the committed checkpoint with neither grant.
   It refused Writer's admission, re-enrollment, a new key for Writer
   and the old key under a new principal. Each returned
   `PermissionDenied` before a challenge. Reader proved possession
   again on attempt 5. After fresh review and indicator presentation,
   its catalog contained only the original action. It ran that action
   and observed focus change over 9P. X11 independently reported A B A.

Both Sessions reported clean health and cleanup. The single-agent
restart also passed (`single-verified.log`). The [command limit test](../../../crates/sophia-session/tests/support/operator_admission.rs)
at `9ff53fb06` checked discovery and one invocation through 9P. The
first excess request ended each grant before reaching the WM.

The final installation also passed all seven bridge operations with
distinct launch keys, including a 4096-byte UTF-8 paste
(`bridge-verified.log`). The initial external check looked for surfaces
outside the snapshot record. The corrected check reads the nested
snapshot. Session formatting and strict Clippy on the affected targets
passed. The admission tests passed 53 with 35 ignored, the operator
integration tests passed five and the launcher tests passed 27.

The grants were sequential. The checkpoint lived in a private tmpfs
for the lifetime of the launcher. The console and heads were simulated.
This leaves reboot persistence, personal login and physical takeover
unproved. No host login settings changed.

## Disposable agent bridge on crunch, 2026-12-21

The [agent interface](../../sophia-operator-security.md#disposable-agent-bridge)
is installed in `~/.local/share/sophia-disposable.EKNJelSC`. It uses
the installed external WM from `niltempus-22323d2dc94f5acfaffd` with
layout `scroller`. The following run takes no devices and needs no
desktop login. The host chooses the installation and the permissions.

```sh
dir="$HOME/.local/share/sophia-disposable.EKNJelSC"
wm=/opt/sophia-niltempus-desktop/releases/niltempus-22323d2dc94f5acfaffd/target/release/hagia
printf '%s\n' '{"op":"invoke","command":"focus-column-prev"}' |
  "$dir/disposable_agent.py" --wm "$wm" --layout scroller \
    --allow invoke --command focus-column-prev
```

Evidence in `~/.local/state/t331/t364-bridge.J5fVFitd` includes
`installed.sha256` for all installed tools and the WM. The installed
agent digest is `5e84fa28a96a6e7dee8dc3c2ea3f286a8f6bb31265301d7b89d523ac11caca75`.
The Session trial digest is
`9986e1496814a71fd7076a1cd71b08303693a1d0c2f93baa822ed306fa33cc09`.

Seven requests used seven distinct public fingerprints and grants with
the vendor network unreachable. Each ended with confirmed stop, clean
Session shutdown and a committed disposable checkpoint (`installed.log`).

| Request | Independent observation |
| --- | --- |
| Command discovery | Two permitted focus commands from the WM catalog, no inspection grant. |
| Invoke | The WM committed the previous-column command and the X11 focus witness received the change. |
| Inspect | A ready redacted snapshot contained two surfaces, without a command stream. |
| Input | The native editor received 13 applied synthetic transitions. It confirmed the resulting four characters, click count, drag count and displacement. |
| Capture | The 1280 × 720 software composition contained the known X11 fill. The caller decoded the P6 data and discarded it. |
| Copy | The caller received the expected native application value. |
| Paste | The native recipient verified a different UTF-8 value, independently of the write acknowledgement. |

The first large reply hit backpressure on the nonblocking console.
The worker now completes partial writes within a bounded wait after
stop. It never repeats an operation. The original combined command
and inspection check also passed with X11 focus A, B, A (`original.log`).
The installed launcher rejected seven unauthorized or ambiguous
requests. All 25 Python checks passed (`guardrails.log`). The focused
driver test passed (`build4.log`), as did strict Clippy on the affected
targets and formatting (`clippy-final.log`, `guardrails.log`).

These runs used the local executable interface. The console and
display were simulated. No persistent agent was enrolled, no host
clipboard was shared and no greeter was changed. A launch key proves
only that disposable invocation. Live admission and physical evidence
remain separate.

## Registered focus client on crunch, 2026-12-21

The [private client entry](../../sophia-operator-security.md#confined-focus-agent)
checks scope before answering a challenge. It handles command and
inspection streams independently. The [focus client](../../../crates/sophia-session/examples/assistant_focus.rs)
requests neither a shell nor an external control channel. It needs a
reviewed focus command and inspection. The earlier single-action client
still rejects inspection.

Evidence in `~/.local/state/t331/t364-client.J3iV66u2`:

- The first launch refused group-writable build artifacts. The same
  executables passed with mode 0755. Use umask 022 for builds.
- Four [manager checks](../../../crates/sophia-session/tests/support/operator_manager.rs)
  passed with devices hidden and networking isolated (`test-final.log`).
  After logout without enrollment and checkpoint resume, the supervised
  focus client enrolled once and received two separate ten-second grants.
  For each gesture it checked the advertised catalog, read a snapshot,
  sent one `focus next` and read back focus on the other surface. The
  [disposable owner](../../../crates/sophia-session/tests/support/operator_registered.rs)
  supplied the trusted display, gestures, command commit and scene changes.
  These were real 9P transports with simulated WM effects.
- Strict all-feature Session Clippy passed for the library, tests,
  action binary and focus example after sharing two duplicate test
  modules (`lint2.log`). Formatting passed on changed Rust files.
- The temporary desktop kit refused missing inspection, an extra
  command and conflicting client registrations. Its isolated installation
  pinned the bundled executable, validated the desktop arguments and
  left system login alone (`pack.log`). Stripped focus executable SHA-256
  was `7b52d025c4d0c2db87b7201a07293b9eb0da96bc077bd3b08ce29457b9a1c178`.
  The temporary kit was removed.

The focus client does not give the current shell, Codex or any other
host process a grant. A different agent needs its own confined program
and reviewed registration. No live login or interactive access was tested.

## Desktop entry on crunch, 2026-12-21

The [desktop variant](../../sophia-operator-security.md#existing-desktop-entry-on-void-linux)
binds the exact command
`/opt/sophia-niltempus-desktop/current/bin/sophia-niltempus-desktop-session`
in a separate greetd build. Stock greetd remains in place. The candidate
uses the installed two-output profile with host admin disabled and a
core snapshot without the developer capture namespace. It retains Lom,
Bemenu, Kleis and the application catalog. The protected manager starts
Session directly. It skips the ordinary wrapper and its diagnostics.

Evidence in `~/.local/state/t331/t364-desktop.eFsmvNLN`:

- The patch applied with zero fuzz and reproduced the tested worker.
  All eight greetd tests and the release build passed (`greetd2.log`).
- Strict Session Clippy and three isolated manager tests passed
  (`focused.log`). They include clean logout before first enrollment,
  later enrollment and resume after withdrawal. A checkpoint failure
  still requires recovery.
- The first CLI lacked native transaction support. Rebuilding with
  native transactions and readback and supplying the profile's scanout
  guard passed argument validation and the inert installation check
  (`native.log`, `final.log`). No device was exposed.
- A second kit required a registered executable for two commands and
  inspection. The namespace check recreated the executable as namespace
  root because a host bind mount had unmapped ownership. Registration
  passed (`agent-package2.log`). The trial action binary stood in for
  the executable only. It cannot implement that broader scope.

The uninstalled candidate in
`~/.local/share/sophia-desktop.Y58lDHC5/ready` requests standing consent
for `focus-column-prev` only. SHA-256 digests follow.

```text
516213905559dd8dea1426c06ba421cbec12fbf353c55f9a4540b951b3b015fb  install
bdadeee36ea7ca8052bc8012e05240e439e793274d9af2658342f8256e22fec7  login.zip
```

No PAM login, physical display, local stop or real agent operation was
observed with this build. Leave both greeter variants inactive.

## Greetd handoff on crunch, 2026-12-21

The [greetd entry](../../sophia-operator-security.md#protected-greetd-entry-on-void-linux)
is staged under `~/.local/share/sophia-greetd.xLGgce7T/trial`.
The launcher SHA-256 is `97ba340ce1ed51f7e0e343bfa308f97987236f816ffa1ca14f60d88cd8759f63`.
The archive SHA-256 is `c407ceedbf11243f8e172b62525835ba1dde6de9cb6b5bd711ca65bf32517fad`.
The archive contains the patched daemon, manager and the Sophia executables
built at `a7d861a72`. It contains no provisioned identity.

The Void recipes for greetd 0.10.3_2 and tuigreet 0.11.2_1 matched the
downloaded upstream archives by SHA-256. The non-X11 entry without a
wrapper produces a single command string. The patched worker accepts
only the fixed manager path for the protected branch. Other entries
retain the ordinary account switch. The trial uses the existing two
output profile, a single `focus-column-prev` command and explicit local
confirmation on each invocation. The manager supplies the seat selector.
It does not return an instruction endpoint to an agent or grant a shell
desktop access.

Logs are under `~/.local/state/t331/t364-greetd.fKFxu7oX`. The patch
applied without fuzz. `build.log` records all eight greetd tests passing,
including exact selection, extra argument and unauthenticated refusals.
`release.log` records the optimized daemon build. Rust reported two
unreachable expressions after upstream exec calls and a lifetime warning
in the upstream conversation helper. `sophia-build.log` records the
incremental Sophia builds. `final.log` records both installer variants
inside isolated namespaces, protected provisioning, profile validation,
off-VT refusal and refusal to overwrite an installation. The greetd test
also checked the private session entry and absence of host service edits.

After niltempus staged the kit on the host, `host-staged.log` recorded
the checks at 20:18 EST. The archive and launcher match the signed
record. In `/opt/sophia-assistant-login`, all five readable payloads
match the archive. The external WM matches its recorded digest. For the
four root-only executables the check covers ownership, permissions
and size only. The configuration is 0600 and the state directory is
0700. Their contents were inaccessible to the account.

The stock daemon, runit script and greeter configuration still match
their pre-installation hashes. The active tty7 login belonged to
`_greeter`. No trial PAM login, privileged exec on a real VT, physical
stop, scanout or recovery was tested. Keep t364 open.

## Managed seat on crunch, 2026-12-21

The [post-PAM supervisor](../../sophia-operator-security.md#executing-the-supervisor-after-pam)
can return the sole instruction endpoint to the privileged login
manager. It uses the existing manager protocol without a button lease.
A fresh invocation is still required. The login manager must choose
a protected source of intent, keep the channel private and use a
profile without host administration or XTEST. The installed greetd
0.10.3_2 on crunch launches the desktop under the account. No privileged
caller was installed and no PAM or greeter settings changed.

The backend checks the current sysfs devices on the initial seat against
libinput's F12 and Pause capabilities. The trust assumption is physical
control of **all** qualifying keyboards at login. Removal retires each
identity. No replacement can join. A press on one keyboard and release
on another cannot confirm. Pause also withdraws an idle registration's
standing consent when the manager initiates requests.

`~/.local/state/t331/t364-daily.csN4633Z/review.log` records strict
Session Clippy and seven passing checks with devices and networking
hidden. The disposable supervisor started the signer and launcher under
namespace root with masked stores. The manager received the instruction
endpoint, requested enrollment and invoked standing access. After
interruption and modeled idle Pause, the next standing request was
refused. A one-time request required review. On resume the changed
catalog required reapproval and closing the endpoint interrupted
a pending command. The button and single-action cases passed too.
The manager fixture supplies the keyboard match, display and Session
command. It does not authenticate an actual PAM login.

`backend.log` records formatting, strict backend library Clippy,
13 device identity checks and one sysfs matching check. The limited
libinput test build warned about two unused helpers in
`sophia-runtime/tests/support/content_isb.rs`. The Session log's
diff hash precedes a correction confined to the backend test fixture.
No physical confirmation, display coverage, hardware recovery or
production invocation is claimed.

## Attended login kit on crunch, 2026-12-21

The [tty8 entry](../../sophia-operator-security.md#attended-tty8-login-on-void-linux)
is staged at `~/.local/share/sophia-tty8.YD8BQivS/tty8`. The launcher
SHA-256 is `e2651da7a3ca462d95bda59d5667ab2e273ed46da0cecdddab301fad3d96d6d3`.
The archive SHA-256 is `536cea91a3cec9f0d9fd7bf2f491ad163c98c0738589d015bb3787ce71bac3e7`.
These are local installation artifacts. The archive contains no signer
identity or authentication secret.

The trial retains the installed WM, policy and monitor layout, omits
host administration and limits the selection to `focus-column-prev`.
The only configured shortcuts are logout and lock. The private profile
substitutes Scroll Lock because the primary keyboard interfaces on
crunch do not advertise the dedicated Assistant key. Multiple keyboards
are connected. No keyboard was selected automatically.

`~/.local/state/t331/t364-tty8.VDKVXFy2/build.log` records the focused
build, strict Session Clippy and two invocations with supplied Scroll Lock
gestures and a supplied commit result. The requester test checked ordinary
routing of the previous key after substitution. `final.log` records
the device-hidden installation, provisioning, profile validation and
refusals. The installed service was stopped inside the test filesystem.
The host still had the greeter on tty7. Noninteractive sudo required
authentication. No real login, tty8 takeover, physical input, hardware
recovery or host installation was exercised.

## Locked display replacement on crunch, 2026-12-21

The [installed SSH path](../../sophia-operator-security.md#remote-application-over-ssh)
now passes the current lock coverage to the remote holder on each turn.
Missing coverage ends service. The simulated display advances its
topology on replacement and resume. The previous grant must end even
if Session sees full coverage again before its next service turn.

With an acknowledged motion waiting to commit, the C peer ran through
output replacement and the Rust peer through suspend and resume. The
relay was connected. The old activity line disappeared. The same lock
epoch covered two outputs and four heads again. Both holders refused
another turn. Both streams closed. The X11 witness saw only the cleanup
release at the press point after button down. The Rust peer also passed
the original local interruption case.

On the first suspend run the relay printed between two fragments of
the peer result. The launcher rejected that record. Each formatted
desktop result now goes to the shared diagnostic stream in one write.
The launcher still requires the exact cause and one verdict per source.

`~/.local/state/t331/t364-locked-output.7whY7Csa/installed.log` records the
initial run. `final.log` records the focused build, strict Clippy and
three passing Sessions with clean shutdown. `final-installed.sha256`
and `final-source-diff.sha256` identify the programs and patch against
`8d417bf1b`. All 23 launcher tests passed. The PAM result and hardware
events were supplied. This cannot establish privacy during a real
mode change or prove that physical input reaches the stop path.

## One action per invocation on crunch, 2026-12-21

The [manager check](../../../crates/sophia-session/tests/support/operator_manager.rs)
launched the standalone signer and [requester](../../sophia-operator-security.md#single-action-requester)
in separate domains with the network and host devices hidden. One
supplied enrollment confirmation selected standing consent. Two
subsequent Assistant key gestures each produced one `focus next`
request over 9P. The first grant ended before the second gesture.
The requester stayed alive across both. The test supplied the seat,
display, gestures and WM commit result. Actual focus changes are
covered separately by the [desktop trial](#installed-trial-on-crunch-2026-12-20).

`~/.local/state/t331/t364-action.qbwopa3L/build.log` records the binary and
source diff hashes, strict Clippy and the focused `action_executables`
test. No personal desktop grant was issued.

## Standalone manager entry on crunch, 2026-12-21

The [post-PAM entry](../../sophia-operator-security.md#executing-the-supervisor-after-pam)
and [provisioner](../../../crates/sophia-session/src/bin/assistant_signer.rs)
ran as namespace root in disposable filesystems with no host devices,
network, policy or key material. Provisioning returned one OpenSSH
public key. A second attempt failed with no output and left the identity
file unchanged. A wrong parent, unknown mode and symlinked profile
failed before any login query. Creation, resume and reselection each
connected to a private bus socket which immediately closed. All three
refused startup and left the policy and receipt roots empty. Resume
reached the login check without a selection file.

The [manager test](../../../crates/sophia-session/tests/support/operator_manager.rs)
used the installation directory reader and standalone provisioner.
The first login masked the three roots, enrolled and invoked the
Assistant. The second resumed through the independent packet sender.
This positive case supplies a test seat, launcher command, display
and keyboard. It does not run a privileged greeter or prove physical
control. The installed login manager remains unchanged.

Evidence under `~/.local/state/t331/t364-manager-entry.TpPyXYPH/`
includes the private binary build in `manager.log`, the isolated
probe in `check.py` and `check.log`, and the two-login test with
strict library and helper Clippy in `final.log`.

## Locked takeover on crunch, 2026-12-21

The [installed check](../../sophia-operator-security.md#remote-application-over-ssh)
ran with C and Rust desktop peers on separate SSH transports. With the
fifth input submitted and the result read pending, the owner supplied
local motion to the [remote holder](../../../crates/sophia-session/tests/support/operator_desktop_remote.rs).
The relay was still live. The event remained available to the lock.
The next service turn failed. Both peers saw the streams end without
a motion result. Window B received only a cleanup release at the press
point after the button went down. The console stayed locked.

On the first C run the window check passed but the peer did not finish
successfully. Session retained a copy of the transport socket. Closing
only the relay descriptor could leave the client waiting for EOF.
Shutting down writes on that socket fixed the run. The Rust local drag
and normal locked SSH disconnect with two retained streams also passed.

Evidence in `~/.local/state/t331/t364-remote-drag.JnNMbqtV/` includes
`installed.log` for the first run, `final.log` for the four passing
Sessions and `final-installed.sha256` for the binaries. The focused
trial build and strict Clippy passed in `build.log`. The 23 launcher
tests passed in `launcher.log`. This used supplied local motion,
lock coverage and PAM success. Physical takeover remains unqualified.

## Disposable SSH relay on crunch, 2026-12-21

The [optional tool](../../sophia-operator-security.md#disposable-ssh-transport)
replaces the separate scratch executables for commands and the locked
desktop. It uses the same public fixture keys. The confined client signs
with OpenSSH. The relay restricts the key, channel types and stream
count and watches the admission channel after the last reply.
The installed runs used inherited Unix sockets without network access.

The C and Rust observation peers each changed focus from B to A and
read both inspection snapshots. The C run cut the transport with two
streams retained, then repeated the action after Session replacement.
The X11 witness saw A B A in each Session. Both desktop peers also
verified application feedback after six synthetic events. The simulated
console stayed locked on C transport loss and Rust explicit stop.
All five Sessions finished with no protocol errors or pending input.
The disconnect runs cut the whole transport. They do not isolate the
effect of closing only the admission channel.

`~/.local/state/t331/t364-ssh-installed.ikvrWg8n/final.log`
records the runs. The adjacent `final-installed.sha256` identifies
the reused Rust binaries, C peers, relay and external WM. The relay
built offline with Go 1.27.5. Module verification and `go vet` passed.
The PAM result and display were supplied. This executable has neither
a production identity nor a network entry point.

## Launcher mounts on crunch, 2026-12-21

The [supervisor](../../sophia-operator-security.md#supervising-the-assistant-key)
now isolates the signer store and the policy and receipt roots before
executing the login child. The [disposable manager](../../../crates/sophia-session/tests/support/operator_manager.rs)
ran with mount privileges only inside its private user namespace.
At first login the launcher checked that every path resolved to a
different filesystem from the containing directory, had mode 0000
and that the signer identity could no longer be opened. The signer
still proved possession. The launcher created the checkpoint through
the directory handles. After logout the manager could still open
the identity and the second login resumed the checkpoint.

The focused `manager::button_executables` run passed, as did formatting
and strict library Clippy for Session and the Linux peer crate.
`~/.local/state/t331/t364-manager-mounts.NKTe09af/final.log`
records the two helper hashes and the result.

The manager must still secure the parent paths and rule out aliases.
Private propagation also excludes later host mounts from this view.
The test supplied a seat and a login child. It does not qualify the
greeter, PAM login, physical stop or display.

## Installed clipboard on crunch, 2026-12-21

The [installed native trial](../../sophia-operator-security.md#native-clipboard-transfer)
ran six clipboard grants on disposable Sessions with devices and network
hidden. The C operator copied from window B and sent text to B, each
before and after Session replacement. The Rust operator ran once in
each direction. Each agent reconstructed the expected window, direction
and launch before signing. The owner required fresh approval and
indicator acknowledgment on restart.

The [application](../../../crates/sophia-session/examples/operator_native.rs)
opened its surface and transfer connections from the same supervised
launch. The [Session owner](../../../crates/sophia-session/tests/support/operator_desktop_window.rs)
checked the completed scene and a single namespace pair. Each recipient
checked the test value. On paste the application closed the receive
stream after comparison. The owner required no window input entries.
Both peers exited, both windows retired and Session reported clean
shutdown each time. A separate read-only toggle run also passed.

Local evidence is under `~/.local/state/t331/t364-clipboard-installed.11vj9FlS`.
See `build.log` for the focused build and strict Clippy, `installed.log`
and `final-installed.sha256` for the disposable installation and
`unit.log` for 23 launcher tests including mixed permission refusals.
The application was the Rust native witness. These checks supply owner
decisions and software presentation. They establish no real clipboard
integration for arbitrary clients, physical input or display privacy.

## One clipboard transfer on crunch, 2026-12-21

The [Session check](../../../crates/sophia-session/tests/support/operator_clipboard.rs)
ran with a C application peer and a Rust operator peer on private 9P
connections. The owner supplied the window, admissions, completed
projection, approvals and an exact directional portal rule. Each run
required the [signed direction](../../sophia-operator-security.md#clipboard-approval)
and a distinct review field. The [adapter](../../../crates/sophia-portal/src/paste.rs)
sent one request to the common portal coordinator. The receiving peer
compared the complete test value. The Rust sender also checked refusal
of invalid UTF-8 and a second write. Explicit stop ended the copy.
Removing the presented scene ended the paste. Restoring the scene
did not restore either grant. Both peers required stream closure.

See `~/.local/state/t331/t364-paste.rz3s1oci/build.log` for the
focused build and Clippy, and `peers.log` for the peer hashes, source
diff digest and `independent_clipboard_peers`. Devices and the network
were hidden. This tested cooperating peers in the Session harness.
This earlier run did not wire the installed application launcher. There
was no X selection, application edit, desktop clipboard or hardware
observation. The checkpoint cases were extended but not run here.

## One screenshot on crunch, 2026-12-21

The [installed check](../../sophia-operator-security.md#reading-a-disposable-desktop-frame)
ran with `--capture-peer` and `--restart` for both C and Rust. Each
reader found the X11 witness color on one headless output and confirmed
the same header after reading pixels. Each replacement Session required
another proof and approval. All four grants stopped and each Session
reported clean shutdown. A separate C streaming run also passed.

The 9P check published different pixels before and after the first read.
Only the first image was readable. Input, launch and streaming walks and
a writable open failed. Topology change ended the grant. Session checked
separate proof bindings, indicator loss and resync. The launcher checks
now allow the earlier SSH desktop trial and refuse SSH capture.

Local evidence lives under `~/.local/state/t331/t364-capture.bJsm94OE`.
See `build.log` for the focused build and Clippy, `installed.log` and
`final-installed.sha256` for peers and installed files, `tests.log` for
the authority and Session checks and `launcher2.log` for 22 launcher
tests. The first launcher run had a stale SSH refusal expectation.
The trial supplied the owner decisions. Personal and physical displays
were outside this check.

## Installed remote application on crunch, 2026-12-21

The [installed trial](../../sophia-operator-security.md#remote-application-over-ssh)
used a fresh application Session, the external WM, two X11 windows and
an independent SSH client and relay on private socket pairs. The host
network and devices were unavailable. The approval monitor matched the
exact retired lines for enrollment and for remote access during the next
lock. The disposable owner required a fresh SSH transport, a signature
bound to that transport and lock, a correlated test response through
Factotum and PAM and a retired activity line on four simulated heads.

The C and Rust peers each found the initial paint over 9P. Each received
six Applied results for a key pair, scroll and drag. The application
checked the seven corresponding X events in focused window B, including
the scroll button pair. Its repaint placed different marks at the press
and release. The peers verified those pixels on the new background.
The Session log recorded synthetic origin and grant 1 without typed
content. No console frame or lock credential went to either reader.

After the workload each run cut SSH with the relay still alive and
two retained stream copies. Session ended the holder, closed the
streams and left all four simulated heads covered. The Rust peer also
passed an explicit stop and an ordinary local desktop run. All four
Sessions reported clean health, drained the layout and revoked their
namespaces.

Evidence on crunch is under `~/.local/state/t331/t364-offscreen.tKrUJjnW`.
`installed.log`, `final-installed.sha256`, `final-source-diff.sha256` and
`build2.log` identify the runs and focused build. The external fixture
is in `ssh/`. Rebuild with `GOPROXY=off CGO_ENABLED=0 go build -buildvcs=false`
using the cached Go modules. The PAM policy supplied success, the
launcher supplied owner decisions and the separate console simulated
scanout. This run does not qualify physical privacy, real human
verification or personal login.

## Direct agent handoff on crunch, 2026-12-21

The [protected signer](../../../crates/sophia-session/tests/support/operator_remote_agent.rs)
replaced the sleeper in the [holder trial](../../../crates/sophia-session/tests/support/operator_remote.rs).
It generated its own temporary key in a supervised namespace, signed
enrollment and reconstructed the paired statements for two separate
remote attempts. Session verified the launch socket and sent only the
frame stream directly to the signer. The relay received no streams.

The signer ran the C reader for the first grant and the Rust reader
for the second. Both reported the expected pixels from the separate
CPU composition. The signer retained each socket and checked EOF
after human relay loss and launch withdrawal respectively. Both losses
occurred between pumps in a single service turn.

Evidence on crunch is in `~/.local/state/t331/t364-handoff.AI7COEM6/first.log`.
This device-hidden Session library run used fixture human credentials,
transport observations, PAM outcomes and display completions. It does
not demonstrate an installed remote session or physical privacy.

## Dependent agent on crunch, 2026-12-21

The [holder trial](../../../crates/sophia-session/tests/support/operator_remote.rs)
selected a frames-only agent under an input and frames ceiling. The
owner review named the launch and showed the narrower scope. The human
challenge required both statements. After PAM, Factotum refused the
human key in place of the agent's. With both proofs the lock line
named agent 19 and the owner received only a frame socket.

The owner first serviced the grant, then dropped the human relay or
revoked the protected registration within that same turn. Both cases
refused the next pump before another owner observation and closed the
socket. The console stayed locked.

Evidence on crunch is in `~/.local/state/t331/t364-dependent.mUw6gkRA/final.log`.
The protected process was a supervised sleeper. The harness held the
test keys, supplied the SSH observations and retained the socket.
This checks the [dependent authorization](../../sophia-operator-security.md#dependent-agent)
and custody path. The [later handoff](#direct-agent-handoff-on-crunch-2026-12-21)
adds a signer and readers inside the launch.

## Locked activity on crunch, 2026-12-21

The [remote activity trial](../../sophia-operator-security.md#remote-activity-under-lock)
now uses the compositor's lock coverage for two outputs with two heads
each. The fixture supplies device completion. The owner waits for every
head to retire the fill and advances the physical lock reducer. During
activity repaint, withholding one mirror still proved the lock while
preventing an activity receipt. Once that mirror completed, the exact
line and lock owner qualified the attempt for a single handoff.

The [peer check](../../../crates/sophia-session/tests/support/window_driver.rs)
paired a C input client with a Rust frame reader, then reversed them.
Each input peer required refusal of synthetic Pause, full writes and
two Applied results. A separate X11 connection with two windows checked
the key events and resulting text on its focused window. The reader
found the expected patch in a separate CPU composition. The test
supplied that paint independently of the X11 application. This does
not establish that the reader saw a repaint caused by the input.

The owner retained copies of both sockets. Relay loss, indicator removal,
changed head count, a local authentication attempt and supplied Pause
each refused the next service turn, closed both copies and left the
console locked. Pause consumed both key transitions while a motion
remained available for the lock. Restoring previous observations
could not resume work.

Evidence on crunch is in `~/.local/state/t331/t364-locked.rsgE5GRG/final.log`.
The relay observations, owner decision, PAM outcomes and hardware events
were supplied. No installed remote client, personal login, dependent
agent or physical device participated.

## Remote verification on crunch, 2026-12-21

The [private gate](../../sophia-operator-security.md#remote-verification-while-locked)
keeps SSHSIG verification on the seat's Factotum connection. A fresh
dedicated Factotum client owns the human verification. Its response
cannot enter the local unlock queue. The owner consumes one approval
for the next lock. The ordinary admission path remains closed.

On crunch, `~/.local/state/t331/t364-holder.tQOYIqeZ/review.log` records
the two [holder tests](../../../crates/sophia-session/tests/support/operator_remote.rs)
and strict library Clippy for Session. The test namespace hid devices
and external networks. An enrolled agent failed before the PAM handshake.
Replacing the review with identical text broke continuity. An ordinary
signature, wrong response binding and PAM refusal each failed. Cover
loss during PAM ended the attempt. After success, disconnecting the
relay, changing the head count or starting and failing a local unlock
ended the holder. Restoring previous observations never revived it.
The console stayed locked.

The test supplied relay identity, lock coverage and the owner decision.
It exercised compositor review on simulated heads, Factotum's 9P service
and the actual PAM helper with private permit and deny modules.
These modules supply outcomes without verifying a person's identity.
No real account, password, physical display or installed remote relay
participated. That check ended before issuing a remote stream.
The later [locked activity check](#locked-activity-on-crunch-2026-12-21)
exercises the handoff.

## Desktop input without frames on crunch, 2026-12-21

The [installed input trial](../../sophia-operator-security.md#acting-on-a-disposable-desktop)
now issues one input socket and no frame socket. Neither peer needs a
pixel header or a harness-supplied scene number. The [input file](../../sophia-desktop-files.md#input)
exposes up to eight triples for ordinary completed projections. This
discloses the output count and changes in scene epoch. The owner clears
the list on topology change and rechecks every request at commit.

On crunch, `~/.local/state/t331/t364-input.H9bWvvwS/final.log` records
the device-hidden checks and the temporary installation. Each C and
Rust peer ran before and after Session replacement with Hagia and one
headless CPU output. Each fresh approval had input true and frames
false. The peer required Pause refusal and full writes followed by two
Applied results. The confined X11 application checked both key events
and the expected text on focused window B. No typed content was logged.
Session stopped the stream and reported clean shutdown each round.
The combined drag interruption and frame-only checks also passed.

The six Session desktop tests include both peers checking two output
slots in the harness. The 22 launcher checks in `python.log` include
refusal of added frame access at each review stage. The multi-output
projections are supplied. These runs establish neither physical input
nor privacy on physical displays. The personal desktop stays disabled.

## Native window binding on crunch, 2026-12-21

The [application authority](../../../crates/sophia-9p-authority/src/surface/frontend.rs)
now translates creation, configuration and focus into surface records
and acknowledgements. The [Session adapter](../../../crates/sophia-session/tests/support/operator_desktop_native.rs)
retains the supervised launch, admission lease, ID allocation and routing.
The application connection uses the same admission epochs as the
ordinary root. The private frontend takes its target from the live
admission and the surface it created. It checks frontend focus and the
owner's scene at binding and commit. A change of focus after binding
ends eligibility even if the original window regains focus.

Only the signed window grant can use this binding. The driver refuses
namespace-wide access, a second holder and attempts to commit through
the ordinary mailbox. This remains the two-slot solid-fill role.
There is no new listener, public application API or permission to drive
the personal desktop.

On crunch, `~/.local/state/t331/t364-frontend.xjNxVGAO/frontend-build.log`
records strict library Clippy for Session and the application authority,
22 unit tests and 29 served-root tests. These include refusal of a
second holder, a mismatched admission and a generic commit, and loss
on version reset. The installed run in `frontend-installed.log` completed
eight rounds with clean health and cleanup. Each SDK driver edited the
other language's witness before and after restart. Supplied Pause
stopped a held key and a drag with only the owed release delivered.
The C recipient checked read-only access and the Rust recipient checked
activation against the Rust toggle witness. These were separate grants.
The run rebuilt the trial host and C probes and reused warm clients.
`final-installed.sha256` identifies the programs and
`final-source-diff.sha256` the code patch against `d25914b6c`.
Neither hardware nor an installed personal login was involved.

## Native delivery at commit on crunch, 2026-12-21

The [native frontend](../../../crates/sophia-session/tests/support/operator_desktop_native.rs)
previously consumed a mailbox after the driver had recorded delivery.
It now supplies its current client admission and surface to
[`commit_native`](../../../crates/sophia-9p-authority/src/driver/delivery.rs).
The owner checks the exact signed window and target and enqueues the
application event under the grant. A busy destination cannot establish
a hold. An earlier physical edge or cleanup release drains first.
Another source holding the same key contributes no duplicate press.

The [startup switch](../../../crates/sophia-session/src/live_session/x_frontend/xtest.rs)
now selects the same namespace generation and seat budget as the driver
when both adapters exist. A Session test used that selection to fill
the shared capacity, close the namespace with a request queued and
require fresh admission on reopen. It also checked the X-only lifetime
and refused a mismatched seat. The installed trial still forbids XTEST.

On crunch, `~/.local/state/t331/t364-native.d1N2VpSi` holds
`delivery.log` for the switch test and `final.log` for strict library
Clippy and 17 driver tests. The latter include a busy frontend, a
substituted client and overlapping physical and synthetic holds.
`final-installed.log` records seven clean disposable rounds. The C
driver edited the Rust native witness and the Rust driver edited the C
witness before and after restart. Both applications independently
checked three characters, a click and a drag. Supplied Pause stopped
a held key in the first pairing and a drag in the second. The Rust
driver also edited the X11 witness with XTEST absent.

Only the trial host and C witnesses were rebuilt for the installation.
`final-installed.sha256` identifies the programs and
`final-source-diff.sha256` the code patch against `57fa4bcd2`.
The application still uses the private two-window fixture. No hardware
input, general native frontend or personal desktop was exercised.

## Assistant supervisor on crunch, 2026-12-21

The [manager helper](../../sophia-operator-security.md#supervising-the-assistant-key)
starts the signer before the trusted manager hides the protected
directories. A local Bubblewrap check using an empty directory showed
that `--ro-bind-fd` failed after an outer namespace hid the path.

The first login in `manager::button_executables` now runs the supervisor's
signer sandbox, creation packets, readiness check and child waits. The
second login resumes using the independent sender to disconnect while
a command is pending. Both completed. Strict Session library and launcher
Clippy and this process test passed in
`~/.local/state/t331/t364-login.mywTVJIF/supervisor.log`.

The fixture supplies executable paths and a test launcher command inside
a disposable root. It skips production executable path checks and uses a
test seat. It does not exercise the manager's PAM or mount transition,
supervisor modes 2 and 3, or a physical keyboard and display.

## Local Assistant invocation on crunch, 2026-12-21

The [Assistant key](../../sophia-operator-security.md#assistant-key)
uses the existing local input path and the keyboard selected at startup.
The protected profile set a ten-second lease. The manager sent no
instructions after startup. The [disposable seat](../../../crates/sophia-session/tests/support/operator_registered.rs)
supplied input, presentation and the WM catalog. A short tap produced
no request. A second keyboard kept normal routing. Enrollment required
separate confirmation. A fresh key hold then invoked the Assistant
with standing consent. After interruption, Pause while idle withdrew
that consent. The next invocation required F12. Restart with a changed
catalog required separate confirmations for catalog and access.
Manager loss prevented a pending 9P command from committing.

In `~/.local/state/t331/t364-login.mywTVJIF`, `button-final.log`
records strict Session library and login launcher Clippy followed by
a Cargo filter error. The corrected run in `button-tests.log` passed
both manager modes with the standalone signer and requester. These
checks used a substitute for the native login command. They establish
neither physical input and display custody nor a working PAM integration.
The installed desktop remains unchanged.

## Private login launcher on crunch, 2026-12-21

The [private manager entry](../../sophia-operator-security.md#private-login-manager-entry)
connects an authenticated manager to the [registered Assistant](#registered-assistant-startup-on-crunch-2026-12-21).
It requires a root parent, preopened files and an isolated signer. It
checks the login before opening the checkpoint. In the default mode
the manager sends each instruction. The launcher watches its parent's
pidfd and the private socket while the presenter waits for owner input.

The [process test](../../../crates/sophia-session/tests/support/operator_manager.rs)
used separate manager and launcher processes in a disposable namespace.
It sent the profile, roots, keyboard handle, signer control and selection
over the real packet path. The test substituted a seat command for the
native login command. It supplied the display, keyboard and WM catalog.
It exercised creation, enrollment, a standing invocation, withdrawal,
refusal of the stale invocation, one-time authorization and restart.
After restart a stale catalog produced no statement. Fresh catalog
approval and a separate one-time request succeeded. The manager then
closed its channel with a command pending. Session stopped showing the
grant, refused the claim and closed the requester's 9P stream. Both
launches ended with clean checkpoints.

Evidence in `~/.local/state/t331/t364-login.mywTVJIF` includes
`manager-process.log` for the first run and `manager-loss.log` for the
disconnect. `manager-binary.log` records strict library and launcher
Clippy, the build with only the `assistant-login` feature requested and
refusal under the ordinary UID. The executable also refused startup
without a registered login or with mismatched modes in a namespace
without the system bus. Neither trial created policy or receipt files.
See `manager-denial.py` and `manager-denial.log`.

The installed greeter still lacks the privileged manager call and a
trusted source of invocation intent. No real PAM login, physical input,
visible indicator, mode 3 selection or separate pidfd loss with a surviving
manager socket copy was exercised. Keep the entry disabled.

## Registered Assistant startup on crunch, 2026-12-21

The [private Session entry](../../../crates/sophia-cli/src/assistant_session.rs)
accepts the [launcher handoff](../../sophia-operator-security.md#registered-assistant-startup)
under the login account. It has no public listener. The
[native host](../../../crates/sophia-session/src/live_session/assistant.rs)
requires a trusted display and keyboard and refuses XTEST and host
administration. Startup reserves a stable confined namespace before
optional roles. Both launcher and Session verify the program against
the registration. A new instruction goes to the signer and Session
on separate private channels. The requester has neither channel.

The [process test](../../../crates/sophia-session/tests/support/operator_registered.rs)
started the standalone signer and [requester](../../../crates/sophia-session/examples/assistant_requester.rs)
in separate Bubblewrap domains. It supplied the keyboard, display and
catalog. It called the host's connection and service code with a real
Factotum fixture. The first enrollment requested standing consent for
one focus command. Stop ended access before Session claimed the command.
The requester retained a copy and saw the peer close. The next invocation
in that Session required a new proof and a supplied one-time approval.
The previous signer refused that proof because it still expected standing
consent. The correction permits only a reduction to ask each time.

Restart restored the reduction. The old catalog could not start a grant.
Explicit reapproval advanced the catalog from 5 to 6. A fresh admission
again required a local gesture. Losing the WM before command claim ended
the stream and left the seat available to save a clean checkpoint.
These checks establish interruption before dispatch. They do not show
an application effect.

Evidence on crunch is in `~/.local/state/t331/t364-registered.IptQukFi`.
`standing-before.log` records the failure. `registered-after.log` records
the correction and both standalone process tests. In `independent.log`
all 25 signer cases and four independent consent cases passed. OpenSSH
verified the fresh signatures. Changing the lease or returning to
standing produced no proof. `host-check.log` records 50 admission tests
passed, 24 ignored, two separately run SSH tests, formatting, strict
Clippy, layout and the native Session library check. The personal entry
refused a headless configuration.

The installed trials used C SDK `b225327835fb280b12e2201f37c8492702e2434f`
and Rust SDK `2e5655c90aca064a255d47b502c7823a157a0f46`. Both peer
builds and their checks are in `sdk-check.log`. An old Rust executable
hash stopped the first preflight. The rebuilt peers matched their new
build records before and after 19 trials. In `host-installed-final.log`
all 36 rounds, including 17 restarts, reported clean shutdown and cleanup.
Both SDKs verified focus locally and through the test SSH relay.
Eight edits reached the intended X11 or native application. The review
flagged none of 250 records. See `host-summary.log`. The final source
comparison reported a changed Cargo manifest. All 97 recorded files
matched after accounting for the added private Session binary declaration.
The installed trial did not use that executable.

The workspace run in `host-workspace.log` stopped on one Session
failure. The Assistant had used the default Bubblewrap. Session now
forwards the configured executable to both hosts. The original separate
Session binary also lacked the metadata broker and GPU observer that
Session starts through its own executable. The protected entry moved
into the native CLI so the same binary can serve both roles.
After the correction all four Bubblewrap configuration tests passed.
The registered process test passed again. The CLI refused null input,
a closed pair and an unprivileged stream. Both helper commands reached
their own missing-input checks on that same binary. See
`entry-correction.log` and `entry-helpers.log`. The workspace suite
and installed trials were not repeated after this correction.

The [login parent](../../../crates/sophia-session/src/operator/admission/checkpoint/login.rs)
now connects the custodian, presenter and signer for one registered
Assistant. The process test uses its startup, enrollment and invocation
methods on both sides of restart. It substitutes a test seat command
for the native child and runs both processes as namespace root.
Strict Session library Clippy and the focused process test passed.
See `~/.local/state/t331/t364-login.mywTVJIF/login3.log`.

In a separate disposable namespace, UID 0 created the handoff pair
and UID 1 ran the existing native CLI. Argument validation accepted
the complete handoff and refused a missing keyboard descriptor.
Starting without a seat failed. None returned a receipt. A separate
UID 1 probe could poll a pidfd for the root peer and lock and write
the passed policy descriptor while direct path access failed. See
`login-uid.py` and `login-uid.log` in the same directory.

The parent and native Session now check [the caller's login](../../../crates/sophia-session/src/live_session/login.rs)
through the host system bus. On crunch the calling process and the
greeter have different login1 sessions. The caller has no seat and the
greeter has class `greeter`. Neither qualifies. With devices hidden,
strict Session library Clippy and six login tests passed in `account.log`.
The personal case used supplied observations for the active owner and
refusals. The earlier UID handoff check stopped before this admission.

The installed desktop starts from a user script after greetd switches
accounts. A privileged manager still needs to call the parent from the
registered PAM session with independent protected directories, registration,
keyboard and intent. No test here ran that full login, proved physical
visibility or takeover, or enabled remote-only control.

The development worker in `tools/development_seat/worker.py` opens a
PAM session as root, but requires a dedicated seat without a VT. It cannot
supply the personal login. See `pam-caller.txt` in the same evidence directory.

The presenter can still expect standing consent just after a local stop.
Previously a stale invocation reached the requester before the presenter
learned of the reduction. A refusal there could leave the requester waiting
for a stream. The parent now marks standing invocations on the private
Session channel. Session discards them before proof when consent is gone.
In `withdraw.log` the registered process test issued one after stop. It
returned no statement. A separate one-time approval still took attempt 3,
and restart restored ask each time. The signer and requester executables
were unchanged. Strict Session library Clippy passed.

## Protected signer control on crunch, 2026-12-21

The [launcher](../../../crates/sophia-session/src/operator/admission/checkpoint/control.rs)
now binds an isolated signer to the independently selected agent,
key, launch registration and rights. On restart it uses the committed
record for that registration. The [standalone process](../../../crates/sophia-session/src/bin/assistant_signer.rs)
no longer needs a fixture identity, catalog, lease, consent or script
of future operations. Its [private channel](../../sophia-operator-security.md#launcher-control-of-the-signer)
carries the registration, startup facts, instructions and results.
Only Session gets the separate proof stream.

The [three-Session test](../../../crates/sophia-session/tests/support/operator_presenter_local.rs)
ran with the library in a separate process and with the standalone
executable in a nested Bubblewrap domain. The first request differed
from the chosen command. The signer now refuses it before the presenter
gets a question. The earlier test below reached the presenter because
its signer used a fixed policy. The second and third Sessions retained
the fresh proof after unlock, withdrawal on a supplied Pause, checkpoint
restart and catalog reapproval checks. The launcher served the owner
review before collecting each enrollment result. Admission proof alone
could not issue a grant.

The [control checks](../../../crates/sophia-session/tests/support/operator_signer_control.rs)
used a private tmpfs. They refused another launch registration, a stream
in place of a packet socket, the wrong signer's key, an instruction
before startup, repeated startup, admission before enrollment and
overlapping instructions. A collection timeout preserved the pending
instruction. Its idle expiry allowed a fresh choice. Keeping a duplicate
of the launcher's socket originally left the signer waiting after the
controller dropped. Explicit shutdown now wakes it even with the
duplicate and the proof channel still open.

On crunch, `~/.local/state/t331/t364-console-r1Gyq1qc/coordinator-controls2.log`
records the passing storage and control checks and the independent
signer executable test. `coordinator-duplicate-control.log` records
the earlier timeout. The first process run also exposed a conversion
of an unnamed socket address to an empty pathname. The check now
uses the address family and length reported by the kernel.

An independent Python peer drove the executable with a temporary
Ed25519 key. OpenSSH verified enrollment and admission and refused each
proof with a changed message or the other namespace. The peer requested
a proof within 1.5 seconds and withheld approval until half a second
after that window closed. Enrollment still completed. Admission needed
a new instruction and repeating its attempt ended the signer.
`independent-signer1.log` records all 15 cases.

`independent-signer-edge2.log` records ten more checks. The signer
refused a writable store, an extra argument, descriptor transfers on
either channel, a partial request past its deadline, a truncated or
mismatched acknowledgment and a different lease. Losing control during
a partial request or while waiting for review ended the signer. The first
peer run treated a reset with unread request bytes as a harness error.
The corrected check requires a failed process, silence and either EOF or
reset without any reply bytes. `independent-signer.sha256` and
`independent-signer-edge.sha256` identify the peers and executable.

The [presenter](../../../crates/sophia-session/src/operator/admission/presenter.rs)
now reconstructs local admission from the protected channel, policy,
credential and lease. The caller chooses whether to invoke standing
consent. The [wire test](../../../crates/sophia-session/tests/support/operator_presenter_wire.rs)
checked explicit declines for a changed launch, credential, command,
lease or consent and for an SSH channel. The three-Session test now
holds the verified catalog question until the two-second signing
window closes. The later decision and gesture succeeded.

`coordinator-workspace.log` records the passing offline workspace
check before that presenter change. With the change,
`coordinator-focused2.log` records formatting, 47 passing admission
tests, 21 ignored entries, strict Clippy on Session, backend and
Factotum, layout and the native Session library build.
`coordinator-controls3.log` records the separate executable test and
all 25 peer cases on the build with only `assistant-signer` enabled.
`coordinator-binary.sha256` and `coordinator-binary-edge.sha256`
identify that executable and the scripts.

The separate [disposable installation](#installed-trial-on-crunch-2026-12-20)
repeated all 19 invocations with C and Rust peers. All 36 rounds,
including 17 restarts, reported clean health, stop and cleanup.
The eight focus checks ran locally and through the SSH test relay.
The eight editing checks verified the edit, click and drag in the
intended application. Other rounds covered interruption, display
replacement and suspend with supplied device facts, frame reads,
launch and the opt-in toggle. See `coordinator-installed.log`,
`coordinator-counts.txt` and `coordinator-focus.txt`. The log review
passed 24 controls and flagged none of the 250 trial records in
`coordinator-log-review.txt`. This installation used disposable policy
and preceded the change to handling stale presenter decisions.

A caller that invoked standing consent after withdrawal originally
lost the entire console. `coordinator-decline-control.log` records
the failing test. The local presenter now validates the decision
before sending any approval. The same test saw a decline, then a
one-time approval and activity acknowledgment on the same console.
The generic `confirm` path still closes on a conflicting decision.

After this correction `coordinator-focused3.log` records 48 passing
admission tests and 21 ignored entries, formatting, strict Clippy,
layout and the native Session library check. The standalone process
test and all 25 independent signer cases passed again in
`coordinator-final-controls.log`. The subsequent SSH fixture build
failed to read version control metadata outside a repository.
With Go version control stamping off, both independent SSH tests
passed offline in `coordinator-final-ssh.log`. The relay test confirmed
command refusal before relay exit.

The policy and receipt roots, launch mapping, keyboard and presentation
remain test inputs. No installed personal login uses this launcher.
The trial exercises signer supervision and control ordering. It cannot
establish that a person chose a command or saw an indicator.

## Personal proof exchange on crunch, 2026-12-21

Session now owns the [nonblocking exchange](../../sophia-operator-security.md#proof-exchange-on-the-owner-loop)
instead of relying on a test thread. The
[registration](../../../crates/sophia-session/src/launch_authentication/custody.rs)
keeps the supervisor's client PID for the private rendezvous check.
Session compares it with the connector while the launch is still live.
Session forwards Factotum's nonce only to the signer. Admission returns
the signer link after Factotum verification. Enrollment holds the link
through the owner decision. The signer accepts a new credential only
on a positive reply for that attempt.

The [process test](../../../crates/sophia-session/tests/support/operator_presenter_local.rs)
used three Sessions and the same protected test key. The first signer
received a decline after the presenter found a different command.
The second learned the catalog generation from Session while keeping
its own approved command. The launcher explicitly selected standing
consent. Enrollment required a supplied review gesture. The fixture
then locked the seat, tried admission while locked and unlocked.
The locked request failed. No grant appeared at unlock. A fresh proof
at the higher epoch and a standing invocation on the trusted console
let the agent read its catalog without another gesture. The input
handler consumed both supplied Pause events. The stream closed and
the committed policy required approval on every invocation.

In the third Session the restored agent proved possession again and
needed a new gesture on attempt 4. Changing the catalog generation
from 5 to 6 then closed its stream. The old approval failed.
A new enrollment on attempt 5
preserved the command and key expiry and required confirmation.
Attempt 6 needed another proof and approval. The agent read the
new catalog before stop. The launcher reopened the committed policy
and checked credential 5 and the exact new scope.

The [fragmented reply test](../../../crates/sophia-session/tests/support/operator_exchange.rs)
used a real supervised requester and a controlled signer socket.
Session rejected another process's socket and a direct proof. A
cancellation before dispatch left the link available. Eight turns
passed with only half a length field. Stop, lock followed by unlock,
catalog change and creator exit each prevented a queued answer from
reaching review. The test also refused a different digest, zero and
oversized lengths, trailing data and invalid armor. A valid answer
reached review and stop returned a decline for the right attempt.
Simply closing the local descriptor originally left the signer waiting
on a retained copy. Explicit shutdown fixed that failure.

The [signer checks](../../../crates/sophia-session/tests/support/operator_signer_storage.rs)
and [presenter checks](../../../crates/sophia-session/tests/support/operator_presenter_wire.rs)
covered reduced consent, changed commands, expiry and inspection.
The signer retained the old credential after a decline, refused an
answer for another attempt and accepted an inspection generation
change without changing the inspection permission. An idle receive
timeout allowed another call. A partial request ended the channel.

The [separate launch test](../../../crates/sophia-session/tests/support/operator_signer.rs)
used one executable in two protection domains. Both saw the same
service generation. Reader could discover only `focus next`. Writer
could also discover `focus previous`. Each checked its own command
list over 9P and observed the end of its stream. After Writer's removal
and restart, its launch could neither request Reader's grant nor
authenticate or enroll as Writer. Reader proved possession again and
saw only its original command. Both this test and the
[replay test](../../../crates/sophia-session/tests/support/operator_restart.rs)
checked that their network namespaces contained only loopback.
The authorization path has no external account input. The tests used
no vendor service and changed no external account.

On crunch, `~/.local/state/t331/t364-console-r1Gyq1qc/exchange-workspace.log`
records a passing device-hidden `cargo xtask check` for the owner
loop changes. The recorded code hashes matched at completion. The
standing consent, distinct scope and network assertions followed that
run. With those test changes, `exchange-focused.log` records 46 admission
tests passed with 20 ignored entries including child helpers invoked
by parent tests. Strict Clippy for Session, Factotum and the live
backend, workspace formatting, layout and the native Session library
check passed. Both optional SSH tests passed separately in
`exchange-ssh-check.log` with temporary offline builds of the
independent peers. One observed command refusal before relay exit.

The fresh disposable installation used the C and Rust SDK observation
peers directly and through the SSH test relay. Each peer discovered
and invoked `focus-column-prev` and checked the inspection snapshots
before and after Session replacement. The independent X11 witness
verified `A B A` in each of eight rounds. In both SSH runs transport
loss ended access with two streams retained. `exchange-focus.txt`
records these four pairs. `exchange-focus.sha256` identifies the peers.

`exchange-installed.log` records 22 passing runner tests and 36 clean
rounds across 19 invocations, including 17 replacements. The eight
editing rounds each confirmed the edit, click and drag in the intended
application. The other checks covered the toggle, launch, desktop
input and frame reads, interrupted holds and supplied display loss.
All rounds reported clean health, stop and cleanup. See
`exchange-counts.txt` for the counts and `exchange-install-programs.sha256`
for the temporary installation. The log review passed 24 controls
and flagged none of the 250 operator records in `exchange-log-review.txt`.
These installed checks still use disposable policy. The personal
signer ran only in the separate process tests.

These tests supply the keyboard, lock verdict, display receipts,
catalog and timing of signer calls. The [normal Session entry](../../../crates/sophia-session/src/live_session/run.rs)
passes no operator host. A personal host would require native scanout
and a match for the selected keyboard in the input worker's inventory.
The [installed trial](../../../crates/sophia-session/tests/support/operator_desktop.rs)
refuses native scanout and physical input. Its headless display cannot
qualify a personal review.

The personal launcher still needs to own the policy and receipt roots,
choose the keyboard and bind each launch registration to its protected
agent. It must coordinate the presenter and each isolated signer before
Session can deliver approved streams. Keep signer keys, enrollment
selections and receipts outside Session and its applications. An
interrupted partial exchange requires a fresh startup channel. Keep
personal control disabled.

## XTEST discovery on crunch, 2026-12-21

The [X11 witness](../../../tools/probes/operator_window.c) now asks for
XTEST by name and lists the extensions on the same connection. It must
get an absent answer and a nonempty list without XTEST. The
[checker](../../../tools/check_operator_desktop.py) requires one exact
record per X11 window round before Session health, cleanup and commit.
Two records in one round cannot cover a missing check after restart.
The probe uses only Xlib and sends no synthetic input of its own.

See `~/.local/state/t331/t364-console-r1Gyq1qc/` on crunch.
`xtest-control.log` records the isolated Xvfb control. The same discovery
function rejected a server offering XTEST and accepted one with XTEST
disabled. The Xvfb socket directory was private to the test. The 22
Python checks passed. In `xtest-registration.log` the existing
[registration check](../../../crates/sophia-session/tests/support/xtest_acceptance/groups.rs)
passed separately on a private Session service. Admitted and ordinary
connections saw different discovery answers. The ordinary connection
received BadAccess on the four XTEST requests. All three actors exited.

In `separate-xtest.log` the [selection exercise](../../validation.md#xtest-selection-between-real-clients)
passed in another headless Session with XTEST explicitly admitted.
Two xterms produced one selection owner change, two conversions and
four injected button events. The blank row, missing admission and
missing paste controls all failed as required. These checks do not
exercise two concurrent grants on the installed desktop.

The installed run used the revised C and Python checks. See
`signer-installed.log`, `signer-counts.txt`, `signer-code.sha256`
and `signer-install-programs.sha256`. The launcher passed 22 unit tests.
All 19 invocations passed, including 17 restarts. Each of the 36 rounds
reported stop, clean health, clean teardown with the namespace revoked
and a committed checkpoint. All seven X11 window rounds reported XTEST
absent. Both SDK drivers edited B in both X11 and native applications,
then did so again after restart. Each of those eight rounds had 11
applied events and an independent application report of three characters,
one click and one drag. Six more window rounds stopped during a held
key or drag, including supplied output replacement and suspend.

Both SDKs observed focus over local and private SSH transports. Each
lost both retained streams on disconnect. The remaining rounds checked
desktop input, interruption during a drag, frame reads, a confined launch
and reading or activating one toggle. The disposable trial uses its
own test agent and no personal signer channels. It cannot qualify a
personal login, real display changes or physical input.

`signer-log-review.txt` records the [pattern check](#request-expiry-and-log-review-on-crunch-2026-12-21)
over the installed run, the focused admission run and both Sophia XTEST
logs. All 24 controls passed. None of the 250 trial records triggered
a flag. This check covers only the listed patterns and files.

## Isolated Assistant signer on crunch, 2026-12-21

The [personal launcher test](../../../crates/sophia-session/tests/support/operator_presenter_local.rs)
now runs the agent, Session and [signer](../../../crates/sophia-session/tests/support/operator_signer_process.rs)
in separate processes. A provisioning process generated one Ed25519
identity. Each of three replacement signers opened that file read-only
on the launcher's private tmpfs and created its own stream pair.
Neither the agent nor Session had the key directory in its temporary
filesystem. The signer could see neither selection nor policy directory.
The presenter supplied startup facts over a separate inherited stream.
The [worker](../../sophia-operator-security.md#isolated-assistant-signer)
compared the agent's requested digest with Session's challenge. The
signer reconstructed its own intent and Factotum verified the result.

The first review failed on a different owner selection. The second
Session enrolled the same public key and issued a separate command
grant. Stop ended the stream. The third opened the committed policy.
It required fresh proof and approval before the agent could read its
catalog again. The test still supplies the registration, fixed catalog,
credential generation, local gestures and presentation receipts.
The store disappears on launcher exit. This gives no evidence of a
durable login deployment, physical confirmation or protection against
an unconfined process with access to the store.

The [storage checks](../../../crates/sophia-session/tests/support/operator_signer_storage.rs)
covered exclusive creation, reopening, malformed keys, file permissions,
links and refusal to replace an existing identity. After a valid admission,
replaying its attempt or changing the launch, epoch, catalog, inspection,
lease, action or purpose ended that channel. The [handoff checks](../../../crates/sophia-session/tests/support/operator_handoff.rs)
covered missing and excess channels, duplicate assignments and wrong
endpoint types. The [exchange checks](../../../crates/sophia-session/tests/support/operator_exchange.rs)
now cover digest disagreement and creator exit with the stream still
open. A pidfd checks the creator's lifetime. The
launcher must still prevent copying the open endpoint.

On crunch, `~/.local/state/t331/t364-console-r1Gyq1qc/signer-focused-final.log`
records 46 admission tests passed and 19 ignored entries including
child helpers run by parent tests. Strict Clippy for Session, the live
backend and Factotum passed, as did workspace formatting, layout and
the native Session library check without the optional signer.
`signer-workspace.log` records a successful device-hidden
`cargo xtask check`. The code hashes in `signer-workspace.sha256`
matched after the run. The X11 discovery check changed the C witness
and Python tools after that run.

This earlier run used a blocking worker with fixed generations.
The [later owner loop](#personal-proof-exchange-on-crunch-2026-12-21)
replaced that worker and exercised new proofs after unlock and
catalog replacement.

## Protected Assistant selection on crunch, 2026-12-21

The [launcher](../../../crates/sophia-session/src/operator/admission/checkpoint/selection.rs)
reads [one protected selection](../../sophia-operator-security.md#choosing-a-local-assistant)
per new local Assistant. The input names the public key, expiry, agent,
launch registration, commands, inspection permission and consent.
The presenter learns the catalog and inspection generations only from
the protected review. Session changes these numbers as services restart.
The launcher cannot authorize a command absent from its own selection.

The [selection checks](../../../crates/sophia-session/tests/support/operator_selection.rs)
used a private tmpfs and a single UID mapped to namespace root. They
covered wrong scopes, malformed files, the 4,096-byte limit, OpenSSH
key syntax, invalid commands, the consent default and inspection alone.
A writable descriptor, extra link, wrong mode and non-regular file all
failed. Two distinct selections could coexist. Reusing an agent number,
public key or launch tuple failed independently. This namespace cannot
exercise another file owner's UID. A list of 15 commands of 124 bytes
each passed the selection check. A sixteenth command or one more byte
in a name failed. The actual display must still fit the review.

In the [console test](../../../crates/sophia-session/tests/support/operator_presenter_wire.rs)
the launcher handed both selections to one presenter. It refused an
admission presented for enrollment, then accepted the second agent
first. It declined a different command from the first agent and a
request from an unknown agent. The first agent could still enroll.
A repeat from the second agent failed. These are constructed console
records. The test checked the individual replies and their receipts.

In the original [launcher case](../../../crates/sophia-session/tests/support/operator_presenter_local.rs)
the launcher selected a different focus action from the one the agent
signed. Factotum verified possession and the test supplied the local
gesture. The presenter refused the mismatched selection and Session
saved no enrollment. The replacement Session restored the attempt
counter at one and enrolled the agent on attempt two with matching
intent. The agent received one command, saw the stream end on stop
and exited before launch
revocation. After commit, selecting the same enrollment again failed.
The owner could still read the policy under the approved source.

A third Session opened the checkpoint without a selection. It had
a new seat, no outstanding review and no active grant. The presenter
used the restored credential and launch registration. A newly launched
signer proved the same key again. One fresh approval allowed the agent
to read its command catalog until stop. The committed enrollment and
credential generation stayed unchanged. The original fixture supplied
the same key and generation in a new private tmpfs each time.
This checks restoration at a fixed WM catalog generation. It cannot
establish key storage across logins or approval after a catalog change.

The disposable desktop and the personal fixture use the same
[admission turn](../../../crates/sophia-session/src/operator/admission/owner.rs).
The worker handles signer I/O. Session accepts a proof on a later turn
and polls the owner only with a display receipt. The
[stop check](../../../crates/sophia-session/tests/support/operator_owner.rs)
held the challenge through eight turns, stopped the attempt and submitted
a valid late signature. Session refused it. A new attempt ended when
the worker could not take its challenge.

See `~/.local/state/t331/t364-console-r1Gyq1qc/` on crunch.
`selection-workspace.log` records a successful `cargo xtask check`
before routing and the shared admission turn. `route-tests.log` records
40 passing admission cases and strict Clippy after the routing change.
`routing-session.log` covers the shared turn, including a worker that
refused dispatch and malformed principal IDs. Session passed 1,386
library tests with 105 ignored. Factotum passed all 103 tests. Workspace
formatting, layout and strict Clippy for Session, the live backend and
Factotum passed. The third Session added only test code after those
checks and the installed rounds below. The final run in
`resume-final.log` passed 42 admission tests with 17 ignored entries,
including helpers launched by parent tests. Formatting, layout and
strict Clippy passed again.

The rebuilt disposable installation passed 22 Python checks and 32
rounds across 17 invocations, including 15 restarts. See
`routing-installed.log`, `routing-install-programs.sha256` and
`routing-counts.txt` in the same directory. Both SDKs observed focus
over local and private SSH transports. Each lost both retained streams
on disconnect. In four edit rounds the X11 or native witness confirmed
three inserted characters, one click and one drag in B. Six other
window rounds stopped during a held key or drag, including supplied
output replacement and suspend. The trial also checked the opt-in
toggle, confined launch, frame reads, desktop input and interruption.
Every round reported clean health and cleanup, a revoked namespace and
a committed checkpoint. The SSH trials used private socket pairs.

The launcher and signer run in test namespaces.
The file stays outside the child Session's mount view. The signer uses a
fixture seed and the test supplies the keyboard and display. No personal
login integration, independent owner provisioning or hardware acceptance
follows from this run.

## Personal presenter on crunch, 2026-12-21

The [protected console](../../sophia-operator-security.md#local-owner-console)
has a [presenter](../../../crates/sophia-session/src/operator/admission/presenter.rs)
for personal commands and inspection. After keyboard selection Session
announces its new seat, generation and restored attempt counter once.
The presenter takes the actual attempt and lock epoch from the protected
question. Its caller supplies independent intent and a decision.
It checks the complete review against that intent and the activity
question against the same intent with a different receipt. The personal
question includes the statement digest so another transport to the same
host or another generation of the same launch cannot take its place.
An error closes the console. The presenter cannot issue a grant.

The [process test](../../../crates/sophia-session/tests/support/operator_presenter.rs)
ran the presenter in the namespace launcher. A child Session received
the protected checkpoint, owner socket and a directory descriptor.
The two processes constructed their expectations separately. The first
Session enrolled an Assistant. Factotum refused the second proof before
review. The presenter declined the third attempt, then accepted a standing
invocation on the fourth. The client discovered only the selected focus
command and lost access when the owner stopped the principal.

The launcher read the withdrawn standing consent and credential generation
from its committed checkpoint. Another principal or host could not use
that enrollment. On clean replacement the presenter received a different
seat and a last attempt of four. The fifth attempt required fresh proof
and a one-time decision with the supplied gesture. The new receipt
committed and resumed. Changing only the saved attempt counter after
resume prevented the presenter from obtaining policy.

The [wire peer](../../../crates/sophia-session/tests/support/operator_presenter_wire.rs)
constructed the review fields separately. It shares the production
digest, fingerprint and JSON serializer. It checked
the answer at each stage, an inspection-only local launch, refusal of
changed intent, malformed and overlong frames, expiry, timeouts and
reused or changed activity questions. Idle timeout and explicit refusal
preserved the console. A dropped review or second queued question ended
it. The first run wrongly required EOF after closing with unread input.
The corrected checks also accept a reset on refusal and still require
zero answer bytes.

The [local launch test](../../../crates/sophia-session/tests/support/operator_presenter_local.rs)
ran separate launcher, Session and supervised signer processes.
The launcher fixed the policy, public key and launch registration.
Session supplied its launch generation on the private console. Enrollment
and approval had to name the same generation. The signer read a fixed
test key from a read-only private mount, signed both challenges and read
the one-command catalog over its grant. It observed stream loss after
stop and before launch revocation. The saved policy matched only under
the approved audience. The test supplies the seed inside Session's tmpfs,
so it cannot establish independent key custody in production.

These tests supply the keyboard match and events, SSH transport facts,
expected intent and head completions. They do not provide
production confinement, a credential store for the owner, a local
intent source or an installed personal host. The installed disposable
console continues to use its independent Python presenter.

Evidence lives under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`supervised-tests.log` records 38 passing admission cases and strict
Clippy for Session and the live backend. The first Session suite in
`supervised-session.log` had one failure. The issuer isolation child
found no second grant number and its peers timed out. The cause remains
unknown. On the same sources that case passed alone and the suite passed
with four test threads, 1,382 passed and 104 ignored. Formatting and the
layout check passed in `supervised-session-4.log`.

`supervised-installed.log` records 22 checker cases and twelve successful
rounds on the rebuilt disposable installation, six after restart. Both
SDKs exercised local and SSH command and inspection grants, including
transport loss. Each also used a separate combined input and frame
grant against the X11 witness. The application confirmed focus in all
six pairs. The checksums in `supervised-install-programs.sha256` cover
the installed trial programs.

A [cancellation check](../../../crates/sophia-session/tests/support/operator_owner.rs)
then reproduced an outstanding question after Session abandoned review.
Session could start another attempt before the first answer arrived.
A late answer could then prevent further use of the console.
See `question-red.log` for the first failed assertion.
Session now blocks another personal attempt until it can discard one
matching decline. The check splits the reply across two writes. A wrong
receipt or late approval prevents reuse. The 39 admission cases and
strict Clippy passed in `question-tests.log`. The final four-thread
Session run in `question-session.log` passed 1,383 cases with 104
ignored. Formatting and layout passed. The installed rounds above
precede this change. Their disposable console has no late-decline rule.

## Request expiry and log review on crunch, 2026-12-21

In the [independent driver checks](../../../crates/sophia-session/tests/support/window_driver.rs)
the owner applied a press and withheld commit from the release. The
service's two-second deadline settled the second request as expired.
The journal held exactly two synthetic entries for one window and grant.
Both clients exited on the refusal. On disconnect the target received
one cleanup release. Neither the mailbox nor the X socket delivered a
repeat or a pointer event and the sibling received nothing.
See `expiry-tests.log` under `~/.local/state/t331/t364-console-r1Gyq1qc/`
for the C and Rust runs. This checks the service and its peers in a
device-hidden harness.

See `REPORT.txt`, `log_hygiene.py` and `run-02.txt` in the
`automation-controls` subdirectory.
The pattern check covered 224 retained files with names cited here at
the time of review. Of 3,334 trial records, five shared a line with
another writer. The flagged fields came from Session and WM diagnostics.
The search found no key-code fields, typed fixture text, fixture pointer
positions, receipt values or signature armor. Session does log surface
geometry. The checker passed 24 controls. This review cannot detect
arbitrary text under an unrelated field or cover later runs.

## Owner startup on crunch, 2026-12-21

The [launcher](../../../crates/sophia-session/src/operator/admission/checkpoint.rs)
opens a matching child in each of two preopened roots and checks the
[scoped receipt](../../sophia-operator-security.md#policy-checkpoints)
before consuming it. The installed disposable launcher uses fixed test
numbers and fresh roots. Older bare policy digests cannot restore consent.
The [scope test](../../../crates/sophia-session/tests/support/operator_scope.rs)
moved both children together under other owner, authority and desktop
names. Each resume failed. Switching either child to a symlink or
loosening permissions also failed. The test compared names, modes and
file contents after refusal and resumed the original only once. A personal
policy could not be committed to a disposable scope. Root here means
root inside a private user namespace. The two test roots share a tmpfs.
This cannot prove independent storage or detect a joint rollback within
one scope.

The [handoff test](../../../crates/sophia-session/tests/support/operator_admission.rs)
first failed because Session accepted a personal handoff without a
keyboard. Native startup would have refused it later. Now a mismatch in
either direction fails before Session writes to the policy. The
[selection checks](../../../crates/sophia-session/tests/support/operator_review.rs)
send a real directory descriptor and supply the result of the sysfs lookup
and a device inventory. An absent match, an ID outside the inventory,
missing native scanout or another use of a consumed handle failed.
The backend checks the real filesystem type separately. The test
directory cannot qualify as a physical device.

The [input worker](../../../crates/sophia-backend-live/src/input/libinput/threaded.rs)
used to signal readiness before the first read. Udev already reduces
initial announcements while opening. Explicit paths publish their roster
during the first batch, so Session could observe an empty inventory.
The worker now signals after that read and before queue admission.
The [scripted worker](../../../crates/sophia-backend-live/tests/support/libinput_threaded_wake.rs)
checks the read count at readiness, the order of delivered events and
the absence of a success signal on a failed read. Missing information
still refuses operator startup. No physical device timing was measured.

The [owner review](../../../crates/sophia-session/tests/support/operator_owner.rs)
checks the text in a compositor receipt against the private console
request. A standing invocation can proceed without a gesture and now
says so. After withdrawal the notice again requires F12. The inspection
line names the disclosed data and the expiry line gives a whole-minute
upper bound at review alongside the exact timestamp. On the simulated
1024 by 640 outputs the [presentation check](../../../crates/sophia-session/tests/support/operator_presentation.rs)
verified all sixteen commands on a 24-line enrollment notice. A seventeenth
command, a name too long for the label and a valid label too wide for
the viewport each failed at its own limit.

Evidence lives under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
See `handoff-red.log` for the original failure and `startup-join.log`
for 28 passing admission cases and strict Clippy on Session and the
live backend. In `owner-startup-checks.log`, the combined Session filter
passed 36 cases including those admission checks. Seven independent peer
cases, 605 backend cases and 22 launcher checks passed. The filters
left 16 Session and two backend cases ignored. Some ignored entries
are subprocesses run by their parent tests.

`owner-startup-installed.log` records 30 successful rounds, including
14 resumed Sessions. Eight rounds ran the SDK focus and inspection
clients, four over the private SSH test transport. Ten drove individual
windows, four checked toggle access, two launched the confined application,
four drove the desktop and two read frames alone. Both display replacement
during a key hold and simulated suspend during a drag required a fresh
grant after restart. All 30 rounds recorded clean health and cleanup
before checkpoint commit. See `owner-startup-install-programs.sha256`
and `owner-startup-code.sha256` for programs and changed source.
The device-hidden `cargo xtask check` finished successfully and the
source hashes still matched afterward. See `owner-startup-workspace.log`.
One WM fixture child reported a connection reset during the
[deliberate replacement failure](../../../crates/sophia-session/tests/support/policy_transport_selection.rs).
The parent verified supervisor cleanup and passed. Archive verification
provided no new device observations.

The installed login path on crunch still lacks a protected launcher.
At niltempus `c6e44e5`, `tools/installed/sophia-niltempus-desktop-session`
selects the packaged profile and invokes the Hagia wrapper.
`tools/installed/sophia-session` starts the ordinary supervisor and
adapter as the login user. The [Session entry](../../../crates/sophia-session/src/live_session/run.rs)
supplies no operator host. Factotum starts inside Session. A root-owned
executable path alone cannot keep the two roots or assign scope numbers.
See `installed-host-review.txt` for the read-only trace. The next integration
needs a protected process before Session, an independent presenter
that owns the console pair, a trusted keyboard selection and a private
handoff to a command and inspection host. These checks cannot establish
custody of a real keyboard or presenter, human approval, physical
visibility or emergency takeover.

## Indicator display changes on crunch, 2026-12-21

The [installed window check](../../sophia-operator-security.md#single-window-input)
now uses a [mirrored display](../../../crates/sophia-session/tests/support/operator_trial_display.rs)
for review and activity. Each of two simulated outputs has two heads.
The runtime must retire the matching notice on all four. A delayed
last mirror withheld both the initial review and the activity receipt.

With window input pending, the trial owner requested exactly one
change at the next notice check. The operator received no new channel.
The [fixture](../../../crates/sophia-backend-live/tests/support/session_policy_presentation_fixture.rs)
replaced logical output 2 with 3 through the runtime's topology rebind,
or suspended the runtime after simulated device revocation and resumed
on replacement owners with unchanged output IDs. Both paths required
withdrawal before presenting the new frames. The fixture completed
all four head submissions and checked that no receipt returned. The
Session owner then had to end access without a Pause event. Its driver
journal required GrantEnded on the pending key release or drag motion.
The application had to see the cleanup release at the original target.

A separate [command test](../../../crates/sophia-session/tests/support/operator_presentation.rs)
claimed a command for dispatch before the change. Without another seat
poll, the commit refused to run the effect. Further discovery failed.
Fresh authentication, review and a new active indicator restored access.
Dropping the old indicator left discovery working on the new stream.

The application desktop retained its one CPU output. Only the indicator
display went through the changes. The production runtime handled the
transition using supplied hardware facts, prepared outputs and flip
completions. The trial did not run the Session DRM monitor, release a
seat, put the system to sleep or establish visibility on physical heads.

The final installed runs are under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`display-records-matrix.log` covers 28 display changes. Each of the
two SDK drivers ran against X11 and both native applications for each
held control and change, plus two combinations repeated across restart.
`display-records-other.log` covers 26 rounds including eight local or
SSH focus and inspection rounds, six window checks, four toggles, two
launches, four desktop input checks and two frame readers.
All 54 had complete health, cleanup and numbered checkpoint records.
All 34 window rounds also had an exact peer exit line. The disposable
Session and agent now delimit records on the shared diagnostic stream
and the checker requires the window peer exit in its own round.
See `display-records-install-programs.sha256` for program identities and
`display-records-final.sha256` for changed code. The final focused tests,
including both sets of independent peers, 22 launcher tests, strict
Session Clippy, formatting and layout, passed in `display-records-checks.log`.

For the earlier run that led to the stricter checks, see
`display-cycle-matrix.log` for both drivers on X11 and each native
application, both interruptions and both display changes. The launcher
accepted all 28 rounds including four restart checks. Its summary omitted
the cleanup line for the Rust X11 drag on rebind. Exclude that round.
Both repeats in `display-cycle-recheck.log` had complete receipts.
`display-cycle-extra.log` adds 18 regression rounds for window, toggle,
launch, desktop and frame access. `display-cycle-admin.log` covers eight
local and SSH focus and inspection rounds with both SDKs, including loss
of each relay transport with streams retained, and four display changes.
The application confirmed each focus change.

`display-cycle-original-programs.sha256` identifies the first installation.
`display-cycle-cause-programs.sha256` identifies the launcher with the
cause added to the printed summary. `display-cycle-regression.log`
covers the backend, Session, independent peers, formatting, layout and
strict Clippy. The original launcher counted a cleanup substring anywhere
in the captured log. The stricter checker requires complete health and
cleanup lines in order for each numbered checkpoint. See
`display-cycle-strict.log` for 22 checker tests and six installed rounds.

The device-hidden workspace gate in `display-cycle-workspace.log` passed
on tree `0f6421e62fed9fe1f47191de33b9a8b6c77b577d` before the stricter
checker, trial logging and following peer test changes. The gate reverified six
scanout archives. It did not exercise new device pixels.

In the [desktop harness](../../../crates/sophia-session/tests/support/desktop_control.rs),
both independent input peers completed eight transitions each with no
frame connection. They used fixed test view IDs. All four input and
frame reader pairs also passed. This does not provide scene discovery
to an installed input-only client. The [toggle checks](../../native-semantics-files.md#independent-peers)
exercised all four language pairs with both permissions under both
owner stop and window replacement. Both retained streams ended even
when the replacement kept the same application, surface and scene.
See `display-cycle-final-peers.log`.

## Held input across unlock on crunch, 2026-12-21

The [window checks](../../../crates/sophia-session/tests/support/window_driver.rs)
used the independent C and Rust SDK drivers against both a mailbox and
the X11 socket. With a key held and its release submitted, or a button
held and motion submitted, the test locked Session and supplied an
accepted unlock verdict before the next driver commit. Only the seat
observed the lock. The old indicator was refused. The pending record
ended with GrantEnded and the original target saw only its cleanup
release. The driver had no remaining deadline or work. Fresh proof
and approval for the same driver opened a new generation. Dropping
the old indicator and revoking the old grant left the new stream live
with no further input or journal entry.

The [desktop check](../../../crates/sophia-session/tests/support/desktop_control.rs)
also held a key or a drag across the lock with a stalled frame reader.
The next commit failed and the mailbox returned one cleanup release
to the original target. The old streams could no longer pump. In
the [retirement check](../../../crates/sophia-9p-authority/tests/support/driver.rs)
the old window disappeared with a key held and a release pending.
The journal reported TargetRetired. Neither the repeat nor the release
reached a new window registered for the same target.

These are software checks. Neither a real unlock authenticator nor
physical cover was exercised. The installed headless trial has no
native seat controller for hotplug or suspend. Its host explicitly
refuses host-admin control and inspection, so it cannot use the admin
WM restart command as a revocation trigger. Keep those limits.

See `~/.local/state/t331/t364-console-r1Gyq1qc/` for
`session-lock-regression.log`, `session-lock-peers.log` and
`session-lock-final.sha256`. The first reconnect experiment discarded
the fresh indicator immediately. Opening that grant correctly failed
with PermissionDenied in `session-lock-2.log`. Retaining the indicator
for the lifetime of the new grant gave the positive control.

## Application editing and local preemption on crunch, 2026-12-21

Both SDK window peers ran `--edit --restart` against X11 and two native
witnesses, one in C and one in Rust. All twelve rounds required fresh
approval. Each peer submitted eleven transitions over 9P and required
eleven Applied results. The application separately checked the buffer
after three pairs of key transitions, the toggle after a click and
the marker displacement after a drag outside window B. It also checked
focus, event counts and released controls. The receipts identify the
grant, target, synthetic origin and outcome without recording the text.
X11 used XLookupString. The native witnesses mapped a fixed US key set.
This covers application editing through keys only. It says nothing
about IME, native text commits or the pixels of an editor.

Changing the native witness's second character mapping failed the buffer
check. That early exit also lost custody and timed out waiting for
quiescence before clean teardown. Changing the expected X11 displacement
by one pixel failed the final state check even though Session reported
eleven deliveries and exited successfully.

The installed test supplied a local Pause press to the production
preemption handler with either key release or drag motion pending.
Each of the six driver and application pairs exercised both cases.
One drag case also ran again after restart. The handler consumed Pause
and its release. Pending work ended with the grant. Only the cleanup
release reached the application. Four desktop rounds supplied local
motion with a remote drag pending and an old frame read stalled. The
handler kept the local event for ordinary routing and closed both
remote streams. These facts came from the test host at the input poll
boundary. The operator cannot supply them. They establish neither
hardware takeover nor downstream delivery of the local pointer event.

All 55 installed rounds stopped, recorded clean health and cleanup,
and committed their checkpoints. The other 26 covered six ordinary
window drives, eight native toggles, four launches, four desktop drives
and four frame readers. No personal desktop was involved.

See `~/.local/state/t331/t364-console-r1Gyq1qc/` for the evidence.
`operator-edit-all.log` and `operator-edit-stop.log` cover 46 and nine
rounds. See `operator-edit-controls.log` and the two `operator-edit-wrong-*.log`
files for the controls. `operator-edit-install-programs.sha256` and
`operator-edit-final.sha256` identify the installation and changed code.
`operator-edit-check1.log` covers both authority crates, targeted Session
checks, the independent semantic and desktop peers, strict Clippy and
layout. `operator-edit-compat.log` covers native text exclusion and the
original window peers. The 20 console tests passed.

The peer option changes only the SDK examples and their parity notes.
See `edit-c-sdk.diff` against C `6256bbaf`, `edit-rs-sdk.diff` against
Rust `09dea086` and `edit-sdk.log` for builds, C checks, Rust driver
tests, example Clippy and formatting. No SDK pin or wire change.

## Installed native toggle on crunch, 2026-12-21

The [installed test](../../sophia-operator-security.md#one-native-toggle)
ran with the network and devices hidden. Under
`~/.local/state/t331/t364-console-r1Gyq1qc/` see
`installed-toggle-install-programs.sha256` and `installed-toggle-all.log`.
Both the C and Rust recipients ran with the Rust native producer,
before and after Session replacement, once per permission. All eight
rounds required signed approval bound to window B. Session checked the
same supervised PID and UID on both application connections. The
recipient occupied a different confined namespace.

Read-only recipients saw the action bit withheld and their activation
requests refused. With activation enabled, an ordinary publication
superseded the first request. Session refused a stale completion
and completed the second request. The recipient checked the new state.
Both streams ended while held. The native client rejected any input.
Two C control builds respectively expected the wrong final state and
an action bit on the read-only stream. Both failed at `snapshot_state`
after approval (`installed-toggle-controls.log`). The toggle is a
fixture. This proves the application report, with no claim about a
visible widget, an accessibility tree or user data.

The first attempt stopped on overlapping windows. In
`installed-toggle-intake.log`, A's configure response entered Engine at
x=321 before the WM committed x=1 when admitting B. The CPU projection
kept A at its earlier position. Skipping unchanged-size fills or
switching to a tiled layout did not resolve it. The native witness now
repaints the losing window on focus transfer. Session waits for an
unobscured target in the completed composition before requesting review.
The original overlap refusal remains. A client that paints only during
the held layout and stays silent can still show stale placement. A
general repair needs a regression with a moved sibling and a pending
admission. The fixture repaint only covers this test client.

The first corrected frame exercised activation, but two processes
interleaved a verdict with a WM diagnostic (`installed-toggle-focus.log`).
The test now emits the verdict in one write. It rejects results shifted
between restart rounds. The 19 console tests, authority and Session
tests, independent peer pairings, strict Clippy and layout checks passed.
See `installed-toggle-check1.log` and `installed-toggle-final.sha256`.
All 30 installed rounds reported confirmed stop, clean health and
cleanup, and a committed checkpoint. The other 22 repeated the
launch, input, interruption and frame checks below.

The full device-hidden `cargo-slot sophia cargo xtask check` passed
with the code from tree `48f668343950195beb93403f4c0aae0e781f5029`.
See `installed-toggle-workspace.log` and `installed-toggle-workspace.sha256`.
All six scanout archives verified. The two GPU pixel checks lacked a device.

## Confined application launch on crunch, 2026-12-21

See `operator-launch-install-programs.sha256`, `operator-launch-installed1.log`
and `operator-launch-controls.log` under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
All 22 rounds ended with clean health and cleanup, stop and checkpoint.
Four used the [launch approval](../../sophia-operator-security.md#launching-one-disposable-application).
Both the C and Rust clients submitted one request before and after
Session replacement. Each checked that Session refused a malformed
request and a second start. Session recorded startup under grant 1. The WM committed three
windows. Application C reported focus after A and B in each round.
The other 18 rounds repeated the input, frame and interruption checks.

The first launch reached C but left a pending WM request. Two departing
applications could invalidate an in-flight layout after the one extra
turn allowed for withdrawal. Session now counts a queued scene relayout
through the retry during drain. The verifier still requires a final
empty layout and zero pending WM requests. See `operator-launch-first.log`
and `operator-launch-second.log`.

Changing the registration from group 2 to 3 reached active review but
produced no start or witness. A witness reporting B failed the check
despite a successful start and peer exit. Both independent clients also
submitted requests in the Session harness where the owner stopped
after claim. The preparation callback could not run again. That check
uses a pending callback and does not time revocation against a real exec.
The installation supplies the trusted executable. This permission
cannot select another program, supply arguments or start a terminal.

`operator-launch-check1.log` records the authority and Session tests,
independent peers, strict Clippy, layout and file hash checks. All 16
reviewer tests passed. The earlier full workspace gate predates launch.

## Interrupting a desktop drag on crunch, 2026-12-21

Under `~/.local/state/t331/t364-console-r1Gyq1qc/` see
`interrupt-install-programs.sha256` and `interrupt-installed1.log`.
All 18 installed rounds reported clean health, clean cleanup, confirmed
stop and a committed checkpoint. Four used the C and Rust desktop peers
with `--stop-during drag --restart`. The remaining rounds repeated the
combined, frame-only and single-window X11 and native checks below.

Each interrupted peer kept the first image pinned and left a 4096-byte
read unconsumed while moving the pointer. The server could already have
sent that reply. The peer confirmed the fifth write before requesting
its result. The [test owner](../../../crates/sophia-session/tests/support/operator_desktop_frame.rs)
held the submitted ticket through that request, then interrupted the
authenticated seat before commit. Neither stream survived. B received
four applied actions and only a cleanup release at the press point.
The peer never sent that release. Moving the witness's expected release
by one pixel failed at step 5 for both clients in `interrupt-controls.log`.

The original Rust probe failed despite a correct application release.
The write and the result read now run in order. The frame reader also
checks replies and EOF in a single poll, since a reply and closure can
arrive together. See `interrupt-rust4.log` and `interrupt-rust5.log`.
The host requires both the pending motion and the revoked grant.
Neither an arbitrary transport failure nor a clean peer exit is enough.

`interrupt-check1.log` records the device-hidden authority and Session
checks, four independent peer pairings, strict Clippy, layout and the
unchanged file hashes. The console's 13 tests include wrong modes and
missing or doubled per-round results. The physical input source is
disabled. This is a test of interruption by the owner, with no evidence
of a physical gesture, hardware privacy, suspend or hotplug recovery.

The full device-hidden `cargo-slot sophia cargo xtask check` passed on
tree `8ac617404c025f0a1d8c8c79d27d14ee4353823b`. See
`interrupt-workspace.log` and `interrupt-workspace.sha256`. All six
direct scanout archives verified. Buffer age pixel equivalence and
GLX/EGL first frame and pixmap export pixels lacked a device.

## Desktop input and visual feedback on crunch, 2026-12-21

The [combined trial](../../sophia-operator-security.md#acting-on-a-disposable-desktop)
requires a signed one-time Operator admission for both private streams.
It has no WM commands, inspection, launch, microphone or clipboard grant.
The trusted launcher starts a single confined X11 witness. A client
finds B in a completed image and uses the pinned output and scene for
six 9P writes. Each full write submits one request. Each Applied result
requires an independent turn through the synthetic X ingress and a
commit to the original bound connection under the still-live lease.
Each retry checks the projection, application, target and local point.

The application verifies a text-producing press and release, wheel
press and release, then button down, motion and button up. It checks
focus, button state and drag displacement. The peers must see the new
fill and two different one-pixel marks exactly where they aimed on
that output. The logs identify grant 1 in each fresh Session, synthetic
origin, six deliveries and the witness target B. They omit typed data,
pointer coordinates and pixel contents.

Evidence under `~/.local/state/t331/t364-console-r1Gyq1qc/` for the
uncommitted tree in `act-software.tree` follows.

- `act-installed2.log` covers 14 clean rounds. Both C and Rust combined
  peers passed before and after Session replacement with fresh proof
  and approval. Four frame-only and six single-window rounds also passed.
  `act-install-programs.sha256` identifies the isolated installation.
- An executable returning success without a verdict failed. Changing
  the second fill by one blue level or moving the release mark by one
  pixel failed with each peer even though the witness saw every event.
  See `act-final-no-marker.log`, `act-final-wrong-fill-{c,rust}.log`
  and `act-final-wrong-point-{c,rust}.log`.
- `act-check2.log` covers device-hidden authority, Session admission,
  shutdown and peer tests, strict Clippy and layout. The mailbox tests
  cover refusal under pressure, a pending route changing destinations
  and retrying cleanup releases without exposing them to a second sink.

The first C run selected the wrong stream. After fixing that, the
application and peer agreed but `act-second.log` ended with
`pending_wm=1`. The final surface withdrawal arrived after that turn's
WM phase. The owner now gives the coalesced relayout another turn
without waiting for continuous pointer updates. The frame checks require
the last committed layout of every round to be empty. A clean exit
status alone missed this race.

This tests one unscaled headless output, with no physical devices.
Startup of the registered witness is the launcher's action. Operator
launch still needs its own scoped authorization. The existing focus
checks use a different grant.

## Installed frame reads on crunch, 2026-12-21

The [frame-only test](../../sophia-operator-security.md#reading-a-disposable-desktop-frame)
uses a confined X11 witness, Hagia and a separate supervised reader.
The source is one ordinary software composition after the grant.
The [owner](../../../crates/sophia-session/tests/support/operator_desktop_frame.rs)
checks the live projection and both application layers before publication.
The console, signer and Session agree on an Operator grant for frames
alone. Neither a driver nor a command or inspection stream is present.
The simulated notices are composed separately. Nothing reads a physical
output or exercises removal of a protected overlay on real scanout.

In `~/.local/state/t331/t364-console-r1Gyq1qc/frames-installed1.log` both
readers found the test color in B after focus moved from A to B. Each
repeated the observation after Session replacement with new proof and
approval. Stop closed the agent's retained connection in all four rounds.
Six more rounds passed with the existing single-window drivers. All ten
reported clean health and cleanup. The 11 console tests passed. See
`frames-install-programs.sha256` for the installation.

The first X witness waited for focus without drawing A. Only one
surface appeared. Painting on expose and configure let both windows
receive focus. The [witness](../../../tools/probes/operator_frame.c)
keeps repainting B so that no image from before approval is needed.
As controls, an executable that returned zero without a result was
refused. Changing the witness fill by one blue level made both peers
time out. See `frames-controls.log`, `frames-no-marker.log` and
`frames-wrong-fill-{c,rust}.log`.

`frames-check1.log` records the device-hidden authority and Session
reruns, independent peer pairings, strict Clippy and layout. The hashes in
`frames-final.sha256` matched after the checks. The full workspace run
below predates this installed frame path. The additional path has no
desktop input or remote-only acceptance result.

## Desktop streams on crunch, 2026-12-21

The [Session harness](../../../crates/sophia-session/tests/support/desktop_control.rs)
ran with devices and outside networking hidden. Factotum verified an
enrollment and fresh proof for each [desktop approval](../../sophia-operator-security.md#desktop-approval).
The console checked the permission fields at every stage. The owner
issued input, frames or both on separate [9P connections](../../sophia-desktop-files.md).
The checkpoint test restored each exact policy and refused the old
approval and indicator.

All four C and Rust input and frame pairings completed. Each submitted
eight transitions, including scroll and drag, across two supplied
projections. Pause was refused. The test checked the target and local
event at mailbox delivery. Each reader checked the CPU renderer's
solid-color images byte for byte, including an unused byte deliberately
changed before Session copied the image. The peers observed serials
1 and 3 across a topology change and required EOF on stop.

The stop case kept a frame pinned across 256 more publications. With
a button held and the next motion accepted, the owner stopped both
streams before committing that motion. The original target received
one release at the press position. A separate
[socket test](../../../crates/sophia-9p-authority/tests/support/desktop.rs)
filled the frame send buffer. Input still completed. Resync invalidated
the queued pixel reply and the core closed the stream without sending
that reply.

On crunch the logs are in `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`desktop-cpu1.log` records 42 passing authority tests, the four peer
pairings in one independent test, 32 passing Session cases with 14
ignored, strict Clippy and layout. `desktop-final.sha256` identifies
the changed sources. The first raw test expected an error for a
zero-length read. The core answers it without visiting the export.
The stale delivery test originally expected an error reply, but a
partly sent read requires closing the connection. Both tests now
check the shared core's behavior.

In `desktop-installed1.log` all nine console tests and six installed
**single-window** regression rounds passed. Native and X11 each ran
across restart. A native drag and an X11 key press were interrupted in
separate rounds. All six reported clean health and cleanup. See
`desktop-install-programs.sha256` for the installed program hashes.

Before connecting the installed frame witness, the full device-hidden
`cargo-slot sophia cargo xtask check` passed on tree
`2a0333c56c83fb3ae07d4f31c03d276fc1d24360`. See `desktop-workspace.log`
and `desktop-workspace.sha256`. The same WM replacement child reported
a reset and the parent passed. The six direct scanout archives verified.
The two GPU pixel checks had no device.

These are software results. The fixture supplied scene identities,
focus and the decision to stop. Its test images do not show the
application events. A real installed desktop still needs the matching
protected compositor handoff, application delivery, launch and window
management. No physical output or keyboard was used.

## One accessible toggle on crunch, 2026-12-21

The [private semantic files](../../native-semantics-files.md) serve two
preassigned streams for one focused window. A producer can offer one
toggle. A recipient can read it or request activation under the
[separate signature and review](../../sophia-operator-security.md#toggle-approval).
The grant carries no input, inspection, command, capture or clipboard
authority. Existing input statements and checkpoint profile 4 retain
their old meaning. The two semantic permissions have distinct bindings
and checkpoint codes.

The [Session fixture](../../../crates/sophia-session/tests/support/window_driver.rs)
used Factotum and an owner console with a supplied projection. It
checked the exact console fields at enrollment, admission and activation.
The [restart check](../../../crates/sophia-session/tests/support/operator_restart.rs)
restored each enrollment and refused the old approval. An input approval
could not open semantic files. Neither semantic approval could open input.
Withdrawal, a missed frame, retiring and replacing the target, and a
lock followed by unlock between turns ended both connections. The scene
check refused overlapping windows and a policy cover.

The [C](../../../tools/probes/semantic_peer.c) and
[Rust](../../../crates/sophia-session/examples/semantic_peer.rs) peers
ran in all four producer and recipient pairs under both permissions.
In the eight runs no injection switch was enabled. Observers saw the
activation flag cleared and a refused write. With activation enabled,
the peers rejected the wrong lease, an old revision and completion of
a superseded request. They observed the toggle change on the next
successful activation. Stop closed both streams while the peers still
held them. Each peer required EOF before exiting.

The [authority checks](../../../crates/sophia-9p-authority/tests/support/semantics.rs)
also covered malformed records, cancellation before a waiting completion,
257 publications without a recipient read, action expiry, clunk and
independent lease survival. On crunch see
`~/.local/state/t331/t364-console-r1Gyq1qc/sem-final.log` and
`sem-final.sha256`. The device-hidden authority suite passed 36 tests.
The filtered Session run passed 30 and skipped 13. The independent
semantic case and the two driver cases per SDK passed separately.
Strict Clippy for both crates and the layout check passed.

After adding both permissions, six more installed input rounds
passed with the original window permission. They covered native and
X11 restarts, a native drag stop and an X11 held-key stop. The nine
console tests also passed. See `sem-installed1.log` and
`sem-install-programs.sha256`.

The full device-hidden `cargo-slot sophia cargo xtask check` passed
(`sem-workspace.log`, source hashes in `sem-workspace.sha256`).
A child in the WM replacement test reported a connection reset. Its
parent passed. All six parent tests also passed serially. The fixture
child is ignored on its own. See `sem-confirm.log` for that rerun,
strict Clippy and layout. Neither GPU pixel check ran with devices hidden.

These are isolated application protocol and signed Session tests.
The owner supplied the test connections and scene. No installed
application offered an accessible control. This does not qualify an
accessibility adapter, a personal grant or a physical stop.

## Installed native input on crunch, 2026-12-21

The [owner](../../../crates/sophia-session/tests/support/operator_desktop_native.rs)
launched a confined [C](../../../tools/probes/operator_native.c) or
[Rust](../../../crates/sophia-session/examples/operator_native.rs) application
in a separate supervised domain with no X connection. Both used the generic
SDK transports for the [surface fixture](../../native-surface-files.md).
The application requested two solid fills. Session published CPU buffers
and native transactions. The WM placed each window and gave it focus.
The owner compared the foreground window with the last CPU composition
and the frontend's focus. Agent and console independently required driver
2 in namespace 3 and one window in application namespace 4.

Each SDK driver ran with each native application. Every pair passed two
rounds across restart, a held-key stop and a drag stop. The console
required fresh review after restart. The service committed five synthetic
events on the normal path. The application independently checked the
printable key with a fixed US mapping, the button edges and the drag
outside B. The owner waited for an application acknowledgement before
committing another event. At stop, one or three events had committed.
The next write ended with `GrantEnded`. The application received only the
owed release, acknowledged End and exited successfully.

One early Rust run split a focus report across writes. A concurrent
diagnostic interrupted the line. The runner rejected it despite the clean
Session exit. The Rust application now writes each marker in one piece.
The rerun passed all 16 native rounds and four X11 restart rounds with
clean health and cleanup. The nine console tests and 30 authority tests
passed. The latter include six surface checks covering malformed traffic,
flush, loss and a late acknowledgement. Both independent driver tests
also passed separately with each SDK. On crunch see
`~/.local/state/t331/t364-console-r1Gyq1qc/` and its
`native-install-programs.sha256`, `native-matrix1.log` (interrupted marker),
`native-matrix2.log` and `native-peers.log`. The latter's layout check
flagged a new inline test module. The surface checks now run through the
integration test binary.

The device-hidden workspace check passed on the native changes,
including strict Clippy, layout and archive checks. See
`native-workspace2.log` and `native-isolated.sha256`. The archives
do not prove current pixel equivalence.

These are installed software checks on the disposable seat. The native
fixture has two windows, one CPU output, no physical input and no text
commit channel. Neither the application's acknowledgement nor its focus
report proves visibility on a monitor. These checks leave the general
native application role, remote input and personal authorization disabled.

## Installed window input on crunch, 2026-12-20

The [window mode](../../sophia-operator-security.md#single-window-input)
ran in a private installation with no host devices, home or network.
The external WM managed two windows from one confined X11 application.
The driver ran in a separate supervised agent with no display connection.
The owner used the active namespace registry and the launch generation.
The first admission attempt failed because the fixture expected driver 1.
The registry had assigned 2. The test signer and console now require 2
and reject 1. Neither infers the allowed driver from the request.

The [trial owner](../../../crates/sophia-session/tests/support/operator_desktop_window.rs)
requires the single head's current input projection to match the one
captured after CPU composition. It observes A before binding B. Session
checks the indicator first on each turn. The separate simulated notice
display supplies no application layers. Only a private copy of the
matching head qualifies for this test. Physical input and the live
desktop keep their existing presentation requirements.

Both SDKs discovered B alone. The file service checked the grant,
target, synthetic origin and sequence for every result. The
[application](../../../tools/probes/operator_window.c) verified the
printable key, press, drag outside B and release. A received no input.
With a key held, the owner stopped after one applied event. During a
drag it stopped after three. Both stops occurred after submission of
the next write. Its journal result was `GrantEnded`. Each SDK reported
failure. B received one cleanup release and no extra event. The button
released at the press point without motion. The agent checked that
its retained stream closed.

One startup failed before the first window appeared. Binding the
recipe endpoint raced X admission for the registry lock. The
[regression](../../../crates/sophia-session/tests/support/authenticated_role_startup.rs)
reproduced `role endpoint: Errno(11)`. Session now defers binding until
the next turn, with the original deadline and a fresh custody and grant
check. The test checks reuse of the same child and refusal after grant
withdrawal. A second failure joined a focus diagnostic and the
application's line on shared standard error. The witness now starts a
fresh line. The runner still checks the exact focus sequence.

The rerun used C SDK `6256bba` and Rust SDK `09dea08` on crunch.
Each peer passed twice with fresh approval across a clean Session
restart and once in each stop case. The focus-only regression also
passed. Both SDK inspection peers passed the local and SSH command
checks across restart. Cutting SSH ended access with two stream
copies still open. This used local socket pairs in an isolated
namespace. It did not carry window input over SSH.

The runner passed eight unit tests. All five launch startup tests
passed, including contention with and without withdrawal.
The local run directory is `~/.local/state/t331/t364-console-r1Gyq1qc`.
See `window-installed-10.log`, `window-focus-regression.log` and
`window-install-programs.sha256` for the installed runs. The first
contention failure is in `registry-red.log`. The first successful
regression is in `window-installed-9.log`, before the witness
line break was fixed.

The first workspace run encountered pre-existing PID-based temporary
paths in the lock-image suite. With a private `/tmp`, all 17 tests in
that suite passed and the device-hidden `cargo xtask check` passed.
See `window-isolated-workspace.log` and `window-isolated.sha256`.
The archive checks did not test pixels on this machine.

This covers owner withdrawal in an installed disposable X11 session.
Lock, changed stacking, grabs and lost display remain fixture checks.
No native application, physical stop, remote input or personal grant
was tested here. XTEST remained disabled. No SDK wire record changed.

## Driver to X11 on crunch, 2026-12-20

The [Session test](../../../crates/sophia-session/tests/support/window_driver.rs)
ran each independent C and Rust driver against both the mailbox and
a [disposable X11 application](../../../crates/sophia-session/tests/support/x_fixture.rs).
The X client used a private socket, one process-checked admission and two
mapped top-level windows. The real frontend registered both surfaces.
The approval harness supplied a test principal, channel and indicator
and used the real Factotum queue. Session bound the input grant to one
window. XTEST was off. The fixture supplied the presentation, stacking
and committed focus to the scene check. The X client separately set
and checked its focus.

Each SDK found just the granted name, submitted five records over 9P
and read five Applied results. The journal matched the grant, window,
sequence and synthetic origin. The X client checked the event window,
translated the key using the server mapping, checked the button edges
and followed the drag outside the window. Neither window produced any
extra input after the final round trip. No typed content was logged.

Each SDK also ran five cases that must fail. A keyboard grab stopped
the first key. Covering the point stopped the button press. Withdrawal
during a held key produced one cleanup release. Lock and indicator loss
during a drag each produced a release at the press point and no motion.
The first occlusion run had placed the sibling underneath because the
scene helper took stack ranks from surface IDs. Giving the two layers
explicit ranks corrected the fixture. Both SDKs passed the rerun.

The [9P checks](../../../crates/sophia-9p-authority/tests/support/driver.rs)
also delayed commit, changed focus, expired a ticket, lost a recipient
and made cleanup retry after withdrawal. The routed trial supports one
signed driver per window. It excludes physical input and repeat on
that binding. This is an in-process X client with a test scene. The
installed launcher, native application and physical checks remain open.

On crunch the device-hidden 9P authority suite passed 24 tests. The
filtered Session suite passed 29 and skipped 12. The two driver cases
that require an external SDK peer then passed separately for each SDK.
Strict Clippy for Session and the 9P authority, formatting and the
workspace layout check passed. The SDK clients used their existing
private worktree builds. No SDK pin changed in this run.

## Routed window socket on crunch, 2026-12-20

The device-hidden workspace check passed on clean `8d9224c5e` before
this change. The [new tests](../../../crates/sophia-x-authority/tests/support/routed_window.rs)
use a real X broker, a supplied confined registration, selection masks
and focus, and a socket pair. No XTEST grant was issued.

The first three checks passed at the queue. A fourth, reading the wire,
found that the protocol writer rejected key events while assigning the
sequence number. After the writer learned the three event kinds, the
reader received both key edges, a button press, a motion and the release
on the original X window with sequence 513. The queue check separately
verified the button mask and local position outside the window during
the drag. A full queue still allowed the reserved release after stop.
Dropping a ticket produced no effect. Closed admission, a later epoch,
expiry, a passive grab, changed focus, another binding and removal of
the surface all prevented delivery.

The review caught a missing wake and a lost request on lock contention.
A sixth check verifies the owner wake, a retry after contention, refusal
to reuse a spent ticket and silent cleanup after selection withdrawal.

With devices hidden, the X authority suite with all features passed
2,386 tests, including the six here. Three entries were ignored by
the runner, covering the Qt probe, the private xterm probe and a
shared-memory child invoked by its parent. Strict Clippy for the X
authority and the workspace layout check passed. The earlier workspace
result does not cover this change.

This exercises the [X destination](../../../crates/sophia-x-authority/src/x11_socket/routing/window_input.rs)
in isolation. The [combined test](#driver-to-x11-on-crunch-2026-12-20)
also checks the owner and the 9P service. No installed application consumed this input.
The native application export still has an empty root. A shell or
launcher receiving input cannot establish ordinary native delivery.

## Single-window approval on crunch, 2026-12-20

After `f9c811325`, the [Session harness](../../../crates/sophia-session/tests/support/window_driver.rs)
uses a separate [input-only enrollment](../../sophia-operator-security.md#window-input-approval).
The test uses the real Factotum queue, supplied relay observations, a
fixture signer, a private console and two simulated display heads.
Session verifies a fresh proof, asks for the exact window and driver,
then waits for the indicator before issuing a one-use grant.
Checkpoint replacement preserved permission to ask. A prior approval
and indicator failed. A different window needed fresh authorization.

Both independent SDK clients found only the approved window despite a
second window in the same namespace. Each submitted five transitions,
read five Applied results and exited successfully. A test recipient
checked the mailbox events separately. Each client failed at the
expected record under a keyboard grab, pointer occlusion, explicit
stop during a held key, lock during a drag and display loss during a
drag. The last three released the holds. No event reached the sibling.
The authority also rechecked revocation after scene resolution and
before a repeat. The test for releasing the lifetime handle initially
counted a reference retained by the simulated scene. Dropping that
reference before the assertion corrected the test.

The peers run behind the test harness after approval. They do not
sign, select the target or prove their own transport custody. There
is no installed driver yet. Next, connect the delivery owner to a
real application frontend. Preserve refusal at commit, independent
XTEST admission and release of held controls. Measure actual
application effects separately.

Evidence is under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`window-final.log` records 22 authority tests, 29 focused Session tests,
the two SDK hashes and both six-case runs. `window.sha256` identifies
the tested sources. `grant-authority.md` records the parallel authority
work before integration. Earlier checks in `install-workspace.log` and
`window-proof.log` mixed later Session edits with older dependencies.
Those failed runs give no workspace pass.

## Installed trial on crunch, 2026-12-20

After `d30a71133`, the [launcher](../../../tools/check_operator_desktop.py)
starts a [dedicated Session binary](../../../crates/sophia-session/src/bin/operator_trial.rs)
and a separate [test agent](../../../crates/sophia-session/examples/operator_agent.rs).
Neither needs a Rust test runner. The ordinary desktop entry still supplies
no operator host. The test uses a public seed, a private checkpoint
custodian and simulated display completion. Follow the
[installation steps](../../sophia-operator-security.md#disposable-desktop-check)
in a private directory. Keep the trial out of the personal desktop.

The independent review identified a delay on worker loss during proof
and a reliance on the worker to report host failure. The revised host
interrupts on a disconnected proof channel and reports a successful
stop separately. A failed run can still take the six-second Session
budget to exit. The custodian requires a successful child exit even
when it receives a digest.

The native feature alone refused to build the trial binary. A non-socket,
a Unix datagram, a handoff without rights and an unknown mode all failed
at startup. A missing installed binary failed without invoking Cargo.
Three failure runs requested restart. A failed relay and an unknown
action never became active. A failing command peer exited after approval.
None reported a successful stop, committed a checkpoint or restarted.

The launcher ran from `/tmp` with a cleared environment, Python isolated
mode and only system tools on PATH. All 15 installed Sessions reported
clean health and cleanup. Seven were fresh starts from an earlier
checkpoint. Both the C and Rust peers ran `focus-column-prev` over SSH
and locally. Each read inspection snapshots before and after the change.
Separate SSH runs gave each peer only the command stream. The supervised
agent also ran two commands locally and over SSH. An independent X11
client saw every expected focus change. Three SSH losses retired both
retained streams before relay exit. SSH used private socket pairs and the
same agent principal. These runs establish neither human remote admission
nor application input, hardware visibility or physical stop.

Evidence is under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`install-final.log` includes the program hashes, Hagia, SDK peers,
SSH fixture, startup refusals, four launcher tests and the eight runs.
`install-disabled.log` records the feature gate. `install-negative.log`
and `install-failed-*.log` cover the three failed runs. `install-check.log`
records formatting, 25 passing admission tests, strict Session Clippy
and layout. `trialcheck.md` reviews the first extraction before the fixes.

## Retained streams on crunch, 2026-12-20

After `4680eca03`, [the relay check](../../../tools/check_operator_desktop.py)
can sever the admission transport after the agent has observed its
effect. The worker holds copies of the command and inspection sockets.
The relay finishes the transport and then waits for an acknowledgment,
keeping its pidfd live. Session must close both streams and clear the
holder before the worker releases the relay. The test makes no stop
request during this interval. A second Session must ask again.

The command completed before disconnection. The
[runtime checks](../../../crates/sophia-runtime/tests/operator_lifetime.rs)
cover pending work separately. Only the harness holds the extra
descriptors. The trial does not detect copying during a live grant
or measure failure detection on a physical network.

Evidence is under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`relay-workspace.log` records the successful device-hidden workspace
gate at `4680eca03`. Use the external source in `ssh-loss/` for the
hold handshake. See `hashes` there and `ssh-loss-isolated.log` for its
standalone checks. A control fixture that kept the lifetime socket
quiet after transport loss failed at the retained command socket's
two-second read deadline. See `loss-late.log` and `late-trace.log`.

`loss.sha256` identifies the final sources. `loss-final.log` records
25 admission tests passed, 10 ignored entry points, Session Clippy,
layout, three console tests and 14 clean Sessions. Both SDK observation
peers and the two-command client passed with `--disconnect --restart`.
The first Session lost the transport while the relay stayed alive.
The second ended by explicit stop. Both SDK command peers over SSH
and both local observation peers also passed across replacement.

## SSH desktop on crunch, 2026-12-20

After `83c14f051`, the [SSH mode](../../sophia-operator-security.md#disposable-ssh-transport)
of the disposable desktop launcher runs a separate relay and confined
client on socket pairs. Each builds its own view of the SSH transport.
The client uses OpenSSH to sign the statement it reconstructed. Session
uses the authenticated key, host digest and session identifier from
the relay. Factotum checks agreement. The console pins the host digest
and refuses either a substituted digest or the local launch tuple.

Both C and Rust observation peers invoked one permitted command through
SSH and read the two inspection snapshots. The X11 witness independently
saw focus move from B to A. After stop both connections closed and both
SSH processes exited successfully. Each peer repeated the check after
Session replacement without enrolling again. Admission required a new
proof and decision. No application input or remote unlock was granted.

The external test fixture uses Go's SSH implementation at both ends
and public fixture seeds. It handles only private trial channels.
The first draft waited for settlement before checking for SSH loss.
The revised relay watches the connection from authentication onward.
The standalone harness ended the operator after proof, withheld the
grant and observed the watch signal while the relay was still alive.
It also checked separate traffic on both channels, closure of either
stream and transport loss during transfer. These loss cases used
fixture bytes outside Session.

Evidence is under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`relay-review.md` records the independent review and preliminary
fixture. Use the revised source and module files under `ssh-desktop/`
to reproduce the run. With the cached Go dependencies, build there
with `GOPROXY=off CGO_ENABLED=0 go build -buildvcs=false -o "$fixture" .`
to a private temporary path. `ssh-desktop/hashes` records the source
and executable hashes. `ssh-isolated.log` covers the revised standalone
harness. `relay.sha256` identifies the Sophia changes and `relay-final.log`
records the client hashes, desktop trials and admission checks.

The external executable is test apparatus on crunch. There was no
network listener, installed relay, personal credential, hardware display
or human consent. The installed launcher still issues no grants.

## Supervised desktop agent on crunch, 2026-12-20

After `f435919a0`, the [disposable desktop](../../../crates/sophia-session/tests/support/operator_desktop.rs)
uses the same [launch checks](../../../crates/sophia-session/tests/support/operator_signer.rs)
as the two-agent restart test. Session allocates a confined namespace
with no capabilities. Its launch coordinator registers the agent with
the same Factotum that serves the WM. The accepted socket must match
the supervised process. Enrollment and admission both depend on its
current registration. The child reconstructs the policy and signs with
the disposable test key. The parent sends fresh seat, Session, launch,
catalog and inspection facts and the nonce. It hands off the command and
inspection sockets only after approval and presentation.

The [console check](../../../tools/tests/operator_desktop_test.py)
refused a substituted launch principal, namespace or audience and the
old SSH fixture source. Changing just the signing child's expected
namespace from 3 to 2 caused admission to fail before review or a grant.
The change was reverted before the successful runs.

Evidence is under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`keyboard-workspace.log` records the passing device-hidden workspace
gate at `f435919a0`. See `launch-refusal.log` for the wrong namespace,
`launch.sha256` for the final sources and `launch-final.log` for the
client and Session checks. The first shared launch helper forced audience
42 on a registration test that requires 2. The revised helper accepts
each fixture's launch policy. All 25 admission tests passed, with 10
ignored entry points. Session Clippy and the source layout check passed.
Both SDK observation peers saw the focus
change before and after replacement. The independent X11 witness saw
A, B, A in each Session. Stop closed both streams before the agent exited.

The seed is public. This trial demonstrates process custody and proof
binding with a known fixture. Only the separate signer test exercises
private random keys. Neither trial qualifies installed credential storage,
SSH delivery, human approval or physical takeover.

## Local review on crunch, 2026-12-20

After `355bc576e`, a positive owner-console reply alone cannot enroll
a principal or approve one invocation on a personal seat. The
[local confirmation](../../sophia-operator-security.md#local-confirmation)
also requires a fresh F12 hold and release on the selected keyboard.
Standing Assistant invocation retains its separate console decision.
The installed launcher still supplies no operator host.

The [selection check](../../../crates/sophia-backend-live/tests/support/owner_keyboard.rs)
used an isolated filesystem model. Matching the selected event node
worked only with a current class link, directory identity and readable
bus information. Replacing a directory under the same name failed.
The virtual device tree failed even when its bus file said USB.
The real filesystem gate refused the model. The
[handoff test](../../../crates/sophia-session/tests/support/operator_admission.rs)
passed a private empty directory to a child and checked descriptor
flags. It exercised transport only.

The [review cases](../../../crates/sophia-session/tests/support/operator_review.rs)
fed modeled batches before ordinary routing. They exercised held
confirmation, missing or wrong keyboard, a different seat, input before
presentation, stale and future timestamps, a repeated press, a short hold,
Pause, other activity and display loss. No matching release escaped after
cancellation. Ordinary F12 input passed through outside review.
The [console tests](../../../crates/sophia-session/tests/support/operator_owner.rs)
required both decisions and kept stop separate from interruption.

Evidence is under `~/.local/state/t331/t364-console-r1Gyq1qc/`.
`observe-workspace.log` records the successful device-hidden workspace
gate on the parent commit. `keyboard.sha256` identifies the revised
sources. `keyboard-final.log` records the sysfs case, 13 device identity
tests, 25 admission tests, backend and Session Clippy, the layout check,
1,362 Session library tests passed with 98 ignored and both SDK
observation peers across disposable Session replacement.

The disposable runs use no personal input. No physical keyboard, secure
attention, human consent or hardware visibility was qualified. The
launcher must select an independently protected keyboard before opening
the seat. Access to the device, its kernel event source and the integrity
of the device mounts remain part of that qualification.

## SDK snapshot pairs on crunch, 2026-12-20

After `0b25ea72c`, the [desktop check](../../sophia-operator-security.md#disposable-desktop-check)
accepts `--restart --observe-peer "$peer" focus-column-prev` with Hagia's
scroller layout. The earlier [command-only case](#sdk-desktop-actions-on-crunch-2026-12-20)
leaves observation to the supervising agent. Here one independent peer
uses both streams. These signed SDK revisions change test peers only.
Sophia's installed SDK pins have not changed.

| SDK | Local revision | Before and after restart |
| --- | --- | --- |
| C | `6256bbaf58196cfe70981b5b65a873e9dc8b7c1a` | Both snapshots validated, X11 A B A each time |
| Rust | `09dea086db4275b78996a5ec8fd1b3eb61969bd0` | Both snapshots validated, X11 A B A each time |

The peer discovered the one permitted command, read a snapshot, invoked
the command once and required a committed outcome. It returned the first
snapshot and the first changed snapshot on its private result pipe.
The [agent](../../../crates/sophia-session/tests/support/operator_desktop.rs)
decoded both with Sophia's inspection codec. Both had the same Session,
WM epoch, output and two windows. Focus moved to the other window.
The check accepted surface reordering, rejected unchanged focus and
rejected a changed surface generation. Both streams stayed quiet until
stop and then closed. The application separately reported focus events.

Under `~/.local/state/t331/t364-console-r1Gyq1qc/`, `observe-final.log`
records the binary hashes and seven clean Sessions, including two
command-only peer runs and a built-in two-command run. The first Rust
attempt in `observe-rust-01.log` failed before admission at the per-user
inotify limit. Releasing the extra test indexer restored capacity.
`observe-sdk-c.log` records the C build and checks. `observe-sdk-rs.log`
records the Rust workspace tests, format check and admin client Clippy.
`observe-check.log` records Session Clippy and the layout check.
`observe-regression.log` records 1,359 Session library tests passed and
98 ignored. These runs used a test Session, simulated relay observations
and disposable approval. They do not establish installed or remote access.

## Desktop restart on crunch, 2026-12-20

After `0770ed3e8`, the [disposable launcher](../../../tools/check_operator_desktop.py)
uses a separate supervisor for [checkpoint custody](../../sophia-operator-security.md#policy-checkpoints).
Run with `--restart` for two six-second Sessions. Each receives a fresh
private channel, the policy file and the owner console. Each starts with
empty temporary and runtime directories. Neither can see the policy
or receipt directory. These are private tmpfs tests. They do not qualify
an installed launcher, persistent storage after reboot or human approval.

Evidence under `~/.local/state/t331/t364-console-r1Gyq1qc/` includes
the following checks.

- `custody-workspace.log` records a passing device-hidden `cargo xtask check`
  on the parent revision. It verified six archived scanout runs. It
  supplied no fresh hardware or GL pixel evidence.
- `handoff-check.log` records 22 admission tests, the two console
  tests, Session Clippy with warnings denied, the layout check and
  the Session library run with 1,359 passed and 98 ignored. The
  [checkpoint cases](../../../crates/sophia-session/tests/support/operator_admission.rs)
  rejected a short or long header, wrong descriptor count, missing
  end of request, invalid create digest and unknown operation. A child
  that finished the policy and then exited unsuccessfully or sent an
  extra byte left no usable receipt. `handoff.sha256` records the sources.
- `handoff-desktop-01.log` shows an intermittent nonblocking read
  failure after clean shutdown. The launcher still requires the digest
  at exit and now allows 500 ms for the final EOF. The next two runs
  passed. `handoff-desktop-02.log` used the original SDK peers.
  `handoff-desktop.log` includes the final fixture transport numbering
  and a rebuilt C peer during SDK development. The logs give the binary
  hashes. Both exercised the existing `operator-desktop` mode.
- Each peer committed one focus action in each Session. The supervising
  agent observed it over 9P. X11 reported A B A twice. The built-in
  client exercised two actions and saw A B A B twice. Each run
  required closure of both streams on stop and a clean checkpoint for
  each Session. The second admission used attempt 3, credential 1 and
  the original scope and expiry. It needed fresh proof, approval and
  presentation. The single-Session default also passed.

## Presenter lifetime on crunch, 2026-12-20

After `4dac6d2fa`, Session pins the process at the other end of the
owner console during admission. The [grant](../../../crates/sophia-runtime/src/control/operator.rs)
also watches the process for each display at commit. See
`~/.local/state/t331/t364-console-r1Gyq1qc/`.

In the [presenter exit test](../../../crates/sophia-session/tests/support/operator_owner.rs)
a child created the pair and passed both endpoints to the test parent.
The child exited with a complete enrollment confirmation queued in
one case, and after a successful command catalog read in another.
Session refused the confirmation. The active client lost access without
an intervening Session poll. In both cases the owner endpoint could
still write after refusal. The test deliberately retained copies to
distinguish process exit from EOF. It cannot prove exclusive custody
during the creator's lifetime.

`custody-desktop.log` records the cross-namespace socket with the
test launcher outside the sandbox. Both SDK clients and the built-in
client passed focus, inspection, stop and cleanup. These checks used
simulated outputs and no host devices.

`custody-01.log` records eight runtime lifetime tests and 21 automatic
Session admission tests, followed by strict Clippy for both crates and
the layout check. All passed. Eight additional entry points were marked
ignored, including separately spawned children and the SSH fixtures.

## Owner console on crunch, 2026-12-20

After `932087c75`, [Session](../../../crates/sophia-session/src/operator/admission/owner.rs)
owns the private request and decision check. The disposable signer worker
no longer receives the console. The [launcher](../../../tools/check_operator_desktop.py)
checks the full expected fixture, including the host key digest, lock
epoch, principal kind and number, desktop, consent and requested actions.
It explicitly confirms enrollment, approves one invocation and acknowledges
the indicator. The [console contract](../../sophia-operator-security.md#local-owner-console)
describes the limits of this channel.

In `~/.local/state/t331/t364-console-r1Gyq1qc/`, `owner03.log` records
the [decision tests](../../../crates/sophia-session/tests/support/operator_owner.rs)
and [restart check](../../../crates/sophia-session/tests/support/operator_restart.rs).
An approval in fragments waits for completion. A refusal, wrong verb,
stale receipt, extra data or EOF prevents approval. Closing the owner
socket ends commands without waiting for another Session turn. Explicit
stop prevents another standing invocation, and an admission receipt
cannot acknowledge the indicator. The new Session can bind a fresh
console before its first attempt despite a restored attempt counter.
It refused Writer and granted only Reader's original scope after fresh
proof, standing invocation and indicator acknowledgment.

The final source hashes are in `owner.sha256`. In `owner-final.log` all
20 automatic admission tests and the device-hidden Session library suite
(1,357 passed, 94 ignored) passed. Strict Session Clippy, layout,
workspace formatting and launcher review tests passed. The C and Rust
peers each produced X11 focus A, B, A and the built-in client produced
A, B, A, B. Inspection, withdrawal and cleanup passed in all three runs.

The owner is a test launcher outside the disposable Session. The decision
channel requires trusted endpoint custody. No production launcher or
protected human input source has been qualified here.

## Owner loop presentation on crunch, 2026-12-20

After `b57489928`, [Session control](../../../crates/sophia-session/src/live_session/control.rs)
drives the review and indicator. The host gets a borrowed receipt only
after all current heads show the notice. The admission methods that
skip presentation now exist only in the component test build.
The installed startup path still supplies no trusted owner. The
disposable host supplies the two simulated outputs. The native adapter
compiled but has no hardware result.

In `~/.local/state/t331/t364-display-euQA8u8L/panel-03.log`, the
[delayed output test](../../../crates/sophia-session/tests/support/operator_presentation.rs)
withheld the second completion first during review and again for
the activity indicator. Neither first completion sufficed. Removing
the fully retired indicator before issuance ended the attempt.
All sixteen automatic admission tests, source layout and strict Session
Clippy passed. Earlier iterations failed to compile, triggered a
needless borrow lint and put test hooks in production files. The
source layout ledger is unchanged.

The final run in `panel-final.log` checked the source hashes, launcher
review controls and both SDK command clients with the external WM.
The independent X11 witness saw A, B, A for each peer and A, B, A, B
for the built-in client. All three passed stop and cleanup. Both
supervised takeover runs passed. The device-hidden Session library
suite passed 1,353 tests with 94 ignored, followed by workspace
formatting. The full workspace check below predates this integration.

## SDK desktop actions on crunch, 2026-12-20

After `9697af14f` the private test host ran the C SDK at
`83449d4be60d360521ab2132d20a99d02e1f9711` and Rust SDK at
`5eef1115652352f16a74b0fbbe6388c4ddd51a36`. These are local test
revisions. Neither dependency pin changed. Evidence is under
`~/.local/state/t331/t364-display-euQA8u8L/`.

In `desktop-sdk-live.log` each peer discovered a one-command grant,
refused logout locally and required a committed `focus-column-prev`.
The agent saw focus move from 2097154 to 2097153 over 9P inspection.
The independent X11 witness saw A, B, A. The supervisor kept the
command socket open through the peer's exit, checked it was still
quiet before stop and observed closure after stop. Inspection also
ended. The built-in client produced A, B, A, B. All three Sessions
reported clean shutdown. This uses the test host, isolated fixture
identity and external WM. The SDK peers handle only commands here.
This does not qualify an installed operator or physical input.

The runner rejected two actions before launch (`two-actions.log`).
With `/usr/bin/true` replacing the peer, the child exited zero but no
change was observed. Inspection closed with a broken pipe before the
expected focus timeout and the stop assertion also failed because the
grant was already gone (`no-action.log`). This negative run establishes
refusal, with no clean stop result.

The first C suite stopped on a portal handoff child's exit status.
Three isolated reruns and the full suite passed without edits. The
cause remains unknown. The Rust SDK passed 1,086 tests, strict Clippy
and formatting. See `desktop-sdk-check.log` and `desktop-sdk-retry.log`.

Both supervised owner runs, strict Session Clippy and layout passed
in `desktop-sdk-focused.log`. The device-hidden workspace rerun with
`RUST_TEST_THREADS=6` passed `cargo-slot sophia cargo xtask check`
including the notification peers and all six scanout archive checks
(`desktop-sdk-workspace.log`). There was no device for buffer-age
equivalence or GLX/EGL first-frame and pixmap-export pixel checks.

## Relay lifetime on crunch, 2026-12-20

The changes after `653442c38` require an idle lifetime channel for each
relay transport. Local evidence is under
`~/.local/state/t331/t364-display-euQA8u8L/`.
The [runtime checks](../../../crates/sophia-runtime/tests/operator_lifetime.rs)
end a prepared command and combined inspection at disconnect. Unexpected
data on the watch ends an inspection-only grant. The [Session tests](../../../crates/sophia-session/tests/support/operator_presentation.rs)
lose the relay before a challenge, after proof, before the indicator
and after issuance. Ending the enrollment channel leaves a separate
admission intact. See `relay-check.log`.

The [independent peer check](../../../crates/sophia-session/tests/support/operator_ssh.rs)
uses two real SSH transports over socket pairs with no listener.
`SOPHIA_OPERATOR_SSH_PEER` still checks the original proof exchange.
For `SOPHIA_OPERATOR_SSH_WATCH_PEER`, use the version in `ssh-watch/`.
It receives two private descriptor numbers in `ENROLL_WATCH` and
`ADMIT_WATCH`. After both endpoints of each round return, the fixture
shuts down writes on that round's watch. After round two it sends
`X` on stdout and stays alive until Session confirms refusal with
`X` on stdin. The peer runs under a timeout supervisor. Shutting
down writes also signals loss through the supervisor's duplicate.
`relay-peer.log` includes the source hashes, signing vectors, negative
key checks and the command refusal before relay exit.

`relay-final.log` records eight runtime tests, fifteen automatic admission
tests and both independent SSH exchanges. Both supervised SDK command
peers passed. The separate X11 witness confirmed every focus change in
two and eight action runs. Each SDK window peer completed five deliveries
to the private mailbox and encountered all four expected refusals.
Strict Clippy and layout checks passed.

The first device-hidden workspace run in `relay-workspace.log` stopped
at `protected_notification_rust_peers`. Its child received an unavailable
recipe. Two isolated runs passed (`relay-notification.log`). The cause
of the first failure is unknown.

The fixture reports an orderly close. A deployed relay must also detect
transport failure and channel loss promptly. This trial supplies no
installed SSH service, network failure timing, stream forwarding or
physical takeover evidence.

## Signer and driver replacement on crunch, 2026-12-20

The follow-up to `b2208b1ee` uses the same evidence directory as the
separate signers below. In `restart-both.log` both protected processes
were replaced. A trusted test launcher kept separate key directories
on a temporary filesystem and reopened the policy by receipt. Each
new launch mounted just its own test key directory read-only. Both
keys and policies matched the originals. Session refused the withdrawn
agent's admission and re-enrollment before sending a challenge. It
rejected the surviving agent's old approval. Only a new signature and
review on a fresh seat led to a working grant.

The fixture reconstructs Session and Factotum in the test owner and
starts new supervised OS processes for the agents. It does not restart
an installed desktop. The fixture controls all mounts. It supplies no
evidence for persistent storage on a personal desktop.

The [driver replacement test](../../../crates/sophia-9p-authority/tests/support/driver.rs)
creates two services in succession with the same seat, Session, client
and 9P connection number. The first grant cannot revoke its successor.
The old window cannot retire or read the new target and a late key pulse
cannot reach it. Window numbers and grant generations now advance across
service replacement within a process. After process exit the connection
and its authority are gone. No wire record changed.

See `replacement.sha256` for the final sources. After extracting the
exercise helper, `restart-recheck.log` covers the signer restart, all
fourteen automatic admission checks, Session's window driver tests,
the two independent driver peers, focused strict Clippy and the layout
check. The full workspace result below predates this follow-up.

## Separate signers on crunch, 2026-12-20

The [signer trial](../../../crates/sophia-session/tests/support/operator_signer.rs)
extends `f56a17c95`. Evidence is under
`~/.local/state/t331/t364-display-euQA8u8L/`. See `signer.sha256`.
Two concurrent protected launches ran the same test binary. Each
generated a different key inside its own domain. The harness checked
the UID and PID on each private rendezvous against supervisor evidence.
The signers reconstructed their own fixed command scope and used
the registered launch generation. A request for either enrollment
over the sibling launch failed before a challenge.

In `signer.log` the parent consumed the grant. In `signer-handoff.log`
each child received its own command stream and read the exact catalog.
The final `signer-check.log` requires the child's next read to fail after
removal and **before** revoking the launch. Both child processes exited
successfully. All fourteen automatic admission tests and strict Session
Clippy passed with devices hidden and only loopback networking.
`signer-workspace.log` records a separate device-hidden `cargo xtask check`
pass, including all six archived scanout checks. Neither device pixel
check ran. The link and context checks passed in `signer-docs.log`.

The harness preauthorizes a fixed test workload and uses the simulated
presentation fixture. The keys die with each process. This test does
not exercise persistent key custody, independent enrollment verification,
human approval, application input or installed Session configuration.
The restart case below still uses the in-process test signers.

## Approval continuity on crunch, 2026-12-20

These changes extend `707f808a7`. Local evidence is under
`~/.local/state/t331/t364-display-euQA8u8L/`. See `continuity.sha256`.

The first new mirror test tried to present a notice after locking the
fixture. Moving lock to the end corrected the setup (`visibility.log`).
The [Session check](../../../crates/sophia-session/tests/support/operator_presentation.rs)
then exposed an old frame satisfying a reinstall of the same request
before all heads repainted (`visibility2.log`). Each installation now
gets a fresh compositor generation. An owner decision also needs the
original installation to have stayed visible since the first receipt.
The check covers a second display, a missing initial receipt and
replacement before approval or before indicator acknowledgment.

`visibility3.log` covers two backend tests, thirteen automatic admission
tests and strict Clippy with devices hidden and only loopback networking.
Two protected instances of the same sleeper ran concurrently with
different launch principals. Session refused the sibling launch for
the enrolled agent, an SSH connection with the local agent's key, a
second agent claiming the same local launch and a local client claiming
human status. Retiring the sibling left the approved grant working.
The checkpoint test refused a different SSH host after restart.
The test process still supplies the local signatures. No signer isolation
or human confirmation follows from these tests.

`continuity-interop.log` covers the offline Go vectors and SSH peer,
both supervised SDK command clients and the separate window driver peers.
The two and eight command desktop runs each matched the independent X11
focus sequence and reported clean teardown. The console still acknowledges
a fixed test request on simulated heads. No installed grant was issued.

## Private window driver on crunch, 2026-12-20

The [v1 file contract](../../sophia-driver-files.md) at `dace478c3` is
copied byte for byte into the two signed SDK revisions on
`dev/t364-operator`. The C revision is
`912bc61ccb80fd57fd9cc0d5dc5bb2cafbac7e3d` and the Rust revision is
`5f60fb3255d575bd5fc1a7ce09c620919e5b7104`. Both reject foreign opens
locally. Closing a C open invalidates its copies. Rust's pipeline adds
a directory reply variant. Check exhaustive matches before updating
the vendor pins. Neither pin has changed.

Evidence under `~/.local/state/t331/t364-display-euQA8u8L/` extends
Sophia `9651a43bd`.

* `sdk-c2.log` and `sdk-sanitize.log` cover the C suite and the driver
  under AddressSanitizer and UndefinedBehaviorSanitizer. `sdk-rs.log`
  covers the Rust workspace, formatting and strict Clippy.
* `matrix.log` covers the [driver](../../../crates/sophia-9p-authority/src/driver.rs)
  and [wire tests](../../../crates/sophia-9p-authority/tests/support/driver_socket.rs).
  A write reserves one cell and one bounded queue entry. Clunk, flush,
  competing reads, partial delivery, expiry, retirement, lock, revocation
  and disconnect exercise distinct outcomes. The journal retains the
  last 256 decisions and counts overwrites. It records identity, opaque
  target, synthetic origin, kind and decision, without event payloads.
* The [Session test](../../../crates/sophia-session/tests/support/window_driver.rs)
  starts each independent SDK peer on an inherited socket. The test
  supplies admissions, presented layers, focus and the namespace switch.
  [Session](../../../crates/sophia-session/src/live_session/input/window_driver.rs)
  checks the committed route and uses Engine's hit test at delivery.
  Both peers saw one window and five applied results in sequence.
  A recipient in the test maps the key through the US keyboard layout
  and checks the press, drag beyond the left edge and release. The other
  namespace received nothing.
* Four deliberately failed peer runs per SDK exercise the keyboard grab,
  a covering layer before the click, withdrawal during a held key and lock
  during a drag. Check the enclosing test result. It requires the expected
  terminal decisions and only the original recipient's owed releases.
  The two authority tests for physical contributions and saturation use
  scripted sources.

The follow-up on `37a1dfb6b` uses the sources in `switch.sha256`.
In `slots-repeat.log` the real Session XTEST admission policy and
the driver service share a seat. Sixteen XTEST connections leave no
driver slot. Releasing one admits the driver and a further XTEST
admission fails. Closing the namespace invalidates queued X work at
the routing check and retires the driver. Reopening does not revive
either. This does not test withdrawal after the X routing check or
clear XTEST holds in a running desktop.

Both SDK runs in that log also exercise withdrawal during repeat.
The test clock advances to the first pulse before withdrawal. The
recipient sees one repeat and the owed release, then no further pulse.
A separate check rejects a late pulse after another press of the same
key. The focused suites and strict Clippy passed. An earlier workspace
run (`driver-workspace.log`) reached rustdoc while the dependency graph
was changing and failed there. The device-hidden rerun with the source
held fixed passed `cargo xtask check` (`switch-workspace.log`). All six
archived scanout checks passed. The run supplied no new device pixel
evidence. `switch-pins.log` verifies the signed SDK revisions and identical
copies of the driver contract.

Reproduce with `cargo-slot sophia cargo test -p sophia-9p-authority`.
For each built peer set `SOPHIA_WINDOW_DRIVER_PEER` to its absolute path
and run `cargo-slot sophia cargo test --all-features -p sophia-session --lib independent_window_driver -- --ignored --nocapture`
in a disposable device-hidden test environment.

This is an in-process delivery queue for confined targets on one ordinary
output. It refuses transformed targets and pointer delivery with shell
content. The fixture supplies independent authorization. No listener,
installed operator grant, XTEST admission or application input stream
comes from the trial. Still open are authenticated grant integration,
actual X11 and native client effects and
the installed-session checks. The timeout in tests is a fixture value.
Choose a production interval from delivery measurements.

## Presentation and restart on crunch, 2026-12-20

These checks extend `dcc966d24`. Local evidence is under
`~/.local/state/t331/t364-display-euQA8u8L/`. See `sources.sha256` for
the implementation and test identities.

* The [notice tests](../../../crates/sophia-backend-live/tests/support/lifecycle_tests/session_notice.rs)
  use two outputs with two heads each. The final mirror must retire the
  correct frame. Replacement even with identical text, clipping, recovery,
  a stale snapshot after CPU retirement and lock all prevent a receipt.
* `joined3.log` covers the backend and twelve automatic admission checks.
  [Session](../../../crates/sophia-session/src/operator/admission/display.rs)
  requires separate review and activity receipts. Losing the notice ends
  activity even without an admission poll. The launcher also has to remain
  present. Neither can stand in for the other.
* The [restart test](../../../crates/sophia-session/tests/support/operator_restart.rs)
  grants Reader and Writer in turn, removes the active Writer and opens a
  new Session from the committed checkpoint. Neither stream, indicator,
  statement or recorded signature grants access. Writer stays revoked.
  Only a fresh proof restores Reader's narrower access. This uses two keys
  in one executable and reconstructs Session in one process. No external
  account participates or was changed.
* `desktop-full.log` includes the independent X11 focus witness, one, two
  and eight command runs, refused commands, missing evidence controls,
  both supervised SDK command peers and the independent SSH proof peer.
  Withholding presentation prevented issuance. Three post-grant display
  disconnects ended the trials with a failed channel as expected.
* `workspace2.log` records a passing device-hidden `cargo xtask check`
  after correcting the driver trial's test module declaration. All six
  archived scanout runs reverified. The gate skipped new device pixel
  evidence. `docs-final.log` records the note and anchor checks.

The protected composition uses simulated presentation completions alongside
the disposable X11 desktop. The launcher approves a fixed test policy by
script. These checks establish neither that a person saw or chose anything
nor physical scanout, input provenance, privacy or recovery on real heads.

## Owner display and stop on crunch, 2026-12-20

These changes extend Sophia `74d42527e`. The test owner runs outside the
agent sandbox. The [runner](../../../tools/check_operator_desktop.py) pins
the disposable key and preauthorizes only the scope in the invocation.
It displays the exact actions and inspection generation, acknowledges
activity before grant issuance and reports stop after withdrawal. The
active display owns a revocation handle to that one lease. Discarding it
also fences a prepared commit without waiting for the next Session poll.

Local records are under `~/.local/state/t331/t364-owner-ui-B6rNboxm/`.
See `sources.sha256` for the implementation and test identities.

* `watch.log` covers seven lifetime tests including display retirement
  between claim and commit, combined inspection and inspection alone.
* The same run covers the ten automatic admission tests. A stale
  display could neither open nor end a later grant. Changing the command
  subset, catalog generation or lock epoch before presentation prevented
  issuance. The local input test exercised motion and Pause in one batch,
  repeats, a different keyboard's release, device removal and ordinary
  activity. It observed withdrawal for just the stopped principal.
* `watched-ssh.log` covers an offline rebuild of the independent SSH test peer,
  the signed-statement examples and enrollment and admission over
  separate test transports. The peer received a working command stream
  after the test owner acknowledged the indicator. The initial build at
  the end of `watched-desktop.log` could not read VCS status in the
  scratch directory. The rerun used `go build -buildvcs=false`.
* The launcher originally displayed active status before it acknowledged
  presentation. Withholding the acknowledgment exposed the misleading
  status. The launcher now distinguishes readiness from grant issuance.
  With `withhold.py` the launcher reported armed, closed its channel
  before confirmation and failed the trial. Session issued no grant and
  the agent ran no command (`withheld.log`).
* Closing the display immediately after grant confirmation exposed a
  second gap (`display-loss.py`, `display-loss.log`). The agent read the
  command list before the owner detected the loss. Inspection failed
  on attach and no action ran. The lease now checks the private display
  channel directly on each access. `watch.log` includes a regression
  that closes the far end between reads without an intervening owner poll.
  In three reruns the agent failed to establish its command client before
  reading the catalog. The pre-grant disconnect also refused access
  (`loss-checks.log`, `display-loss-after-*.log`, `withhold-after-1.log`).
* `watched-desktop.log` covers the final launcher and test binary, including
  the separate owner runs with both SDK peers and the admission tests.
  One, two and eight actions passed against the Xlib
  witness. Two ordinary X11 clients also exchanged focus and returned
  to the original window (`apps-pair.log`). The two 9P streams refused
  further access after stop. Session reported clean teardown. As in the
  earlier baseline, the raw log from the missing witness check records
  authenticator closure and a stale WM reply during shutdown.
  `artifacts.sha256` identifies the local fixtures and executables.
* The final device-hidden `cargo xtask check` passed with six build jobs
  and umask 022 (`workspace-final.log`). All six direct scanout archives
  passed. Without a render node the check could not prove buffer-age
  equivalence or GLX/EGL first-frame and pixmap-export pixels.

The launcher assumes a trusted test harness. Its private console uses
scripted preauthorization and may be redirected. It cannot prove a human
saw a prompt or that a protected overlay covered an output. Pause was
tested with constructed poller records. This supplies no physical key
or GPU evidence. Locked admission and installed operator grants remain
disabled. The [t364 exits](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364)
still apply.

## Disposable desktop on crunch, 2026-12-20

With the test host based on Sophia `11a4ded7b`, run the
[desktop check](../../sophia-operator-security.md#disposable-desktop-check).
The read-only external WM came from release
`niltempus-22323d2dc94f5acfaffd`. Session, the metadata broker and Factotum
were built from the working tree. No installed Session took part.
Local evidence is under `~/.local/state/t331/t364-desktop-xgvLBh68/`.

The owner selected the Isolated profile, two settled windows and only
the requested policy commands. It enrolled a fixture principal and
approved a fresh ten-second grant after two Factotum proofs. The trusted
test relay lives in the Session process. Its pidfd and supplied channel
values cannot establish a real SSH connection or independent custody
of a protected signing key. The agent received the two live 9P streams
in a separate sandbox. No app socket, authority file, host control or
inspection endpoint was available there.

The agent compared the visible catalog to the exact approved subset.
For each command it checked the commit and then read fresh inspection
snapshots until focus moved. The X11 application independently reported
focus changes. The owner stopped the grant with both streams still open.
The agent could no longer read commands or walk to the snapshot.

The local `run` script pins the external WM and layout. It accepts the
commands to grant in execution order. With no arguments it moves to the
previous column and back. Set `ev` to the evidence directory above.
The following results use the same source
files identified by `sources.sha256`. See `artifacts.sha256` for executable
identities.

| Run | Result |
| --- | --- |
| `single.log`, `pair.log`, `alternating.log`, `replay.log` | One, two and eight actions committed. The two-window Xlib witness reported A then B on startup and one alternation per action. A new Session repeated the pair. |
| `apps.log`, `apps-pair.log` | With `--workload "$ev/two-clients"`, two separate ordinary X11 clients ran. Their supervisor sampled X input focus. It observed B to A and B to A to B in separate runs. Sampling can miss short transitions. |
| `silent.log` | Suppressing only the application report failed the runner despite a committed command, a successful stop and host exit zero. |
| `logout.log`, `not-in-the-catalog.log` | A Session operation and an unknown name each failed the scope check before a grant. |
| `domain.log`, `sdk.log` | All four sandbox selection checks passed. Both existing independent SDK peers passed the separate supervised owner check. They did not run in this new desktop fixture. |

The first workspace run caught duplicate sandbox selection. The next
flagged in-source test hooks. The final version keeps the fixture under
test support, with one private `OperatorHost` interface and one broker
launcher. The installed entry point supplies no host. The checks remained
unchanged. See `retested.log` for the final trials and `gate3.log` for
the passing device-hidden `cargo-slot sophia cargo xtask check` with
umask 022 and six build jobs. All six scanout archives passed. Buffer age
and first-frame pixel checks lacked a render device.

The successful runs ended with zero protocol errors, pending WM work,
actions and input. Session reaped the application groups and frontend
workers, revoked the namespace and removed X authority. After bounded
completion the authenticator reported `Closed` and the WM reported
`remote=116` during shutdown. See `silent.log` and the earlier
`baseline4.log` without an operator. No claim about clean client exit
follows from Session cleanup.

This supplies part of the [automation evidence](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364).
The test has no physical device, remote connection, protected prompt,
trusted indicator, independent physical stop, window input or release
acceptance. In particular it cannot verify a selector, a drag, the lock
screen or keyboard delivery. Keep those exits open.

## Launcher custody on crunch, 2026-12-20

The [checkpoint trial](../../sophia-operator-security.md#policy-checkpoints)
extends Sophia `2e8cdb235`. Run
`cargo-slot sophia cargo test --locked --offline -p sophia-session --features native-session --lib operator_admission`.
The seven cases in `custody-final.log` passed. The restart case runs
both ignored checkpoint helpers inside disposable user namespaces.
Only the outer test launcher needs permission to map its own namespace
UID zero into the nested writer. The first nested run failed at that
mapping in `custody2.log`. No host privilege or desktop device was used.

The writer enrolled two agents with Factotum and returned its digest
through a private test pipe. Neither directory was visible to it. The
launcher checked the saved bytes independently. Subsequent owners
restored policy, removed one agent and withdrew the other's standing
consent. A competing lock, excess permissions, a trailing receipt byte,
a mismatched digest and a stale policy all prevented restoration or
commit. Restoring even the last clean policy after interrupted ownership
failed because the receipt had already been consumed.

Under `~/.local/state/t331/t364-identity-1eFWI8N5/`, `custody.sha256`
identifies the three changed Rust files. The device-hidden
`(umask 022 && cargo-slot sophia cargo xtask check)` passed in
`custody-gate.log`, including all six scanout archives. The two live
pixel checks lacked devices. In `custody-peers.log` the offline rebuild
matched the original SSH peer hash. Both digest examples, the two SSH
proofs and the separate supervised C and Rust SDK runs passed again.

The fixture uses temporary filesystems. It checks ordering and refusal
after interruption, without simulating a power loss or a rollback of
both protected stores. It does not install a privileged service.

## Identity trial on crunch, 2026-12-20

Sophia was on `be405ffe4` with local changes. Evidence lives under
`~/.local/state/t331/t364-identity-1eFWI8N5/`. See `sources.sha256` and
`peers.sha256` for exact inputs. The signed trial revisions are Sophia
`2e8cdb235`, C SDK `b71e044d939ef8670ea74a0c97f7ee67f959c151` and Rust
SDK `a5b16cdf6a192b8093df676fb17cd0cc7dcb6970`. The SDK revisions are
on their respective `dev/t364-operator` branches. Release pins are unchanged.
The earlier trial sections below describe
the pre-authenticated grant owner at their respective revisions.

- `admission6.log` covers seven tests with the real Factotum export and
  supervised connection owner. A supplied test signer demonstrated
  rejection of the wrong key, channel, purpose, changed profile, old
  proof, late approval, lock round trip, expired credential and reused
  transport. Two agents sharing a process had independent permissions.
  Replacement retired the old key. The reapproval case failed before
  the fix in `reapproval-before.log`. After a stop the owner could
  approve a different catalog on the same key. An expiry extension,
  the old decision and reuse after removal were refused.
  A protected namespace client in
  Bubblewrap lost its retained command stream at registration withdrawal
  before process exit or another Session poll. The client was a sleeper.
  The signer was supplied by the harness.
- The checkpoint parent runs its child in a new user namespace with a
  private temporary filesystem. The trial restored only current policy
  across two Factotum owners, refused a removed key, cleared idle consent,
  closed the original stream and refused stale, abandoned or overly
  permissive files. This exercises a supplied checkpoint and receipt.
  It makes no claim of protection from a compromised launcher.
- `focus-final.log` covers the independent SSH peer, the two supervised
  owner runs, 19 runtime, Session and CLI cases and 103 Factotum tests
  including OpenSSH. Use the earlier C and Rust peer wrappers. The SDKs
  only consume admitted 9P streams. A test signer performs the proofs on
  each invocation. The separate command and observation checks passed
  again for each SDK in `sdk-direct.log`. After the reapproval change,
  the SSH and both supervised SDK runs passed again in `owner-final.log`.
  No SDK or vendored record changes were needed.
- The first lint run found a leftover import in the supervised owner
  fixture. After removal, focused all-feature Clippy passed with warnings
  denied in `clippy3.log`.
- The first workspace check reached the development seat bootstrap
  fixture in `gate.log`. The inherited `0002` umask created a group-writable
  test bundle. The bootstrap correctly refused that directory. All three
  bootstrap tests passed under `0022` in `bootstrap-022.log`. The host
  configuration and the bootstrap trust checks stayed unchanged.
- With devices hidden, `(umask 022 && cargo-slot sophia cargo xtask check)`
  passed on the final source in `gate2.log`. This includes the all-feature
  workspace tests, SDK checks, Clippy with warnings denied and six of
  six archived scanout runs. Neither buffer-age pixel equivalence nor
  GLX/EGL first-frame and pixmap-export pixels were exercised on hardware.

### Independent SSH proof

The retained `ssh-fixture/` source uses Go's SSH implementation and
OpenSSH signing. The temporary peer was removed after checking its
hash in `peers.sha256`. Build outside the evidence directory with
`GOPROXY=off CGO_ENABLED=0 go build -buildvcs=false -o "$peer" .`
from that module. Set `SOPHIA_OPERATOR_SSH_PEER` to the absolute path of
the resulting executable and run
`cargo-slot sophia cargo test --locked --offline -p sophia-session --features native-session --lib operator_admission::independent_ssh -- --ignored --nocapture`
in a disposable sandbox. For the recorded run the network was isolated,
devices hidden and temporary storage private.

The helper ran two SSH handshakes over Unix socket pairs with fresh keys
per run and a fresh transport per proof. Client and server independently
obtained the same 32-byte session identifier in each round. The client
derived the digest from its own channel and scope. The Session test sent
only the seat identifier, session generation, expiry and challenge. The
SSH peer supplied a signature to Factotum for enrollment and another for
admission. The test read the approved command list locally, then lost access
on relay exit. No command or pixel stream crossed SSH. Wrong host and
client keys were refused. No network listener, login or system SSH
configuration participated.

The independent Go encoder also reproduced both
[encoding examples](../../sophia-operator-security.md#encoding-examples)
in `vectors.log`. From `ssh-fixture/` run
`GOPROXY=off CGO_ENABLED=0 go test -v -run TestPrivateOperatorVectors`.

## Owner trial on crunch, 2026-12-20

Evidence lives under `~/.local/state/t331/t364-owner-8VPRuOI2/`.
The disposable owner uses Session's real command queue, proposal reducer,
layout, inspection publisher and a supervised C SDK policy process. The
fixture supplies two mapped surfaces and the Factotum test service. No
display server, physical input device or installed Session was involved.
The harness acts as the trusted relay and supplies its own pidfd. It
passes individual streams to the isolated SDK clients on standard input.
The separate lifetime tests bind a child process directly.

With `SOPHIA_OPERATOR_PEER` set to the isolated C or Rust peer wrapper,
run the device-hidden `cargo-slot sophia cargo test --locked --offline -p
sophia-session --features native-session --lib
live_control_tests::real_owner_commits_delegated -- --ignored`. The
default owner case uses the in-process administrative client. Only the
external cases exercise the two SDK readers against the inspection export.
The action changes the committed policy focus from surface 1 to 2. A
local interruption between proposal and commit cancels the return
action. The test calls the same interrupt method as the input loop. It proves
neither physical priority nor actual keyboard delivery.

Both clients passed in `sdk-final-c.log` and `sdk-final-rs.log`. For each
client the owner also ran three negative cases with the in-process command
client. A one-pixel move, local activity and an invalidated catalog all
left the commit serial and focus unchanged with no frontend controls
queued. The C policy peer checked every projection outcome before exiting.
Each SDK reader compared the resulting snapshots again. Three additional
runs per SDK passed in `repeat-owner.log` before the final helper extraction.

`focus.log` covers 48 top-level tests, including the five process lifetime
cases. `default-final.log` covers both default owner cases. The previously
existing policy recovery test passed in `recovery.log`. The SDK checks
passed in `sdk-c.log` and `sdk-rs.log`. Workspace formatting and focused
Clippy passed after correcting an unnecessary conversion. The first
builds also caught missing commit fields in fixtures and a closure borrow
in inspection startup. Use `sources.sha256`, `c.sha256`, `rs.sha256` and
`peers.sha256` for the changed sources and external clients. The base
commits are the same as in the initial evidence.

The first workspace gate reached the layout check and refused a 1,001-line
owner loop. Moving interruption to `LiveControlState` brought it to 999
lines. The device-hidden `cargo-slot sophia cargo xtask check` rerun passed
in `gate2.log` with unchanged layout limits and six verified direct scanout
archives. The gate reported no device for buffer-age pixel equivalence or
GLX/EGL first-frame and pixmap-export pixels. Neither is a physical pass.

## Enrollment boundary

The review in `consent-review.txt` identifies the existing pieces.
`NamespacePolicyConfig::select_application` chooses a recipe by catalog
identity. That name alone cannot distinguish accounts using the same
application. `WorkerAuthority` checks the current registration, ingress
and launch custody. Those facts end with the launch. The independent
grant recipe currently permits observation only. Keep it that way.

An approval that survives a restart needs a stable subject, its exact
approved actions, the disclosure scope and a trusted way to withdraw it.
Recheck the current catalog and launch at each invocation. A file editable
by the client cannot supply approval. Factotum's confirm path remains
closed without a trusted prompt. Until this boundary is resolved, do
not restore approvals from a process number, desktop file or account name
supplied by the client.

## Assistant consent follow-up on crunch, 2026-12-20

See `~/.local/state/t331/t364-policy-AJEigyhd/`. The first compile caught a
misplaced field in the CLI fixture. After correction the device-hidden
rerun passed 43 top-level tests across eight targets (`focus2.log`).
The namespace test ran its own child. Both isolated SDK peers from the
initial trial passed the separate operator test again. The SDK contract
checks, workspace formatting and focused Session and CLI Clippy passed.
See `sources.sha256` for the consent changes. The full gate and model
results below predate this change. The model excludes stored preferences.

## Initial evidence on crunch, 2026-12-20

The worktrees were Sophia on `be405ffe4`, C on `444bdc4` in
`~/dev/sdk-c-t364` and Rust on `3e6eb9e` in `~/dev/sdk-rs-t364`.
All three include local changes. The source manifests and logs are under
`~/.local/state/t331/t364-VoQAerHf/`. Use `sources.sha256`, `c.sha256` and
`rs.sha256` with the corresponding checkout. No vendor pins changed.

The independently built C and Rust SDK peers each attached to the real
exports, read the first snapshot, discovered just one command, rejected
logout, requested focus next and read a second snapshot with changed
focus. The fixture applied the change to its two-surface projection.
`interop.log` covers the initial run. In `isolated-c-3.log` and
`isolated-rs-3.log` each client ran under Bubblewrap with separate namespaces,
no home or host network, a cleared environment and only the binary, loader
and supporting libraries mounted. Each received the appropriate socket on
standard input. The first two launcher attempts failed before the C peer
started, first on namespace options and then on the library search path.

The C SDK check and Rust admin client tests passed. Focused Clippy passed.
Each SDK also passed all five host administration cases in
`admin-interop.log`. The five private runtime controls passed 30 consecutive
runs with five test threads (`repeat.log`).
The earlier overlapping builds in `unit.log` and `check.log` compiled test
sources against older library artifacts. The focused rerun in `unit2.log`
passed. The isolated runs also cover revocation after command preparation.

The device-hidden `cargo-slot sophia cargo xtask check` rerun exited zero
(`check2.log`). The gate checked the workspace, pinned SDK, Clippy, layout
and all six promoted direct scanout archives. It reported no device for
buffer-age pixel equivalence and GLX/EGL first-frame and pixmap-export
pixels. Neither GPU check has a result from this run. The separately built
operator peers ran outside that gate.

## Model and limits

The [remote control model](../../../validation/tla/OperatorRemoteControl.tla)
passed TLC 1.7.4 with four epochs, two connections, two attempts and one
effect. The standard one-head configuration visited 967,424 distinct states.
The second run increased only the head bound to two and visited 1,934,848.
With two heads and two queued effects TLC visited 11,905,280 distinct
states without an invariant violation. All eleven negative controls failed
their named invariants. The isolated operator block of `tools/check_tla.sh`
also passed. See `tla/`.
The first draft preserved grants after takeover. The checked model clears
grants and agent consent on takeover, lock and loss of the remote owner.

The model checks safety under those bounds. It does not establish that the
Rust implementation refines the model or that physical outputs stay covered.
The [trial contract](../../sophia-operator-files.md) grants no synthetic input
or pixels. Application delivery, trusted UI, media, remote authentication
and physical acceptance remain open.

## Native held input on crunch, 2026-12-23

Run `cargo-slot sophia tools/remote_login/check.sh --seat` in the
checkout. This boots a diskless guest with one virtual output. The
post-PAM test supervisor checks the launch, public fingerprint, Session,
lock epoch, credential, lease and single window before answering the
review. Approval is automatic. Neither human consent nor a physical
shortcut is under test.

On the development build, each key and drag case reached an applied
hold with another 9P record pending on the same grant. Guest pointer
motion ended access with `InputInterrupted`. Session lock entry ended
access with `SeatChanged` and no driver scene. Both paths required
`GrantEnded` for the queued record before the deadline. The X client
reported release before unlock. The scanout showed the released state
twice after unlock. With no motion the check reported expiry and the
trial exited unsuccessfully as required.

Development logs are in `~/.local/state/t331/t364-native-seat.1iEf8VcL`.
Early runs failed during fixture packaging, supervisor startup or the
approval exchange. The supervisor now redirects the inherited directory
descriptor, excludes session FIFOs and consumes the public identity
before reading review frames. `seat-10.log` lacked a cause check.
`seat-11.log` includes the cause and expiry control. These guest results
do not qualify hardware or authorize a visit.

## Guest review outcome on 2026-12-24

At `8fbc84fff`, a 300 ms guest approval hold ended before admission.
Session reported `why-hold-too-short`. The guest checks the terminal
modes and refuses a later approval stage in this case. This observation
adds no explanation for the earlier physical starts.

The one-head and two-head cases passed, eight cases each. The first
two-head attempt was interrupted without a recorded exit. Its result
is unknown. The workspace check passed on the same signed revision,
with 895 passing result summaries. The earlier layout failure on
`331225455` remains recorded. Signed evidence under `~/.local/state/t331`
on Crunch includes `t364-review-reason.Mq4ApfCS` for the failure,
`t364-review-reason2.1EpUF9RC` for the seat and interruption, and
`t364-review-reason3.IffBZAEi` for the two-head run and gate.
The merge at `f53058138` leaves the installed desktop at `63632cfcb`.
No further dedicated hardware visit is planned.

## Disposable frame pair on 2026-12-24

The pinned development launcher produced one stopped inspection session
and one stopped frames-only session. The latter returned serials 2 and 3
at 1280 by 720. Its entire JSON response measured 7,373,082 bytes.
The 6,309 ms elapsed time includes startup and shutdown. It cannot give
frame age, a sustainable rate or time between presentations. No frame
or input content was retained. The signed counters, command and binary
pins are in `~/.local/state/t331/t388-pair.0Wol5zSi` on Crunch,
manifest prefix `0176d3c4df8b`. This is the two-frame baseline for the
[t388 design](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t388).

### Integration check on Bean

At `f53058138` the offline workspace gate on Bean returned zero with
894 passing test summaries and no failed summary. This includes the
component and Narthex terminal reload controls and the refusal of
activation by a retired launcher. The device-hidden gate cannot establish
native pixel equivalence. The log on Bean is
`~/.local/state/sophia/integrated-f53058138.yleyr9zJ/full.log`, SHA-256
`b6305b58180b427e53ac2c0f2f1a4f0769be439197e272bb744a4a95e819e01c`.
