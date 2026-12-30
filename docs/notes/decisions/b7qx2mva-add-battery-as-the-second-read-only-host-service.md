---
id: b7qx2mva
date: 2026-12-30
kind: adr
status: accepted
tags: [adr, services, protocol, portability]
---
# Add battery as the second read-only host service

## Context

Lom's battery module shows fixture text only. The
[services role](../../sophia-service-files.md) already carries `system` facts
and says that a new service needs a revision. Nothing here was built when this was
accepted.

Revision 1 cannot simply gain a service. Its layout fixes the one service value
and the one snapshot kind, so a strict revision 1 client must refuse others. It
also withdraws any value that is silent for three seconds. A battery changes
slowly, and that limit would make a provider read it every two seconds.

## Proposal

Add service `battery`, value 2, in **revision 2** of the role. Revision 1 clients
keep working and see `system` as they do now.

| Fact | Definition |
| --- | --- |
| Charge | Energy left as a share of the current full capacity, in thousandths |
| Flow | `discharging`, `charging`, `full`, or `holding` when it is on external power but neither charging nor full |
| External power | Whether the host runs from external power |
| Time left | The host's estimate in seconds until empty or full |

- **One combined battery.** Charge is total energy over total full capacity. Only
  batteries that power the computer count, not those of a mouse or headset.
- **Presence bits as in `system`.** A missing estimate is absent, never zero.
- **No battery means `unsupported`.** Lom then hides the module.
- **No identity.** Serial number, maker, model, cycle count and wear stay out.
- **No actions.** Charge limits and power profiles need the actions decision.

Bodies are 32 bytes. The object starts with its generation, the candidate with
the demand generation it answers. Kinds are 3 and 258.

| Field | Type | Offset |
| --- | --- | ---: |
| generation or demand generation | u64 | 0 |
| state | u16 | 8 |
| charge, 0 to 1000 | u16 | 10 |
| flow, 1 to 4 | u16 | 12 |
| external power, 0 or 1 | u16 | 14 |
| present, one bit for each fact | u32 | 16 |
| time left | u32 | 20 |
| reserved, zero | u64 | 24 |

### Timing

Revision 2 gives each service its own silence limits. `system` keeps 3 and 30
seconds. `battery` gets 30 and 90. A provider submits at least every 10 seconds
and sooner when the charger or flow changes, never faster than one second. If
the provider exits, its value still goes at once. Only a provider that hangs can
leave an old charge visible, for at most 30 seconds.

### Host access

On Linux, Session finds the batteries and charger under
`/sys/class/power_supply` before launch. It binds only the needed files,
read-only: type, status, charge or energy, power and online. The provider gets no
other part of `/sys` and no D-Bus. A battery added later appears after the
provider restarts.

macOS reports power sources through IOKit. The Procage access that needs has not
been examined.

## Alternatives

- **Put battery fields in `system`.** A grant for processor load would then also
  disclose charge, and both would share one failure.
- **Use UPower.** It gives better estimates, but needs a filtered D-Bus
  connection that Sophia does not have.
- **Report every battery.** No planned client needs it.

## Where it is tested

The x13 has a battery for Linux, and niltempus has an M1 MacBook Air for macOS.
Both must pass, as the contract requires. The Mac mini and the PureDarwin guest
have no battery and check `unsupported`.

## Acceptance

niltempus accepted this on 2026-12-30 and promoted
[t110](../plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#battery-2026-12-30)
for it. The [contract](../../sophia-service-files.md) stays at revision 1 until
revision 2 is written there.
