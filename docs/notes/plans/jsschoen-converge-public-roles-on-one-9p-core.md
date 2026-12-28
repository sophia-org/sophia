---
id: jsschoen
date: 2026-10-09
kind: plan
tags: [plan, milestone, 9p, namespaces, portals]
---
# Converge public roles on one 9P core

## Scope and exit

This plan owns the implementation rows that follow from the
[accepted one-core decision](../decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md).
The milestone ends when every public role is an export on the `sophia-9p`
core, the legacy socket envelope has no production caller, the application
authority scaffold attaches through the same core, identity can be proven at
attach, each connection's tree is derived from its admission context by a
recipe, and one portal kind has been executed as a bind. Engine, the X
authority and the existing role file contracts are unchanged throughout.

Architecture approval and the dependency plan below do not promote every row
at once. Rows enter as parallel work where a driver and a measurable exit
exist and as candidates where they wait on a gate. Task state and execution
order live in [todo.md](../../../todo.md).
Each row's exit below is the acceptance claim; physical acceptance, where a
row needs it, is a separate claim with its own evidence. The measurement rule
of the [public-interface design](../../sophia-9p-control-bus.md#performance-is-an-acceptance-question)
applies to every retirement: nothing legacy is removed until its replacement
is measured against it for the same workload.

The existing rows this plan depends on keep their own notes. t249, t250 and
t252 qualify the live WM and shell roles. t254 migrates administration. t255
retires the legacy envelope and its default transport selections once the
rows here have landed. t133 reconciles the admission review with production.
t142 proves confined groups on separate listeners. t275 designs the recipe.
t256 audits portability and t257 adds status files.

One row here is critical-lane work by niltempus's decision of 2026-10-09: the
9P-side input injection contract, t320, because the application authority's
input contract, the driver tier and agent-driven acceptance all depend on it
and none can be designed around it later.

## First deliverable and dependency order

After t319 acceptance on October 14, niltempus prioritized completion of the
core architecture, including the remaining t046 portal paths, before Engine
optimization. This supersedes the observer-only priority below. The remaining
scope includes shell qualification, administration and broker migration, the
common authority records and application scaffold, input-injection design,
legacy-interface retirement and the portal executors. Task order and promotion
live in `todo.md`; t289 follows acceptance of this scope. Its added dependencies
record this delivery priority, not a claim that optimization technically needs
every portal. Correctness repairs still take priority when failures arise.

Each portal path retains t046's audit and per-recipient acceptance gates.
Completing the core does not authorize a new application API, an enabled input
driver, a desktop UI suite or the separate portability program. The input task
remains design-only, and the application task remains a scaffold migration.

The same day's follow-up adds independent-client credentials (t324), real
confined applications (t045), additional provider admission (t109), role
discovery/status (t257), complete wire references (t259), and the remaining
physical lock acceptance (t297) before t289. The provider prerequisite chain
includes t104/t105/t106 and their open t097/t100 prerequisites. Reconcile their
criteria against t252 and existing evidence before implementing anything:
reuse accepted results, identify missing proofs, and keep named desktop-client
assembly and tests in their owning repositories. Promotion does not authorize
weakening an exit or repeating an already accepted campaign by default.

Two bounded reviews precede this work: t328 audits the remaining t031/t032
lifecycle gaps, and t329 reviews t069 device negotiation. They do not promote
those entire implementation backlogs. Their findings must name any correctness
blocker that needs an explicit queue change before optimization. The broader
GPU negotiation exit may require upstream client changes and is not an
unbounded prerequisite for t289. Task order and dependencies remain in todo.md.

The October 14 Kitty/Ghostty follow-up adds cursor acceptance (t067) and the
native text/input contract (t111) before optimization. It strengthens t046's
transfer, notification and status exits and t324's credential controls. The
[protocol review](../investigations/u399qgtv-kitty-protocols-as-interoperability-evidence-for-sophia-portals.md)
records the sources and boundaries. Graphics workload coverage belongs to t289
after these architecture gates; terminal escape parsing remains client-owned.

## t328

Audit the remaining t031/t032 authority and delivery gaps against current
production code and the accepted topology, capture and role-lifecycle evidence.
Cover queued geometry/input/policy work across topology epochs, bounded
page-flip reads, broker error handling, input delivery, route-lease sends and
configuration publication. Do not treat old task wording as proof of a current
bug. Exit: each named gap has a source-backed disposition (already covered,
still present, or unresolved), linked evidence and a bounded proposed repair
and validation scope where needed. Identify blockers to architecture acceptance
and propose their queue placement; this audit alone authorizes no broad repair
or closure of t031/t032. Read-only inspection and existing evidence suffice
unless a named uncertainty needs a focused reproduction.

The [October 14 audit](../investigations/jxcqbd04-audit-remaining-topology-and-delivery-obligations-before-architecture-acceptance.md)
records each disposition at `8a12afc1f`, including the confirmed blocking
route-lease sends and the unresolved queued-geometry and historical-site
questions. It proposes bounded follow-up work without promoting t031/t032.

## t329

Review t069's remaining device-negotiation exit before Engine optimization.
Trace the current advertisement, allocation, import and presentation contracts;
reconcile accepted evidence and the temporary client workarounds. Separate
Sophia-owned gaps from advisory protocol limits and failures inside upstream
clients before submission. Exit: a source-backed inventory, a bounded next
experiment for each unresolved boundary, and a recommendation on which repairs
must precede t289. Do not claim universal negotiation from a supported-client
list, reopen accepted device tests without a named gap, or block indefinitely
on upstream changes. Full t069 implementation retains its separate task.

The [October 14 review](../investigations/ikvvl6an-review-device-negotiation-gaps-before-architecture-acceptance.md)
records the current source inventory and bounded experiments. It retains the
normal-client and physical recovery limits without reopening accepted D1 work.

## Observer delivery sequence (historical)

On October 14, after t249/t250 completion, niltempus explicitly prioritized the
zsx0tk4k/ernn0bkv observer milestone ahead of CPU optimization. t319 is promoted
to the critical lane, including its bounded t257 output-status prerequisite.
The broader t257 per-role status work is not promoted. The already completed
admission, recipe and portal foundations are reused. This authorizes status,
capture and their qualification, not input injection or native application work.
The [observer implementation record](../investigations/hok3zvgt-deliver-the-admitted-observer-output-status-and-capture-path.md)
tracks the implementation and remaining gates. Task order stays in todo.md.

The [October 12 stopping-point reconciliation](../investigations/5rzn1zue-wm-qualification-after-source-retirement-and-attended-output-recovery.md#progress-against-zsx0tk4k-and-ernn0bkv)
maps delivered admission/composition/portal foundations and remaining work back
to zsx0tk4k and ernn0bkv. It does not promote capture or change the queue.

niltempus approved the reviewed direction on 2026-10-09 and requested the
critical path. The first usable deliverable is a generic observer CLI that
reads bounded status and captures one explicitly authorized output, including
accelerated content, with the output and presentation generation attached.
The observer cannot inject input. No native 9P application frontend, mounted
filesystem, recording stream or new desktop UI is required for this milestone.

| Step | Existing scope | Exit that unlocks the next step |
| --- | --- | --- |
| 1. Finish output publication | t310 | Same-topology owner replacement settles the realization; equal authority snapshots need no republication, changed capabilities advance the epoch and publish. Both paths have failing-without-fix CPU regressions. Reconcile the remaining workspace-affinity/policy exits in t310's plan; do not repeat accepted cable survival as a substitute. |
| 2. Establish admission and reach | t133, t317, t142; recipe design t275 | One immutable principal/namespace per connection; no forged attach, cross-identity second attach or inherited-fid authority change. Two confined groups cannot reach the trusted socket or one another; explicit CLIPBOARD and PRIMARY transfers retain their t142 controls. Launch custody is proven separately from authentication. |
| 3. Compose the observer and portal foundation | t318, t315; bounded status slice of t257 | Separate role endpoints and discovery, independent grants, a retained-fid revocation seam, and truthful available/waiting/recovering status. t315 requires the t323 readiness gate and preserves current X recipient execution. The foundation needs no future native-9P clipboard client. |
| 4. Add one output capture | t319 | Renderer-owned immutable snapshot, bounded bytes/deadline, declared crop and cursor semantics, and a generic CLI. Known CPU and accelerated pixels match; lock, revoke, disconnect, output loss/replacement and slow readers fail closed without leaking or retargeting a frame. |
| 5. Qualify the observer on the desktop | t319 acceptance, then t045 only within its own scope | Full isolated repository gate on the signed candidate, capture-on/off resource and latency measurements, then a matched release and attended capture/revocation check. Record the exact source, profile and artifact. Only the observer is enabled for this milestone. |

The dependency spine is admission review → authenticated attach and group
proof → recipe/composition and portal foundation → capture → qualification.
Under the October 10 sequence, t323 is the default first task, followed by
t133/t275 design and t142 implementation before t317/t318. These rows are
sequenced after the readiness gate; the earlier permission for parallel design
does not move their implementation ahead of it. Read-only prerequisite audits
may inform t323. None authorizes exposing capture before admission is ready.
The existing WM/shell acceptance and performance exits remain unchanged. The
[October 10 sequencing decision](../milestones/dueqd6r0-separate-shared-core-readiness-from-full-wm-qualification.md)
replaces the full t249 prerequisite for administration, broker and portal
migration with t323. It schedules the role-facing foundation before the rest
of t249; it does not waive either role acceptance or retirement measurements.

The output-publication repair has failing-without-fix controls and a full gate.
The separately promoted t322 VT custody repair has also passed its attended
zero-output VT return and evidence integration. t310 and Hagia h018 completed
[occupied-output migration and return acceptance](cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md#final-workspace-affinity-acceptance-2026-10-10)
on release `niltempus-d59a72c27a32a2c05e27`; this discharges step 1 without
repeating accepted cable survival.

On October 10 niltempus authorized the
[t249 evidence audit](../investigations/5rzn1zue-wm-qualification-after-source-retirement-and-attended-output-recovery.md)
alongside the [t133 admission boundary](esnqxpqw-pidfd-and-namespace-admission-optimizations.md)
and [t275 recipe boundary](../investigations/kcfh2hdg-adopting-the-plan-9-namespace-model-in-sophia.md#proposed-recipe-boundary-2026-10-10).
Those drafts used the immutable-connection rule and did not themselves promote
t317/t318/t319 implementation or bypass the then-current t249 prerequisite.
The later approved sequence below promotes t317/t318 behind their explicit
gates and replaces that broad prerequisite with t323. t257 can supply a
narrow output-availability/status slice without waiting for text status in
every role; t319 requires that slice, not completion of the whole t257 row.

Administration and broker migration (t254/t314), the neutral authority records
and application scaffold (t321/t316), later clipboard/INCR/Xdnd/URI/prompt
executors (t046), and portability/plain 9P (t256) remain separate from the
observer milestone. The later October 14 priority above promotes the remaining
architecture and portal work, but not portability. t320's
injection design retains its approved place, but implementing or enabling a
driver is not a screenshot prerequisite. t255 still requires accepted exports
and measurements for every legacy production caller before retirement.

t307 stays open and parked by niltempus's decision: no QEMU, private Mesa or
VM qualification gates this path. Its [re-entry conditions](../investigations/r2m9cx6v-static-retained-dma-buf-images-can-sample-black-before-hotplug.md#t307)
are a physical retained-image failure or a new QEMU/VM-testing goal. The
accepted release 222 and its evidence remain the baseline. Future live checks
test the changed feature; frozen failed runs are never relabeled.

## Task details

## t323

Qualify the bounded shared-core readiness gate before migrating more roles.
This is a subset of t249's obligations, not its completion. niltempus approved
the split and its implementation on 2026-10-10. Root owns the cross-repository
evidence integration; task state and execution order remain in `todo.md`.

First map each obligation to its production owner, existing test, retained
candidate/run and remaining join. Source inspection alone is not a passing run.
Reuse compatible evidence after an impact review; rerun affected tests when
code or fixture bytes change. Generic wire/export tests belong in Sophia,
Hagia policy joins in Hagia, and their runner in external integration tooling.
The eighteen-case `t249-repaint-02` run is the regression baseline, not proof of
the missing credit and identity joins.

The gate has these measurable exits:

| Obligation | Required proof |
| --- | --- |
| Request lifetime | Partial submission has no effect; accepted replay cannot repeat an effect; cancellation preserves already committed work. Exercise both reply/flush orderings and bounded blocked-read cleanup through the shared core and the WM export where its semantics differ. |
| Record and snapshot custody | Malformed or truncated records never reach semantic delivery. Opened snapshots retain generation-pinned bytes and immutable metadata. Credit refusal spends no snapshot identity or partial event; one driver phase owner issues receive permits. Map the existing codec, atomic-cycle, snapshot and driver controls before adding tests. |
| Capacity and progress | Requests, reply bytes, staging, journal/results and acknowledgements remain bounded. A peer withholding reads or ACKs cannot make Session's local revocation or swallowed-release handling wait for credit; overflow or deadline failure is bounded and fails closed. Require a production Session join with the credit genuinely exhausted, not only a supplied receipt or a source assertion. |
| Reconnect and identity | New epochs reject retained old handles, transactions and presentation actions. Reuse a surface's numeric index with a new generation and prove old input/action identity cannot target the replacement. Correlate the first answer or refusal; a timeout or later disconnect cannot stand in for it. |
| Regression and evidence | Run affected core/export checks and all eighteen baseline Hagia cases on the final paired candidate. New behavioral assertions require discriminating controls with recorded first failures. Preserve signed pins, manifests, bounded jobs, source restoration and teardown health; no physical or performance claim follows. |

The [October 10 readiness evidence](../investigations/5rzn1zue-wm-qualification-after-source-retirement-and-attended-output-recovery.md#t323-shared-owner-evidence-reconciliation)
satisfies this exit at Sophia `a8c5fdf29`, Hagia `b4d5702` and runner `6592846`:
the isolated generic gate is bound to the signed source, the ACK-credit join
and reused-surface control discriminate, all nineteen paired cases pass, and
the opt-in SDK export tests pass. Shared wire flush ordering and reply-byte
bounds remain qualified at their common owner; the Session join specifically
exhausts journal record credit. Withholding reads reaching that same journal
bound is source inference, not a second executed Session capacity claim.
The detailed record retains the supplied facts and all remaining t249 limits.

9P flush, fid clunk, policy cancellation and grant revocation retain their
separate contracts. A wire reply is not semantic settlement. Test protocol
invariants once at the shared owner, then test each role-specific connection;
do not multiply equivalent wire tests across every WM capability. A simulated
device completion may replace an external fact, but must not replace the
production owner whose behavior is being qualified.

On completion, t323 releases t254/t314/t315 from the broad t249 dependency.
It also permits t317 after t133. The approved foundation sequence is t133
admission review, t275 recipe design, t142 confined-group proof, t317 attach
identity, then t318 namespace composition. t317/t318 are promoted with those
dependencies; existing custody checks stay until replacement controls pass.
t319 remains gated by t315/t318 and its capture acceptance; neither input
driving nor a native 9P application frontend is admitted by this split.

Return to t249 after t318's exit, including its t317 and t142 prerequisites,
is validated on a signed candidate and the affected Hagia regression passes.
Do not wait for t255: it depends on t250, which still depends on full t249.
Complete remaining WM joins in groups: backend admission/presentation and
launch; output lifecycle; input/capture/reload. The
[coverage reconciliation](../investigations/5rzn1zue-wm-qualification-after-source-retirement-and-attended-output-recovery.md#fourteen-case-coverage-reconciliation-2026-10-10)
and its dated successors retain every requirement. Software-Present admission,
the native service tail and automatic repaint scheduling remain t249 gaps.

Before any latency campaign, review complete offered/admitted/replaced/settled
accounting and a same-workload comparator. The t249 budgets, failed historical
campaign and whole-release rollback remain unchanged. An unavailable valid
comparator leaves qualification open; it is not permission to replace the
relative gate with a transport microbenchmark. Final closure requires the
full coverage matrix, inspection/export controls, signed isolated gates and
reproducible measurements, followed separately by t250 physical acceptance.

## t314

Serve the metadata broker files export on the core from the designed
[broker file contract](../../sophia-broker-files.md). The protected broker
process is the export's single admitted client, with its own admission and
bounded custody as the
[custody decision](../decisions/xa78u03g-keep-broker-and-portal-file-authority-and-custody-separate.md)
requires. Exit: the broker reaches every production path it reaches today
through files alone; the legacy broker socket has no production caller; a
compiled negative control proves a foreign connection cannot attach to the
export; latency, CPU and copied bytes are measured against the current
envelope for the same descriptor workload before the socket is removed under
t255.

### Result, November 19

Niltempus closed t314 as measured on November 19. Production already reached
the broker through files alone: `LiveMetadataBroker` starts
`metadata-broker-files-serve` whenever a WM process is configured and drives
`BrokerFileDriver` (`live_session/run.rs`, `metadata_broker.rs` at
`d7f77e54d`). There is no restart path to either transport; a broker exit
ends the Session's broker. The legacy socket's remaining callers are
diagnostic: the `metadata-broker-transport-smoke` CLI command and its
`metadata-broker-serve` server, and the cost harness baseline. The compiled
negative controls are `foreign_process_is_rejected_before_attach` and
`missing_protection_role_is_rejected` in
`sophia-runtime/tests/broker_service.rs`.

The comparison ran once on crunch from the clean pin `d7f77e54d` with the
existing harness: four ABBA positions, labels of 0, 16 and 120 bytes, 1,000
updates each, untraced inside a coordinated quiet window, then 1- and
10-update traces outside it. Evidence is
`~/.local/state/sophia/broker-cost/t314-cost-claude-01` (seal `d2dabce8`,
70 entries); Codex recounted all 24 rows from the raw inputs. Ranges are the
two positions per transport, in microseconds per update:

| transport | label | median latency | CPU | peer socket bytes read/written | socket calls |
|---|---:|---:|---:|---:|---:|
| legacy | 0 | 7.9–8.0 | 8.2–9.5 | 56/91 | 3 |
| legacy | 16 | 6.7–7.6 | 9.8–10.0 | 74/109 | 3 |
| legacy | 120 | 7.6–8.1 | 10.1–11.1 | 178/213 | 3 |
| files | 0 | 57.2–65.2 | 74.0–80.0 | 367/698 | about 34 |
| files | 16 | 49.3–64.9 | 71.8–79.7 | 367/698 | about 34 |
| files | 120 | 57.1–58.6 | 71.3–79.2 | 367/698 | about 34 |

The files path took more CPU and had higher median latency at every label
size. Copied bytes come from a separate diagnostic build
(`t314/copy-accounting`, `672add249`) that counts logical copies at 13
inventoried sites: owner exact, peer estimated from two process lifetimes.
Its per-update subtotals are 147, 279 and 1,111 bytes for legacy (including
the harness's own request clone of 0, 16 and 120 bytes) and 248, 312 and 728
for files. The files owner's journal staging append and the SDK's copies in
the files peer are outside the inventory, so the subtotals support no
files-minus-legacy copy comparison. The run is a single-host diagnostic with
qualification false.

The legacy socket, its smoke command, the harness baseline and the broker IPC
codecs stay in place. Their removal, and whether this cost needs work first,
is t255's decision.

## t315

On 2026-10-10 niltempus selected the portal-files and live X clipboard join
ahead of t142's attended gate, after preparation exposed the missing Session
coordinator. The t142 exit is unchanged. This selection does not by itself
approve a new requester admission mode or clipboard policy; niltempus separately
approved those in the [accepted scoped amendment](../decisions/88uev9ix-admit-the-in-process-x-portal-requester-by-session-channel-custody.md).

Serve the portal files export on the core from the designed
[portal file contract](../../sophia-portal-files.md) with the bind executor
model. The portal decision owner serves request, grant and revocation over
files and never executes. Execution belongs to the recipient's frontend: a 9P
recipient receives a bind of one object into its tree for the grant's
lifetime and its open fid answers ESTALE after revocation; an X recipient
receives a translation in the X authority. Exit: no request record carries a
payload, descriptor, raw object ID or unbounded string; denied, stale, foreign
and revoked requests fail closed with compiled controls; a grant dies with
source generation, deadline, disconnect, lock or broker restart. Prove the
generic bind/revoke seam with a device-free recipient and preserve every
currently implemented X clipboard/PRIMARY executor outcome through the new
files path. No legacy production behavior may disappear during migration.

This is the portal foundation. It does not require clipboard text through a
future 9P application frontend. t319 supplies the first real new 9P transfer;
t046 owns later clipboard and other executor gaps, with explicit end-to-end
proof for each recipient path as that frontend becomes available. t255 may
retire the old envelope only after all its existing production callers have
accepted replacements, regardless of this split.

The [signed foundation result and exit reconciliation](../investigations/rd9nia0s-several-x-listeners-and-confined-application-launch-validation.md#x-failure-migration-and-t315-reconciliation)
bind the scoped implementation and controls to `a10b61339`. Installation,
t142 attended acceptance, the t319 recipient and t255 retirement remain separate.

## t316

Rebuild the `sophia-9p-authority` scaffold as an export on the core. Delete
its decode and encode modules, which duplicate `crates/sophia-9p/src/wire.rs`,
remove the FUSE service claim from its crate header, and make it attach
through the `Export` trait with an admission-derived root, targeting the
protocol authority contract named under t321. Exit: the crate
builds with no protocol codec of its own; its tree is served by the core in a
device-free test; the
[application frontend design](../../sophia-9p-authority.md) drops the FUSE
and separate-codec text; no application API, content format or input
contract is added.

### Result, November 30

The scaffold at `8d63ea20f` serves an empty, read-only directory through
the core's `Export` trait. It removes the crate-local wire codec and the
window, content and input sketch. Only the scaffold's former smoke test
used that sketch.

The owner supplies a trusted `ClientAdmissionContext` for a specific
connection. Client claims in Tattach cannot select a different root.
During review, the socketpair test showed that revocation also forgot
the transport's identity. The correction at `ff929a1b7` keeps that identity
until disconnect. Revocation denies future attaches and operations on
existing fids. Renewing the same admission gets a fresh epoch. Rebinding
the transport to a different client or namespace is refused.

The device-free `served_root` tests exercise those cases through the
core's Unix server. The focused core and export suites passed with all
features enabled. The default offline workspace suite passed on the merge
tree. Receipts are under `~/.local/state/sophia/t316/`.
The application API, content format, input contract and Session listener
remain outside this scaffold.

## t321

Name the protocol authority contract once. The records the session exchanges
with the X authority today are the contract under X names: observed
transaction batches and CPU buffer updates, allocation preferences and
metadata candidates, routed input with its origin, output update and
presentation outcomes, pointer grab anchors and responses, dma-buf import
formats, service commands and the injection policy. Move and rename them into
`sophia-protocol` as protocol-neutral records, make the X authority their
first implementor with no behavior change, and make the rebuilt application
authority under t316 target them. Exit: the session's run loop names no
X-specific type for any of these exchanges; every existing X gate passes
unchanged, including the all-profile gate; the application frontend document
describes the contract as the single seam into Engine; no trait is added and
no third-party path is opened in process.

### Progress, November 30

The changes through `2b26a6b35` on master move the listed records into
`sophia_protocol::authority` and makes the X authority import them. The
Session's run loop now holds the frontend through concrete handles for service
commands, client control, routed input, raster demand, explicit pointer grabs,
the present clock and presentation outcomes; the X routers, bridge and
recovery ledger stay in `sophia-x-authority`. The
[application frontend document](../../sophia-9p-authority.md#the-authority-contract)
describes the contract. No trait was added.

The native-input profile passed 40 of 40 cases and XTEST passed 44 of 44.
XTS5 selected-core met all 99 manifested expectations (76 passed and 23
declared) against checkout `6cf94400`. x11bench was not supplied. The
default offline workspace tests also passed on the reviewed head. Gate
outputs are in `.artifacts/x11-profile-2b26a6b3-xts-t321/`. Per-slice
receipts in `~/.local/state/sophia/t321/` retain the earlier display
collision and the byte-count assertion that sampled before ring cutover.

On December 1 the injection answers
moved to `sophia_protocol::authority`: `InjectionAccepted`,
`InjectionIssueRefusal` and `InjectionRefusal`, used by the X injector, the
XTEST connection path and both Session policies. The injector and policy
traits stay X-local, each policy installing itself from an X adapter module.
No grant identity moved because none exists: the X policy decides from
`ClientAdmissionContext`, which is not an injection grant. The grant record
of the [accepted t320 design](#t320) is an obligation of that design's
separately authorized implementation, where it first has a consumer.

The routed key record carries the original evdev event. On December 1
the live Session owner's X frontend gained two private adapters.
`FrontendKeyMapper` delegates the delivery range check and supplies the X
keycode and pre-transition modifier state to the physical text proof.
`FrontendKeyRepeat` reads the repeat flag used for cancellation and arming
from the owner's startup keymap. A seat reset restores the mapper's
configured locks and keeps the compiled repeat table. Each application
authority owns its keymap. The 9P encoding belongs with its routed-input
design and t111.

Review of `cd314db77` verified the keymap clause. The existing range and
ledger checks, forced releases, proof ordering and routed payload all
remain in their original call paths. The repository check passed with
devices hidden, along with 1,792 focused Session tests and 6,670
default-feature workspace tests. Native input passed 40/40,
XTEST 44/44, XTS5 selected-core met all 99 expectations (76 passed,
23 declared), and x11bench passed 60/60. The complete report is in
`.artifacts/x11-profile-cd314db7-t321k-complete/report.json`; the
integration receipts are in `~/.local/state/sophia/t321k/review-cd314db77/`.

X bootstrap (frontend configuration, the route broker,
admission and render-device providers, setup errors) and the private input
service remain X-named by intent. Two wire-level items also remain: the
Present wire timing counters printed in the service log, and the diagnostics
downcast that labels two X route errors.

## t317

The [foundation checkpoint](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#reproducible-foundation-checkpoint)
pins the SDK primitives and validates the core, Factotum, launch custody and
Session afid owners. Later checkpoints in that investigation extend it; the
foundation alone does not satisfy the exit below.

The [worker custody join](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#worker-launch-custody)
now carries current launch authority across threads with local revocation and
kernel exit checks. The [normal lock-provider join](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#normal-lock-provider-owner-and-protected-spawn)
uses it through actual afid dispatch, protected spawn and replacement after
Factotum loss. Later evidence qualifies the minimum Bubblewrap version and
[revocation between upload fragments](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#revocation-between-upload-fragments).
The [independent Rust client join](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#independent-rust-launch-client)
also covers protected authentication and reauthentication through the shipped
lock service. The [admission-context join](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#immutable-admission-context-and-retained-authority)
now derives the lock transport's immutable context from verified identity,
live launch custody and Session's namespace registry, preserving it across
Tversion and enforcing namespace/admission revocation on upload fragments.
The [output transport join](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#protected-output-transport-authentication)
qualifies protected Rust SDK authentication, reauthentication and revocation
through the output service. The [normal output owner](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#normal-output-owner-admission)
now registers and asynchronously launches its authenticated peer, preserving
that peer across WM restarts. The [C output proof migration](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#authenticated-c-output-proof)
now authenticates through that owner and continues on the admitted root;
its native effects remain supplied rather than physical acceptance.
The [normal WM owner](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#normal-wm-owner-admission)
now authenticates initial and replacement launches through the same coordinator,
including control restart and launch-spec replacement; its generic protected
peer does not qualify a deployed WM's SDK migration.
The [C WM handoff](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#authenticated-c-wm-session-handoff)
now continues on the authenticated root and qualifies projection recovery and
control-requested replacement settlement through the normal owner. Deployed
WM/Nim migration is now covered by the separate
[deployed Nim checkpoint](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#deployed-nim-wm-authentication):
real Hagia authenticates initial launch and a fresh supervised restart, with
empty-scene commits and a wrong-claim control. Its occupied, changed-profile and
physical acceptance boundaries remain explicit.
The [descriptor client join](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#independent-descriptor-client-authentication)
and [component client joins](../investigations/etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md#independent-component-client-authentication)
now extend the generic C and Rust SDK owner tests to independent descriptor,
bar, launcher and dock clients across launch generations. Their authentication
evidence does not claim rendered content or physical acceptance. The
[final exit reconciliation](../milestones/k4f1hsl4-authenticated-launch-admission-meets-the-t317-exit.md)
records contract/threat-model reconciliation, SDK alignment, the combined-tree
gate and client integration. The result establishes the original admission
exit below; it is not a live installation or physical acceptance.

Implement the approved [t133 local authentication handoff](esnqxpqw-pidfd-and-namespace-admission-optimizations.md#local-authentication-design-and-t317-handoff-2026-10-10),
including Session's launch-channel relay, Factotum's correlated verdict,
immutable transport identity across Tversion and the bounded negative controls.
Retain the expected-peer accept filter as an availability defense until a
reserved handoff has equivalent controls; removing a hard SO_PEERPIDFD
dependency does not authorize anonymous custody-role admission.

Prove identity at attach. The core accepts an afid, runs the factotum
conversation, and the admission policy derives the `ClientAdmissionContext`
from that identity together with the supervisor's launch custody record for a
child it spawned. The first successful attach fixes the principal and
namespace; later attaches must prove that same identity and cannot widen its
admission or rebase retained fids. Different identities use separate connections.
Peer checks become optional only after equivalent admission and custody
controls pass. X11 admission is unchanged. Exit: an attach without a valid afid on a
role that requires one is refused; a forged uname confers nothing; an attach
for a second identity is refused without changing existing fids; a client
the supervisor did not launch cannot acquire custody; lock-file admission no
longer hard-requires `SO_PEERPIDFD`; the admission threat model in the
[admission investigation](../investigations/1pv291te-namespace-and-client-admission-security-gaps.md)
is reconciled with the result. Depends on t133 and t323.

## t318

Implement the namespace recipe and composition layer: a per-identity socket
directory with a discovery file, derived from the admission context and role
grants, with role trees staying one per endpoint and binds landing in the
granting role's tree, following t275's approved
[recipe contract](../../namespaces-and-portals.md#namespace-recipe-contract-target)
and [source review](../investigations/kcfh2hdg-adopting-the-plan-9-namespace-model-in-sophia.md#t275-recipe-design-result-2026-10-10).
The recipe is declarative and sealed at attach; clients cannot rebind their
own view. Exit: two private clients with overlapping names see different
trees; an explicitly shared service has one identity in both; a rebound
service changes the view without changing retained handles' authority; a
revoked transfer makes its fid answer ESTALE; visibility, service identity
and permission are recorded as three separate results; the shared and
confined session profiles are expressed as two recipes, and the shipped
observer recipe for agents and operator tools binds only status, inspection
and capture grants, with input injection absent. Operator and driver recipes
do not inherit observer grants; deliberate composition is explicit policy.
Depends on t275, t142 and t317.

### Recipe implementation acceptance

The [t318 completion record](../milestones/svvl4q6o-namespace-recipes-preserve-authority-across-view-and-output-replacement.md)
reconciles the exit below with the signed implementation, independent SDK
joins, discriminating controls, final repository gate and installed launch
observation. Supplied output records qualify the common generation fence;
renderer capture and physical output return remain separate gates.

The [implementation investigation](../investigations/w1gyz791-namespace-views-retain-service-identity-across-publication-and-revocation.md)
records the compiler, discovery and publication foundation separately from the
remaining authenticated Session and application-launch integration. The approved
developer launch accepts any executable under explicitly authorized recipe
policy. Normal registered and scanned desktop applications select that policy
automatically; recipe metadata requests authority but cannot grant it.

Keep one policy recipe with naming instructions, portal participation and
optional host policy. The compiler accepts only approved references/scopes;
the admission/export owners enforce authority. Materialize a complete view
privately and publish it atomically, with no partial endpoint exposure. Finalize
the configuration adapter and versioned discovery filename/serialization/SDK
reader against the contract's required fields before exposing the interface.
These are t318 implementation artifacts, not existing protocol support.

| Scenario | Required observation and discriminating control |
| --- | --- |
| Private views with equal names | Different contexts/resources despite equal paths; exact foreign admission refused. Remove the admission-scope check to discriminate. |
| Shared service and aliases | Same export identity/generation, independent grants; distinct alias names remain visible. A bind cannot add a grant. Bypass scope validation and require a named refusal test to fail. |
| A-to-B rebind | New view names existing B without inventing B's generation. An earlier alias and retained A fid still name A. Replace captured references with late path lookup to discriminate. |
| Admission/view replacement | Old connections keep the old view; new authenticated connections get the candidate view. Authority reduction revokes affected old grants even if publication fails; no automatic revival. |
| Directory composition | `-a`/`-b` produce deterministic member order, identical colliding leaves deduplicate, different scopes/references or node kinds refuse. Reject flags on leaves and mount; permission denial cannot fall through. |
| Invalid input and bounds | Unknown syntax, missing sources, parent-leaf conflicts, root escape, include escape/cycles/changes and every documented limit refuse before publication. Boundary values pass; one over fails. A failed candidate leaves old naming intact. |
| Publication failure | Inject failure while materializing endpoints/discovery; expose no partial view, clean candidate resources, preserve the old naming snapshot. Revocations already applied remain effective. |
| Parent/child and forwarded stream | Fresh connections independently authenticate against selected policy; an inherited stream retains its existing identity and loses authority when revoked. Reuse t317 custody controls; supplied admissions are compiler evidence only. |
| Revoked transfer | Retained and waiting reads refuse after revoke/expiry/disconnect while an unrelated grant progresses; release resources once. Omit the final delivery check to discriminate. A generic bounded object qualifies t318; renderer capture remains t319. |
| Generation-bound target | Reused numeric output identity cannot retarget an old grant. Remove generation comparison to discriminate; physical return remains a separate acceptance gate. |
| Observer and launcher | Status/inspection and scoped capture requests imply no approval, administration, clipboard or injection authority. An allowed developer launch succeeds; requesting an unauthorized role refuses. |
| Host reach and required confinement | Reference t142's executed trusted/other-group path and descriptor exclusion proof. An unavailable required containment driver refuses launch; no shared-host fallback. |

Record visibility, service identity and permission separately. Use pure compiler
tests for construction and generic independent SDK/socket peers for actual
attach/export/retained-fid behavior. Bind results to the candidate and run the
isolated repository gate. Supplied objects or verifier results cannot qualify
authentication, renderer pixels or physical containment. t315/t319 own capture
lock cancellation and bytes; reuse their evidence only after an impact review.

The first developer delivery also needs an authorized launch command for an
independent executable and a policy-approved recipe. Its authority comes from
trusted configuration or an already-admitted administrative path (t254), never
from a caller's requested role or same UID. Prove an allowed developer launch
and refusal of an unauthorized role escalation. Publish the SDK adoption steps
and a generic example; third-party WM, shell and desktop code remains outside
Sophia. This is the initial observer/operator bootstrap used by t319, not the
final authentication model for all applications; t324 owns the local follow-on.

The [monitor continuity contract](cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md#persistent-services-and-replaceable-display-attachments)
adds a lifetime control: a display's replacement generation cannot silently
retarget an existing output-bound handle. Role connection identity and physical
generation are independent. Pinned read-only inspection bytes may remain
historical; operations requiring a live output must reject stale identity.

## t319

The [acceptance audit](../investigations/hok3zvgt-deliver-the-admitted-observer-output-status-and-capture-path.md#acceptance-evidence-audit-2026-10-14)
records the delivered output-only capture bind and bounded status view, with
physical pixel, lock, KVM and mirror results, measured costs and deterministic
race coverage. The installed release is `niltempus-eb8be6b503fa8bca3815`
(Sophia `a29663a06`, integration `6aa4dda`). Physical observations and their
limits are recorded separately from deterministic checks. Later t046 portal
executors and DMA-BUF recording are outside this delivery.

The first CLI uses t318's authorized launch path. Starting it directly from an
unadmitted shell does not create grants or bypass authentication.

Deliver capture as the first portal bind, carved from
[t046](queue-16-portals-and-confined-applications.md#t046). An output-only
grant binds a frame record, carrying dimensions, format, output identity and
presentation generation, and a frame file of bounded bytes into the
requester's tree. The frame comes from an immutable renderer-owned snapshot
at the [renderer import boundary](../../renderer-import-boundary.md), the
same primitive an accelerated same-namespace GetImage would use. Exit: a
small CLI reads one image and its generation under one grant; capture is
refused while the session is locked and none in flight completes after the
lock is applied; the fid answers ESTALE after revocation; bytes already
delivered cannot be recalled; known pixels match
on a CPU client and an accelerated client; no XTEST admission is implied; the
dma-buf form stays with the recording kind on a separate descriptor channel.
Depends on t315 and t318, including t318's admission and group prerequisites,
and on the bounded availability/status slice of t257 described above.

Loss or replacement of a captured output invalidates its generation-bound grant;
retained bytes do not become a capture of the replacement. Prove the old fid's
stale/revoked result and a new grant's independent identity. The t257 status view
must distinguish current availability from the last presented topology, with
bounded recovery stage, owner/presentation generations, retry time and failure
identity. Output protocol revision 1 cannot carry an empty head set, so do not
use an invalid topology record as this availability signal. These additions
do not reopen the accepted t306 physical gate.

## t320

Design the 9P-side input injection contract, the driver tier's mechanism for
9P applications and the equivalent of admitted XTEST for X clients. An
admitted window's input file is served by the application authority and bound
into a driver's tree by its grant; the application never sees the file and
cannot tell injected input from physical input except through the journal.
Injected events enter Engine's routing at the same seam as admitted XTEST
injection in `crates/sophia-x-authority/src/x11_socket/connection/xtest.rs`,
so target resolution against presented state, bounded capture, cancellation,
the lock refusal and revocation epochs from the
[target-resolved input contract](../../target-resolved-input.md) apply
unchanged. The design must settle: the record format and its relationship to
the application authority's routed-input encoding; provenance marking so the
journal and policy distinguish injected from physical input; the single
namespace a driver grant may address; backpressure, deadlines and the slow
writer; refusal while locked with nothing in flight completing after the
lock; and how the X-side XTEST admission and the 9P-side file share one
admission so a namespace has one injection permission regardless of its
clients' protocols. Exit: a reviewed design recorded in the
[application frontend document](../../sophia-9p-authority.md) as labeled
target text, an amendment to the one-core decision naming the chosen seam,
a device-free test list covering accept, refuse, revoke, lock and provenance,
and no implementation. This precedes any application API under t316's
successor work.

The Kitty keyboard comparison must account for press, repeat and release,
modifier state and held keys during focus replacement, cancellation and lock.
Document how these cases relate to routed input without confusing physical key
events with text commits. Reuse t111's text boundary when available; neither
task imports terminal encoding or authorizes additional injection rights.

### Design accepted, December 1

niltempus accepted the [injection decision](../decisions/0rtfm04h-injected-input-for-9p-applications-enters-the-routed-synthetic-ingress.md)
at reviewed revision `af7a1dc6b`. Injected records enter the routed synthetic
input path used by XTEST. The application authority checks the target at
commit. Holds affect only the target window, including physical input delivered
to that window. XTEST and 9P share a Session policy switch and require separate
grants.

The [target text](../../sophia-9p-authority.md#injected-input-target)
specifies the file and result lifecycle and lists 39 planned device-free
tests. This completes t320's design exit. [t321](#t321) covered the shared
authority records. [t364](#t364) takes up the driver implementation.

## t364

The [private trial evidence](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md) records the current implementation and limits.

### Critical path to agentic development and release

On 2026-12-24 niltempus separated the software exit from release
acceptance. The t364 exit covers disposable development, local consent
and revocation, scripted remote regressions and the guest seat checks.
[t387](#t387) owns the outstanding physical parts of steps 5 and 7.
[t381](#t381) owns interactive remote acceptance in step 6.
Leave interactive remote access disabled until t381 passes.
Software completion gives no installation or promotion approval.

The [release candidate on crunch](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#release-candidate-on-crunch-2026-12-22)
qualifies steps 1–4 for disposable development on the supported targets.
The [current development kit](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#disposable-development-update-on-crunch-2026-12-23)
adds bounded inspection waits and checks two-window picture reads.
The [earlier physical login](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#one-command-login-on-crunch-2026-12-23)
recorded an indicator and one command. The owner saw focus move at
logout. The [quiet-window fix](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#quiet-window-focus-on-crunch-2026-12-23)
now draws focus and placement changes without waiting for client
damage. The [supervised withdrawal check](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#supervised-withdrawal-on-crunch-2026-12-23)
requires fresh approval on restart.

The [signed candidate](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#signed-candidate-on-crunch-2026-12-23)
at `b0e3b7078` passed the 116 software checks for independent rights,
clients, locked sessions and enrollment. The
[attended login](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#attended-withdrawal-on-the-signed-candidate-2026-12-23)
on that build confirmed idle Pause. In the
[active check](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#active-withdrawal-on-crunch-2026-12-23)
on `500409634` the owner saw the indicator on both displays before
focus moved from right to left. Withdrawal preceded grant end. Both
logins returned to the ordinary greeter. Leave both entries spent.

The [revocation candidate](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#revocation-and-release-checks-on-crunch-2026-12-23)
at `fa5fd6ed5` passed the full check and all 116 matrix cases across
two runs. The first run failed enrollment setup. Only that group ran
again. The [seat and terminal candidate](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#seat-and-terminal-checks-on-crunch-2026-12-23)
at `29dd898c5` passed the virtual seat and VT checks but failed
the remote activity check during device loss. The
[observed loss candidate](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#observed-loss-on-crunch-2026-12-23)
at `3c6fb213f` passed all three guest suites with the host confirming
active scanout before removal. The earlier failure remains unexplained.
After the workspace gate failed at `c_indeterminate_send`, the
[X11 retention candidate](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#x11-retention-on-crunch-2026-12-23)
at `b0c3f4dd3` passed the full workspace check, remote and seat suites
and managed VT return. The activity line disappeared before the host
authorized the forced switch. The earlier activity
failures remain unexplained. The [repaint candidate](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#locked-frame-repaint-on-crunch-2026-12-24)
at `dea4c444b` passed the workspace gate, guest suites, installed-kit
regressions, relay, contracts, 116 matrix cases and four pinned checks.
The [window trial](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#window-trial-on-crunch-2026-12-24)
at `e9b3109a0` passed the workspace gate and both guest topologies.
Keep that evidence tied to the one-projection trial. Hardware
acceptance remains open under [t387](#t387).

The [private login](../../sophia-operator-security.md#private-remote-login)
and its [guest checks](../../validation.md#private-remote-login-in-qemu)
cover the dedicated terminal prompt with guest answers, a frames-only
dependent, loss, lease timing, revocation and local takeover on one virtual
output.
Attaching a second output ended access. The
[managed VT switch](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#remote-access-and-vt-return-2026-12-23)
returned to the lock. Forced removal closed access and interrupted
the login. Keep recovery open. The
[ordinary desktop](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#ordinary-login-on-crunch-2026-12-23)
started on both heads on crunch. It excludes the private entry.
Keep remote access disabled.
It still needs an approved account and verification policy, physical
privacy checks and recovery on the release hardware.

1. **Freeze disposable compatibility.** Use the working X11 and native
   targets in the [trial evidence](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#initial-x11-backgrounds-on-crunch-2026-12-22).
   Track [early drawing, late children and WM resize](../investigations/id869143-x11-drawable-readback-and-an-operator-capture-path.md#window-lifecycle)
   separately. Reopen compatibility work here only when it blocks a
   supported development task or compromises the target or grant.
2. **Common client.** Keep one running application through repeated
   inspection, choice of input and optional capture. Cover discovery,
   approved launch and commands, window selection, typing, clicks,
   drags, scrolling and clipboard operations. Keep each privilege
   independent, including screenshots, frame streams and the two
   clipboard directions. Close old streams before renewal, require a
   fresh proof and approval of the exact scope with a visible indicator.
   Check the target at commit. Stop on loss, replacement, expiry or
   refusal without replaying a write. Distinguish submission, delivery
   and the effect in the application.
3. **Independent enrollment.** Confine Codex and Claude separately.
   Retain their locally approved identities under protected custody.
   Revoke either independently. Across Session restart retain enrollment
   only and require fresh admission. A shell or vendor account grants
   no authority.
4. **Use the desktop for development.** Each client diagnoses a real
   application defect, verifies the effect of a fix and leaves the
   desktop clean. Build and edit outside the desktop grant. Record
   reproducible redacted evidence. A deferred X11 case may supply
   the workload without making general X11 coverage a condition.
5. **Personal desktop.** Qualify the opt-in post-PAM supervisor with
   the existing entry, startup failure and rollback. Require individual
   standing consent while unlocked, approval for elevation, withdrawal
   and a restart check. On the seat verify every indicator, takeover,
   Pause, lock, cleanup of held input and cancellation of pending work.
   Verify hotplug, mirrors, multi-output input, suspend, resume and
   Session replacement without disclosure, stale authority or replay.
6. **Remote operation.** [t381](#t381) requires fresh human verification,
   locked physical outputs and an offscreen view. Check dependent agents,
   disconnect, expiry, relock and local takeover.
7. **Release acceptance.** Run the [admission matrix](../../sophia-operator-security.md#acceptance-checks)
   and automation exit below on one release candidate with vendor
   services unreachable. Keep independent C and Rust evidence. Run
   available 9P checks first and group human-only observations on the
   physical seat. Document supported configurations, limits, rollback
   and evidence against the tested revision. Complete the ledger row
   only when the required observations pass.

Use a focused regression for each defect and check the affected path
after a fix. Run the repository gate at integration milestones. Reuse
unaffected evidence and reserve full SDK matrices for protocol changes
and release acceptance. Label installed, simulated and physical results
separately.

#### One attended Assistant check

**Completed in sessions 55 and 61.** This procedure explains those
records. Do not use it as setup for another physical check. The single
focus command cannot hold application input. Use the [remaining
observations](#remaining-release-acceptance) to plan new work.

Limit this part of step 5 to one build, one disposable physical login
and five minutes from login. Get the owner's explicit go-ahead at
the time of the check. Stop at the first mismatch. No retries, keyboard
swaps or live debugging.

**Before the login**, the agents check the available 9P commands and
grants and run the [attended build checks](../../sophia-operator-security.md#attended-focus-check).
Require a fresh registration, a selected keyboard with F9, F12 and
Pause, a one-use login with a tested return to the stock greeter and
an independent administrator recovery terminal. Verify the packaged
profile starts two inert windows on the same output. Do not reuse a
spent kit or its startup script. Skip the login unless the agents can
check request receipt, the review outcome, coverage and grant state
independently of what the owner sees.

Follow the [read-only guide](../../../tools/assistant_login/guide.py)
on this Session's status file with `--heads 2`. Require `Ready`. Keep
the pointer still throughout. On **each** request hold plain F9 until
`Release F9 now` or two seconds, whichever comes first. The guide requires
both heads to present the review within five seconds of `Requested`.
Stop if a review is missing five seconds after release.

1. **Enroll.** Start with focus on the right. Request once. Only if both
   displays show the expected Assistant, inspection and `focus-column-prev`
   with standing consent, hold F12 for two seconds and release.
2. **Invoke.** Require `Enrolled` and focus still on the right. Request
   once more. Require the indicator on both screens before focus moves
   left exactly once. Check `IndicatorPresented heads=2`, `Granted`
   and `CommandReceived` in order.
3. **Withdraw.** After `GrantEnded`, wait for the guide's prompt and
   press Pause once. The guide allows 16 seconds from observing
   `GrantEnded` to `Withdrawn`. Make no further request. The profile's
   one-command limit would also reject a second invocation.

**Exit on success, failure or timeout.** Log out with Ctrl+Alt+Delete.
If that fails, use Ctrl+Alt+Backspace on one keyboard. The last resort
on crunch is for the administrator to run `sudo sv term greetd` from
the recovery terminal. Check for the stock run script and daemon, an
idle greeter on tty7 and no trial manager or Session. Leave an
interrupted registration disabled. Follow [desktop retirement](../../sophia-operator-security.md#desktop-retirement)
with the original installation and state identities before replacing it.

Check the same record with `--finished` for `Withdrawn` then `End`.
Ask the owner once afterwards whether the indicator preceded the move
on both displays, focus moved left once and they pressed Pause after
the grant ended. Record the build, last confirmed stage, answers and
greeter result. Missing evidence leaves that observation open. Do not
record keystrokes or desktop content.

For the separate **active takeover** check use a fresh kit with
`--hold-for-pause` on the package and the guide. Keep the same one-login
limit, enrollment and single command. Replace step 3 with a single Pause
after the move while the indicator remains visible on both screens.
Require `CommandReceived`, `Withdrawn`, `GrantEnded` and `End` in that
order. The idle sequence cannot pass this check. Keep the owner's
observations of the indicator and focus separate from the status file.

#### Remote entry before seat acceptance

The [protected launcher](../../sophia-operator-security.md#protected-relay-process)
uses a separate service account for one connection. It supplies the
device and host pins from a local registration. Keep the
host key outside Session and separate from ordinary SSH login. The
[disposable relay](../../sophia-operator-security.md#disposable-ssh-transport)
contains public test keys and cannot fill that role.

Use the [transport report](../../sophia-operator-security.md#remote-relay)
and a dedicated verifier for the real account. Both ends now require
a bound response. The [terminal prompt](../../sophia-operator-security.md#protected-relay-process)
uses the device account’s dedicated terminal. Only the guest supplies
synthetic answers there. Require
fresh human verification before serving any stream. A
separate locked owner must observe the native cover and local input
before it serves each offscreen turn. Keep ordinary desktop grants
closed while locked. Prove disconnect, verifier loss and local
takeover in isolation before scheduling the physical privacy check.

#### Remaining release acceptance

##### t387

On 2026-12-24 the owner stopped special tty8 visits and chose
agent-assisted observation during ordinary desktop use. The ordinary
login refuses the disposable window grant. Qualify a personal grant
after [t388](#t388) establishes its design. Until then, leave the
grant-dependent checks open. Never supply owner approval by automation.

An agent may close a hardware check with captured results from the real
machine when they demonstrate the required behavior. Injected events
only establish software behavior. Group physical keyboard, pointer,
cable and display checks with human judgements in one short release
checklist. Retain only bounded, redacted outcomes.

Discover the available 9P grants first. Observe events as they happen.
Record only fixed outcome names. Do not disrupt the personal login to
provoke a result. Leave unobserved recovery cases open. Keep one record
of the release revision, identity, scope, target and observed effect
without recording typed text, credentials or screenshots.

| Check | Software evidence | Physical result or remaining observation |
| --- | --- | --- |
| Enrollment, standing consent and one focus command | Session must wait for indicator coverage on every head. Standing consent excludes broader access. | Passed in session 61. The owner saw the indicator on both screens before focus moved from right to left. |
| Idle Pause | The supervised restart requires new approval after withdrawal. Without F12 the review expires. | Confirmed in session 55. The owner pressed Pause after focus moved and before logout. Session recorded withdrawal after the grant ended. |
| Active Pause | The short client fails the held-grant check. | Passed in session 61. One command, then withdrawal before grant end, logout and stock greeter recovery. |
| Local interruption and lock | The [diskless seat check](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#native-held-input-on-crunch-2026-12-23) distinguishes motion and lock from expiry. [X11 checks with both SDKs](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#held-input-during-interruption-on-crunch-2026-12-23) confirmed release before the deadline and during lock, with no replay. | Verify local interruption and lock with no held input, pending action or replay. |
| Emergency chord, terminal restoration and restart | Guest emergency exit restored tty7. Interrupted startup restored the terminal and blocked reuse. Seven isolated startup cases restored the original greeter file. | Session 65 restored the stock greeter and tty7 modes. Verify the emergency trigger and fallback after interrupted startup on hardware. |
| Scanout, mirrors, input across outputs and hotplug | The guest showed coverage on both mirrors. Removing a head ended the grant. Both heads returned. A replacement virtual keyboard reached the client. | Verify routing and mirrored coverage on physical outputs. Attach and detach a display during active work. |
| Suspend, resume and Session replacement | Dual QXL recovered the desktop, lock and unlock after suspension ended the grant. A restart needed a fresh request. After withdrawal the next review expired without approval. Visible recovery on virtio-gpu remains unresolved. | Verify interruption, visible recovery and fresh admission on release hardware. |

Sessions 55 and 61 completed the first three rows. The [physical
recovery visit](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#physical-recovery-on-crunch-2026-12-23)
recorded terminal restoration, but no interruption during the grant.
The one-use menu cannot exercise fallback for a persistent registration.
The [guest seat](../../validation.md#disposable-input-on-a-native-guest-seat)
now distinguishes interruption and lock from expiry for a confined
input grant. Its automatic approvals are for a diskless guest only.
Keep special visits stopped. Leave the spent entries alone.
Before relying on ordinary use, demonstrate that the exact grant can
exercise the outstanding behavior and that the observer can distinguish
the intended cause from ordinary expiry or logout. Use the agent for
the setup, action and verification. Leave physical consent and observations
that the interface cannot supply to the owner. Keep the
[seat and guest results](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#active-withdrawal-on-crunch-2026-12-23)
separate. Group the remaining seat checks at release. Require coverage before
disclosure and fresh admission after loss. Keep each result tied to the
path and build it exercised.

##### Unblock physical window input

The [December 24 preflight](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#hardware-preflight-on-crunch-2026-12-24)
found no admitted physical path for held window input. Signing out
cannot grant that authority. Keep the ordinary login running during
development. The failed read-only comparison is separate. Its corrected
observer has only passed offline checks.

**Status on December 24.** The [four starts](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#window-trial-on-crunch-2026-12-24)
established one grant with physical owner approval. None demonstrated
interruption. Leave the trial stopped. Retain the requirements below
for an admitted release path. Any disruptive use needs separate consent
at the time.

1. **Prove the boundary first.** The [trial](../../../crates/sophia-session/src/live_session/owner_loop/operator_turn.rs)
   requires a disposable seat and one projection. Preserve that refusal
   on personal logins. Qualify the separate approved personal path on
   a guest, including missing approval, wrong window and ambiguous routing.
2. **Verify admission.** Require an authenticated launch, local owner
   approval and a visible activity indicator. Keep automatic approval
   in the [diskless guest](../../validation.md#disposable-input-on-a-native-guest-seat).
   Demonstrate that the release grant exercises the intended path before
   relying on observations from ordinary use.
3. **Prove the hold and cleanup.** Exercise the new entry in a guest
   with one input projection. Hold a key and a drag separately, each
   with another write pending. Require the exact grant to record
   `InputInterrupted` for local takeover or `SeatChanged` with no
   driver scene for lock. Require `GrantEnded` for the pending write,
   release at the witness before unlock and no replay afterwards.
   Expiry, logout and lost coverage must never count as interruption.
4. **Prove the release topology and recovery.** Test two outputs and
   mirrors in software before using them on crunch. Require indicator
   coverage on every head. Only admit a unique, committed target on a
   verified route. Revoke on ambiguity, lost coverage or topology
   change. Never pick an arbitrary head. Verify emergency exit,
   interrupted-start fallback and fresh admission after replacement.
   If only a single projection is supported, limit the hold result
   to that configuration and leave multi-output claims open.
5. **Stop before activation.** Record the tested revision and run the
   workspace and changed-path checks on it. Review the package and
   rollback path. Require separate installation approval. Never reuse
   a spent entry or schedule another special tty8 visit.

##### Grouped hardware checklist

Leave the completed focus and Pause checks alone. Collect fixed outcomes
during ordinary use under an approved grant. Only count what each record
demonstrates. Keep injected events separate. Group observations requiring
a person, including panel visibility and physical device behavior, in one
untimed release checklist.

- [ ] Interrupt a held key and drag with real local input. Check lock
  coverage, release and cancellation, then verify no replay on unlock.
- [ ] Verify the emergency chord, terminal restoration and fallback
  after interrupted startup with a reviewed recovery path.
- [ ] Check both outputs, mirrors and input routing. Attach and detach
  a display during active work and check coverage before reuse.
- [ ] Suspend and resume, verify visible recovery and replace Session.
  Confirm access requires fresh admission.
  Found on 2026-12-28 by reading: Session takes no sleep notice and has no idle lock, so the machine sleeps and wakes
  unlocked unless the person locked it. Decide a lock before sleep here.

##### Separate remote acceptance

[t381](#t381) owns the administrator decision, real remote login and
physical privacy checks. They need separate approval and do not block
the personal desktop visit.

### Delivery order

1. Follow the [operator security design](../../sophia-operator-security.md)
   for locally controlled cryptographic principals, permission profiles,
   trusted takeover and revocation. Exclude vendor identities.
   Check the lock and control models with negative controls. Require a dedicated
   security domain for each automated operator. Never treat an existing login
   shell as a confined agent.
2. Qualify the [private command and inspection trial](../../sophia-operator-files.md).
   Bind grants to a verified principal, the issuing process or restricted SSH
   relay and the current Session. Keep policy outside client write access.
   Disable shell, forwarding, PTY and user startup files for the relay.
   Show a protected indicator and provide an immediate physical stop.
   Ask each time by default. Allow standing consent only for an individually
   verified Assistant invoked while unlocked. Persist it in protected policy
   and withdraw it on explicit stop. Require fresh approval for elevation.
   Keep separate grants
   for inspection, commands, input, capture, streaming and each clipboard direction.
3. Deliver the window driver below. Then coordinate opt-in semantic actions
   with [t112](1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t112).
   Keep accessibility disclosure bounded, redacted and revocable. Speech,
   AI reasoning and orchestration belong to external clients.
4. Add a separate desktop input grant for Operator mode. Support application
   launch, window management, scrolling and multi-output input. Keep ordinary
   synthetic input away from trusted confirmation and emergency paths.
   Driving unrestricted terminals or applications carries effective account
   authority. Provide a distinct bounded stream of completed frames, resync
   on output changes and drop obsolete frames without delaying control.
   A person must be able to interrupt an assistant while it acts. Prioritize
   trusted local input over pending actions, retire synthetic holds and
   discard queued effects on takeover. A stop remains in effect until
   explicit reauthorization. Exercise this with a slow stream and a drag
   in progress. Require no microphone or speech implementation in Sophia.
5. Qualify interactive remote access under [t381](#t381).

Keep each stage disabled by default until its checks pass. Exercise reconnect,
hotplug, suspend, slow readers, authorization loss and trusted takeover on a
disposable installed session over 9P. Keep human-only evidence separate.
The existing automation exit below remains required. Interactive access also
needs proof of physical privacy and safe recovery across output changes.

### Automation

A remote operator or AI agent should be able to discover permitted actions,
perform one and verify its effect over 9P2000.L. Today [`sophia msg`](../../scripting.md)
uses the [administration export](../../sophia-admin-files.md) for desktop
commands. Running it over SSH uses the host account's authority. A delegated
client needs its own [admission](../../sophia-provision.md) and a way to
operate an application inside a particular window.

Reuse command discovery, [inspection](../../sophia-wm-inspection.md) and
Session grants. Let the operator delegate inspection, selected desktop
commands and application input independently. Keep control off by default.
An agent gets the same rights as any other client with that grant. Screen
capture and clipboard access each need their own permission. Keep trusted
prompts, lock and credential entry outside the driver's reach.

Implement the [t320 driver files](../../sophia-9p-authority.md#injected-input-target)
for X11 and native windows. A 9P driver addresses an opaque window in one
granted namespace. Route key, button and motion records through the
[synthetic input path](../decisions/0rtfm04h-injected-input-for-9p-applications-enters-the-routed-synthetic-ingress.md)
that XTEST already uses. XTEST remains the X11 entry point. Both paths obey
Session's namespace switch and retain separate grants. A 9P driver must work
without XTEST admission. Keep X details in the X authority and keep
[text commits](../../native-text-files.md) separate from key transitions.
Native delivery requires the application frontend to resolve a presented
window at commit. Focus changes must never redirect a request.

### Exit

Run the [admission checks](../../sophia-operator-security.md#acceptance-checks)
with vendor services unreachable. Enroll two agents running the same
executable. Revoke one, restart Session and prove the other can still
authenticate independently. Neither may recover a live grant on restart.

Exercise independent C and Rust clients against an installed test session,
including a remote operator and an automated agent. Discover and run a
permitted workspace or focus command, then observe the resulting state.
Enter text, click and drag in disposable X11 and native applications and
verify each effect in the intended application. Distinguish submission,
delivery and the observed result. Record the grant, target, synthetic origin
and outcome without logging typed content.

Prove read-only, wrong-window and cross-namespace refusals and independent
XTEST admission. Run the t320 controls for bounded queues, stale targets,
timeouts and revocation. Revoke or lock during a held key and a drag. Clear
the holds, refuse pending input and show that unlock, target replacement
and reconnect cannot replay it or restore a grant.

## t257

State on 2026-12-26. The status file is built for three roles and is on
master: shell (`dbb482bb3`), output (`2541c65e4`) and broker
(`91793c19c`). The [contract](../../sophia-9p-control-bus.md#dialect-transport-and-api-identity)
holds the grammar they share. SDK readers for shell and output exist in
both SDKs, and a C reader for the broker; they are in the SDK candidates
for the next pin move and on neither SDK's master. A Rust broker reader
was written and never built.

Left: the portal role, the lock role and the Rust broker reader. A
read-only review of the portal requester export found that the proposed
line shows a connection nothing it could not already read; it did not
examine the five other portal exports
(`~/sophia-t257-portal-status-review-2026-12-24.md`, outside the
repository). The portal work was held for a review that was never given.
Nothing was stopped on security grounds.

niltempus decided on 2026-12-26: the application role of
[t379](../investigations/ks8kqzcr-how-puredarwin-applications-would-reach-sophia.md#t379)
gets its status file as part of t379, in the same grammar. Portal and
lock stay held until t379 version 1 exists. Each role's file may show a
connection only its own state; the WM must learn no shell or application
metadata through one.

## t388

**Merged into t497 on 2026-12-27** by decision of niltempus. One key and text files took the place of the design
below. Windows are not marked, since Sophia itself draws no prompts or signs.

### Agent control in the ordinary personal session

On 2026-12-24 niltempus asked for a confined agent to see and operate
applications in the user's own session. The same capability could
support release observations for [t387](#t387). The user experience in
[Skydive](https://openai.com/index/meet-skydive/) is a reference. That
announcement identifies the ChatGPT desktop apps for macOS and Windows.
It documents no Sophia integration.

At `545f7ae3b`, [binding eligibility](../../../crates/sophia-session/src/operator/admission/binding.rs)
excludes personal desktop frames and input. Window access requires the
isolated disposable profile. The [trusted launch path](../../../crates/sophia-session/src/operator.rs)
can already authorize an Assistant for commands and structured inspection.
Keep the existing grants unchanged during design.

#### Owner decisions on 2026-12-24

These rules describe a future personal grant. The disposable trial keeps
its rule that any local input interrupts it. Existing command and inspection
permissions give no right to view or drive a window.

- Start with an empty application allow-list. An entry makes a window
  eligible for review. Each task still requires fresh physical approval
  on the trusted surface. Both rights start off. The owner may decline,
  grant viewing alone or grant viewing with input.
  No agent can answer the review. No standing preference can answer it.
- Start the clock at approval. Offer 15 minutes by default, let the owner
  shorten the interval and enforce a 60-minute ceiling. An earlier
  underlying expiry wins. There is no automatic renewal.
- Mark the granted window and show activity on every head. Require
  presentation evidence before either right becomes usable. Exclude
  titles from metadata. Text the application draws can be visible in its
  own pixels. Explain that delivered pixels cannot be recalled.
- The window's own content may remain visible to the agent while covered,
  minimised or off-screen. Suspend input whenever the owner cannot see
  the target. Drop requests during that interval. Never replay them.
- Owner input directed at the target, including pointer entry, ends the
  task before the agent's next action. Activity clearly directed elsewhere
  can continue. Stop, Pause and the emergency chord work everywhere.
  Pause ends this task and leaves enrollment unchanged.
- Keep one bounded record per task with release revision, agent and
  window identities, rights, start, end and a fixed end reason. Exclude
  keys, coordinates, text, titles, credentials and pictures.

#### Continuous viewing proposal

Start with a disposable, frames-only software test. The existing
[frame file](../../sophia-desktop-files.md#frames) pins the latest
completed image by serial. The [probe](../../../crates/sophia-session/examples/operator_agent/bridge.rs)
ends after two images. A viewer could keep the file open for the grant,
read only new serials and keep at most one completed frame waiting for
the consumer. A slow consumer may miss intermediate frames. Its work must
never block Session or delay revocation.

Measure frame age at the consumer, skipped frames, CPU and bytes moved
during motion and idle. At 1280 by 720, 30 full XR24 frames per second
cost about 111 MB/s before framing. Test 1080p and 1440p as well.
The probe's 13,000,000-byte batch limit fits two 1080p PPM images but
cannot fit two 1440p images. Deliver each frame independently and keep
the memory bound explicit. Start in memory on the same machine.
Measure before choosing a shared buffer or encoder. Keep 9P responsible
for authority and lifetime. A model needs an explicit streaming input
interface before it can observe continuously.

A personal trial also needs a source confined to the approved window.
Cropping the desktop could expose an overlapping window. Stop on loss
of identity or coverage, lock or revocation. Check that no queued image
is sent after withdrawal and that the consumer discards its pending
image. No grant can recall data already delivered. Record timing and
counts only.

The [disposable baseline](../investigations/azjz85bz-private-operator-command-and-inspection-trials-before-desktop-admission.md#disposable-frame-pair-on-2026-12-24)
measured the whole two-frame response. For a sustained test, use a
monotonic timestamp at publication and another when the consumer takes
the same serial. Collect only counts, elapsed times, bytes and peak queue
depth. Separate idle, motion and deliberately stalled consumption. Do not
infer frame age from serial gaps or include boot time in the rate.

#### Proposed contract for the guest

Session owns the chooser. Bind the approved target to the authenticated
agent launch, login, seat, application admission, window lifetime, rights
and deadline. A new connection, second window or changed identity needs
fresh review. Reused IDs, titles and client-supplied labels confer no
rights. Keep the personal permission separate from existing Assistant
enrollment. Refuse an unlisted application or an unverifiable identity.

Start with a confined, cooperating fixture. Require an ordinary-content
generation that the fixture withdraws before showing private content.
It must wait for Session to confirm revocation. A missing, changed or
ambiguous privacy signal ends the task. Lock, trusted review or credential
entry must block delivery before the first sensitive frame. An application
that draws credentials without a reliable signal remains outside this
trial. Keep dialogs, popups, input methods, autofill, selections,
clipboard transfers and cross-window drags outside the grant.

Use window-local input. Do not move the seat pointer, change the owner's
focus or invoke seat shortcuts. Resolve local takeover before committing
agent input, including when both arrive in one batch. If the destination
is ambiguous, stop. A grab or child surface must never redirect an action.
On ordinary uncover, recheck identity, visibility and coverage before
accepting new input. End the task if those checks cannot be made.

End both rights on takeover, explicit stop, lock, expiry, disconnect,
target loss, revocation, Session replacement, suspend, output change or
loss of indication. Discard queued images, invalidate streams and settle
each pending action once. Release held input to the original target while
the route is still valid. Forced seat and output loss retain immediate
revocation under [t390](../investigations/4cv3tvhj-which-other-input-paths-carry-the-per-event-and-blocking-commit-faults.md#t390). Do not wait for a synthetic release.
Recovery never resumes the grant.

Keep the agent's result limited to the existing disclosure rules. The
trusted observer needs distinct reasons for takeover, lock, stop, loss
of coverage, expiry and ordinary logout. A generic end result alone
cannot establish the cause for [t387](#t387).

#### Guest checks before personal use

Use a 60-second test deadline to exercise the same expiry rule as the
full duration. Presentation delays consume the same interval. Check
the instant before expiry and the deadline itself with work pending.
Compare synthetic content in memory and retain only counts
and fixed outcomes. Include a failing control for each observation.

| Case | Required observation |
| --- | --- |
| Missing review, automated approval, unlisted target or changed principal | No access |
| View only, input without viewing, second window or reused ID | No unauthorized action or delivery |
| Ordinary cover and uncover | Only target content visible, input refused while covered, no replay |
| Private transition with stalled reader | No private pixels or later delivery from the old grant |
| Slow reader | At most one waiting image and one pinned read, no producer stall |
| Owner typing elsewhere, then entering the target during a held key or drag | Other work continues until takeover, then the pending action ends and each held input releases once |
| Pause, emergency stop, lock, expiry and disconnect | Distinguishable local outcomes, old streams unusable after recovery |
| Mirrored heads, missed indication, unplug, suspend or Session replacement | No access before coverage or after loss, fresh approval required |

Still to establish are the trusted identity source for an allow-list
entry, reliable sensitivity and visibility signals, independent pointer
and focus routing, and the cost and provenance of a window-only image.
The test fixture cannot establish those properties for arbitrary
personal applications.

#### Design exit

Exit the design review with an agreed grant and disclosure contract and
a guest test plan covering refusal, takeover, lock, revocation, expiry,
window replacement, output loss, cleanup of held input and no replay.
The current personal login must continue to refuse unsupported requests.
No implementation, installation or hardware use is authorized by this row.

## t381

### Interactive remote acceptance

This successor owns milestone 6 from [t364](#t364). Keep the private
entry disabled. Scripted guest answers establish software behavior only.
Obtain fresh approval for a disposable physical visit and agree on
a recovery and rollback procedure before testing.

Qualify step 6 separately once an administrator has approved the login
and verification policy. Start with one logical output at the origin
and CPU-backed windows from the primary confined X group, all in the
current layout. Leave no windows hidden on other workspaces. Verify
the locked physical heads and offscreen-only work by the dependent
agent. Test local takeover, disconnect, expiry and revocation. Keep
remote control disabled until physical privacy and recovery are proven.

A preauthorized human must authenticate afresh through Factotum
using PAM or a user-verified hardware credential.
Bind the verdict to the connection, attempt and lock epoch. Keep all
physical heads covered and physical input on the lock and takeover paths.
Present ordinary applications separately offscreen. An explicitly enabled
agent depends on that human connection. Loss, expiry or revocation of the
holder relocks. Local authentication ends all remote authority first.

Record the approved scope, release revision and redacted outcomes
against the [acceptance checks](../../sophia-operator-security.md#acceptance-checks).
Require visible recovery after output changes and fresh verification
on reconnect. A pass does not authorize installation or activation.

## t324

The [OSC 7501 investigation](../investigations/0photrwd-osc-7501-reports-program-status-through-admitted-notification-clients.md)
distinguishes terminal status from authentication. An untrusted report that a
program needs authentication or approval cannot prove identity, trigger trusted
credential entry or grant permission. t324 remains independent of terminal
protocol support; optional status presentation uses the normal notification
route under t046.

Deliver local credential provisioning and authentication for independently
launched tools and future 9P application clients. This follow-on preserves the
ordinary-client target approved by niltempus on 2026-10-10; implementation needs
explicit promotion after its mechanism and controls are reviewed. Depends on
t317 and t318. It does not require or supply the future application frontend.

First settle how an already-trusted authority provisions, scopes, renews and
revokes a credential for a terminal-launched client without a UID-only fallback,
password reuse or a new cryptographic algorithm. Authentication must not imply
supervisor custody or grant a desktop role. Reuse the immutable attach and
recipe boundaries rather than introducing a second admission model.

Exit: publish the versioned protocol and SDK flow; an independent client started
outside Session authenticates for an explicitly provisioned grant, while an
unprovisioned same-UID client is refused. Controls cover replay, another
transport or audience, expiry, revocation, reset, reconnect, overload and role
escalation. Record credential storage and intentional delegation limits, and
prove revocation of retained authority. Remote authentication and application
frontend behavior remain separately scoped; an authenticated connection alone
does not establish either. Keep X application admission unchanged.

The Kitty/Ghostty review adds explicit controls: caller-supplied names cannot
become trusted prompt identities; terminal permission passwords and one-time
paste tokens cannot serve as Sophia credentials; and cancellation must be
bound to the admitted principal and live request, with foreign, stale and
post-revocation attempts refused. A correlation ID or recent timestamp alone
does not authorize an operation. t046 proves these rules at portal execution.

### Accepted design, December 9

The [grant-channel decision](../decisions/072f5aie-an-independent-local-client-authenticates-through-a-claimed-grant-channel.md)
keeps every production profile issuer-free. It sets initial bounds for an
explicitly configured issuer and records the device-free acceptance controls.
Implementation starts with qualifying the second descriptor through the
protected spawn. The working authenticated client, overload and revocation
controls remain outstanding. This design decision leaves t324 in planning.

### Protected issuer handoff, December 10

A protected namespace-client launch can now reserve a second, send-only Unix
sequenced-packet endpoint beside its authentication stream. Both descriptors
belong to one spawn. A real child inventoried its descriptors on Bubblewrap
0.11.2 and 0.13.1, sent two distinct packets, and set close-on-exec before a
second exec. The ordinary protected application received only the stream.
Host and desktop-role launches refused the issuer reservation. These controls
ran with devices and networking hidden.

The next slice is the issuer-bound provisioning listener and its ticket
settlement. No profile issues grants. The working client and remaining
acceptance controls in the decision are still open.

### Provisioning listener and ticket, December 10

The runtime now serves `sophia-provision-v1` over the shared 9P core on a
listener supplied for one protected launch and view generation. Each of its
eight connections retains its connecting process's pidfd. A complete request
receives a random ticket. Only a matching datagram on that launch's issuer
descriptor settles it. Renegotiating 9P preserves the outstanding request.
The owner retires expired slots during service, including unread results.
Losing the issuer's custody or policy view closes the listener.

The transport tests use two independently supervised issuers, real Unix
sockets and the protected descriptor handoff. They cover a foreign ticket,
mismatched request, replay, view loss, recipient disconnect, issuer exit,
a full listener, and reclamation after the five-second deadline. The receipt
is in `~/.local/state/t331/issuer-queue-WZGUt6RV/`.

### Issuer socket publication, December 10

The namespace owner can publish `provision` with a selected protected
recipe when the trusted launch supplies an issuer reservation for the same
launch generation. The socket is bound in the private candidate directory
before the view is published. A conflicting name fails the publication and
preserves the previous view. Ordinary publications omit the issuer socket.
Starting its listener requires custody of the reserved child. The real
transport tests now connect through the published generation directory.

No production profile creates an issuer. The launch-policy, worker and
grant paths are still open. A successful Issue must reserve a bounded grant,
switch the connection to its Factotum relay, and allow a scoped SDK attach
that stops working on revocation. Today Issue returns unavailable.
Evidence is in `~/.local/state/t331/producer-pair-zb4vZZSH/`.

### Independent observer, December 16

The [provisioning exchange](../../sophia-provision.md) and
[packet layout](../../../protocol/sophia-provision-v1.kdl) describe the
local v1 protocol. The protected test issuer requests a separate observer
grant. A new generation shares the launch allocator and has its own
Factotum registration, scope, relay and bounded view. No desktop profile
enables an issuer. Grant work stays on the issuer worker and the ordinary
panel keeps its measured transport.

The first real relay timed out while waiting for the Factotum result.
Registering the connection's wake on the relay ingress let the pending
read complete. The protected child now reads a status snapshot, renews,
hits its limit, and loses a pending event read on revoke. It reissues,
refuses the old generation, resets, then tests channel loss. The test
encodes provisioning itself before using the existing Rust launch client.
The six affected suites, formatting, layout and scoped Clippy passed under
the device-hidden wrapper. See
`~/.local/state/t331/grant-owner-4g9Ceyok/check.8QnJp1mq/`.

### Client interoperability, December 16

Signed Rust SDK `fb8cae4b1123b6c80c315eb4e983c3d12c9cc3e5` and C SDK
`28a622b7ee3fb994f2089e5c35676c444b904133` implement the v1 exchange.
Both verifiers compare the packet layout and the prose with Sophia's copies.
The worker call consumes the issuer descriptor by default. The borrowing
variant serves a persistent issuer. Neither client retries a lost write.
A caller must retain the granted stream for as long as the role needs it.

In a private Bubblewrap launch, each SDK independently claimed a grant,
authenticated an inspection transport, read a nonempty snapshot, lost the
read on revoke, refused the old grant and reset a fresh one. Both refused an
unlisted recipe and a second request at the issuer limit. The tests use a
real Session launch coordinator, Factotum export, 9P endpoints and workers.
The harness supplies Session's own trusted connection class and inspection
snapshot. Neither worker API runs on the panel path.

The CLI check launches a shell that retains the launch channel and issuer.
Its child runs `sophia run --recipe inspect -- PROGRAM`. The replacement
counts one inherited socket above stdio, sees no issuer environment binding,
authenticates again and decodes scene generation 4. The shell can still
run `sophia grants reset`. Replacing the issuer itself closed its last
launch channel in the initial fixture and the role connection reset.
The CLI uses a duplicate for its consuming SDK call. Closing the inherited
originals happens at exec or process exit. Policy changes require a Session
restart. No production profile enables an issuer.

The standalone and protected checks are recorded in
`~/.local/state/t331/grant-owner-4g9Ceyok/` under `rs-all.log`, `c-all.log`,
`rs-run.log`, `c-run.log`, `cli-test.log`, `cli-replacing-issuer.log`,
`rs-verify.log`, `verify.log` and `cli-clippy.log`.

The three-issuer control uses two concurrent grants on the first launch,
one expiring grant on the second, and a third launch that encounters the
Session maximum. The first launch cannot use its other grant or its own
supervised relay for the selected role. The second cannot renew or revoke
the first launch's ID. The third receives `unavailable` and its reset leaves
the others live. A supervised launch still starts. Expiry terminates a
blocked event read while the first launch can renew and authenticate fresh
transports. See `multi.log`. The initial negative test used a high-level
client on duplicate descriptors. Failure shuts down both underlying sockets
and freed a slot. The corrected test drives the two wire conversations
separately and checks the live grants after refusal.

The first workspace run found that the C drift fixture copied the old
contract list. Its scratch tree now includes the provisioning files.
The Rust drift test expects 23 contract pairs. The failed run remains in
`default-before-sdk-fixture.log`. The workspace rerun is `default2.log`.

The device-hidden default workspace run passed 6,733 tests with 117
ignored. Two test extensions followed. One resubmits a spent challenge
and checks refusal. The other passes the granted socket to a different
process, then checks that the opener's exit ends the grant despite the
remaining descriptor. Both protected tests passed with these extensions.

### December 16 grant controls

The protected pressure test held eight independent and 24 supervised
challenges on the same coordinator. The ninth independent request and
the 33rd overall failed. After cancellation the test reacquired all 32
transport slots together and observed refusal at 33 again. A verified
afid could not attach after expiry or withdrawal of its issuer. An
unrelated issuer stayed usable. Recreating Session's launch owners with
reduced policy closed the retained provisioning stream and exposed no
issuer on the replacement launch. This exercised the owners in isolation.
No desktop profile opts in and this round measured no frame timings.

The first audit check exposed a loss of information. A sweep replaced
the reasons for revoke and reset with a generic liveness failure. The
office now preserves the explicit decision and the recipient records
the first observed end without retaining a live descriptor. An isolated
subscriber checks the exact issue, renew and end rows for four grants,
including peer close and opener exit. The wire controls reject malformed
requests without consuming the one request slot. Filling the issuer
datagram queue leaves a valid ticket unsettled and usable.

The same evidence directory holds `audit-before.log`, the audit and
pressure iterations, `pressure6.log` and `admission-gates.log`. The early
pressure fixtures coupled cleanup to short grant lifetimes and tested
credit before cancellation had settled. Separate expiry and saturation
fixtures now drive remote cancellation to completion under a deadline.

Sophia `0479cd33b32ae396bf4bcc7b2c657135a4f4f07a` includes the final
controls. The Rust SDK at `fb8cae4b1123b6c80c315eb4e983c3d12c9cc3e5`,
standalone C SDK at `28a622b7ee3fb994f2089e5c35676c444b904133` and
rebuilt CLI each passed the protected exchange on the final Session
sources. See `rs-final-run.log`, `c-final-run.log` and `cli-final-test.log`.

Both SDK checks caught an extra explanatory section in the shared
Factotum document in `default3.log`. The shared bytes are restored.
The [namespace guide](../../namespaces-and-portals.md#independent-local-tools)
now describes the policy. In `default4.log` the closed-recipient test
observed zero discarded datagrams after dropping a descriptor. Dropping
one reference cannot guarantee closure when another copy exists.
The fixture now retains a second reference, proves the connection stays
live and shuts down the write side before the datagram. This tests
rejection on the first service pass even with a live descriptor.
The original scheduling cause is unconfirmed. The runtime suite passed
three times in `half-close.log`.

The device-hidden workspace run on that commit passed. The summaries
in `default5.log` total 6,735 passed, zero failed and 117 ignored,
including child test summaries. The protected SDK and CLI runs above
are separate. No live-session or remote authentication claim follows.

## t370

Let scripts in separate processes use the public 9P files from any
language. Keep the interpreter and script lifecycle outside Sophia.
The [scripting contract](../../scripting.md) defines who owns each
operation. A script receives only its client's grants.

Start with a script that watches [inspection events](../../sophia-wm-inspection.md#files-and-records)
from a snapshot cursor and resynchronizes after a gap. Document the
state queries that an admitted reader can already make. Use the
[admin catalog](../../sophia-admin-files.md) for actions. Specify bounded
arguments and validation before exposing parameterized commands.

For acceptance, drive the same workflow from two languages in separate
processes. Discover a permitted action, invoke it once, correlate the
result with a fresh observation and handle revocation without replay.
Show that a read-only client cannot invoke it and that disconnecting a
script leaves Session responsive.

### First slice, 2026-12-23

[Python and Go scripts](../../../examples/scripting/README.md) watch inspection
events and run one permitted command. The
[scripting guide](../../scripting.md#scripts-in-other-languages) lists the
queries a reader can make. Both clients at `53e5544fa` passed
`cargo test --offline -p sophia-runtime --test scripting_clients`. A test
owner stood in for Session and the WM using real admin and inspection
services. The checks covered one invocation and a later observation,
read-only access, an unlisted command, rejection, a success reply invalid
for its owner, revocation without replay, lost history and progress with a
paused or disconnected client. Two altered clients per language failed as
expected. One repeated the action. The other resumed without reporting
the gap. The separate `inspection_service` test checks that seeking a
stale watch to the tail still fails.

### Headless startup attempts, 2026-12-23

Both attempts used scripts from `53e5544fa`, the earlier
`sophia-release.E2LVHuji` kit (`475ace968`, Sophia SHA-256 prefix
`6b4f4e2a`) and Hagia (`f353547a`). Both exited 1 before the WM, helper
or scripts ran. Neither sent an action.

1. The first launch omitted the Session authenticator required for a public WM.
2. The second reached `authenticator_ready`, then failed to execute
   `/build/wm`. The sandbox mounted the WM binary but omitted `/nix/store`,
   where its ELF interpreter resides. The acceptance run below included
   the store read-only and verified the interpreter before startup.

The launch records are in
`~/.local/state/sophia/development-evidence/t370-session-53e5544f/`.
The `SHA256SUMS` prefixes are `ac88496b5a67` for `1-refused` and
`cb9c2c7ec981` for `2-final`.

### Headless acceptance, 2026-12-23

Closed t370 on the service checks above and one real headless Session
on crunch. The Python and Go scripts, WM, Session and profiles matched
the second attempt. The launcher mounted the Nix store read-only.
Preflight checked the ELF loaders and dependencies inside the sandbox.
The helper also sampled focus independently before and after each action.

Both scripts discovered the inspection and control sockets through the
environment of a Session-launched host application. They listed the same
172 commands. With the other watcher stopped, each language invoked one
policy command and observed a newer snapshot. The X11 witness agreed.

| Client | Command | Outcome | Snapshot sequence | Focus |
| --- | --- | --- | --- | --- |
| Python | `focus-column-prev` | committed | 10 to 11 | B to A |
| Go | `focus-column-next` | committed | 11 to 12 | A to B |

Each resumed watcher read a contiguous projection commit. An independent
status client succeeded while each watcher was paused and after it was
killed. After both disconnects the WM admitted two more surfaces and
removed them, taking the count from two to four and back. Session exited
0 with clean health and cleanup. The fixture covered read-only access,
revocation without replay and forced history loss.

This was a software desktop with synthetic data. An outcome and a later
observation still lack a common causal identifier. Commands remain
argument-free. Any future parameterized command needs explicit bounds
and validation. The run and assertions are in
`~/.local/state/t331/t370-forward.iLIcQMpu/rehearsal/` on crunch
(`SHA256SUMS` prefix `8bdee5860220`).

## t382

### A window manager from the published files

Prove that the published 9P interface is sufficient to write a
window manager without an SDK. Start with a connection the private
test harness has already admitted. State that the example omits
launch and sign-in and cannot replace a supervised desktop role.

Use only the public docs, KDL and golden records to write a Python
standard library client. Exercise negotiation, configuration, snapshot
reads, placement and focus through the same export and reducer as the
C client. Check stale submission refusal and clean disconnect. Record
each missing contract fact and add it to the public documentation
before relying on it. Keep protocol and permission changes separate.

Record which sign-in, pixel transport and reconnect rules still
require reading an SDK or Sophia source. Link the evidence and any
remaining work here. Track layout checks separately under t259.

The [client investigation](../investigations/yd2tkc9r-what-a-desktop-client-can-build-from-the-documents-without-an-sdk.md)
records the Python client, its admission boundary, the SDK comparison
and outstanding contract gaps. The WM file guide and both SDK copies
describe the same request identities and geometry rules. The [t259 layout audit](../investigations/yd2tkc9r-what-a-desktop-client-can-build-from-the-documents-without-an-sdk.md#final-role-layout-audit)
covers all six binary file contracts and the admin token grammar.
The [child sign-in guide](../../building-on-sophia.md#signing-in-a-supervised-child)
covers a provisioned launch. The Python example still uses the test adapter.

## Connections

- [Serve every public role from one 9P core](../decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md)
  is the accepted decision these rows implement.
- [Plan 9 integration points](../concepts/ernn0bkv-plan-9-integration-points-for-sophia.md)
  holds the reasoning and the cost estimate.
- [Desktop role migration](jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md)
  owns t249, t250, t252, t254 and t255.
- [Socket directories and frontend groups](ooy00zjd-socket-directory-and-frontend-multiplexer-architecture.md)
  owns t142, and the [pidfd proposal](esnqxpqw-pidfd-and-namespace-admission-optimizations.md)
  with the admission investigation owns t133.
- [Portals and confined applications](queue-16-portals-and-confined-applications.md)
  keeps the remaining t046 gaps and t045.
- [Namespaces and portals](../../namespaces-and-portals.md) is the normative
  contract these rows extend and must update as each lands.

## t426

The 9P files are Sophia's interface, and the SDKs are one implementation
of its client side. This task measures how far that holds.

Already shown without an SDK: `examples/scripting` watches and runs
commands in Python and Go, and `examples/window-manager/sophia_wm.py` is
a window manager in standard-library Python. Neither authenticates a
launch, and neither moves a pixel.

Write one small OCaml program under `examples/` that tries three steps
against a real session:

1. Connect over 9P2000.L and read one file.
2. Complete launch authentication.
3. Show pixels as a bar, and pass `shell_content_conformance_host`,
   the host that already runs SDK clients through a content proof.

Use the documents and `protocol/*.kdl` only. Each time the SDK source
had to be read, record the file and the missing fact here. Those entries
are faults in the documents or the contracts, and they are the result.

The client stays under `examples/` as a third, independent
implementation of the client side. Nothing in the build, the checks or
the release may depend on OCaml.

### Result on 2026-12-26

`examples/ocaml-client/sophia_client.ml` (373 lines) and
`sophia_stubs.c` (44 lines) hold the client. It uses the OCaml standard
library and no SDK.

| Step | Result |
| --- | --- |
| Connect and read | Passed in a guest session: `api`, `status` and `snapshot` from the inspection service |
| Pixels as a bar | Passes `shell_content_conformance_host`, three runs of three: negotiated revision 10, ring admitted, descriptor sent, allocation granted, image accepted, candidate answered, resource released |
| Launch authentication | Not written. The host supplies verdicts, so the relay over `SOPHIA_LAUNCH_AUTH_FD` was never exercised |

The host fails its renderer on purpose, so its passing outcome is a
rejected candidate. Prepared and presented were never seen, and no real
session has run the bar.

#### Source that had to be read

One file, `crates/sophia-runtime/examples/shell_content_conformance_host.rs`.
No document states what `content-proof` must do: the exact 8-byte image
with resource 1 and generation 1, one surface with one placement and one
target, an output-wide frame demand, and a retire before exit.
`docs/configuration.md` should state it beside `content-proof --socket
PATH`.

#### Faults in the documents

- `sophia-shell-files.md` gives a bar revision 6 at most in its
  negotiation rules and its admission table. The worked bar in
  `building-on-sophia.md` requires revision 10, which is what works.
- `sophia-lock-files.md` still specifies byte upload, which the service
  refuses.
- The image channel's socket type appears only in a diagram, and that
  diagram still shows the retired 200-byte Source.
- Edge numbers 1 to 4 are defined for descriptors only, not for content
  records.
- Nothing says the client chooses `ring_id` and `ring_generation`, or
  where the Offer's `topology_generation` comes from.
- `interaction_generation` must be 1; only the launcher section says so.
- Whether `transaction` is reopened for each record is stated only in
  `sophia-wm-files.md`.
- `configuration.md` says the proof's client receives
  `SOPHIA_SHELL_9P_SOCKET`. Under the host it receives only `PATH` and
  `PWD`.
- `MSG_EOR`, the memory ordering of a slot's generation and the units of
  `desired_width` are not stated anywhere.

#### What the language lacked

OCaml's standard library has no `memfd_create`, no file seals and no
descriptor passing. Those three calls are the whole C stub. Any language
without them needs the same.

#### Left to do

Launch authentication against a real session, then the bar in a real
session until a candidate is presented.
