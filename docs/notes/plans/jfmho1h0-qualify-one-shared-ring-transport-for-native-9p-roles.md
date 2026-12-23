---
id: jfmho1h0
date: 2026-12-16
kind: plan
tags: [plan, architecture, 9p]
---
# Qualify one shared ring transport for native 9P roles

## Scope and exit



Deliver the [approved local transport architecture](../decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md)
before the broader native 9P application rollout. Use the Linux panel
as the compatibility control and a scoped, read-only observer as the first
non-image client. Prove that an ordinary application can use the same SDK
calls with either transport. Keep image permission independent of queue
permission. No profile, protocol number or host capability changes with
this plan.

## t349

**Choose the reusable upstream boundary and specify the transport.**
This can proceed alongside [t324](jsschoen-converge-public-roles-on-one-9p-core.md#t324).
Use the [December 16 probe](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#stable-rust-and-ownership-probe-december-16)
as the starting observation. Recheck the upstream head and Sophia
toolchain before deciding. Do not change the shipping panel.

1. Compare the pinned upstream raw core, an isolated portability patch
   and the existing Sophia queue. Show which side can write each cursor,
   wait bit and byte. Account for alignment, atomic width and ordering,
   counter rollover, peer mutation, copy boundaries, host dependencies,
   license, code duplication and the independent C path. Test a full
   queue, a credit return during arming and closure while waiting.
2. Demonstrate a real request and reply across a process boundary with
   a read-only peer mapping. Include a malformed distance and a fragment
   crossing wrap. If upstream cannot meet the invariants, show the exact
   mismatch against the working control and retain the control. A clean
   compile alone cannot decide this.
3. Record a selection with the exact revisions and portability patch
   count. For any downstream edits record the rationale, owner, regression
   test, upstream disposition and retirement condition. Rehearse updating
   a pin, reproducing the build offline and restoring the previous pin.
   Preserve provenance and license notices. Keep SDK pins reproducible.
4. Publish a versioned, language-independent proposal with wire fixtures.
   Specify discovery and downgrade conditions, descriptor exchange,
   authentication binding, memory and connection ceilings, setup
   deadline, barrier, fragmentation, flush ordering, wake and credit
   rules, revocation and disconnect outcomes. Include a transition table
   and executable state checks for lost wakes, bounded ownership, no
   replay and progress with a stalled peer. Include negative mutations
   that the checks reject. Keep the [panel contract](../../sophia-control-ring.md)
   and socket behavior intact.

Exit with a reviewed choice, reproducible probe and agreement on the
wire vectors and state checks before assigning a new capability. The
choice must say what can be maintained upstream, which behavior Sophia
retains and what would trigger another review.

### December 16 selection

niltempus accepted the t349 selection, wire examples and state checks
at `df43d6e2d` for the isolated t350 implementation. Keep the live
default and rollout subject to the separate t351 gate.

The [update and rollback record](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#transport-selection-and-pin-rehearsal-december-16)
explains the split ownership requirement and includes the repeatable
probe. The proposed selection reuses the Rust transport already shared
by Session and the SDK, keeps the standalone C implementation and
checks Redox updates against the same behavioral cases.

Use the [wire records, limits and switch](../../local-9p-transport-trial.md)
alongside the [literal examples](../../../crates/sophia-9p/tests/support/transport-v1.txt)
and [executable model](../../../crates/sophia-9p/tests/transport_contract.rs).
The example requires a separate descriptor channel bound to the same
admission. It allocates no image ID and changes no panel bytes. The proof
with an inherited socketpair exercises storage and 9P framing. The broker
binding, complete cutover under revocation and independent SDK trials
belong to the implementation gate below.

## t350

**Implement the shared host path and both independent SDKs.** Depends
on t349. Use generic conformance peers. Keep the trial isolated from the
installed desktop. The observer can use a test grant until t324 closes.

Extract one transport per implementation with a common event-loop
contract. Use the existing 9P connection state and delivery guards.
Bound queued bytes, work per visit and active upgrades at connection,
grant and Session scope. Refuse unaffordable setup before exposure.
Keep the legacy panel identity binding. No global queue, shared role
rights, polling thread per connection or unconditional per-message wake.

Require independent Rust and standalone C peers to run the following
against the same host and published vectors. Record server, toolchain,
SDK and fixture revisions. Update each SDK's coverage and contract gates
before adopting pins. Never hand-edit the vendored sources.

| Case | Required observation |
| --- | --- |
| Old peer or host, clean setup refusal, exhausted budget | Same authorized socket remains usable, no leaked mapping, FD or charge |
| Valid switch with open fids, pending read, split write and racing flush | Every accepted byte has one owner, matching tags and reply order, no duplicate operation |
| Wrong grant, replayed descriptor, foreign generation or substitution | No upgrade or leaked data. Invalid identity closes the affected connection |
| Maximum message, fragment boundary, wrap, corrupt length, distance or peer writes | Correct private decode or bounded refusal. No use of unchecked shared payloads |
| Full reply queue, blocked consumer and second client | Second client progresses, no lock held across a wait, bounded CPU and memory |
| Data or credit at each arm and sleep boundary, stale and saturated hints | No lost work, spin or repeated notification to an awake peer |
| Revocation before and after commit, timeout, crash or partial reply | No further unauthorized delivery, no replay, fresh admission on reconnect |
| Failed wait, channel loss, cancellation and repeated reopen | Registrations, descriptors, mappings, pending work and charges return to baseline exactly once |
| Observer without image capability | Read-only access succeeds, all image and foreign-role operations remain denied |

Exit with passing device-hidden gates, old/new host and peer combinations,
independent contract checks, receipt counts, a tested rollback and an
explicit record of the selected path. Keep frame history off by default.
Do not add steady-state diagnostic I/O to prove negotiation.

The [December 16 fixture and receipts](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#inspection-transport-trial-december-16)
separate the SDK process cases from the queue and server controls.
This distinction matters for interpreting the failure rows. A core
test alone cannot establish how a role client reports a failed transfer.
Keep the public role endpoints unchanged during these checks.

The [paired observer checkpoint](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#paired-observer-checkpoint-december-16)
records 50 client cases on signed pins at `0931943e5`, the process and
queue evidence boundaries, and the remaining work before admission testing.

The [teardown run](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#transport-teardown-december-16)
at `43c766fb6` completes the isolated trial with 72 cases including
failed waits, cancellation, repeated reopen and socket rollback. The
provisioned observer and physical qualification remain separate.

## t351

**Retired without panel CPU qualification, 2026-12-23.** In the
[December 16 idle comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#idle-physical-results-december-16)
combined CPU and both latency bounds cleared. The separate compositor
and producer CPU bounds were inconclusive. In the
[December 17 run](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#idle-physical-results-december-17)
the producer bound remained inconclusive. Keep the runs separate.
Any future panel change owns its measurements.

On December 18 niltempus [authorized the inspection default](../decisions/y69ygle3-make-redox-aligned-rings-the-standard-local-9p-transport.md#december-18-rollout-decision)
despite the CPU results below. He chose this direction so Sophia can
benefit from Redox's continuing work on rings and shared buffers.
The [selection and rollback checks](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#automatic-inspection-selection-december-18)
cover both SDKs. The original hold no longer blocks this pairing.
Preserve the thresholds and unsuccessful arms. The decision establishes
no performance pass and waives no identity, revocation, fallback or
rollback check.

### Original comparison and rollout criteria

The original task depended on t324 and t350. It used a provisioned
observer for the non-image path. A transport upgrade cannot issue, renew
or widen its grant.

The [authenticated observer trial](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#authenticated-observer-december-16)
at `c8db396da` exercises the protected grant, crossed channels and
the two independent peers. The feature was off by default during
measurements of the eligible path and its socket control.

The [paired cost repeat](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#observer-cost-repeat-december-16)
at `191385576` removed the extra delayed-reader visits. Both SDKs
still missed qualification. The [client comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#observer-client-results-december-16)
also missed the registered limits on those hosts. With the
[host changes](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#observer-host-results-december-16)
at `40fb29b47`, Rust cleared the device-free limits. C still missed
setup and burst CPU. The [C output change](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#c-output-results-and-sdk-import-december-16)
cleared both in the next comparison. Sophia `b190e9e99` imports Rust
`7de7dd0` and C `6083023`. Both passed the [separate repeat](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#pinned-observer-results-december-16)
on the actual pins. The [owner and guest checks](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#panel-checks-on-the-imported-sdks-december-16)
passed. The [physical comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#physical-comparison-results-december-16)
passed both latency limits and failed all three CPU bounds. Input
activity violated the idle requirement. The repeat stopped during
the [control shade proof](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#control-shade-stop-december-16)
before timing. The [completed idle comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#idle-physical-results-december-16)
cleared combined CPU and both latency bounds. The separate compositor
and producer bounds remain inconclusive. The original rule kept the
socket default. The
[control comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#control-results-december-16)
found wide variation with identical binaries and a combined CPU
increase with extra sampling. Omit those probes from qualification.
The [placement comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#placement-results-december-16)
left substantial variation and one control above 350 µs/frame.
Retain ordinary scheduling. Keep both diagnostics separate from
all twelve qualification pairs. The
[Rust stream measurements](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#panel-stream-cost-december-16)
found extra instructions. The
[cross-process check](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#cross-process-panel-check-december-16)
exposed a manual journal wait that can stall either producer.
The [Rust candidate checks](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#journal-candidate-checks-december-16)
at `9a4a8e7` passed the producer budget, owner, protected observer
and export checks in a temporary import. The December 18 Rust pin
includes this fix. The separate CPU bounds remain open.
The [precision replay](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#precision-replay-december-16)
rules out clock uncertainty as the reason they failed to clear.
Use short windows for profiling within one launch only. Keep
whole launches as the units of the registered comparison.
The [buffered dispatch comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#buffered-dispatch-december-16)
found no clear CPU saving at 60 Hz in the fixture. The
[extended guest trial](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#looking-past-an-internal-image-record)
removed two empty reads per frame. Work crosses the switching
boundary. Six separate guest pairs did not establish a CPU saving.
Keep the public SDKs, producer caller and physical gates unchanged.
The [Session comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#session-without-an-observer-december-16)
found no additional observer worker on the panel path. Both builds
occasionally made an extra visit. The experimental notification read
removed that pattern in two boots but added a call for work queued
before arming. Keep the existing server until both cases are covered
and a separate comparison establishes a saving.
The [armed notification trial](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#armed-notification-trial-december-17)
covered both cases. Six guest pairs did not establish a CPU saving.
Keep the server unchanged and the physical comparison open.
Pairing the [deferred event read](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#deferred-event-read-december-17)
with the frame write halved producer sends. Six guest pairs left
producer and combined CPU inconclusive. Retain both SDK pins.
The [mapped wait trial](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#mapped-wait-december-17)
found a stale notification. The narrower wait removed the extra poll
and reduced guest producer CPU, but combined CPU remained inconclusive.
The [December 17 idle comparison](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#idle-physical-results-december-17)
on the updated host cleared compositor and combined CPU and both
latency limits. The producer interval crossed its limit and control
`b9` exceeded 350 µs/frame. The socket hold remained in force until
December 18. Retain all twelve pairs separately from earlier comparisons.
The [placement experiment](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#producer-placement-december-17)
found a repeatable difference between cores in the device-free fixture.
The [physical placement diagnostic](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#placement-stop-december-17)
stopped at `b6` when generation 264 missed the refresh window.
Only two control pairs completed. Preserve the stop and keep
ordinary scheduling for qualification.

First compare old and new paths device-free under idle, one-shot,
bursty, continuous and slow-reader traffic. Count setup and resident
bytes, CPU per operation, wakeups, calls, throughput, latency tails,
cleanup and unrelated-client progress. Verify that an idle connection
causes no recurring work of its own. Compare like-for-like socket and
ring sessions with unchanged workload and grants. Predeclare per-role
cost limits, sample sizes, confidence rules and allowed tail changes
before collecting results. Distinguish startup cost from steady state.

Run the existing owner and guest checks before any physical comparison.
Keep the [t344 regression contract](4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md#immediate-critical-path-for-the-compositor-gap).
The qualified reference was 276.51 compositor plus 48.29 producer, or
324.80 µs per presented frame. The 350 µs combined target alone would
allow a substantial regression. Use a contemporaneous control.

- Check the control and candidate with the actual SDK pins. Confirm
  which path each used. Keep input idle, both displays active, the same
  1920×24 changing panel on HDMI-A-2, ordinary history off and the
  diagnostic checks separate. Preserve the 128-shade proof.
- For a claimed gain use all six orders of control, candidate and niri
  with 2,000 measured intervals each. Report both processes and their
  sum, paired intervals and both p99 deltas. Require strict refresh,
  predecessor release, B6, responsiveness and cleanup checks. Keep the
  target, at most 50 µs added to either mean p99, a positive lower 95%
  bound on combined savings and lower producer CPU for producer changes.
- For compatibility-only changes register a non-regression margin and
  uncertainty rule in advance. A confidence interval crossing zero does
  not establish equivalence. Keep the qualified panel path if evidence
  falls short. Report unchanged paths and unmeasured hosts explicitly.

For this compatibility comparison use twelve fresh pairs on crunch.
Alternate control first and candidate first. Each arm measures 2,000
intervals after warmup. Use the qualified panel control and the candidate
with observer support enabled. Match release optimization, profile
training workload, history, mapped revision 13, serial feedback and
output modes. Record both binary hashes and SDK sources per arm. Keep
observer traffic out of this panel test. Run the full and off held-shade
proofs separately. Require every timing arm to pass strict refresh,
release, B6, responsiveness, cleanup and the combined target.

For compositor, producer and their sum require the upper end of each
two-sided paired 95% Student interval on candidate minus 1.01 times
control to be at most zero (11 degrees of freedom). This caps allowed
combined growth at about 3.25 µs/frame at the qualified baseline.
For each p99 use candidate minus control and an upper limit of 50 µs.
Retain every attempt. A failed or inconclusive comparison held rollout
under the original rule.

Exit with an enabled-by-default, qualified non-image pairing, documented
eligibility and rollback to a known-good release. Demonstrate automatic
selection from both SDKs without a client flag. Rehearse rollback with
new connections and fresh authority. A failed or ambiguous live switch
must close. Keep the physical comparison separate from the December 18
decision.

## Connections

The [one-core decision](../decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md)
keeps role policy in the exports. The [first panel decision](../decisions/nimr6g0p-negotiate-the-linux-panel-control-ring-over-the-authenticated-descriptor-channel.md)
continues to govern v1. The [portable interface direction](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md)
informs later host work under t256. The [general buffer pool](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#general-shared-buffer-pool)
requires its own measured payload and t348 review.
