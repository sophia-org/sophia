---
id: mvbubiv9
date: 2026-10-15
kind: plan
tags: [plan, shell, performance]
---
# Reduce shell 9P allocation overhead against the paired IPC baseline

## Scope and exit



Reduce measured shell 9P allocation overhead without weakening admission,
resource custody, queue bounds or presentation semantics. This is a targeted
prerequisite for t252's shell-path acceptance, not a promotion of t289's broader
engine optimization programme. Requested by niltempus on October 15.

## Current resumption

t331's reduced exit is complete on October 22, 2026. Sophia `0c2f7c096`
implements idle/hold, absolute bursty pacing and its static-background pixel
pattern, retained tiles copied once through reusable slots, and fresh frames.
Six focused peer checks cover the production transport/owner/worker path.
Integration `1db4861` supplies the matching native plans and typed ring joins;
47 focused ring/native/sealed checks, strict xtask Clippy and converter checks
passed. Integration `3c48d82` is now fast-forwarded into niltempus master.
These reuse existing custody/isolation/bounds/resource-release evidence; no
protocol or security requirement was waived.

The successful report is
`~/.local/state/t331/t331-crunch-report-02/{report.json,FINDINGS.txt}`.
Its report SHA256 is
`036cf227038be93a0842915d510275f81cce6b3e868e618a42798055b5098455`.
The capture presented and joined all 2120 fresh frames, including 120 warmup
and 2000 counted updates, with all 2120 source-copy releases recorded. Session
and peer use Sophia `7b13b6cae`; the runner was built at integration `1db4861`
and the pinned integration source is `3c48d82` (its successor changes only the
Python planner). Exact executables, hashes, configuration, process identities,
source commits and build records are retained in attempts 01 and 02.

| Metric, counted frames | Report |
| --- | --- |
| Session CPU | 1350–1370 µs/frame |
| Peer CPU | 260–280 µs/frame |
| Combined CPU | 1610–1650 µs/frame |
| Joined native latency median / p95 / p99 / maximum | 16462 / 16596 / 16627 / 16697 µs |

CPU covers 33.366822 seconds between the peer's recorded CLOCK_MONOTONIC
observations of presented generations 120 and 2120. Those observations match
the typed journal; independent monitor and sampler process identities agree
in a shared zero-offset time namespace. Bounds express CPU tick/read
attribution uncertainty, not confidence intervals; sampler CPU is excluded.
The stricter draw-era planner rejected absent `drm_timestamp_monotonic` log
metadata, so this report explicitly uses peer-observed completion boundaries,
not kernel page-flip anchors. Latency is the existing typed native collector's
submission-to-completion result, not a separate clock-calibration claim.

