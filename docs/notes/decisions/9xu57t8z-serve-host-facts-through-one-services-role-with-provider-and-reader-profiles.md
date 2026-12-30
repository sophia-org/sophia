---
id: 9xu57t8z
date: 2026-12-29
kind: adr
status: proposed
tags: [adr, services, protocol, portability]
---
# Serve host facts through one services role with provider and reader profiles

## Context

A native bar can show workspaces and a clock. It cannot show processor load,
battery charge, volume, media or network state, because no admitted path
supplies them. The [capability map](../../native-desktop-capabilities.md) lists
this as an incomplete contract, and [t113](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t113)
asks for confined access to existing desktop services. t113 merged into t110 on
2026-12-27.

Shell components run in a protection domain with no session bus. Binding host
interfaces into that domain would supply the facts on one system only. A
portable client would then need a backend for each host, and each client would
repeat that work.

On 2026-12-29 niltempus chose a separate 9P role over an extension of the bar
role, and asked that host adapters live in their own repository,
`sophia-org/sophia-services`. This record proposes the contract that follows
from those choices.

## Decision

Add one role, `sophia_service_fs_v1`, on the shared 9P core. It has two profiles
that Session fixes before launch. A **provider** publishes bounded facts for one
service. A **reader** sees the current facts of the services granted to it.
Session sits between them and owns grants, limits, expiry and the current value.

The [proposed contract](../../sophia-service-files.md) gives the rules and the
[layout proposal](9xu57t8z-services-layout-proposal.kdl) the bytes. The main
choices are:

- **Start with `system`:** processor, memory and swap use. It is read-only,
  exposes little and exists on every intended host.
- **Keep the newest value only.** Status is not a log. A slow reader costs one
  retained snapshot.
- **Expire values.** When a provider stops, its last value is withdrawn.
- **Keep state and facts in one object.** Separate records could disagree when a
  reader falls behind.
- **Sample on demand.** With no reader, or during a lock, providers stop.
- **Leave actions out.** Changing host state needs its own decision.

## What the source already supports

Reviewed at `962c10f3b`.

| Need | Existing mechanism |
| --- | --- |
| Two role connections from one launch | Factotum's `ReserveAudiences` accepts 1 to 64 approved audiences. `LaunchCoordinator::reserve_with_audiences` registers them and `worker_authority_for_audience` narrows each endpoint to one. [Namespace recipes](../../../crates/sophia-session/src/namespace_launch.rs) already launch clients this way |
| Provider candidates and custody | [Output](../../sophia-output-files.md) and [broker](../../sophia-broker-files.md) exports: bounded assembly, submit, journal and acknowledgement |
| Latest-only snapshots | The shell role's pinned objects and its replace-and-clear rules for [focused labels](../../sophia-shell-files.md#focused-window-labels-normative) |
| Endpoint and process admission | [`role_endpoint.rs`](../../../crates/sophia-runtime/src/role_endpoint.rs) and the protected supervisor |

**Factotum and its wire need no change** on either system. Session does:

- Ordinary startup in
  [`startup.rs`](../../../crates/sophia-session/src/launch_authentication/startup.rs)
  reserves one audience, takes one worker authority and binds one endpoint. A
  component with a service grant needs two of each, with separate grants and
  transport budgets.
- [`component_session.rs`](../../../crates/sophia-session/src/live_session/metadata_shell/component_session.rs)
  sets the one audience and
  [`component_launch.rs`](../../../crates/sophia-session/src/live_session/metadata_shell/component_launch.rs)
  exposes one socket directory. Both need the second endpoint.
- A client reuses its launch channel for one sign-in at a time.

A component without a grant keeps its single-audience registration.

**macOS needs a production launch path first.** At `4a9a12b76`:

- [`role_endpoint.rs`](../../../crates/sophia-runtime/src/role_endpoint.rs)
  refuses every named socket outside Linux, because it cannot identify the peer.
- Procage launches are behind experimental features. Only a test feature passes
  a private role stream beside the launch channel, and only for its WM and shell
  probes.
