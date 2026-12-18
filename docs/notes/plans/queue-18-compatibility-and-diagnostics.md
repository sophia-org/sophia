---
id: queue-18
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# Compatibility and diagnostics

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-12-candidate-queue.md).



## t051

Keep XLibre+xmonad only as a direct external desktop-comparison reference;
it never runs as Sophia policy and never connects to a Sophia endpoint.

The [validation boundary](../../validation.md#native-only-surface-audit)
places desktop comparisons in niltempus. Sophia removed the assembly
tools in `2d69924a9`. The restriction above continues to apply to
every comparison. It requires no separate implementation in Sophia.


## t052

Retain physical `glxgears`, pc105 keyboard, exhaustive X11 reservation,
Chromium fixture, and human-visible QEMU/RFB proofs only when they cover a
promoted product change.

A promoted Sophia change can still use a generic guest or client
fixture here. Name the behavior it proves before scheduling a run.
The [external desktop matrix](queue-20-cp-14-2-same-hardware-comparison.md#t053)
has a separate owner and trigger.
