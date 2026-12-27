---
id: queue-21
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# Other deferred work

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-19-deferred.md).



## t054

The [XLibre boundary](../../architecture.md#xlibre-boundary) requires a
measured native-X gap that justifies a provider's authority and
maintenance cost. This remains an admission rule. No provider was
admitted or implemented through this review.


## t055

The [architectural limits](../../specification.md#hard-architectural-non-goals)
and [translator criteria](../../specification.md#future-protocol-compatibility)
require a specification amendment backed by named product evidence.
Retiring the duplicate reminder leaves those requirements intact.


## t056

**Merged on 2026-12-27 into [t514](queue-13-authority-and-lifecycle-hardening.md#t514), not done.** `vrr 1` never switches
variable refresh on, so the check below cannot pass before that is fixed. t514 ends with it.

**Active for installed acceptance.** A read-only check on crunch on
2026-12-23 reported `vrr_capable=1` for the Dell S3222DGM on
`card0-DP-2` (amdgpu). Its EDID reports 48–165 Hz. This establishes
capability only.

The installed session uses its packaged `desktop.kdl`. The profile with
SHA-256 prefix `4b99b005d059` selects DP-2 on `pci-0000:03:00.0` at
2560×1440@120 with `vrr 0`. The second monitor uses HDMI-A-2 on
`pci-0000:16:00.0`. Use a release or explicitly chosen profile that
requests `vrr 1` on the Dell for the
[release visit](queue-16-portals-and-confined-applications.md#one-release-visit).

Verify that VRR is enabled on the active output. Vary the cadence of
eligible fullscreen content within the supported range and show that
measured display refresh intervals follow it. Record the release, effective
profile, mode and timing evidence. A capability bit, a requested setting,
application frame counts or [adaptive fallback](../../configuration.md#available-outputs-at-startup)
alone cannot establish this.


## t057

On 2026-09-12 the operator explicitly admitted the broader independent X11
conformance gate and placed it ahead of the individual protocol repairs. Its
selected mandatory profile, evidence and remaining coverage are owned by the
[socket investigation](../investigations/wzxlxbok-independent-x11-socket-conformance-exposes-missing-client-completions.md#gate-and-coverage).
Task priority and status remain in `todo.md`; this historical deferred heading
does not restrict that explicit assignment.


## t058

The [effect provider contract](../../compositor-graphics.md#visual-policy-and-effect-extensibility)
requires multiple build-linked providers to demonstrate the ABI,
isolation, synchronization and failure behavior first. It retains
the restriction on runtime plug-ins and sandboxed hosts. Neither
design is admitted here.

## t096

Clean up obsolete branches, worktrees and build caches after the active Lom and
native-input integrations have reached a stable accepted checkpoint on master.
The operator requested this follow-up on 2026-09-13 and authorized its execution
with the M3-to-master integration on 2026-09-18.

Coordinate with the owners before removing anything. Inventory active processes,
dirty worktrees, unique commits and review evidence; verify cherry-picked changes
by content rather than relying only on Git's merged-branch status. Preserve
unintegrated work and the source identities, fixture changes and logs required to
reproduce retained findings. Remove only confirmed obsolete branches, disposable
worktrees, stale registrations and unused regenerable targets. Keep future large
build targets off the /tmp tmpfs.

Completion requires a recorded inventory of what was removed and retained, with
active worktrees still usable and retained evidence still locatable. This task
does not require merging superseded experiments into master.

### Result recorded on 2026-09-18

After [M3 passed on local master](../milestones/nywg1vat-m3-integrated-acceptance-checkpoint-and-remaining-c-controls.md)
at `a4626b1b`, cleanup removed 58 obsolete local branch refs and 48 clean
worktrees, then pruned three registrations whose paths were already missing.
About 345 GiB of regenerable targets were removed, measured by apparent size.
Reports, source snapshots and evidence binaries were retained. No remote ref,
installed desktop or running test was removed.

Four local branches remain: master, the active Brave admission repair, Claude's
C acceptance worktree, and the coordinator's dirty worktree. The 29 remaining
worktrees comprise master, those three, 23 other dirty review experiments and
two installed comparison sources. Claude's language server still maps files
from the C target, so that checkout and target were retained. The Brave repair
`02548ed9` remains separate from the tested M3 source. These are explicit
retained exceptions, not failed removal attempts.

The inventory, process checks, owner responses, branch classifications and
removal records live under
`.artifacts/m3-master-integration-20260918/inventory/`. The archive at
`.artifacts/repository-retirement-20260918/` contains Git bundles, exact ref
identities, restore instructions, dirty-work snapshots and non-cache ignored
files from retired worktrees. Each bundle was fetched into an independent bare
repository and its recorded tips compared by full object ID before removal.
Temporary archive refs in the working repository were removed only after that
comparison; the bundles retain them.

Retirement decisions used ancestry, patch equivalence, an exact whole-tree
comparison for the old Lom branch, and a subject review of superseded M3 work.
Mutation tips remain archived and were not merged into production. P5's active
caches, Brave evidence and installed comparison sources stay protected. Future
cleanup of retained dirty or referenced work needs a new owner and process
check against that state.
