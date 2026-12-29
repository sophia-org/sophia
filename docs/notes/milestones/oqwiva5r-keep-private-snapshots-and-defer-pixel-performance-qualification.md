---
id: oqwiva5r
date: 2026-12-29
kind: milestone
status: recorded
tags: [milestone, performance, 9p]
---
# Keep private snapshots and defer pixel performance qualification

## Decision

On 2026-12-29 niltempus approved closing
[t466](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t466)
by choosing the existing private snapshot for continued development.
The revised exit required a choice, evidence for it and an account of
what remained unproved. The wider performance study is deferred. Its
[method and thresholds](../plans/oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md#frame-method)
still apply to any later qualification claim.

## Basis and limits

The [Crunch rehearsal](../investigations/zys46xgi-how-many-bytes-a-window-requests-for-a-small-redraw.md#one-longer-rehearsal-with-memory-logging)
used the crates at `a476170e8` and the archived private probes. At
1080p60, the snapshot presented 2,000 intervals without a late flip
and kept accepted pixels private. A writer can still change a direct
loan. The direct producer also submitted only half as many offers.
Coalescing reduced wake writes. The trials establish neither a CPU
saving nor parity with niri or acceptance of the installed desktop.

## Effect on the shell

The decision clears the comparison dependency for
[t461](../plans/93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461).
The [migration gates](../../sophia-shared-pixel-memory.md#11-migration)
and [host requirements](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#what-the-result-allows)
still apply. Keep revision 10 available. No host, wire revision, SDK
pin or new production transport is approved by this decision.