The selected output was DP-1, 1920×1080, requested 60 Hz (timing 59.940 Hz),
scale 1, VRR off, with a 1920×24 fresh panel and two source slots. Cleanup
receipts confirm success despite openvt's console deallocation warning.
There is no numerical pass/fail threshold or external comparison. Allocation
and broader matrix qualification remain t343; Vello stays parked. t252 also completed its attended input/replacement/rollback exit on October 22;
see its [completion record](jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md#t252--join-and-accept-the-shell-path).

### October 28 — continuous-frame architecture review and next gates

The [continuous-frame CPU plan](4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md)
records the matched `desktop-cpu-04` comparison, the diagnostic pass/stage costs,
and the inconclusive A1 and release-overlap screens. It separates admission
exchanges, repeated owner-pass work, immutable storage/lifecycle cost and fresh
authority checks. There is no established Session CPU floor or aggregate savings
estimate. Existing contracts and the completed t331 exit remain unchanged.

W2's device-free lifecycle proof is closed at signed local `7cc36ebde` and its
policy design corrections at `951ec54df`. niltempus subsequently directed execution
of the follow-up plan: t344 puts W2 wiring, S1 proof/wiring, single-submit peer
qualification, cost attribution and the frame-stream design on the immediate
parallel path. Native launches remain serial and niltempus-owned; no candidate is
promoted by that authorization. Release-overlap completed all four arms with
combined bounds [-55, +25] µs/frame and no promotion.

### October 26 — continuous-update attribution, no production change

Retain the current implementation. The default owned-ring profile identifies
substantial owner/control work but no specific safely removable cost supported
well enough to select a patch for the 10% combined CPU/frame target. This is a
diagnostic result, not performance acceptance or a default-transport change.

`~/.local/state/t331/continuous-frame-cpu-01/` captured owned-ring and managed
DMA controls at nominal 120 Hz with task-clock stacks and syscall tracepoints.
Both completed cleanly, but syscall recording itself appeared prominently in
the stacks. Package `continuous-frame-cpu-02/` therefore retained the exact
Sophia `d9116ff09` binary, peer and owned-ring workload while removing syscall
tracing. The output was DP-1 at actual 119.88 Hz, with a changing 1920×24 panel,
120 warmup and 2000 counted presentations. Capture-profile instrumentation and
task-clock/DWARF sampling remained enabled.

Package 02 remains **failed**: its postflight required zero late CPU sampler
slots across the whole run. The sole late slot was a 10.003351 ms sample gap
starting 16.627 seconds after the counted window ended, during the hold period.
Capture, identities, all 2120 frame joins and native/VT/PAM cleanup passed.
Canonical CPUwin accepted the counted window and its brackets; maximum sample
spacing there was 5.040294 ms. Neither the failed receipt nor its gate changed.

Separate `continuous-frame-cpu-02-recovery/` postprocessed the existing private
recording without another native run. It rechecked loss and exact TGID/time
filtering, retained the late-slot qualification, and reported zero lost samples.
Its 16.683434-second window uses kernel completions of generations 120 and 2120.

| Profiled CPU attribution bounds | Session | Producer | Combined |
| --- | --- | --- | --- |
| µs per counted frame | 885–905 | 485–510 | 1370–1415 |

Task-clock sample periods cover about 99.6% of each CPUwin midpoint; bracketed
schedstat agrees. These are accounting bounds, not confidence intervals. A
lower total than package 01 is not a production saving: instrumentation changed.
The owner thread holds 79.35% of Session sample weight. Custody liveness is
6.13% inclusive; producer readback is 16.70%, including required GPU work,
with buffer-creation symbol matches only 1.21%. Inclusive scopes overlap and
inlining/unresolved driver symbols limit attribution; none is a saving estimate.
No shell-authentication or maintenance deadline expired in the timer window.
Earlier custody-dispatch and publication-batching screens also did not establish
a native benefit, so those changes are not reselected from call frequency alone.

Evidence is the recovery's `analysis/root/{report.txt,findings.json,freeze.json}`
and `analysis/claude/{outputs-audit.txt,read-hashes.sha256}`. Report SHA256:
`80f289a6240b3ae60f54cc14162643c16f1c0b6fc63cf949d1cdfc131cc7995b`.
The independent audit found no blocker. Perf's Session report event count differs
from filtered-script weight by about 1.6%; analysis uses the validated script
weights. No visual qualification or production performance improvement is claimed.

### October 25 — quiescent portal workers qualified

Keep `d9116ff09`: idle portal file and transfer workers now wait for work or
shutdown, with EINTR-safe 9P waits. Active connections retain their 5 ms service
cadence and existing transfer deadlines. No protocol or authority change.

`~/.local/state/t331/portal-idle-01/` compares baseline `560b0aa` with that
candidate in four static ABBA runs. Both use Lom `32e0bab`, Provlita `01035e62`,
DP-1 at nominal 60 Hz, no input, no perf and no client work counters. Each CPU
window lasts approximately 60 seconds after warmup. All four passed lifecycle,
identity, workload and VT/PAM cleanup checks; Claude's independent audit found
no custody or control discrepancy.

| Idle Session CPU, mean of two runs | Baseline | Candidate |
| --- | --- | --- |
| CPU attribution interval, ms/s | 8.0827–8.7493 | 5.5824–6.2489 |
| Midpoint, percent of one core | 0.8416% | 0.5916% |

The midpoint reduction is 29.71%, saving about 0.25 percentage points of one
core. The saving interval is 1.8337–3.1669 ms/s. These are tick/read attribution
bounds, not confidence intervals. Both candidate repetitions improve; this
does not establish an active-rendering or portal-transfer latency benefit.
Lom, Provlita and WM each gained zero observed CPU ticks in all four windows,
with nonzero conservative upper bounds. Render counters stayed flat, while
the owner still selected the shell-authentication deadline about 49.63 times
per second. That remaining wake source and its CPU cost are separate work.

Evidence: `analysis/root/report.txt`, `results.json`, `analysis-hashes.sha256`
and `raw-hashes.sha256`; independent audit: `analysis/claude/audit.txt`.
The original 91-entry manifest and 287 input pins still verified after capture.
Offline validation passed workspace tests, the all-features Session library
suite, strict Clippy for both changed crates, formatting and the source-layout
audit. Real signal delivery was not exercised; EINTR tests inject syscall
results. Native interaction and active-transfer qualification remain separate.

### October 22 — startup permissions repaired

Attempt `~/.local/state/t331/t331-crunch-report-01/fresh/run` failed before
Session/sampler startup with `Io(UnsafeMode)`: the prepared desktop profile was
mode `0664`. The VT/PAM receipts prove normal cleanup and tty4 restoration; this
is not a rendering or CPU measurement result. The failed evidence is retained.

The replacement is `~/.local/state/t331/t331-crunch-report-02/`. Its inputs were
created under umask `077`, with desktop profile and peer configuration `0600`.
Sophia's exact prepared argument vector with `--validate-session-args` and the
runner's environment-readback variables returns
`sophia_live_session_args schema=1 status=accepted arguments=13`. Diagnostic and
launcher pin checks also pass. All binary/source pins are unchanged; there was
no rebuild. The next command is
`bash ~/.local/state/t331/t331-crunch-report-02/run-report-remote.sh`.
No successful native report is claimed yet.

## Current exit — accepted October 21, 2026

Niltempus approved replacing the earlier exit gates to keep t331 and t252 on
the critical path. This section supersedes the numerical and matrix requirements
below; old failures remain evidence and do not become passes.

t331 closes when:

1. The production owned-ring path and typed measurement runner support all four
   workloads: idle, bursty, retained and fresh, with the pixel and pacing shapes
   defined below. Preserve exact resource, candidate and completion identities.
2. One native performance run on crunch reports CPU and latency, with its source,
   executable, configuration, workload, process scope and measurement interval
   recorded. This is report-only: no numerical performance pass/fail gate and no
   repeated campaign to obtain a better result. State missing measurements and
   uncertainty honestly; do not label an invalid join a successful run.
3. The changed paths retain custody, isolation, bounded queues and resource-release
   correctness. Reuse applicable existing evidence and run focused checks for
   changed behavior rather than repeating unrelated suites.
4. Integrate the changes and record the result and remaining limits here before
   completing the task. Closing t331 does not close t252's desktop acceptance.

The x13/120 Hz matrix, full Wayland/XLibre comparison and numerical performance
qualification move to [t343](#t343--deferred-performance-qualification).
They do not block t331 or t252. Vello promotion is not a prerequisite for either.
Protocol deadlines, admission and security limits are unchanged; task acceptance
changes do not require rewriting historical SDK snapshots.

### t343 — Deferred performance qualification

**Cancelled on 2026-12-27** by niltempus. It would measure the old pixel path of the shell on more machines, and t461
and t492 replace that path with a measurement of their own.

After t252, qualify the broader shell-image performance envelope: x13, 120 Hz,
matched Wayland and composited XLibre references, and explicit numerical CPU,
allocation and latency limits. Freeze the method and limits with niltempus before
scoring. Reuse retained evidence only where source and workload identities match;
retain earlier failures and distinguish fresh observations from historical data.
This follow-up owns the numerical and matrix qualification formerly required for
t331/t252, including the historical B9 targets. It does not retroactively turn
the report-only crunch run into a performance pass.

## Earlier performance-direction amendment — October 21, 2026

The current exit above supersedes this amendment's acceptance matrix and
numerical-gate requirements; its comparison methodology remains context for t343.

Niltempus explicitly replaces t331's four IPC +10% acceptance gates with
Wayland/XLibre external reference rows. This supersedes the unchanged-IPC-gate
requirements in the historical entries below, including the earlier October 21
proposal to keep IPC as a regression floor. IPC remains an **ungated diagnostic**
with the same peer and owner obligations; retain all old failures and evidence.
No existing result becomes a pass by changing this decision.

The t331 bar is work per delivered shell-image frame against River (or another
qualified wlroots compositor) and XLibre under equivalent visuals, cadence,
throughput and buffer ownership. Report Session/owner CPU and client CPU
separately, with process identities, interval bounds, delivered counts, latency
and spacing distributions and faults. Compare each external reference separately,
not their average or whichever happens to be slower. Repeat on crunch and x13;
never transfer absolute cost between machines. Battery/headroom motivates removal
of per-frame file lifecycle work; neither these active-frame measurements nor
unchanged 20 ms authentication cadence establishes idle battery performance.

**Numerical acceptance remains open.** Claude/Muse propose an opening server
and client CPU multiple R=2.0 and p50/p95 latency within one refresh; these are
proposals for niltempus, not adopted limits and not values to tighten after
seeing a result. Freeze quantities, references, intervals, pacing equivalence,
minimum delivered count, uncertainty rule and R values before scoring. A pending
threshold is no passing verdict. IPC percentages must not decide the new gate.
Until the external recipe and numerical amendment are finalized, the old xtask
comparator verdict is historical diagnostic output only. The shared shell-file
budget/spec copies and gate code must be updated consistently before acceptance;
this plan files the authorized t331 decision without silently editing vendored
SDK contracts or claiming that integration is already complete.

External rows price the pixel path. Their cooperative mutable buffers and
release events differ from Sophia's immutable owned resources and evidence,
identity, epochs, revocation and expiry. Report those differences with every
result; preserve all Sophia correctness, authority and custody obligations.
X Present, presentation feedback, buffer-safe completion and client receipt
must not be silently mixed into one presentation-latency distribution.

Whole-desktop wmbench is a separate t289 comparison: Sophia / XLibre / River,
with X compatibility clients on Sophia and the native Wayland backend on River.
It does not gate the shell 9P image path. Use the common supported workload rows,
record “not done” for unavailable protocols, and pin builds, heads, modes and
complete desktop PID accounting. The prepared native retry needs current-master
receipts before use. No matched native external or three-way result exists here.

The joint Claude wB:pH / Muse wB:pJ handback supplies uncommitted standalone
clients and a draft accounting recipe, not qualified runs. This lane owns
receipt verification, correction, headless protocol smoke and seated recipe
integration. In particular, received bulk arms differ (visible Wayland surface
versus offscreen X copy), the Wayland bind needs a second registry roundtrip,
and the received journal parser cannot parse its spaced clock note. Measurement
windows and presentation source validation also need hardening before gating.

### Fresh-lifecycle matrix addendum and received-tool review

The subsequent joint handback selects `lifecycle=fresh` on all gated arms;
reuse is a separate, currently ungated matrix for external practice and B.
Use two buffers to match the current Sophia peer, identical pixel workloads,
heads/modes and GPU-backed composition. Compare fill-start to presentation;
report submit-to-presentation and pacing separately because permit placement
and producer preparation differ. Keep the missing Wayland WRITE seal explicit.
The native recipe must attest these axes; a matching journal header is not
proof that every arm performed the same work.

Twenty rev-4 source hashes were verified and frozen at
`t331-d4-owned-copy-20261021/external-bar-handback-02`. Integration is in the
separate niltempus worktree `measurement/t331-external-bar`, under
`tools/external-bar`; source and headless-smoke findings are filed in its
`docs/desktop-comparison.md`. Both fresh and reuse Wayland protocol smokes pass
8/8 feedback rows on device-hidden headless pixman River 0.3.7 after fixing the
bind roundtrip, feedback destruction and missing fresh-path fallocate. These
are not native GPU or performance observations. River 0.5 needs a separate
layer-shell-aware WM, so the delivered empty-init recipe is not sufficient.

Outstanding matching work includes explicit output selection/configured bounds,
common counted-frame shade generations, bulk visibility (currently visible on
Wayland but offscreen on X/Sophia), and synchronized post-warmup CPU intervals.
Composited X requires a final-composition presentation observation: client
Present completion on a redirected window is not by itself proof of xcompmgr's
scanout. The current reporter is explicitly diagnostic-only; no numerical gate
is scored. Its Sophia converter preserves counter bounds as bounds instead of
substituting an upper bound for client getrusage or inventing major-fault counts.
The R choice remains pending with niltempus, as requested in conversation.

## Task details

### Four-workload external bar and runner choice — October 21

Niltempus approves idle, bursty, retained and fresh as the gated t331 external
workloads. Idle, bursty and retained describe ordinary CPU-backed shell use;
fresh is the worst-case bound, not the headline. Fast dynamic GPU-buffer work
remains in t289/t339. Each workload must match across Sophia, Wayland and
composited XLibre. IPC remains diagnostic. Numerical R values remain unset.

| Workload | Matched work | Proposed measured quantities |
| --- | --- | --- |
| idle | One presented panel, then a 60-second quiet measurement window | Server CPU/s, server voluntary/involuntary context switches/s across all threads, client CPU/s |
| bursty | Whole fresh 1920×24 storage at absolute 250 ms intervals; only the rightmost 96×24 pixels change visibly | Server/client CPU per update and per second; fill-start to presentation |
| retained | Eight 240×24 tiles filled once with generations 1–8, rotated by submission index each vsync | Server/client CPU per frame and per second; pacing to presentation; D3 cache on gated, off reported |
| fresh | Whole new 1920×24 content each vsync | Existing fresh quantities, reported as the worst-case bound |

**Runner choice is (b), before any bursty/idle run:** add schema-4 and idle
support to the typed niltempus runner in `measurement/t331-external-bar`.
`sophia2journal.py` stays downstream of its validated native join, preserving
exact resource/candidate identities, kernel timestamps and complete-head
requirements. Direct peer configuration plus an unvalidated converter is not
an alternative acceptance path. No bursty/idle run has been made here.

The received rev-5 files and two peer changes were hash-verified and frozen at
`t331-d4-owned-copy-20261021/external-bar-handback-03` (23 receipted sources).
Receipt verification does not qualify the new implementations. Preserve the
integration lane's parser/refusal and presentation fixes when importing them.

Corrections required before measurement:

- Bursty's received whole-frame changing shade contradicts its small damage
  rectangle. Keep pixels outside that rectangle constant in every fresh buffer
  on every arm; initialize each X back pixmap completely before partial updates.
  Fill the whole producer buffer on every update, as approved. Sophia still
  uploads the whole resource; compare this actual behavior with correct partial
  damage on the references. Capture pixels to verify equivalent visuals.
- An idle window from first presentation +2 s to +62 s requires the reference
  clients and Sophia peer to remain alive beyond +62 s, with a teardown margin.
  The received 60-second sleeps do not cover that window. Anchor sampling on
  validated presentation; retain source timestamps and actual sampling brackets.
- Context switches are not wakeups. Keep voluntary and involuntary counts and
  thread identities; thread creation/exit can invalidate a simple difference
  of live-thread sums. Refuse or explicitly mark incomplete coverage, never
  report missing threads as zero. Neither quantity alone proves battery life.
- Schema 4 declares an interval but does not record the actual scheduled due
  timestamp. Upload start is observed work, not necessarily its deadline. Add
  schedule evidence before labelling a bursty pacing column as due time.
- Retain the previous matching requirements: pinned output/configured geometry,
  actual generation values, synchronized CPU windows, correct final composed
  presentation evidence and explicit software/GPU qualification.

### Approved owner-service optimization — October 18

After reviewing native syscall evidence, niltempus explicitly approved service
scheduling changes and directed implementation. This extends the earlier
investigation-only scope to bounded publication batching inside the existing
component-service callback. Preserve input/role order, force progress at journal
capacity, flush before callback return, retain every operation/delivery check
and every actual wire service's authentication polls, and preserve callback
failure classification. Do not cache custody, suppress waiting-read retries,
change authentication cadence, or change ACK/deadline policy.

Add comparator-only service/retry counters, implement and validate batching,
then replace temporary output-observation vectors with the existing bounded
16-output capacity in a separate change. Carry shared changes onto both
comparator paths without restoring IPC in production. Use separate unprofiled
CPU and allocation pilots for each signed slice before the unchanged full
qualification matrix. This approval does not alter any t331 exit threshold.

The controlled native service-ledger pair subsequently showed approximately
seven flushes per frame with batching both enabled and disabled, with unchanged
read/write request counts. The cost pilot showed no CPU benefit. Publication
batching is therefore retired under the rule to remove unproven changes;
inline output observations and the comparator-only diagnostic ledger remain.
See the owning investigation's October 18 service-ledger results. The four
cost gates and latency qualification remain open.

### t331 — Reduce shell allocation overhead

On October 17 niltempus accepted leaving the panel allocation result red while
descriptor work proceeds. This is permission to proceed, not a passing result
or a changed threshold. t331 remains open; all four +10% gates
(panel and bulk CPU/MiB and allocations/frame) must be rerun after t338 under
the existing accounting method. Per-request allocation attribution and the
journal-read-pairing investigation remain required t331 work and may proceed
independently of the completed t338 implementation. The failed B2/B3 pilot
remains the latest native IPC gate evidence.

On October 17 niltempus accepted closing t338 with its report-only native
panel CPU pair and left repeatability/performance qualification here. The
[retained t338 result](x6jp929h-review-shared-lock-and-shell-image-descriptor-custody.md#current-resumption)
compares files bytes with per-frame fresh sealed memfds: sealed used
10.34–10.61% more Session-plus-peer CPU in that single pair. These are counter
bounds, not confidence intervals. There is no IPC arm, allocation measurement
or passing t331 verdict. Preserve this regression as evidence; balanced
restarted trials and the existing workload/rate/condition gates remain required.

The paired debug diagnostic records 821–851 allocation operations per frame
on files versus 250–271 on IPC for its small bar workload. With the 4 MiB
transfer probe enabled, the bounds are 21,498–21,538 versus 8,288–8,300.
These count Session and peer Rust allocations plus reallocations. They establish
a profiling target, not a native B9 verdict or whole-desktop cost measurement.

1. Attribute the excess to concrete client, codec, export or owner call paths
   using matched workloads and bounded profiling. Keep baseline artifacts and
   raw unsuccessful runs. Separate the small-bar and bulk-upload results.
2. Reduce avoidable allocation and copying at their actual owners. Prefer
   bounded reusable storage or borrowed data only where ownership permits it.
   Do not hide allocations by moving them into uncounted foreign allocators,
   other processes or unbounded caches, and do not disable client features.
3. Apply production fixes to production and carry the same fixes onto the
   isolated comparison branch. Never merge the restored IPC adapters into
   production. Preserve independent protocol checks, malformed-input refusal,
   authentication, revocation, backpressure, retained pixels and final release.
4. Use the owner-accepted [Session-plus-client accounting scope](../../sophia-shell-files.md#cost-accounting-scope-accepted-october-15-2026)
   and freeze the runnable campaign before acceptance. Measure exact bytes, all offered frames and
   complete outcomes, with separate instrumented and latency runs.
5. Demonstrate allocations/frame and CPU/MiB within IPC +10% under that accepted
   method on matched optimized native runs. Preserve conservative bounds;
   overlapping bounds remain inconclusive. Verify the unchanged t252 upload,
   demand and presentation budgets, including both refresh rates. Record exact
   revisions, artifacts, environment, per-pair results and retained evidence.

The performance evidence may also satisfy t252's B9 gate. Closing t331 does not
close t252's separate lifetime/input, desktop-selection and rollback gates.
Task state and execution order remain in todo.md.

## Implementation sequence

### Immutable Shared Buffers — October 18

niltempus confirmed that clients unable to use the sealed channel need not be
supported. The [accepted amendment](../decisions/qujwzrdz-admit-shell-content-through-a-negotiated-descriptor-channel-beside-the-9p-wire.md#accepted-amendment--immutable-shared-buffers-october-18-2026)
selects Immutable Shared Buffers (ISB), backed by sealed memfds, for every
production shell and lock CPU image upload.
Remove byte fallback and byte-only compatibility rather than maintain a size
threshold or adaptive transport choice. The migration is published in Sophia
`5632d5423c9344c709810e00697a3d464cad5600`; the subsequent mapped-builder import
is `810223d79d9d34f86c06c2509bfdd3c8ac1e19ae`. SDK, client and export evidence is
in the [current investigation](../investigations/2o32e7ui-which-plan-9-implementation-techniques-can-reduce-sophia-shell-costs.md#current-resumption).
This completes neither t331's native cost gates nor its latency qualification,
and does not reopen t338.

1. Inventory production shell and lock byte-upload entry points, SDK APIs and
   actual client call sites. Require sealed capability and ChannelReady at
   image setup, and make absent or failed channels explicit errors. Preserve
   role grants and metadata-only clients; do not infer image authority from a
   revision number alone.
2. Migrate both SDKs in their independent repositories, then import signed
   snapshots and migrate production clients. Remove byte-upload and fallback
   APIs and server dispatch/storage once their callers have moved. Preserve
   control records such as cancellation and retirement that the sealed path
   shares. Do not patch vendored snapshots or reuse retired record numbers.
3. Replace production fallback controls with required-channel refusal and
   recovery controls. Cover absent/malformed discovery, ChannelClosed before
   Source and during validation, cancellation, timeouts, epoch replacement,
   revocation, retained pixels and final release. Keep lock coverage independent
   of image failure. Prove the normal owner path through both SDKs and verify
   that removed byte-upload entry points cannot admit production images.
4. Keep byte and IPC implementations only where needed by the isolated
   comparator and retained historical evidence. They do not require production
   compatibility switches. Preserve all frozen plans, captures and unsuccessful
   arms; never reinterpret an old bytes capture as sealed.
5. Attribute per-request allocations and repeated service work on the sealed
   and common control paths, then remove measured avoidable work. Keep the
   journal-read-pairing investigation. The four existing CPU/MiB and
   allocations/frame gates compare the production sealed files path with IPC
   on matched panel and bulk workloads; thresholds, accounting, latency budgets
   and acceptance sampling rules remain unchanged. New native runs are prepared
   only for a concrete optimization or qualification question.

The October 18 report-only pilots are retained under
`~/.local/state/t331/{panel-pilot-01,bulk-pilot-01,large-surface-pilot-01}/pilot-report.json`.
They show fewer allocations with sealed than files bytes in all three workloads,
and lower combined CPU than IPC for the bulk and large-presented workloads.
The small-bar gaps remain. These pilots do not satisfy the full acceptance
matrix or establish a single cause of the cost. Corrected process-attributed
profiles and counter replay are under
`~/.local/state/t331/attribution-followup-20261018/`; use
`corrected-profiles/`, not the superseded schema-1 profile reports.

### Follow-up: remove Rust's canvas-to-memfd copy

Removing Rust's canvas-to-memfd copy remains an optimization, tracked under t331;
the ISB naming and architecture change does not implement it.
The current benchmark peer fills a reusable canvas and the Rust SDK copies its
contents into the memfd with `pwrite`. A mapped builder could let it draw directly
into the future ISB backing before sealing, removing that preparation copy. The
C builder already provides this writable-mapping boundary and unmaps it before
sealing. Any Rust implementation must preserve bounded ownership and complete
write exclusion before admission; this is a proposed optimization, not a measured
saving or a reusable mutable pool.

1. Add a bounded writable-mapping builder in the independent Rust SDK, then
   migrate the producer to fill that backing directly. Finalization must end
   every writable view and unmap it before sealing and offering the descriptor.
2. Match the C builder's custody contract. Cover exact size and pixel contents,
   successful seal enforcement, and mapping/descriptor cleanup on failure or
   abandonment. Verify that finalized storage cannot regain a writable view.
3. Compare the complete preparation and upload path with the retained baseline,
   using identical pixels, dimensions and cadence. Keep creation, filling,
   sealing and validation inside the accounting; report producer and Session
   costs separately. Removing a copy does not itself prove a performance gain
   or end-to-end zero-copy rendering.

Immutable accepted-resource reuse remains part of the content model. A changed
image still gets a fresh sealed source; mutable pools and DMA-BUF retain their
separate design and custody gates.

### Journal-read pairing evidence — October 17

For a steady submission, pairing means the events-file replies carrying its
Submitted receipt and its outcome, and the ACK writes acknowledging those
replies. A joined reply carries both; a split receipt arrives before a later
outcome reply. Report reads and ACKs per frame, records per read and joined or
split counts per submission. Match submission and journal sequence identities;
byte lengths alone cannot establish those joins.

The retained `t331-b3-20261017/ordered-candidate-01` device-free traces contain
643 panel event-read requests and ACK writes for 321 submits, and 1027 bulk
requests and ACK writes for 513 submits. Each final read has no sent reply:
the completed reply counts are 642 and 1026. Equal aggregate request/ACK counts
therefore do not prove a one-to-one read/ACK join. The 320 panel and 512 bulk
replies of 48 bytes are consistent
with lone Submitted receipts. That classification is inferred from sizes, not
decoded record identities. The 65,525-byte requested reads rule out a small
client read-size limit in those runs. This is neither native-load evidence nor
a measured cost per pair.

The trace lacks journal-append timing, so it cannot show whether an outcome
was already available when a receipt-only reply was encoded. A diagnostic
extension needs append sequence ranges, read-delivery ranges and completion
triggers, with deterministic same-turn and later-turn outcome controls.
Per-request allocation attribution remains separate. No change to read
completion timing, ACK policy or batching is authorized by this definition.

### Approved queued submit and pixel-write window — October 17

niltempus approved the [B2/B3 plan](nfe0blnb-queue-shell-submit-and-pixel-writes-within-existing-custody-bounds.md)
and directed implementation after reviewing the capture-first sequence. Record
the prepared first-slice native results before changing either SDK. Then queue
submit behind the final confirmed-prefix record fragment and add up to four
outstanding pixel writes for the same live resource, in separate signed changes.
The [accepted amendment](../../sophia-shell-files.md#queued-shell-writes) preserves
custody, fences, deadlines and existing budgets. Both SDKs must pass independent
tests and vendor gates; C retains its confirmed-ACK barrier and borrowed-buffer
lifetime. Use matched pilots for each change before the unchanged full matrix.
This supersedes the earlier prohibition on these two scheduling changes only.
Larger chunks, changed ACK policy, independent-resource concurrency and desktop
installation remain outside the approved scope.

### Approved reusable writer and cumulative ACK slice — October 17

The subsequent B2/B3 amendment above extends this slice only after its frozen
native capture. The following sequence records the reusable-writer work.

niltempus approved the replacement plan and directed implementation. The
[accepted decision](../decisions/7mls2e2q-reuse-a-shell-transaction-writer-without-changing-custody.md)
and [normative amendment](../../sophia-shell-files.md#reusable-transaction-writer)
authorize an optional `transaction-reuse` node and independent C/Rust support.
They supersede the earlier prohibition on retaining a transaction writer only;
upload-fid reuse, concurrency, higher limits and desktop installation remain
outside this slice.

1. Carry production `116075541` and its SDK pins onto the isolated comparator.
   Keep restored IPC there. Preserve unrun CPU-20 as superseded preparation.
   Validate both wires, record a fresh deterministic request ledger, and freeze
   four CPU plus four allocation baseline arms before attended capture.
2. Attribute allocations by request kind and owner pass. Separate constructed
   objects from allocation calls, request count from dependency waits, and both
   from measured CPU. Current sources, not batching-14 alone, select the targets.
   Record owner passes per frame on both wires and attribute them where observable
   to setup, record write, submit, pixel write, flush-only work or frame cadence;
   retain unattributed passes rather than inferring causes from totals.
3. Implement the reusable writer under the existing transaction allowance.
   Keep legacy behavior, exact custody and replay, permanent expiry fencing,
   bounded buffer reuse, and equivalent SDK discovery/error behavior. Test old
   clients against the new export and new SDKs against an export without it.
4. Separately coalesce automatic ACKs in both C and Rust at existing drive boundaries: before the
   next transaction and before sleeping or yielding with eligible progress.
   Preserve manual control, snapshot holds, budgets and the covering ACK barrier;
   add no delay timer or benchmark-only policy. Measure any reduction.
5. Publish signed SDK commits and import exact snapshots through their gates.
   Prove each slice deterministically, then use fresh matched native pilots.
   Run the unchanged full matrix only after passing pilots. Preserve failed
   arms, exact presentation joins, independent accounting modes and all budgets.

The historical ledger predicts 15 fewer panel requests and 24 fewer bulk requests
from writer reuse alone, not a guaranteed CPU or allocation pass. If the pilot
still misses +10%, publish the remaining attributed costs before another slice.
Aim to beat IPC without changing the ceiling. Pending-read deferral, speculative
submit, larger canonical chunks and per-pass polling changes remain investigations,
not implementation permissions in this amendment. t252's other gates and t289
remain separate. Native capture still needs an attended, coordinated window.

### Approved relay and writer-setup slice — October 16

The owner approved this bounded extension after progress-12 showed repeated
Session service between dependent requests. First, serve launch relays from
the owner's readiness observations and their deadlines. Keep custody,
revocation and retirement checks on every pass; use one aggregate readiness
sample when immediate work bypasses the owner's wait. Test idle relays,
completion wakeups, expiry, peer closure, replacement and all 64 slots.

Second, queue fresh writer walk and open requests together in the Rust SDK.
Wait for both successful replies before payload and retain a sequential
fallback at the existing capacity limit. Preserve upload admission,
sequential writes, write-before-submit, Submitted/ACK barriers and clunk
semantics. This explicitly permits the SDK scheduling and shell request-order
clarification needed for this slice; it does not permit general concurrency,
cached upload fids, new threads, raised limits or desktop installation.

Keep the relay and SDK changes in separate signed commits and carry shared
fixes onto both comparator wires. Isolated progress counters must distinguish
relay dispatch, idle skips and expiry work. Prepare fresh progress, CPU and
allocation pilots before the unchanged full native gate. Diagnostic counts
alone cannot close t331 or establish a performance win; t332 remains an
investigation.

### Earlier allocation and measurement sequence

The owner authorized this plan on October 15 and asked that 9P beat IPC, not
merely stay within +10%. Aim for lower CPU/MiB and fewer allocation operations
per frame on both workloads; claim a win only when the 9P upper bound is below
the IPC lower bound. The acceptance ceiling remains +10%.

1. Audit the measurement code before attributing its costs to production.
   Test snapshots, record formatting and steady-state sampling for allocation
   overhead. Replace benchmark JSON value construction with typed records;
   preserve every required event and reject oversized records before writing.
   Keep the native panel and panel-plus-4-MiB baselines as instrumented evidence.
2. Add a separate CPU-only comparator using the ordinary allocator, plus a
   separate bounded profiling build. Identify every mode in prepared plans and
   reports; reject mixed modes. CPU-only reports cannot claim allocation results,
   and profiling cannot supply acceptance arms. Align phase observations with
   the workload interval; never add overlapping scope totals or describe process
   allocations observed during a scope as exclusive stack attribution. Do not
   subtract estimated measurement overhead or change the accepted cost scope.
3. Prioritize Session after the native results attributed about 98% of the
   instrumented allocation gap to that process. Borrow readiness into inline wait
   storage, compare complete indicator facts before cloning, borrow action views,
   and reuse output bounds and reservation storage. Skip encoding identical,
   previously validated launch contexts. Preserve service order, deadlines,
   revocation, retained claims and all descriptor interests. Apply shared fixes
   to both comparator wires. Address upload-buffer copies only if the remaining
   measurements justify that next slice; do not introduce a new scheduler or
   transport thread, raise limits, cache upload fids or change SDK/wire contracts.
4. Measure each change independently. Run affected partial-I/O, EAGAIN,
   cancellation, disconnect, Submitted ordering, stale binding, malformed
   chunk, pixel validation, deadline, saturation, slow-reader, retained-pixel
   and final-release tests. Preserve independent C/Go checks where affected.
   Publish signed SDK changes through the normal vendor gate and carry shared
   owner fixes to both comparator paths. Revert unproven or regressive changes.
5. Run a short matched native comparison before the full campaign. Then run
   native acceptance at 1080p, scale 1, VRR off, at 60/120 Hz, idle and
   under 16 bounded CPU workers with all CPUs available. Use three independently
   restarted pairs per condition/workload, files first in pairs 1/3 and IPC
   first in pair 2. Cost arms use 1,000 frames without warmup exclusion;
   latency arms retain 100 warmup plus 1,000 measured frames. Every pair must
   pass; pooling cannot hide failures. Retain failed arms, exact kernel joins,
   all timeouts and wrapper recovery. Do not replace failed runs under the same
   campaign identity. Keep all existing upload, permit and presentation budgets.

If these slices still miss the native target, report the remaining measured
costs and propose a separate architectural change. Do not relax the limits or
expand silently into t289. Native runs require coordinated attended windows;
the optimization plan does not authorize changing the installed desktop.

## Approved allocation and copying slice (October 16)

Keep upload ordering unchanged. Borrow enabled-head observations instead of
collecting temporary index lists; retain owned lists for mutation paths. Store
the frame-service reducer's sets inline under its existing 16-output limit,
preserving validation and effect order. Verify allocation changes independently.

In the SDK, advance cursors after ordinary sends and acknowledged upload bytes;
compact ordinary output only when an append needs room. Preserve the secret
write's reserved storage and scrubbing path. Move outbox payloads into the active
file operation while retaining their tickets and full admission charges until
settlement. Preserve all limits, retries, terminal classification and control
reserves. Keep the pipeline's owned copy required by its borrowed-slice API;
new payload-ownership APIs and vectored output are outside this slice.

Run deterministic byte/custody tests and the signed SDK vendor gate, then a
fresh matched native pilot with separate CPU and allocation arms. Shared native
changes must reach both comparator wires. Do not install or restart the desktop.
The [concurrency investigation](../investigations/gjov8u9g-can-independent-shell-uploads-progress-concurrently-without-weakening-custody.md)
remains candidate research after the measurements, not an implementation step.

## Approved readiness handoff (October 16)

Reuse Session's actual poll result for a connected shell export with one admitted
socket and no listener. An opaque, consumable observation records the server,
connection, service generation, subscribed interests and returned wake/socket
flags. A changed identity, generation or interest set requires the existing
nonblocking poll. Turns, flushes, adoption and listener changes invalidate old
observations; exhausted generations disable the shortcut.

Session retains at most one observation per component, tagged with its slot and
grant. Immediate authority work produces none. The next input pass consumes it
once and discards leftovers, including when component service is skipped.
Negotiation and standalone service retain their existing polling. Authentication,
delivery guards, deadlines, budgets, output flushing and upload order remain
unchanged. Readiness grants no authority; later input and wakes stay level-ready.

Verify real poll counts with test-only instrumentation, stale observations,
replacement connections, multiple components, late input/wakes, cancellation and
backpressure. Carry shared changes to both comparator wires, then run eight fresh
CPU/allocation arms. Retain the optimization only if repeated matched results
show a benefit. This slice neither closes t331 nor authorizes upload concurrency.

## Approved journal scratch experiment (October 16)

The owner approved proceeding with bounded reusable journal storage after the
copy audit. Add an optional buffered-read export method with the existing read
method as its default. Enable it for shell event reads through the authentication
adapter. Retain at most one connection-owned payload buffer, with capacity no
greater than the negotiated read limit; release it on version reset and close.
Encode into the existing owned output before recycling the payload. Preserve
all admission, acknowledgement and delivery checks, including partial writes.

Verify warmed allocation counts, pending/error/oversized results, queued reply
independence, reset and revocation. Carry the same implementation to the
comparator. Account for retained scratch separately from journal and output
storage. This experiment does not authorize direct output encoding, SDK vectored
ownership, concurrency or an installed-desktop change. Native benefit still
requires a fresh attended comparison.

## Connections

- [Maintained Plan 9 comparison](../investigations/2o32e7ui-which-plan-9-implementation-techniques-can-reduce-sophia-shell-costs.md): pinned rio, Go p9 and diod audit, completed-read allocation fixture and remaining copy candidates.

- [Bounded upload concurrency investigation](../investigations/gjov8u9g-can-independent-shell-uploads-progress-concurrently-without-weakening-custody.md#t332--investigate-bounded-upload-concurrency): candidate research after t331 measurements; no upload scheduling change in this slice.
- [Measured evidence and pending accounting proposal](../investigations/lvlbjomq-qualify-the-shell-file-path-against-current-owners-and-independent-clients.md#accounting-method-proposal-october-15).
- [Unchanged shell budgets](../../sophia-shell-files.md#budgets).
- [t252 acceptance](jlftaw00-migrate-desktop-roles-to-a-daily-driver-9p-control-bus.md#t252--join-and-accept-the-shell-path).
- [Later engine CPU work, t289](7habxzm4-next-sophia-cpu-reductions-under-real-animated-workloads.md#t289).
