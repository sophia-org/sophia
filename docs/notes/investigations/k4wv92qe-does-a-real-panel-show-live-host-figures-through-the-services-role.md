---
id: k4wv92qe
date: 2026-12-29
kind: investigation
status: investigating
tags: [investigation, native-protocol, shell]
---
# Does a real panel show live host figures through the services role?

## Scope

Evidence for stages 4 to 7 of the [services plan](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t113)
([t110](../../../todo.md)), under the [service files contract](../../sophia-service-files.md).
The [Darwin results](uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#system-provider-on-darwin)
cover the provider's supervision on macOS.

## SDK clients

The first pins were C `5fcded53a` and Rust `218e952c6`. Both SDKs decode the same
golden records and 61 malformed ones, and run the same lifecycle scenarios.
Their full suites passed on Linux.

`service_connection` runs a provider and a reader in two real sandboxes
against Sophia's own login, export and supervisor. The Rust client now plays
both parts in the ordinary test. The ignored test
`the_c_and_rust_clients_understand_each_other` pairs a C provider with a Rust
reader and then swaps them. Both directions passed on Linux. It needs
`SOPHIA_SERVICE_C_SDK_PEER`, the path of `build/service_peer` from
`make build/service_peer` in the C SDK.

## A panel in a disposable session

On December 29, 2026, a QEMU guest on crunch ran Session `3f755a5e1`, Hagia,
Lom `t012/system-figures` with its CPU renderer and the `sophia-system`
provider. Lom's profile granted `services "system"`. The guest used software
graphics, two processors and no swap. Screenshots came from QEMU every half
second.

- The panel first showed memory alone, then processor and memory use that
  changed with the samples. It never showed swap.
- Killing the provider removed both figures by the next screenshot that
  differed. The clock kept running.
- Session restarted the provider after one second. The figures returned
  within about two seconds of the kill.
- Three more kills gave delays of 5 and 30 seconds and then
  `status=stopped until=next_session`. The figures stayed hidden.
- Session ended with clean health and cleanup records.

The guest came from the panel mode of `tools/qemu_session_harness.sh`, with
temporary edits that added the provider and the kill loop. Those edits are
not in the tree.

## A C program started by a recipe

The pins moved to C `ba5d8de7a` and Rust `73645ca5d`. The C SDK's
`examples/system` finds the `service-reader` endpoint by discovery, signs in and
prints each change.

The guest ran again on December 29 with Session `fea587d75`, the same panel and
provider, and two observer recipes. Only one recipe granted `services "system"`.
`sophia launch` started the C program under each.

- With the grant, it printed the same figures as the panel. Each of its 29 lines
  matches what the panel showed in the same second. The panel cuts off the
  decimals: 2.0% and 1.5% appear as 2% and 1%.
- After the provider was killed it printed `waiting`, and the panel was blank
  for the same second. One second later both had memory without processor use.
  Both had every figure again two seconds after the kill.
- Without the grant, discovery listed no such endpoint and the program stopped.

A Session test, `namespace_service_dispatch`, runs the same C source through the
real recipe launch, discovery and login. It also checks that a reader is demand,
that revoking its grant ends the connection and the demand, and that a recipe
without the grant cannot be given the endpoint. Other tests cover the parser, the
startup refusal without a provider, the shipped names and the reader limit.

### Reader limit

The contract allowed four readers in all. A profile can have four shell
components, and each can hold one. With ordinary programs in the same four
places, any of them could keep the bar from reading. The limit is now four for
components and four more for programs started by a recipe. Each reader costs one
connection with bounded buffers. The provider's work does not grow with readers.

## What this does not show

No physical display or GPU renderer was used, and no lock was taken with the
panel running. The lock rules are covered by the export's own tests and by the
provider's sandbox check. The recipe route is tested on Linux only. The fifth
program is refused in a test of the runtime, not in a session.
