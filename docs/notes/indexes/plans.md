# Milestone plans and work scopes

[Work-tracking contract](../../work-tracking.md) · [Active tasks](../../../todo.md) · [Completed tasks](../../../done.md)

Plans own scope, dependencies, and measurable exits. Task state and execution
order live in the todo.txt-format files above. Start with the first open task in
`+critical` by its `order:` value unless the user selects another scope.
Candidates and deferred tasks require explicit promotion before implementation.

- [A stable everyday desktop](../plans/r01dsktp-a-stable-everyday-desktop.md) — what it needs, and its critical path
- [Native protocol for ordinary application windows](../plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md) — t379 design choices, proposed measurements and acceptance client.
- [Qualify one shared ring transport for native 9P roles](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md) — t349–t351, upstream reuse, independent SDKs and automatic local selection.
- [Shared lock and shell image descriptor custody](../plans/x6jp929h-review-shared-lock-and-shell-image-descriptor-custody.md) — t337 design review, source release, compatibility and measurement before implementation.
- [Mesa lifetime repair and KVM hotplug qualification](../plans/u9rtb0ml-qualify-mesa-lifetime-repair-and-kvm-hotplug-recovery.md) — t307 comparison contracts and production workload, followed by t306 lock coverage, virtual qualification and attended rollout.
- [Application commands in the desktop profile](../plans/1agxbuuf-application-commands-in-the-desktop-profile.md)
- [Hagia WM migration to admitted 9P2000.L files](../plans/80blhke8-migrate-the-hagia-wm-role-to-admitted-9p2000-l-files.md) — direct-socket foundation, existing Session ownership, and paired independent Hagia acceptance.
- [Daily-driver 9P desktop role migration](../plans/jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md) — WM acceptance, Lom/Bemenu/Provlita shell migration, output and administration, then per-role retirement of old IPC.
- [Evaluate Procage for protected Sophia launches](../plans/x6z262h3-evaluate-procage-for-protected-sophia-launches.md)
- [Portable shell and Linux desktop acceptance](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md) — Konche package and installed workflows for 0.1, with the original Lom work retained.
- [Modular native shell components and independent launcher](../plans/ptil1ejw-modular-native-shell-components-and-independent-launcher-critical-path.md) — existing component owners and t104–t108 contract, recovery and physical acceptance exits.
- [Component contracts for a full native desktop shell](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md) — t534–t541: the pull path in both SDKs, pointer and text input for components, more surfaces, transients, shared theme, summoning and notices.
- [Critical Path](../plans/queue-01-critical-path.md)
- [Parallel Production Readiness](../plans/queue-11-parallel-production-readiness.md)
- [Candidate Queue](../plans/queue-12-candidate-queue.md)
- [Deferred](../plans/queue-19-deferred.md)
- [Converge public roles on one 9P core](../plans/jsschoen-converge-public-roles-on-one-9p-core.md) owns the t323 readiness gate, broker and portal exports, application authority rebuild, attach identity, namespace recipe and capture bind under the accepted one-core decision.

The [checked-task source](../sources/2026-09/todo-cutover-completed.md) retains
pre-cutover completions without assigning them invented completion dates.
