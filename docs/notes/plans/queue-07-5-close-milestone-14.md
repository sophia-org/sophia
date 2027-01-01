---
id: queue-07
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# 5. Close Milestone 14

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-02-cp-14-3-development-session-readiness-and-milestone-14-c.md).



## t020

For [Sophia 0.1](queue-01-critical-path.md#sophia-01), account for all
17 delivery tasks before closing the review. The required evidence includes
text selection and DisplayLink dock operation on the x13, the physical lock
checks and application notifications in the default profile. Missing evidence keeps this review open.

Review workflow evidence, recovery, clean teardown, bounded warmed
resources/no steady-state allocation growth, and relevant refresh-relative
latency evidence. Record the accepted candidate, limitations, and why earlier
evidence still applies or which affected checks were rerun.
The [September 25 review](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#a-retained-session-supports-a-narrower-t020-conclusion)
pins one completed session's teardown and resource samples, source-owner
comparability, recording gaps and the remaining workload/latency limits.

The [December 24 review](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#retained-sessions-on-crunch-2026-12-24)
found partial Present timings across several builds. Record clock
source and check serial reuse before accepting a distribution.
The [installed sample](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#transaction-joins-on-the-installed-release)
had no joins in its middle two quarters. Link preparation to execution
explicitly and check coverage in every phase before using percentiles.

The [completed session](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#completed-session-on-crunch-on-2026-12-24)
confirms handoff and terminal resource counts. Only 16 of 117 minutes
contained matched Present records. Check gaps within each phase as
well as totals. The [marked guest workload](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#warmed-tab-workload-on-2026-12-24)
covers one short two-terminal run across shell replacement. Keep
the installed and guest builds separate in the candidate review.

Use [paired Present samples](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#paired-present-samples-on-2026-12-24)
on a release containing `7f3867e0f`. Keep clock classes separate and
check each phase for gaps. One eligible completion per second per class
can show how server timing changes during the run. It cannot establish
percentiles for all frames or input-to-display latency.

The [restart workload](../investigations/4l5bntke-critical-desktop-exits-require-separate-device-tab-and-workload-evidence.md#present-workload-across-a-shell-restart-on-2026-12-24)
on `7f3867e0f` supplies marked guest phases, paired timing coverage
and terminal counters on one build. Keep t020 and t021 open until
the installed candidate also has the t018 workflow results, warmed
resource evidence and usable timing from a named native mode. Record
which checks still apply if the selected build differs.

### Workload checks

- **Software.** Use an identified build and mark workload phases. Check
  teardown counters, warmed resource bounds and recovery after component
  loss. Keep the September 25 teardown evidence within its recorded scope.
- **Physical.** Measure refresh-relative latency on a named mode with native
  scanout. Retained records from ordinary use can supply the distribution
  without a separate attended run.

Collect the workload and timing evidence while [t018](queue-06-4-exercise-real-development-workflows.md#t018)
is open. The final candidate review still needs the workflow results.
Write the t021 milestone record only after that review.

## t021

Record the concise result with `zk milestone`, link it from the milestone
map in `docs/notes/indexes/milestones.md`, and update current
product statements only after the development-session target is demonstrated.

For [Sophia 0.1](queue-01-critical-path.md#sophia-01), include a short
housekeeping pass in this review. Each owner can retire unused, clean
worktrees and local scratch branches after verifying that the exact tip
is in the published history and recoverable from a backup. Keep active
work, unmerged changes, test evidence and rollback references. Leave
uncertain cases for their owners. Cleanup does not delay acceptance.


Exit: the declared workflow is usable and recoverable with no unresolved
blockers, and Sophia's native-X authority model is preserved. Comparison and
optional soak evidence remain separately labelled incomplete and non-blocking.
The earlier pilot excluded lock and notifications. Both are required for
Sophia 0.1. Audio controls, screenshots, conferencing, broader confined
workflows, effects and a full protocol family audit remain separate.
