---
id: k4wv92qe
date: 2026-12-29
kind: investigation
status: investigating
tags: [investigation, native-protocol, shell]
---
# Does a real panel show live host figures through the services role?

## Scope

Evidence for stages 4 to 6 of the [services plan](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t113)
([t110](../../../todo.md)), under the [service files contract](../../sophia-service-files.md).
The [Darwin results](uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#system-provider-on-darwin)
cover the provider's supervision on macOS.

## SDK clients

The pins are C `5fcded53a` and Rust `218e952c6`. Both SDKs decode the same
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

## What this does not show

No physical display or GPU renderer was used, and no lock was taken with the
panel running. The lock rules are covered by the export's own tests and by the
provider's sandbox check. Ordinary programs cannot read the service yet.
