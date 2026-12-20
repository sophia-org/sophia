---
id: ri9ra3bi
date: 2026-12-20
kind: milestone
status: recorded
tags: [milestone, gpu, lom]
---
# Defer physical HDMI recovery after shell software checks

## Scope decision

On December 20 niltempus asked to stop pursuing HDMI recovery on crunch.
Close the software portions of [t097](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t097)
and [t100](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t100).
The [physical proof moves to t366](../investigations/6173hq54-hdmi-can-stay-dark-after-reconnecting-a-monitor-on-crunch.md#t366).
This changes the prerequisite for further component work. It leaves the
installed desktop, session lock and Lom's own acceptance criteria intact.

## Evidence and limits

The signed report on crunch at `~/.local/state/t331/overnight-2cPxADUT/REPORT.md`
covers Sophia production sources `e5132c4b9` and Lom `dd1f45ad`.

- The [GPU admission checks](../investigations/746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md)
  recorded 202 passes with devices hidden. The physical case was skipped.
- The [lifecycle tests](../investigations/vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#acceptance-review-december-18)
  include repeated reconnects at capacity in `6b66d3226`. Three successive
  connections on each of revisions 10 and 13 reached 16 outputs and 64
  response records. Collection drained after disconnect.
- Two software guests matched 175 panel receipts and 221 scanout retirements
  across output removal and return. Both used a CPU panel with direct GPU
  access denied. Neither physical preflight reached the candidate.
