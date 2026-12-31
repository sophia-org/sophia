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

Scope agreed on 2026-12-31. The release target is a Linux x86-64 desktop
someone can use for daily development. The test is a complete session
on an identified, signed package. Record the Sophia revision, both SDK
revisions, the desktop and component pins, the selected profile, the
displays and the recovery path. Repeat affected checks when a pin changes.

Run `zk tasks ls +v0-1` for the release subset of [the queue](../../../todo.md).
The `order:` keys set priority. Work that has its prerequisites can proceed
while a physical check waits for the operator. Record a pass only against
the build that was tested.

Keep the release focused on the Linux acceptance checks below. Take on a
new experiment only when it answers a specific open release question.
Other work can wait without holding up the release.

### Linux acceptance

The [packaged login](x6z262h3-evaluate-procage-for-protected-sophia-launches.md#t547)
is the starting point. Test the actual desktop with its grants and a
working way back to the previous release. Software guests give early
coverage of failure paths.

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
can proceed in parallel. [Application notices](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t541)
remain part of the full shell plan beyond the Linux 0.1 review.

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
