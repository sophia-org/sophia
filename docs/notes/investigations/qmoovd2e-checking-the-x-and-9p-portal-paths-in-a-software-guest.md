---
id: qmoovd2e
date: 2026-12-19
kind: investigation
status: closed
tags: [investigation, portals, session, x11]
---
# Checking the X and 9P portal paths in a software guest

## Current resumption

The [tty4 retry](#physical-drag-on-tty4-december-20) passed both clipboard
checks, drag cancellation and a copy between monitors. The
[permission prompt](#clipboard-prompt-on-tty4-december-20) and
[notifications](#notifications-on-tty4-december-20) passed their
attended checks in separate test profiles.

The [automated suite](#automated-regression-december-20) covers the
integrated software paths. The [partial run](#partial-handoff-on-tty4-december-20)
established only the open. Keep [file and URI handoff](#attended-checks-before-daily-use)
with [t045 release acceptance](../plans/queue-16-portals-and-confined-applications.md#release-acceptance).
The installed release predates the [file cancellation fix](t8yckbbq-one-grant-opens-or-saves-a-file-or-delivers-a-uri-to-its-handler.md#cancelling-a-file-handoff-december-20)
in `b714e5508`.

## Automated regression, December 20

On crunch, `sophia-check-portals` builds the current checkout offline,
boots two isolated guests and checks the results against the pinned
SDKs and expected cases. Neither guest needs a desktop login, physical
display or input device. The runner depends on the local guest images,
kernel and signed t362 suite. Review those pins and the expected cases
when the suite changes.

At `8cad8d5f4` both boots passed 118 top-level checks each. They covered
the handoff owner, portal files, independent C and Rust providers,
transport selection and revocation, X and 9P clipboard transfers in
both directions and Xdnd. Each replay matched ten executable hashes
and rejected nine altered results, including lost cancellation evidence.

Verify the signed manifests under `~/.local/state/t331/` in
`t046-regression-7DB1j27F/` and `t046-check-bmYjYLpq/`. Run
`bash replay` in the first directory to check both boots and the
partial session below. The suite uses supplied approvals. It cannot
show that a person picked a file or handler.

## Partial handoff on tty4, December 20

Session `20261220T193100Z` ran the [private candidate](#handoff-through-the-launcher-december-20).
The first launch received one grant, verified the opened snapshot
and exited zero. Session rejected the next selection. The log does
not identify the rejected choice. No second grant appeared. The
scratch directory contained only the two unchanged sources.

The 55-second deadline ended the session. Console and keyboard
settings recovered. The full verifier rejected the run. It provides
no evidence of a save, a cancelled save or delivery to a URI handler.
Use the automated regression for development. Do not repeat the
timed sequence to qualify the release.

## Handoff through the launcher, December 20

Candidate `t046-handoff-03021984e230` uses `a657f8c5d` with a private
test patch and the supporting programs from `niltempus-22323d2dc94f5acfaffd`.
The ordinary desktop has no selector for these grants. In this build
Session pins two scratch sources and two possible save destinations.
The edge shows instructions. A choice in the native launcher supplies
the registered application identity and transaction. Session checks
the stage, recipe and live portal interval before giving the pending
issuer one approval. Each handler receives an independent grant.

Four two-output QEMU boots exercised the final build. Virtual keyboard
input selected one of two sources, one of two destinations, cancellation
of a separate save and one of two local HTTPS handlers. The menu captures
showed all seven labels across the boots. Both clients checked the
selected snapshot and refused a write to it. The chosen save contained
the expected bytes. The sources retained their contents and the cancelled
save left no file. Only the selected handler received the synthetic URI.
Repeating the last choice in one boot failed without a fifth grant.
The separate protected C and Rust tests covered all four URI schemes.

The four clients in each run exited zero. Session reported
`exit_before_admission` for each because catalog admission expects a
surface and these observers open no window. The checks require successful
process exits, matching grant and receipt results and the scratch effects.
They make no claim about first-window admission. The first three guests
reported zero and powered down before the supervising shell returned 143.
The fourth ran alone. Both Session and its wrapper returned zero.

In `~/.local/state/t331/t046-handoff-VwqFXW97/` verify the signed manifest
and run `python3 -IB seat/verify.py --guests` and `python3 -IB check-seat.py`.
The second command tests the console verifier with synthetic files and
recovery records. The one-shot `~/t046-handoff` passed profile and launch
checks. The test build has no effect on the installed release.

## Notifications on tty4, December 20

Session `20261220T191505Z` on crunch used the
[rehearsed profile](#notification-rehearsal-december-20) with release
`niltempus-22323d2dc94f5acfaffd` at `a525ffa1f`. All seven edge frames
had kernel completion timestamps. The edge reported source namespace
5 for the four notices. The sender received action two on generation
two of notice 77 and dismissal with index zero on notice 78.

With notice 79 pending, the lock shortcut covered both heads. The
presenter and sender then reported stale grants without another choice.
All four grants ended. The probe and Session returned zero. Session
drained in 29 ms with a clean X error tally. Bemenu reported a stale
acknowledgement after the drain. The lock helper and WM reported closure
after bounded completion. tty4 recovered its keyboard and terminal
settings without an emergency exit.

Verify the signed manifest in `~/.local/state/t331/t046-notify-seat-IxT8CQTS/`
and run `bash replay` there. It checks the original record by hash
and rejects 16 altered logs. niltempus confirmed that `Namespace 5` appeared
distinct from the literal `<System>` sender text. This completes the
attended notification check for the four fixed displays.

## Notification rehearsal, December 20

Two QEMU boots used the installed release `niltempus-22323d2dc94f5acfaffd`
at `a525ffa1f` with a test edge and independent presenter and sender
grants. Both had a 2560 × 1440 left display and a 1920 × 1080 right
display. The C SDK at `444bdc45` passed its 53 notification scenarios.

The presenter checked each synthetic notice. Numeric reports from
untrusted session output selected one of four fixed displays on the
edge. This tests the placement of namespace 5 beside literal sender
text. It cannot establish trustworthy attribution for arbitrary content.
The reports carried no choices. The edge used the presented 9P action
target to acknowledge each mouse click in the guest.

* Ready replaced Preparing on notice 77. Clicking Show returned
  activation at generation two, index two.
* Clicking Dismiss on notice 78 returned dismissal with index zero.
* Super+Escape during notice 79 covered both outputs. Both the sender
  and presenter reported stale grants. Neither received another choice.

The four visible strips matched across boots. Both displays were black
in the locked frames. All four grants ended and the probe and Session
exited zero. The X error tally was clean. Bemenu reported a stale
acknowledgement during shutdown in the first boot. The lock helper and
WM reported closure after bounded completion. An earlier calibration
boot reported retired startup authority just after the probe reported
success. It does not count toward the two passes.

Under `~/.local/state/t331/t046-notify-fCVsfzI6/` verify the signed
manifest, run `python3 -IB replay.py` for the pins and tty4 filter and
`python3 -IB seat/verify.py --guests` for the logs and frames. Each
boot rejected 16 altered logs. The one-shot `~/t046-notify` passed
profile and launch checks before the [tty4 trial](#notifications-on-tty4-december-20).

## Clipboard prompt on tty4, December 20

Session `20261220T185816Z` on crunch ran the [rehearsed clients](#clipboard-prompt-rehearsal-december-20)
with release `niltempus-22323d2dc94f5acfaffd` at `a525ffa1f`.
The provider reported namespace 2 to 3 on all three questions.
While the first waited, both panels updated and the kernel recorded
completion of the launcher's frame on DP-2.

The first approval delivered five bytes. Denial left the recipient's
previous value intact. With the third question pending, Session locked
and reported coverage of both heads. The recipient then reported
another refusal with its previous value intact. Only one request
reached the source. The third question remained unanswered until
the provider's X connection closed at shutdown.

Session drained in 42 ms and returned zero. Bemenu reported a stale
acknowledgement after the drain. The lock helper and WM reported closure
after bounded completion. The X protocol error tally was clean and tty4
recovered its terminal and keyboard settings.

Verify the signed manifest in `~/.local/state/t331/t046-prompt-seat-uo1g6Ogn/`
and run `bash replay` there. It checks the original record by hash and
rejects 15 altered logs. niltempus confirmed that the prompt showed
Namespace 2 → Namespace 3, the launcher opened and closed while the
question waited, and both monitors went black on lock.

## Clipboard prompt rehearsal, December 20

Two 45-second guests used the installed `niltempus-22323d2dc94f5acfaffd`
executables and four private test clients built with C SDK `444bdc45`.
The original observer recipe had no X endpoint. The registered issuer
now has its own confined X group, 9. It opens a window before the
other clients start. Once the separate edge has presented an action
target, the issuer provisions an independent observer and opens
[`policy-v1`](../../portal-policy-files.md) over authenticated 9P.
The edge cannot answer a question.

The prompt showed the clipboard direction from namespace 2 to 3.
Those identifiers came from Session. The source and recipient ran in
groups 7 and 8. While the first question waited, both clocks updated
and the launcher opened and closed. A right click gave no answer.
The first left click allowed one paste. The recipient verified all
five test bytes. Denying the second and locking during the third
preserved the old value each time. Only one request reached the source.

The recipient recorded the third refusal as locking began. Both outputs
went black. The provider's local deadline elapsed later without an
answer. Both sessions returned zero and removed their namespaces.
Bemenu reported a stale acknowledgement during shutdown. The lock
helper and WM reported closure after bounded completion.

On crunch, check the signed manifest in
`~/.local/state/t331/t046-prompt-0ZGODCHT/` and run
`python3 -IB seat/verify.py --guests`. Replay checked seven frames and
rejected 14 altered logs per guest. The one-shot `~/t046-prompt` has
already run. This trial covers the test window in its own group and makes no
claim about recognizing prompts among arbitrary applications.

## Physical drag on tty4, December 20

On crunch, session `20261220T184408Z` used the corrected clients on
`niltempus-22323d2dc94f5acfaffd` at `a525ffa1f`. Both clipboard checks
passed again. The clients ignored two right-button gestures. Each of
the next two left presses started a drag. Move and link were refused
both times. The target withheld its answer until release at the
upper-left corner.

The first drag started in the blue strip on DP-2. The pointer left the
source window on that same output. The source sent Leave and the
recipient's subsequent conversion failed. The second drag started on
HDMI-A-2 and crossed to DP-2. The recipient selected the fourth type,
matched the payload and acknowledged the copy. Session drained in 73 ms,
reported no X protocol errors and returned zero. tty4 recovered its
terminal and keyboard settings.

The original verifier failed because it counted all four pointer lease
crossings as drags. Only one of the two output crossings belonged to a
left press. A separate replay paired all eight button events with their
four leases and applied the original drag checks to the two left-button
gestures. It rejected 40 altered records. The signed evidence in
`~/.local/state/t331/t046-physical-IDdkJjlD/` binds the original logs
and retry package by hash. Check the manifest and run `python3 -IB verify.py`
there.

niltempus confirmed that the target changed from green to amber, back to
green after cancellation, then to amber and finally purple on copy.
This completes the attended [drag and drop](r38llczz-copying-an-xdnd-drop-after-the-source-pointer-lease-ends.md)
check with the two test clients.

## Clipboard on tty4, December 20

On crunch, session `20261220T183237Z` used the installed release
`niltempus-22323d2dc94f5acfaffd` on Linux 6.18.68_1. The shared source
and confined recipient repeated the [clipboard checks](../plans/queue-16-portals-and-confined-applications.md#t359)
from the [combined guest](#clipboard-and-drop-in-one-login-december-20).
For both CLIPBOARD and PRIMARY the second data type matched at 1 MiB.
The owner refused a repeat conversion. Sending one byte over the limit
left the recipient’s old value intact.

The source aborted on its first button press before sending XdndEnter.
It asserted that every press was a left press without the SendEvent bit.
The record lacks both fields. A right click reproduced the assertion
in a guest. Session still returned zero on tty4. It drained in 74 ms,
reported no X protocol errors and restored the terminal and keyboard.
The lock and WM diagnostics below appeared after bounded completion.

The corrected clients ignore unrelated buttons. Two guests ran the
exact replacement clients, one with extra clicks and wheel events.
Both cancelled the first drag and copied the second. Replay checked
ten screen captures per guest and rejected 14 altered logs per guest.
The original verifier expected two output crossings. Blue extends
onto the left monitor.

The signed record in `~/.local/state/t331/t046-retry-zGyhIpnK/` pins
the original tty4 logs by hash. Run `python3 -IB first.py` and
`python3 -IB seat/verify.py --guests` there after checking the manifest.
The one-shot retry has already run.

## Clipboard and drop in one login, December 20

In a QEMU session the shared source and a recipient in confined group 7
first tested CLIPBOARD and PRIMARY. On each selection the recipient chose
the second data type, checked all 1 MiB of binary contents through INCR
and tried the same conversion again. The owner refused the repeat.
With a fresh offer the source declared a lower bound of 1 MiB and sent
one byte more. The old recipient property survived both refusals for
overflow.

The same clients then exercised a drag. The source sent Enter under the
press. The target held its answer until it received button release at
the offered point. The source received no release. In the copy case it
sent Drop after the positive status and the recipient obtained the
fourth allowed type. In the cancellation case the source sent Leave
and a later conversion failed. Move, link, a missing rule and a reversed
rule all failed without delivery.

The current build at `58d083fa2` passed those cases. A separate guest
ran the installed Sophia executable from `niltempus-22323d2dc94f5acfaffd`
at `a525ffa1f`. Its two-gesture rehearsal cancelled the first drag and
copied the second. In two dual-output boots, ten captures per boot
confirmed the source stayed blue and the target changed from green to
amber, green, amber and purple. The 45-second boot used the exact
clients prepared for a local run. The source knows the test point in
advance. [Toolkit discovery after lease loss](r38llczz-copying-an-xdnd-drop-after-the-source-pointer-lease-ends.md#ordinary-drag-sources-december-19)
remains unresolved.

Session drained and removed both clients. The guests lacked pixmap
texture export. The lock helper reported closure and the WM reported
a stale connection after bounded completion. These runs give no lock
or accelerated rendering result.

The signed record on crunch is `~/.local/state/t331/t046-review-ceVdG0sG/`.
After checking its manifest, run `python3 -IB verify.py` and
`python3 -IB seat/verify.py --guests`. The original `seat/start` has
already run.

## What ran

A fresh QEMU guest booted Linux 6.18.65_1 under KVM. It had four
virtual CPUs, 5,632 MiB of memory and a serial log. It had no display,
network, host filesystem share, physical GPU or seat. The tests ran
as an unprivileged user. The guest powered off after the last suite.

The [integrated portal check](../plans/queue-16-portals-and-confined-applications.md#integrated-t046-exit)
used the production X authority, Session issuer and 9P portal owner.
The suites used private fixtures for namespaces and policy. Each
tested a specific route. They did not share a login or a desktop.
Session supplied the capture images and edge presentation outcomes.

The signed host is `a84b3790a89b7c322eddda4741acb94b268c6363`.
It pins C `be4c6d4` and Rust `3e6eb9e`. The same 105 tests passed
on three fresh boots, one before signing and two afterwards. The
kernel, base image, overlay, three test binaries, six C peers and
three scripts matched by SHA-256 across all three boots. The counts
below exclude child tests that a parent launched.

| Suite | Passed |
| --- | ---: |
| Portal files, transport and independent C requester | 27 |
| Protected policy, handoff and notification peers | 6 |
| Provisioned observer and portal client | 2 |
| Authenticated recipient, clipboard and capture | 27 |
| X11 clipboard, adapters and drag-and-drop | 43 |

## What crossed the boundary

* The [X and 9P adapters](../../../crates/sophia-x-authority/tests/x11_wire/portal_adapters.rs)
  moved a registered offer from a 9P source to an X recipient. The
  reverse direction retained a revocable 9P object from an X source.
  The [clipboard checks](../../../crates/sophia-x-authority/tests/x11_wire/clipboard_stream.rs)
  exercised both selections and byte orders, the 64 KiB and 1 MiB
  limits, the second type in an offer and retirement of unread data.
* Eighteen [Xdnd cases](../../../crates/sophia-x-authority/tests/x11_wire/xdnd_copy.rs)
  covered copy, cancellation, changes of owner or target, stale status
  and pressure. Clients sent explicit messages to the proxy. The
  [ordinary drag source](r38llczz-copying-an-xdnd-drop-after-the-source-pointer-lease-ends.md)
  can still lose motion and release at the namespace boundary.
* The [Session recipient checks](../../../crates/sophia-session/tests/support/namespace_portal_dispatch.rs)
  exercised capture and clipboard files. Lock cut off queued and active
  capture requests. Revoking a supplied image during a read hid the
  partial image. A changed generation and a replacement also retired
  old reads.
* The [decision provider](zpi87t8y-one-provider-decision-releases-one-portal-request.md)
  allowed one operation, denied another and disconnected with a
  question pending. Both SDKs ran [open, save and four URI schemes](t8yckbbq-one-grant-opens-or-saves-a-file-or-delivers-a-uri-to-its-handler.md).
  The tests checked the saved file and the exact value delivered to the
  admitted handler. They launched no browser, mail client or dialler.
* For [notifications](07hdfca6-only-a-presented-action-can-settle-a-notification.md),
  C and Rust took turns sending and presenting. A fresh ticket replaced
  the first notice and the sender got its second action. A late or
  foreign receipt could not select it.

## Transport evidence

The [private requester](../../../crates/sophia-portal/tests/support/portal_transport.rs)
transferred 32 and 65,536 bytes on both sockets and rings. A stalled
switch released its reservation. When reservations ran out, the
admitted socket remained usable and a later connection could switch.
A legacy requester could leave the side channel unused. These checks
establish delivery and recovery. They do not compare performance.

The [independent issuer checks](../../../crates/sophia-session/tests/support/independent_observer.rs)
exercised the ring trial. The C peer reported ring selection for both
inspection and the portal client. The Rust peer kept a watch pending
while reading a supplied frame. Revocation ended both pending reads.
Swapping offers between two connections under the same grant failed.

The prompt, file handoff and notification trials used dedicated socket
connections. Open and save also required an independently authenticated
descriptor channel. All these runs leave the
[transport defaults](../../portal-authority.md#private-requester-transport-trial-december-18)
unchanged.

## Compatibility and retained evidence

On the host, the same Session and portal test binaries also ran
clients rebuilt from the previous signed pins in `16ccdd9a2`.
C `9147560` and Rust `a8138ff` each passed three requester tests
and 25 observer and recipient tests. The previous C policy and
handoff peers passed two further tests. Both SDKs selected rings
for the enabled inspection and portal roles. These 58 checks cover
clients that predate the new notification files.

Logs and checksums are under `~/.local/state/t331/t046-ckitJNaY/`.
The complete runs are in `guest/05.log` through `guest/07.log`, with
matching `.sha256` and `.exit` files. The log for the previous clients
is `prior-pins-1.log`.

The first two boots lacked compiler headers for the protected C
bootstrap. Adding the compiler's versioned include path and using
the bootstrap's optimization flags for header discovery fixed the
guest image. Neither client changed. The checks retain the kernel,
image and executable hashes, the guest scripts and the serial logs.

## Provisioned edge checks, December 19

Separate two-output guests ran the [edge](faon4eja-native-component-ownership-audit-and-reusable-c-wire-boundary.md#edge-replacement-december-19),
bar and launcher. A registered startup application held the issuer
grant. Session provisioned the clients after the edge presented a
target. The fixtures used the C SDK at `be4c6d4`. They exercised the
file operations without displaying a prompt or drawing a notice.

**Notifications.** In two boots at `8168b77a3`, the presenter read
generation 2 of a replaced notice. After ten seconds the presenter
withdrew it and the sender received expiry with action zero. In two
more boots the edge exited while the notice was active. Both clients
received `ESTALE`. The presenter cleared the notice and its bytes.
The replacement edge presented on a fresh grant.

**Clipboard decisions.** When the issuer started ahead of two confined
X clients, Session waited five seconds for an X frame from the observer.
It had no X endpoint. The protected metadata broker timed out and both
boots ended with status 1. At `b8c3ab174` the [startup barrier](../../../crates/sophia-session/src/live_session/startup_barrier.rs)
lets the other applications start immediately in this case. X clients
and explicit startup proofs retain their existing checks.

In each of two new boots the same source owned `CLIPBOARD` throughout
five conversions from group 7 to group 8. The provider allowed the first,
denied the second, allowed the third and disconnected during the fourth.
It was absent for the fifth. The source received two requests. The
recipient checked both payloads and kept its previous property on each
refusal. Both sessions shut down cleanly. In the first run the source
fixture reported the closing X connection as an error after the checks.
The second fixture recorded closure after its two requests.

Under `~/.local/state/t331/launcher-portal-CY5G9VyE/`, run
`python3 notice/verify.py` and `python3 policy/verify.py` to check the
saved guest logs. Each directory retains its fixture sources, boot
script, input hashes and serial logs. The guest lacked the requested
Compose locale and the launcher logged a stale connection at shutdown.
These runs made no keyboard or launcher shutdown acceptance claim.

## Repeating on the panel candidate, December 19

Two fresh boots used the test binaries from `e5132c4b9`, C
`444bdc45` and Rust `3e6eb9e`. The first 15 input hashes matched
across boots. Each run passed 107 top-level checks. The five suites
above now have 27, 6, 2, 27 and 45 tests respectively. Both clients
completed open, save and all four URI handoffs. Omitting an open or
tel result, the 45-test result or the final exit failed replay.

Separate boots used the release executable, Lom and Bemenu from
the [four-role run](faon4eja-native-component-ownership-audit-and-reusable-c-wire-boundary.md#repeating-the-four-roles-december-19).
Two policy boots delivered conversions 1 and 3 and preserved the
destination on 2, 4 and 5. Two expiry boots withdrew generation 2
and returned action zero. In two loss boots both clients observed
`ESTALE` and a replacement edge acknowledged its presentation.

The initial edge fixture retired after five seconds even in the
expiry case. The session exited cleanly despite the failed client.
The corrected fixture retires only the first edge in the loss case.
Replay requires the client results, the expected number of edge
acknowledgements and both grant endings. The logs and verifiers are
in `portal/`, `policy/` and `notice/` under
`~/.local/state/t331/overnight-2cPxADUT/` on crunch. The failed
fixture runs are in `notice/initial/`. The [attended checks](#attended-checks-before-daily-use)
still need a release with those providers.

## Limits of this evidence

The [installed clipboard](../milestones/5ux6kxmj-t142-confined-group-portal-acceptance-on-the-installed-v4-session.md)
and [mirrored capture](hok3zvgt-deliver-the-admitted-observer-output-status-and-capture-path.md)
checks still apply to the paths they exercised. The guest did not
test a physical gesture, attribution on screen or a user-selected
file.

## Attended checks before daily use

Record the signed release ID, provider revisions and session ID for
each check. Use test content. Preserve the outcomes without copying
clipboard text, paths or messages into the record.

During [t045](../plans/queue-16-portals-and-confined-applications.md#release-acceptance),
compare the [file and URI](../../portal-handoff-files.md) choices with
the grants, the scratch source and save results, cancellation without
a file and receipt by the chosen handler. Check the actual release's
selector. Its absence blocks promotion. The test build's launcher and
the [administrative command catalog](../../scripting.md) cannot supply
that evidence.
