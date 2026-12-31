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

### Linux acceptance

| What the user does | Evidence for the release |
| --- | --- |
| Log in, restart a component and log out | Run the [native namespace launcher](x6z262h3-evaluate-procage-for-protected-sophia-launches.md#retire-bubblewrap-on-linux) with Bubblewrap absent. Check the packaged shell, window manager, providers and applications, including denied grants, cleanup and rollback. |
| Point, click, scroll and drag | Run the [pointer checks](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t535) with both SDKs. Show continuous slider updates, correct cancellation and a measured hover response, including after unlock. |
| Use two different displays | Exercise a [bar on each logical output](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543), stacked and offset layouts, mixed scales, hotplug and a popout on the intended output. Include the [physical checks](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#held-for-release-acceptance). |
| Work in a terminal and browser | Check clipboard, file and URI handling, [application grants and recovery](queue-16-portals-and-confined-applications.md#t045). Check that typing immediately after opening the launcher cannot operate the window behind it. |
| Lock, resume and recover | Exercise [lock and display changes](8jcykhdc-secure-session-lock-authority-and-lock-provider-role.md#t297-attended-acceptance), [interruption and suspend](jsschoen-converge-public-roles-on-one-9p-core.md#t387) and the [warmed workload and teardown](queue-07-5-close-milestone-14.md#t020) on the installed candidate. |

Keep guest results and physical observations separate. Existing task exits
still apply, including any named client or rollback checks. The release
review should say which combinations passed and which remain untested.

### Desktop releases

Niltempus can ship its own appearance, defaults and applets independently.
Pin a tested desktop for the Sophia release. When a desktop issue reproduces
across clients, test the shared behavior in Sophia. Keep client-specific
presentation in the client. A change to a grant, input routing or a public
contract needs its own review even if it starts as a desktop change.

### Handoff to FreeBSD development

Once the Linux release is solid, move daily work to the x13. Before
switching Crunch to FreeBSD, use the x13 for a normal development session
and verify login, terminal and browser work, project access, lock and
resume, logout and recovery. Keep the known working Linux release available
for rollback. Once the x13 carries daily work, boot Crunch into FreeBSD
for development. This handoff follows Linux acceptance.

### Experimental platforms

Publish the scope and reproducible results of each preview alongside 0.1.
Neither port gates Linux. Keep unsupported operations unavailable.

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
