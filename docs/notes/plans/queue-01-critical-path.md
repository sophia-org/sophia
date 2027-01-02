---
id: queue-01
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# Critical Path

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

## Sophia 0.1

On 2027-01-01 Mason froze 17 tasks across six phases, including application
notifications, then added two x13 requirements. [t482](queue-13-authority-and-lifecycle-hardening.md#t482)
covers text selection and [t552](cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md#t552)
covers the DisplayLink dock. The scope now contains **19 tasks in six phases**.
The target is a usable Linux x86-64 development
session. Sophia owns the platform and its public contracts. Niltempus owns
the installable desktop, its default configuration and its installer.
One signed package can supply evidence for both releases. Each project
decides separately whether its own requirements passed.

Run `zk tasks ls +v0-1` for the open part of the [queue](../../../todo.md).
Completed IDs keep the tag in the [monthly history](../../../done.md).
The three tasks already closed in December keep their earlier results.
A closed task leaves no vacancy. Fix a defect that prevents an agreed exit
under that ID. Keep other requests outside this release unless Mason
explicitly reopens scope.

### Six phases

| Phase | Work and stopping point |
| --- | --- |
| 1. Foundation | t547 proves packaged login without Bubblewrap and rollback. t543 proves one connection can serve independent bars through changes of output. t049 proves wallpaper, fallback and fullscreen scanout eligibility. |
| 2. Shell | t540 proves authorized named openings and refusals. t536 proves text input, revocation and held keys. t537 proves the overlay, limits and admission. t538 proves dismissal across owners and outputs, including Escape and a stalled owner. |
| 3. Platform | t492 removes the old ring once all supported clients have replacements. t497 proves protected input and local interruption during agent access to ordinary applications. t482 verifies split-device text selection on the x13. t101 verifies independent grants, replacement and rollback on the signed package. |
| 4. Installed session | t081 measures the shell and recovery on two outputs. t045 exercises terminal and browser grants. t387 covers interruption, recovery and suspend. t297 covers physical lock, output loss, VT changes and provider failure. t552 verifies the x13 panel and DisplayLink monitor together, including dock removal and return. |
| 5. Sign-off | t020 reviews the evidence for the 17 delivery tasks, including latency, warmed resources and teardown. Only then can t021 record the milestone and supported configurations. |
| 6. Application notifications | t541 proves delivery from an ordinary application to a granted native presenter in the default profile, with actions tied to the displayed notice. |

Phase numbers identify the agreed groups. Include Phase 6 in the signed
candidate for Phase 4 and verify it before the Phase 5 review.
Start named openings and the key lease while the two-output work proceeds.
Join the second stage of t537 and the two-owner cases of t538 in one
change so neither waits for the other to close first.

### How to finish a task

1. Read the linked exit. Assign one owner the first missing result and
   name the observation that would settle it. Reuse evidence that still
   applies to the exact revision, profile and hardware.
2. Fix a demonstrated failure and run the affected check. Preserve a
   failure with its inputs. Repeat it after a specific fix or a corrected
   fixture. Stop once the exit has evidence. Keep guest, scripted and
   physical results separate.
3. Link the result, build identity and limits from the task's note. Close
   the ID through the [task workflow](../../work-tracking.md#finish-and-retain-evidence)
   when every required observation is present. If something is missing,
   name that observation for the next owner.

### First two-output candidate

The [12 guests on public Sophia](../investigations/0bs396sd-what-the-two-output-bar-tests-prove-across-unplug-and-return.md#public-sophia-repeat)
passed the unplug and single-output checks with the public C and Rust
SDKs. On private integration pins,
[one Konche panel process served both bars through a connector change](../investigations/dia1s2co-can-one-packaged-konche-serve-two-screens-independently.md#packaged-return-and-second-launcher-opening).
The strict checker refused the planned launcher replacement.

Verify the selected Niltempus package and the Quickshell and SDK
revisions inside its Konche build. Repeat the visible sequence below
on that package. If Session, Runtime or either SDK changes, rerun the
[affected bar checks](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543).

Use one connection and two independent bar sources. Start on A, add B,
then remove B during a copy with its popout open. A must still take a click
and present the result. Reconnect B with the same name and verify that a
late copy and an old click cannot reach its replacement. Each bar must
reserve space only on its own output. Repeat with the outputs stacked,
offset and at different scales, then return to one output.

In the [C and Rust guest runs](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543),
measure the open popout, accepted actions and outstanding copy together
just before removal. Capture the old target after the popout appears.
Return B before releasing the copy. B must have no bar or reservation
while retiring. Record one settlement, no stale picture or activation,
and a fresh generation on the same source. Prove that the new bar works.

On the selected desktop repeat the visible sequence with both Konche
roles. Verify the connector mapping, bar placement, work areas, clicks
and launcher while B is absent, then B's new bar after its return.
Finish on one output with lock, unlock and logout. Keep the package
unchanged. Its pictures cannot establish when the copy settled.

### Candidate rehearsal

Freeze one signed package after the software checks below. Record its
Sophia revision, both SDK revisions, component hashes, profile, displays
and recovery path. Run the offline workspace check on that Sophia revision
and the guest matrix on the package. Repeat affected checks if a pin changes.
Include saving a valid and a broken desktop profile, an isolated application after
a policy refusal, replacement of each shell role while the other stays
usable, lock and unlock, and logout. Deliver an application notification
through the default interface and invoke its displayed action. Account
for remaining processes and memory charges. Keep a failed-login recovery
path available.

At the operator's chosen [release visit](queue-16-portals-and-confined-applications.md#one-release-visit),
verify both the candidate and the actual rollback target before changing
the installed release. Capture four logins in order.

1. Run the Linux acceptance checks on the candidate with two monitors.
   Record the observed effects and the final group and memory counters.
2. Start the same candidate again and verify fresh grants, a working
   launcher and clean logout.
3. Roll back one release. Check launch, lock, unlock and logout there.
4. Return to the candidate. Capture the release identity and both screens
   and repeat the short login check. Use a separate login for the Narthex
   reference profile when the existing evidence does not cover that build.

For [t081](1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t081)
the proposed first workload is a five-minute warm-up and six five-minute
rounds. In each round, switch workspaces on both monitors, type in a
terminal, navigate a browser, open the calendar and launcher, then idle.
Replace the bar after round two and the launcher after round four. Before
the run, agree on the workload and record latency and resource budgets for
the actual display modes. Compare equivalent points in each round for
retained bytes, outstanding work and idle wakeups. Check timing coverage
in every phase before reporting percentiles. Preserve any misses and mark
missing observations separately.

### Linux acceptance

The [packaged login](x6z262h3-evaluate-procage-for-protected-sophia-launches.md#t547)
is the starting point. Test the actual desktop with its grants and a
working way back to the previous release. Software guests give early
coverage of failure paths.

Include the [x13 DisplayLink dock](cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md#t552)
in the installed two-screen checks. Use the managed login and record the
card that renders each picture and the card that displays it. Verify both
screens before and after a dock reconnect and confirm lock coverage on
both. If the dock fails, check that the laptop panel remains usable.
That recovery alone cannot establish that the dock works.

A usable shell needs [pointer feedback and continuous controls](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535),
[safe input while the launcher opens](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t548)
and a [bar on each logical output](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543).
Check stacked and offset outputs, mixed scales and hotplug. Test the
[named opening](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t540)
and [popout key lease](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t536)
together. The [transient checks](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t538)
need both Escape and a second popout owner from
[expanded surface admission](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t537).

Include [static wallpaper per output](queue-17-compositor-graphics-and-effects.md#t049)
in the signed Linux desktop. Check the configured fallback, screen lock
and an opaque fullscreen window. The background must stay out of hit
testing and work areas, and a hidden image must leave direct scanout
eligible.

[Retire the old pixel ring](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t492)
only after the replacement serves every supported client and display
configuration. Verify the [selected components and rollback](1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t101)
and [installed workflows](1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t081).
The signed package must start both Konche roles and recover each independently.

On the release candidate, combine the [physical shell checks](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#held-for-release-acceptance),
[terminal and browser grants](queue-16-portals-and-confined-applications.md#t045),
[lock and display changes](8jcykhdc-secure-session-lock-authority-and-lock-provider-role.md#t297-attended-acceptance)
and [interruption and suspend](jsschoen-converge-public-roles-on-one-9p-core.md#t387).
The latter retains its [desktop access prerequisite](queue-13-authority-and-lifecycle-hardening.md#t497).
Keep unobserved cases open. Review the [warmed workload, latency and teardown](queue-07-5-close-milestone-14.md#t020)
before [recording the milestone](queue-07-5-close-milestone-14.md#t021).
Report exactly which combinations passed on hardware.

### Desktop releases

Track compatibility by the exact pinned revisions and release manifest.
Sophia and Niltempus can both ship as 0.1.0 and take independent patch
releases. A matching version string alone cannot identify a tested pair.

The named clients below are the reference installation for the integration
checks. Niltempus owns clean installation under a different account and
generic defaults for unfamiliar hardware. Record any failure of a Sophia
contract under its existing exit. Personal settings and desktop customization
stay with their respective projects.

[Konche is the 0.1 default](../milestones/fscc1gbq-select-konche-for-the-niltempus-bar-and-launcher.md) for the
Niltempus bar and application launcher. Ship the [public launcher SDK](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t550)
and verify the two roles together. Keep Lom and Bemenu available separately
under sophia-org, outside the Niltempus package and its fallback paths.

Niltempus can polish its panels and shortcuts on its own schedule. Pin
one tested desktop for the Sophia release. When an issue
reproduces across clients, test the shared behavior in Sophia. Review any
change to grants, input routing or a public contract separately.

[Service access](1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t110)
and [live component reload](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t544)
stay outside the freeze. [Application notices](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t541)
are required for the Linux 0.1 review.

### Handoff to FreeBSD development

#### t549

After Linux 0.1 acceptance, use the x13 for a normal development session.
Verify login, terminal and browser work, project access, lock and resume,
logout and recovery. Record the working Linux revision and keep it
available for rollback. Keep Crunch on Linux until the x13 carries daily
work. Then boot Crunch into FreeBSD for development and record the boot
separately.

### Experimental platforms

Publish the scope and reproducible results of each preview alongside 0.1.
Konche is the intended Niltempus desktop on FreeBSD and PureDarwin too.
Verify its bar and launcher on each port with the same role boundaries,
then document available providers, denied operations and host requirements.
Keep unsupported operations unavailable. Neither port gates Linux.

- **FreeBSD amd64.** Report the [9P and peer tests](../investigations/q7vb2xfp-port-the-socket-peer-and-9p-adapters-to-freebsd.md).
  The next proof is a protected child under Capsicum, followed by a graphical
  session. Track both in the [host plan](x6z262h3-evaluate-procage-for-protected-sophia-launches.md#target-order).
- **PureDarwin ARM64.** Describe the [VM demonstration](../../puredarwin-vm.md#private-wm-checkpoint-recovery)
  and identify the development kernel it needs. Retain the stock refusal
  as a control. Keep upstream changes small and useful outside Sophia.
- **macOS.** Report headless development checks separately. No supported
  graphical login is planned for this release.

## Related scopes

- [CP-14.3 — Development-session readiness and Milestone 14 closure (`NOW`)](queue-02-cp-14-3-development-session-readiness-and-milestone-14-c.md)
- [CP-15.1 — Native protocol-family lifecycle audit (`NEXT`)](queue-08-cp-15-1-native-protocol-family-lifecycle-audit.md)
- [CP-15.2 — One family-level conformance surface (`NEXT`)](queue-09-cp-15-2-one-family-level-conformance-surface.md)
- [Post-CP-15.2 planning checkpoint](queue-10-post-cp-15-2-planning-checkpoint.md)
