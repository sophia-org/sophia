---
id: 07hdfca6
date: 2026-12-19
kind: investigation
status: closed
tags: [investigation, portals, notifications]
---
# Only a presented action can activate or dismiss a notice

## Current resumption

The [December 20 checks](#expiry-and-provider-replacement-december-20)
exercised independent grants under a presented edge. A separate
[paired test](#independent-peers) supplied the activation and dismissal
choices. Two [guest rehearsals](qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#notification-rehearsal-december-20)
then exercised clicks on fixed labels and revocation at lock.
The [tty4 trial](qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#notifications-on-tty4-december-20)
repeated the sequence on two physical displays. niltempus confirmed that
the namespace appeared distinct from the sender's text.

## Expiry and provider replacement, December 20

Four QEMU boots used the all-feature release built at `fcd0d6623`
with C SDK `444bdc45` and Rust SDK `3e6eb9e1`. Only notes and task
records changed through `c8022003b`. Each guest had two virtual displays.
After the edge confirmed presentation, Session granted the presenter
and sender separate access. The presenter checked the replacement
notice at generation two with both labels.

* In two boots the presenter withdrew the notice after ten seconds.
  The sender received expiry for generation two with action zero.
* In two boots the edge exited while the notice was live. Both clients
  received `ESTALE` and the presenter cleared its buffered notice.
  The replacement edge acknowledged a new presentation at epoch four.

All grants ended and all four sessions cleaned up. The launcher reported
`stale=1` at bounded shutdown after the clients finished. Replay checked
the guest executable hashes and rejected 32 altered results across
the four logs. The model again visited 200 states and rejected all
five controls.

Two [portal suite boots](t8yckbbq-one-grant-opens-or-saves-a-file-or-delivers-a-uri-to-its-handler.md#cancelling-a-file-handoff-december-20)
also ran both C and Rust pairings with the file cancellation fix.
Each selected the second action. The Rust pair exercised dismissal,
foreign and late receipts, replacement, lock and reconnection.

At `b714e5508` the eight notice owner tests and nine notification
integration tests passed. The pinned C SDK passed 53 scenarios and
the Rust SDK passed seven notification tests. The signed record is in
`~/.local/state/t331/t363-review-GuqAvchx/` on crunch. Verify the
manifest and run `python3 -IB notice/verify.py` there.

## What the sender can learn

The [notification trial](../../portal-notification-files.md) lets a
sender replace a notice and learn which action the operator chose.
The [presenter](../../namespaces-and-portals.md#notification-trial)
has a read-only file. It cannot select an action by writing to that
file. An action label carries no permission to run a command, resolve
a prompt or type into an application.

Session attributes the notice to the namespace it admitted. The
summary, body and up to four action labels come from the sender. The
owner checks the complete record before accepting it. The tests
include a summary that looks like approval markup, invalid UTF-8,
bidirectional controls, zero-width characters and overlong fields.
Even a valid summary remains untrusted text.

## From the file to the edge

The issuer checks the selected edge before it grants either role.
The portal owner admits the publication through the shared 9P
coordinator. Collection has two seconds. The display can last up to
ten seconds from submission. The owner keeps at most sixteen notices
and one live notice per source namespace. A replacement takes a new
ticket at the back of the queue. A fresh grant in the same namespace
does not reset the limit of two submissions per second.

An early implementation tried to take the notice queue lock on a
click. A concurrent file poll could cost the sender a valid click.
The [regression](../../../crates/sophia-portal/tests/support/notices.rs)
holds that lock throughout the click and its acknowledgement.
It failed on the earlier code. The edge now records the choice once
against the displayed ticket without taking the queue lock.

Session checks the presented candidate when it issues the action and
again when it consumes the receipt. Reusing all three target words on
a new candidate cannot rescue an old receipt. The owner checks both
grants, the ticket and the original security interval before recording
the result. A replacement retires the old choice and any buffered
display reply. A sender can read one outcome.

## Independent peers

The [paired test](../../../crates/sophia-session/tests/support/notification_peer.rs)
launched two protected processes under separate grants. Each process
had its own report directory. For the cross-language checks, the
fixture relayed two empty readiness signals and read the target ID,
presenter grant and action index from the presenter. The notice and
the result crossed the portal files. The fixture supplied the issuer
assignments, display completion and the action. No physical click or
pixel check took place.

With C sending and Rust presenting, then with the roles reversed,
the sender replaced generation one before the first display read.
Only generation two appeared and the sender received action two.
The Rust pair also exercised dismissal, a foreign receipt, a replacement
candidate, a late receipt, lock followed by unlock and reconnection.
After each invalid receipt a fresh dismissal won. After lock or
reconnection both old peers lost access.

In a separate build I removed the check that the candidate was still
presented when its receipt arrived. The test replaced the candidate
while keeping the same target words. The sender received `Activated(2)`.
With the check restored, the sender received the expected `Dismissed`.

The [bounded model](../../../validation/tla/PortalNotifications.tla)
covered 200 states with two publication generations, two presentations
and one issued action. Weakening each of the five checks separately
admitted a stale read, the wrong presentation, the wrong publication,
a retired result or a second result. The executable checks cover
message contents, deadlines, rate limits and actual 9P delivery.

## Evidence and limits

The contract is at `afc05f46a` with the 4096-byte msize floor in
`6625ad734`. The signed host `a84b3790a` pins Rust `3e6eb9e` and
C `be4c6d4`. The C library is unchanged from `71b16d4`. The follow-up
added only the optional fixture reports. The rebuilt peer matched SHA-256
`78c9497bcdc92203b199d7002bd302804f0af5e4ad1e19b83f4a2959cd508804`.

To repeat the paired check, build `build/notification_peer` in the
pinned C SDK and set `SOPHIA_NOTIFICATION_PEER` to its absolute path.
In Sophia run the Session library tests with the external peer enabled.

```sh
cargo test --offline -p sophia-session --all-features --lib protected_notification_ -- --include-ignored --test-threads=1
```

The C suite passed 53 notification scenarios. The Rust SDK passed
1,075 tests including seven notification tests. This corrects the
1,074 in the C SDK's earlier parity note. Rustdoc reports the
`sophia_isb` example and its compile-failure check separately.
Both passed. The six affected host packages passed 3,557 tests
with 167 ignored. The paired checks ran separately with the external
peer enabled. Logs, checksums and the earlier failed checks are under
`~/.local/state/t331/t363-OjpDjsYc/`.
The [software guest](qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md)
also ran both pairings.

The first workspace check exposed stale SDK fixtures. The C test
omitted seven contracts and the Rust test expected 26 instead of 33.
`f5eaaccdc` corrected both tests. The verifiers are unchanged.
`cargo xtask check` passed on the second run. In the Sophia
workspace, 8,950 tests passed and 219 were ignored. The gate
verified all six archived scanout runs. With graphics devices
hidden, it could not check buffer-age pixel equivalence or the
pixels from GLX/EGL first frames and pixmap exports.

The [t363 trial](../plans/queue-16-portals-and-confined-applications.md#t363)
is off by default. The [attended check](qmoovd2e-checking-the-x-and-9p-portal-paths-in-a-software-guest.md#attended-checks-before-daily-use)
belongs with the independent edge provider on an identified release.
