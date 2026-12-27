---
id: 744uylx4
date: 2026-09-07
kind: investigation
status: closed
tags: [investigation, x11, session]
---
# Explicit pointer grabs must replace their own click lease

The [latest session review](#grab-cycles-on-an-unidentified-surface-2026-12-23)
found 24 complete grab cycles. The application could not be identified.
The installed Brave check passed on [2026-12-27](#2026-12-27-real-monitors).

## Trigger and candidate

The user reported another Brave freeze after installing `e8573cf1`, session
`00000001788753082918-0a84405d-9e24-433d-950f-d3dce25a2607`. The installed binary
SHA-256 is `c3bb971a6925a9366480bb25eb6155d5fa1ebf8e177705d08f47d7f1787fa74f`.
The new recorder repeatedly shows a routed button, a rejected explicit-grab
request, and confirmation of the click's automatic lease. Releases then retire
that automatic lease. Neither no-target nor policy suppression accounts for
these routed batches. This identifies a reproducible grab failure, but does
not establish that every earlier browser hang or menu pixel defect shares it.

At 23:53:32 EDT, browser PID 12898 and GPU PID 12980 were waiting in
`poll_schedule_timeout.constprop.0`. The newest dump was from 23:50:03 EDT,
before this session started. This recurrence had no new GPU dump when sampled.

## Cause

The frontend installed an automatic grab without its Engine lease identity.
A subsequent explicit grab therefore requested a new lease instead of replacing
the click lease; Engine correctly refused a second owner. Even with the
identity attached, Engine allowed replacement only of explicit leases. Further
button presses also overwrote an existing frontend grab and could turn it into
an automatic grab, while every button release emitted an automatic release.

## Transition model

| Existing state | Event | Result |
| --- | --- | --- |
| No owner | Admitted button press | Automatic grab stores the exact Engine lease; frontend confirms delivery. |
| Automatic owner | Same client's explicit grab | Exact identity, admission, scope, seat, and authority epoch permit a provisional explicit replacement. |
| Automatic owner with acknowledgement in flight | Same explicit request | The same replacement is allowed; a late acknowledgement for the old identity cannot mutate the replacement. |
| Any active grab | Further button press | Preserve that grab's owner, modes, masks, and identity. |
| Automatic grab | Final button release | Release automatic ownership. |
| Explicit grab | Button release | Preserve ownership; no automatic-release update. |
| Explicit grab | Explicit ungrab | Complete the existing exact release handshake. |
| Releasing or foreign owner | Replacement request | Refuse without changing the owner. |

Engine still owns admission and physical routing. The frontend owns X grab
semantics. The WM and shell acquire no new authority or protocol fields.

## Correction and verification

The initial tests fail on the installed source: Engine returns `InvalidOrigin`
for click promotion, and button activation changes an existing owner's grab.
Three Engine lifecycle regressions and seven frontend authority-state tests
pass after the correction. The socket regression runs in both byte orders and
checks exact click identity in Prepare, activation, repeated button delivery,
absence of automatic releases, regrab identity, and explicit ungrab. All five
pointer socket tests pass. `cargo xtask check` passes, including workspace
tests, Clippy, source layout, fixture verifiers, and the host buffer-age proof.
The first full run hit stale PID-based config-test directories; a fresh
`TMPDIR` allowed the complete run to pass without changing those tests.
The final socket-test helper cleanup was verified with all five pointer socket
tests again. Evidence is retained at
`/home/niltempus/.local/state/sophia/development-evidence/t062-e8573cf1-a540da32e470`.
It contains the seven exact source/test files, source identity, full check log,
initial failing regressions, final socket results, and the redacted incident
snapshot. `SHA256SUMS` covers the retained files. The source identity is
`a540da32e4708d86bc97f28258341bfef9bd8a4882aafcddf07efbef5d0780ff`.

Physical acceptance requires ordinary Brave clicks and continued interaction
in an installed candidate, with no repeated own-grab rejections. This is t062; t003 remains the
broader Brave usability gate.

## Grab cycles on an unidentified surface, 2026-12-23

Session `00000001797026627607-94ba2fbb-7f1a-4e99-b307-b65701262cef` on
December 11 ran release `5e2cc221d`, which contains `bed135eaa`. Its binary
SHA-256 `800ebf8de808b4ac2d9b18ac01759023cce5e5e145a343a9d16571ff05b0f3dc`
matches the installed `niltempus-49964f2b87e6809f6fb9`. All 20 device
records say `virtual=false`. XTEST was absent and `injected_input=false`.

Surface 6291459 received 48 button events over 17 minutes. All 24 explicit
grabs followed a click and went through preparation, activation and release
in order. None was rejected, aborted, deferred or cancelled. No lease was
rejected or stale. The surface presented 73 more frames after the last
click. The session ended cleanly. The recorder discarded nothing. Its
suppressed count accounts for the 149,835 missing sequence numbers, and
only `sophia_x_present_delivery` reached its recording limit.

Launch 2 used the Chromium adapter. The recorded core configuration digest
`4dde20f1` matches the configuration in which only Brave Origin uses that
adapter. Session admitted the surface 861 ms after the launch. **Timing is
the only link.** No record ties a launch ID to a client or surface or gives
a process ID. A terminal could have started another program. The records
also cannot show how a web page responded.

The counts, reader and file hashes are in
`~/.local/state/sophia/development-evidence/t062-observed-94ba2fbb`
(`SHA256SUMS` starts with `085a23d63c62`). The source session may expire.

### Acceptance

On 2026-12-24 the owner could not identify the application from
memory. Keep the 24 cycles as evidence for an unidentified surface.
Use a direct launch-to-surface record for a future Brave run. Timing
alone does not establish application identity.

- **Software.** The repair's deterministic tests cover click lease replacement.
  The [headless menu check](knjco01f-pointer-queries-must-share-admitted-namespace-state.md#headless-menu-and-drag-check-2026-12-23)
  exercises explicit grabs through XTEST, which bypasses physical routing.
- **Physical.** Keep t062 open for ordinary Brave clicks and continued use
  on an installed candidate with no repeated grab rejections. Identify Brave
  by a direct launch record or a person who used it in the recorded session.
  Include this in the [release visit](../plans/queue-16-portals-and-confined-applications.md#one-release-visit).

## Connections

- [Interaction diagnostics](ce2b55uy-blank-thunar-menus-and-frozen-brave-need-separate-pixel-and-delivery-evidence.md)
  made these rejections visible. The separate Thunar report closed on
  ordinary use.
- [Brave watchdogs](h0vxis10-brave-gpu-watchdog-repeats-during-live-use.md)
  remain separate evidence rather than an assumed consequence of these grabs.
- [Target-resolved input](../../target-resolved-input.md) owns the Engine and
  frontend lease contract.

## 2026-09-07: new installed candidate

The next live session is
`00000001788785369819-028cfec4-8b74-46ef-93b3-6c529dea2ddc`, running release
`4299e1cabb650cd481096f43ac8b5186d31ad4f1`. Its binary SHA-256 is
`9b152ebc7919635afb086b288bc4bc1cd747d752c55c077e318690d18c659386`.
The release contains `bed135ea` and subsequent XFIXES work. At the first health
sample, recording was running with zero discarded records and storage errors.
The user has confirmed login, but has not yet reported Brave interaction on this
candidate; this is startup identification, not physical acceptance of the repair.

The newer XFIXES selection-notification follow-up arrived with the same task ID.
It is now t063 in the [parallel plan](../plans/queue-11-parallel-production-readiness.md#t063);
t062 retains its original grab-repair acceptance identity.

## 2026-12-27: real monitors

Release `niltempus-9a6b40e6` (Sophia 316cc778c), two monitors, injected input,
so this shows the software path only. Brave was found by its process, and a
window of another program was refused. 25 grabs with clicks of 80 ms, none rejected. Clicks of 20 ms were rejected at times
in a guest; that is [t515](../plans/queue-13-authority-and-lifecycle-hardening.md#t515), and t062 is closed.
