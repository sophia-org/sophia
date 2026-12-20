---
id: vup982br
date: 2026-09-25
kind: investigation
status: investigating
tags: [investigation, session, shell, lifecycle]
---
# Retained panel pixels can block fresh component admission after disconnect

## Current resumption

The [launcher startup check](#launcher-startup-december-19) reproduced
an accept timeout by delaying font discovery. The candidate negotiated
while discovery continued. Check the first launcher connection and the
first usable opening separately on the next installed release.

The [shutdown drain](#last-flip-before-revocation-december-18) now
gives a connected panel the rest of the existing deadline to
acknowledge its last outcome. All 345 presentations matched both
receipts in four software boots, including two late flips. After
[revocation](#last-flip-after-revocation-december-18), the owner can
settle a submitted frame but cannot deliver a receipt to that panel.

The [permit timing repair](#permit-age-at-startup-december-18) kept
the first grant through twelve ordinary guest boots and eight with
a pause. Preserve the strict rejection of late Begin. A pause after
submission can still outlast the permit. The original run 06 lacks
timestamps. Use the [permit trace](#permit-trace-december-18) if it
recurs.

The [hotplug drain](#draining-during-hotplug-december-18) kept
new candidates off heads awaiting a rescan. All 259 receipts matched
in three revision 10 guests. Keep the [physical check](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md#hotplug-package-december-18)
separate from the [transition tests](#acceptance-review-december-18).

The [runtime deadline check](r38llczz-copying-an-xdnd-drop-after-the-source-pointer-lease-ends.md#shutdown-while-both-clients-are-still-mapped)
also covers WM replies and native retirement with two mapped clients.
Two further guests held a key through shutdown and observed its release.

The [t262 proposal](../decisions/zfy6k1ex-reject-a-late-shell-candidate-that-names-its-expired-permit.md)
leaves current revisions unchanged. The [pending limit repair](#pending-slot-ownership-december-18)
prevents two grants claiming the last slot. The transport now
[reuses a reply credit](#replacement-credit-december-18) on replacement.
It also [waits for journal handoff](#grant-after-journal-handoff-december-18)
when queued replies alone prevent a grant.
The [output growth test](#permit-progress-under-pressure-december-18)
now reaches 16 outputs on the original grant. Session leaves room for
a ready permit and accepts cancellation at full capacity.
The [shutdown test](#last-flip-after-revocation-december-18) now includes
native detach. Session accounts for completed frames before it clears
the projections. Keep the receipt check strict during topology changes.
Keep separate credits for late replies in the proposal. A
[shared credit](#one-shared-rejection-december-18) delayed a valid
candidate until expiry. The proposed 16-output case still
exceeds 64 records. Admission across output changes remains open.

[Independent stream progress](#independent-output-progress-december-18)
and [launcher revocation](#pending-event-read-december-18) have separate
coverage.

## Reconnect with a full reply budget, December 19

The [pressure test](../../../crates/sophia-session/tests/support/component_reconnect/budget.rs)
now runs three connections on the same owner for each of revisions 10
and 13. Each grows from one output to sixteen with 47 image releases
still owed. At 64 response records the peer replaces the last demand
and cancels the first permit. It reads the cancellation and the new
grant, then drops with one permit and fourteen demands outstanding.
Collection reaches zero and the old key no longer works. Each successor
repeats the full load. These are private connections with a supplied
backend. The extra late-reply credits in the proposal remain untested.

In two software guests, Sophia `e5132c4b9` and Lom `dd1f45a` ran the
revision 13 panel without direct GPU access. The guests removed and
returned output 2 at different clock phases. All 87 and 88 panel
receipts matched presentations. The verifier joined 110 and 111
scanout retirements, with peak observed backing of 491,520 bytes
and no pending acknowledgement. The clock changed on each present
output in all three phases.

On crunch, `~/.local/state/t331/overnight-2cPxADUT/lean/` holds the
records. The sibling `pinned/` profile uses the same executable and
requests direct access. It passed the offline profile and launch
checks with devices hidden. Automatic HDMI detection, real adapter
selection and physical retirement still need the attended check.

## Earlier recovery checks

The [retirement trace](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md#native-retirement-tracing-december-18)
matched all seven panel presentations through release on two virtual
outputs in runs 02 and 03. Both committed action 13 after unlock and replaced
bar grant 1 with 3 and then 5. The launcher reported a phase 3 service
failure during both transitions. Grants 4 and 6 negotiated afterward.
Run 03 also logged that failure at shutdown, before native drain.
Both Sessions reached quiescence and clean shutdown. Neither log
identifies the launcher's stream error.

[Two full software guests and 24 startup checks](#startup-ordering-december-18)
kept the first panel grant. The failure in run 06 remains open. On
recurrence, check for a panel receipt for generation 3 and a native
binding for generation 4 before the failure.

[Journal revocation](#journal-revocation-december-17) now preserves final
custody when Session replaces an endpoint. Two software runs matched
all seven panel presentations per run. The launcher still reports a
service failure on a stale stream.

[An idle panel now accepts a fresh click after unlock](#idle-panel-input-after-unlock-december-17)
without a new frame. The cover breaks pointer continuity even when the
same presentation returns.

[Lock coverage](#panel-cancellation-under-lock-december-17) now cancels
unsubmitted bar and dock candidates. In two software guests, both clients
kept their grants until unplug. The panel resumed on both outputs after
unlock. A submitted frame still needs real feedback or teardown.

An output can now [queue its next frame request](#standing-demands-december-17)
while it holds a permit. Other outputs with room can proceed.

Session now accounts for [late presentations](#late-presentation-after-revocation-december-17)
on disconnected grants before backend shutdown.

The [KVM recheck](#stale-panel-feedback-december-17) kept the first
panel grant until lock. The intermittent startup failure in run 06
remains unexplained. A recurrence now records the stage and each
output's pending and presented generations before the grant retires.

The compositor [withdraws a disconnected launcher](#disconnected-launcher-december-17)
even when its monitor survives. At lock entry Session revokes both
[launcher Enter](#pending-enter-at-lock-december-17)
and [pending shell clicks](#pending-clicks-at-lock-december-17).
It [rejects requests for a previous attachment](#returning-output-identity-december-17)
and [retires submitted and displayed frames](#release-before-feedback-december-17)
when their output changes or disappears. An idle panel can
[change scale](#scale-and-allocation-replacement-december-17),
[resize or disconnect](#idle-panel-resize-and-removal-december-17)
while another output is busy. [A reconnect after output return](#reservation-after-output-return-december-17)
now replaces the old reservation on presentation.
[Three KVM runs](#virtual-output-loss-december-17)
covered the surviving output, the returning output and loss of both.
Next for
[t100](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t100),
keep the strict startup check. If the panel restarts, match
`candidate_stale` and `panel_feedback` by slot and both epochs before
investigating the failing operation. [Run 06 accounted for the retained
images](#initial-panel-feedback-december-17). Physical multi-monitor
acceptance remains open.

## Permit progress under pressure, December 18

Two private 9P tests in
[the Session budget suite](../../../crates/sophia-session/tests/support/component_reconnect/budget.rs)
reproduced two ways to lose a panel before any permit expired.

* At `1784042e5`, 60 acknowledged images still owed release. Two
  demands and the first grant filled the 64 records. Even after the
  grant entered the journal, its two future replies left only one
  credit free. Session tried to issue the next permit and revoked
  the connection. In `53ce830dc` the selector waits while an earlier
  permit, assembly, pending frame or submission can settle. Cancelling
  permit 1 lets Session issue permit 2 to the other output. The
  [runtime test](../../../crates/sophia-runtime/tests/support/shell_control_budget.rs)
  also checks expiry with a full journal and limits in records or
  bytes. A direct attempt without room still fails. Two standing
  demands and three credits still produce a hard refusal.
* With 47 images held across growth from one output to 16, taking all
  16 demands left only one credit and no frame in flight. The first
  repair still revoked the connection. With 46 images it advanced.
  In `ca988deeb` the [demand reader](../../../crates/sophia-runtime/src/shell_transport/content_candidates.rs)
  leaves the last new request on the wire when taking it would prevent
  a ready grant. After handoff the final demand can stand alongside
  permit 1. All 64 credits are then occupied. The peer replaces
  demand 16 with withdrawal 17 and cancels permit 1. Both operations
  use credit already held. The peer reads the cancellation before
  permit 2 for withdrawal 17. Fourteen demands and all 47 images remain.

The three pressure cases passed 20 consecutive runs. The fixture uses
one-pixel sealed images and logical outputs. Both SDKs continue to
send and receive the same records. The changes affect when Session
takes a request or issues a grant. They grant no extra time to a
late candidate and add no queue space. There is no evidence that
these capacity failures caused startup run 06.

### A limit for the proposed expiry change

The proposed saved IDs keep credit after the timeout reaches the
journal. The current revision frees that credit. Consider a component
with 31 persistent obligations and 15 saved IDs. Sixteen demands
bring its total to 62. Grant the output without a saved ID first.
After handoff, one more demand for that output fits alongside its
permit. Let the permit expire unused. After the timeout drains, 16
saved IDs and 16 demands still occupy 32 credits. Together with the
original 31 that leaves one free, with no earlier frame to settle.

In the count model, 30 persistent obligations leave two credits free
after settlement for every output count up to 16. Count outstanding
releases across attachment changes. Sizing for one output at startup
would allow 60 persistent obligations and could strand a later output.
This bound assumes the journal drains and outstanding frames settle.
It says nothing about their deadlines or a stalled renderer. The
earlier 65-record estimate concerns granting during overlap.

On crunch, `~/.local/state/t331/t100-capacity-tWLnWeYt/` holds the
before and after logs, `sixteen.rs`, the count model `growth.py` and
the software guest evidence. The model checks 85,272 combinations of
counts. Its saved IDs are hypothetical. The Session tests use existing
revisions and exercise no new protocol.

### Startup and shutdown on the release build

Four software KVM boots of `ca988deeb` (SHA-256 prefix `fb55cf799351`)
kept panel grant 1 on both outputs and committed launcher action 176.
The ages of permits 3 and 4 at Begin ranged from 0 to 19 ms. These
boots stopped after startup. None delayed Session deliberately.

Two longer runs on the same binary completed monitor removal,
return and shutdown. Both showed clock changes on each active
output. Only the second passed the full receipt check.

* In `final/clock/01-guest.log` lines 659–665, Session bound
  candidate 68 on output 2 of grant 3. The kernel completed native
  frame 76 and Session removed framebuffer 42 before reporting a
  drained suspend. Neither Session nor the panel reported a
  presentation for 68. The other 86 bindings matched. Quiescence
  and cleanup passed. A kernel completion during shutdown does
  not establish delivery of a presentation receipt.
* In `final/clock/02-guest.log`, all 85 bindings matched. There were
  80 retirements on replacement, three on topology changes and two
  at shutdown. The unchanged checker rejected 69 altered or mismatched
  inputs. Both runs used software rendering with panel GPU access
  denied. The first run remains incomplete.

### Last flip after revocation, December 18

The [owner loop](../../../crates/sophia-session/src/live_session/owner_loop/completion.rs)
revokes component connections before draining native scanout. A flip
can land during that drain. The old connection can no longer read a
receipt. The [outer cleanup](../../../crates/sophia-session/src/live_session/component_lifecycle.rs)
settles retired submissions before dropping the backend, but by then
[native detach](../../../crates/sophia-backend-live/src/production_visual_runtime/native.rs)
has cleared the projections used to identify a presentation.

The first [private 9P test](../../../crates/sophia-session/tests/support/component_reconnect/reservations.rs)
in `1089998e9` stopped the fixture without detaching. The test passed
with the projection still readable. Adding detach left one completed
submission for the backend-drop failure path. The original test logs
are under `~/.local/state/t331/t100-shutdown-M6FJcAtx/` on crunch.

Session now checks retired grants after the drain and before detach
on shutdown, monitor changes and seat release.
Only matching presentation evidence can settle the submission. The
revised test simulates a completed frame with either a drained or a
timed-out backend. Both leave zero submissions for backend drop.
Without completion, exactly one survives until that drop. Every case
ends with empty projections and no outstanding obligations. The old
connection stays revoked. The SDKs and wire records are unchanged.

On crunch, `~/.local/state/t331/t100-native-AYueFlaZ/` holds the failed
control, the revised tests and two-output software KVM runs with
release binary SHA-256 prefix `4fcab18437d4`. In `guest/02.log` and
`guest/03.log` the guest paused Session for 2.4 seconds after binding
candidate 4 on output 2 of grant 1. Kernel completion for native frame
14 and 16 respectively preceded one `retired_presentation` record per
run. Neither client received a presentation receipt for that frame.
Both runs drained and cleaned up. In `guest/01.log` the pause came too
late and the panel had already received the receipt.

The diagnostic records settlement on a retired grant. It cannot prove
which native frame carried the candidate or that the client saw it.
The earlier trace for frame 76 lacks the ordering evidence needed to
identify the cause of the missing receipt.

In an unpaused run, `clock/01-guest.log` lines 203–213 show another
boundary. During monitor return, native owner 2 bound frame 9 to
candidate 6 on grant 2. There is no corresponding native completion
in the log. Session recorded the retired presentation after publishing
the replacement topology. Only 85 of 86 bindings matched both receipts.
Keep this run incomplete even though the topology and pixel checks passed.

In `clock/02-guest.log` all 87 bindings had Session receipts. The panel
recorded 86. On removal, frame 25 on native owner 1 completed for
candidate 15 on output 1, grant 1. Session presented it, but the panel
did not log a receipt. The pixel check stopped at the unequal sets.
Both unpaused runs used the first build, which observed shutdown only.

The final build (`64369f6cf378`) observed all three detach paths.
In `guest/04.log`, kernel completions for frames 13 and 14 preceded
settlement of candidates 3 and 4 on the two outputs. Session drained
and shut down cleanly. In `clock/03-guest.log`, removal and return
settled and all five clock comparisons passed. Of 90 bindings, 89
had both receipts. Lines 677–681 show native owner 3 binding frame 76,
the kernel completion and settlement of candidate 68 on output 2
under retired grant 3 at shutdown. The panel received no final
receipt. The strict receipt check correctly failed. This run shows
why settlement and delivery need separate evidence. It leaves the
earlier frame 76 unexplained.

## Last flip before revocation, December 18

A live panel could miss its last presentation. On crunch,
`~/.local/state/t331/t100-drain-C4l8Q9gt/boundary/02-guest.log`
records the race in `899440d7f`. Session began shutdown at line 660.
It bound grant 3, output 1, candidate 67 to native frame 75 at line
661. The kernel completed the frame at line 665. Session reported
quiescence at line 666, five milliseconds after shutdown began.
Neither Session nor the panel reported presentation. The other
85 candidates matched. Both topology changes and all five clock
comparisons passed, so those checks alone would have missed the loss.

The [owner loop](../../../crates/sophia-session/src/live_session/owner_loop/physical_input_loop.rs)
visits shell roles before native service. The final flip can clear the
last native obligation after that visit. Session now counts that
change in the retirement serial as pending work. It also counts
records the next wire turn can publish. A closed peer or full journal
cannot keep this count positive. During shutdown the component and
metadata shell services report existing completions without admitting
another frame. The two-second shutdown deadline stays in force.

In `after/06-guest.log`, the first repair let Session report the
presentation at line 664, one line after the kernel completion.
Session finished draining within a millisecond. The panel reported
only 85 of the 86 presentations. The log establishes a missing receipt.
It cannot say whether the application had already read the record.

Publication in the [9P journal](../../../crates/sophia-runtime/src/shell_transport/files/journal.rs)
and acknowledgement by its reader are separate events. The journal
now remembers the sequence of the last candidate or frame outcome.
An acknowledgement covering that sequence releases transport custody.
Only the panel's own record can confirm that it processed the outcome.

At shutdown a connected reader has the rest of the existing two
seconds to acknowledge its latest outcome. A slow reader can use
that entire interval. Session still completes at the deadline if
only that acknowledgement remains. In that case the completion
record says `outcome_ack_pending=true`. The check excludes a closed
connection, a blocked journal and a retired role, so a false value
alone cannot establish delivery.

The [private 9P tests](../../../crates/sophia-session/tests/support/component_reconnect/reservations.rs)
leave a second candidate queued behind the final flip. The shutdown
decision stays pending until the publisher runs, times out at the
original deadline if work remains and completes once the output
clears and the reader acknowledges. A missing acknowledgement alone
cannot extend the deadline or cause a shutdown failure. A separate
check revokes a role with a queued receipt. Removing
the new count made all three checks fail, including hotplug debounce.
The [journal test](../../../crates/sophia-runtime/tests/support/shell_file_journal.rs)
checks both record families, a stale connection and cumulative
acknowledgements. C and Rust clients use the existing records.

The four boots of `c37dfa68a` in `after/09` through `after/12` matched
all 345 bindings with both receipts and retired 435 framebuffers. In
11 and 12 the same frame 75 completed during shutdown. In both
logs lines 659–667 show the binding, shutdown start, kernel
completion, Session publication, panel report and clean drain,
in that order. The drain took 19 and 21 ms respectively. Each
boot passed all five clock comparisons and rejected 117 altered
logs. The retiring indicator channel reported `PeerClosed` on
removal in 09 and after shutdown completed in 09 and 11.

On crunch, see `~/.local/state/t331/t100-drain-C4l8Q9gt/shutdown/`
for `README.txt`, `compare.py`, `order.log` and `current.log`.
The guest delayed launch to place a clock update near shutdown.
It used virtual outputs and a CPU panel. Only a physical run can
check the GPU grant and what appeared on each monitor.

### When the reader pauses, December 19

Two more software guests paused the panel at the last native
binding. The pause began before shutdown. With a 450 ms pause,
the panel reported all 86 presentations. Session finished draining
in 366 ms with `outcome_ack_pending=false`. With a 2,150 ms pause,
Session finished at 2,000 ms with `outcome_ack_pending=true` and
cleaned up. Only the receipt for candidate 67 on output 1 was
missing. The normal receipt check rejected that run.

Both used the same releases as the four boots above. On crunch
see `~/.local/state/t331/t100-ack-kQ5ntjxk/README.txt`, run 02
for the long pause and 03 for the short one. The guest paused the
whole reader process. These times do not measure SDK latency.

## Draining during hotplug, December 18

On crunch, revision 10 run 02 under
`~/.local/state/t331/t097-ready-OiWtBH1I/clock/` recorded 87 Session
presentations and 86 panel receipts. Both topology changes settled.
The panel reported a refused transaction write. The trace cannot
identify the missing record or the reason for that refusal. Run 04
matched the receipts but still bound three new frames between notice
and quiescence when a clock update coincided with the rescan.

In `b3bb773fc` the [component service](../../../crates/sophia-session/src/live_session/component_service.rs)
continues reporting prior flips and servicing existing connections
during hotplug debounce. It starts neither a new component nor a new
frame on the outgoing heads. The [private transport regression](../../../crates/sophia-session/tests/support/component_reconnect/reservations.rs)
`hotplug_debounce_reports_the_last_flip_without_starting_another`
failed with Busy before the change. It now reports the first flip
once and revokes the queued work without a second submission.
The Session library passed 1,304 tests with all features, with 77
ignored. The native reconnect group passed all 30. Logs are under
`~/.local/state/t331/t100-drain-C4l8Q9gt/`.

The replacement pair with Lom `9eeb5b7` ran on two 1280×800 virtual
heads in software. Runs 01, 02 and 03 under
`~/.local/state/t331/t097-scanout-tQFx1hyM/clock/` matched 85, 87
and 87 receipts. Run 02 timed both changes across a clock tick. No
run started another binding between notice and quiescence. Each
retired three bindings at topology changes and two at shutdown.
Peak backing was 491,520 bytes. In all five image pairs per run
only the clock changed. Each replay rejected 117 altered records.
These checks leave the original write refusal unexplained. They
exercise the interval in which Session previously admitted new work.

## Permit age at startup, December 18

Session used to sample the clock before publishing output facts and
servicing allocations. A long pass could issue a permit that had already
expired. Sophia `b090eb6b1` samples the clock when it grants each
demand, then checks candidates against a fresh reading. The
[private 9P tests](../../../crates/sophia-session/tests/support/component_reconnect/budget.rs)
delayed service across a full permit interval on revisions 10 and 13.
Both failed before the change and passed afterwards.

Lom `9eeb5b7` measures from the demand it enqueued. If a permit arrives
too late to use, the panel waits for the matching timeout before
requesting another. The image, candidate generation and original
response deadline stay the same. These changes leave the C and Rust
SDKs, the 250 ms interval and the wire unchanged.

Two 1280 × 800 virtual heads ran each panel three times on each of
two Session builds, `1daa5bba6445` and `a1064a15d75c` (SHA-256 prefixes).
Both panels paused for 355 ms after reading permit 4 for output 2.
All six runs of `302c1f0` sent Begin 355–359 ms after issue, lost bar
grant 1 and recovered on grant 3. The revised panel sent generation 4
on permit 5 and kept grant 1 in all six runs. Only the diagnostic
builds contained that pause.

The revised releases, without the diagnostic pause, kept bar grant 1
and committed action 176 in twelve ordinary boots and eight boots
that paused Session in the guest. Three pauses preceded intake and
the panel used permit 5. In five runs Session had accepted Begin
before the helper acted. Each head reported at least three
presentations. Those runs ended after the startup observations.

Two full revision 13 runs each matched 90 reports to presentations
through removal and return. Each had 85 replacement flips, three
releases at topology changes and two at shutdown. Peak observed backing
was 491,520 bytes. The host verifier failed to start on run 02 and
passed on its retained trace. Run 03 passed end to end.

On crunch, `~/.local/state/t331/t100-replay-3q58rliu/` holds the
manifests, `check-delay.py`, `check-start.py`, `clock/` and
`LOGS.SHA256SUMS`. The private transport tests are in
`t100-granttime-YzpfPtCc/` and `t100-lom-stale-AWGrkDMw/` beside it.
The guest denied panel GPU access. A later stall after enqueue can
still make Begin stale.

## Acceptance review, December 18

The [t100 exit](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t100)
requires exact obligations across transitions. The following evidence
covers complementary parts of the path.

| Transition | Evidence | Remaining limit |
| --- | --- | --- |
| Startup and retry | [The revised releases](#permit-age-at-startup-december-18) kept grant 1 across all 20 boots. [Earlier runs](#startup-recovery-december-18) exercised replacement. | Run 06 cannot establish permit age. A stall after enqueue can still outlast a permit. |
| Reconnect and retirement | [Expiry with a flip outstanding](#expiry-with-a-flip-outstanding-december-18) checks the undeliverable result, reservations and retained bytes through replacement. | Native completion is simulated. Physical accounting depends on [t097](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md#current-resumption). |
| Topology and scale | [Attachment reuse](#returning-output-identity-december-17), [scale replacement](#scale-and-allocation-replacement-december-17) and [virtual head removal](#virtual-output-loss-december-17) cover stale identities and return. | Verify the same transitions with real scanout and retirement. |
| Progress and input | [Independent output progress](#independent-output-progress-december-18) and [post-lock input](#idle-panel-input-after-unlock-december-17) cover delayed feedback and activation. | They cannot establish physical VT recovery or driver progress. |

Before changing the wire, review the [expiry proposal](../decisions/zfy6k1ex-reject-a-late-shell-candidate-that-names-its-expired-permit.md)
against the full journal and shared control budget. Keep the strict
startup and hardware checks on the candidate used for acceptance.

## Expiry with a flip outstanding, December 18

The [Session regression](../../../crates/sophia-session/tests/support/component_reconnect/reservations.rs)
`expired_permit_retires_only_its_grant_while_another_output_awaits_completion`
uses the revision 13 SDK over private 9P with sealed images. Both outputs
present. Output 1 submits a replacement. The peer transfers the next
candidate for output 2 into file custody and the test supplies its exact
permit deadline at intake.

The owner returns Stale. The test passes that error to Session's
`fail_service_at`. One submitted candidate remains after revocation.
While the panel is disconnected, the Session service sees output 2
disappear and return. Only output 1 retains a reservation.

The replacement connects before output 1 completes its old flip.
The next revocation pass settles that candidate without changing
the remaining reservation. Neither old target can activate the
successor. The two old images still cost eight bytes. The new grant
reuses candidate numbers 1 and 2, replaces both reservations and
leaves eight bytes charged with no retired epoch. The old key fails
and the launcher stays live.

Removing the production call to `settle_retired_presentations` left
one candidate outstanding after the flip. The test supplies protection
evidence, failure dispatch, topology, owner time and completion.
The [guest runs](#startup-recovery-december-18) cover automatic
failure dispatch.

## Response capacity, December 18

For the [proposed expiry rule](../decisions/zfy6k1ex-reject-a-late-shell-candidate-that-names-its-expired-permit.md),
I enumerated standing demands, unused live permits, saved expiry IDs
and the number of queued replies on one through four outputs. A grant
costs two additional records after removing the demand. With two
outputs, each can hold a saved expiry ID and a new demand. Five
records then leave just one free. Neither demand can advance even
after the queue drains.

For each output count N, the check found this stall at 2N + 1 records.
At 2N + 2, every state with a standing demand, no live permits and an
empty reply queue allowed at least one grant. The check collapses a
successful candidate into two replies. It omits journal order, other
control traffic, rendering, identity checks and scheduling. It sets a
minimum for the proposal and makes no claim about current limits.

On crunch, `~/.local/state/t331/t100-expiry-pgrpFqOR/` contains
`budget.py`, `budget`, `late-mutant`, `late-clean`, `late-repeat`,
`late-native`, `late-all`
and `EVIDENCE.SHA256SUMS`.

## Pending slot ownership, December 18

On `03426b0cc`, seven pending candidates left one of eight slots.
The [candidate store](../../../crates/sophia-runtime/src/shell_content/candidates.rs)
issued two more permits before either candidate finished. Both
completed, leaving nine pending. This store reproduction used empty
frames. There is no evidence of slot exhaustion in run 06.

In `53a88e965`, a permit, assembly and pending candidate use one
slot in succession. The [stream path](../../../crates/sophia-runtime/src/shell_content/candidates/credits.rs)
claims its slot at Begin. An idle stream holds no pending slot.
Superseding a pending candidate on its own output reuses the slot.
Submission frees it even while the renderer retains the frame.
The two open slots and the reply budget remain separate limits.

With the default limits and a private 9P peer, seven queued frames
plus permit eight made demand nine immediately eligible on the old
code. After the repair, it waited through completion of frame eight.
Submitting frame one let frame nine finish with eight pending and
one submitted. The peer supplied output contexts and submitted empty
scenes. The check stops before rendering.

The [demand](../../../crates/sophia-runtime/tests/shell_content_candidates.rs)
and [mixed stream](../../../crates/sophia-runtime/tests/shell_content_standing_credit.rs)
regressions both failed on the old store and passed on the repair.
They cover expiry, cancellation and replacement at a one-slot limit.
Runtime tests passed with default and all features. Session library
tests passed with all features (1,293 passed, 75 ignored). Clippy,
formatting and layout passed. The pinned C and Rust clients exercised
the existing stream paths. The nine-output case used the raw peer.
No SDK, record, revision or stale-permit rule changed.

## Grant after journal handoff, December 18

At `081450a84` the Session regression in `component_reconnect/budget.rs`
lost a component connection on the first service visit. The client
uploaded 59 one-pixel images and read their acceptance replies.
Each image still needed a release. The client then requested frames
on two outputs. The two demands raised the count to 61 of 64 credits.
Granting the first left 63 charged, including the queued grant.
The second needed two more. Session attempted it before handing the
first reply to the journal and revoked the connection.

In `21782cdd4`, when a grant would fail with replies queued,
`next_content_demand` checks the same record and byte limits again
without those replies. If the grant would fit, it leaves the demand
in place and ends that grant loop before Session assigns an ID.
Session can still process candidates and acknowledgements. After
handoff, 62 credits remain charged and the second grant fits.
The regression checks the connection, resources, demands and permits
after each visit and reads permit IDs 1 and 2 in order.

The [full journal test](#shared-reply-budget-december-18) supplies
demands for base, persistent catalog and native launcher.
With room for five credits, one acknowledgement allows the first
grant to enter the journal and makes the second demand eligible.
With four, the remaining promises alone prevent a second grant.
The selector still exposes that case and the grant still returns
`ContentQueueSaturated`. Neither case changes the journal deadline,
wire revision or SDK. This reproduces a capacity failure independently
of the unexplained startup failure in run 06.

I built the same Session test with the three runtime files from
`081450a84`. The connection was `Revoked` where the test expected
`Connected`. The repaired test passed ten consecutive runs. Both
runtime feature sets passed, as did the Session library with all
features (1,294 passed, 75 ignored). Neither SDK owns the scheduling
decision. Both continue to read the existing permit record.

The device-hidden workspace check passed with `umask 022` and
verified all six scanout archives. It skipped the two live graphics
proofs. The comparison and earlier attempts are in
`~/.local/state/t331/t100-grant-6nAFd7ok/` on crunch.

## Replacement credit, December 18

At `ddbc06b0b`, two Prepared submissions, two pending frames and two
standing demands held eight credits. With 54 resource releases still
owed, replacing a pending frame succeeded and raised the total from
62 to 63. With 55 releases, the transport refused before reaching
the candidate store. I used the store's one-pixel test helper,
acknowledged every acceptance and held both render bundles.

In `7714a7c56`, the [transport](../../../crates/sophia-runtime/src/shell_transport/content_candidates.rs)
now uses the [store's calculation](../../../crates/sophia-runtime/src/shell_content/candidates.rs).
A pending frame owns two replies. Superseded spends one and frees
the other. If the frame expires during admission, Timeout makes
the same exchange. A standing demand needs one further credit for
replacement and a direct permit needs two. The
[private file test](../../../crates/sophia-runtime/tests/support/shell_permit_replacement.rs)
checks the old terminal before the new permit, insufficient room
and reuse of an output ID with a different generation. It failed on
the old owners with `ContentQueueSaturated`. In the two-output run
after the repair, 55 releases allowed replacement at exactly 64
records. At 56 the refusal preserved the demand and accounting.

For the proposed expiry rule, let P be the maximum occupied slots
for permits, assemblies and pending frames. With N stable outputs,
P = min(N, 8). Count up to eight across changes. The
[earlier calculation](#reply-capacity-by-role-december-18) falls by
one to **3N + 2P + 1**. A replacement needs one free credit. A grant
without replacement needs two but requires at least one free slot,
so it starts with at most P − 1 occupied. The stable allowances for
one, two, eight and sixteen outputs are 6, 11, 41 and 65. The idle
target column still holds.

For example, a two-output bar or dock could allow 23 for pacing
across changes, 17 for input and indicator or catalog replies, eight
for allocation requests and 16 for resources. Twelve live resources
including four open transfers cost at most 16 because each transfer
needs a second credit. That totals 64 records or 16,384 control
bytes. One more live resource would exceed this allowance. This
example sizes long-lived obligations after drain. It leaves no slack
at the bound. It establishes neither a usable client profile nor
progress through queued bulk records. No limits changed.

## One shared rejection, December 18

In a scratch test two candidates received file custody before their
permits expired at 250 ms. I read both timeouts and the grant for
output three, then submitted its candidate. I filled the 256-record
journal with synthetic events. The test supplied the proposed stale
decisions for the first two candidates. The private 9P export, reply
queue, journal and third candidate's admission ran the runtime code.

With one shared credit, the second rejection waited for the first
to enter the journal. The third candidate followed it in
[submission order](../../../crates/sophia-runtime/src/shell_transport/files/export/inbound.rs).
With the next visit at 499 ms the third candidate reached pending.
At 500 ms the owner expired its permit and returned Stale. With a
credit per saved ID, both rejections queued and the third candidate
reached pending at 250 ms in both runs. The peer then read the two
rejections in order. Times came from the test clock. This isolates
the cost of serializing rejections and says nothing about journal
pressure in run 06.

The runtime suites passed with default and all features. The Session
library passed 1,293 tests with 75 ignored. Evidence on crunch is in
`~/.local/state/t331/t262-shared-cBTr1eiR/`. See `README`, `pair2`,
`after`, `compare.py`, `old-exact`, `new-exact`, `gates`, `finish`
and `EVIDENCE.SHA256SUMS`.

## Reply capacity by role, December 18

These figures describe `ddbc06b0b`, before the
[replacement repair](#replacement-credit-december-18).

Count demand-paced grants after queued replies drain, with stable
outputs and no streams. For N outputs the proposal needs room for
N saved IDs, N demands and two additional records for one grant.
Each permit, assembly or pending candidate holds two replies.
At most P = min(N, 8) such slots can be occupied. At the next
ordinary [Session grant loop](../../../crates/sophia-session/src/live_session/metadata_shell/content.rs),
each earlier successful [submission](../../../crates/sophia-session/src/live_session/metadata_shell/content/submission.rs)
has reached Prepared and can still owe one terminal reply.

The conservative sum is **3N + 2P + 2**. It includes replacement
because the transport checks two free records before superseding.
For an idle target, at most N − 1 other outputs can hold submissions
and at most seven pending slots can be occupied. The figures below
exclude all other owners. They combine separate maxima without
assuming that a client can reach them together.

| Role and stable outputs | Idle target | Including replacement | Room left from 64 after replacement allowance |
| --- | ---: | ---: | ---: |
| Native launcher, one opening | 4 | 7 | 57 |
| Bar or dock, two outputs | 9 | 12 | 52 |
| Bar or dock, eight outputs | 39 | 42 | 22 |
| Bar or dock, sixteen outputs | 63 | 66 | Short by 2 |

The [launcher](../../../crates/sophia-session/src/live_session/metadata_shell/content/native_service.rs)
serves one output. [Reopening](../../../crates/sophia-session/src/live_session/metadata_shell/content/native_service/closing.rs)
waits for pixel removal, outstanding presentations and local settlement.
For bar and dock, changing facts under a submitted or presented
frame fails publication. Unchanged outputs can keep their submissions.
Across changes count the slots still occupied by older permits and
assemblies against the same eight. Using the new head count alone
can understate that charge.

The [shared limit](../../../crates/sophia-runtime/src/shell_transport/control_budget.rs)
also covers the following obligations.

* An accepted resource retains a release credit. A transfer can
  still need two replies. Count both within the same resource pool.
  Session resolves allocation requests before granting demands.
* Bar and dock can owe up to 16 action cancellations, plus one
  indicator or catalog response respectively. The [launcher](../../../crates/sophia-runtime/src/shell_transport/native_launcher/control/state.rs)
  counts opening, focus, deferred Accept and activation response.
  Accept also uses one of the 16 shared input slots, so cancellations
  and those four claims together cost at most 19.
* The 65,536 reserved bytes cover 64 credits at either 256 bytes
  (bar and dock) or 512 bytes (launcher). Smaller limits and queued
  bulk records can reduce the room. Never infer free credits from
  the output count alone.

On crunch, `~/.local/state/t331/t100-pending-si1unaiG/`
contains `ceiling-old`, `paired-tests`, `wire.rs`, `paired`, `role.py`,
`role`, `gates`, `session-all` and `EVIDENCE.SHA256SUMS`.

## Retirement at capacity, December 18

The [regression](../../../crates/sophia-runtime/tests/support/shell_control_budget.rs)
in `e7557f15f` gives the transport three controls. Acceptance of a
one-pixel resource, its future release and a standing demand use all
three. A private 9P peer submits the demand and retirement before the
fixture fills the journal. The owner can process retirement at capacity
because it already owes the release. The renderer still holds the pixels.

After the last lease drops, both replies wait in the FIFO. The first
acknowledgement makes room for acceptance. All four backing bytes stay
charged and a grant still fails. The second lets the [journal take
the release](../../../crates/sophia-runtime/src/shell_transport.rs).
The backing charge falls to zero. The same demand and permit ID now
fit. The peer reads the exact release before the permit and sees no
extra event. The fixture supplies the resource directly and retries
the grant itself. Session still propagates a refused grant.

The test passed 20 repetitions. Charging an extra credit for valid
retirement stopped the request from advancing. Skipping release
confirmation left four backing bytes charged. Each change failed the
test in a separate rebuild. Runtime library tests passed with default
features (182 passed, one ignored) and all features (291 passed, two
ignored). Six integration suites passed 48 tests.

### A delayed flip on the other output

In a separate transport check, a submitted frame retained one credit
after its grant and Prepared entered the journal. Two standing demands
then brought the total to three. At four records a grant for output 2
failed. At five it succeeded while output 1 still awaited completion.
The fixture selected output 2 directly and supplied the completion
in both cases. Adding two proposed saved expiry IDs to these counts
gives the six-record refusal and seven-record success in the model.

I also enumerated two stable outputs with up to one saved expiry ID,
one demand, one permit or pending frame and one submitted frame each.
The table gives the smallest capacity that always left two free
credits for the specified grant after queued replies drained. Each
row excludes unrelated owners. One fewer credit produced a counterexample.

| Work allowed while granting a demand | Records |
| --- | ---: |
| No other work beyond demands and saved IDs | 6 |
| One prepared frame awaiting feedback on the other output | 7 |
| Any modelled work on the other output, grant target idle | 10 |
| Any eligible target, including replacement of pending work | 14 |

The [grant check](../../../crates/sophia-runtime/src/shell_transport/content_candidates.rs)
requires two free credits even when superseding pending work.
The model allows either eligible demand to go first. It counts
replies and covers neither scheduling nor the time to drain them.
It omits output reuse, stream pacing and client behaviour. These
figures illustrate the [proposed reserve](../decisions/zfy6k1ex-reject-a-late-shell-candidate-that-names-its-expired-permit.md#protect-progress-across-outputs)
and do not set negotiated limits.

On crunch, `~/.local/state/t331/t262-release-zFUElNBs/`
contains `final-controls`, `clean-final`, `repeat`, `flip`, `overlap.py`,
`overlap`, `gates` and `EVIDENCE.SHA256SUMS`.

## Shared reply budget, December 18

The [transport regression](../../../crates/sophia-runtime/tests/support/shell_control_budget.rs)
in `0e9e0fa99` starts with two standing demands. Granting one leaves
four records charged. The first permit owns two future replies and
one queued grant. The second demand owns one reply. With room for
five records and a full 256-record file journal, granting the second
would require six. The transport returns `ContentQueueSaturated` and
preserves the demand, transaction and accounting. One acknowledgement
lets the journal take the first grant. Retrying the same permit ID
then succeeds with two live permits and five records charged.

The test limits either the record count or the reserved bytes. It
uses 256 bytes per control for base and persistent catalog and 512
for native launcher. It supplies the profile and demands directly.
It checks transport custody only. At that revision the [base owner](../../../crates/sophia-session/src/live_session/metadata_shell/content.rs)
and [native owner](../../../crates/sophia-session/src/live_session/metadata_shell/content/native_service.rs)
advanced the permit ID before granting and propagated a failed grant.
The [later repair](#grant-after-journal-handoff-december-18) checks
eligibility before that step. A temporary one-credit check failed
the test because the refused grant had already created a second permit.

In a separate store experiment, I accepted one-pixel resources and
removed each acceptance event. Each resource still held a credit for
[release](../../../crates/sophia-runtime/src/shell_content/resources.rs).
With the default 64 records, 61 resources and one demand left exactly
two free. The grant succeeded. With 62 resources it failed, even with
an empty FIFO. This experiment bypassed client uploads and Session.
There is no evidence of this pressure in the startup failure.

For the proposed expiry rule, I checked 85,272 combinations of output
count, standing demands, saved IDs and other credits for each control
size. The check starts with no live permits, assemblies, pending
candidates or queued events. With 16 outputs, 16 saved IDs and 16
demands, 30 other credits leave room for one grant. At 31 the first
grant stalls. At 28 both open slots can fill before either grant
drains. These are accounting bounds. The check does not establish
which combinations a client can reach or how quickly releases arrive.

The runtime library passed 181 tests with default features and 290
with all features. The runs skipped one and two ignored tests
respectively. The file transport and candidate discard suites passed
all 12 tests. Evidence on crunch is in
`~/.local/state/t331/t262-credits-Ybp2PJR6/`
under `final-focused`, `final-negative`, `resources-final`, `pressure.py`,
`pressure`, `gates`, `file-integration` and `EVIDENCE.SHA256SUMS`.

## Startup recovery, December 18

Four software KVM boots of `02ad72a52` with two 1280 × 800 outputs
kept the initial panel grant. The next 16 boots used the same release
binary (`5ac6a495f8d0`) and panel overlay as those four. A guest helper
watched for permit 4 on output 2. It either let Session continue or
paused Session alone, leaving the panel running. Sometimes Session
had already accepted Begin by the time the helper acted.

The [permit trace](#permit-trace-december-18) identified six expired
permits. The first such boot stopped after one replacement receipt.
In the five later failures, the replacement panel negotiated revision
13 on grant 3 and reported two distinct presentations per output.
Action 176 committed in all five. Recovery still fails the strict
requirement to retain the first grant.

| Recovery boot | First stale Begin | Age on Session clock | Output 1 at rejection |
| --- | --- | ---: | --- |
| 04 | 4 on output 2 | 388 ms | 3 presented |
| 05 | 4 on output 2 | 359 ms | 3 pending |
| 06 | 3 on output 1 | 280 ms | 1 presented |
| 07 | 4 on output 2 | 384 ms | 3 presented |
| 08 | 4 on output 2 | 359 ms | 3 pending |

Output 2 still showed generation 2 in all five. In 04 and 07, Session
reported generation 3 with 491,520 resident bytes. No panel receipt
for 3 or native binding for 4 preceded the refusal. Session retired
the endpoint before admitting action 176, as in the
[original run 06](#startup-ordering-december-18). In recovery boot 06,
Session issued permits 3 and 4 at the same owner time. Begin 3 failed
first even though the helper watched for permit 4.

On crunch, see `~/.local/state/t331/t100-startup-trace-23OHZwzA/` for
`verify.py`, `results`, `recovery/boot-04.log` and `EVIDENCE.SHA256SUMS`.
The guests stopped after startup observations. These runs establish
neither clean shutdown nor the cause of the original delay.

## Permit trace, December 18

Set `SOPHIA_SHELL_CONTENT_TRACE=1` for the Session under test and
capture the `sophia_shell_content_trace` target at info level. The
Session needs an output sink that retains these lines. This trace
adds work during startup. Leave it off for timing comparisons.

Match an issued permit to a Begin using `connection_epoch`,
`content_grant_epoch`, `output`, `output_generation` and `permit_id`.
Compare the two `now_msec` samples from the owner clock. An age at
or above the issued `ttl_ms` reaches the deadline. A wrong permit
ID also gives `Stale` with `reported=false`. Check the identities
before attributing a refusal to expiry. A stale candidate generation
on a valid permit instead gets an outcome with `reported=true`.

The [file transport tests](../../../crates/sophia-runtime/tests/shell_content_candidate_discard_files.rs)
finish submission before advancing owner time. The previous wrong-ID
test advanced time on every poll, so expiry could mask the mismatch.
The new tests keep time fixed during polling. They admit the matching
ID at age 249 ms, refuse it at 250 ms and refuse a different ID at
1 ms. Both tests passed 50 consecutive runs.

The revision 13 two-output fixture below also matched permit 4 on
output 2 at ages 249, 250 and 381 ms. Only the last two logged
`Stale` with `reported=false`. An isolated file transport run with
tracing disabled emitted no content trace. On crunch see
`~/.local/state/t331/t100-permit-zoJ4jhit/` for `open`, `quiet`,
`wire-on`, `joins` and `EVIDENCE.SHA256SUMS`. These checks do not
change permit lifetime, either SDK or the refusal policy.

## Startup permit expiry, December 18

The original [run 06](#startup-ordering-december-18) guest overlay
contained panel `90a99e287a82`. With the same overlay and 1280 × 24
CPU panels, the intake trace shows Begin, Chunk and End for generations
3 and 4. Revision 13 permits this path. The bundled frame test below
exercises a different path.

In a temporary Session build, pause immediately after issuing permit
4 for output 2 on the first grant. With 0, 120 and 200 ms pauses the
panel continued. At 300 and 360 ms Session rejected Begin 4 as stale.
At 380 ms Begin 3 failed first.

A 355 ms replay matched the key sequence in run 06. Session bound
generation 3 on output 1, issued permit 4 at owner time 658 ms, then
reported presentation 3 with 491,520 resident bytes. Begin 4 arrived
at owner time 1,013 ms. Session rejected it at `stage=candidates` and
reported presented generations 3 and 2 with neither pending. No panel
receipt for 3 or native binding for 4 appeared before revocation.
The panel released its endpoint before Session admitted action 176.
The first two receipts arrived in reverse order in the replay.

A separate two-output 9P fixture supplied the owner time after queueing
the same three records. At age 249 ms Session accepted all three.
At 250 and 381 ms it returned `ContentCandidate(Stale)`. The store
[expires the permit](../../../crates/sophia-runtime/src/shell_content/candidates.rs)
before [checking Begin](../../../crates/sophia-runtime/src/shell_content/candidates/admission.rs).
An expired permit [revokes the component](../../sophia-shell-files.md).
Changing that rule belongs to t262.

In run 06 the host wrote the two desktop screenshots 381 ms apart.
The clock changed only on the first display by the menu screenshots.
The write interval does not measure permit age. Forty short boots
without a delay at grant, including twenty with whole-VM pauses, kept
the panel through generation 4. Run 06 lacks issue and intake times,
so the replay establishes a sufficient cause only.

On crunch see `~/.local/state/t331/t100-phase-wpxghD6j/` for `README`,
`results`, `replay/boot-01.log`, `wire-run` and `EVIDENCE.SHA256SUMS`.
Boots stopped after startup observations. The injected delay and
fixture stayed outside the source tree.

## Independent output progress, December 18

The Session test `first_output_presents_again_while_second_output_awaits_its_flip`
extends the [unread receipt test](#unread-panel-receipt-december-18).
Withhold completion of generation 4 on output 2. Output 1 regains
credit, replaces generation 3 with 5 and gets images 1 and 3 back.
Output 2 still has no credit. Its old and submitted images plus the
displayed image on output 1 account for three backend copies. Completing
4 once returns image 2 and restores both credits. Two copies remain.
The panel receives generations 1, 2, 3, 5, 4 on one grant.

The fixture forgets settled producer offers as the panel does. A free
ring slot alone left the fifth upload blocked by four offer records.
The test passed 50 consecutive runs. Forcing early completion of 4
failed on premature release of image 2. The fixture supplies projection
and flip completion. The transport, producer and Session owners run
their usual code.

In separate software KVM boots, request removal as soon as Session
reports a presentation on each head. Run 01 removed `Console_1` and
02 removed `Console_0`. In each run the panel presented twice on
grant 1, once on 3 and four times on 5. Each presentation matched
a panel receipt, kernel completion and framebuffer removal. Both
transitions drained without abandoned scanouts. On return the first
click committed action 13 on output 1 and both panel bands changed.

The launcher reported stale streams on retiring epochs 2 and 4 in
01 and epoch 2 in 02. Both logged a stale stream on epoch 6 at
shutdown. Run 02 also logged `PeerClosed` on the panel indicator
then. Both Sessions reached quiescence and clean shutdown. These
logs do not identify the failed launcher request. Neither boot
reached generation 3 on grant 1, so the original [startup failure](#startup-ordering-december-18)
remains open. Physical multi-monitor acceptance is separate.

On crunch see `~/.local/state/t331/t100-late-PpaxPYrg/` for `README`,
`verify.py`, `01-proof`, `02-proof` and `EVIDENCE.SHA256SUMS`.

## Pending event read, December 18

Software guest 07 used the same Session and panel as runs 04 and 05.
For this run only, Bemenu `b82ab9f` was linked with an observer that
matched the reply handle to the outstanding SDK request before dispatch.
On removal, return and shutdown (epochs 2, 4 and 6), the launcher got
`ESTALE` on its events read at byte 512. The sequence, consumed and
acknowledged counters were all 7. Only epochs 4 and 6 also logged a
service failure. Both replacements released the old endpoint before
the next negotiation. All seven panel presentations matched native
retirement. Lock covered both heads, unlock restored their pixels and
the next panel click committed action 13.

The runtime test `revoking_an_idle_export_answers_the_waiting_event_read_with_estale`
holds a valid read across an ordinary service turn after acknowledging
an indicator update. Disconnect answers that exact tag and offset with
`ESTALE`. The Rust client reports `PeerClosed` on its next interest check.
Session closes the connection before requesting process termination.
This explains how a waiting read can fail during normal revocation.
The guest trace identifies the request only. A stale journal offset
can also return this error. Keep unexpected failures visible.

On crunch see `~/.local/state/t331/t100-events-VovzExeM/` for `README`,
`observe.c`, `07-events`, `07-proof`, `07-joined` and `EVIDENCE.SHA256SUMS`.
Replay rejected changes to operation, epoch, acknowledgement, offset
and errno.

## Unread panel receipt, December 18

The Session test `second_output_keeps_its_frame_while_first_receipt_is_unread`
uses two revision 13 streams on one panel connection and a separate
launcher. It consumes presentations 1 and 2, admits replacements 3
and 4, then completes 3 while 4 is still in the candidate store. The
next owner turn can submit and complete 4 before the panel reads 3.
The panel receives all four outcomes in order, regains both credits
and gets both old images back. The launcher stays connected.

The file transport and ring copies are real. The fixture supplies
projection and native completion. This ordering passed 80 consecutive
trials. It does not explain [run 06](#startup-ordering-december-18),
where the log cannot establish how far generation 4 progressed.

## Launcher startup, December 19

Release `niltempus-4d31f7c238766486f1db` on crunch ran Sophia
`40c86009f` and Bemenu `f73a3b8`. Session retired launcher epoch 2
after an accept timeout and released its endpoint. Epoch 3 negotiated
3,373 ms after the timeout. The panel stayed on epoch 1. The session
record gives no reason for the delay before connection.

In two separate traces of the installed launcher, system font discovery
took 2.45 and 2.62 seconds before the first connect. Bemenu `954d031`
services the connection during discovery and waits for fonts before
requesting an allocation. Four untraced launches of each build reached
a private listener in 1,196–1,283 ms and 3–6 ms respectively. The
listener closed immediately after accepting the connection.

Three two-output software guests ran the installed Sophia binary with
the same connection deadline. The delayed builds held the first font
scan for 5.4 seconds. Times start at Session's output baseline.

| Launcher | Delay | First negotiated epoch | Time to negotiation |
| --- | --- | --- | --- |
| `f73a3b8` | 5.4 s | 3 after an accept timeout | 7,000 ms |
| `954d031` | 5.4 s | 2 | 950 ms |
| `954d031` | None | 2 | 930 ms |

Each panel negotiated once on epoch 1. Each guest shut down with no
application groups or frontend workers left. The executable test also
held discovery through journal acknowledgement and observed image upload
after release. A failed scan stopped the client. Stopping during the
scan closed the role connection before the worker finished.

See `installed-connect.log`, `final-guests.log`, `verify-guest.py` and
the guest logs and hashes under `~/.local/state/t331/launcher-portal-CY5G9VyE/`.
These checks isolate one way to miss the deadline. They leave the
original login delay and time to first paint unresolved.

## Launcher stream state, December 18

On crunch, runs 04 and 05 used the same Sophia and panel binaries
as [retirement run 03](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md#native-retirement-tracing-december-18)
with Bemenu `5949ced` (binary `a08871f861d9`). The client now reports
the connection epoch and whether the C SDK returned `SOPHIA_SS_STALE`.
Its failure exit and disposal policy are unchanged. The executable
test distinguishes ESTALE from EIO on an acknowledgement.

Run 04 reported a stale stream during removal and shutdown, on
epochs 2 and 6. Run 05 also reported one on epoch 4 during return.
Each transition released the previous endpoint before the successor
negotiated. All five reports were on retiring connections. The precise
request and server action remain unknown. Both runs committed the
post-unlock panel click, matched all seven panel receipts to framebuffer
removals and shut down cleanly.

See `epochs`, `04-joined`, `05-joined` and `client-gate` under
`~/.local/state/t331/t100-launcher-DndG8lZk/`. For each run, changing
the stale flag, epoch or endpoint release failed replay. No physical
acceptance or installed launcher change follows from these runs.

## Startup ordering, December 18

Two software KVM runs with two outputs compared the previous Session
(`682eb42bbcee`) with `d52bf9c52` (`0a013b5a371c`). Both used panel
`7d31e6787313`. Each run matched all seven Session and panel receipts.
Both heads went black at lock and resumed with the exact earlier pixels.
The panel committed action 13 before unplug. Removal and return settled
on grants 3 and 5, then both guests shut down cleanly. Direct GPU access
was disabled. See `01-proof` and `02-proof` in
`~/.local/state/t331/t097-production-9v3oMQx6/`.

In [run 06](#initial-panel-feedback-december-17), Session logged
generation 3 on output 1. Before `ContentCandidate(Stale)` there was
no matching panel receipt and no native binding for generation 4 on
output 2. The bar retired before Session admitted launcher action 176.

To vary that ordering, 24 short boots used the earlier guest's embedded
panel. The first twelve sent the shortcut at desktop and launcher
readiness on an intermediate build (`3df1ec128766`). All admitted it
after generations 1 and 2. The second twelve (`third/`, `d52bf9c52`)
sent it on observing the third native binding. By admission all twelve
already had a fourth binding. In boots 08 and 11, Session had logged
only presentations 1 through 3, as in run 06, but the panel had also
logged receipt 3. Presentation order alone does not explain the failure.

`compare-startup.py` matched all 96 initial presentations to native
bindings and panel receipts on the first grant. No service failure or
bar retirement appeared. These boots stopped after six panel receipts.
They do not establish clean shutdown. Keep the strict startup check
and collect the failing stage and per-output state on recurrence.

## Journal revocation, December 17

Stopping a shell export answers waiting reads with `ESTALE`. Rust SDK
`4b899f1` treats that reply on events or ack as closure, just as it
already did for submit. Previously an unexpected-reply error interrupted
the drain. A failed ACK confirms nothing. A final Submitted in the same
drain still settles custody. Other journal errors remain fatal and the
object fetch retry rules are unchanged.

The [live export test](../../../crates/sophia-runtime/tests/shell_client_b6c_live.rs)
used to assume the record reached staging before revocation. The client
now pipelines record and submit. The tap checks both replies. With a
confirmed record and a revoked submit, custody remains Unknown. If both
writes return ESTALE, the incomplete assembly cannot gain custody and
the existing paired writer reports DroppedUnsent. Neither case retries.
The queued successor stays unsent.

The signed SDK masters are Rust `613abd0` and C `96736e7`. Sophia
keeps its existing transport branch ancestry at Rust `7138b61` and
C `2df37c7`. Both contract copies now match Sophia `a2d794087` for
standing demand, lock cancellation and restored input. C already
exposed stale streams. Its custody and events tests and a separate
stale ACK peer confirmed that behavior. The imported Rust suite passed
1,043 tests. Both independent startup peers passed against the export.

Sophia `369888e7d` passed the device-hidden workspace suite with 6,435
passes and 113 ignored. The first complete build exposed a timing
assumption in the 9P split-write fixture. After `805312fac` gave each
fragment a server turn, the fixture passed 100 consecutive runs and
all 13 in-place tests passed with all features. See `workspace2`,
`workspace3`, `repeat`, `split-all` and `startup` in the evidence directory.

Evidence on crunch is in `~/.local/state/t331/t100-revoke-ygBz89w0/`.
The two software guests held Sophia fixed at binary `682eb42bbcee` and
used Lom `302c1f0` with binary `7d31e6787313`. Both restored the exact
pre-lock pixels, committed action 13 before unplug, replaced bar grant
1 with 3 and then 5, and reached quiescence. Neither logged the old
unexpected events reply. Run 03 presented the two heads at epochs 3
and 4. The old scratch check assumed 4 for both. The corrected check
matches each click to its own pre-lock receipt and rejects four altered
identities per run. See `matched.log`.

In run 02 the launcher reported phase 3 on removal, return and exit.
Run 03 used a separate diagnostic build of launcher source `f73a3b8`.
Its one such report showed `SOPHIA_SS_STALE` on grant 4 during monitor
return. Grant 6 negotiated afterward. This identifies that run's stream
state only. The launcher keeps its terminal failure policy. No client
was installed and these guests did not exercise direct GPU grants.

## Idle panel input after unlock, December 17

The compositor gave an unchanged panel a new presentation epoch when
the cover cleared. Session still expected the epoch sent to the client,
so it dropped clicks until the panel submitted another frame. At
`25d4f1ac2` the admitted candidate keeps its original receipt. Session
checks the exact current pointer target before issuing an action.

The [private 9P tests](../../../crates/sophia-session/tests/support/component_reconnect/lock.rs)
queue both cover and restoration through the compositor with simulated
device completion. The old tree dropped a fresh click. Keeping the epoch
alone let a pre-lock target through. Both cases now pass, including
refusal before the cover's first flip. An earlier submitted panel frame
can retire before the deferred cover without publishing its cancelled
successor. See `before.log`, `receipt.log` and `all.log` under
`~/.local/state/t331/t100-resume-5Dw3eaeg/` on crunch.

In software KVM run 02, the clock showed only the hour to keep the panel
idle. Both 1280 × 800 displays were black under lock and returned to their
exact pre-lock pixels. No new candidate preceded the click. The client
acknowledged event 1 on grant 1, output 1, generation 1, presentation 4.
The WM committed action 13. The guest then removed and restored the second
monitor and exited cleanly. See `02.sha256`, `02-guest.log` and `idle.log`.

Run 01 committed the click but missed the monitor return. The scratch
guest lacked `touch`, so the test driver timed out waiting for its marker.
The earlier panel cancellation runs 03 and 04 below also reached hotplug
on that timeout. The corrected driver writes a marker with shell redirection.

With Sophia `682eb42bbcee` and Lom `8805b6d77217` the corrected runs
03 and 04 also passed. Run 03 restored the launcher until Escape and
removed a monitor after application input resumed. Run 04 removed and
returned the monitor while covered. The old menu stayed gone on unlock.
The client and Session matched 78 and 89 presentations respectively.
All nine covered samples were black. The checker rejected the old startup
failure and five altered traces per run. See `pair.log`. The clients
still reported endpoint errors on topology revocation.

Device-hidden tests passed for Session and the live backend with all
features (3,137 passed, 114 ignored) and for the native Session reconnect
suite (23 passed). Strict Clippy, formatting and layout passed. No direct
GPU grant or physical display was exercised.

## Panel cancellation under lock, December 17

At `8815626cb` Session uses the candidate's reserved reply to return
`Cancelled` once for a ready panel frame while locked. This returns its
credit even if an earlier submission blocks the queue. The previous
presentation still owns its reservation. The renderer keeps every submitted
lease until completion or teardown.

The [private connection test](../../../crates/sophia-session/tests/support/component_reconnect/lock.rs)
left generation 2 pending after two service passes on the old tree.
Now 2 is cancelled once
and generations 1 and 3 finish on the same grant. The bundled image test
observed one release of the abandoned copy and no preparation or presentation.

External KVM evidence on crunch is in
`~/.local/state/t331/t100-cover-t29BRcxS/`. Run 01 exposed a client
that exited on reason 11. Lom `787ac34` coalesces retries per output
for one second. Run 02 sent an application key while the launcher still
held focus. Runs 03 and 04 logged all generations and used Escape before
testing application input when the launcher survived.

Both used guest image `b7e338ae2761`, Sophia `6c111fcebfbca` and
Lom `8805b6d77217` with two 1280 × 800 virtual outputs, r13 and no GPU
grant. See `03.sha256`, `04.sha256` and `pair.sha256` for full hashes.

- Run 03 held the lock for nine seconds before authentication, beyond
  the five-second client timeout. Grant 1 resumed on both outputs and
  launcher 2 retained focus until Escape. The next key reached the app.
- Run 04 removed and returned a monitor under lock. The original grants
  retired at removal. No replacement negotiated until unlock. Bar 3
  presented on both outputs. Launcher 4 inherited no menu or binding.

Both one-return checks passed with clean shutdown. `check-pair.py`
matched 146 and 75 presentations one for one by connection, grant, output,
generation and presentation epoch. All nine covered samples were black.
The check rejected the earlier startup failure and five altered traces
per run. See `paired-check.log`. Clients still reported endpoint errors
at topology revocation and recovered on replacement grants. Neither run
proves a pre-lock submission can finish under prolonged coverage or
establishes physical acceptance.

On crunch the device-hidden workspace run reported 6,433 passes and
113 ignored. The all-feature Session and runtime run reported 2,899
passes and 149 ignored. The four shell content peer checks, both Go
oracle checks, strict workspace Clippy, formatting, layout and the
client's `tools/check.sh` also passed. See `workspace.log`, `full.log`,
`peers.log`, `oracle.log`, `clippy.log`, `layout.log` and `lom-check.log`.

## Standing demands, December 17

The [shell contract](../../sophia-shell-files.md#native-launcher-lifecycle-and-clocks-normative)
allows one standing demand alongside one permit or unfinished candidate
per output. At `0ed76ab57`, a panel holding a permit on the left
requested withdrawal there and a new frame on the right. Session tried
to grant a second left permit. The store refused it as stale and Session
revoked the panel before the right output could proceed.

The candidate store now selects only outputs with room for a permit.
Withdrawal keeps priority among those outputs. Requests wait when the
grant has no open slots. Each keeps its reserved reply. Losing the
output or allocation cancels a waiting demand with permit ID zero.
The wire format, SDKs and checks on client identities are unchanged.

The [private 9P test](../../../crates/sophia-session/tests/support/component_reconnect/scale.rs)
observed a permit on the right, the exact cancellation of the first
left permit and then a permit for the waiting withdrawal. Removing the
right display and releasing the left allocation cancelled the respective
queued requests. The [store test](../../../crates/sophia-runtime/tests/shell_content_candidates.rs)
covers an unfinished candidate, three outputs sharing two slots, expiry
and resumption. On crunch, `~/.local/state/t331/t100-startup-UoliHfEo/`
contains the original revocation in `demand-before.log`, the intermediate
failure to cancel in `removed-before.log` and the repair in `target.log`.

Before this change, twelve software KVM boots on the release binary
from `1a51cd1bc` kept grant 1 through the launcher action. Session
and the panel agreed on 68 presentations across the two outputs.
The startup check rejected the old run 06. QMP ended each new guest
after startup, before unplug monitoring, so the full unplug harness
correctly returned 1 each time. See `summary` and `startup-validation.log`.
Run 06 did not record the failed operation. Its cause remains unknown.

At `073db7942` the complete software guest run passed startup,
monitor loss and return under lock, resumed input and clean shutdown.
All 20 panel presentations matched. The panel still timed out under
lock and resumed on a fresh grant after unlock. All five locked
samples were black. No old launcher bindings or pixels survived unlock.
See `final/presentation.log` and `final/verification.jsonl`.

The default workspace run passed 6,433 tests with 113 ignored.
The all-feature Session library and runtime suites, strict workspace
Clippy, layout, formatting, offline metadata, four independent C
conformance tests and two Go oracle checks passed. The 9P regression
supplies the authentication verdict and uses a simulated backend.
Physical acceptance remains open.

## Stale panel feedback, December 17

At `607427125` a stale panel candidate left only `service_failed` and
the slot in the reduced journal. At `d8ff17614` Session records the
source of the error, content service stage and both grant epochs.
For each published output, it records the attachment generation and
pending and presented candidates. Zero means no such candidate for
this grant. A wire failure can occur between content calls, when the
stage is idle. These records identify the operation. The precise check
within it may still need investigation. They contain no client text.

The [two-output test](../../../crates/sophia-session/tests/support/component_reconnect/scale.rs)
settled the right candidate in the store before Session observed its
completion. The second attempt failed at presentation. Output 1 had
presented candidate 1 and output 2 still awaited candidate 2. Session
revoked the panel and kept the launcher connected. This deliberately
induces a stale result and does not establish what caused run 06.

On crunch, `~/.local/state/t331/t100-feedback-igDdad0a/` contains
`before.log`, `after.log` and `integrated.log`. Session passed 1,279
library tests with all features and 75 ignored, plus 39 diagnostic
tests. Strict Session Clippy, layout, formatting and offline metadata
passed. The default workspace run in `workspace.log` passed 6,432
tests with 113 ignored.

In software KVM run 01, each output presented four frames on grant 1
before lock and six on grant 3 after unlock. Session and the panel
agreed on both epochs, output, candidate and presentation epoch for
all 20 frames in `presentation.log`. The panel timed out under lock
and Session reported `NotConnected`. No stale candidate was reported.
Both output changes settled, all five locked samples were black and no old launcher
binding or menu pixels remained after unlock. Session shut down cleanly.
`startup.log` records rejection of the earlier run 06. The first row
of `verification.jsonl` is the old menu failure control, the second is
this run. The build and guest input hashes are in `01.sha256`.

## Late presentation after revocation, December 17

At `9e52f0697` a panel submitted a frame and lost its render device.
The backend confirmed presentation on the old grant. Session still
counted one submitted candidate because the peer that would normally
receive the result had disconnected.

At `d33b736a4` Session checks disconnected submissions during revocation
service, even after it has cleared the grant's presentation claims.
The backend must confirm the displayed frame. The candidate store
checks the grant's exact output generation and prepared candidate.
The late result sends no reply, restores no input authority and
leaves work area reservations unchanged.
A submission without a matching observation stays in custody for
later settlement or final backend teardown.

The [device-loss test](../../../crates/sophia-session/tests/support/component_reconnect/gpu.rs)
observed one outstanding candidate before completion and zero afterward.
The old image still cost four bytes. A replacement using the same candidate
number raised the charge to eight bytes. Dropping the last independent
consumer freed the old epoch and left four bytes. The CPU launcher stayed
connected. The [two-output test](../../../crates/sophia-session/tests/support/component_reconnect/scale.rs)
checks each completion separately across scale changes and removal.
Shutdown had no remaining candidate to settle in those cases.

The tests use private 9P endpoints, supplied device and authentication
facts, and simulated native completions. On crunch,
`~/.local/state/t331/t097-late-presentation-GKFbcReo/` holds the failing
control in `before.log`. The first repair in `after.log` exposed the old
two-output expectation that teardown would settle both results.
On the final revision all 19 native-session reconnect tests passed
in `native.log`. Runtime and Session passed 2,891 tests with all features
and 149 ignored in `full.log`. Strict Clippy, layout, formatting and
offline metadata checks passed. The default workspace suite passed
6,427 tests with 113 ignored in `workspace.log`.

## Integrated KVM check, December 17

At `29b5ae0d4` the r13 panel presented four times on each virtual
display under grant 1 before lock. The r10 launcher opened, started an
application and reopened over it. The panel timed out once under lock
and its grant retired. All five 1280×800 screen samples were black as
the second display disappeared and returned. No action, negotiation or
application key crossed the lock interval.

After unlock the panel presented six times per display under grant 3.
The launcher received grant 4. Grant 2 left no bindings or menu pixels
on the restored desktop. The application received the next key and
Session shut down cleanly. The earlier failing control retained 34
bindings and 21,437 menu pixels. The verifier also rejected four altered
lock traces. See `~/.local/state/t331/t100-integrate-adVkk64u/` on
crunch, run 01 and `validation.jsonl`. This was one software virtio
boot. The private 9P test below checks the reservation depth separately.

## Reservation after output return, December 17

At `f41b1050a`, a panel reserved two rows on a display that had
disappeared and returned. Its replacement reserved one row on the same
display. Session kept both claims because the first grant called the
attachment generation 3 and the second called it generation 1. Engine
kept the deeper reservation and left 30 of 32 rows for windows.

At `a653746c4`, Session keys the displayed reservation by Engine output
ID. The earlier claim stays in effect until the new frame presents.
Requests, targets and feedback still use the full attachment identity.
The [private 9P test](../../../crates/sophia-session/tests/support/component_reconnect/scale.rs)
rejects an allocation request from before removal, reconnects the panel
and checks the work area after presentation. Engine now returns 31 rows
on the affected display and all 32 on its neighbor.

See `~/.local/state/t331/t100-reservation-IgUKffe1/` on crunch.
`before.log` shows the duplicate claim and `reducer-before.log` shows
the lost row. The native metadata-shell suite in `native-final.log`
passed 95 tests with three ignored. In a separate control the replacement
requested no reservation. Both outputs regained their full work areas
on presentation. See `withdraw.log` and the temporary peer sources in
`withdraw.sha256`. These checks use sealed uploads, supplied authentication
and simulated device completion. They exercise Engine's work area
calculation without running a window manager.

## Idle panel resize and removal, December 17

At `80138f746`, resizing a display at the same scale left its idle
panel allocation in the store. The store refused to publish conflicting
output facts. Session then revoked the entire grant while a frame on
the other display still awaited feedback.

At `d8ec0e77b`, Session sends `AllocationLost` for an idle panel whose
output geometry changes and `OutputLost` if the output disappears.
The loss precedes the replacement facts. A submitted or displayed frame
on the affected output still requires grant retirement.

The [private 9P regression](../../../crates/sophia-session/tests/support/component_reconnect/scale.rs)
holds a submission on the right while the left output shrinks from
64 to 32 pixels wide at 1×. The peer acquires a new allocation on the
left and loses it when that output disappears. The delayed presentation
on the right still names the original allocation. The fixture supplies
authentication and simulates native completion.

Evidence on crunch is in `~/.local/state/t331/t100-panel-order-NINWF05g/`.
`before.log` records the revoked connection. The native metadata-shell
suite in `native.log` passed 95 tests with three ignored.
A separate C99 peer checked both loss reasons, the fresh allocation
and the surviving output on the same grant. See `c-both/both.log` and
`c-both/sources.sha256`. The C check covered control traffic only.
Both peers used the existing SDKs and wire records.

The original two-display KVM scenario also passed on a diagnostic build
of `80138f746` and a regular release build of `d8ec0e77b`. Both retained
grant 1 until lock. The panel timed out once under cover, as in the
[lock regression](#pending-clicks-at-lock-december-17). Every sampled
head was black through loss and return. After unlock the old menu left
no pixels or bindings. See `menu-01.jsonl` and `menu-02.jsonl` for the
comparison with the earlier failure. These runs exercise the lock and
reconnect path. They neither reproduced the early restart nor isolated
an idle resize.

## Initial panel feedback, December 17

In [run 06](#merged-guest-recheck-december-17), Session and the panel
both logged presentations 1 and 2. Only Session logged generation 3
on output 1 at epoch 5. After `content_presented_at` succeeds,
`observe_presentation` removes the pending entry and logs the result.
The transport queued the outcome. The trace cannot establish whether
the panel read it before the service failure.

Grant 3 inherited a charge of 245,760 bytes for one retired epoch,
exactly two 122,880-byte panels. That left 24,920,064 of 25,165,824
bytes available. Staging, resident and retiring allowances sum to that
balance. The replacement panel reported two presentations per output
before lock and shutdown was quiescent. See `audit-first-restart.py`
and `06-first-restart.json` beside the original log.

Twelve short KVM boots on `0c04836d0` used a private diagnostic build
that logged where the runtime returned Stale. Each boot opened the
launcher on a two-output software desktop. Session and the panel agreed
on the grant, output, generation and epoch for each of the first four
presentations in every boot. In boot 05, as in run 06, Session logged
generation 3 before admitting the shortcut and had yet to log generation
4. The panel continued normally. No boot reproduced the failure.

See `~/.local/state/t331/t100-early-5dI8WJmf/` for the build hashes,
`boot.py`, serial logs and `check.json`. These direct QEMU boots stopped
during startup. The last records in boots 10 and 12 are incomplete.
The comparison ends at generation 4 and covers neither lock nor teardown.

## Merged guest recheck, December 17

The recovery branch at `10ef0ea90` includes the click, Enter and
launcher fixes and master through `69067099d`. Runs 06 and 07 in
`~/.local/state/t331/t100-lock-actions-f8wOjcWP/` used the same release
binary. Both kept each active monitor black during the lock. Neither
showed the retired menu after unlock. Both passed the output verifier.

Run 06 **failed the strict comparison**. After presenting candidate 3
on output 1 and before the lock shortcut, slot 0 reported
`ContentCandidate(Stale)`. Grant 1 retired early. Grant 3 took its place
and timed out under cover. The expected sequence requires grant 1 to
survive until lock. The guest recovered, but the log does not identify
which validation returned Stale. See `06-guest.log` and `06-error`.

Run 07 passed the original checks without a pre-lock restart.
`menu-04-07.jsonl` compares the visible pixels and old grant bindings.
This confirms the withdrawal fix on the merged tree. It does not
establish reliable startup.

The device-hidden `cargo xtask check` and default offline workspace suite
both passed on `10ef0ea90`. The native metadata-shell suite passed 94
tests with three ignored. Logs are `merged-check.log`,
`merged-workspace.log` and `merged-native.log` beside the guest traces.
No physical scanout or GPU pixel comparison was performed.

## Disconnected launcher, December 17

The compositor cleared the dead grant's presentation claims but kept
adding its launcher to every repaint of a compatible monitor. The next
launcher starts closed, so it might never replace the menu. Session
now withdraws only the revoked launcher's contribution to future frames
and requests a repaint. The old pixels block pointer input until a
replacement actually presents. Submitted frames keep their own readers.
Panel and dock retention is unchanged. This implements the existing
[launcher contract](../decisions/f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md)
inside the compositor. Neither SDK changes.

The regression failed with one launcher image in a new display list.
It now checks both a queued frame and a completed one. A queued reader
still costs 32 bytes after revocation. The replacement leaves zero and
no input binding. An unrelated grant and a repeated revocation have no
effect. All 140 lifecycle tests passed with the simulated native target.

Runs 04 and 05 in `~/.local/state/t331/t100-lock-actions-f8wOjcWP/`
use the same virtual displays, kernel, guest base and input script.
Run 05 used the compositor change over the same source as 04. Both
began with 21,437 menu-colored pixels. The counts after unlock and
after restoring application input fell from 21,437 to zero. Subsequent
native frame bindings for the old grant fell from 34 to zero.
`menu-04-05.jsonl` records the comparison. Both guest runs passed
the output verifier. The separate pixel and grant checks distinguish
them. These samples cover software KMS and experimental frame transactions.

## Pending Enter at lock, December 17

The click fix in `e0e730d7a` left keyboard admission independent. With
the launcher still focused, the private peer could use an acknowledged
Enter to queue a launch even after a newer Enter. The lock transition
now removes queued Enter commands, the one intent waiting for a repaint
and all issued Enter receipts. It leaves text, navigation, focus and
already admitted outcomes alone. Session applies this existing
[revocation rule](v7m2c9ra-native-launcher-wire-contract.md)
without changing either SDK or the wire.

All seven Session input-owner tests and 20 runtime focus tests passed.
The private-transport tests call revocation directly. Early and late ACKs
both leave old activation stale, and a fresh Enter on the same focus
queues exactly one launch. Queued text still arrives. A repaint releases
no old Enter, the reserved credit returns at revocation, and the edit
remains available for acknowledgement.

Runs 03 and 04 in `~/.local/state/t331/t100-lock-actions-f8wOjcWP/`
used one native release binary with experimental frame transactions.
Run 03 repeated the two-monitor stationary lock below. In run 04, a
monitor disconnected and returned during lock. Each active head was
fully black in all three samples. Only after unlock did the panel and
launcher negotiate grants 3 and 4. The output verifier passed and the
application received its test key. The retired menu from grant 2 still
covered 21,437 menu-colored pixels in the restored image. Its native
binding recurred on subsequent frames. This is separate from the Enter
regression, which supplies delayed input through the private peer.

## Pending clicks at lock, December 17

With a panel frame still pending on the second monitor, a click on the
first could reach the WM after unlock. The original regression put one
action in the WM queue. Session now revokes outstanding click authority
when the lock takes input, even if the panel pixels and grant survive.
An unacknowledged click keeps its reserved Cancel credit. An ACK alone
cannot preserve authority. An effect already admitted stays admitted.
This applies to the shared bar, dock and launcher click ledger.

The two-output regression drives the lock hook and cover service directly.
It uses a private peer, supplied publication and simulated frame completion.
The peer reads Cancel and the other output's presentation. Its delayed
activation returns Stale without taking a transaction number. A fresh
click on the same target queues exactly one action. This checks admission
through the WM queue, short of executing a policy change. Both SDKs keep
the existing wire contract and need no changes.

Evidence on crunch is in `~/.local/state/t331/t100-lock-actions-f8wOjcWP/`.
The native metadata-shell suite passed 94 tests with three ignored.
Run 01 stopped at startup because the guest requires experimental native
frame transactions. With that feature enabled, run 02 held all 1,024,000
pixels black on each virtual head at both samples. The existing panel
timed out once and no new grant appeared during cover. Panel service,
launcher editing and application focus recovered after unlock. Output
loss and return then settled. The verifier rejected a grant under cover,
an unexpected application key and missing focus restoration. KVM checks
the lock transition and recovery. The delayed click comes from the
deterministic test.

## Virtual output loss, December 17

The release build with native Session ran in the December 10 two-head
KVM fixture. Each run used one generic CPU panel peer and two virtual
1280×800 displays. The output-unplug verifier and an independent check
of two native frames and matching presentations per active phase passed.
Each row is a separate boot. The numbers are content grant epochs.

| Panel placement | Before | During loss | After return |
| --- | ---: | ---: | ---: |
| Output 1, remove output 2 | 1 | 2 | 4 |
| Output 2, remove output 2 | 1 | Absent | 5 |
| Output 2, remove both | 1 | Absent | 2 |

In the second run, the first new native frame binding followed topology
settlement by about four seconds. The run shows eventual recovery only.
All three guests reported clean shutdown. Each replay rejected a missing
second presentation, reused connection, missing loss witness and missing
completion.

Evidence on crunch is in `~/.local/state/t331/t100-retirement-fu3Jvp8J/`.
The root, `second/` and `all-resolution/` hold the guest logs, verdicts
and image hashes. The first attempt with both outputs gone, in `all/`,
failed verification because the guest's serial filter omitted
`sophia_live_output_resolution`. Including that record let the unchanged
verifier check the clean availability probe alongside zero connected
outputs. All runs used the same Session binary. This is virtual KMS
coverage with separate peers across boots. It does not establish physical
hotplug, simultaneous production on both heads or a latency bound.

Two temporary private 9P controls removed the left output with its action
awaiting acknowledgement and the right frame still submitted. The old
peer reported `DroppedUnsent` for a queued reply and `Submitted` for a
reply already in flight. Both replacements reused event 1 with a fresh
grant and stayed connected through the right completion and their own
reply. See `ack.log` and `inflight.log`.

A third control paused presentation with the same outstanding work.
The SDK reported `Unknown` for the old reply. Session settled the grant
once, refused the old target and resumed with a fresh grant. See
`paused.log`. This control calls the component owner's pause and resume
methods directly. It does not drive a VT switch or lock. None of these
transport results establishes whether the WM admitted an effect.

## Returning output identity, December 17

An idle output could disappear and return under one live grant.
Session reused generation 1, so a delayed allocation request for the
previous attachment succeeded on the new one. Session now assigns each
new attachment the generation of the facts that introduced it. A scale
change alone preserves the output identity. An unchanged neighbor keeps
both its output and scale generations.

The [Rust peer](../../../crates/sophia-session/tests/support/component_reconnect/scale.rs)
observed a grant for the stale request before the repair. With the repair,
the same request receives `OutputLost` and a retry naming the current
generation succeeds. An independent C99 peer repeated both checks with
an active allocation on the surviving output. Both peers used the existing
9P protocol and pinned SDKs. This tests reuse within a grant. A new grant
already separates output identities from its predecessor.

The evidence in `~/.local/state/t331/t100-retirement-fu3Jvp8J/` includes
`return-before.log`, `return-after.log`, `c-return.log` and `final.sha256`.
The C test used a temporary fixture with the child PID supplied at
admission. The production sources match the checkout. After removing
the fixtures, `native-clean.log` records 92 passes and three ignored tests.
`workspace-final.log` records 6,400 passes and 113 ignored tests.
`check-final.log` records a successful `cargo xtask check` with 9,811
passes and 207 ignored tests across its harnesses. Devices were hidden.
The render-node pixel checks remain unverified.

## Release before feedback, December 17

At `804b17ebe`, a panel could release its allocation after submission.
The transport then had no allocation to retire at a scale change, so the
grant survived with the old frame still pending in Session. Session now
checks its own pending and displayed frames before publishing new facts.
If their output changes or disappears, the component owner retires that
grant through the existing allocation loss path. A retained reservation
can survive a scale change, but disappears on removal.

The [private 9P test](../../../crates/sophia-session/tests/support/component_reconnect/scale.rs)
submits sealed images on both outputs. The left frame is either waiting
for feedback or already displayed. The peer keeps or releases its
allocation before a scale change. Two more cases remove the released
output and bring it back before the old completions. The launcher stays
connected and a fresh panel receives the new scale. Neither old target
can issue an action. Backend teardown settles exactly one undeliverable
result per outstanding submission. The two leases retain eight bytes
in total, then four after the first release. The second release clears
all outstanding charges.

Evidence on crunch is in `~/.local/state/t331/t100-retirement-fu3Jvp8J/`.
`before.log` records the surviving grant. `native.log` records 91 passes
and three ignored tests. The fixture supplies authentication and native
submission and simulates completion. Physical hotplug remains unverified.

## Scale and allocation replacement, December 17

At `41dc5b816`, changing one 64×32 output from 1× to 2× correctly
published 32×16 logical units, but reused scale generation 1. Session now
keeps the generation that introduced the current scale on each output.
An unchanged neighbor keeps its generation. Returning to the original
ratio also needs a new generation. Panel and launcher allocations use the
published scale, and popouts continue to use their parent's transform.

The [two-output test](../../../crates/sophia-session/tests/support/component_reconnect/scale.rs)
holds a submission on the right while the left panel releases its
allocation or keeps it unused. Previously the unused allocation caused
the whole grant to be revoked. Session now sends the existing allocation
loss event before the new facts for that case. The peer acquires and
resizes the left allocation, presents a sealed image and receives an
action for the replacement before the right submission completes. The
right presentation still names its original allocation.

The test also caught a four-pixel reservation consuming four logical
units at 2×. Session now rounds outward using the acknowledged allocation
scale. Four pixels reserve two logical units at 2× and seven reserve six
at 5/4. The fractional case tests projection only. Live output facts
still require an exact integer scale.

Separate controls change scale with an active allocation on the submitted
or displayed head. The launcher stays connected. The panel receives a
fresh grant, the old peer cannot borrow it, and a late completion cannot
create a claim. These private 9P tests supply authentication and native
submission and simulate completion. They do not qualify physical hotplug.

Evidence on crunch is in `~/.local/state/t331/t100-scale-lLFDMtD6/`.
`before.log`, `idle-before.log` and `depth-before.log` show the three
failures. `native-complete.log` records 91 passes and three ignored tests.
`source-final.sha256` identifies the Rust sources. `shell-protocol.log`
records the C and Rust protocol checks. The optional external client was
absent. The wire format and both SDK pins are unchanged.

The Rust SDK at `7de7dd07791fa0b99ce159aa23fc8d6b3176c624` drove the
full regression. A separate C99 peer linked the C SDK at
`60830238b1da057c2365d0719a0d4c044fdff5f6`. It checked two allocations,
the exact invalidation, the neighbor's unchanged scale and a fresh 64×4
allocation under the original grant. This temporary check covered control
traffic only. Session first refused the child because the in-process
fixture expected its own PID. With the actual child PID supplied to the
fixture, the check passed. See `c-peer-auth.log`, `c-peer-child.log`,
`c-source.sha256` and `commands.txt` in the same directory.

## Per-output reservations, December 17

On the Session code at `81ce76e01`, a one-pixel panel reserved the tops of
two 64×32 outputs. Its successor presented a two-pixel panel on the left.
The right reservation vanished before the right frame changed. Session had
replaced a snapshot of the whole component on the first presentation.
Keeping the two claims separately exposed a second failure. Removing the
left output left the survivor's band at x=64 when its origin moved to x=0.

Session transfers only the displayed edge and thickness with their geometry.
Grants, allocations and input targets stay with the old connection. After
each active service pass, Engine projects the claims against the current
bounds, even if the component is absent. A missing output loses its claim.
Its return alone cannot bring that claim back.

The [regression](../../../crates/sophia-session/tests/support/component_reconnect/reservations.rs) uses private
9P peers, sealed uploads, the backend queue and Session presentation
feedback. Submission alone changes neither claim. The second peer stops
with its right frame submitted. Completing it late changes neither claim
and neither displayed target can activate the old peer. A third grant
replaces both claims in turn. The launcher stays connected throughout.
Final backend shutdown settles one undeliverable result and leaves no
outstanding resources. The fixture supplies authentication and native
submission and simulates device completion. It does not test physical
hotplug or qualify a release. This changes no wire or SDK contract.

Evidence on crunch is in `~/.local/state/t331/t100-bands-LF2GqfiY/`.
`before.log` and `before-shift.log` show the two failures. With the repair,
`workspace.log` and `check2.log` cover the default and all-feature
workspace suites with devices hidden. Those builds began before the
interrupted replacement case was added. The production code stayed the
same. The expanded test ran in both component suites, with 15 passes in
`native-components.log` and 111 passes and two ignored tests in
`all-components.log`. The manifest `source-final.sha256` identifies the
nine changed Rust files relative to `1395acb39`.

## Current resumption, December 10 — panel recovery on two virtual heads

The installed Sophia and Lom executables from release
`niltempus-5eb16ce4039a46465c35` ran with a pinned Hagia build inside
KVM. The panel rendered its workspace and clock on the CPU and negotiated
revision 13. The guest owned two 1280×800 virtio outputs. With one removed,
the survivor kept presenting; fresh grants presented on both after return.
When both disappeared, Session observed a click and issued no panel action.
Clicks before removal and after return reached Hagia commits on output 1,
under grants 1 and 2 respectively. Four screenshots showed the workspace
pills and configured background on both heads. These runs used guest input
and software KMS without opening a host display or render node.

After a further reconnect, reducing output 2 to 1024×768 changed its panel
from 122880 to 98304 bytes. Two presented allocations per output matched
Session's native bindings and marks returned to Lom. Output 1 stayed
1280 pixels wide. A pointer crossing onto the resized output issued action
11 under grant 5. Hagia committed it on output 2 at activation serial 19.
Returning to 1280×800 restored the allocation under grant 6. Replays reject
a stale grant, wrong target, missing acknowledgement, action during the
blank interval, missing second-head presentations, and black panel images.
Runs 03, 05, 06 and 08 and their limits are under
`~/.local/state/t331/t100-lom-HHujEftw/`. Run 07's stricter resize
check failed because its driver resized before both heads had presented
twice. The generic owned-ring peer separately presented on the survivor
across both transitions in two runs with bounded serial diagnostics;
see `~/.local/state/t331/t100-hotplug-zeJ9TPtA/`. Its earlier
high-volume logging run hit the watchdog and remains failed.

A separate ordering regression compared raw DRM monitor sequence numbers
with a counter also advanced by seat recovery and profile changes. After two
owner requests, the first DRM notice incorrectly ended in a stale-notice
error. Another control delivered an older deferred notice after the newer
one that arrived at settlement. Both controls failed before `ab698e046`.
Session now consumes the latest pending monitor fact once and allocates
a fresh owner sequence. All 32 output-owner tests and the device-hidden
workspace gate passed. Receipts are under
`~/.local/state/t331/t100-notices-m45Qsh7V/`. Distinct kernel and
processed udev events still trigger recovery. On guest disconnect, a
processed event arrived three seconds after its kernel event and initiated
another rescan of unchanged outputs.

A paired guest replay also reproduced both user-visible failure modes.
After two rejected guest VT switches, the parent at `454dc356b` missed
the display removal. After three, it ended the Session with a stale-notice
error. In both cases `ab698e046` published the single remaining output,
restored both, and shut down cleanly. The verifier compared the contents,
permissions and ownership of each pair's boot overlays. Only the Session
executable differed. Each condition ran once. Receipts are under
`~/.local/state/t331/t100-vt-order-olXGu4k4/`.

These results cover per-output CPU panel recovery in a virtual machine.
The [physical framebuffer observation](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md)
used one connector. The same investigation records a GPU panel replacement
across grants on virtual KMS. Physical multi-output and the attended desktop
matrix remain open.

## December 10 — component restart and the lock shortcut

On two virtual heads, stopping Lom while Bemenu was open replaced the panel
on both heads. The same launcher grant kept editing its original query.
Stopping Bemenu instead gave its successor an empty query while the original
bar kept presenting. A longer run replaced Lom four times. Grants 1, 3, 4
and 5 each retired once. Grant 6 presented on both heads. Each replacement
admission charged 245760 bytes to one retired epoch. Source reservations
stayed at 29609984 bytes and backing reservations at 25415680. The launcher
edited again under grant 2. The guest delayed hotplug until that edit actually
presented. Earlier timed trials crossed a topology change and lost the
original launcher grant. See runs 04, 05 and 15 under
`~/.local/state/t331/t100-desktop-OUFDr1M7/`.

The installed Session let Bemenu consume Super+Escape even when the shortcut
router had already selected the lock action. With the menu closed, the same
binary locked. At `c777b1d77` a selected lock preempts launcher and shortcut
reference capture. In guest run 10 it locked over a live Bemenu, stayed covered
across loss and return of a connector, and restored keyboard input to the
same admitted X application after guest PAM authentication. The application
received no key while locked. After a connector change the old launcher's
pixels could remain inert after unlock. With stable topology, run 11 preserved
the active launcher, which handled typing and Escape before the application
received input again. The hardware-backed guest repeated the coverage check
in the [framebuffer investigation](746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md).

The long lock exposed a separate restart loop. In the matched stationary CPU
runs, Session negotiated two new panel grants while covered. With
`791cf5db6` it negotiated none. The already admitted panel timed out once
and retired. After unlock its replacement presented on both outputs, while
the original Bemenu grant continued handling the query. In the accelerated
guest, unplug and return under the lock made the earlier Session negotiate
six components before unlock. The corrected Session negotiated zero and
restored both roles afterward. Both GPU runs passed their topology and input
checks. The stationary CPU runs passed their input checks and failed the
subsequent topology check while the fixed-size X client missed a resize.
Runs 18 and 19 used a client that repainted at the size in ConfigureNotify.
Both builds passed the full topology gate, with one output committed after
removal and two after return. The two builds again admitted zero and two
replacement panels respectively during lock. `held-comparison.json` and
`lock-pins.json` give the results and boot-image comparison for all three pairs.

## Question and boundary

Does the production Session component service settle a disconnected content
grant against the actual backend without losing retained pixels, a neighbor,
or the previous work-area reservation? The initial test/fixture checkpoint used
accepted Sophia `9ee301e74ef22a065dcb112dc1873c7e458dfec4`. This note preserves
that investigation, then records the bounded admission repair and its fresh
integration gate below. Neither closes
[t100](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t100).

The primary fixture calls unchanged `component_service::service_components`.
It uses actual private Unix sockets, negotiation, resource uploads, candidate
submission and feedback, the component registry, Session services and the
backend's retained-content admission, owned queue and custody. The extracted
existing backend `Target` supplies copy/device/flip completion explicitly.
Protected-peer evidence names the fixture process: no protected child is
launched. The initial `PendingPresentation` setup is supplied at the concrete
native submission boundary, bypassing Session's initial `submit_bundle` call;
it is not evidence of that entire preparation path. Projection and subsequent
Session observation, disconnect and settlement are production code.

The doc-hidden bridge is enabled only by the backend `test-support` feature
from a Session dev-dependency. It constructs no native device and does not
expose `NativeCompositionTarget`. Normal CLI native-session release dependencies
exclude the feature. The separate legacy `LiveMetadataShell` compatibility
control exercises recovery while paused and its own deferred settlement owner.

## Established joins

The primary panel has a completed candidate, then one submitted replacement
whose retirement is deferred behind an independently owned neighboring layer.
A second submitted candidate for the same output is correctly refused by the
real store; the first fixture attempt hit this bound and was corrected without
changing production admission.

Disconnect cancels the old grant's exact backend retirement claim while keeping
its source bytes, copied backings and reservation. The current target can issue
a real wire Action before disconnect; the same target cannot issue afterward.
A live neighbor remains connected. An absent runtime retains the Session
revocation obligation; a later production service visit settles it without
another message. Repeated settlement does not repeat the obligation.

A supported three-role profile, with its dock unopened, provides actual budget
headroom for the positive replacement control. The new epoch reuses resource
and candidate number 1. An old completed frame cannot give it a receipt; an old
action cannot issue, while its actually completed current target can. A changed
reservation (two pixels instead of one) appears only after replacement
completion. Neighbor resource upload proceeds independently. Final transfer
drops the actual fixture backend, leaving exactly four bytes owned by one
independent old consumer; its release makes the real accounting quiescent.
Claim cancellation, source release and copied-backing custody are distinct
assertions. Backend-produced or discarded old terminal outcomes are not claimed
as delivered to a disconnected client.

## Reproduced two-role circular wait

The installed-style panel/menu profile does not have the positive control's
headroom. Its panel reserves 40 MiB (8 staging + 16 resident + 16 retiring),
and its menu reserves 24 MiB (4 + 12 + 8). Together they exhaust the unchanged
64 MiB aggregate limit.

The fully opened three-role profile also exhausts that limit (24 + 20 + 20 MiB).
The positive control's unopened dock is therefore a material limit, not evidence
that the fully opened three-role profile can reconnect.

The ignored red
`two_role_panel_reconnect_progresses_after_all_old_native_work_completes`
runs explicitly and fails. It drops the fixture's independent old source lease,
completes all old native work through the deterministic target, and drives four
production retry/collection visits. Each retains the original panel attempt.
The neighbor remains connected. Observed accounting stays at 24 MiB + 4 bytes
reserved, with one retired epoch and one disconnected submitted candidate.

The custody path is:

1. `ShellComponentSession::stop` closes the exact connection. The epoch registry
   revokes admission and moves non-quiescent stores into its retired pool.
2. `settle_revocations` cancels `retained_projection_retirements` for that grant;
   it deliberately does not drop `runtime.shell_content` image leases.
3. Collection releases revoked resources only after their final real consumer
   ends. Completing copies and retaining lease-free history does not remove the
   current shell-content source image.
4. `reserve_attempt` needs a fresh full role allowance: 24 MiB + 4 old bytes +
   40 MiB exceeds 64 MiB. Negotiation cannot start, so no replacement can present
   and replace the retained source.

The panel disconnect path invokes no component removal. The explicit removal
call belongs to native-launcher closing. Topology replacement, neighbor exit,
or final backend shutdown is not automatic panel reconnect progress. This is
a demonstrated retained-pixels/admission circular wait in the tested owner join,
not merely a test-owned consumer refusing to release. No quota or production
semantics have been changed to hide it.

## Repair choices for review, not implementation

Reserved reconnect headroom would partition admitted role allowances so a
bounded predecessor and its successor fit together. The registry still owns
the aggregate accounting; Session retains source and work-area ownership until
replacement presentation. A meaningful guarantee must budget the maximum
allowed retained predecessor, not just an arbitrary spare four bytes. This
reduces steady-state per-role capacity and needs a reviewed admission policy.
That budget must include every retained staging, resident, retiring and backing
category and all overlapping retired epochs; resident capacity alone is not a
bound on the full residual.

Alternatively, a fresh grant could negotiate validated limits from the remaining
aggregate budget. The new peer must honor its actual advertised limits, with a
bounded minimum useful grant and explicit refusal when it cannot fit. This
preserves existing peers' limits but does not guarantee progress under every
saturation case. It must not inherit an old grant, renegotiate a live connection,
borrow unaccounted credit, or mint a completion to collect old storage.
Every `ContentLimits` relation must still hold. Subtracting a residual from
individual limit fields heuristically is not an admission policy.

Both choices must preserve exact epoch rejection, independent neighbor service,
finite retained state, old reservations until actual replacement, and real source
retirement. Raising aggregate quotas or forcibly freeing retained bytes is not
an option. The director owns the next repair decision and gate allocation.

## Fresh-grant budget design on accepted 69e16358

Signed `4d8d7966` is the design/control checkpoint, without production changes. The
director's <a href="../../../validation/specula/shell-reconnect-budget-modeling-brief.md">bounded admission brief</a>
defines the joint review. No production semantics, queues or live session have
changed. The prototype selector is confined to
`sophia-runtime/tests/shell_content_reconnect_budget.rs`; eventual acceptance
must call the production selector instead of retaining a parallel algorithm.

### Inventory and ownership

Active epochs reserve `S+R+T` source bytes and `R+T` backing credit.
Resource Begin charges staging, reserved resident and backing; reserved resident
overlaps the transfer's staging allocation and is not another source allocation.
End moves staging into resident without increasing backing. Explicit Retire
moves resident into retiring. On disconnect, `revoke` aborts every open transfer,
returning staging, reserved-resident and the corresponding backing credit before
the epoch enters the retired inventory. Remaining leased resources occupy both
resident and retiring classes: `P = resident + retiring`, equal to remaining
resource backing credit under the current implementation. Collection removes
only resources whose last real consumer has ended. No accounting update claims
that a submitted native frame completed.

Source holders include installed `(output, layer)` shell images, retained
projection frames, candidate references and queued/rendering native clones.
The successor uses the same Session-assigned layer; replacement releases old
source references per output, while independent consumers can retain them.
Old work-area and input transitions still depend on actual presentation, not on
successful negotiation. Native head targets and swapchain/copied buffers have
separate owners and bounds. Registry backing credit is one credit per resource,
not one per copy/head and not measured VRAM; this design does not charge those
head buffers to the 64 MiB content cap. Source lease release and copied backing
retirement remain separate assertions in the joined controls.

### Exact proposed selection

The runtime pure API is proposed as
`select_reconnect_limits(nominal: &ContentLimits, budget: ContentReconnectBudget)
-> Result<ContentLimits, ContentStoreError>`.
The registry supplies read-only current source/backing totals and same-profile
retired totals after real collection; the snapshot is not an independent ledger.
The Session connection owner chooses the nominal role profile, calls selection,
then calls the existing serialized reservation transaction without an intervening
peer operation. Transport publishes only the successfully reserved limits.

Keep `M = max_resource_bytes = 4 MiB`, all non-byte fields, grant identity and
`limits_generation=1` unchanged. The useful floor is `S=M, R=2M, T=M`: one full
staging resource, two resident resources and one retiring resource. For nominal
`S0/R0/T0`, `Q=S0+R0+T0`, own-profile retired source `P`, global source reservation
`U` and backing reservation `V`, use checked subtraction:

```text
A = floor4(min(Q-P, 64 MiB-U))
B = floor4(min(R0+T0, 64 MiB-V))
require A >= 4M and B >= 3M
R = floor4(min(R0, A-2M, B-M))
S = floor4(min(S0, A-R-M))
T = floor4(min(T0, A-R-S, B-R))
require S >= M, R >= 2M, T >= M
validate the complete ContentLimits; reserve using unchanged registry checks
```

`floor4` rounds down to a multiple of four bytes. Cold profiles remain identical.
Four retained bytes reduce the two-role bar from `8/16/16 MiB` to
`8 MiB / 16 MiB / (16 MiB-4)`. Source and backing checks remain independent even
though current resource accounting implies backing cannot exceed source.
Every malformed limit, arithmetic underflow, useful-floor failure or epoch
capacity refusal leaves the registry watermark and transport allowance unchanged.
Session's already-minted attempt numbers remain burned as before.

### Partition proof, repeated history and simultaneous reconnects

Within the component registry, `add` refuses duplicate roles. Bar, launcher and
dock map uniquely to Legacy, NativeLauncher and PersistentCatalog. Registration
closes at the first reservation attempt, so `has_dock` and the role set are
immutable. Nominal envelopes total at most 64 MiB: two-role `40+24`, dock profile
`24+20+20`, and smaller subsets. The component registry is privately owned by
`ShellComponentConnections`; its sole production admission path is
`reserve_attempt`. Separate legacy registries keep their existing behavior.

For each profile, the invariant is `active reservation + all retired P <= Q`.
Admission uses at most `Q-P`; revoke substitutes at most the old `R+T` for its
larger reservation; collection only decreases P. This induction includes every
failed tightened successor. Q always comes from nominal role limits, never the
last granted limits, so no additional allowance history is needed. An inactive
profile's global source headroom is at least its `Q-P`: another profile cannot
consume its envelope by reconnecting first. Both global checks remain defensive
guards. All reconnect orders preserve the invariant without holding a second
per-slot reservation. Three active epochs and sixteen total active/retired
epochs remain the existing metadata bounds, including zero-byte candidates.

### Refusal, diagnostics and client limits

The useful floor is not universal output capacity. Lom can upload a replacement
for one maximum-size resident image at `R=8 MiB`. Multiple outputs require
`sum(image bytes)+max(image bytes) <= R`; larger resident workloads can stop
updating. A retiring burst beyond T can hit Lom's five-second response timeout.
An image larger than M was already unsupported. Grants stay fixed for that
connection: no second Limits record, forced recycle or active-grant expansion.
Independent source review found that the live launcher sizes images from M and
its two-slot C upload owner returns Busy at staging/resident/retiring bounds,
retrying within existing deadlines. Executable behavior is not established by
that source review.

Refusal remains real when `Q-P < 16 MiB`: two-role bar P above 24 MiB, two-role
launcher above 8 MiB, dock-profile bar above 8 MiB and dock/launcher above 4 MiB.
Other global or epoch constraints also refuse. If only displayed predecessor
pixels hold this residual, it can remain blocked because only a successor could
replace them. No timeout frees that storage. Genuine independent consumer
release can restore capacity; these cases must have explicit positive controls.
Existing scheduling tries at most one slot per visit, rotates slots and backs
off from one second to sixty seconds. Each refusal ends that attempt; retries
bound the rate, not the number of attempts or time to recovery. No new scheduler
or collection-triggered wakeup is proposed.

The actual current error path is `ContentStoreError::Budget` through
`ShellTransportError::ContentStore` and `ComponentConnectionError::Transport`,
stringified by `ShellComponentProcesses::start` before reaching the service.
`Transport(ContentStore(Budget))` matches no `component_start_cause` branch,
therefore reduces to `cause=other`. The repair will add the exact safe
`content_budget` cause via `StartCause::ALL`, which the existing diagnostic
reducer already consults. Numeric evidence must be emitted at the reservation
owner before stringification, not parsed back out of free text.

Proposed records use the existing `sophia_shell_component schema=1` family:
`status=admission_refused cause=content_budget` or `status=admitted_reduced`,
with slot, role, exact fresh connection/content epochs, nominal/source/backing
capacity, own retired bytes/epochs, global available bytes/backing, required
floor bytes/backing and granted S/R/T for success. Add only those status/field
tokens to the reducer; bound byte values by 64 MiB, epoch counts by sixteen,
slot by two and identities by u64. Emit once per reservation outcome under the
existing retry rate, not each idle service visit. These are diagnostics, not
new wire records or mutable budget ownership.

The design executable has seven passing controls: nominal and full-validation
constraints (including protocol-valid but one-resource resident refusal),
unaligned headroom without rounding up, real revocation of staging with both
remaining source classes, both two-role orders, all six fully opened three-role
orders, sixteen repeated reduced retained epochs and atomic count refusal, and
28 MiB of actual pinned resources refusing until a real lease release lowers
the residual to 24 MiB. It uses unchanged registry admission but supplies
per-profile totals to a test-only selector; Session integration is not proven by
these cases. Focused execution and strict Clippy pass; logs are in
`sophia-borders/.artifacts/t100-budget/pure-final.log` and `pure-clippy.log`.

### Production repair checkpoint

The runtime now owns `select_reconnect_limits`, its shared
`content_reconnect_allowance` calculation and the measured registry projection.
The prototype selector was removed from the control executable. Subtraction
saturates at zero when headroom would underflow, causing
floor refusal; it never wraps into credit. Both selection and diagnostics use
the same computed available/required values. Session invokes this only at
component reservation, then publishes through the unchanged transport owner.
Legacy registries and all cold role profiles retain their prior behavior.

`admission_refused` carries `budget_constraint=bytes`, `epochs`, or `reservation`:
an epoch reason requires the measured count to reach the existing capacity;
an otherwise unexplained reservation Budget is not labeled as epoch exhaustion.
The record includes active and total epoch capacities. One slot can occupy the
shared sixteen-slot inventory and block another slot even when byte envelopes
fit; the byte partition is not epoch fairness. The existing disconnect clears
transport and calls exact `epochs.disconnect(store_grant)` before fallible
endpoint release. An ignored endpoint-release error does not leave the old
registry grant active; no new compensation or lifecycle state was added.

The original two-role progress control is enabled and passes. The replacement
test now covers the full two-role profile and a fully negotiated three-role
profile, preserving old work-area bands until simulated replacement completion.
Repeated Session successors keep exact old leases, and a real 24 MiB plus
four-byte predecessor refuses until an independent four-MiB consumer releases.
These retain the original current-process peer evidence, supplied initial
pending-presentation and simulated native-completion limits. Eight focused
Session joins pass. A separate actual reservation test captures host output,
then checks its reduction: fifteen reduced grants, one count refusal, no idle
record, and actual source release reopening a slot with the refused attempt's
identity still burned. Literal-only reducer tests are supplemental.

Independent client controls are supplied by signed `aad0e262` and corrected
`3f839a38`. Their durable bundle is
`~/.local/state/sophia/development-evidence/t100-reduced-limits-3f839a38`;
its SHA256SUMS digest is
`9fbde2640df8584aabfb477c6aa8e2e23b8ccef0d9cc1f3fd602a187957bde9a`.
Four Rust cases exercise real generic transport/client welcome and resource
admission, and C decoder/upload cases exercise staging/resident/retiring pacing.
A refused Begin does emit status 3; the corrected resident-bound negative fails
in 0.08 seconds with status 3/reason 2. The earlier timeout explanation is
withdrawn, with the original log retained.

Lom `ad34986` pins protocol/client `2e569301`: the limits codec and validation/
layout code compared is identical, not the whole protocol or client crates;
catalog, candidate, action and visibility drift exists. Bemenu `7d2d2399`
vendors `c2ff3fcd`; forty of forty-two C vendor files match, with `fields.h` and
`shell_wire.h` differing in catalog vocabulary, not limits/upload behavior.
Those precise comparisons support the paired library controls. They are not
Lom/bemenu executable runs, physical acceptance or evidence for arbitrary
multi-output workloads.

### Joined repair validation

Signed production checkpoint `f0124607`, joined with the independent client
controls at `bf0e70e44b4a34b9c5fbe12a1f48075293146929`, passes the device-hidden
runtime/client suites (297 passed, zero failed, one ignored), all-feature
backend/session suites (1,760 passed, zero failed, 39 ignored), and the full C
wire gate. The original two-role progress control is enabled, not counted as an
ignored red. Strict affected all-target Clippy, workspace all-target checking,
formatting, whitespace, metadata and layout pass. Per-stage exits and timings
are retained with the candidate evidence.

Two compiled repair negatives fail their intended assertions: omitting the
same-profile retired debit breaks the repeated-grant bound, and restoring full
nominal admission breaks the original two-role Session reconnect control.
`negative-controls.json` records the original and mutated source hashes and
exits; sources were restored before the passing broad checks. Earlier failed
controls and the initial dock-greeting fixture failure remain separate logs.

Evidence is retained under
`~/.local/state/sophia/development-evidence/t100-budget-bf0e70e4`, with a
SHA256SUMS manifest. The disk cache
`sophia-t027/.artifacts/t026-target` was exclusive to this lane during these
checks; compiler paths identify `sophia-borders`, and candidate test-binary
identities (including feature variants) accompany the report. The cache is released after the worktree
checks for the director's separately pinned integration gate.

This is bounded headless repair evidence, not final main-gate or physical
acceptance. The genuine saturation and shared epoch-inventory refusal zones
remain. No queue closure, main-tree operation, installation or reload is part
of this checkpoint; the broader t100 exits remain open.

## Evidence and remaining exits

Worktree logs are in `sophia-borders/.artifacts/t100/`. `joined-6.log` records
four passing controls and the explicitly ignored known red;
`two-role-progress-red.log` records its assertion failure and accounting.
`negative-controls.json` records exact original/mutated source hashes and exits.
Both compiled negatives fail at the production claim-cancellation assertion:
skipping the service settlement calls, and substituting the successor grant.
The native-release feature graph is retained separately.

The disk cache at `sophia-t027/.artifacts/t026-target` is allocated exclusively
to this lane during these checks. Its pathname does not identify the source:
the retained compiler paths name `sophia-borders`, and the executed test binary
is checksummed in the evidence. No concurrent writer used this target.
The new default feature combination exposed two existing libinput-dependent
runtime-tick tests without their feature guards. Their precise guards were
added without enabling libinput in the bridge; the failed build log is retained.
The workspace check similarly exposed an EGL-only allocator test under GBM
without EGL; only that test and its imports gained the existing EGL guard.

Final owner verification records 1,753 passing tests, zero failures and 40
ignored across the backend/session all-features suites. The focused join run
has four passes and one ignored known red; running that red explicitly still
fails the reconnect-progress assertion. Default and all-features test builds,
strict affected all-target Clippy, the GBM-without-EGL renderer check, workspace
all-target check, formatting, metadata and layout pass. `identities.json` records
the executed native-session binary hash and exclusive cache/source paths.
The first parallel fixture run exposed a timestamp-based temporary-path
collision; a process-local atomic counter now gives each fixture a unique path.
That failed log, the feature-build failures and the compiled negatives remain
alongside the passing reruns. None is counted as accepted reconnect progress.

### Integration gate: diagnostic child lifetime

The first default workspace gate on signed `1c780ccd` stopped at the CLI
`scanout_records_reach_capture_independently_of_console_logging` test. Its
capture child exited successfully and all seven expected records matched;
the subsequent `recording=stopped` assertion failed. The fixture removed its
store during unwinding, so its final health and storage-error counts cannot be
reconstructed. The original failure remains in
`sophia/.artifacts/t100-1c780ccd-qaeeapr4/workspace.log`.

`Capture::drop` intentionally waits at most 500 ms to preserve recovery latency;
it does not promise synchronization before returning. The child previously
exited immediately afterward, potentially ending the still-syncing worker.
The capture, storage and tracing-layer sources are unchanged and have no new
feature branch. Three independent direct-child pins of the original binary
passed in 0.14–0.17 seconds with seven records, two discarded records, zero
storage errors and stopped health. Their report is in the gate's
`diagnostic-child/report.json` (binary SHA256
`32826ff68b6a4dbd15a9a00a3fdfa35152ba4b6b8a1226ebfdffe65530ac05ea`).
These support an intermittent fixture-lifetime assumption; they do not recover
the original child's missing final state.

The fixture now keeps the child alive after drop and polls for the actual exact
stopped-health line for at most five seconds. Failure reports the last health
or read error, path, PID and elapsed time. The production 500 ms bound and APIs
are unchanged; the parent still checks exact records and health accounting.
The corrected exact CLI test passes (one test, 0.15 seconds); strict Clippy for
that integration target, formatting, diff and layout checks pass. Worktree logs
are `diagnostic-fixture.log`, `diagnostic-clippy.log` and
`diagnostic-layout.log` under `.artifacts/t100/`. These focused checks preceded
the fresh full default workspace gate recorded below.

## Joined checkpoint gate on 2026-09-25

The signed test checkpoint `1c780ccd245870d1fd79f792267799da7f9a5a60` and
fixture-only follow-up `d5dfbe71cedb62141aad446680adfafe35bdfa4b` were reviewed
for integration. On the exact latter candidate, the fresh main-tree default
workspace suite passed 4,481 tests with zero failures and 37 ignored. Formatting,
whitespace, metadata and layout checks also passed. The device-hidden wrapper
cleared inherited live-session variables, used private runtime and temporary
directories, and kept compilation at two jobs with reduced priority. The source
identity and clean tree matched before and after the gate.

The passing report and logs are checksummed in
`~/.local/state/sophia/development-evidence/t100-d5dfbe71-main`. The failed
first main gate and retained direct-child observations remain separately in
`~/.local/state/sophia/development-evidence/t100-1c780ccd-main-red`. The owning
worktree's broader native checks, compiled negative controls, feature graph and
rebase equality proof retain their own `t100-1c780ccd` bundle; the diagnostic
follow-up retains its `t100-d5dfbe71` bundle.

This integrates deterministic test coverage and the investigation, not a
reconnect repair or t100 closure. The explicit progress red remains unresolved.
No new cross-repository family or physical acceptance is claimed; production
behavior and the paired WM/shell wire are unchanged. No installation or live
reload accompanied the gate.

The evidence is headless development coverage. It does not establish physical
KMS/driver completion, protected launch, installed two-role recovery, successful
VT resume, all topology/scale/revocation transitions, a complete Session/WM/Lom
causal workload, real resource residency/latency, or attended normal exit. Those
remaining [t100 exits](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t100)
and the t069/t097 prerequisites remain open.

## Fresh repair integration gate on 2026-09-25

The exact signed repair candidate
`e77db791e57371cc254e0c88a2a2d0e4ad2a3252` passed a fresh main-tree gate:
formatting, whitespace, metadata and layout; the default workspace suite with
4,495 passes, zero failures and 37 ignored; and all eight native-protocol-family
phases. The workspace suite took 180.653 seconds and the family 378.581 seconds.
Execution used two build jobs, reduced priority, hidden devices, private runtime
and disk-backed temporary directories, with inherited session endpoints cleared.

The family used clean fixed Hagia `97ed593e7b6829054f7143cf621ae5fd789bded6`
and Narthex `50b9014d96f675f515b5e092c071427fb8e34423` checkouts, plus Lom's
diagnostic `97b6f6345176841ebf0398df468015febe59fd6c` binary with SHA256
`bf32e46e5955131c41aac60f942ce7df69e9ae29c612b18beb4bc6efd2948b04`.
The protected shell phase reports `lom_content=complete`, including its two
lifecycle controls. Start and end identities match; the main candidate stayed
clean throughout. These are the family gate's fixed clients, distinct from the
source comparisons and supplied reduced-limit peers documented above.

Reports, logs, identity captures and the final Markdown-only tree comparison are
retained with checksums under
`~/.local/state/sophia/development-evidence/t100-budget-e77db791-main`.
The worktree repair and independent Rust/C mutation bundles remain separate;
the original failing reconnect control is retained as historical evidence.

The tested repair admits useful fresh grants around retained sources while
preserving the nominal role envelopes, existing consumers and exact epoch
authority. Genuine useful-floor or shared epoch saturation still refuses.
This gate does not establish physical KMS completion, installed recovery or
arbitrary multi-output client capacity. The broader t100 exits and t069/t097
prerequisites remain open. No installation or live reload accompanies this
integration.
