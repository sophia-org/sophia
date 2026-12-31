---
id: 1sxw3fyj
date: 2026-09-18
kind: plan
tags: [plan, shell, protocol, developer-experience]
---
# Native desktop protocol gaps after the three component baseline

The [audit](../investigations/vle7mt47-native-desktop-capability-audit-separates-contracts-from-client-ui.md)
and [developer map](../../native-desktop-capabilities.md) separate platform
contracts from UI choices. [todo.md](../../../todo.md) alone owns task state.
Task promotion lives in the queue; this plan does not authorize new desktop applications.
A minimal independent probe is sufficient; change a reference UI only when
needed to prove a generic contract.

## t109

**Additional component admission and presentation.** Owner: Session config and
admission, Engine presentation/input. Depends on t104/t105/t106. Specify how a
non-catalog provider obtains bounded persistent or transient presentation
without impersonating a bar, launcher or dock. Reuse allocation, presentation,
input, reservation and retirement owners. Raising MAX_SHELL_COMPONENTS alone
or exposing arbitrary z-order/focus is not the solution.

The [edge provider trial](../../sophia-shell-files.md#edge-provider-trial-t109)
uses the persistent allocation path. Its
[configuration](../../configuration.md#independent-shell-components) selects
the extra role explicitly. The [December 20 review](../investigations/faon4eja-native-component-ownership-audit-and-reusable-c-wire-boundary.md#edge-admission-december-20)
verified the [four-peer checks](../investigations/faon4eja-native-component-ownership-audit-and-reusable-c-wire-boundary.md#edge-provider-december-19)
on the accepted t106 sources. Secure UI grants remain separate.

Exit: capability/grant model and version/config migration; provider multiplicity,
quota sharing and placement arbitration; a minimal non-catalog provider beside
current clients; denied/foreign grant, reservation conflict, stale focus,
replacement, output loss and backpressure controls while another client
progresses. Secure UI stays outside ordinary roles. Background is t049, portal
payloads t046, general text t111. Native acceptance is separate.

## t110

**Also covers since 2026-12-27:**

- [t112](#t112): accessibility semantics
- [t113](#t113): desktop services

**Idle observation and inhibition.** Owner: Session/input authority. Specify
bounded subscriptions/inhibitors with explicit grants, clock semantics, seat
scope, expiry, revocation, disconnect and suspend/resume. Expose idle transitions,
not raw input. Inhibition grants neither unlock nor power authority.

Exit: language-neutral contract, independent minimal client, deterministic
fake-clock controls for multiple subscribers, denied inhibitor, expiry,
backward clock, replacement and teardown. No idle daemon/settings UI required.
Lock remains t034.

## t111

The [input audit](../investigations/k1opar43-presented-text-focus-and-scoped-composition.md)
maps the launcher, X keyboard and held-key controls to the
[native text trial](../../native-text-files.md).
The [joined checks](../investigations/k1opar43-presented-text-focus-and-scoped-composition.md#joined-checks)
use the same editor and method files in both directions with C and Rust.
Their inputs are deterministic and their presentation is simulated.
The [December 20 checks](../investigations/k1opar43-presented-text-focus-and-scoped-composition.md#keys-held-between-editors-december-20)
also cover a shortcut begun between editors and a press before first focus.

**General native text and input methods.** Owner: Engine/input authority and
Session focus admission. Depends on t106. Specify text/edit/focus beyond the
launcher-only opening model: composition, commit/cancel, cursor/selection,
scoped input-method access. Preserve exact presented focus and consumed-input
barriers; launcher packets must not become arbitrary key capture.

Exit: negotiated contract and independent minimal text client; Unicode,
composition, stale edits, focus replacement, output loss, cancellation, bounded
text and backpressure controls. No production keyboard/IME UI, toolkit
dependency or unrestricted injection is included.

The October 14 Kitty review adds press/repeat/release, physical key identity
versus committed text, modifier and shortcut semantics, and held keys across
focus replacement or teardown to this exit. Audit existing contracts first;
record which cases are already covered and specify any missing semantics with
generic deterministic probes. CSI encoding and terminal negotiation stay in
clients. niltempus promoted this contract work before t289; it does not add a
production IME or expand t320's injection authority.

## t112

**Merged into t110 on 2026-12-27** by decision of niltempus. The description below stays valid.

**Native accessibility boundary.** Owner: Session authorization and client
semantic disclosure/input owners. Specify opt-in semantics and permitted
actions, distinguishing standard accessibility adapters from Sophia wire.
Never infer semantics from raster pixels or imply screen/global-input access.

Exit: subject/recipient scope, redaction, bounds, current presentation, action
authority and revocation documented; independent producer/consumer probes for
denial, stale semantics/actions, replacement and bounded updates. No screen
reader product required. Text/IME interoperation uses its declared contract.

## t113

**Merged into t110 on 2026-12-27** by decision of niltempus. The description below stays valid.

**Confined desktop-service integration.** Owner: Session/portal admission and
service-specific adapters. Specify access to existing audio, network,
power/battery and status-item/tray services. Inventory actual service APIs
before selecting adapters; do not invent a competing service protocol or
mount an unrestricted session bus. Separate status, effects, credentials and
privileged authentication.

Exit: per-service policy/effective evidence and failure semantics; minimal
probes with fake service peers cover denied calls, owner change, revocation,
bounded subscriptions and lost replies without effect replay. Distinguish
existing Session commands from new service grants. Portal prompts remain t046,
secure takeover t034. No settings/tray/authentication UI or power daemon is
required. Promotion must name the first bounded service slice.

### Accepted design, 2026-12-29

The [accepted decision](../decisions/9xu57t8z-serve-host-facts-through-one-services-role-with-provider-and-reader-profiles.md)
and [contract](../../sophia-service-files.md) define a services role.
Providers translate existing host services into bounded facts, and granted
clients read them. They do not replace those services.

niltempus promoted t110 for this slice on 2026-12-29. Its idle and accessibility
work stays deferred.

The first slice is **`system`**: processor, memory and swap use, read-only.

| Stage | Work | Exit |
| --- | --- | --- |
| 1 | Review and accept the contract | Done on 2026-12-29 |
| 2 | Under t256, a headless Session owner without DRM, libinput or seat dependencies, and a production Procage launch with one inherited role stream | A confined generic process signs in on macOS, is retired and is replaced, without experimental or test-only features |
| 3 | Sophia codec, export, configuration, golden records, supervision, two-audience component startup, and provider launch policies for Bubblewrap and Procage | The contract's [required evidence](../../sophia-service-files.md#required-evidence) passes with supplied values, except for the items named in stages 4 and 5. Provider checks pass on both systems. Component checks run on Linux |
| 4 | C and Rust SDK modules | Independent C and Rust clients decode the same golden records and pass matching lifecycle tests. Sophia then updates its pins |
| 5 | A `system` provider in `sophia-org/sophia-services` | It runs in its real sandbox on Linux **and** macOS, using only the public SDK. Both pass before stage 6 starts |
| 6 | A client shows live figures | A disposable session shows them, and they disappear when the provider stops. Physical acceptance is separate |
| 7 | Ordinary programs read services through a namespace recipe | A small reader in a language other than Rust shows the same figures. The recipe grant, discovery and refusals are tested, and the reader limit is reviewed |

All seven stages were finished by 2026-12-30. The provider is public at
[sophia-org/sophia-services](https://github.com/sophia-org/sophia-services).
Physical acceptance of the panel is still separate and has not been done.

Evidence is recorded for [macOS supervision](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#system-provider-on-darwin)
and for the [SDKs, the provider, a panel and a C reader](../investigations/k4wv92qe-does-a-real-panel-show-live-host-figures-through-the-services-role.md).

Stage 3 may start on Linux before stage 2 finishes. It cannot be accepted first.
Stage 2 names only the part of t256 that this work needs. t256 keeps its own
order, with PureDarwin first, and its wider exits. No date is implied.

### Battery, 2026-12-30

niltempus accepted the [battery decision](../decisions/b7qx2mva-add-battery-as-the-second-read-only-host-service.md).

| Stage | Work | Exit |
| --- | --- | --- |
| 1 | Revision 2 of the contract, in Sophia and both SDKs | Shared golden records, revision 1 clients unchanged, refusals and both silence limits tested, pins updated |
| 2 | Linux provider and its launch access | Real figures on the x13 inside the sandbox, with the charger in and out, and `unsupported` on a host without a battery |
| 3 | macOS provider and its launch access | The same on the M1 MacBook Air, and `unsupported` on the Mac mini |
| 4 | Lom's battery module | A disposable session shows live figures and hides them when the provider stops |

Stages 2 and 3 are accepted together.

Stage 1 is built. Session runs one provider for each configured service, and
both SDKs read and publish `battery`.

Stages 2 and 3 are built. Session gives a Linux provider the listed power files
and nothing else beneath `/sys`. On macOS only a battery provider may look up
`com.apple.PowerManagement.control`. A test in the real sandbox denies that
lookup to a `system` provider. The provider is `sophia-battery` in
`sophia-services`, whose record holds the full results. Its author reports:

| Host | On external power | On battery |
| --- | --- | --- |
| x13, Linux | 991 thousandths, holding | 990 thousandths, discharging |
| MacBook Air, macOS | 620 thousandths, charging, 5,400 seconds left | 650 thousandths, discharging |

The host with no battery on each system, crunch and the Mac mini, reported
`unsupported`. The x13's kernel gives no time estimate, so none is shown.

Stage 4 is built. In a QEMU guest on crunch, Lom showed the kernel's simulated
battery through Session and `sophia-battery`: on battery power, charging, then
plugged in. The text left the bar each time the provider was killed, returned
after each of the three retries, and stayed away after the fourth failure. CPU
and memory figures continued throughout.

On 2026-12-30 niltempus ran Sophia `234a0649d`, `sophia-services` `212e680` and
Lom `60c74ec` on the x13's own 1920x1200 panel, with Sophia's test window
manager and CPU rendering. They saw the bar follow the charger out and in.
Sophia stopped cleanly through the emergency exit. This was one short trial
without applications.

Volume is next. The accepted
[decision](../decisions/v4nk8wtr-let-granted-bars-change-the-volume-through-the-services-role.md)
sets the rules for actions and the stages for Linux, macOS and FreeBSD. Session
offers contract revision 3 since 2026-12-30, and `sophia-volume` in
`sophia-services` supplies it. In a QEMU guest on crunch with simulated sound,
seven clicks in Lom's popup opened it, set both levels, muted, unmuted and
switched devices, and PipeWire reported each change. On the Mac mini the same
provider ran under Procage. It read the real speakers, wrote back their current
level and default device, and stopped reporting while locked.

On crunch, a private PipeWire server ran a Focusrite Scarlett 2i2 with no sound
playing. From Session's sandbox the provider set its level from 40% to 33%, muted
it and chose another default device. The card's own mixer settings did not move.

Volume still needs a trial with a Mac microphone and one of change notices on
macOS. Lom cannot draw on macOS yet, so nobody has
clicked it there. FreeBSD's confined launch waits for t256.

Network is next. The accepted
[decision](../decisions/n6wq3zke-add-network-as-a-read-only-host-service.md) sets
its facts, host access and stages. Stage 1 is built: contract revision 4, its
golden records, Session's service state and both SDKs. No profile can name
`network` yet, and no provider exists. Media, Bluetooth and brightness follow it.
A tray comes last, since its Linux protocol has no direct macOS equivalent.

### Session and power actions, 2026-12-30

niltempus accepted the
[decision](../decisions/k7r2wmze-let-granted-bars-lock-log-out-restart-and-shut-down.md)
to let a granted bar lock, log out, restart and shut down. Session asks before all
but the lock. The decision holds the stages.

Stage 1 is written: contract revision 5, its layout, 17 more golden records, the
codec and both SDKs. Stage 2 is written: Session serves revision 5 and its own
`session` facts, asks before a log out, and carries out both actions. It still
refuses `power`. The question reuses the notice layer, which proves that every
screen shows it. Unit tests cover each refusal and answer.

Guest runs on 2026-12-30 used the ordinary Session build and a throwaway bar,
at `e5274e0a4`, whose code is the published code. They showed:

- a question on a real bar request, drawn over the bar
- a cancel by Escape, by a click and by the 30-second limit, each reported to the
  bar as `refused`, and a second request one second later refused as busy
- no answer from a `uinput` keyboard, from held keys, or from moving the pointer
- one lock from the bar, opened again with the password
- one log out confirmed by keyboard and one by mouse, each a clean Session exit

**Not shown in a guest:** a lock that starts while the question is open. Nothing
there can start one, because the question takes the keys. Only a unit test covers
it, so stage 2's exit is not fully met.

QEMU's virtio keyboard and mouse report the virtual bus, so they can only cancel.
The runs used the emulated PS/2 devices to confirm.

[Service files](../../sophia-service-files.md) still says that Session does not
serve `session`. Both SDKs pin that text, so the correction and the rules about
hardware devices and release go in with the next SDK revision. Until then,
[Configuration](../../configuration.md) describes what Session does.

## Ordering and shared acceptance

Close existing popout/lifecycle obligations before broadening their consumers.
t109 is the first new presentation foundation; notification/background provider
joins retain t046/t049. The October 14 promotion places t111 after t106 and
before portal acceptance and optimization. t110, t112 and t113 remain separate
candidates. Do not duplicate these tasks in client repos.

Every promoted implementation needs bounded malformed/stale/denied tests,
cross-client failure isolation, exact release, documented wire and an independent
consumer where wire changes. Physical checks need a separate authorized workload
and exact source identity. This plan allocates no wire bits or message numbers.