- Session's [launch authentication](../../../crates/sophia-session/src/lib.rs)
  is compiled only with `native-session`, which brings in DRM, libinput and seat
  control.

This work is the headless Session milestone of the
[Procage plan](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#shared-launch-requirements)
under t256. It is a prerequisite here, not a second implementation.

The role also needs new `PolicyRole`, `ProtectionDomainRole` and
`SupervisedProcessKind` values for providers, and one for service readers at
the endpoint. A reader's process keeps its shell domain role, so the endpoint
check must accept that role for a component with a service grant and for no
other. The implementation must state that rule in code and test its refusal.

On 2026-12-29, a Bubblewrap process on crunch with a private PID namespace, no
network, no capabilities and a fresh `/proc` read the host's processor counters
and memory totals. Its arguments resembled the supervisor's but were not
identical. This supports the claim that a Linux `system` provider needs no
extra access. It does not prove it for the real launcher or a real provider.

The same day, a C probe ran on macOS 27.3.1 under Procage at `2c8188c`. Its
policy used the runtime base and program-only execution, as the
[private shell launch](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md#test-the-private-shell)
does. No launch channel or role stream was present.

| Read | Confined result |
| --- | --- |
| Processor ticks, `host_statistics` | Allowed |
| Memory statistics, `host_statistics64` | Allowed |
| `hw.memsize` and `hw.logicalcpu` | Allowed |
| `vm.swapusage` | Refused |
| An ungranted file, as a control | Refused |

All six reads succeeded outside the sandbox. Swap on macOS therefore needs a
grant for that one name, or the provider must mark it absent.

## Alternatives

- **Extend the bar role** with another capability and object, as focused labels
  did. That needs no second connection. It would limit the facts to bars, grow
  the shell contract with every service and still require a provider contract.
- **Give the bar a filtered D-Bus connection.** This would reuse client code
  soonest. It would also tie each client to one family of hosts and place
  service authority inside the process that draws arbitrary pixels.
- **Sample inside Session.** `system` would be simple. Later services would
  bring bus and audio dependencies, and their faults, into the process that
  owns the desktop.
- **Pass services through unchanged** as opaque messages. Readers would again
  need code for each host, and Session could not bound or redact the content.

## Consequences

- A reader in any language gets portable facts with no host dependency. An
  outside developer can write a provider with the public SDK.
- Each service needs a careful definition that several hosts can meet. Some
  detail is lost. A system tray may have no portable form.
- A bar with a service grant services two connections and handles the loss of
  either one.
- Both SDKs, the KDL, golden fixtures, configuration and supervision all change
  before a user sees a figure.
- A provider sees host state. Its protection domain is as important as the
  reader's grant.

t113 warns against a competing service protocol. This role does not replace
PipeWire, UPower or a system bus, and applications should keep using them. It
carries reduced facts from those services to confined desktop clients.

## Choices settled in review

niltempus settled three questions on 2026-12-29:

1. **Readers.** Shell components come first. Ordinary programs follow through a
   namespace recipe, as a separate stage after a client shows live figures.
2. **Failing providers.** Session retries after 1, 5 and 30 seconds, then stops
   until the next session. Ten minutes of clean running resets the count.
3. **Platforms.** Linux and macOS are accepted together. Neither provider
   qualifies alone, and neither may run without its sandbox.

The third choice makes the headless macOS launch path a prerequisite. It does
not need the AppKit adapter, because a provider has no window. It covers
providers. A bar that reads services on macOS waits for the shell port.

A Codex review on the same date found the macOS prerequisite, the wider startup
change and several ordering gaps in the first draft. This revision addresses
them.

## Acceptance and connections

Proposed. Accepting this record would approve the contract for implementation.
It would not establish that any part works. On acceptance, move the KDL to
`protocol/`, add codecs and golden records in the same patch, and promote the
task with `system` as its first slice.

The [staged plan](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t113)
owns the order of work and its exits. The [task ledger](../../../todo.md) owns
its state under t110.
