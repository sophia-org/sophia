---
id: queue-16
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# Portals and confined applications

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-12-candidate-queue.md).



## t045

Promote a confined daily-driver group only after Kitty and Firefox pass their
grant and recovery gates.

### Release acceptance

Group the remaining checks in one agent-driven visit on an identified
signed release before promotion. Record the release, provider revisions,
session, grants, observed effects and recovery. Retain the earlier
[portal evidence](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#current-resumption)
within its scope. Repeat affected workflows when the candidate changes.

* Verify each application's grants and recovery in the confined group.
  Keep named application integration outside Sophia.
* Verify [file and URI selection](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#attended-checks-before-daily-use)
  with the release's selector. Include the open, save, cancellation
  without publication and receipt by the selected handler. The private
  fixture cannot qualify the release.

Discover grants first. Use admitted 9P operations for setup, execution,
observation and cleanup. Capture the selector's decision, grant or refusal,
bytes received by the intended handler, application recovery and cleanup.
Record only redacted results. Keep trusted prompts and credentials outside
the input driver.

The [administration export](../../scripting.md) has no arbitrary application
input. The [disposable X11 grant](../../sophia-operator-security.md#disposable-agent-bridge)
ends on a focus change or a second window. A window-specific grant cannot
follow focus into a separate selector. If an admitted operation is missing,
record the gap and continue the other checks. Leave the affected claim open.

### One release visit

One agent-driven run on the real machine with the installed signed
release can close every row whose required effects the capture establishes.
Tie each result to its build, grants, target, action, observed effect and
recovery. Injected input establishes only the software path. Watching is
optional. Record any discrepancy the observer sees as a finding, including
one absent from the capture.

Include each row when its software checks pass. Each row keeps its own dependencies
and can close independently. Use separate logins for the Narthex reference
profile in t018 and the Konche profile in t081.

| Row | What to verify on the installed release |
| --- | --- |
| t018 | Check bars and hidden-member clicks in each tab layout, on both outputs and scales. Include fullscreen, floating occlusion, shell restart and logout. |
| [t039](queue-14-native-wm-and-shell-product.md#t039) | Use the t018 reference login if it selects the signed Narthex build. Bind the profile and program hash to the session. Verify descriptor negotiation, revocation, retirement and recovery at a fresh epoch. Check that the WM receives no shell metadata. |
| [t041](queue-14-native-wm-and-shell-product.md#t041) | Switch away before a delayed Kitty child maps. Verify the originating output and workspace, unchanged focus on the new view, and the geometry, stacking and focus of a real dialog relative to its parent. |
| [t045](#t045) | On the release selector verify open, save, cancellation without publication and URI delivery to the chosen handler. Check Kitty and Firefox grants, recovery and cleanup. Keep trusted prompts outside the input driver. |
| [t056](queue-21-other-deferred-work.md#t056) | With VRR enabled on the Dell S3222DGM, verify that display refresh intervals follow the content. The current packaged profile requests VRR off. |
| [t060](queue-11-parallel-production-readiness.md#t060) | Check menu placement against the pointer and complete one drag past a window edge. |
| [t062](../investigations/744uylx4-explicit-pointer-grabs-must-replace-their-own-click-lease.md#grab-cycles-on-an-unidentified-surface-2026-12-23) | Identify Brave in that session, verify continued interaction after clicks and check for repeated grab rejections. Timing alone cannot identify the surface in the December 11 recording. |
| t081 | Run the Konche desktop matrix and soak with the candidate and budgets specified for that task. |
| [t552](cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md#t552) | On the x13 verify distinct pictures and pointer movement on the laptop panel and the DisplayLink monitor. Check that both lock, the panel stays usable when unplugged and the dock displays again after reconnecting. |

Discover the available grants before each workflow. A single-window
grant ends when a second window appears. Record any unavailable step
and continue with the independent checks. Keep a separate result for
each row even when the sessions or actions overlap.

Keep a single human checklist for observations the capture cannot supply.

- Confirm that the panels display the picture. Watching the run can cover this.
- Check physical VRR on the Dell for t056 with VRR enabled.
- Confirm that the physical keyboard and pointer work.

Login, session lock and GPU recovery keep their own physical checks.

## t046

The [software guest checks](#integrated-t046-exit) passed on December 19.
The [December 20 rehearsal](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#clipboard-and-drop-in-one-login-december-20)
joined clipboard and drag in one login and checked both virtual outputs.
The [tty4 retry](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#physical-drag-on-tty4-december-20)
verified both selections, cancellation and a copy between monitors on
the installed release. The operator confirmed the visible sequence
for cancellation and copy.
The [notification check](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#notifications-on-tty4-december-20)
also passed. The [release check](#release-acceptance) retains the remaining
file and URI selection evidence required before daily use.

On October 14, after t319 acceptance, niltempus explicitly included the
remaining portal paths in the core architecture to finish before Engine
optimization. This promotes the existing scope to implementation and
acceptance; it does not waive the audits or per-slice gates below. Reuse the
accepted output-capture evidence from t319. Audit and deliver the remaining
clipboard/INCR, Xdnd, URI/file launch, prompt, notification and descriptor-handoff
paths through their existing owners, with minimal independent clients.

Add evidence-driven X11 `INCR`, Xdnd, URI/file launch, prompts,
notifications, and capture/FD handoff through portals.

Audit each existing reducer, frontend adapter and production service separately
before extending it. X clipboard delivery does not establish native clipboard
history access; a NotificationPortal command does not establish a native
notification-provider path. Scope each promoted slice to its missing join,
including prompt/authentication disclosure where required.

Exit per slice: explicit source/recipient grants, bounded payload/action/data
transfer, cancellation, revocation and owner replacement; a minimal independent
provider proves the complete wire/owner route, including denied/stale/foreign
requests and backpressure. Use t109 presentation admission where needed. No
notification center, clipboard manager or prompt UI product is required.

The capture slice also carries the session lock's screen-capture gate, which
t292 left here because no portal executor existed: while the session is
locked, a capture or frame handoff is refused and none in flight completes
after the lock is applied
([lock plan](8jcykhdc-secure-session-lock-authority-and-lock-provider-role.md#t292-session-lock-state-and-input)).

The [OSC 7501 investigation](../investigations/0photrwd-osc-7501-reports-program-status-through-admitted-notification-clients.md)
adds terminal-originated status notifications as a use case for the generic
notification route. Parsing, task records, progress aggregation and selection
of notification-worthy transitions stay in the terminal or multiplexer.
Sophia admits the sender and bounds delivery; program-supplied labels confer
no identity or permission. Authentication/approval status must not become
trusted credential entry, grant approval or automatic input. No OSC-specific
service, Engine parser or public wire format is introduced by this requirement.

Notification acceptance must cover denied/foreign grants, spoofed labels,
hostile text, explicit handling of text-size limits, rate and queue bounds,
sender replacement, revocation and stale status. Use independent generic
clients in Sophia tests. Terminal repositories own OSC parsing and prompt/reset
lifetimes; task clearing must not silently imply desktop dismissal. Keep rich
task trees outside the initial notification route. This adds no separate task
or change to the critical-path order.

The approved [Kitty/Ghostty interoperability cases](../investigations/u399qgtv-kitty-protocols-as-interoperability-evidence-for-sophia-portals.md)
also require exact binary/MIME clipboard delivery with explicit overflow
failure; trusted prompt attribution derived from admission rather than caller
names; sender- and generation-bound notification replacement, dismissal and
activation; and typed drag/file handoff that never interprets a remote path as
a local file. Test stale and foreign notification actions and failed-transfer
effects on retained clipboard data. Terminal protocols remain client-side;
Sophia's generic conformance tests must not depend on a named terminal.

The October 14 follow-up makes the broader transfer findings acceptance
requirements too. Preserve the complete MIME offer through executor custody
and prove selection of a non-first type. Bind user-initiated paste grants to
one recipient, selection generation and transfer; reject reuse after completion,
replacement or revocation. For file handoff, prove destination confinement,
directory/link handling, byte bounds and cleanup after cancellation or failure.
Cancellation must reject foreign and stale requests. These cases include
Ghostty's prompt-attribution lesson and the historical clipboard truncation
report; retain the OSC 7501 status cases above. Terminal passwords, labels and
request IDs supply no Sophia authority.

The [2026-10-09 screenshot report](../investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md)
adds an operator and agent use case: one authorized image of a selected window
or composed output, including accelerated content. A minimal CLI/provider
path should return bounded image data with target, dimensions and frame
identity, and a distinct refusal or unavailable result when no capture can be
produced. Audit the existing CPU-backed GetImage path separately; a successful
read of zero-filled backing is not proof of the visible frame.

For this slice, prove the selected window/output using a generic known-pattern
client, including accelerated presentation, and declare crop, occlusion and
cursor semantics. Cover resize or output replacement while pending, bounded
completion, recipient isolation, cancellation and the lock gate above. A CLI
caller and an agent use the same explicit grant; no new input permission is
implied. Live desktop capture does not depend on completing the separate
[t303 VKMS investigation](../investigations/jweorh0z-headless-sophia-validation-and-capture-with-vkms-writeback.md#t303).

The [namespace prerequisite review](../investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md#namespace-prerequisites-for-capture-2026-10-09)
maps t133 admission, t142 live client groups and related work. It recommends
proving admission and confinement before shipping capture, while permitting
portal design and isolated tests alongside them. The accepted
[one-core delivery plan](jsschoen-converge-public-roles-on-one-9p-core.md#first-deliverable-and-dependency-order)
now places authenticated admission, group proof and recipe composition before
shipping the t319 output-capture bind. t315 supplies portal control and the
generic bind seam while preserving current X clipboard execution; it does not
wait for clipboard support through a future 9P application frontend. This
t046 row retains the later executor gaps and their per-recipient acceptance,
without making them prerequisites for the first screenshot.

### Bounded text from an X source, December 18

`65df29ff4` reports a refused source reply to the collector immediately.
`f3cbbacea` accepts incremental text from the bound X source under the
64 KiB limit in `docs/namespaces-and-portals.md`. The `x11_wire` tests
in `clipboard_source_incr.rs` cover both byte orders, a split UTF-8
character, exactly 64 KiB, overflow by one byte, malformed headers,
a foreign writer and a change of owner. The coordinator tests in
`clipboard_files.rs` deliver text to an X recipient for both selections.
They also check lock, overflow and expiry while chunks keep arriving.

That proof covers the X source. The [recipient tests](../../../crates/sophia-x-authority/tests/x11_wire/clipboard_recipient_incr.rs)
exercise both selections at a reduced threshold. The production v1
limit keeps each reply in one property. The [typed offer tests](../../portal-authority.md#typed-transfers-and-first-reads-december-18)
cover a second, binary choice with supplied adapters. The
[X tests](#t359) exercise the same choice with the selection owner.

## December 18 implementation and acceptance

Run the transport and clipboard work alongside the remaining physical
GPU checks. Keep the [common transfer authority](../../portal-authority.md).
The X adapter translates selections, properties and events. Session
registers the authority and supplies policy. The 9P owner alone issues
grants and records terminal outcomes. Neither the WM nor Engine receives
portal payloads. Same-namespace X transfers keep ordinary X semantics.

For each capability, exercise the actual owner and an independent generic
peer. Require explicit directional permission, one execution per grant,
rejection of stale and foreign actions, cancellation on lock, disconnect,
owner replacement or expiry, and progress under bounded pressure. Retain
negative controls and candidate identities. For public changes, specify
wire fixtures, test both SDKs independently, refresh their signed pins
together and prove compatibility with the previous release.

### t358

Qualify the short-lived private requester and authenticated recipient
separately under the [local transport contract](../../local-9p-transport-trial.md).
Use one Session budget and a dedicated descriptor channel per attempt.
Check the exact admission across cutover and delivery. Retain socket
setup and liveness. Clean decline preserves the socket, ambiguous
cutover ends the connection without replay. Test queued work on both
sides of arming, pending reads, journal credit, expiry during setup,
revocation and release of mappings and descriptors. Compare short
transfers and idle readers before enabling automatic selection for each
pair. Include capture revocation and 4K reads. Transport adds no rights.

The [December 18 SDK checks](../../portal-authority.md#automatic-recipient-openers-december-18)
cover both recipient openers, the previous socket clients and a
requester stalled after Prepare. Keep the two rollout decisions
separate. The [requester](../../portal-authority.md#private-requester-transport-trial-december-18)
and [recipient](../../portal-authority.md#authenticated-recipient-transport-trial-december-18)
measurements show higher median costs with rings. The
[idle and journal checks](../../portal-authority.md#idle-workers-and-pending-reads-december-18)
found similar idle costs and a missing wake on both transports.
`68cc16fb9` fixed that wake. The private requester keeps the socket
default because it opens a connection per transfer. The recipient
keeps it because the optimized 4K read took over twice as long on
rings. Both SDKs can still negotiate with a trial host.
Installed capture acceptance covers the socket path.

### t359

Preserve the complete ordered MIME offer until execution. Bind the chosen
type and one paste to the recipient, transfer and selection generation.
Require exact bytes for a non-first binary type, including embedded zeros.
Preserve the previous value on failure. Exercise both X selections,
both byte orders and both ends of INCR. Keep v1 at 64 KiB. Negotiate
larger transfers separately with bounded chunks, total size, credit,
deadline, cancellation and an explicit refusal on unsupported peers.

On December 18 the [joined X tests](../../../crates/sophia-x-authority/tests/x11_wire/clipboard_recipient_incr.rs)
sent 64 KiB through the 9P coordinator with INCR at both ends. For
CLIPBOARD and PRIMARY, the peers used opposite byte orders, then
swapped them. Source chunks of 10,001 bytes and recipient chunks of
16 KiB split different UTF-8 characters. All bytes, including embedded
zeros, arrived intact. An invalid final byte caused refusal and left
the previous property intact. Only the test lowers the recipient
threshold. The production v1 limit still fits in one reply.

In `71a66141c`, the [X adapter](../../namespaces-and-portals.md#x11-clipboard-and-primary-reference-flow)
asks the selection owner for `TARGETS` under one grant. Choosing a
MIME type takes a second grant. The 9P owner retains the ordered
offer through execution. Dropping that offer before execution made
the [binary paste test](../../../crates/sophia-x-authority/tests/x11_wire/clipboard_files.rs)
fail. On both selections, the joined tests transferred 65,536 bytes
of the second type through both ends of INCR, including every byte
value. They refused a foreign client naming the same window, a
second use, a stale owner and a choice after a lock cycle. Filling
all 64 slots refused the next offer. After a lock cycle, a fresh
offer could use the space again. The [X conformance suite](../../../tools/probes/x11_conformance)
passed all 164 cases. Local logs and controls are in
`~/.local/state/t331/t359-mime-iI5oVTgM/`.

The [independent SDK checks](../../portal-authority.md#independent-clipboard-peers-december-18)
in `9362b92b9` use Rust `f600271` and C `8018d89`. Each requester
selected the second type and each authenticated recipient read
65,536 binary bytes. The two roles ran separately with supplied
data. No installed desktop was involved. Controls changed the last
byte and admitted an otherwise unoffered type. Logs and hashes are
in `~/.local/state/t331/t359-sdk-lperkmIF/`.

In `bf9b62536` the private requester waits for each write reply and
sends at most 16 KiB per range, subject to msize and iounit. The
owner rechecks pair policy throughout custody. Removing that check
let the next byte through after withdrawal and let queued work reach
the executor. The [wire tests](../../../crates/sophia-portal/tests/support/portal_journal.rs)
interrupt a partial upload on lock, expiry, disconnect, replacement
and policy withdrawal. A new connection recovers the slot on both
transports. In `8dd129d9a` the requester stops after acknowledging
`Refused`. The old extra clunk could hide the refusal behind a
broken pipe when the owner offered rings.

The [revision 2 decision](../decisions/7guxpmjw-negotiate-larger-clipboard-transfers-before-collecting-bytes.md)
began with a private requester trial in `5916c770e`. A test
registration supplies both capabilities and an executor. The
second MIME type arrived intact at 65,537 bytes and 1 MiB over
sockets and rings. The owner denied 1 MiB plus one byte. See
`~/.local/state/t331/t359-stream-Ib3ERJGY/`. The
[v1 upload](../../sophia-portal-files.md#requests-grants-and-payload-custody)
and [recipient object](../../portal-client-files.md) still stop at
65,536 bytes by default.

The trial reached `177792894` on December 18. Both
adapters must opt in. Coordinators sharing one execution fence can
hold eight grants for revision 2. A ninth request failed before
collection and succeeded after the last reader released a slot.
The trial counts a full object even for short pastes.

In `79aba93b2` a confined client opened `clipboard-v2` through
Session launch authentication and read a 1 MiB binary object from
`transfer-v2`. The v1 name stayed absent. Closing the profile made
the data fid stale. Separate binding tests covered failed replacement,
queued delivery and reopening. The test supplies policy, source
bytes and registration. Session has no default larger profile.
An idle reader initially kept its object past the read deadline.
In `177792894` the connection's ordinary poll reclaimed the object
while the same reader stayed open.

The X tests in `008635797` used the ordinary INCR threshold for
CLIPBOARD and PRIMARY in both recipient byte orders. A single stored
property holds at most 256 KiB. Refusing an oversized append ends
the transfer before a later notification can publish a prefix.
Source INCR carried 1 MiB. Four unread pastes filled the 4 MiB X
delivery budget. The next paste left the previous property intact
and a fresh paste succeeded after expiry.

In `53f821f1c`, eight idle native readers held a full 1 MiB each.
The ninth grant failed before collection. Polling reclaimed all eight
objects and the next eight transfers succeeded. The
[owner](../../portal-authority.md#negotiated-clipboard-delivery-december-18)
accounts separately for collection, upload and recipient storage.

`e2c6cbace` pins C `8e59b76` and Rust `eee1646` to the same
[requester](../../sophia-portal-files.md#opt-in-clipboard-revision-2)
and [recipient](../../portal-client-files.md#opt-in-clipboard-revision-2)
fixtures. Each requester selected a non-first binary type at 65,536,
65,537 and 1,048,576 bytes. Both received a denial at 1,048,577.
The peers also exercised refusal, cancellation, partial upload,
disconnect and loss of the outcome. Each authenticated reader
checked all three accepted lengths and lost access on revocation.
The previous SDKs passed against the new owner and the new SDKs
passed against v1 owner `75e21f21b`. In `ce0d4faa4` both generations
of requester also kept their v1 bound when the owner could offer v2.

A mixed registration exposed a smaller upload through the ordinary
`transfer` name. The [binding test](../../../crates/sophia-portal/tests/support/typed_offer.rs)
reproduced it before `f07376df9`. Now the original reader alone can
read that paste and closing the profile revokes the data fid.

`7377e8fd1` adds `--clipboard-v2` for X. The option adds no pair
permission. With the normal threshold the [X peers](../../../crates/sophia-x-authority/tests/x11_wire/clipboard_stream.rs)
chose the second MIME type and transferred 1 MiB through both ends
of INCR. They swapped byte orders and repeated the check for CLIPBOARD
and PRIMARY. A second use failed. The SDK roles ran separately
with supplied policy and data. Logs and hashes are in
`~/.local/state/t331/t359-peers-EVgVlybH/`. These are device-free
results. The installed desktop still uses its previous release.

The default workspace rerun passed 6,489 tests with 119 ignored.
An earlier run observed `ClientDisconnected` where the X input test
`a_recipient_disconnect` expected `WriteFailed`. It passed 100 times
in isolation on both the original master and the candidate. The
cause remains unknown. No assertion or timeout changed.

### t360

Admit an independent policy provider through t109 and t324. Display
only owner-derived identity as trusted. Keep application labels untrusted.
Resolve one pending request asynchronously by allow-once, denial or
expiry. Recheck the original security interval before issuing a grant.
A stalled prompt must leave input, rendering and unrelated decisions
responsive. Keep credential entry separate.

The [independent policy providers](../investigations/zpi87t8y-one-provider-decision-releases-one-portal-request.md)
exercised both decisions and disconnect through the issuer and portal
owner. While one decision waited, an unrelated pair and the presented
edge made progress. The edge completion was simulated. The
[December 20 guests](../investigations/zpi87t8y-one-provider-decision-releases-one-portal-request.md#waiting-for-a-decision-december-20)
also exercised input and rendering during the wait and rejected approval
after edge replacement. The [installed prompt check](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#clipboard-prompt-on-tty4-december-20)
passed with operator confirmation of the direction, launcher response
and lock coverage on both monitors.

### t361

Route Xdnd enter, position, status, leave, drop and finished through
X authority. Bind copy to one source, current target, selection and
negotiated type. Recheck on drop and delivery. Exercise a change of
target during drag, cancellation and a non-first offer. Refuse move
and link. A foreign window or arbitrary ClientMessage grants no access.

The [independent clients](../investigations/r38llczz-copying-an-xdnd-drop-after-the-source-pointer-lease-ends.md)
copied the fourth offered type through Session and the 9P owner.
The [wire tests](../investigations/r38llczz-copying-an-xdnd-drop-after-the-source-pointer-lease-ends.md#one-conversion)
cover cancellation, pressure, ownership changes and refusal. Keep the
64 KiB limit even when clipboard v2 is enabled. Ordinary toolkit drags
still need a way to continue after Session ends the source input lease.

### t362

Exercise file open and save with explicit source and destination grants.
Keep descriptors on an independently authenticated channel. Check links,
directories, name collisions, bounds and cleanup after partial failure.
Never interpret a remote path locally. Route http, https, mailto and tel
through admitted handlers. Verify the actual effect and reject replay.

The [protected C and Rust peers](../investigations/t8yckbbq-one-grant-opens-or-saves-a-file-or-delivers-a-uri-to-its-handler.md)
opened a sealed snapshot, saved to a new name and received each of the
four URI schemes. The [cancellation checks](../investigations/t8yckbbq-one-grant-opens-or-saves-a-file-or-delivers-a-uri-to-its-handler.md#cancelling-a-file-handoff-december-20)
verified that the client can decline an open or save without an early
disconnect or a second selection. Session supplied the approvals.
Verify operator selection on the signed release at [t045](#release-acceptance).

### t363

Admit bounded notification publication separately from policy prompts.
Bind replacement, activation and dismissal to sender and generation.
Test hostile text, queue and rate limits, spoofed labels, expired actions
and provider replacement. Actions never execute caller-supplied commands.

The [protected notification peers](../investigations/07hdfca6-only-a-presented-action-can-settle-a-notification.md)
replaced a notice and selected its second action in both directions
between C and Rust. Session checked the presented target and rejected
late and foreign acknowledgements. The paired tests supplied display
completion. In [four virtual desktops](../investigations/07hdfca6-only-a-presented-action-can-settle-a-notification.md#expiry-and-provider-replacement-december-20)
the clients handled expiry and loss of a presented edge. The
[attended trial](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#notifications-on-tty4-december-20)
checked visible attribution, activation, dismissal and revocation at lock.

### Integrated t046 exit

Require the six capability proofs above. Join X and 9P sources and
recipients through the real coordinator, run generic software guest
workflows and retain evidence for each transport. Reuse the installed
t142 and t319 evidence within its scope. Run software regressions in
isolated guests. [t045](#release-acceptance) requires captured results for
changed workflows on an identified signed release before promotion.
Named application integration stays outside Sophia.
Screen recording remains a separate capability.

The [December 19 software guest](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md)
joined X and 9P in both directions and exercised protected providers,
ring negotiation and revocation. It supplied the edge presentation
and capture frames. The [December 20 regression](../investigations/qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#automated-regression-december-20)
repeated the checks with file cancellation included.
