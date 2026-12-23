---
id: queue-20
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# CP-14.2 — Same-hardware comparison

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-19-deferred.md).



## t053

On 2026-12-23 niltempus retired the 36-row comparison of Sophia,
XLibre+xmonad and niri. A specific performance question can justify a
smaller comparison under a new task ID.

Run `cp14-schema4-251d9acd` retains nine sealed Kitty rows and a failed
partial Firefox run at row 10. These records belong to the original
candidate. There is no result for the matrix as a whole.

Sophia removed the tooling in `2d69924a9`. The
[validation boundary](../../validation.md#native-only-surface-audit)
places comparisons in niltempus (`crates/desktop-comparison`).
