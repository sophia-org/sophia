# Architecture Decision Records

[Notebook guide](../README.md) explains creation, acceptance, and supersession.
Current contracts are identified in the [documentation map](../../README.md).

Decision status comes from each record. The implementation notes below
reflect `81ce76e01` on December 17, 2026. A proposal can describe working
code, and accepting a design does not qualify a release.

## Proposed decisions

| Record | Status | Scope |
| --- | --- | --- |
| [Overlay and component content limits](../decisions/k3v8qd2m-admit-an-input-transparent-overlay-and-raise-two-component-content-limits.md) | Accepted 2026-12-30 | Stage 1 of t537. A short-lived surface that takes no input, popouts up to 2048 pixels on an axis and 128 targets. No code yet. |
| [Keys in a popout](../decisions/207bij6b-let-a-popout-hold-the-keys-while-the-user-types-in-it.md) | Accepted 2026-12-31 | The t536 choice. A granted bar popout holds the keys only after the user clicks a key-taking target or opens it by key; it receives the launcher's text and named kinds, shortcuts keep firing, and a lock ends the lease. |
| [Named openings](../decisions/ei8cndcv-let-a-key-or-a-granted-caller-ask-a-component-for-a-named-opening.md) | Accepted 2026-12-31 | The t540 choice. A component advertises up to 8 named openings; a profile key or a host-admin caller asks for one with no arguments, and the request follows the launcher's row of the transient rule. |
| [Window list for a bar](../decisions/e3tw5sr8-let-a-granted-bar-read-the-window-list.md) | Accepted 2026-12-31 | t542. A granted bar can list windows from the policy scene. Its grant and the broker limit labels. A fresh click on a presented row permits one focus request. The focused label stays separate. |
| [A bar on every output](../decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md) | Accepted 2026-12-31 | t543. One bar connection holds a bar on each logical output from sources reserved before launch, with local coordinates and a binding for each. A client without the capability keeps one bar on a selected output. |
| [Interactive transients](../decisions/p7n4xw9c-let-one-component-at-a-time-hold-interactive-transients.md) | Accepted 2026-12-30 | The t538 rule. One component at a time holds popouts or the launcher, and Engine closes them. No code yet. |
| [Pointer input by target](../decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md) | Accepted 2026-12-30 | The t535 choice. A component learns which of its targets the pointer is on, a press, a normalized drag and scroll steps, under three grants and with no coordinates. |
| [Shared theme and component settings](../decisions/x755bnfr-serve-a-shared-theme-and-component-settings-through-the-services-role.md) | Accepted 2026-12-30 | The t539 choice. Session serves a theme and each component's settings as objects in the services role. |
| [Late shell candidates](../decisions/zfy6k1ex-reject-a-late-shell-candidate-that-names-its-expired-permit.md) | Proposed 2026-12-18 | Reject one candidate naming an exact unused expired permit under a future revision. Existing revisions still revoke the component. |
| [Shell content capabilities](../decisions/6ndjwffd-content-capability-design-for-sophia_shell_v1.md) | Proposed 2026-09-12 | [Content surfaces](../../sophia-shell-files.md) have bounded grants and a candidate lifecycle. The accepted GPU decision below separates device permission from presentation. |
| [Native frame transactions](../decisions/dwm37bn6-submit-native-frames-as-bounded-transactions-over-the-existing-shell-transport.md) | Proposed 2026-11-04 | [SFT](../../native-frame-transactions.md) is implemented for opt-in workloads. Measurements apply to the tested configuration. |
| [Output file records](../decisions/vkkjmufd-use-native-records-for-the-separate-output-file-role.md) | Proposed | [Revision 1](../../sophia-output-files.md) serves native 9P records. The old output socket has been retired. |
| [Confirmed display trials](../decisions/vnem82wz-keep-the-desktop-profile-as-the-persistent-display-configuration-and-treat-runtime-output-changes-as-confirmed-trials.md) | Proposed 2026-09-30 | Revision 1 has no confirmation timer. The proposal adds client confirmation, rollback on expiry and a separate host save operation. |
| [Resolve output preferences before allocating heads](../decisions/nrdadhet-resolve-admitted-output-preferences-before-constructing-native-owners.md) | Proposed | Startup and recovery use the admission boundary. The record calls for separate integration review and physical qualification. |
| [Session lock authority](../decisions/w0seozxx-session-owns-lock-state-and-authentication-lock-providers-only-render.md) | Proposed | Session owns lock state. The [provider](../../sophia-lock-files.md) renders. The pinned introduction predates [device tracking](../../../crates/sophia-session/src/live_session/lock_provider.rs). When a granted render device changes or disappears, Session retires the provider and keeps the lock cover. Attended acceptance remains separate. |
| [Factotum port](../decisions/hhbejm8k-port-9front-factotum-to-rust-as-sophia-factotum.md) | Proposed | [The agent](../../../crates/sophia-factotum/src/lib.rs) implements pass and PAM. The p9any and dp9ik protocols and trusted prompts remain open. |

