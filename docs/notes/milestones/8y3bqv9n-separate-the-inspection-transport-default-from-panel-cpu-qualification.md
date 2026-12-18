---
id: 8y3bqv9n
date: 2026-12-18
kind: milestone
status: recorded
tags: [milestone, architecture, 9p]
---
# Separate the inspection transport default from panel CPU qualification

## Change of scope

On December 18 niltempus [approved automatic ring selection](../decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md#december-18-rollout-decision)
for eligible inspection snapshots so Sophia can benefit from Redox's
work on queues and shared buffers. That decision removed panel CPU
qualification as a prerequisite for this rollout. The physical
comparison is deferred. Its acceptance limits stand.

## Evidence and decisions

Sophia `20a2b0ba6` imports the signed SDKs and `1bd699afa` enables
the default. The [device-free checks](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#automatic-inspection-selection-december-18)
cover selection, revocation and rollback with fresh grants in both
languages. The [December 17 panel run](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#idle-physical-results-december-17)
used earlier binaries and missed the producer bound. The new checks
establish neither a CPU improvement nor installed acceptance.

## Remaining work

The [task ledger](../../../todo.md) retains [t351](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
for a candidate change that justifies repeating the physical comparison.
