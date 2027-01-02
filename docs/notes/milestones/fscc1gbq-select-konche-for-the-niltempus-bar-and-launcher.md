---
id: fscc1gbq
date: 2026-12-31
kind: milestone
status: recorded
tags: [milestone, shell, acceptance, portability]
---
# Select Konche for the Niltempus bar and launcher

## Change of release target

On 2026-12-31 niltempus selected Konche for both roles in the default
Niltempus desktop for Sophia 0.1. This supersedes the client choice in
[the September desktop target](a3j8o6g0-desktop-acceptance-retargeted-to-lom-and-bemenu.md).
Hagia still owns window management. Session starts the bar and the
application launcher separately, each with its own connection and grants.

Remove Lom and Bemenu from the Niltempus package, startup profile and
fallbacks. Both projects remain active alternatives under sophia-org.
Preserve their independent checks, historical evidence and previously
installed rollback releases. Sophia continues to admit clients by role
and negotiated permissions.

Konche is the intended desktop wherever Sophia runs, including FreeBSD
and PureDarwin. Share the UI and role contracts. Keep platform services,
process isolation and installation specific to the host. Linux x86-64
remains the [0.1 release target](../plans/queue-01-critical-path.md#sophia-01).

## How notices work

Konche brings Omarchy Quatro's desktop interactions to Sophia. For
[application notices](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t541),
users can click actions directly on the visible card. The cards reserve
no workspace, take no keyboard focus and let clicks outside them pass
through. Session keeps them below the launcher and the lock cover.

Hold incoming notices while locked. After unlock, check each notice
again before showing it. A withdrawn or expired notice stays gone.

## Evidence and remaining checks

The [first native login on Crunch](../investigations/uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#first-native-login-on-crunch)
used a Konche bar with a Bemenu launcher. The [launcher trial](../investigations/c6z62h49-native-launcher-sdk-audit-exposes-timing-and-generation-assumptions.md#typing-during-launcher-startup)
compared two launchers. Neither qualifies the new pair.

The [selected desktop](../investigations/c6z62h49-native-launcher-sdk-audit-exposes-timing-and-generation-assumptions.md#konche-in-both-roles-on-niltempus-master)
at Niltempus `931b0d4cb` passed the launcher integration checks in
disposable guests. The [package checks](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t101)
and [installed workflows](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md#t081)
remain open in the [release queue](../../../todo.md). Retain the per-output,
recovery, latency and soak requirements. Rerun affected login checks on the
signed package that selects Konche for both roles.
