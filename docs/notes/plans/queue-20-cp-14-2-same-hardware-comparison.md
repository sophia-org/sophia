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

Complete and verify the 36-row Kitty/Firefox/resize/launch-burst matrix
against Sophia, XLibre+xmonad, and niri only when the user selects a stable
candidate or a named performance investigation. No automatic restart follows
a development-session fix. The separate two-hour soak remains optional.


Run `cp14-schema4-251d9acd` retains nine sealed Kitty rows and a failed Firefox
row-10 partial. These remain exact-candidate historical evidence, not a complete
or passed comparison. A changed comparison candidate requires a fresh pinned
run when this work is resumed; old rows cannot be relabelled for newer binaries.

Sophia removed the tooling in `2d69924a9`. The
[validation boundary](../../validation.md#native-only-surface-audit)
places comparisons in niltempus (`crates/desktop-comparison`). Keep
the selection decision here until the operator requests a run or
explicitly retires it. Moving the harness did not transfer the task.

On resumption, verify clean signed preparation, executable and
configuration hashes, raw visibility, resource and kernel-frame
evidence, sealing after teardown, the complete matrix and diagnostic
`verdict=none`. The partial blocks only its own run. CP-14.3 can
proceed independently.
