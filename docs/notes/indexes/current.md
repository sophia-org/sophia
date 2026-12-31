# Investigation and concept map

[Notebook guide](../README.md) · [ADRs](decisions.md) · [Historical topics](topic.md)

## Namespace composition

[Portable Plan 9 interfaces with native frame mechanisms](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md)
connects the Redox namespace/ring research to existing Sophia contracts and t256;
it proposes no immediate URI parser, transport replacement or OS port.

[Adopting the Plan 9 namespace model](../investigations/kcfh2hdg-adopting-the-plan-9-namespace-model-in-sophia.md)
investigates composable per-process file and service views, their Linux mapping,
and their relationship to Sophia's admission and isolation contracts.

The [namespace prerequisites for capture](../investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md#namespace-prerequisites-for-capture-2026-10-09)
map admission, live client groups, confined daily use and portal capture to
their owning tasks, with recommended sequencing and limits of the older notes.

The [Plan 9 integration points concept](../concepts/ernn0bkv-plan-9-integration-points-for-sophia.md)
fixes what stays unchanged, states three rules for namespaces, identity and the
operating-system boundary, and lists seven further Plan 9 ideas with the
guardrails for adopting them without a parallel mechanism.

## Desktop startup

The [panel-only startup investigation](../investigations/startup-panel-only-startup-physical-acceptance.md)
tracks the remaining physical check after the launch/readiness cycle was repaired.
It motivates the concept that [readiness must name an obligation](../concepts/readiness-readiness-must-name-an-obligation.md)
and the [decision to separate desktop readiness from application proofs](../decisions/adr0001-separate-desktop-readiness-from-application-proofs.md).

## Desktop composition

The [current-lean function profile](../investigations/h3gtssf5-which-functions-consume-cpu-on-the-current-lean-sft-path-without-changing-responsiveness.md)
is qualified with an independent recount: 1069 samples, no recorded loss and clean
cadence/cleanup. The peer outbox symbol resolves to inlined pixel filling, not
queue cost. The subsequent [terminal owned-ring setup investigation](../investigations/ti5plluj-can-terminal-owned-ring-setup-return-before-moving-state-without-changing-servicing.md)
selects a small source candidate: skip terminal setup movement after disclosure
checking. It remains separate from master, with no CPU/frame saving or native
effect comparison yet.

The [T5 scheduling screen](../investigations/y4mb4ylo-two-sft-credits-need-an-explicit-batching-policy-before-they-can-reduce-owner-servicing.md)
distinguishes an unused second credit, unproved eager lookahead and deliberate
pair batching. Peer-clock ordering is recounted from svc-02. Niltempus chose
preserving responsiveness; this evaluation closes with no change, no batching
model and no performance claim. Reopening requires a concrete schedule that
removes repeated servicing while preserving responsiveness.

The [post-lean owner decomposition](../investigations/q2m7v8ka-what-the-post-lean-decomposition-says-about-the-next-native-frame-change.md)
records the instrumented owner phases and role syscall counts after B3, keeps
worker scopes and windows separate, and proposes coordination, control-ring and
renderer questions without selecting a change or claiming a security premium.

The [four lean owner wakes](../investigations/edc0te2v-which-action-each-of-the-four-lean-owner-wakes-owes-and-which-transition-a-consolidation-would-remove.md)
investigation associates each observed wait class in the lean frame with a
descriptor, an owed action, an owner-only reason and an authority boundary
read from current source, against the dcp-01 rows, and says for each candidate
consolidation whether it removes a loop body, a wait or a leg of an exchange.
Observed counts stay apart from source associations; nothing is selected.

The [validation-owner pass ceiling](../investigations/aspris52-what-removing-the-validation-owner-pass-can-save.md)
reads the dcp-01 row means as 176.7 to 316.0 owner µs per completion for the pass
the three-service frame job removes; it is an upper-bound association, not a saving.
The [frame job's gate dispositions and default-off merge](../plans/n7fj3c2p-three-service-frame-jobs-with-owner-authority.md#gate-dispositions-and-default-off-merge-november-19)
record the measured still (−8.47%) and moving (−4.27%) blocks; adoption is open.

The [worker-side submission checkpoint](../investigations/l4ruwq60-worker-side-native-submission-needs-a-new-authority-and-lifetime-contract.md)
records T4's new authority, lifetime and completion obligations. Its TLA+ safety
checks pass under proposed mechanisms, while a stalled-gate progress probe fails.
Niltempus parked worker-side T4. The selected [input-fence feasibility study](../investigations/7kr29tw2-input-fences-retain-the-render-worker-to-owner-handoff-on-the-current-native-path.md)
stopped because the fence and exact buffer still need worker-to-owner publication
before commit. No runtime change, fence infrastructure or saving is qualified.

The [bounded FrameCommit proposal](../decisions/dwm37bn6-submit-native-frames-as-bounded-transactions-over-the-existing-shell-transport.md)
targets repeated frame coordination after the fresh iGPU CPU comparison. It keeps
9P for control and the image path for pixels; the linked architecture diagram and
TLA+ checkpoint retain the original design basis. The [current SFT status](../../native-frame-transactions.md)
records subsequent qualified experimental results and separates the 350 µs/frame
target from measured outcomes.

The [X11 readback and operator capture investigation](../investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md)
separates the missing XkbBell request from CPU drawable readback, scoped desktop
capture and the independently admitted XTEST input path.

The [wmbench fault investigation](../investigations/djo84ohx-repeated-kms-software-mappings-account-for-the-wmbench-fault-storm.md)
distinguishes retained rendering targets from repeated Mesa software mappings,
records a 30.6% CPU reduction from retaining those mappings in the fixed guest
workload, and explains the limits of the XLibre/Sophia comparison.

The [remaining hot-path profile](../investigations/ig4obtxu-copies-and-rasterization-dominate-after-kms-mapping-retention.md)
locates CPU time after mapping retention, records a further 6.3% CPU reduction
from moving owned raster commands into their journal, and identifies the next
upload-ownership boundary to inspect before SIMD work.

The first two-monitor hardware baseline stopped at a
[CPU scene descriptor mismatch](../investigations/bxeem6rg-changing-the-primary-monitor-mismatched-the-cpu-scene-descriptor.md)
when the policy selected the second monitor as primary. The workload never ran;
the repair needs a fresh native qualification before profiling continues.

The [Session ownership decision](../decisions/adr0002-session-owns-desktop-composition.md)
explains where users choose the WM, shell, and startup applications. It links to
the operator guide and its original implementation evidence.

## Shell direction

The historical [descriptor/content-shell discussion](../sources/2026-09/legacy-active-0634-2026-09-06--descriptor-and-content-shells-have-distinct-trust-contracts.md)
explains the distinction between descriptor capabilities and shell-owned
content. [Content shells](../../content-shell.md) owns the behavior, while the
[implementation record](../../lom-content-implementation.md) separates existing
CPU transport/lifecycle work from production admission and input gaps.
The [accepted execution decision](../decisions/mn4mzcnf-separate-shell-presentation-from-gpu-execution-permission.md)
permits explicitly granted direct GPU rendering on stock Linux without making
Vello or a GPU bridge part of the shell wire. The
[paired Lom/Sophia plan](../plans/1m3z9q0j-lom-and-sophia-portable-gpu-shell-critical-path.md)
owns the integration sequence and native-acceptance exits.

Add connections here when they help someone find an investigation. Search the
whole collection with `zk list docs/notes --match "terms"`; this page is a curated
map, not a list of every note or another roadmap.

## Native shell component proposal

[Explicit scoped component grants](../concepts/k2d9l42p-native-shell-components-compose-through-explicit-scoped-grants.md) describes integrated and modular shells; the linked candidate plan starts with a bar and independent launcher. This is not current multi-client support.

[Separate shell processes stay consistent by sharing modules and Session facts](../concepts/uy81of9i-separate-shell-processes-stay-consistent-by-sharing-modules-and-session-facts.md)
explains why a shell split across components still needs one owner of live
state, and why the services role is that owner with its grants intact. It
sketches a downstream toolkit backend and proposes no Sophia change.

[What native shell components lack for a toolkit-drawn desktop shell](../investigations/itav5tja-what-native-shell-components-lack-for-a-toolkit-drawn-desktop-shell.md)
lists nine gaps between the component contracts and a full shell, with what
was checked and what was only read. Three are deliberate limits that need a
decision. Tasks t534 to t541 own the work.

[What the pull path ships by default and how many outputs a pull bar can use](../investigations/ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md)
records the SDK and Session defaults before t534, and that a bar on the pull
path presents on one output. It names who must settle the second output.

[Which popout dismissals the shell tests exercise](../investigations/freko26m-which-popout-dismissals-the-shell-tests-exercise.md)
compares the eight cases in t538 with the Engine and Session tests. It
distinguishes cancellation of a late frame from completed withdrawal.

[Which custody polls protect an obligation that channel liveness cannot](../investigations/px8oi1bw-which-custody-polls-protect-an-obligation-that-channel-liveness-cannot.md)
maps the owner's 27 per-frame launch-custody polls to the Session action each
guards and to the wake routes that already exist; it separates a readiness
notification from a fresh liveness observation and selects no mechanism.

[Which per-pass obligations can move to their own trigger without weakening custody](../investigations/rug93yha-which-per-pass-obligations-can-move-to-their-own-trigger-without-weakening-custody.md)
takes the component-walk note's per-pass obligations, names the event that
could own each one and the deadline that bounds it, maps the component
lifecycle states a readiness-driven reap would have to cover, and ranks
settlement-on-record first; a design input for selection, no mechanism chosen.

[Defer the custody observation questions M1 and M2](../decisions/g5madpss-defer-the-custody-observation-questions-m1-and-m2-and-keep-caller-fresh-checks-per-pass.md)
records the Track A disposition: both questions deferred with a reopening
condition, every caller-fresh custody check and refusal kept, and B6 retained
as a per-pass obligation in any consolidation; no cost or saving is claimed.

## Public role IPC and mounting

The [9P role replacement and mounting investigation](../investigations/5kqzwmi5-plan-9-belongs-in-the-session-control-plane-not-the-engine.md)
records the observed unprivileged-v9fs restriction and corrects its initial
administration-only scope. The [accepted 9P direction](../../sophia-9p-control-bus.md)
replaces public role IPC progressively, beginning with Hagia. Engine's internal
interfaces stay unchanged; direct clients require no filesystem mount.

The [desktop-role migration plan](../plans/jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md)
connects the working WM path to daily acceptance, the independent Lom/Bemenu/
Provlita shell clients, and later output and administrative replacements.
The [inspection investigation](../investigations/pp3pk4dd-read-only-wm-inspection-preserves-host-admission-and-writer-progress.md)
records the separate HostDomain observer and the remaining workspace-gate limit.

## Full desktops

[What a ported desktop environment still lacks](../investigations/dq7fgap3-what-a-ported-desktop-environment-still-lacks-on-sophia.md)
lists the parts of a whole desktop that have no role or task yet, and those that
have one. It is a list to return to, not a plan.

[What an agent lacks to use the whole desktop](../investigations/ka7wq3xd-what-an-agent-lacks-to-use-the-whole-desktop-as-a-person-does.md)
lists the gaps between access by key chord and what a person can do, with an
order and the decisions left open.