## Transport and clients

| Record | Status | Scope |
| --- | --- | --- |
| [Redox-aligned local queues](../decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md#december-18-rollout-decision) | Default approved 2026-12-18 | Eligible [inspection snapshots](../../local-9p-transport-trial.md) select rings automatically. The [producer CPU comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#automatic-inspection-selection-december-18) remains inconclusive. |
| [Host services role](../decisions/9xu57t8z-serve-host-facts-through-one-services-role-with-provider-and-reader-profiles.md) | Accepted 2026-12-29 | [Service files](../../sophia-service-files.md) will carry host facts from confined providers to granted readers. Nothing is implemented. |
| [Panel control ring](../decisions/nimr6g0p-negotiate-the-linux-panel-control-ring-over-the-authenticated-descriptor-channel.md) | Accepted | The panel negotiates queues over its authenticated image channel. |
| [Descriptor channel for image transfer](../decisions/qujwzrdz-admit-shell-content-through-a-negotiated-descriptor-channel-beside-the-9p-wire.md) | Accepted 2026-10-17 | Shell and lock clients transfer sealed images over the [image channel](../../sophia-image-channel.md). |
| [Pipelined shell writes](../decisions/s5msyyv2-pipeline-shell-writes-with-bounded-recovery-and-unchanged-custody.md) | Accepted 2026-10-17 | Bounded writes preserve submission and recovery ordering. |
| [Reusable shell transaction writer](../decisions/7mls2e2q-reuse-a-shell-transaction-writer-without-changing-custody.md) | Accepted 2026-10-17 | Optional discovery preserves submit and acknowledgement ownership. |
| [Per-pass custody checks](../decisions/g5madpss-defer-the-custody-observation-questions-m1-and-m2-and-keep-caller-fresh-checks-per-pass.md) | Accepted | Callers recheck custody each pass. The decision defers combining observations. |
| [Native C and Rust SDKs](../decisions/gs6l7tuk-publish-native-c-and-rust-desktop-sdks-with-pinned-contracts.md) | Accepted | Independent packages pin the same contracts. |
| [Descriptor records](../decisions/4oapm903-carry-descriptor-families-as-native-shell-file-records.md) | Accepted 2026-09-28 | The [shell export](../../sophia-shell-descriptors.md) carries descriptors, tabs, shortcuts, references and launcher records. |
| [WM and shell IPC retirement](../decisions/twkn9fsp-retire-wm-and-shell-ipc-with-release-rollback-while-latency-qualification-remains-open.md) | Accepted | Rollback uses a prior release. Latency qualification is independent. |
| [9P2000.L public interface](../decisions/1uoozfl8-adopt-9p2000-l-as-the-target-public-interface-while-preserving-authority-boundaries.md) | Accepted 2026-09-25, reaffirmed 2026-09-26 | Desktop roles use file exports. The native application frontend has its own admission work. |
| [Shared 9P core](../decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md) | Accepted 2026-10-09 | Role exports share framing and preserve independent authority. |

## Session and authority

| Record | Status | Scope |
| --- | --- | --- |
| [9P resources and host containment](../decisions/avnxhod5-give-components-a-9p-namespace-and-enforce-isolation-on-the-host.md) | Accepted 2026-12-30 | Session grants desktop resources. The host enforces process isolation. |
| [Operator and agent principals](../decisions/ko9z3np7-enroll-operator-and-agent-principals-under-local-control.md) | Accepted 2026-12-20 | The owner controls identity locally. Factotum verifies credentials and Session grants access. Admission remains a design target. |
| [Independent shell components](../decisions/f64wqfh2-independent-native-launcher-admission-and-presented-input-contract.md) | Accepted 2026-12-17 | Select up to one bar, launcher and dock, or one descriptor client. The [ownership audit](../investigations/faon4eja-native-component-ownership-audit-and-reusable-c-wire-boundary.md) covers role negotiation, retry and replacement. Physical acceptance remains separate. |
| [Desktop readiness](../decisions/adr0001-separate-desktop-readiness-from-application-proofs.md) | Accepted, recorded retrospectively | Application acceptance has a separate lifecycle. |
| [Desktop composition](../decisions/adr0002-session-owns-desktop-composition.md) | Accepted, recorded retrospectively | Session owns component selection and restart. |
| [GPU execution permission](../decisions/mn4mzcnf-separate-shell-presentation-from-gpu-execution-permission.md) | Accepted 2026-09-13 | Direct device access requires an explicit grant. [Native retirement evidence](../investigations/746b2np8-contained-gpu-proof-separates-observed-device-exclusion-from-native-retirement.md#current-resumption) has separate limits. |
| [Mandatory GPU memory quota](../decisions/odjw4jav-confine-the-lom-gpu-domain-with-cgroup-dmem.md) | Superseded 2026-09-13 | The separate execution permission decision replaces the kernel prerequisite. |
| [Independent client authentication](../decisions/072f5aie-an-independent-local-client-authenticates-through-a-claimed-grant-channel.md) | Accepted | An admitted tool authenticates through its claimed grant channel. |
| [Broker and portal file roles](../decisions/xa78u03g-keep-broker-and-portal-file-authority-and-custody-separate.md) | Accepted 2026-09-28 | Separate exports enforce distinct disclosure, admission and transfer obligations. |
| [Portal transfer authority](../decisions/bdxxcof6-unify-portal-transfer-authority-across-protocol-adapters.md) | Accepted | Protocol adapters share the transfer authority. |
| [X portal requester](../decisions/88uev9ix-admit-the-in-process-x-portal-requester-by-session-channel-custody.md) | Superseded | The shared transfer decision generalizes the X-only registration. |
| [Larger clipboard transfers](../decisions/7guxpmjw-negotiate-larger-clipboard-transfers-before-collecting-bytes.md) | Accepted 2026-12-18 | Both adapters opt in before collection. Revision 1 keeps its 64 KiB limit. |
| [Synthetic input provenance](../decisions/htm85gg0-admission-ingress-and-provenance-for-synthetic-input.md) | Accepted | The private authority and XTEST adapter preserve attribution and cleanup. |
| [Input for 9P applications](../decisions/0rtfm04h-injected-input-for-9p-applications-enters-the-routed-synthetic-ingress.md) | Accepted | The proposed application frontend routes injected events through synthetic ingress. |
| [Grab ownership](../decisions/mbvdvhk5-separate-grab-ownership-from-presentation-evidence.md) | Accepted 2026-09-07 | Presentation evidence and application grab ordering have distinct owners. |
| [X core fonts](../decisions/n520o0bl-serve-core-fonts-from-a-session-configured-host-path.md) | Accepted | Session configures the host font path. |

Use `zk adr --title "The proposed choice"` to start a record. It begins as
`proposed`. Add it here with its status and keep this index consistent when a
decision is accepted, rejected, or superseded. `zk list docs/notes/decisions`
finds records even before they have been added to this map.
