---
id: 4rifczhw
date: 2026-10-28
kind: plan
tags: [plan, shell, performance, custody]
---
# Reduce continuous-frame CPU without weakening custody

## Scope and exit

Reduce Sophia's CPU per completed frame for the changing 1920×24 owned-ring
panel without weakening immutable acceptance, admission, authority freshness,
revocation or release-after-last-lease. niltempus requested this plan on October 28,
2026, after the matched desktop comparison and the architectural review with
Muse and Claude.

This follows the [t331 evidence and t343 qualification plan](mvbubiv9-reduce-shell-9p-allocation-overhead-against-the-paired-ipc-baseline.md)
and informs [t289's broader animated-workload work](7habxzm4-next-sophia-cpu-reductions-under-real-animated-workloads.md).
It does not reopen their completed exits or replace `todo.md` as the task ledger.
The exit is a separately qualified improvement, or a documented no-change result
for each selected mechanism. A profile share is not a savings target.

## Explicit panel retirement on revision 10

The shipping mapped control ring can return a 48-byte `Submitted` receipt
while the role owner still has to publish the 74-byte `ResourceReleased`.
Candidate `fb7feeffa` lets a pending reader with room for both receive
them together when the resource can be released in the same owner visit.
The ordinary role owner still checks the grant, storage leases and credit.
A short reader receives two replies. A held lease lets the peer observe the
receipt first and delays release until the consumer drops its lease.

In the ready mapped-ring fixture the shipping host fulfilled the two reads
in two distinct owner passes. The candidate fulfilled one 122-byte read in
one pass. The peer that ACKs each batch sent two ACKs on shipping and one
on the candidate. These counts cover delivery of the target records in the
fixture. The native comparison below measures process CPU. Total Session
visits per desktop frame remain unmeasured.

The prepared comparison runs six blocks on HDMI-A-2 at 60 Hz with a
changing 1920×24 panel, 2,000 counted intervals per arm, and all six orders
of shipping Sophia, the candidate and niri. Both Sophia arms use the same
explicit-retire workload and shipping Rust SDK. Use the paired combined
Session and producer CPU saving per presented frame. Promote only if the
two-sided 95% interval lies above zero, the mean paired increase in
fill-to-peer-terminal p99 is at most 50 µs, and every arm passes custody,
cadence and cleanup checks applicable to its stack. Report niri server and
client CPU separately. Its presentation-feedback latency has a different
endpoint. The prepared inputs, launcher and fixture counts are under
`~/.local/state/t331/retire-journal-QyZG76vy/`.

On November 29 the installed control acquired seat0 on tty4, then libseat
returned EPERM twice for card1. The sampler never bound, the watchdog ended
the attempt and PAM restored tty4. The candidate and niri did not run.
The November 30 retry in `~/.local/state/t331/rj-02/` uses native Void
release builds of the same two Sophia revisions with the same feature set.
The earlier `cpu-pixel-profile-02` campaign qualified this host-library
combination after a similar refusal. Library linkage is a known difference.
The cause of the access refusal remains unresolved. Compare the source
revisions under Void and label the resulting totals with that build context.

**November 30 result.** All 18 Void comparison runs qualified and restored
tty4. On the changing panel, combined CPU per presented frame averaged
920.55 µs for shipping source, 898.47 µs for the candidate and 395.76 µs
for niri. Five of six blocks favored the candidate. The paired saving was
22.08 µs/frame (95% interval −1.46 to 45.61). The mean p99 increase was
20.17 µs, within the 50 µs allowance. The CPU interval crossed zero, so
retain candidate `fb7feeffa` on its branch and exclude its estimated
saving from shipped totals. The raw inputs reproduced the saved results
in `~/.local/state/t331/rj-02/result.json`.

### Session owner hotspots and next implementation

The November 30 rj-02 process clocks put the shipping Session at 738.47
µs/frame and niri at 354.22 on the changing panel. Joining interior
owner snapshots to hardware completions gives 1,800 intervals in each of
the twelve Sophia runs. Shipping averaged 13.61 owner passes, 11.70 waits
classified as wire wakes and 1.00 native wake per frame. The retire
candidate averaged 12.63 passes and 10.72 wire wakes. It reduced Session
CPU in all six pairs (mean 25.93 µs/frame). This secondary observation
leaves the combined promotion decision above intact.

The closest call stacks are the November 29 journal-cost-02 control,
before the mapped control transport and slot-release changes. A replay of
1,392 CPU-clock samples across 1,501 hardware intervals excluded 313
producer samples from Session attribution. Sampled CPU per frame was
676.2 µs on the owner, 30.0 on the validation worker and 13.3 on other
Session threads. Inclusive owner costs included component service (311.4),
file-wire service (190.1), native service (100.0) and exact-process
custody checks (56.7). Of 21.3 in process supervision, 8.0 came through
the shell component visit, 8.0 through the metadata broker and 5.3 through
WM restart service. The supervision callers and supervisor source match
the shipping source. The wire implementation changed. These overlapping
costs rank candidates and cannot be added as savings. The reducers and
per-arm results are in `~/.local/state/t331/session-hotspots-1s5CGF1t/`.

1. Use the mapped-ring fixture to identify the next required exchange
   that can finish in the current visit. Start with the receipt for
   FrameDemand and its FramePermit. Join the demand transaction, grant,
   journal offsets, covering ACK and owner pass. An older socket trace
   establishes order only. Keep the permit decision with the content
   owner. Require fewer productive visits on the shipping ring and
   prompt receipt delivery when a permit is unavailable before building
   a candidate. Retain the tested retire change for a combined comparison.
2. Move ordinary child-exit discovery onto the owner wait for an exact
   child, starting with the metadata broker. Keep servicing broker traffic.
   Use the [lifecycle coverage map](../investigations/rug93yha-which-per-pass-obligations-can-move-to-their-own-trigger-without-weakening-custody.md)
   for registration before sleep, replacement generations, exit during
   registration, revocation, termination deadlines and fallback. Extend to
   components and WM only after proving equivalent exit and restart behavior.
   File access and reply delivery still need caller-fresh custody checks.
3. Qualify the proven changes together against shipping with the existing
   paired 60 Hz harness. Report Session and peer CPU separately, combined
   CPU and its paired interval, owner visits and p99. Repeat the matched
   niri arm when reporting the new gap. Retain the existing custody,
   cadence, latency and cleanup gates. Reprofile the current mapped
   binary once if the fixture and native counters disagree on the target.

### November 30 FrameDemand result

The six shipping arms of rj-02 each recorded one permit for every one of
their 2,000 measured presentations. Across those 12,000 frames, elapsed
time from demand to permit was 73 µs at the median and 110 µs at p99.
These are peer timestamps. They establish frequency and latency. The CPU
cost of this exchange on the live Session remains open.

Candidate `49c68cd69` on `perf/t344-frame-demand` exercises the
revision-10 mapped transport with a pending journal reader and a batched
reusable-transaction write and submit. With shipping source the content
owner could grant immediately, yet the peer received the 48-byte receipt
and 104-byte permit on separate passes and acknowledged each. With the
candidate the peer received both records on the grant pass and issued
one cumulative ACK. The fixture checks the transaction, grant, output,
demand and permit identities, adjacent journal sequences and read offsets.

With a withheld grant, the owner wake was readable and the peer could
acknowledge the receipt before the fixture allowed a grant. Removing the
fallback wake made that readiness assertion fail. A 48-byte reader also
received two replies. The fixture at `f438d1d3c` passed 50 consecutive
replays. The content owner still decides the grant. The transport can
add a fallback wake, so one fewer acknowledged
read in this fixture does not establish a net reduction in native wakes
or CPU. The fixture, source control and archived per-frame count are under
`~/.local/state/t331/demand-bsU2JEYO/`. Keep this change on its branch
for the combined comparison with ready retirement. The shipping baseline
remains 738.47 µs/frame for Session.

### Combined demand and retirement comparison

Candidate `69b7546fe` on `perf/t344-paired-journal` uses the same
mapped journal reader for both exchanges. In 100 consecutive runs of
the six-case fixture, each ready demand returned 152 bytes on the grant
pass and each ready retirement returned 122 bytes on the retire pass.
Each took one cumulative ACK. Short reads split at the 48-byte receipt.
When a lease was held, its peer could acknowledge retirement before the
consumer dropped the lease. With a withheld permit the owner remained
runnable and the peer acknowledged the receipt before grant.

The prepared comparison in `~/.local/state/t331/paired-journal-oYvmFDmx/`
uses the same Void shipping binary, native libraries, peer and six
balanced blocks as rj-02. Each block includes shipping, the combined
candidate and niri. Alongside the CPU and p99 gates above, the analysis
reports owner passes, wire wakes and native wakes per completed frame.
It reproduced all twelve Sophia owner-pass rates from rj-02. The input
hashes and all 18 launch configurations passed offline verification.
The full device-hidden workspace check passed with two test threads.
Earlier parallel runs stopped in the SDK snapshot-deadline and seat-broker
lease-close tests. Both passed in isolation. The evidence directory retains
both failure logs and the successful full run in `gate-final.log`.

**November 30 native result.** All 18 arms qualified and tty4 was
restored. A replay from the raw records reproduced each saved arm, the
paired CPU interval and the latency result. Mean CPU per presented frame
in µs was:

| Build | Session or compositor | Producer or client | Combined |
| --- | ---: | ---: | ---: |
| Shipping Sophia, Void | 743.20 | 184.13 | 927.33 |
| Paired journal, Void | 710.27 | 193.21 | 903.48 |
| niri | 351.03 | 41.27 | 392.30 |

The candidate removed 2.144 owner passes and 2.090 wire wakes per
completed frame. Session CPU fell in all six pairs, by 32.93 µs/frame
on average. Producer CPU rose by 9.08 µs/frame on average. Five pairs
favored the candidate on combined CPU. The paired saving was 23.85
µs/frame (95% interval −4.08 to 51.78). Mean fill-to-peer-terminal p99
rose 26.50 µs, within the 50 µs allowance. The CPU interval crossed
zero. Retain `69b7546fe` on its branch and count no shipped savings.
The next owner-side target is the metadata broker's per-pass child-exit
check in step 2. Preserve broker traffic service, caller-fresh custody
checks and the termination deadline.

### Current resumption, shipping mapped-ring hotspots

#### Immediate critical path for the compositor gap

**December 16, producer decision.** Adopt Rust SDK `dc7c3b5` and
reference peer `b804481` with the explicit dependency pin in `c6e44e5`.
Return to the [native 9P plan](jsschoen-converge-public-roles-on-one-9p-core.md)
at t324. Use this table as the regression baseline for the changing
1920×24 CPU panel, in µs per presented frame.

| Six hardware blocks | Compositor | Producer | Combined |
| --- | ---: | ---: | ---: |
| Original producer | 280.72 | 61.22 | 341.94 |
| Revised producer | 276.51 | 48.29 | 324.80 |
| niri | 266.36 | 33.00 | 299.35 |

The revised producer used less CPU in all six pairs. The mean saving
was 12.93 µs/frame (paired 95% interval 10.87 to 14.99). Combined CPU
fell in all six pairs by a mean 17.13 µs/frame (4.99 to 29.28).
The compositor difference of 4.20 µs/frame (−7.24 to 15.65) remains
unresolved. Mean fill-to-terminal p99 rose 1.00 µs and fill-to-refresh
p99 rose 4.50 µs. All six revised runs stayed below 350 µs/frame
combined. The remaining paired gap to niri was 25.45 (11.93 to 38.97)
combined, including 15.30 (11.91 to 18.68) on the producer.

Both outputs were active throughout, DP-2 at 2560×1440 near 120 Hz and
HDMI-A-2 at 1920×1080 at 60 Hz. Only HDMI-A-2 carried the changing
strip. The same fenced PGO Session `1c0dd2060` served both Sophia arms
with frame history off. The two held-shade checks used the CRC peer
and matched all 128 shades across full and off. The owner test covered
the actual producer's pixel bytes. Every Sophia timing run matched
2,001 consecutive refreshes and settled all 2,119 predecessor releases.
All 20 launches cleaned up. The December 15 installed-session check
below covers the ordinary history default separately. These costs
do not measure installed Lom, X11 or a changing strip on DP-2.

Only the Rust drive loop needed the scheduling change. The first poll
still checks socket closure. Subsequent rounds arm before checking the
mapped queues. Local replies, credit, retry and custody processing stay
in the loop. C SDK `606d31f` remains unchanged. The hardware build used
local SDK sources. The Git-pinned producer repeated the guest work-count,
receipt and release checks. Its binary differs from the hardware build.
The hardware pairs measure both changes together. Only the guest
experiment below isolates their contributions.

For changes to mapped dispatch, the journal, producer or pins, keep
the owner receipt test and guest work check below. Check the control
binary too. Compare any proposed gain with a same-host control using
all six orders, 2,000 measured intervals each and idle input. Require
strict refresh and release checks, a positive lower 95% bound on combined
CPU savings, lower producer CPU for producer changes and at most 50 µs
added to either mean p99. Keep the 350 µs/frame combined target and
caller-fresh B6 checks. Preserve full and flight for diagnosis.
Hardware receipts are in `~/.local/state/t331/pg-hw-usok_4p8/`.
The independent arithmetic, checkpoint replay and test results are in
`~/.local/state/t331/producer-guard-EkQ95owq/HARDWARE.md`.

The pinned SDK and vendored snapshot each passed 1,036 tests.
The final unchanged Sophia workspace run passed 6,722 tests with
116 ignored. Two earlier runs failed at the authenticated-open
timeout assertion and temporary directory creation respectively.
Each test passed three isolated reruns. The evidence retains both
failures and the final run. Neither cause was established.

**December 16, guest isolation before hardware.**

| Single-output guest, eight blocks | Session | Producer | Combined |
| --- | ---: | ---: | ---: |
| Original | 269.90 | 61.23 | 331.13 |
| Deferred preparation receipts | 268.81 | 58.98 | 327.79 |
| Fewer empty SDK polls | 267.39 | 55.93 | 323.32 |
| Both | 267.08 | 52.21 | 319.30 |

The two changes saved 9.01 producer µs/frame (paired 95% interval
6.73 to 11.29) and 11.83 combined (3.08 to 20.59). Mean terminal
p99 rose 0.88 µs. All 32 runs completed 2,120 presentations and
2,119 predecessor releases each with no missed refreshes. These are
virtual measurements of the CPU reference workload. They cannot
price the installed Lom panel or predict the remaining hardware gap.

Rust SDK candidate `dc7c3b5` polls on dispatch entry, then arms and
checks the mapped queues before polling again. The reference peer
`b804481` derives the preparation receipt from the retained offer.
In matched mode an interruption before the drain can lose both.
The guest experiment left pacing, Session custody checks and verified
pins unchanged. Keep the two effects separate when reporting gains.

For SDK or journal changes, run the mapped owner receipt test for
revisions 10 and 13 and the guest work check in
`tools/sft-bar/tests/producer_budget.rs` in the reference repository.
In separate traces empty reads fell from ten to three per frame and
timed preparation writes from one to zero. The check rejected both
partial changes and a control. A trace also caught a misbuilt control
during packaging. Verify both release binaries by hash and work counts.

See `~/.local/state/t331/producer-guard-EkQ95owq/RESULT.md` for
the prequalification evidence.

**December 16, separate hardware comparisons.** Keep the control
producer. The cursor fence merged for responsiveness in `351054b24`.
All 18 history-off runs passed the strict refresh and release checks.
Each change met both 50 µs latency guards. Neither established a CPU
saving. These are means in µs per presented frame across six blocks.

| Build | Compositor | Reference producer | Combined |
| --- | ---: | ---: | ---: |
| Matched control | 282.30 | 62.41 | 344.70 |
| Cursor fence alone | 283.18 | 62.58 | 345.75 |
| Skip expired sleeps alone | 282.86 | 57.37 | 340.23 |

Only the cursor arm changed Session from `f6810822d` to `1c0dd2060`.
Only the pacing arm changed the reference peer from `9a5981b` to
`9272d69`. Both peers used SDK `7760c34` and the same build recipe.
The previous comparison with niri used a different producer build.

The fence changed combined CPU by +1.05 µs/frame (paired 95% interval
−22.71 to +24.81).
The earlier motion check cut Radeon ioctl p99 from 9,109 to 20 µs and
strict failures from 241 to zero. Asset replacement and fallback wait
for all cursor fences. Topology and retirement still refuse a pending
flight. Session retains its caller-fresh launch custody checks (B6).
The virtual lock and output-cycle tests used legacy cursor updates.
Physical disconnect and seat loss during a pending fence remain untested.

The new topology test at `6c73b457f` covers a signaled fence that the
owner has yet to process. The backend and Session suites passed 3,088
tests. The first workspace run failed an unchanged 9P split-write path
count. All eight isolated reruns passed, then the full workspace passed
6,722 tests. The cause remains unconfirmed. See
`~/.local/state/t331/cursor-merge-75KUZNOs/REVIEW.md`.

Park the standalone sleep change. Estimated savings were 5.04 producer
µs/frame (−4.55 to +14.62) and 4.47 combined (−20.11 to +29.06).
All 36,000 measured deadlines had expired. Pacing moved mean fill start
from 21.43 to 5.65 µs after the previous terminal. Fill-to-terminal p99
rose 16.33 µs. The median terminal interval remained 16,667 µs in
every run. See `~/.local/state/t331/split-hw-ws5ezoex/review/RESULT.md`
and `~/.local/state/t331/t344-split-iljdw2x5/RESULT.md`.

Preserve serial feedback, disconnect detection, credit and predecessor
releases. Bounded timings still require
explicit `--frame-history=off`. Ordinary desktop sessions already
skip the four panel records. Keep full and flight available.

**December 15, six fresh hardware blocks.** The history-off control
`f6810822d` has the same crate sources as master at `3e9039740`.
It met the 350 µs/frame combined target on this two-monitor CPU panel.
All 12 Sophia timing runs passed the strict refresh and release checks.
Use these means in µs per presented frame in place of the earlier
secondary estimate.

| Build | Compositor | Reference producer | Combined |
| --- | ---: | ---: | ---: |
| Control | 277.24 | 59.13 | 336.36 |
| Cursor fence, pacing and batching | 286.04 | 55.10 | 341.15 |
| niri | 279.63 | 34.25 | 313.87 |

Control minus niri was −2.39 compositor µs/frame (paired 95% interval
−15.22 to 10.44), +24.88 producer (18.81 to 30.95) and +22.49
combined (9.26 to 35.72). The compositor comparison remains unresolved.
The producer gap held in all six blocks.

Reject the bundle for CPU promotion. The candidate spent 8.81 more
compositor µs/frame (2.44 to 15.17) and 4.78 more combined (−5.02 to
14.59). Both averaged about three observed component turns and one
wire readiness per refresh between interior snapshots. The comparison
cannot isolate the cost of any one change. See
`~/.local/state/t331/cursor-time-e34bxozh/review/RESULT.md`.

**December 15, dispatch and pacing.** Across all seven late hardware
terminals, the peer logged resource acceptance only 5–7 µs before the
terminal. The producer clock showed no advance at the samples inside
the delay. Five-millisecond samples cannot identify what blocked the
owner. A single-output VKMS guest joined all 2,000 measured flips to
wake, dispatch, read, send and receipt. The worst lag was 334 µs.
The physical 5.45–8.19 ms tail remains unexplained.

The same reference peer made ten empty notification reads, two
successful reads, two sends and one absolute sleep per guest frame.
All 24,000 measured Sophia deadlines in the physical comparison had
already passed by at least 2.70 ms. Benchmark branch
`bench/t344-due-pacing` at `9272d69` skips only expired sleeps. A native
replay removed 2,000 such calls and preserved the future wait. Two
guest pairs saved 7.68 and 2.12 combined µs/frame, with p99 up 1 and
5 µs. All four boots met cadence and release checks. Keep this benchmark
change separate from production. It does not explain a late terminal
on the preceding frame. See
`~/.local/state/t331/feedback-dispatch-sZKiB7jA/RESULT.md`.

**December 15, mapped requests.** The Rust SDK experiment at
`d86bf24` appended the events read to the frame commit in all 2,119
steady exchanges. Each reply kept its tag and order. Notifications
fell from 4,243 to 2,124 across the probe runs. The experiment also
reused an empty notification check within each dispatch and exposed
an already buffered journal successor. Six paired guest runs saved
6.29 producer µs/frame (95% interval 1.18 to 11.39). Combined CPU
fell by 9.72 µs/frame (−2.58 to 22.02). All 12 boots met cadence and
release checks. Keep the experiment on its branch. The combined result
is inconclusive and C equivalence for the new helpers remains open.

With history off, 1,985 of 2,507 guest samples were on the owner,
290 on validation and 22 on the record thread. The guest trace rehearsal
resolved 1,997 of 2,001 timelines. See
`~/.local/state/t331/turn-H4O2r9rR/RESULT.md`.

**December 15, two-monitor dispatch trace.** All eight late terminals
followed a 120 Hz display delivery by 92–146 µs. Within a fixed 250 µs
lookback the same pattern appeared on 49 of the other 7,996 terminals.
Session began waking within 1 µs of that delivery and ran 5–18 µs later.
Five exceptions stalled mainly before the panel read. Three spent
7.37–8.41 ms between the read and the final notification. The six
history-off associations remain diagnostic inferences. All eight
strict failures stand. No CPU comparison follows from these traces.

Investigate [blocking cursor-only commits](../investigations/0lamaqyi-a-blocking-cursor-only-commit-spends-the-vblank-the-next-frame-needed.md)
first. A quiet Radeon head can block the owner that serves the iGPU.
Measure entry and return around the cursor ioctl with controlled
motion on one output while the other presents. The trace lacks the
blocking stack. Preserve timely idle cursor motion and exact completion
before allowing resource reuse. Evidence is in
`~/.local/state/t331/dispatch-hw-y118d9wn/review/RESULT.md`.

**December 15, cursor and producer candidates.** Sophia `1c0dd2060`
lets an independent cursor-only commit on a multi-card desktop return
with a CRTC fence. The head holds its placement and storage until the
fence signals. The other card can continue serving panel feedback.
The bounded model checked 295 states. The original CPU guest had one
card. The physical motion result below measures the two-card effect.

Eight four-way guest blocks compared the original CPU peer, skipping
expired sleeps (`9272d69`), batching the submission and events read
(Rust SDK `d3fb24f`), and both. Combined CPU savings in µs/frame were
5.70 (95% interval 0.82 to 10.58), 3.34 (−2.36 to 9.04) and 9.53
(3.99 to 15.07), respectively. With both changes, mean paired
fill-to-terminal p99 rose 9.62 µs. All 32 boots met cadence and release
checks. A separate probe found both requests in one write in all 2,119
steady exchanges. Each retained its own tagged reply.

The physical gate in `~/.local/state/t331/cursor-hw-zlrwl4fq` starts
with two controlled motion traces using the same producer. Require
evidence of movement, shorter Radeon calls and clean candidate timing
before the two held-shade checks and six blocks against niri. Both
timed Sophia builds use history off. The comparison prices the combined
candidate. Keep the independent responsiveness and promotion checks.
No physical saving or SDK adoption follows from the guest results.
See `~/.local/state/t331/cursor-turn-y2BVPLHz/RESULT.md`.

**December 15, physical cursor check.** With scripted motion on DP-2
and the same producer on HDMI-A-2, Radeon atomic call p99 fell from
9,109 to 20 µs. The control failed 241 of 2,001 strict associations.
234 failures overlapped a Radeon call. The candidate failed none in
2,001. Each run observed movement and matched every panel delivery.
The two held-shade checks agreed on all 128 shades. This single pair
measures elapsed call time under motion. CPU per frame remains open.

The first timing block lost the candidate producer journal because
its wrapper still matched the control executable. Preserve that block
outside the comparison. The repaired package verified the prior motion
and shade checkpoints and completed six fresh timing blocks on the same
boot. See the comparison above and
`~/.local/state/t331/cursor-repair-9GzxjKik/RESULT.md`.

**Installed session, December 15.** Release `niltempus-46d9a61cdf97118866fa`
ran the packaged executable from `8c62e2d09` with both outputs ready and
no history option or runtime limit. The live journal had no panel frame
rows or flight files. Logout reached quiescence in 45 ms with no pending
native work. Cleanup ran and recording stopped with zero storage errors.
X11 Present evidence is separate. The first 5,434
retained records included 464 retirements, 464 scanout records, 465
submissions and 3,712 delivery records. The delivery series exhausted
its 3,932,160-byte share. At one live snapshot the recorder reported
32,323 suppressed records, 159 discarded and zero storage errors.
Keep X11 success reporting as a separate profiling target. These counts
cannot price CPU or establish the cause of the discards.

**Physical check, December 15.** In `~/.local/state/t331/off-hw-k3quthc2/`,
full and off matched on all 128 held shades. The first full timing failed.
The observer captured every kernel completion. At generations 1933 and
2089 the peer observed presentation 24,741 and 24,868 µs after completion.
The following frames each skipped a refresh. Both journal pairs put 20 ms
between recording completion and reporting presentation. A wait after
late native service could explain this. The cause remains open.

The second attempt in `~/.local/state/t331/off-hw-ohs16img/` used the
installed executable. Full missed a refresh after generation 1050. The
peer received the result 19,762 µs after completion. The journal again
showed a 20 ms gap. Off sustained 2,001 consecutive ticks and measured
283.65 Session and 50.62 producer µs/frame, 334.27 combined. This single
run cannot qualify the target or price the change. Niri did not run.

**Shell feedback fix f6810822d.** Native service can settle a shell claim after
its publisher has run, leaving no readable completion to wake Session.
The owner now checks for claims settled between that visit and the wait.
New feedback gets one immediate turn. A blocked publisher keeps its
normal retry budget. The original logs cannot identify the exact wait
that expired. Both history modes use the same candidate in
`~/.local/state/t331/feedback-hw-secim762/`. See
`~/.local/state/t331/feedback-kxGMwpcw/RESULT.md`.

Both shade checks and the first two complete blocks passed. In block 3
the peer observed generation 2091 in full history 5,026 µs after its
kernel timestamp, outside the 4,166 µs association window. All 2,001
kernel completions matched consecutive controller ticks. Session logged
completion and presentation in the same millisecond at 2091. The earlier
20 ms delay did not recur in the three measured full-history windows.
The source of the 5 ms delay remains unknown.

Keep both original block 3 captures for investigation only. The second
attempt in `~/.local/state/t331/fs-hw-mxdvqwdz/` passed full history.
Off failed the 4,166 µs time limit at generations 1085, 1478 and 1489.
Each result followed its expected controller tick by 6,372–6,471 µs.
Both attempts restored tty4. The original timing qualification failed.
The first two complete blocks averaged 345.26 combined µs/frame for off
and 301.31 for niri. Two blocks cannot establish the six-block result.

**Completed secondary comparison, December 15.** The second block 3
pair stayed in the analysis, including its late results. Niri ran
after a break. The post-hoc rule required strict endpoints and, for
each isolated late terminal, two strict neighbors, one intervening
observed tick, causal ordering and a unique nearer tick. Full history
also matched all 12,006 kernel completions. Both Sophia modes used
`f6810822d`. This comparison cannot price the feedback fix against
the installed release.

| CPU per presented frame, µs | Compositor | Producer | Combined |
|---|---:|---:|---:|
| Sophia full | 343.82 | 61.72 | 405.54 |
| Sophia off | 282.60 | 60.59 | 343.20 |
| niri | 269.53 | 32.43 | 301.96 |
| Off minus niri | 13.07 | 28.17 | 41.24 |

Off saved 62.34 combined µs/frame against full (paired 95% interval
37.86–86.83). The combined gap to niri was 24.31–58.16 at 95%.
Excluding block 3 gives 402.98 full, 348.81 off and 302.08 niri.
The six-run interval for off spans 325.44–360.95. The 350 target
remains unproven. The workload uses dedicated producers on a 1920×24
strip with both outputs active. Recorded median fill-to-refresh time
was 17.16 ms for off and 33.70 ms for niri. The producers differ in
pacing. These elapsed times cannot attribute CPU or predict desktop
input latency.

Seven terminals exceeded 4,166 µs, six in off and one in full. No
controller sequence gaps appeared. The full journal showed 0–3 ms
from recording completion to publication. At b6 generation 1672 the
terminal lag was 6,411 µs and both entries shared a millisecond.
Off has no equivalent internal timestamps. Keep the strict rejection.
See `~/.local/state/t331/sequence-hw-yy83dz13/result.json` and
`~/.local/state/t331/frame-sequence-dh87ZyYC/completed/RESULT.md`.

External refresh observations
matched all 260 archived held-generation timestamps during rehearsal.
Continuous timing requires 2,001 consecutive controller ticks, a unique
match per terminal in the measured window and the correct predecessor
resource and generation on every release. Full also checks exact kernel
timestamps. Off lacks a direct frame-to-scanout binding. See
`~/.local/state/t331/default-off-Log7IpcH/RESULT.md` for the limits.

**Earlier baseline.** The six-block dual-output CPU-panel comparison measured 391.43 compositor
µs per presented frame for Sophia and 272.14 for niri. The paired gap was
119.28 µs/frame (95% interval 102.00–136.56). With the producer included,
Sophia used 456.68 and niri 304.60 µs/frame. Reaching 350 would require
a further 106.68 µs/frame. The uninstrumented reference is
`~/.local/state/t331/panel4-hw-740vk2st/summary.txt`.

**December 14 proposal, superseded.** Keep the four panel events. Test whether
the writer can publish them with fewer file operations. An intentional
wait would change when a live snapshot can see an event. Decide that
bound before changing production. Start with an isolated replay of a
500 µs maximum grouping window from the oldest record. Never extend it
with a new arrival or hold the file lock while waiting. Check priority,
the last frame before idle, concurrent export, process death, rollback,
rotation and shutdown. Price the timer, owner and writer together.
Stop if the complete design loses evidence, fails a visibility or
custody check, or cannot demonstrate a positive combined CPU saving in
the guest. Only a passing implementation merits hardware time.

In six balanced VKMS pairs, omitting just the four panel events from
the managed v1 journal cut combined CPU from 449.58 to 373.87 µs/frame.
All six pairs favored omission. The mean difference was **75.71 µs/frame
(paired 95% interval 57.62–93.80)**, above the 40 µs investment threshold.
Session accounted for 75.77 µs, including 21.88 on the owner. Each arm
completed 12,720 presentations and 12,714 predecessor releases with
zero missed measured slots. Fill-to-kernel p99 rose 5.33 µs on average
and fill-to-terminal p99 fell 6.33. All retained rows matched independent
decoding. The experimental build discarded 50,898 events by design.
It is ineligible for deployment. This guest estimate cannot be deducted
from the hardware gap.

The first attempted pair failed at startup with a group-writable guest
overlay. Rebuilding the overlay with mode 0755 on its directories left
the executable unchanged. The comparison restarted from the first pair.
Host indexing overlapped the third journal boot. Excluding that whole
pair still gave 72.50 µs/frame (51.21–93.78). See
`~/.local/state/t331/remaining-cost-D1XrnPJd/RESULT.md` for all pairs,
the failed attempt, partial benchmark profile coverage and sensitivity.

**December 14, the remaining cost of recording.** In the two physical
profiles, checking file identities, locking and flushing accounted for
136 of 160 and 125 of 148 recorder samples, about 85% in each run.
Encoding and accounting had seven and eight samples. Keep the typed
format. [Daily incident diagnosis](../investigations/e84g9ivq-durable-daily-session-diagnostics-and-incident-markers.md)
depends on recovering evidence after failure. Live export also has
readers. Recording only on request would lose the events leading up to
an incident.

The useful grouping crosses frames. In the six uninstrumented hardware
runs, 11,952 of 11,994 measured transitions had four consecutive records.
The previous frame completed and was reported presented, then the next
frame was bound and prepared. The first and last records fell within
the same boot-clock millisecond in 8,941 groups and adjacent milliseconds
in 3,011. The clocks cannot establish a submillisecond deadline.

An independent virtual KMS trace has microsecond write timestamps.
Replaying its observed write times with a fixed 500 µs grouping window,
a 16-row limit and a barrier at unrelated records reduced the modeled
write count from 5,930 to 2,058. A 1 ms window reduced it to 2,054.
The model omits wakeup cost and scheduling changes. Introducing a wait
would change live visibility and the amount of queued history at risk
if the process dies. The shipping writer still takes only ready events.

**Shell transaction service.** Of the 78.56 and 72.09 owner µs/frame
attributed to shell transport, 41.19 and 36.62 were inside visible wire
service. Those figures include 12.59 µs/frame in live custody checks
in each profile. Image ownership outside wire service accounted for
another 14.87 and 16.40. These are sampled shares of work.

The 600-cycle virtual trace alternated incoming requests, validation
and display completion. The display turn received input before later
publishing the pending reply. Eleven no-reply visits consumed control
notifications. Reordering input and publication changes the result of
a pending flush. Preserve both opportunities and the
[fresh checks](../decisions/g5madpss-defer-the-custody-observation-questions-m1-and-m2-and-keep-caller-fresh-checks-per-pass.md).
See `~/.local/state/t331/remaining-cost-D1XrnPJd/ARCHITECTURE.md`
for disjoint sample counts, transaction order and the grouping model.

**Earlier December 14 screens.** None of the following three approaches
earned a physical timing run. The source, paired
receipts and limits for this screen are in
`~/.local/state/t331/boundary-v2-iNKHlotB/RESULT.md`.

1. **Journal publication.** The v2 prototype publishes the pinned
   segment identity and committed length as a single ext4 extended
   attribute. A reader sees a complete prefix during a failed short
   batch, after recorder exit and across rotation. Both experimental
   revisions passed the rollback proof. The final revision
   `0f6fc0219` reused the pinned inode identity and validated the lock
   name after a successful nonblocking acquisition. Against v1 it still
   added 0.94 µs per append without a concurrent reader (paired 95%
   interval 0.89–1.00) and 0.92 with one (0.61–1.23). These are total
   writer and exporter thread costs for the fixture. Keep v1. Any future
   boundary design should account for publication and preserve exclusion
   for administrative operations before desktop timing.
2. **Immutable image handoff.** Two fresh release-mode comparisons on
   opposite core assignments charged producer fill through steady-state
   release. The owned ring cost 24.42 and 22.66 µs/publication. A fresh
   sealed file cost 146.42 and 152.28, even with descriptor transfer
   in-process. It lost all 24 paired blocks. Keep the owned ring on
   changing CPU panels. A general shared pool still requires a way to
   prevent writes to an accepted generation through any producer alias.
3. **Validator to display.** Replaying the historical physical capture
   joined 496 validator-ready owner visits. The saved stacks placed 110
   kernel atomic-submit samples in those visits after shell service.
   The direct call already reaches submission in the visit a queue would
   aim to save. Keep the existing completion path on this workload.
   The older executable had been reclaimed; the archived stacks, bounded
   joins and input receipts remain verifiable. The more recent six-arm
   hardware counters reproduce 32,400 waits across 10,800 frame intervals.

For each candidate that passes its device-free checks, use the paired
dual-output hardware gate. Report compositor, producer and combined CPU,
both panels’ pixel checks, and fill-to-terminal p99. Apply the existing
positive lower bound on combined CPU savings and the 50 µs p99 allowance.
Compare the qualifying build with niri to update the compositor gap.

#### Five immediate compositor targets

**December 15, ordinary native sessions leave frame history off.**
With `8d3f29691`, a normal desktop launch needs no additional
argument. Session skips the prepared and presented records before looking
up usage. The backend skips the binding and completion records before
enumerating heads for evidence. Submission, retirement, access checks,
resource accounting and ordinary diagnostic reporting continue. A missing
diagnostic store cannot turn these four records back on through tracing.

Use `--frame-history=flight` for bounded recent history with a witness or
`--frame-history=full` for the regular journal. Explicit `off` also works.
Runs with a tick or runtime limit still default to full for capture tools.
Proof runs reject overrides. See the
[launch guide](../../live-session-bootstrap.md#native-frame-history).

Four KVM boots exercised the normal native path without a runtime limit.
Two default launches each kept 165 ordinary rows, zero frame rows and
no witness. Full and flight each recovered 8,483 frame rows. All four
completed 2,120 presentations, retired 2,119 predecessors and missed
zero of 2,000 measured intervals. Each Session logged completed logout
and exited successfully. The first default run's logout client reported
a broken pipe and unknown outcome. It succeeded on the identical repeat
and both opt-in launches. The cause remains open.

Evidence is in `~/.local/state/t331/frame-off-JjUjCiiV/`. These boots
check behavior. The physical comparison below predates the early skips.
Keep the cost of off open until a paired hardware comparison independently
checks presentation and retirement with those four records absent.

**December 15, flight qualified on the dual-output CPU panel.**
Six blocks compared three modes of Sophia `827cc9333` and niri. Each run
measured 2,000 intervals after warmup on the changing 1920×24 panel.
The table reports CPU µs per presented frame. The compositor column
charges flight for its witness through durable save (mean 2.07 µs/frame,
excluding the final health write and exit).

| Mode | Compositor | Producer | Combined |
|---|---:|---:|---:|
| Full history | 399.92 | 61.14 | 461.06 |
| Flight | 350.56 | 62.57 | 413.12 |
| Minimal control | 343.85 | 60.63 | 404.48 |
| niri | 277.31 | 35.23 | 312.54 |

Flight saved compositor CPU in all six pairs, averaging 49.36 µs/frame
(paired 95% interval 31.90–66.82). Combined savings were 47.94
(31.50–64.38). Mean paired fill-to-kernel and fill-to-terminal p99
fell 3.67 and 2.33 µs. The compositor gap to niri narrowed from 122.61
to 73.25 µs/frame on this run. The producer gap with flight was 27.34
and the combined gap was 100.59. Use these paired gaps for this decision.

Full and flight produced the same 128 distinct held shades. All 18 Sophia
timings had 2,001 consecutive measured refreshes. The observer recorded
controller refusals outside the window. Full and flight matched native
completion times exactly. Minimal matched producer terminals to nearby
refreshes and lacks the native binding needed for qualification.

Flight recovered 88% of the full-to-minimal compositor difference.
Omitting the four records saved a further 6.71 µs/frame over flight
(2.76–10.65). That difference covers the measured modes only. Minimal
still calls the capture path and retains ordinary diagnostics. Full was
the default at the measured revision.

The timing package is `~/.local/state/t331/flight-hw-vcslbpr6/` with
runner `72a2c57`. The full shade checkpoint came from the same boot in
`flight-hw-xp6qd95p/qb`. The repeat after the process discovery failure
used the same measured binaries. See `flight-proc-b7YSGMLM/RESULT.md`
and `replay-hw.log` under the same evidence root for the runner change
and replay of 649 checkpoint files.

**December 14, flight recorder experiment.** The prior guest control
omitted four records. This trial retained the same four numeric schemas
in a separate 4 MiB memory file. Six order-balanced pairs compared two
modes of one release build on VKMS with an ext4 journal. Each boot had
120 warmup frames and 2,000 measured intervals. Values are CPU µs per
presented frame except for the two p99 durations in µs. The paired
intervals use Student's t with five degrees of freedom.

| Metric | Full | Flight | Paired saving | 95% interval |
|---|---:|---:|---:|---:|
| Compositor with witness | 410.16 | 337.86 | +72.30 | 55.03 to 89.58 |
| Owner | 302.54 | 279.36 | +23.18 | 7.37 to 38.99 |
| Producer | 60.61 | 57.81 | +2.80 | -2.29 to 7.89 |
| Combined | 470.78 | 395.67 | +75.10 | 53.50 to 96.70 |
| Fill to kernel p99 | 16561.33 | 16571.33 | -10.00 | -14.04 to -5.96 |
| Fill to terminal p99 | 16755.00 | 16718.33 | +36.67 | -35.05 to 108.38 |

The flight totals include 2.69 µs/frame from the witness. We charged its
entire process CPU through the durable snapshot, including startup. This
excludes its final health write and exit. Full and flight independently
replayed every journal row and every frame row against the CLI. The
producer and kernel event stream accounted for 2,120 presentations and
2,119 predecessor releases per boot, with no measured misses. This
screen used the earlier partial PGO training input. The final branch
also restricts the witness fallback wait, handles a damaged marker,
hardens live descriptor opens and allows validation without recording.
The timed guest binary predates these follow-ups.

The guest experiment kept full as the default. A managed native run can select
`--frame-history=flight` with a discarded console. The separate sequence
covers the latest 32,000 frame records. An owner crash closes a socket,
allowing the read-only witness to save the published suffix. It cannot
survive machine loss or simultaneous loss of both processes. A later
mark replaces the previous frozen suffix. Ordinary records, including
incident labels, retain their original journal and retention rules.
Use `sophia session events --directory /absolute/private/run --frames`
for the frame stream. Inspection orders the streams by boot clock.
A kept incident exports canonical rows with checksums and omits the
live process reference. Minimal mode omits these four records and is
only a bounded diagnostic control.

The guest evidence is under `~/.local/state/t331/flight-91SWW8Py/`.

**December 14, producer placement and buffer ownership.** The shipping
panel capture in `~/.local/state/t331/llc-hw-hSUwI5LZ` joins
the producer's fill bracket and the validator's successful payload read
for each generation under the ordinary scheduler. The virtual rehearsal
joined 149 frames. On hardware all 959 joined frames shared L3 under the ordinary scheduler.
Zero crossed L3 and zero were mixed or unresolved. Keep ordinary CPU
placement on this workload. The measurement does not price the payload read.

Redox separates submission and completion descriptors from its shared
data pool. Sophia already passes bounded descriptors. A reusable panel
pool would need to prevent further writes to an accepted generation and
hold it until the last reader releases it. A free-list entry alone
cannot enforce either condition. Compare the complete publish-to-release
cost against the owned ring: in the earlier setter fixture an unheld
sealed predecessor cost 29.59 µs versus 0.70 for owned backing. The
physical bulk read currently costs about 24–26 µs/frame. An immutable
handoff is worth prototyping only with a concrete way to pay less over
that whole lifetime. See [Redox's ring-buffer summary](https://www.redox-os.org/news/nlnet-rb-summary/)
and `~/.local/state/t331/panel-phases-mFhm1dl2/RESULT.md`.

**December 14, validated-image handoff.** On the two shipping physical
profiles the kernel portion of identified atomic commits accounted for
17.16 and 18.31 owner µs/frame on Sophia, alongside 14.50 and 17.27 on
niri's main thread. Sophia's separate validator spent an estimated 23.74
and 26.19 µs/frame in the single 184,320-byte payload read. That read
precedes the pixel scan and the owner's framebuffer fill.

Keep the private snapshot allocation. In four device-free comparisons,
reusing two private buffers gave inconsistent worker savings and made
the payload read slower each time. In a separate experiment using fresh
buffers, placing the producer across the L3 boundary from the worker
added 7.27 and 6.72 µs per read on two core assignments. The physical
profiles lack CPU placement. Check how often this separation occurs on a
real panel before changing scheduling or claiming savings. See
`~/.local/state/t331/validated-handoff-jh3SN40d/RESULT.md`.

**December 14, native service by wake.** Six uninstrumented physical
arms of the shipping binary recorded 32,400 owner waits over 10,800
presentations. Wire, validator readiness and display completion each
accounted for about one wait per frame. No wait expired. An earlier
call-level hardware trace showed both native service sites in each of
these turns. The costly calls were submission after validator readiness
and retirement after display readiness.

Two new virtual two-card traces counted about eight native calls per
frame. The extra guest turn followed a timeout and still produced a
shell reply. Both native sites advanced frames. In one case retirement
needed a later card wake after the first two attempts. Keep both entry
points. The next optimization must remove work from a productive handoff
or eliminate a handoff on the physical path. See
`~/.local/state/t331/visit-cause-QpIvs217/RESULT.md`.

**December 14, flip completion and predecessor release.** In two virtual
two-card runs the panel used output 2 exclusively. The owner entered
retirement 307 and 399 times on that output and zero times on output 1
during the traced windows. It completed 150 and 197 frames. In the second
window the owner polled the idle card 1,574 times. All reads returned
EAGAIN. One active-card read also returned EAGAIN just before the fence
signaled. The immediate recheck collected the flip and retired it once.
Both physical peer journals independently confirmed 2,120 presentations
and 2,119 releases of the correct predecessor.

Keep the fence recheck and the shipping retirement path. Per-card wait
selection already cut idle reads in the guest and saved −0.18 compositor
µs/frame across six hardware pairs (95% interval −13.99 to 13.63).
Investigate the reasons for repeated entry into native service before
changing the card reader again. See
`~/.local/state/t331/flip-visits-dSbdu4vr/RESULT.md`.

**December 14, direct GTT staging rejected after physical scanout.**
Both cards matched all 128 held shades and passed scanout and VT cleanup.
On the Radeon, staging a strip averaged 30.43 µs through private RAM
and 16,947.49 µs directly in GTT. On the iGPU the same comparison was
28.35 versus 1,149.21 µs. The first scan of a retired GTT buffer alone
averaged 16,922.39 µs on the Radeon and 1,149.44 µs on the iGPU.
Both cards exceeded the post-retirement budget. Keep private RAM
validation and the copy to scanout in shipping Sophia. The campaign
stopped before whole-compositor timing. Per-card measurements are in
`~/.local/state/t331/panel-gtt-RqIS3XjS/physical-proof/card0.json` and
`card1.json` in the same directory.

**December 13, paired guest result.** Candidate `724040368` favored
combined CPU in five of six blocks. Shipping used 445.87 µs/frame and
the candidate used 437.68, a paired saving of 8.19 (95% interval −6.13
to 22.51). Session alone saved 7.79 (−7.30 to 22.88). All twelve runs
replayed the journal exactly, presented 2,120 frames, released 2,119
predecessors and missed zero measured slots. Mean fill-to-kernel p99
rose 2.67 µs and fill-to-peer-terminal p99 fell 0.83 µs. The combined
interval crossed zero. Retain the four commits on
`perf/t344-five-critical`. The physical gap to niri remains 119.28
compositor µs/frame and 152.08 combined on this panel workload.
See `~/.local/state/t331/five-critical-KkxnSvIZ/RESULT.md`.

**December 13, shell visits with no reply.** A ten-second trace of the
shipping executable on VKMS joined all 2,400 shell service calls to 1,800
outer waits. Of 1,200 calls with no 9P reply, 600 followed a ready display
card and fence. The pending read was answered later in the same owner pass.
Another 589 followed a validator wake, and 11 followed a control-socket
wake and consumed two notification bytes each. Both groups preceded a
successful drain of the validator eventfd. All 1,200 calls ran two
authentication polls and three custody checks apiece. A real-socket test
revoking the grant after an idle observation confirmed that this visit
closes the image peer. Keep the regular shell visit on these wakes.
The narrower image-receive shortcut already raised combined CPU in both
physical pairs. A possible scheduling change would have to serve pending
input, revocation and the completion publication in their required order;
the observed wake reason alone cannot justify it.
See `~/.local/state/t331/shell-visits-xdTHgLyz/RESULT.md`.

**December 13, shell order and Rust specialization.** A real 9P socket
fixture showed that moving publication ahead of an already queued flush
consumed an event the shipping order retained. A saved quiet observation
also needed the post-publication flush. Keep both ordering points.

On the pinned Rust compiler, a fixed strip size and an ordinary AVX2 loop
compiled to the same memcpy call. Streaming stores cost 4.10–4.41 µs
extra per packed strip in two VKMS boots. The physical profile already
shows vectorized libc moves directly below the panel fill. Precomputing
journal schema lengths saved 11 ns per corpus frame across four records.
Borrowing the existing output map saved 31–32 ns per modeled two-output
membership query.
See `~/.local/state/t331/completion-visit-PdAHT9AN/RESULT.md`.

**December 13, native admission in the shipping executable.** In two
two-output guest boots, all 191 observed admissions for a retained panel
frame made 36 allocator calls requesting 10,136 bytes. Eight calls per
visit returned directly to the frame-batch validator. Both boots presented
all 600 generations on output 2. Across the two physical profiles, the
entire admission function appeared in 16/796 and 20/745 owner samples,
about 6.10 and 7.63 µs per presented frame including its callees.

The December 11 candidate `29f4cef53` already limited state collection
to submitted outputs. Replaying all twelve hardware checkpoints reproduced
its paired combined saving of −10.27 µs/frame (95% interval −21.41 to
+0.88). Keep the shipping implementation. The next owner investigation
is CPU inside productive shell request and reply service, preserving
cancellation, fresh custody checks and the post-publication flush.
See `~/.local/state/t331/admission-count-vMKAJB3S/RESULT.md`.

**December 13, productive shell exchange.** Signed candidate
`eec38009c` reused the checked submit record and encoded the submission
receipt only when publishing it. In a real revision 13 shell export the
commit and pending read required three allocations, down from five. For
the accepting visit and the later reply together, the paired CPU savings
on two cores were 0.030 and 0.009 µs/exchange. Only the first interval
excluded zero. The fixture supplied the completion records between visits.

Six balanced VKMS pairs priced Session at 385.94 µs/frame on shipping and
396.97 on the candidate. Combined CPU went from 446.61 to
458.57. The candidate used 11.96 µs/frame more on average
(95% interval -19.91 to 43.83). Every run replayed its journal exactly,
presented 2,120 frames and retired 2,119 predecessors.
The guest result falls short of physical qualification. Keep the candidate
on its experimental branch.
The next target is the journal worker. On the two shipping hardware
profiles, file locking and identity checks accounted for 40.93 and
32.63 µs/frame, and writing or flushing the segment for 17.67 and 21.04.
Price the uncontended append alongside a concurrent snapshot and lock or
segment replacement. Any candidate must retain consistent snapshots and
refuse changed names, permissions, links and unconfirmed tails.
See `~/.local/state/t331/productive-shell-tkSmzX8u/RESULT.md`.

**December 13, journal append and snapshot.** Changing only the Rust
filename representation gave inconsistent savings. Requesting the fields
used by the identity and size checks with Linux statx cut writer CPU by
0.85 and 0.95 µs per uncontended append on two cores. With a decoded
snapshot every 128 appends the savings were 0.91 and 0.97. The archive
of the earlier guest contained 5,892 distinct lock acquisitions covering
the four panel records across 2,000 measured generations.

Signed candidate `569a747c3` preserves both lock-name checks, the active
segment checks, no-follow/no-automount lookup and the existing statat
fallback. While an independent reader held the lock, the writer accepted
the unchanged files and refused replacements, added links, changed
permissions and a changed segment length. The production fixture passed
both normally and with statx returning ENOSYS.

Six balanced VKMS pairs measured 383.83 versus 372.77 Session
µs/frame and 443.51 versus 432.93 combined. The paired
combined saving was 10.58 µs/frame (95% interval -8.00 to
29.16). All twelve runs replayed their journals exactly, with
2,120 presentations and 2,119 predecessor releases per run. There were
0 missed measured slots across all runs.
Keep the candidate on its experimental branch. The guest comparison
fell short of the physical qualification criteria.
A trial merge with `724040368` has no source conflicts. A single
comparison of those changes together would test their cumulative effect.
See `~/.local/state/t331/journal-append-yt98TH1e/RESULT.md`.

**December 13, cumulative journal and compositor result.** Commit `6f81a614b`
combines the journal metadata checks from `569a747c3` with the owned-ring
read, primary-head retirement lookup, packed strip copy and owner-local
wake changes from `724040368`. The benchmark producer was identical in
both arms.

Across six ext4 VKMS pairs, shipping and candidate Session CPU were
374.61 and 374.38 µs/frame. Combined CPU was 433.67 and 435.63.
The candidate used 1.97 µs/frame more on average (95% interval
−9.31 to 13.25) and less combined CPU in three of six pairs. Each run
presented 2,120 generations, retired 2,119 predecessors and replayed its
journal exactly. Every measured interval occupied one slot.
On the non-owner Session threads together, the paired saving was
6.32 (1.24 to 11.39) µs/frame. The owner used 6.09 more on average, with a
paired interval spanning zero. These process and thread clocks cannot
assign the difference to a particular worker or source change.
Retain the candidate on its experimental branch. The result falls short
of the physical comparison criteria.
See `~/.local/state/t331/cumulative-panel-IbTB1MT3/RESULT.md`.

**December 13, snapshot rollback and shell service.** Keep the exclusive
lock on ordinary journal appends. On ext4, an unlocked writer appended
one complete row of a two-row batch before a scripted storage failure.
The existing live exporter returned that row. The writer then rolled
back both records and a second export omitted it. With the shipping
lock, the first reader waited and both exports agreed. A reader also
waited through rotation and refused a lock replaced while it waited.
If the recorder exited before rollback, the next export included the
complete prefix. Three device-free runs reproduced each outcome.

In the two physical profiles, visible `ShellFileWire::service` stacks
accounted for 41.19 and 36.62 owner µs/frame. Input service accounted for
11.44 and 13.73, direct authentication for 11.82 and 10.68, and the
publication flush for 6.86 and 5.34. In a separate VKMS trace, all 600
second visits in a two-visit pass sent the pending read reply. They
already skipped the image receive and retained fresh custody checks.
Keep both service opportunities.

Follow the validated panel image from the worker to the backend's strip
buffer. The existing generation trace establishes two copies with
different lifetimes. Determine whether the worker can fill a backend-owned
buffer while preserving the immutable image for composition fallback and
other consumers. Account for output changes, row pitch, mapping cost and
retirement before a native comparison. This study produced no new frame
timing. See `~/.local/state/t331/journal-snapshot-7xFRJQ13/RESULT.md`
and `~/.local/state/t331/panel-generation-4XRGghR1/RESULT.md`.

**December 13, validated panel storage on both physical cards.** The
two-copy path validates in private RAM and writes the strip to a dumb
framebuffer. Direct validation in the existing dumb mapping took
18,624 µs/strip on the Radeon and 1,127 on the iGPU. Aligned AVX2
streaming reads brought those costs down to 297 and 32 µs. Both still
exceeded the paired two-copy controls. The same ordinary mapped scan had
saved about 4 µs in VKMS.

Both AMD cards registered a private XR24 framebuffer in GPU-accessible
system memory (GTT). Reading the panel into this buffer and validating
it there saved **11.62 and 12.13 µs/strip on the Radeon**, and **7.79
and 8.10 on the iGPU**, across two offscreen comparisons. Each compared
the same 184,320-byte input against RAM validation plus a dumb-buffer
copy on that card. The shipping panel benchmark updates one head.
These component timings establish a candidate for a display trial.

The first display trial should test whether the retired GTT buffer
remains cheap to validate after actual scanout. Verify the held shades
on each target and retain a CPU reader through the next flip. If both
pool slots are held, the next frame must be able to compose without
waiting for a slot. A separate guest fixture exercised that ownership
case, row padding and target replacement. Physical flip, refusal and
whole-Session CPU remain open. See
`~/.local/state/t331/validated-stage-mk56s6r1/RESULT.md`.

The December 13 physical profile covers the merged typed journal. In the
two captures the owner spent 78.56 and 72.09 µs/frame in shell transport,
33.18 and 33.18 staging and submitting scanout, 32.42 and 30.89 on flip
completion and retirement, and 19.07 and 16.02 in the outer wait. The
journal worker used 68.94 and 63.54 and the validator 32.21 and 33.06.
Owner rows assign each stack to one category. The timing reference remains
391.43 compositor µs/frame for Sophia and 272.14 for niri.
See `~/.local/state/t331/jh-wjnipf7w/`.

1. **Shell transport.** Separate request acceptance and reply publication.
   Remove redundant work inside the owner visit while preserving fresh
   custody, immediate replies, FIFO order and backpressure.
2. **Journal.** Trace records already available at one emitter before
   grouping handoffs. Preserve individual timestamps, priority, capacity,
   and the visibility of each accepted record.
3. **Native scanout.** Use a contiguous copy for tightly packed strips,
   retain padded-row copying, and remove repeated successful retirement
   work where the owner sees the same head and generation.
4. **Owned-ring validation.** Integrate the exact-capacity read from
   `87b214211` and preserve both generation checks, the exact single read
   and the private immutable result.
5. **Owner wait.** Check whether all thirteen stable interests have a
   backing identity across waits. Group them only when the providers can
   prove identity across replacement. Transient fences and cards stay on
   the direct poll. Keep the direct wait if that prerequisite fails.

Screen the qualifying changes together against the shipping journal on
ext4 using six order-balanced guest pairs, exact releases, byte-for-byte
journal replay, zero missed measured slots and at most 50 µs mean p99
growth. A positive lower paired 95% bound on combined CPU savings advances
the bundle to one two-monitor comparison with the same shipping producer
and niri. Individual component savings may contribute to that bundle.

**Implementation.** Signed candidate `724040368` combines the exact-size
ring read, one primary-head lookup at retirement, a contiguous packed
strip copy and one owner-local pipe wake per drain. External publishers
still ring independently. All 600 traced completion-reply visits had two
local writes before the drain. Removing the duplicate saved 0.315 and
0.333 µs/visit in two component runs. The packed copy saved 0.078 and
0.031 µs/stage on isolated VKMS dumb mappings; the first interval crossed
zero and ordinary RAM regressed slightly. Keep it independently revertible.

The writer already grouped 1,999 of 2,000 binding/prepared pairs in a
traced guest. The completion precedes a separate fallible presentation
transition; 64 such pairs had an intervening record in 16,960 physical
generations. Keep both emissions prompt. The full wait group also retains
its previous disposition: the five missing cross-wait source identities
have the same provider interfaces as the original census. Keep direct
polling. The source checks, workload counts and signed candidate details
are in `~/.local/state/t331/five-critical-KkxnSvIZ/implementation.md`.

**December 13, hotspots after the journal merge.** Two single-head VKMS
captures of the hardware-qualified executable at `d23ee236c` each covered
1,268 consecutive presentations. The five largest named costs in µs/frame,
averaged across the captures, were owner shell transport **76.35**, the
journal worker **62.76**, owned-ring validation **31.50**, strip staging
and scanout submission **31.17**, and CPU inside the owner wait **26.63**.
Another 63.72 of owner work was spread across other or unresolved paths.
The earlier two-head captures ranked flip completion and retirement ahead
of the outer wait. The post-merge physical comparison priced Session as
a whole. The new guest samples locate work and carry no hardware savings claim.

Start inside `ShellFileWire::service`, which accounted for 41.86 and
42.96 µs/frame of the shell total. Separate request acceptance from later
reply publication and retain the fresh authority and release checks at
both boundaries. The next target is the recorder's file operations.
Locking and file identity checks used an estimated 26.4 and 30.7 µs/frame,
and writes and flushes used 18.9 and 17.4. Count records already available
together at the emitter before changing the writer's existing ready batch.
Both boots completed 2,120 frames and released 2,119 predecessors. The
first profiled boot missed one measured slot and the second missed none.
Results and replay are in `~/.local/state/t331/merged-hotspots-R5Sc0mnh/`.
The completed physical profile is in `~/.local/state/t331/jh-wjnipf7w/`.

**December 13, physical qualification.** Merged the typed journal at
`cd5ba0bb6` after six balanced hardware blocks on the two-monitor CPU
panel. Combined CPU fell in all six pairs, from **485.46 to 456.68
µs/presented frame**, a paired saving of **28.78 µs/frame** (95% interval
14.52–43.04). Session fell from 423.43 to 391.43. The producer rose from
62.03 to 65.25, with the paired interval for the increase spanning zero.
Mean fill-to-terminal p99 fell by 1.83 µs. Both Sophia builds reproduced
the same 128 distinct steady shades. All twelve Sophia timing runs had
zero missed measured slots and clean stopped recorder health.

In the same blocks niri used **304.60 µs/frame combined**. The remaining
paired gap is **152.08 µs/frame** (95% interval 134.19–169.98), down
from 180.86. Of that gap, 119.28 is compositor CPU and 32.80 is producer
CPU. Use a profile of the merged compositor to select the next target.
The physical raw windows, release identities, shade tables and checksummed
receipts are in `~/.local/state/t331/panel4-hw-740vk2st/`.

**December 13, recorder budget.** The earlier matched two-head gap was 173.75
µs/presented frame combined, including 143.52 in the compositor. The
physical profiles attributed 100.06 and 104.33 µs/frame to Session's
recorder thread. Those totals include work that production must retain.
Signed diagnostic arm `5b260c894` suppresses only the managed prepared,
native binding, native completion and presented records. Probe the budget
on ext4 with the shipping producer, 120 warmup frames and 2,000 measured
intervals per boot. In calibration, matching each producer submit-to-terminal
window to its delivered kernel flip reproduced all 2,120 shipping native
completion timestamps to the microsecond on one CRTC. The peer independently
reported all 2,119 predecessor releases.

The six paired guest boots per arm measured 488.38 shipping and 371.79
bypass µs/frame combined. All six favored the bypass, with a paired saving
of **116.59 µs/frame (95% interval 84.00–149.18)**. The Session accounted
for 115.78 µs, including 33.91 on its owner. Every boot produced 2,120
presentations, 2,119 predecessor releases and zero missed measured slots.
Mean fill-to-kernel p99 rose 10.00 µs; fill-to-peer-terminal p99 fell
43.33 µs. The two arms each retained 164 other records. Shipping also
retained 8,483 records in the four families. This exceeded the 40 µs/frame
investment threshold. The actual production journal must preserve those
records and earn its own timing result. Pinned inputs and independent replay
are in `~/.local/state/t331/record-bypass-guest-qldx7Jd6/` and
`~/.local/state/t331/four-record-ceiling-84CiiaOX/`.

**Production journal, guest qualified.** Signed candidate `d23ee236c`
carries the four panel records as numbers in the existing bounded queue.
The recorder persists a single ordered stream of typed panel records and
reduced text in private versioned segments. It writes records already
waiting in batches of at most 16. A reader can run
`sophia session events --directory /absolute/private/run` to export the
original text and timestamps from either format. Mark, inspect, keep,
per-name quotas and rotation remain available. Keep produces conventional
text segments. Strict export refuses damaged records. Inspection can
report a complete prefix and flag a torn tail after interruption.

Six new order-balanced guest pairs measured **483.24 → 436.23 µs/frame
combined**, a paired saving of **47.01 (95% interval 18.05–75.98)**, with
all six pairs favoring the journal. Session fell from **422.55 to 374.33**;
producer went from **60.70 to 61.90**. The mean paired fill-to-kernel p99
increased 3.33 µs and fill-to-peer-terminal p99 decreased 4.17 µs.
Each arm presented 12,720 frames, missed zero measured slots and returned
12,714 predecessor releases. All 51,882 candidate records round-tripped
byte for byte from the captured private segments. The initial workspace
test failed when Codex search indexers exhausted the user's inotify watch
limit. Releasing a duplicate restored headroom. On the signed candidate
the default workspace suite passed 6,718 tests and the all-features CLI
and Session suites passed 1,926. Layout, formatting and targeted Clippy
passed.

The physical campaign used signed capture reader `c351025` on both Sophia
arms. It materialized typed evidence after shutdown and reproduced the
complete joined report from an archived capture in both formats. Full guest blocks,
independent decodes and per-arm health are in
`~/.local/state/t331/record-bypass-guest-qldx7Jd6/PRODUCTION.md`.

**Owner scheduling.** The shipping physical trace counted 3.001 owner
passes per frame across 10,800 intervals. In 500 detailed cycles the wire
request, validator and native completion handled separate work. A separate
guest joined the worker's result publication to the outer wait and to the
successful dequeue for 599 frames. Only 73 definitely had a result ready
at entry to the outer receive. Those polls occupied 0.38 µs elapsed per
frame averaged over all 599. Their entire visit through the next wait
occupied 16.47 µs/frame and included snapshot settlement and native
submission. Keep the current scheduling. Blocking-call elapsed time is
not CPU saved. See `~/.local/state/t331/owner-pass-causality-DY7NFKpb/REPORT.md`.

**December 13, cumulative decision.** Branch `perf/t344-panel-cumulative`
at signed `964d49d83` combines checked recorder segment reuse, borrowing
the scanout across validation, and readiness-driven metadata service.
Its device-hidden default workspace gate passed 6,717 tests with 116
ignored. The fourth proposal failed the physical framebuffer prerequisite
described below.

In six order-balanced ext4 VKMS pairs the combined build took **535.85**
µs/presented frame versus **566.78** for its shipping control. The mean
paired saving was **30.93 µs/frame (95% interval −16.38 to 78.23)**;
four pairs favored the candidate. Session accounted for 29.15 µs/frame
of the mean and the producer 1.78. Mean paired p99 grew 5.00 µs. Each
of the twelve arms produced 2,120 presentations and 2,119 releases with
zero missed measured intervals and clean recorder health. Builds and guests
on other cores shared the host during qualification.

Keep the three signed changes on experimental branches. The cumulative
point estimate favored them, but the interval crossed zero and the
predeclared timing gate did not qualify a physical campaign. The last
matched two-head measurement remains **489.86 Sophia / 316.12 niri
µs/frame combined**. Full paired rows, source and binary pins, checks and
launch scripts are under `~/.local/state/t331/recorder-guest-ext4-RAWUIVEJ/`
(`combined-result.json`, `combined-source.json`, `combined-gate.log`).

**December 13, individual whole-Session tests.** The recorder test used the
shipping PGO binary and rebuilt `e3924e635` to its previous binary hash.
The guest verified ext4 at the recorder directory on every boot. In separate
diagnostic boots, 32.5% and 40.2% of 8,000 scored events could share a segment
open. Across six balanced uninstrumented pairs, whole Session plus producer
changed from 540.18 to 518.88 µs/frame. The paired saving was 21.30 µs/frame
(95% interval −2.33 to 44.92). Presentation p99 grew 0.50 µs. The recorder
passed the record-order, storage, cadence and release checks. The interval
crossed zero. See `~/.local/state/t331/recorder-guest-ext4-RAWUIVEJ/RECORDER.md`.

The shipping submit routine executed each of two 2,184-byte copies and one
545-byte copy 1,200 times in a separate trace. The caller still consumes the
detailed report. Candidate `a2a86481f` borrows the prepared scanout through
validation and moves it at submission or refusal. The steady path executed
one 2,176-byte copy per submit and preserved the scripted full reports.
Six balanced VKMS pairs measured 512.73 shipping and 523.07 candidate
µs/frame combined. The paired saving was −10.35 (−40.71 to 20.02); p99
fell 0.50 µs. Neither standalone candidate met the hardware gate. All 24
timing boots delivered 2,120 presentations and 2,119 releases and missed
zero measured slots. The recorder and submit series have separate controls.
See `~/.local/state/t331/submit-small-ilg1hh0Y/RESULT.md`.

The broker candidate `23da4f0ea` saved 0.53–0.55 µs per quiet owner visit
in the protected release fixture, including the outer wait entries. Over
a whole guest boot shipping made 8,668 ordinary broker polls in 8,668 visits.
The candidate made 1,620 polls in 8,847 visits. These counts came from
separate instrumented boots. Six uninstrumented paired boots measured
653.15 shipping and 621.40 candidate µs/frame combined. The paired saving
was 31.75 (−51.49 to 114.99), with four of six pairs favoring the candidate.
Mean paired p99 grew 6.00 µs, all releases reconciled and no measured slot
was missed. Include the candidate in the cumulative guest comparison.
Receipts are in `~/.local/state/t331/broker-wait-01/broker-result.json`.

**December 13, scanout storage on the panel head.** A private system-memory
slot exported through udmabuf retained its pixels across 128 shades and
closed descriptors. A VKMS guest imported the slot and created an XR24
framebuffer. On the physical iGPU at `0000:16:00.0`, PRIME import succeeded
and ADDFB2 returned EINVAL. A dumb-buffer control on that same file created
a 1920×24 XR24 framebuffer with pitch 7,680 and size 184,320. The imported
slot failed with pitches 7,680 and 8,192, allocations for 24, 32, 64 and
128 rows, and both implicit and explicit linear layout. Each probe released
its own resources without changing the displayed framebuffer.

Keep the private immutable snapshot and the existing staging copy on this
head. The driver-owned dumb mapping has a different lifetime on device loss
from a retained CPU image. The private host allocation preserves that lifetime
but cannot reach scanout on the tested head. The probe yields no CPU saving.
The source and receipts are in
`~/.local/state/t331/recorder-guest-ext4-RAWUIVEJ/{import-layout.c,import-layout.log,slot-vkms.serial}`
and `~/.local/state/t331/slot-import-J5v4TuFe/`.

Start the recorder comparison first. Build the scanout-report and broker
fixtures independently against the same pinned control. Design the pixel
lease alongside them, and integrate it after the scanout result and
retirement interface settles. Keep each change independently revertible.
Use the shipping CPU reference of 425.49 compositor and 64.38 producer
µs/frame (489.86 combined) and the matched niri result of 316.12 combined
as the baseline for the 1920×24 changing panel on the two-monitor layout.

1. **Qualify recorder segment reuse.** Apply the existing `e3924e635`
   change alone. Its `Capture` worker handles up to four already-ready
   records under the directory lock, checks the active segment before
   reuse, and releases the file and lock before blocking. Run its queue
   and storage tests, including priority, lone arrival, replacement,
   rotation, quota, shutdown and concurrent inspection. Compare shipping
   and candidate in a whole-Session VKMS guest with the diagnostic run
   directory on ext4. Verify the mount from inside the guest. Use the
   real panel, WM, recorder and producer with identical managed console
   settings. Record ready-group sizes in a separate diagnostic boot and
   remove counters from both timed builds. Check event order, health,
   CPU and presentation p99. The previous 19.89 µs/frame saving was
   measured across two fixture threads.
2. **Reduce Rust moves in native submit and retirement.** Starting at
   `scanout/rendered_scanout/tracked_submit.rs` and `runtime/reports.rs`,
   inventory the return fields each caller actually consumes on success,
   refusal, retry and cleanup. Count the two 2,184-byte copy sites and the
   545-byte site in the release workload. Prototype a small success outcome
   carrying the status and identities needed for state transitions. Let
   callers requiring full detail supply storage for it; preserve existing
   report-producing entry points. Keep owned framebuffers and fences in
   their current custody owner. Exercise submit, busy refusal, failed
   commit, page flip, retirement and teardown with a scripted KMS device.
   Compare full reports from both paths, exact release counts and release
   order. Check optimized assembly and CPU of the full submit/retire
   cycle, including any new allocations, before integrating into Session.
3. **Drive idle metadata-broker visits from owner readiness.** In
   `metadata_broker.rs` and `broker_files/service.rs`, expose the broker's
   current wake/socket interests, registration generation and next
   deadline to both owner-wait paths. Reuse the existing wrapper pidfd
   observation. Take the quiet shortcut only when registration is current,
   there is no staged work or candidate to drain, and the deadline is in
   the future. Readiness, changed interests, ambiguous waits or missing
   pidfds go through ordinary service. Keep the fresh process check before
   servicing work and preserve visit order. Use a protected broker to
   exercise idle, continuous traffic, simultaneous exit and readable data,
   expiry without traffic, reconnect with the same fd number, interrupted
   wait and shutdown. Compare replies and delivery order. Charge the extra
   outer-wait entries and registration changes as well as the skipped polls.
4. **Remove the second panel copy with an exclusive scanout lease.** Start
   with the CPU-reference panel and one supported packed format. Have the
   DRM owner reserve an offscreen pool slot and hand validation a bounded
   destination lease. The validation worker copies directly from the ring
   into that destination, retaining length, extent, generation, format,
   cancellation and deadline checks. Publish an immutable handle only
   after validation succeeds. Track immutable consumer leases separately
   from KMS use; permit another writer only after both have ended. Keep
   DRM submission and retirement on their existing owner. Use the ordinary
   owned snapshot and staging path when no eligible slot is free or the CPU
   mapping, format, pitch or target generation is unsuitable. On late refusal release the
   reservation and use a still-valid immutable image or perform a fresh
   validated acquisition; avoid rereading an old ring generation as if
   its bytes were still current. Test a producer overwriting its slot,
   retained consumers, two busy destinations, padded rows, cancellation,
   submit failure, head replacement and unplug during retirement. Check
   pixels and one release per lease. Price CPU reads from the actual GPU
   mapping and charge producer, validation and owner together.

**Integration and shipping.** Run the affected crate checks and existing
workspace gate for each candidate. Compare candidates individually in
device-free fixtures and whole-Session runs; preserve promising small
changes for a measured combined build. On hardware, compare shipping and
the integrated candidate on the pinned two-output layout and producer.
Use both 128-shade checks, six order-balanced uninstrumented timing pairs,
2,000 presented intervals per arm, exact releases, zero missed measured
slots and clean recorder health. Use the existing positive paired 95%
lower bound for combined CPU savings and at most 50 µs mean paired p99
growth. If the combined build regresses, remove one change at a time to
locate the interaction. Include niri in the final matched comparison to
establish the remaining gap. Merge qualifying changes independently of
the others; retain the previous installed release for rollback and check
both heads with the production Lom build before claiming a live-desktop
benefit.

**December 13, architecture and Rust review of the physical profiles.**
The first whole-Session comparison remains shipping versus validated
segment reuse alone (`e3924e635`), with real panel arrivals on ext4.
The existing 60 Hz replay saved 19.89 µs/frame across emitter and
recorder. The incremental interval for grouped writes included zero.
Measure combined Session and producer CPU, presentation p99 and recorder
integrity. Keep the producer and the managed console configuration
identical across arms.

Three follow-ups emerged from independent reviews of the recorder, owner
and validation paths. The physical samples nominate experiments. They
also put the smaller Rust changes in perspective.

| Candidate | Evidence | Next discriminator |
|---|---|---|
| Smaller return values in native scanout | The shipping executable moved 2,184 bytes at two instructions in tracked submit, one sampled in each run. Both runs also sampled a 545-byte copy at a third instruction. The full set of non-strip owner memcpy/memmove leaves accounts for about 15 µs/frame in each run and includes unrelated sites. | Count calls and identify the fields consumed on successful submit and retirement. Compare a compact outcome plus caller-owned detail with the shipping result in a fake-KMS replay. Preserve framebuffer ownership, error detail and cleanup on every exit. |
| Idle metadata-broker service driven by readiness | The complete broker poll path accounts for about 10 and 4 µs/frame across the two owner profiles. The outer wait already observes the wrapper's exit. | In a real protected idle-broker fixture, count visits that could be skipped and charge the additional socket and wake interests to the outer wait. Preserve deadlines, subscription replacement, staged work and fresh custody checks. |
| One fewer panel pixel copy | Of 78 and 77 validator samples, 58 and 56 pass through the 184,320-byte payload read into an owned snapshot. The later framebuffer fill accounts for 24 owner copy samples in each capture, roughly 9 µs/frame. | If pursued, test whether an exclusively leased scanout backing can also serve immutable consumers, charging validation reads from the mapping. Include the previous frame still scanning, two occupied slots, differing pitch and fallback. Generation checks alone do not make producer memory immutable. |

Two smaller Rust ideas were priced directly. The recorder's lock-file
open and validation accounted for 54 and 68 physical samples. In an
uncontended ext4 loop, a writer-private lock descriptor with explicit
unlock and name, inode, ownership, mode and link checks before and after
each acquisition saved 0.60 µs **per acquisition** on each of two cores.
An implementation still needs recovery from path replacement and concurrent
snapshot readers. Preallocating 256 bytes before formatting each fixed
panel record saved 0.14 and 0.17 µs **per four-record frame** in a local
format-and-drop replay. Both arms produced the archived bytes for all
8,480 records. Neither figure is a whole-Session saving. Leave both behind
the segment-reuse comparison. Recount, disassembly and release probe
receipts are in `~/.local/state/t331/architecture-review-S3NympGy/`.

**December 13, appending already queued panel records on ext4.** Twelve
balanced three-arm blocks replayed the same four records per frame at
60 Hz. The emitter sent two records together twice per frame, using the
same queues and two pinned threads in every arm. Each process wrote to a
fresh directory on the filesystem that holds the physical panel receipts.

| CPU in µs per replayed frame | Emitter | Recorder | Sum |
|---|---:|---:|---:|
| Shipping | 31.38 | 119.40 | 150.78 |
| Reuse validated open segment for ready records (`e3924e635`) | 30.25 | 100.64 | 130.89 |
| Open reuse and a two-record vectored append | 29.71 | 94.50 | 124.21 |

Open reuse saved 19.89 µs/frame against shipping (paired 95% interval
11.38 to 28.40) and won all twelve blocks. Grouped writes saved 26.58
against shipping (15.78 to 37.38). Their incremental saving over reuse
was 6.69 (−2.19 to 15.56), below the predeclared criterion to advance.
In a separate 60-frame trace, shipping and reuse each issued 240 writes
to the segment. The grouped arm issued 120 vectored writes. Every timed
pair found a partner under the scripted delivery schedule. Real Session
arrival timing can reduce this opportunity.

All three arms persisted identical bytes for an 8,480-record fixed-stamp
replay. Thirty fixture tests passed, including short writes crossing a
record boundary, quota, rotation and file validation. Keep grouped writes
as a fixture experiment. The remaining question for open reuse alone is
whether its saving survives real Session arrivals and whole-process CPU
accounting on ext4. The prior six-pair whole-Session guest interval
included zero. Keep the shipping recorder pending that evidence. The
fixture, criteria, results and trace counts are in
`~/.local/state/t331/append-ext4-IHtCYFva/`.

**December 13, physical compositor profiles.** The same two-monitor CPU
panel ran in Sophia, niri, niri, Sophia order. All four checkpoint sets
verified, and replay reproduced the thread accounts over 1,320 or 1,321
presentations per capture. The uninstrumented compositor gap below remains
143.52 µs/frame. The profiles locate CPU spent inside each process.

| Thread CPU in µs per presented frame | First capture | Second capture |
|---|---:|---:|
| Sophia owner | 294.14 | 295.91 |
| Sophia diagnostic recorder | 100.06 | 104.33 |
| Sophia immutable-buffer validation | 33.22 | 31.92 |
| niri main thread | 273.37 | 279.66 |
| niri GPU command submission thread (`niri:cs0`) | 29.64 | 38.03 |

The recorder is the first optimization target. In the two captures,
88 of 251 and 105 of 258 recorder samples passed through the file-open
and validation helper, and 62 and 53 were writing event data. Both
compositors also sampled atomic submit on their main thread. Some kernel
and graphics driver leaves lacked symbols. Thread clocks include that CPU.
The stacks and thread receipts are in
`~/.local/state/t331/hp-d3Q57WUU/attribution.json`.

Price a bounded append of **records already queued** against shipping on
the same filesystem, charging both recorder and emitter CPU. The previous
ready-segment candidate reused opens but still issued about four writes
per frame. Compare that candidate as a third arm to isolate the benefit
of issuing fewer writes. Keep lone records prompt, preserve priority,
sequence, rotation, quota accounting, file validation and error reporting,
and check the persisted bytes. Whole-process savings need a separate
timing comparison.

**December 13, matched two-monitor comparison with niri.** Six physical
blocks exercised all six orders of the historical card-local Sophia host
(`07dbaeb39`), the shipping CPU-reference host (`82dc55ccb`), and niri.
Both Sophia timing arms used the same managed launcher and CPU panel peer.
The changing 1920×24 strip was on the 60 Hz iGPU output, with the Radeon
output enabled. Each timed arm covered 2,000 presented intervals.

| CPU in µs per presented frame | Compositor | Producer | Combined |
|---|---:|---:|---:|
| Historical card-local Sophia | 483.12 | 63.30 | 546.42 |
| Shipping Sophia | 425.49 | 64.38 | 489.86 |
| niri | 281.96 | 34.15 | 316.12 |

Shipping saved 56.56 µs/frame combined against historical Sophia (paired
95% interval 48.65 to 64.47), with a saving in every block. Mean paired
Sophia fill-to-terminal p99 fell 6.17 µs. Shipping used 173.75 µs/frame
more than niri (165.31 to 182.19). The compositor accounts for 143.52
(134.72 to 152.33) of that difference and the producer for 30.22
(24.98 to 35.46). Both Sophia shade tables matched across all 128 shades.
All 20 checkpoints verified, and replay of the 18 timing receipts
reproduced the result with zero late slots in the counted intervals.
Evidence is in `~/.local/state/t331/hg-b9wq7cx6/result.json`.

Focus the next attribution on physical compositor CPU. Use the same panel
and display layout, separate owner, recorder, validation and other thread
CPU, and compare on-CPU stacks with niri over presented intervals. The
guest profiles nominate native service after the owner wait and recorder
work. The matched hardware run establishes the process-level gap but does
not assign it to either path. This comparison covers the CPU-reference
panel workload. The live desktop uses the separately built GPU-readback Lom.

**December 13, formatting panel records on the recorder thread.** Candidate
`4c65f712a` queues a timestamp and the fields of each of the four panel
records. The recorder formats accepted entries into a reusable string.
Both versions reproduced all 8,480 archived payloads in sequence and kept
the timestamps within the emitting calls. Full and disconnected queues
preserved ordinary and priority admission and the discard counts.

In sixteen paired 60 Hz replays the Session owner saved 6.64 µs/frame
(95% interval 5.11 to 8.18). The recorder used 2.35 µs/frame more.
Together they averaged 132.94 µs/frame on shipping and 128.65 on the
candidate. The combined saving was 4.29 µs/frame (−0.56 to 9.14).
At 600 Hz the combined saving was 1.84 µs/frame (1.39 to 2.30). These
replays cover the capture handoff and the recorder's file operations on
tmpfs. The ordinary-cadence interval crossed zero, so keep the candidate
on its branch. The shipping two-monitor result remains 495.68 µs/frame
for the whole Session and producer. Receipts are in
`~/.local/state/t331/record-handoff-lI4aN8d4/RESULT.md`.

**December 12, the two socket notifications serve different requests.**
Three traces of the shipping Session each covered 600 single-output VKMS
presentations. Each contained 600 journal replies and 600 write replies.
No call to shell file service published both. In the trace with 9P tags,
each 415-byte write received its 11-byte reply in the same call. The
adjacent 23-byte read waited for a later call to publish its 441-byte
journal reply. All 599 read replies with a matching request inside the
window followed this pattern. Keep immediate write acknowledgement.

The local 9P wake pipe received two bytes in separate writes and drained
both in one read, once per frame. Removing the second write saved 0.33
and 0.34 µs per sequence in separate thread-CPU replays. SDK candidate
`f2b5450` saved 0.29 and 0.41 µs per exchange on the same cores when
replaying the four measured message sizes through the ring. These
component prices do not change the shipping two-monitor figure of
495.68 µs/frame combined.

The next target is the handoff from the Session owner to the diagnostic
recorder. In the two shipping profiles, native completion tracing appeared
in ten owner samples during retirement in each. Formatting and sending the
record accounted for eight and nine of those samples. Price the full
handoff for the four panel records, charging both threads and preserving
record bytes, priorities and overflow counts. The wire traces, paired
replays and stack counts are in
`~/.local/state/t331/owner-wire-oETNAtOD/RESULT.md`.

**December 12, the idle Factotum supervisor.** Two guest profiles of the
shipping panel binary charged the unlock supervision thread 9.82 and 9.49
µs per presented frame. A separate 23-second trace found 1,146 timed
waits and 1,146 socket receive calls while the agent was idle. The thread
also checked its child process 23 times.

Candidate `9bb55281c` lets the owner sleep on the Factotum socket and a
work notification once the PAM client, protocol pipeline and launch queue
are quiescent. A new attempt, launch submission, invalidation or sender
disconnect wakes it. Outstanding reservations, cleanup and PAM work keep
their bounded progress turns. In the same guest workload, the final
candidate took 23 scheduled turns and made 23 receive calls across
1,380 frames. The child checks still ran 23 times. Thread CPU fell from
8.49 to 0.27 µs/frame in these two instrumented boots.

The WM policy file thread independently took 1,146 turns and made 3,438
poll calls in each trace. Its idle turn checks custody, revocation and
staging or authentication progress. Changing that timer requires a wake
source or deadline for each fact it currently checks.

Across the six paired single-output VKMS comparisons, combined Session and
producer CPU averaged 444.43 µs/frame on shipping and 442.35 with all
three changes on `bf984f2ac`, which combines the idle supervisor, checked
recorder segment length and exact-size ring payload read. The paired saving was 2.08 µs/frame (95%
interval -10.34 to 14.51), with 3/6 pairs favoring the candidate. Session
accounted for 3.52 µs/frame of the paired difference and the producer for
-1.44. Mean fill-to-presentation p99 changed by -1.83 µs. Every boot
completed 2,120 presentations and 2,119 predecessor releases. All measured
slots were on time.

Keep the three signed changes available for future comparisons. The
cumulative candidate missed its guest qualification, so the shipping
binary remains in place and no two-monitor run was scheduled. Its last
qualified result is 495.68 µs/frame combined. The shipping profiles point
back to the Session owner's shell transport. Its poll function appeared in
58/374 and 55/363 owner samples, with custody liveness in 18 and 21 of
those and socket messaging in 14 and 10. Receipts are in
`~/.local/state/t331/idle-workers-21rtrTho/RESULT.md`.

**December 12, use of the recorder's checked segment length.** Shipping
validates the open event file, then reads metadata from the same
descriptor again for its length. Candidate `af31f87ab` uses the length
from validation to decide rotation under the existing directory lock.
Across 1,380 presentations per recorder trace, metadata calls fell from
12.10 to 8.07 per frame. Lock and write calls stayed near 4.03 per frame.

Replaying 8,480 real panel records per block on tmpfs, the candidate saved
1.64 µs of recorder thread CPU per four records (paired 95% interval
1.49 to 1.79) and 1.67 on another core (1.62 to 1.73). Each of the 24
pairs per core favored the candidate, with identical output bytes. Both
arms preserved exact-fit and one-byte-over rotation, and refused files
with unsafe modes or links. These measurements price the recorder work
for one panel frame. They exclude producer and display work.

The cumulative candidate `c343e8a73` adds the exact-capacity ring read
from `87b214211`. In six uninstrumented single-output VKMS pairs, Session
plus producer averaged 453.61 µs/frame on shipping and 437.73 on the
candidate. Five pairs favored the candidate. The paired saving was 15.88
µs/frame (95% interval −3.88 to 35.64). Mean fill-to-presentation p99
improved by 0.33 µs. Every run completed 2,120 presentations and 2,119
predecessor releases with zero missed measured slots. The bundle missed
its whole-workload gate. Preserve both changes on their signed branches
for a larger cumulative candidate. The last qualified two-monitor result
remains 495.68 µs/frame combined. Receipts are in
`~/.local/state/t331/recorder-length-vupajLjd/RESULT.md`.

**December 12, keep the owned ring for changing panel images.** Moving a
new sealed file directly into the production validator removed the
184,320-byte payload read. It also raised combined producer and validator
CPU from 22.98 to 139.17 µs per publication in one run and from 23.02 to
151.38 in the other. Each run had twelve balanced blocks and five
retained snapshots over two ring slots. The sealed arm filled its backing
directly and received a free in-process descriptor handoff. Most of its
extra CPU was on the producer. These component timings cover new images.

In a separate three-thread fixture, returning exclusively owned
destinations saved 0.73 µs per publication beyond the exact-capacity read
in one run (95% interval 0.10 to 1.36) and −0.02 in the other (−0.30
to 0.25). Keep the current allocation and release rules. The
exact-capacity read saved 0.75 to 1.36 µs per publication across the
four series. Signed `87b214211` on `perf/t344-exact-payload` carries
that patch on the current source for a cumulative comparison. Its
native PGO build completed 2,120 presentations and 2,119 predecessor
releases in a single-output guest with zero missed measured slots.
This was a correctness run. The dual-output shipping figure remains
495.68 µs/frame. Evidence is in
`~/.local/state/t331/pixel-transfer-hCZU1IqF/RESULT.md`.

**December 12, the cost of the three owner waits.** Over 1,380 guest
presentations the shipping owner waited on 14, 15 and 17 descriptors once
each per frame. A second guest boot traced 59, 59 and 60 such waits. All
13 shared entries stayed quiet during that sample. The DRM card and fresh
fence appeared only in the longest wait. Two of the five pidfds watched
the same panel wrapper for separate custody and supervisor observations.

In a device-free replay, updating the whole epoll set cost ten registration
changes per frame and raised mean owner CPU on both cores. Keeping the
13 shared entries registered and polling the transient sources directly
saved 6.80 µs/frame (paired 95% interval 5.14 to 8.45) and 6.51 (4.38
to 8.65). The direct arm used its existing poll array. A group wake took
a zero-time sample of the original array to recover simultaneous ready
and hangup flags. Repeating with separate pidfds for the same live
wrapper saved 5.98 and 6.55 µs/frame. These are thread CPU costs for
three simulated waits, including fence replacement. The guest supplied
the wait sets and the replay used timers for display completion.

The first eight entries with a concrete ownership path were the owner
eventfd, three server wake pipes, two plain relay sockets and two panel
custody pidfds. Grouping just these saved 1.61 µs/frame (−0.08 to 3.29)
and 0.84 (−0.85 to 2.53) in the paced replay. When a relay woke each frame
and was replaced every eighth frame, rebuilding the group cost 1.01 and
1.04 µs/frame more than direct polling. Keep the shipping wait. Reopen
this path if more sources acquire stable identity across waits or a
workload shows different readiness. The physical baseline remains
495.68 µs/frame combined. The source census, intervals and guard cases
are in `~/.local/state/t331/owner-wait-price-n8xPzVcf/RESULT.md`.

**December 12, keep the shipping recorder.** Two guest profiles of the
qualified four-record binary put the recorder at 80.3 and 73.1 µs per
presented frame. In two separate boots, 2,741 and 2,697 of 8,000 records
could share an open with an already queued neighbor. The candidate kept
the directory lock and checked segment for up to four ready records.
It rechecked the active name, file identity, permissions, links and length
before appending and released the lock before waiting.

Separate 23-second recorder-thread traces showed opens falling from 8.06
to 5.12 and lock calls from 4.03 to 2.55 per frame. Both arms still
issued 4.03 writes per frame. In six uninstrumented guest pairs, combined
CPU averaged 473.94 µs/frame on shipping and 434.55 on the candidate.
Five pairs favored reuse. The paired saving of 39.39 had a 95% interval
of −30.67 to 109.46. The first control cost 612.24 µs/frame and remains
in the comparison. Mean p99 increased 0.67 µs. All arms completed 2,120
presentations and 2,119 predecessor releases with zero missed measured
slots. The change missed its CPU gate. Keep it off the physical and
deployment paths.

The immutable-buffer validator used 30.0 and 28.0 µs/frame in the two
guest profiles. Of 26 and 28 stacks in its validation function, 14 and
25 reached the payload read, and 7 and 2 reached the memset before it.
The parked `cpu-ring-read` patch `212e2fb15` applies cleanly to master.
In two device-free repetitions on 184,320-byte panel payloads, its
exact-capacity read saved 1.15 and 1.13 µs of calling-thread CPU per
copy, with all 24 pairs favoring it each time. The fixture verified exact
bytes, excess-capacity bounds and short reads. It omits worker dispatch
and display. Preserve this candidate for a cumulative comparison. The
larger remaining cost is the payload read into independently owned memory.
The shell service also remains visible. Of 58 and 55 owner stacks there,
18 and 21 ended in a custody check and 10 and 6 in the ring write.
Prior decisions on caller-fresh checks, image receives and journal flushes
apply. Timing, traces, exact binary offsets and the patch are under
`~/.local/state/t331/ready-records-JStoJtlf/`. The previous shipping
profiles are in `~/.local/state/t331/post-records-stacks-XQpeIEBs/`.

**December 12, cumulative panel records qualified on two monitors.**
Master incorporates the four-record change at `82dc55ccb`. Across eight
paired hardware runs, Session plus producer CPU fell from 515.71 to
495.68 µs per presented frame. The paired saving was **20.03 µs/frame
(3.9%, 95% interval 0.80 to 39.27)**. Seven pairs favored the change.
Session CPU fell from 452.83 to 431.20, saving 21.64 µs/frame (8.28 to
34.99). Producer CPU went from 62.88 to 64.49. Its paired change was
consistent with either a saving or an increase. Mean fill-to-presentation
p99 improved by 3.75 µs. This run compared two Sophia builds.

The bundle includes `f4fb22edb` and also passes prepared and presented content records directly
to the managed recorder. Custom stdout callbacks still receive those
lines. Reconstructing 25,440 prepared and 25,440 presented records from
the last physical campaign matched both the archived bytes and the
shipping text reducer.

The shipping PGO control rebuilt byte-for-byte at `c1b89e13b`. Across
six paired single-output VKMS runs, combined CPU fell from 475.01 to
445.93 µs per presented frame. All six pairs favored the bundle. The
paired saving was 29.08 µs/frame (95% interval 19.25 to 38.92).
Whole Session saved 28.55 (18.25 to 38.86), including 27.28 on the
owner thread. The producer saved 0.53 (−0.88 to 1.94). Mean
fill-to-presentation p99 increased by 11.33 µs against the 50 µs
allowance. Every boot retained both content records for all 2,120
presented generations and all 2,119 predecessor releases, with zero
missed refresh slots. The estimate covers all four record types together.
In a separate boot the packaged binary sent 4,240 prepared and presented
records to the recorder, alongside 4,243 native binding and completion
records. On hardware, both builds matched across all 128 held shades.
Each of the 16 scored runs returned all 2,119 predecessor releases and
had zero late sampler slots. The first attempt at pair eight had a
10.0008 ms gap in the candidate's CPU sampler. Both arms were preserved
and repeated consecutively on the same boot. Replaying the scored runs
reproduced the full result and verified 478 checkpoint hashes. See
`~/.local/state/t331/content-hw-yuvpm596/review/replay.log`.
Guest receipts are in
`~/.local/state/t331/content-records-4F35Q1DT/RESULT.md`.

**December 12, direct capture of native panel records.** Retain
`f4fb22edb` for a cumulative comparison and keep shipping on master.
On dual-output hardware the candidate used less combined CPU in all six
pairs. Shipping used 454.42 compositor and 69.47 producer µs/frame
(523.90 combined). The candidate used 443.95 and 64.36 (508.31 combined).
The paired combined saving was 15.58 µs/frame, about 3.0%. Individual
pair savings ranged from 1.93 to 42.53. The 95% interval of −0.54 to
31.71 crossed zero, so the standalone change missed its qualification
criterion. Compositor saving was 10.47 (−0.98 to 21.92) and producer
saving was 5.12 (−0.65 to 10.88). Mean paired p99 fell 0.50 µs.
Both arms matched on all 128 held shades. All twelve timing runs had
zero late slots and each released 2,119 predecessors. The archived
captures reproduced the full result and verified 370 checkpoint hashes.
See `~/.local/state/t331/typed-hw-31g1cm6v/review/replay.log`.
When another compatible change is ready, compare the bundle directly
against shipping and use its measured saving for the decision.

Candidate
`f4fb22edb` passes the binding and completion fields directly to the
managed Session recorder. Each of the two binding sites and the completion
site constructs a record containing only numbers and flags. The managed
CLI queues its canonical text once. Arbitrary messages still pass through
the text reducer. A visible console or a different tracing subscriber
still receives the original text event.

The candidate reproduced the stored bytes of all 25,440 bindings and
25,512 completions in the last twelve physical timing runs. A device-free
test exercised both dispatch paths, maximum-width counters, and the eight
combinations of completion flags. Both builds used the shipping PGO
profile and features. The rebuilt control matched the hardware binary
byte for byte.

In six balanced, single-output VKMS pairs, combined CPU fell from
477.08 to 462.57 µs per presented frame. All six favored the candidate.
The paired saving was 14.51 µs/frame (95% interval 1.29 to 27.73).
Whole Session saved 14.37 (3.23 to 25.51) and its owner thread saved
16.13 (4.44 to 27.81). Producer CPU was 58.14 versus 58.00.
Mean paired fill-to-presentation p99 rose 2.50 µs. All twelve runs
retained the full sequence of 2,120 presentations and 2,119 predecessor
releases, with zero missed intervals.
A separate boot counted 4,243 calls to the direct capture function and
persisted 2,120 bindings plus 2,123 completions. Guest receipts are in
`~/.local/state/t331/typed-panel-1GD96ocj/RESULT.md`.

**December 12, diagnostic field matching on the Session owner.** Keep
the shipping implementation. Candidate `5b21df66b` increased compositor
CPU in every hardware pair. In two profiles of
the merged PGO executable on VKMS, 41 of 419 and 35 of 395 owner-thread
samples passed through diagnostic record reduction. Each profile had 28
owner samples in its substring search. The changing panel emits prepared,
native binding, native completion and presented records for each
generation. All twelve prior managed hardware timing runs
retained one of each for every counted generation.

The candidate searches for the existing 18 private field-name fragments
in one pass at the same point in validation. Against the shipping reducer,
156,420 replay inputs yielded byte-identical output. Across twelve paired
blocks of 2,000 archived generations, reducing the four records cost
11.29 versus 2.60 µs per generation on the calling thread.

In six fresh paired 60 Hz guest runs with profiling removed, combined CPU
fell from 536.23 to 514.54 µs/frame. All six pairs favored the candidate.
The paired saving was 21.69 µs (95% interval 7.42 to 35.97). Owner CPU
fell by 22.24 (11.36 to 33.12). Producer CPU was 58.57 versus 58.44.
Mean fill-to-presentation p99 rose 4.83 µs. Each run presented 2,120
generations and released 2,119 predecessors, with no measured slot
misses. These ordinary release guest timings and the reducer replay
measure different scopes. The preceding managed hardware campaign
measured 513.01 µs/frame combined. Sources, build pins, profile stacks,
comparisons and qualification receipts are in
`~/.local/state/t331/merged-stacks-UNEyyCnW/RESULT.md`.

The rebuilt PGO control reproduced the last managed hardware binary
byte for byte. With the same training input, the compiler found profile
data for fewer Session functions in the candidate. Two balanced guest
pairs using the final hardware binaries gave opposing combined CPU
results. The candidate cost 2.71 µs/frame in the first pair and saved
3.26 in the second. All four runs passed the presentation and release
checks with zero missed slots.
The reference and candidate passed all 14 native argument and descriptor
checks. The full candidate workspace suite passed 6,373 tests with 112
ignored.

On the two physical outputs the shipping compositor used 449.91 µs/frame
and the candidate used 459.93. The paired **increase was 10.02 µs/frame**
(95% interval 1.23 to 18.81). Producer CPU was 63.52 versus 62.86.
Combined CPU went from 513.42 to 522.79, an increase of 9.37
(−0.15 to 18.88). Five of six pairs favored shipping on combined CPU.
Mean paired p99 improved by 1.50 µs. Both arms matched on all 128 held
shades. All twelve timing runs had zero late slots and released 2,119
predecessors each. Replaying the archived runs reproduced the full result
and verified 370 checkpoint hashes. The cause of the compositor regression
is unresolved. See `~/.local/state/t331/field-hw-fu8p1jri/review/replay.log`.

Next, price emitting the native binding and completion records. The
backend formats each as text, the CLI tracing subscriber collects the
message, and Session parses it before queueing it for the recorder.
Compare that path with passing the fixed fields directly from the emitting
sites, preserving field validation, ordering, timestamps, and the ordinary
text interface. Use the shipping profile-guided build and check persisted
output and whole-process CPU in the guest before another physical run.

**December 12, managed diagnostic I/O qualifies on dual-output hardware.**
Master incorporates the changes qualified at `8463cac53`. Across six paired runs,
Session plus producer CPU fell from 537.13 to 513.01 µs per presented
frame. All six favored the candidate. The paired saving was 24.12 µs
(4.49%, 95% interval 9.86 to 38.37). Session CPU fell from 479.64 to
450.22 µs. Producer CPU rose from 57.49 to 62.79 µs, with a paired
increase interval of −0.45 to 11.05. Mean paired fill-to-presentation
p99 rose 1.83 µs against the 50 µs allowance.

Both builds produced matching display CRCs across 128 shades. All twelve
timed runs presented 2,120 panel images and released 2,119 predecessors
each, with zero late slots. Each counted window had 79 observations of
the active panel plane and zero presentations on the idle output.
Replaying the process-clock bounds and paired intervals from the saved
runs reproduced the result. The 537.13 control comes from this managed
console campaign. The earlier 413.94 control used raw console capture.
This run included no niri arm. Receipts are in
`~/.local/state/t331/mh-cjtwllb0/result.json`.

**December 11, CPU inside the panel submission.** The saved dual-output
turn trace reproduces 55.884 owner µs/frame after shell service on each
of 500 image-ready wakes. It has no samples between the entry and exit
clocks. The one-head captures do have stacks. Reading the execution mode
from perf corrects the kernel/userspace split in the physical panel table
below. The driver-facing atomic submission accounted for 20.58 and
18.54 µs/frame in kernel mode. Strip fill accounted for 8.02 and 7.42.

The physical dual-output run measured **56.77 owner µs/frame** in this
call. Of 500 selected generations, 496 had a unique image-worker wake.
The 300 samples covered 300 different frames. Kernel atomic submission
accounted for 20.82 µs/frame, strip fill for 7.57, damage accounting for
1.51 and userspace inside atomic submission for 0.95. The 22.14 µs/frame
initially unassigned included installation trace output (2.84), presented
input projection (2.27) and primary atomic request construction (2.08).
The second partition left 7.95 µs/frame unresolved. A fresh perf decode
and the independent replay reproduced the original totals. Postflight
passed, with 2,048 confirmed overlay flips and zero late sampler slots.
See `~/.local/state/t331/panel-cost-4ru9AuDI/review/FINDINGS.md`.

Candidate `a09a5abcf` sends one overlay property (the strip framebuffer)
on a steady presentation. Entry and re-entry send all ten. The pool owns
one immutable placement for its output and target generation. Device-free
tests applied both request shapes to the same initial plane state and
found the same result, including the caller's primary and cursor changes.
They exercised a refused commit, removal and a replacement plane with
reused numeric handles and new geometry.

With a mock submitter, building and dropping the release-mode request took
220.10 ns for all ten properties and 128.75 ns for the steady request.
All 32 paired blocks favored the smaller request. The 91.35 ns difference
covers userspace only. The 20.82 µs in the kernel includes work both paths
must perform. Actual savings there remain open.

**Physical decision.** Keep the shipping update and park `a09a5abcf`.
Both builds produced the same 128 held shades. All 14 runs passed postflight
and cleanup. Across six timed pairs, shipping used 351.02 compositor and
62.92 producer µs/frame (413.94 combined). The candidate used 349.38 and
59.44 (408.82 combined). Four pairs favored the candidate. The mean paired
combined saving was 5.13 µs/frame (95% interval −10.33 to +20.58).
Compositor saving was 1.64 (−9.21 to +12.49). Mean paired p99 fell 2.50 µs.
The combined CPU interval crosses zero. All checkpoints, shade tables and
timed rows replayed in `~/.local/state/t331/fb-qspqn9qb/review/replay.py`.
The device-free fixture remains in `~/.local/state/t331/panel-fb-Dzg2L0Ig/`.

**Next target.** Reusing the saved dual-output profile gives 46.28 owner
µs/frame in shell service on the 496 image-ready visits immediately before
native service. The phase contained 233 samples across 232 frames, worth
46.98 µs/frame before normalization. Of these, 131 were inside
`queue_projection`. Trace dispatch accounted for 54 (10.73 µs/frame);
the other 77 accounted for 15.30 µs/frame. These are disjoint portions
of one instrumented run. Each of the six shipping timing arms emitted one
native binding row per generation. The cost of those rows alone and the
cost in an ordinary uninstrumented desktop remain unmeasured.

The device-free replay at `352cc1210` advanced 600 new 1920×24 panel
images across two logical outputs with two mirror heads each. It ran both
300 consecutive updates per output and an alternating schedule. Every
update built one display list, collected zero retained application-surface
sources, delivered two head plans and bound one retirement claim. The
list carried the current shell image. Reusing geometry compared equal to
the full plans on 594 updates. First use and two placement changes on
each output required six full builds. Both heads got the right pixels,
the idle frame stayed put and all 600 resources received exact release.

Keep the shipping planner. Across twelve paired release blocks, geometry
reuse saved 0.21 µs/update with logging disabled on both schedules. With
identical binding records enabled in both arms the paired savings were
0.17 µs (95% interval 0.05 to 0.29) on consecutive updates and 0.09 µs
(−0.03 to 0.22) on alternating updates. Writing the two binding rows
through the fixture's formatting subscriber cost 4.20 and 4.17 µs/update
respectively. These figures cover the setter on simulated heads. An
archived managed desktop session also contained 4,956 binding rows and
32,795 completion rows across its retained event segments. Their cost
on the desktop remains unmeasured.

**Managed diagnostic cost.** The installed launcher sends ordinary console
output to `/dev/null`. The structured recorder has its own filter. At the
packaged default of info, a counted field in each binding and completion
was formatted twice. With console logging off it was formatted once and
both records still reached disk. The archive does not identify any
inherited console-filter override on that particular login.

On `fad0d6973`, a release fixture used the CLI subscribers, a real capture
directory and the recorder worker. In twelve paired blocks, skipping console
formatting for a verified null stdout while keeping its filter saved 4.79
emitting-thread µs per binding/completion pair (95% interval 4.06–5.52).
The complete process saved 5.54 (4.83–6.24). All twelve pairs favored the
change. With the console already off, the caller difference was −0.01
(−0.72 to +0.71). Each capture retained the exact 1,024 timed rows in order
with zero drops or storage errors. An ordinary output file still got both
event types, and the CLI pipe and refusal tests passed. These costs apply
per event pair in the fixture. A timed campaign that writes stdout to a
file uses a different path. Keep the previous physical totals.

The candidate at `8463cac53` on `perf/t344-managed-diagnostic-io` keeps
the console filter active and skips formatting when the managed launcher
marks its discarded output and stdout is the null device. The writer
appends through the file it validated under the directory lock. Rotation
opens and validates the new segment. For 1,026 records and final sync,
the active segment opened 1,027 times against 2,053 on shipping. Both arms
opened the lock 1,028 times.

Across twelve paired release blocks on December 11, measured process CPU
per binding/completion pair went from 51.41 µs on shipping to 44.65 with
the writer alone and 39.03 with both changes. The writer saved 6.76 µs
(paired 95% interval 5.54–7.98). Skipping discarded console formatting
saved another 5.62 (4.54–6.70). The combined saving was 12.38
(11.28–13.48), including 5.16 (4.91–5.41) on the emitting thread.
Every timed capture retained all 1,026 ordered messages with zero
suppressed events, drops or storage errors. Separate controls covered
visible output, rotation with suppression and refusal after file replacement.
The source pins, inputs, receipts and intervals are in
`~/.local/state/t331/managed-io-FZ6fAhRi/RESULT.md`.

**Combined managed-session guest result.** Across six paired 60 Hz VKMS boots per arm, the two
changes together reduced Session plus producer CPU from 567.42 to 528.83 µs
per presented frame. The paired saving was 38.58 µs (95% interval 23.04 to
54.13). All six pairs favored the candidate. Session alone saved 37.44
(20.72 to 54.17), including 23.02 on its owner thread. Producer CPU went
from 57.81 to 56.67, with a saving interval of −1.16 to +3.44.

Both ordinary release builds used the December 11 hardware campaign's
panel peer and transaction settings, one virtual head and their launcher's
managed null redirection. Each arm presented 12,720 panel images, wrote
51,882 ordered records and missed zero slots in the counted windows. The
package checker and an independent replay agreed on the CPU totals. Source
and binary pins, preflight corrections and all six pairs are in
`~/.local/state/t331/managed-pair-8UnzxMrJ/RESULT.md`.

Both timed arms on physical hardware used the managed Session console.
The stock panel wrote its own journal and the Session recorder supplied
the presentation timestamps. An offline replay reproduced all 2,120
timestamps in an archived capture and refused a missing Session binding
even when the panel log contained a copy. Runner revisions and replay
receipts are in `~/.local/state/t331/mio-hw-0xphDeZZ/RESULT.md`.

The first timed control lacked plane samples. Its reader tried to read
debugfs in the host mount namespace, where it was unmounted. The completed
comparison excludes that attempt and uses the private mount setup from
the shade checks. The original control and reader are preserved in
`~/.local/state/t331/mh-cjtwllb0/attempt-ErBfoKV0-preserved`.

**December 11, what the two native service calls do.** Across all six
shipping arms of the two-card comparison, each of 12,720 panel generations
had one queued head plan, one installation with the same checksum and one
kernel-confirmed presentation. The overlay consumed the lowered frame's
strip and retained the same frame for composition if KMS refused it.
Every predecessor release matched its resource. Two boots with the shipping
executable and virtual displays also traced work that could have ended
before a queue receipt. All 393 steady submissions lowered once during
shell service. Neither native service entry called the probed lowering path.

The physical diagnostic at `8e9f0279d` recorded two native-service calls
per owner visit across 500 frame intervals. Splitting the previously
combined clocks gives these owner µs per presented frame.

| Wake | After poll, before shell | After shell |
| --- | ---: | ---: |
| Peer offer | 3.49 | 3.23 |
| Image worker | 3.37 | 55.88 |
| Display completion | 22.75 | 3.90 |

Keep both service opportunities. On the virtual composition path one entry
started rendering all 197 frames in the second window and the other
submitted them. Both observed presentation. On hardware, the largest
native call occurs **after shell service on image readiness**. Its 55.88
µs includes the work to put a fresh image on screen. The next target is
to distinguish head installation and damage accounting, strip staging and
atomic submission within that call on the shipping dual-output overlay.
Keep an explicit remainder and preserve fallback and retirement. The guest
does not exercise that overlay. Earlier single-output stack costs cannot
price this split. The replay, counts and raw guest traces are in
`~/.local/state/t331/panel-generation-4XRGghR1/`.

**December 11, reuse of a quiet card's poll result.** Candidate `8540ac98a`
uses one successful owner poll to skip one empty read on a settled head
when two independent outputs each have a card. The other card still receives
ordinary service. While both heads are settled, the earlier displayed
submission gets preference. The first version preferred card 0 and failed
the reversed-output check. Readiness of the selected card or a fence, a
descriptor error, a queued callback or a changed owner or submission
invalidates the observation. Fences, rollback and a due watchdog retain
their fresh reads.

In two 1280×24 virtual-GPU comparisons on output 2, shipping made
8.31 and 8.98 empty reads of the idle
card per presentation. The candidate made 4.04 and
4.07. Moving the panel to output 1 gave
9.67 and 4.03 respectively.
All six boots presented and released each of 600 generations. Each pair
matched final logical checksums, retirements and callbacks on both heads.
The backend and default workspace suites passed. A seat-broker timing assertion
also failed on unmodified master and is recorded in the receipts.

**Physical decision.** Keep the shipping completion pump. In six paired
runs shipping used 353.53 compositor and 57.93 producer µs/frame
(411.47 combined). The candidate used 353.72 and 60.17 (413.89 combined).
Only two pairs favored the candidate on combined CPU. Its paired saving
was −2.42 µs/frame (95% interval −15.24 to +10.39). Fill-to-presentation
p99 fell by 3.50 µs on average. All twelve checkpoints and the aggregate
replayed. Park the signed candidate. The next target is repeated work
shared by shell settlement and native submission during the image-worker
visit, measured at 136.09 owner µs/frame below. Trace which state each
side rebuilds for the same generation before proposing a change.
See `~/.local/state/t331/dual-card-wait-UJK3CyGp/second/replay-hardware.log`
and `~/.local/state/t331/cw-ctjd5rlr/result.json`.

**December 11, two-card completion reads.** With the shipping benchmark
binaries at `07dbaeb39`, a two-card virtio guest presented all 600 panel
generations on output 2 in each boot. In two four-second windows the owner
read the quiet card 1,560 and 1,566 times. Every read returned EAGAIN.
The other card returned a 32-byte event 195 and 196 times, matching the
presented generation counts. A separate two-output workload produced events
on both cards. The guest establishes the missed opportunity for selective
service. Its roughly eight empty reads per presentation do not price the
physical dual-GPU saving.

In the device-free 1920×24 fixture, keeping an extra reference to the
previous image across the setter moved the last interval from 29.58 to
0.71 µs with sealed backing, and from 0.70 to 0.64 µs with the owned
backing used by the shipping panel. Leave predecessor cleanup alone.
Next, test reusing one owner wait's per-card readiness for one ordinary
completion drain. Check independent and late arrivals on both cards,
exactly-once retirement, replacement, fences and the watchdog. Require
a repeatable reduction in reads before a paired physical comparison.
The earlier singleton experiment did not cover two cards. See
`~/.local/state/t331/panel-phases-mFhm1dl2/RESULT.md` for counts, physical
stack attribution, fixture timings and limits.

**December 11, native queue admission.** On shipping master a single-panel
submission gathers head, readiness and retirement facts for every configured
output after preview custody is attached. Candidate `29f4cef53` builds that
state once per submitted, registered output. The existing validator still
checks the whole batch before allocating a frame identity.

For 300 updates on each of two outputs, the device-free fixture reduced the
number of state observations from 600 to 300 per active output. Each of its
two mirror heads received the expected alternating pixel bytes, the idle
output kept its frame, and each generation received presentation credit.
All 16 alternating release-build pairs favored the candidate. Queue admission
on the calling thread fell from 1.587 to 1.428 µs per update (paired saving
0.159, 95% interval 0.147–0.171). The fixture uses simulated head readiness
and completions.

On hardware, shipping averaged 347.78 µs/frame for the compositor and
58.55 for the producer (406.33 combined). The candidate averaged 357.20
and 59.40 respectively (416.59 combined). Only two of six pairs favored
the candidate. Its paired combined saving was −10.27 µs/frame (95%
interval −21.41 to +0.88). Mean paired fill-to-presentation p99 fell
1.67 µs. Keep the shipping queue. The CPU interval spans zero and fails
the promotion gate. All twelve runs passed postflight with the same
producer and card-local scanout. Replaying their checkpoints reproduced
the rows and aggregate. Receipts are in `~/.local/state/t331/bq-zk6ubagu/`
and `~/.local/state/t331/batch-state-pIh96OuY/`.

The two earlier single-output stack recounts attributed 0.72 and 0.36
µs/frame to the resolved frame-batch validator across calls. Those samples
give little reason to spend a separate hardware window on duplicate
validation. Return to the image-worker visit and identify work shared
between shell settlement and native submission before scheduling another
queue experiment.

**December 11, owner service after card-local scanout.** Six physical
candidate runs at `07dbaeb39` covered 10,800 intervals between owner
counter snapshots. Per presented frame, the owner made 3.0014 passes,
observed the image worker ready 0.9993 times and woke on the peer wire
1.0021 times and on native display completion 1.0000 times. These
counters establish frequency. They do not price each visit or prove
that one can be removed.

Diagnostic `8e9f0279d` records owner-thread CPU around the poll and the
shell and native service calls. All 500 physical frame intervals followed
the same order. There were 1,500 owner passes. The 300 guest intervals
also included a renderer wake between image readiness and display completion.

| Wake starting the visit | Poll | Shell service | Native service | Other | Total owner µs/frame |
|---|---:|---:|---:|---:|---:|
| Peer offer | 11.63 | 27.79 | 6.72 | 17.24 | 63.38 |
| Image worker ready | 10.51 | 43.82 | 59.25 | 22.51 | 136.09 |
| Display completion | 14.73 | 36.69 | 26.65 | 27.82 | 105.89 |

The physical postflight passed for 2,120 presentations, including 2,048
confirmed panel-plane flips. The original analyzer failed because the
reported kernel flip time fell 391–537 µs after the peer observed its
Presented receipt in the measured window. Replaying the saved events
matched exactly one native wake inside each of 501 consecutive,
nonoverlapping peer offer-to-receipt intervals. The replay checked the
generation, output and epochs against the native samples. The resulting
305.35 µs/frame includes instrumentation and covers the owner thread.
The reducer and physical results are in
`~/.local/state/t331/owner-turn-vQqerHKj/recover.py` and
`~/.local/state/t331/ot-flgzq6jo/result.json`.

Investigate frame construction and queueing between image readiness and
scanout submission. Two earlier single-output profiles attributed 27.40
and 27.04 µs/frame to retained projection outside the panel-specific
stacks. The same recount put all native output service request builds
at 0.48 and 0.36 µs/frame. These earlier costs rank the source paths.
On the current two-output path, use the settled-panel fixture to identify
which frame data is rebuilt despite unchanged geometry, layers or head
assignment. Each new image still requires its own source and retirement
claim. Compare the constructed frame and its retirement with the full
projection before pricing any reuse on hardware.

Desktop release `niltempus-4aff16dcde130d81c337` packages master
`5e2cc221d` with the deployed Lom, lock provider and monitor profile.
Its readback-enabled Session passed the login argument and policy checks
and completed a 600-frame guest run. The comparison below measured a
CPU-reference build from the same scanout source. The release is active
for the next login and its installed manifest verified. The previous
release is `niltempus-32445029ea6e3008a443`. Activation evidence is in
`~/.local/state/t331/card-local-release-VXSAAhOr/`.

**December 11, empty shell role visits.** On merged master `5ce3e8243`,
roles still sample the clock and look up the resource store for file
output after the owner has read input. Candidate `273b572b8` returns
after retrying pending responses when the FIFO is empty and the wire has
no publication to flush. In 300 guest frame intervals every one of the
control's 1,200 action-ack polls sampled the clock there. The candidate
skipped it on all 4,601 action-ack polls. Probe overhead varied between
the two runs. Both served 300 journal flushes and completed all 600
generations with matching source and predecessor release identities.

Across six uninstrumented guest pairs, master used 504.97 µs/frame
combined and the candidate used 512.36. The paired saving was −7.39
µs/frame (95% interval −41.61 to 26.83). Both averaged 4.002 owner
visits per frame, both matched 77 stable virtual KMS pixel samples,
and mean fill-to-presentation p99 fell 34.33 µs. Keep the candidate
experimental. The work reduction is verified and the guest CPU gain is
unproven. The source diff, trace analysis and timing results are
identified in `~/.local/state/t331/role-output-m7JWuVEu/RESULT.md`.

On the physical 60 Hz strip, master used 339.81 µs/frame in Session
and 63.20 in the producer, or 403.01 combined. The candidate used
340.03 and 62.82, or 402.85 combined. Across six paired blocks the
combined saving was 0.16 µs/frame (95% interval −11.53 to 11.85).
Mean fill-to-presentation p99 fell 0.83 µs. Both arms still averaged
three owner passes per frame. All twelve captures passed postflight on
the same boot. Replaying the raw receipts reproduced the result with
zero late sampler slots and clean teardown. Keep `273b572b8` on its
branch and retain the current Session and Lom pins. The replay and
paired results are in `~/.local/state/t331/role-output-hw-d67qfz1f/`.

A device-free test at `9fc8ff938` updated each of two outputs for 300
frames with the other output idle. Each logical output had two mirror
heads. In either direction master built 600 output batches and the
native queue suppressed all 300 idle-output flips. Limiting source
collection and frame construction to the updated panel's output reduced
the count to 300 batches in either direction. Each active generation
retired and the idle output kept its presented frame. Outstanding global
work, lock, translation, recovery and competing retirements retain the
whole-desktop path. The fixture also checks overlapping panel updates.

**December 11, two physical outputs.** All six hardware pairs favored
`48d3c1d6e`. With a changing 1920×24 panel on the 60 Hz iGPU and the
120 Hz Radeon idle, combined CPU per presented frame fell from 620.11
to 596.39 µs. The paired saving was 23.72 µs/frame (3.82%, 95% interval
8.44 to 38.99). Session accounted for 22.01 µs/frame (7.95 to 36.07).
The producer saving was 1.70 µs/frame (−3.48 to 6.89). Mean paired
fill-to-terminal p99 fell 1.83 µs, within the 50 µs allowance.

All twelve captures passed postflight on one boot. Each measured 2,000
intervals on the iGPU with zero completions on the idle output in the
counted window. Replaying the checkpoints reproduced every row and the
paired result. Adopt the change on master for settled panel replacements.
The single-head overlay and niri require separate comparisons. Hardware
receipts are in `~/.local/state/t331/lp-bl4s3w95/`, with the replay,
build hashes and fixture counts in `~/.local/state/t331/local-projection-2pByAElm/`.

**December 11, panel scanout on separate cards.** Each run of the
two-output reference submitted about 2,130 renderer jobs for 2,120
panel updates. The single-head overlay bypasses that work on a black
background. Candidate `07dbaeb39` keeps the plane reservation with the
DRM card issuing the commit. A non-mirrored output can qualify when it
owns that card’s sole head. Other cards keep their own reservations.

Ordinary composition and card-local scanout produced identical physical
CRCs for all 128 held shades on iGPU HDMI-A-2 at 60 Hz. Radeon DP-2
stayed active at 2560×1440 and 119.998 Hz on the left. Six balanced
blocks compared the same 2,000 presented intervals per run on that
layout. Each Sophia control run recorded 2,132 renderer jobs and each
candidate run recorded 13, with at least 2,048 confirmed plane flips.

| CPU per presented frame (µs) | Compositor | Producer | Combined |
|---|---:|---:|---:|
| Sophia `257201db9` | 540.67 | 59.13 | 599.80 |
| Sophia `07dbaeb39` | 348.18 | 57.06 | 405.24 |
| niri | 283.61 | 30.56 | 314.17 |

The change qualified. It saved 194.56 µs/frame combined (paired 95%
interval 176.09 to 213.03) and reduced mean paired fill-to-terminal p99
by 0.50 µs. The remaining gap to niri is 91.07 µs/frame combined
(78.68 to 103.46), including 64.58 in the compositor and 26.49 in the
producer. This workload exercises an opaque 1920×24 CPU panel on black
with an idle second output. Receipts are in
`~/.local/state/t331/cp-jpz_m635/`. The build records and the excluded
niri run that selected the wrong refresh rate are under
`~/.local/state/t331/card-plane-HZgmT3QG/`.

**December 11, physical panel-plane update.** On the pinned Session
`38128a69`, a steady admitted panel uses `Pool::stage` to select a free
strip framebuffer. `OwnedFramebuffer::fill` copies 184,320 bytes per
1920×24 frame into its existing mapping. `Flip::commit` adds the plane
properties to the atomic request and submits it with the primary. The
December 10 timing receipts confirm at least 2,119 bypassed renders per
shipping run. They give total process CPU without pricing the copy or commit.

A disjoint recount of four earlier physical Session-owner recordings,
1,501 presented intervals each, attributed 5.33–8.67 µs/frame to filling
the strip and 8.67–14.67 µs/frame to kernel submission with a panel commit
on the stack. These are historical per-run estimates across different
revisions. Incomplete call stacks can undercount a stage.

Two physical runs of the current 60 Hz CPU reference measured 279.25 and
280.07 µs/frame on the Session owner. Each covered 800 presented intervals,
generations 400 to 1200. Both used the December 10 Session and producer
executables, with Factotum and the preflight helper from the installed release.
Both completed with zero late sampler slots and clean VT teardown.

| Owner CPU per presented frame | Run 1 | Run 2 |
|---|---:|---:|
| Panel-specific stacks, total | 31.11 µs | 29.07 µs |
| Kernel atomic submit within panel commit | 20.58 µs | 18.54 µs |
| Userspace atomic submit | 0.48 µs | 0.84 µs |
| Scanout buffer fill | 8.02 µs | 7.42 µs |

The correction uses perf's recorded execution mode. The earlier decoder
classified 49 kernel samples in run 1 and 32 in run 2 as userspace
because their module names fell outside its list. Both profiles reproduced
the original total panel costs. The mode replay is in
`~/.local/state/t331/panel-cost-4ru9AuDI/verified.txt`.

No sample resolved to the opacity check. The panel total includes staging
and other panel frames. Incomplete stacks can undercount a stage. A fresh
decode reproduced all counts and period weights from 2,334 and 2,341 owner
samples. The two runs price one build and establish no CPU saving.

Outside those panel stacks, shell-component service accounted for 121.08
and 124.30 µs/frame, including 58.27 and 64.61 in transport polling.
The observed owner turn accounted for 34.34 and 37.57 of the latter.
Resource service accounted for another 17.83 and 21.06, and action
acknowledgement polling for 5.62 in each run. Both role callers reached
the 9P flush. On this path an already-serviced owner skips input and a
wire without pending publications skips the flush. These costs include
real settlement, custody checks and output.

Keep the current plane update. Raw profiles and the caller recount are in
`~/.local/state/t331/plane-cost-LZ89JFj9/`.

**December 11, shell journal flushes.** On the shipping binaries in a
guest, resource service flushed the accepted resource status. In a later
owner visit, action-ack polling flushed the slot release. Resource service
then flushed the frame outcome and predecessor release together after
presentation. Each of eight 300-frame windows had exactly 900 flushes.
No component visit contained both flush callers. Combining the two
call sites within one visit would save zero flushes in these replays.

The first two flushes occurred while the lean frame still held its source
records hidden. Probes at the two journal commits confirmed this in all
300 generations checked. Three boots also matched every journal sequence
to the producer consuming it. In all 900 generations the producer first
applied the accepted status at or after entry to the terminal flush.
These are counts on the virtual renderer. The physical profiles confirm
both callers run there but do not establish their order or a CPU saving.

Evidence and the sequence joins are in
`~/.local/state/t331/role-flush-ojN1SesT/RESULT.md`.

**December 11, waking on readable journal bytes.** Candidate `c520f08df`
on `perf/t344-readable-journal` wakes the shell file wire after resource
settlement or owned-slot release when the append advances the readable
end of the journal. A hidden append leaves any pending publication intact.
Two guest replays measured one flush per frame, down from three. In each
300-frame window the producer applied all 1,200 journal records in order.
Both arms matched all 77 stable virtual KMS pixel samples.

Across six cadence-matched guest pairs, combined CPU fell from 486.59 to
466.04 µs/frame, a saving of 20.55 (paired 95% interval 7.04 to 34.05).
Session saved 20.05, including 14.91 on the owner. The producer difference
was 0.50 (−2.82 to 3.82). Mean fill-to-presentation p99 rose 13.67 µs.
Four pairs that started before other tests ended were repeated in their
original order. The original series was inconclusive. The full runtime
suite passed serially after a parallel run failed a readiness comparison
between two independently serviced worker fixtures. The cause remains
unconfirmed. Receipts are in
`~/.local/state/t331/readable-journal-Gxli40zc/RESULT.md`.

On the physical 60 Hz CPU strip, shipping used 384.43 µs/frame combined
and the candidate used 376.52. Five of six pairs favored the candidate.
The paired mean saving was 7.91 µs/frame (95% interval −9.37 to 25.19),
so the change missed the combined CPU criterion. Session averaged 8.36
µs/frame lower (−0.52 to 17.24). Producer CPU averaged 0.45 higher.
Mean fill-to-presentation p99 fell 1.83 µs, within the 50 µs allowance.
Both arms still averaged about three owner passes per frame.

All twelve captures completed on the same boot with zero late sampler
slots and clean VT teardown. Replaying the 2,000 presented intervals per
arm reproduced the saved CPU and latency results. niltempus approved merging
`c520f08df` into `master` because a hidden append can retain its journal
entry and credit without waking a reader. A visible publication still wakes
the reader, and an earlier pending wake survives. Count the flush reduction
as verified. Keep the 7.91 µs/frame estimate out of the cumulative savings
total until a paired hardware comparison establishes the gain. Raw captures,
paired results and the recount are in
`~/.local/state/t331/readable-hw-vvtkny2l/`.

**December 10, image-worker completion on the owner thread.** An extra
readiness check immediately before the owner waits has little opportunity
on the 60 Hz guest panel. Across 600 traced generations, the worker had
published the validated result before that boundary five times. In 590 the
worker had yet to start sending the result. The other five straddled the
boundary at the trace clock’s resolution. Every generation settled on
the following owner visit. Keep the current wake and settlement ordering.

Two lightly instrumented boots measured 70.23 and 89.63 µs of scheduled
owner CPU per presented frame for the entire visit containing settlement,
including time running inside its poll. Different probe configurations
timed the exact copy-gate function at 1.60 and 1.53 µs and the subsequent
presentation bundle submission at 26.28 and 25.68 µs in two boots. The
bundle follows copy settlement on the same visit. Its work includes
installing the new content and queuing its presentation.
In two further boots, constructing the retained head frames took 6.89
and 7.32 µs within that visit. These are instrumented costs. The amount
that could be removed remains unknown.

The guest and physical comparison share a Session executable. The guest
normally takes a fourth owner visit for renderer completion. The physical
sustained-panel path normally takes three visits and bypasses that render.
The next owner target is the steady panel-plane update after head-frame
construction. Separate its actual CPU cost from frame preparation before
changing either path. Fourteen guest runs, generation-to-KMS joins, trace
and sampler cross-checks, and probe overhead are recorded in
`~/.local/state/t331/owner-image-LjV4G9Mp/RESULT.md`.

**December 10, physical buffered-journal decision.** Across twelve paired
blocks on Crunch’s 60 Hz reference panel, current Sophia used 62.02 µs
less combined CPU per presented frame than niri (95% paired interval
38.48 to 85.56). Current Sophia led in eleven blocks. All 36 captures
finished on the same boot with zero late sampler slots and clean VT
teardown. This workload measures a CPU-rendered reference strip.

| Physical CPU per presented frame | Compositor | Producer | Combined |
|---|---:|---:|---:|
| Current Sophia | 321.87 µs | 59.36 µs | 381.23 µs |
| Buffered-journal candidate | 325.32 µs | 56.15 µs | 381.47 µs |
| niri | 399.46 µs | 43.79 µs | 443.25 µs |

The candidate saved 3.22 µs of producer CPU (95% interval 0.63 to 5.81).
The combined saving was −0.24 µs (−6.13 to 5.66), and mean paired p99
rose 3 µs. Retain the candidate for a future combined change. The combined
CPU result leaves the 30 Hz Lom promotion gate closed. Current Sophia still
spends 15.57 µs/frame more than niri on the producer alone (13.00 to 18.14).

Both Sophia arms averaged three owner passes per frame. Each saw about
one wire wake, one image-worker-ready observation and one native wake.
The saved owner waits are cumulative samples. They count those visits
without tying each wake to a generation. The guest trace above supplies
that ordering.
Physical measurements, checkpoints and the reducer are in
`~/.local/state/t331/local-hw-96iis6ul/`.

**December 10, advancing a buffered journal record.** On the shipping
reference peer, 600 of 900 consumed-head visits already had a complete
successor and performed no send or reply resolution over 300 presented
intervals. The installed Lom binary on its CPU-rendered guest clock showed
the same condition on 54 of 138 visits over 28 presented intervals.

SDK experiment `79d521c` lets an explicit journal consumer expose one
already buffered successor using the ordinary record and acknowledgement
logic. A due acknowledgement, partial record, or internal-only successor
continues through transport service. The first prototype returned on an
internal-only successor and lost frame settlement in the pixel run. The
revised reference peer at `978ccb9` cleared that failure. Across 300
presented intervals it completed 300 visits entirely locally and cut empty
hint reads from 2,998 to 1,500. Each arm issued 600 sends and resolved 600
replies. A Lom candidate built from `55fb981` and the SDK completed 27
visits locally in 28 intervals, with 225 sends and 255 replies in each arm.

| Guest CPU per presented frame | Current | Candidate | Paired saving, 95% interval |
|---|---:|---:|---:|
| Reference producer | 58.01 µs | 54.61 µs | 3.39 µs (0.28 to 6.51) |
| Session and producer | 480.49 µs | 470.10 µs | 10.40 µs (−10.93 to 31.72) |

All six timing pairs met cadence and favored the candidate on producer
CPU. The separate pixel checks matched all 77 stable control samples and
75 candidate samples. The Lom trace establishes reach with the CPU
renderer. The effect on a physical GPU-readback panel remains unmeasured.

Guest receipts and the candidate caller patch are under
`~/.local/state/t331/buffer-visits-rh2mfVgJ/`. The hardware decision above
uses the 12-block comparison in `~/.local/state/t331/local-hw-96iis6ul/`.
Each block compares current Sophia, the candidate, and niri on the same
boot. Promotion requires the paired combined CPU saving over current Sophia
to exclude zero and mean fill-to-presentation p99 to increase by at most
50 µs. Beating niri requires the upper bound on candidate minus niri
combined CPU to fall below zero. Before changing the installed SDK or Lom
pin, confirm a qualifying result with the ordinary 30 Hz GPU-readback
Lom panel.

**December 10, physical producer profiles.** On Crunch's iGPU at 60 Hz,
the shipping Sophia reference peer used 66.80 µs/frame and the Wayland
peer on niri used 55.77 across generations 400 to 1200. The profiled gap
was 11.03 µs/frame. The earlier six-block timing comparison remains the
baseline for the uninstrumented producer gap (18.23 µs/frame).

| Estimated producer CPU in µs/frame | Sophia | niri peer |
|---|---:|---:|
| Receive | 31.88 | 19.20 |
| Benchmark preparation log | 15.08 | 0.00 |
| Other or unclassified | 10.98 | 1.58 |
| Submit | 4.76 | 10.52 |
| Wait and dispatch | 3.44 | 13.02 |
| Fill | 0.40 | 11.44 |
| Storage | 0.26 | 0.00 |

Each estimate scales a mutually exclusive stack category by process CPU.
There was one instrumented run per arm on the same boot, with 505 and
424 samples. Of Sophia's 241 receive samples, 218 included
`RingStream::consume_hints`, 179 of those were inside kernel `recvfrom`,
and 213 reached notification consumption from the frame event loop's direct
`poll_io` call. All 114 preparation-log samples included the reference
peer's `prepare_log::write`. Both postflights passed and tty4 was restored.

An earlier guest trace of the same frame-loop instruction counted 2,400
empty hint reads there across 300 frames, plus 600 inside the wait helper.
This gives a starting point of eight and two empty reads per frame in the
guest. The hardware profile measures sampled CPU at those sites.

The next production question is whether consuming an already buffered
journal record can advance to its successor without a full transport poll.
The reference peer and Lom both call `poll_io` as they consume journal
records. Count visits that can complete entirely from buffered work before
changing the SDK. Keep record ordering, acknowledgement holds, credit,
bounded service, final-reply delivery and disconnect observation intact.
The prior empty-hint reuse and consumed-head timing results remain as
recorded below. These stacks establish no saving for Lom. Full results,
source pins, terminal receipts and the stack recount are in
`~/.local/state/t331/pp-k0afks2_/`.

**December 10, receive-side producer work.** The December 9 physical CPU panel
comparison measured Sophia's producer at 62.15 µs/frame and niri's at 43.92.
In virgl the exact Wayland peer ran at 88.53 Hz, so the equal-rate diagnostic
used the existing deadline-paced Wayland peer. At 60 Hz the guest producer
profiles averaged 73.89 versus 47.70 µs/frame. Receive accounted for an
estimated 22.16 versus 7.97, and Sophia journal formatting for another 12.47.
Each arm has two profiles. These estimates cover the benchmark peers.

Rust SDK candidate `95ec01c` processed a buffered record after applying a
consumed journal head in the same unbudgeted dispatch. Traced empty reads
fell from ten to eight per frame, with two successful reads, two sends and
three wakes in both arms. Pixel and slot-release checks passed. The first
four timing pairs included a cadence failure. In a separate six-pair run
all arms met cadence. Producer CPU fell from 59.13 to 56.81 µs/frame,
a paired saving of 2.32 (95% interval −2.53 to 7.17). Combined saving
was 3.64 (−28.10 to 35.39) and mean p99 improved 56.50 µs. Keep the
shipping SDK. Lom reaches the same dispatch, but has no measurement here.
The stacks, traces, source recipe, both timing cohorts and decision are in
`~/.local/state/t331/producer-pair-zb4vZZSH/`. The physical
follow-up is recorded above.

On December 10 a device-free release fixture priced the transfer of one
encoded revision 13 record into the Rust SDK outbox at SDK `7760c341`.
The configured panel-sized reference strip had previously cost 18.23 µs
more producer CPU per presented frame than its niri counterpart. The
fixture removed one temporary allocation and one free per admission. Across
16 alternating pairs, the cycle fell from 36.69 to 26.41 ns of thread CPU,
including disposal of the frame. At one transfer per frame this amounts to
0.010 µs. Keep the direct-insertion arm in the fixture. The measurement
excluded raster fill and did not exercise Lom or either compositor.
The allocation counts, paired results and fixture are in
`~/.local/state/t331/live-recovery-KYLWIylB/producer/`.

**December 8, lean revision 13 qualifies on physical GPU-readback Lom.**
All six refresh-phase pairs used less combined CPU. Across 7,200 completed
updates, early-demand revision 10 used 1,465.96 µs/update and lean used
1,230.42. The paired saving was 235.54 µs/update (95% interval
210.55–260.53), comprising 169.84 in Session and 65.70 in Lom. The largest
pair p99 difference in render-start offset within the refresh cycle was
48.01 µs, within the 50 µs matching limit. Mean render-start to
observed-presentation p99 fell from 17.852 to 17.806 ms (−46.67 µs).
All twelve raw reductions and six phase matches reproduced, and all twelve
arms restored tty4. Hardware receipts, per-generation timestamps and release
compatibility checks are in `~/.local/state/t331/phase-wxi5uaDu/`.

The earlier free-running clock measured 266.54 µs/update of combined CPU
saving but missed the latency gate (+2.998 ms p99). The matched run
swept the render start across a full 60 Hz refresh in 600 updates per arm
and retained every scored generation. Both hardware comparisons used the
same GPU-authorized Session `a01c4adb4` and Lom source `47a09e7`. The older
captures remain in `~/.local/state/t331/lr-J2KIIEWD/`.

Before the coordinated release the desktop ran revision 10. With the real desktop profile,
the previous profile-guided Session `97afb33fb` accepts its current arguments
and refuses the revision 13 frame option. The qualified host accepts the
lean arguments. Deliver the qualified path as a coordinated desktop release
with a profile-guided, readback-enabled Session and a production Lom selected
for lean. Preserve the independent bar GPU grant and the previous release
for rollback. The physical comparison used the same host on both arms and
did not measure replacement of the installed trained Session.

Release `niltempus-5eb16ce4039a46465c35` is active on seat0, tty7.
Integration `db348eb` pairs the production Lom package at `9f33431` with
the readback-capable Session. Its PGO executable was built from `a01c4adb4`
and trained on X clients and both panel protocols. The final executable
joined 600 panel generations to presentation in QEMU. With the daily
configuration, the packaged Lom's plain `--serve` requested revision 13,
terminal-only receipts and lean frames. The login recipe's 22 Session
arguments passed offline validation. The seven changed package files and
activation checks are recorded in `~/.local/state/t331/lean-release-CdZuZA0d/`.
After greetd login, the live Session and Lom executable hashes matched the release.
The bar negotiated revision 13 with lean and terminal-only receipts under its direct
GPU grant. Generations 1 through 79 each matched a kernel-timestamped presentation
on output 1. The same directory holds `live-verification.json`. The Session ELF
identifies rustc 1.96.1. The packaged build record took its compiler version
from the packaging shell and incorrectly lists 1.99.0-nightly.

Sophia master `811b3bc7a` and Lom master `9f33431` were published before
the deployment pin `db348eb` on the integration repository's
`install/t344-lean-panel` branch. That branch carries crunch's HDMI-A-2
profile. The release assembler now reads compiler provenance from the
Session ELF. The installed manifest still carries the original entry.

The earlier guest proof matched 67 stable framebuffer samples and committed
three workspace clicks per arm. The first hardware attempt refused the
group-writable generated profile before any frame. Its replacement validated
all twelve configurations as the Session user before the run.

On the separate 60 Hz CPU peer, guest profiling found preparation logging
in 55 of 273 CPU samples and transport polling in 88. Deferring the log in
benchmark peer `e11f7d8` preserved all 600 receipts, but four balanced guest
pairs yielded producer savings of only 0.09 µs/frame (95% interval −12.33
to +12.51). Keep the current peer default. For the remaining physical
producer gap, investigate transport hint consumption (51 of the 88 poll
samples) while preserving disconnect detection and readiness. Results,
source pins and qualification limits are in
`~/.local/state/t331/lean-delivery-z1fk3xNN/RESULT.md`.

**December 8, producer notification reads.** On the current 60 Hz CPU peer
the guest counted 12 notification reads per update. Ten returned EAGAIN,
while the transport completed two replies. On the 30 Hz GPU-readback Lom
fixture, 15 of 17 reads were empty. The production Lom executable, running
with its CPU renderer in a guest, also made empty reads (21.11 per update).
Those workloads have different schedules.

SDK candidate `1274a4c` reuses an empty notification observation during one
bounded shell service call. Each round still checks ring records and credit.
The next external call starts fresh. On the same CPU peer, empty reads fell
from 10.00 to 5.00 per update, with two writes and two replies per update
in both arms. The SDK workspace tests and Clippy passed. The guest pixel
check matched all 76 stable control samples and all 77 candidate samples.

The four-pair timing pilot yielded a producer saving of 9.87 µs/frame
(95% interval −8.87 to 28.60), with large guest timing excursions in both
arms. A separate six-pair confirmation kept every run. Producer CPU fell
from 58.87 to 55.00 µs/frame, saving 3.87 (0.59–7.15). Combined CPU fell
by 12.82 on average (−4.58 to 30.22), and mean paired p99 fell by 11.33 µs.
All six pairs met cadence. The confirmation met the gate to try hardware.

The physical comparison is prepared at `~/.local/state/t331/hint-hw-cscps3_a/`.
It compares the current and candidate SDKs on matched lean peers with niri
in each of six balanced blocks. On December 9 the earlier package failed
preflight when a superseded peer disappeared from the build cache. The
generator now takes Sophia's cached executable pins from each arm's actual
request. All 334 package pins, 12 Sophia launch argument lists and six niri
commands passed offline checks. The seat guard refused takeover while the
desktop was active. Promote only on positive paired
combined CPU savings at 95% confidence and at most +50 µs mean paired p99
regression with all arm checks passing. The SDK change remains on its local
branch. Accounting, source lineage and pixel proofs are under
`~/.local/state/t331/producer-hints-pcQcIFLF/`.

The first physical block passed for all three arms. In the second control
arm, the observer lost a proc stat entry during startup. Sophia presented
2,120 frames, but no CPU sampling window opened. The failed run stays in
the original package. Timing observer `9263cd6` treats a reaped task as
absent whether its stat file vanishes on open or on read. A retained proc
descriptor reproduced the read failure with a real child; all 510 executed
xtask tests passed with the fix. The three retained results replayed from
the original records. The remaining five blocks are prepared in
`~/.local/state/t331/hint-resume-qyn6jyfa/` on the same boot with the
same measured binaries and scoring rules. All 15 pending arm preflights
passed off-seat. Observer receipts are in
`~/.local/state/t331/hint-observer-j3I13nEy/`.

**December 9 hardware decision.** Park SDK candidate `1274a4c` on its
branch. All 18 accepted captures and their CPU reductions replayed from
the original records, including the retained first block. Each accepted
arm ended with an empty test seat and TTY. Mean CPU in µs per presented
frame on this 60 Hz CPU-produced panel was:

| Build | Compositor or Session | Producer | Combined |
| --- | ---: | ---: | ---: |
| Current lean revision 13 | 325.94 | 62.15 | 388.09 |
| Reuse empty notification checks | 325.16 | 57.30 | 382.46 |
| niri | 388.61 | 43.92 | 432.53 |

Five of six pairs favored the candidate on combined CPU. Its mean combined
saving was 5.63 µs/frame (paired 95% interval −2.23 to 13.49).
Producer savings averaged 4.85 µs/frame (−0.82 to 10.52). Mean paired p99
rose 19 µs, within the 50 µs allowance. The combined interval crossed
zero, so the current SDK remains the deployment choice. The current lean
path averaged 44.44 µs/frame less combined CPU than niri (paired saving
interval −15.51 to 104.40). This comparison leaves the overall ranking
unresolved. The six-block results are in `hint-resume-qyn6jyfa/result.json`;
`hint-observer-j3I13nEy/replay-complete.log` records the independent replay,
both under `~/.local/state/t331/`.

**December 8, lean revision 13 qualifies as the physical CPU panel reference.**
All six run orders compared the same changing 1920×24 panel at 60 Hz on
HDMI-A-2. The captures used Sophia `38128a69d` and CPU peer `9a5981b`.
Figures are process CPU in µs per presented frame.

| Mode | Compositor or Session | Producer | Combined |
| --- | ---: | ---: | ---: |
| Sophia ordinary revision 13 | 451.79 | 106.43 | 558.22 |
| Sophia lean revision 13 | 323.25 | 60.00 | 383.25 |
| niri | 348.59 | 40.16 | 388.75 |

Lean saved combined CPU in every pair, averaging 174.97 µs/frame (paired
95% interval 158.27–191.67). The Session owner went from 8.84 to 3.00
passes per frame and from 6.97 to 1.00 wire wakes. Mean paired
fill-to-presentation p99 rose 20.67 µs against a 50 µs allowance. Replaying
the 18 raw captures reproduced the CPU and latency results. Every postflight
passed and every outer cleanup reported an empty seat session and TTY.

Against niri, lean used 25.34 µs/frame less compositor CPU (paired 95%
interval 4.06–46.62) and 19.84 more producer CPU (16.75–22.93). Combined
Sophia minus niri was −5.50 (−29.56 to +18.56). The remaining measured
gap is in the producer. Attribute that difference on the lean peer before
changing Session scheduling again. Use lean in the CPU reference preset
with explicit host grants. The installed Lom panel needs its own evidence.
Receipts are in `~/.local/state/t331/lean-hw-c87ywm17/`.

**December 8, host CPU accounting and qualification for physical comparison.**
The old host-load check can report competing work that did not execute.
In a 754 ms ordinary-panel window it attributed 385 ms beyond QEMU and
Xvnc. Across the same four CPUs, scheduler runtime exceeded those two
process clocks by 9.8 ms, with a further 10 ms charged to interrupts. One
KVM CPU reported 900 ms across its busy and idle tick fields in that window.
The two earlier reserved captures lack the fields needed for an individual
diagnosis and retain their original results.

A known competing task pinned to a KVM CPU consumed 350 ms. Both scheduler
runtime plus interrupts and steal, and elapsed CPU capacity less idle and
iowait, detected the load. Each measure subtracts the same QEMU and display
process clocks. A new shared-host four-pair comparison required both measures
to pass the original 150 ms limit in every scored window. Their maxima were
88.44 and 35.97 ms. All eight boots passed; the old tick sum flagged three.

Combined CPU fell from 694.30 to 488.97 µs/frame, saving 205.33 (paired
95% interval 165.27–245.39). Session saved 147.86 µs/frame and the producer
saved 57.47. All 4,000 intervals met cadence; mean paired fill-to-presentation
p99 fell by 17.50 µs. This qualifies lean for the physical ordinary/lean/niri
comparison at `~/.local/state/t331/lean-hw-c87ywm17/start`. Ordinary rev13
remains the qualified 558.49 µs/frame physical reference. Diagnostic controls,
the prospective rule and full receipts are in
`~/.local/state/t331/host-account-zhXCHdOl/`.

**December 8, reserved-core lean comparison.** All four QEMU pairs favored
lean, and all 4,000 scored producer intervals met cadence. Ordinary revision
13 used 691.53 µs/frame combined and lean used 480.40, a paired saving of
211.13 (95% interval 184.16–238.10). Session saved 156.44 µs/frame and
the producer saved 54.69. Mean paired fill-to-presentation p99 fell by
97.75 µs.

The exclusive CPU partition stayed valid across all eight runs and its
supervisor restored CPUs 0–31. Lean arm 2 and ordinary arm 3 nevertheless
recorded 317 and 340 ms of CPU busy time beyond QEMU and Xvnc in a rolling
750 ms window, above the 150 ms limit. The host counters cannot identify
what contributed that time. The combined CPU and cadence criteria passed,
but the host-load criterion held the hardware comparison. Before another
QEMU comparison, reconcile the host counters with per-CPU execution and
interrupt accounting in a flagged window. Replaying the reducers reproduced
both result files in `~/.local/state/t331/lean-reserved-pGuDtihv/guest/`.
Ordinary rev13 with the bulk fill remains the qualified physical reference.

**December 7, lean worker diagnosis and independent repeat.** A host SDK
build/test overlapped the original refused QEMU run. All 62 frames that took
more than 5 ms from fill to flip clustered in generations 311–410. Across
the full scored window the p99 from queue admission to the GL sampling log
was 161 µs, and from that log to completion logging it was 20,982 µs.
The guest charged other Session threads 808 ms during the burst. Even with
two seconds of margin on either end, the three host vCPUs together accrued
only 477 ms. The original run establishes a presentation delay but cannot
identify a thread consuming that much physical CPU.

Six lean diagnostic boots and one ordinary boot joined 500 worker requests
each by request ID, render interval and native frame. All met cadence.
Lean's render worker used 91–107 µs/frame and its worker render p99 was
100–116 µs. The original latency excursion did not recur.

A separate four-pair uninstrumented repeat used the original binaries and
guest images. All 4,000 scored intervals met cadence. Lean reduced combined
CPU from 680.43 to 484.49 µs/frame, a paired saving of 195.94 (95% interval
180.90–210.98). Producer CPU saved 59.16 µs/frame and Session saved 136.78.
Mean paired fill-to-presentation p99 rose by 23 µs. Seven of eight boots
passed the added host-load check. The first ordinary control recorded
416 ms of host activity beyond QEMU and Xvnc in a rolling 750 ms window
(limit 150 ms). Keep the four pairs together and lean experimental. For
a host-isolated comparison, reserve both physical cores or run on a
dedicated idle host. The physical reference remains 558.49 µs/frame.
Receipts and reducers are in `~/.local/state/t331/lean-workers-3xXRNr37/`.

The reserved-core launcher is `~/.local/state/t331/lean-reserved-pGuDtihv/start`.
It reserves both SMT sibling pairs on crunch (6/22 and 7/23), runs the same
eight QEMU arms as the invoking user, verifies exclusive membership during
sampling and restores the host cpuset settings. A kernel rehearsal exercised
success, child failure with a surviving descendant and restoration with
cpuset already enabled. Host qualification requires the new run receipts.

**December 7, lean frame receipts on the bulk-fill producer.** Keep ordinary
revision 13 as the CPU reference. Both QEMU proof runs presented all 600
frames, released all 599 predecessors and matched all 76 stable virtual KMS
pixel samples. Lean suppressed all 600 Prepared records. In four uninstrumented
pairs it reduced producer CPU by 52.06 µs/frame (paired 95% interval 40.97 to
63.15) and Session owner CPU by 135.89 µs/frame (87.42 to 184.35).

The combined result failed qualification. The first three pairs saved
179–239 µs/frame. In pair four lean cost 1,445.97 µs/frame more, only 454
of 500 producer intervals met the cadence tolerance (475 required), and
fill-to-presentation p99 reached 21.42 ms. Across all four pairs the mean
combined saving was −203.73 µs/frame (−1,522.10 to 1,114.64). In the
fourth lean run other Session threads consumed 1,727 µs/frame, up from
133–151 in the first three. Repaint area held steady and service-deadline
wakes rose from zero to 359 in the 300-frame counter window. The next lean
diagnostic needs per-thread CPU and worker completion timing during that
excursion. The prepared hardware comparison stays on hold.

Separate 300-frame guest traces of ordinary revision 13 found 98 of 281
owner CPU samples in component transport polling, including overlapping
work in the wire service and custody checks. Native service appeared on
21 stacks, five of which included retained projection queuing. Of 107.14 MB
copied by observed owner-thread libc calls, the owner-loop closure accounted
for 16.86 MB, native service for 12.25 MB and the owner wake receive path
for 8.64 MB. The largest individual copy was 16 KiB. Repeated stack and
service-record moves warrant inspection before changing image custody.
Inlined copies, kernel transfers and other threads are outside this trace.
The two diagnostics ran separately from the comparison.

Receipts, reducers and the predeclared rule are under
`~/.local/state/t331/lean-bulk-fxyAXS0x/`. The benchmark-runner change is
on `bench/mapped-lean-bulk` at `7405ee8`. The last physical result follows.

**December 7, physical bulk-fill qualification.** The revision 13 CPU
reference panel at 1920×24 and 60 Hz used 558.49 µs of combined CPU per
presented frame, down from 590.91 with the previous fill. All six pairs
favored the bulk fill for both producer and combined CPU.

| CPU per presented frame | Previous fill | Bulk fill | Paired saving (95% interval) |
| --- | ---: | ---: | ---: |
| Session | 460.27 µs | 452.54 µs | 7.72 µs (−6.04 to 21.49) |
| Producer | 130.64 µs | 105.95 µs | 24.69 µs (19.73 to 29.65) |
| Combined | 590.91 µs | 558.49 µs | 32.41 µs (18.75 to 46.08) |

The mean paired fill-to-presentation p99 increased by 0.17 µs. All twelve
runs passed postflight on HDMI-A-2. Replaying the 24,000 scored presentation
intervals reproduced all twelve CPU rows and the aggregate. The qualified
fill is on integration master at `9a5981b`. Live Lom remains on revision 10.
The earlier niri reference was 393.26 µs/frame. This comparison held Sophia
Session fixed on both arms and measured only the fill change. Receipts are
in `~/.local/state/t331/fill-hw-5itsqn52/`.

**December 7, revision 13 integration and CPU fill.** The Rust and C SDK
master branches carry the measured protocol at `7760c34` and `606d31f`.
Host negotiation at `38128a69d` passed the mapped and fallback tests. The
CPU reference producer's default-feature and explicit revision 10 builds
both passed against that host. Live Lom remains on revision 10.

For the same revision 13 producer, filling the panel with repeated
four-byte BGRA pixels reduced the isolated loop from 18.97 to 2.38 µs.
In four alternating QEMU pairs producer CPU fell from 141.71 to 116.38
µs/presented frame, a paired saving of 25.34 µs (95% interval 21.07–29.61).
Both pixel proofs matched all 77 stable samples. The combined CPU interval
was −112.25 to 233.89 µs. A physical comparison of the two fills is still
needed to update the hardware result below.

Two further guest traces each covered 300 frames. The first found 387
wire-only owner visits with no mapped bytes read or written. In the second,
all 265 such visits consumed between one and three socket notification bytes.
Skipping those visits outright would leave the socket readable. A third trace
matched all 2,185 sent and drained notification bytes. For 182 of 205
notification-only visits, the peer had already sent every byte before the
preceding visit's last payload transfer. Timing was ambiguous for the other
23. A device-free regression reproduced the extra wake. A candidate drains
the socket while serving rediscovered mapped bytes, passes the regression
and the 9P suite, and still observes peer closure. It adds a nonblocking
socket read on the local-ready path.

Four alternating QEMU pairs priced that change with identical revision 13
producers and per-build profile training on the same two workloads. Owner
visits fell from 8.26 to 7.32 per frame in every pair. Owner CPU moved
from 433.38 to 432.18 µs/frame (paired saving 1.20, 95% interval −33.77
to 36.17). Combined CPU saved 0.18 µs/frame (−20.15 to 20.52). Mean
fill-to-presentation p99 increased by 39.5 µs. All arms met cadence and
both pixel proofs matched 77 stable samples. Keep the existing wake behavior.
The next physical comparison is the producer fill, with the same host on
both arms. Its checker reproduced all six archived revision 13 hardware
rows exactly. Receipts and reducers are in
`~/.local/state/t331/r13-land-g1aWs08T/`.

**December 6, mapped frame commits against early demand.** Four QEMU pairs
used the same freshly trained release Session and the same deferred-journal
CPU peer. Revision 10 submitted demand before observing image acceptance.
Revision 13 combined the frame commit and predecessor retirement. CPU per
presented frame fell from 618.81 to 557.80 µs for Session and from 166.63
to 135.38 µs for the producer. The combined saving was 92.26 µs (paired
95% interval 77.24–107.28). All four pairs improved and met cadence.
Separate proof runs matched 77 and 76 stable virtual KMS pixel observations,
respectively, with all 599 predecessors released on each arm. The original
guest attempt exposed an idle-credit expiry while the peer delayed closing
its frame stream. All reported pairs used the corrected close order.

Source pins, guest receipts and the isolated native fill-loop comparison
are in `~/.local/state/t331/r13-early-uKLIBcLK/RESULT.md`.

**December 6, physical result against early demand and niri.** All six
balanced blocks completed on HDMI-A-2 at 60 Hz. CPU per presented frame
for the changing 1920×24 CPU reference panel was:

| Arm | Compositor or Session | Producer | Combined |
| --- | ---: | ---: | ---: |
| Sophia revision 10, early demand | 480.03 µs | 163.33 µs | 643.36 µs |
| Sophia revision 13, frame transaction | 454.41 µs | 130.62 µs | 585.03 µs |
| niri | 353.08 µs | 40.19 µs | 393.26 µs |

Combined CPU fell in all six pairs, by 58.33 µs/frame on average (paired
95% interval 21.06–95.60). The producer saved 32.71 µs (21.42–44.01).
The Session estimate was 25.61 µs (−1.61–52.84). Owner passes fell from
10.30 to 9.00 per frame and wire wakes from 8.75 to 7.06. Mean paired
fill-to-presented p99 increased by 28.33 µs, within the 50 µs allowance.
Revision 13 closed 23.3% of the matched combined gap. The remaining gap
was 191.77 µs/frame (157.56–225.97).

The corrected checker replayed the first control from its original raw
capture. Recomputing the 18 rows from the run receipts reproduced all paired
CPU intervals and the latency result. See
`~/.local/state/t331/r13-resume-8dj7Bmk1/{result.json,RECOVERY.md}`.
This qualifies revision 13 for the CPU reference workload. The separate
30 Hz physical Lom comparison below still has an inconclusive combined
result. The reference producer's pixel fill is the next isolated target.

**December 6, shipping Sophia and niri on the same hardware.** Six alternating
pairs on one boot used the same HDMI-A-2 output at 60 Hz and a changing
1920×24 panel. Each run scored 2,000 consecutive presentation intervals.
All 24,000 intervals met cadence. Replaying the twelve raw captures reproduced
the paired results exactly.

| CPU per presented frame (µs) | Sophia | niri | Sophia minus niri (paired 95% interval) |
| --- | ---: | ---: | ---: |
| Compositor process | 488.58 | 362.47 | 126.11 (100.62–151.60) |
| Panel producer | 177.72 | 41.52 | 136.20 (132.42–139.97) |
| Combined | 666.30 | 403.99 | 262.31 (236.03–288.59) |

This is the current physical reference for the continuous CPU panel. Sophia's
producer uses the revision 10 owned ring with early demand. Niri's producer
is the Wayland reference panel. These process totals locate the gap on both
sides of the connection. They do not isolate the cost of a protocol or measure
Lom's ordinary clock workload. The first Sophia capture is in
`~/.local/state/t331/sn-7oC5SoDk/b1/`. Its CPU sampler skipped three ticks
before scoring and none within the scored window or its brackets. The remaining
captures and paired result are in `~/.local/state/t331/sr-Q6joAXZU/`.

**December 6, pricing the producer journal.** The integration benchmark peer
at `b078574` can keep its six per-frame events as typed records and write
the original JSON after sampling. Runner `5f0b8ff` admits the mode for the
counted CPU ring workload. Both modes ran with the same peer and host in QEMU.
Each joined 2,120 presentations with 2,119 explicit predecessor retirements
and releases. All 2,000 scored intervals in each run met cadence. In deferred
mode the dump began after the final sampler bracket. The initial guest images
had a group-writable helper directory and failed authentication before any
frames. Packaging the guest directories with umask 022 fixed startup.

Hardware package `~/.local/state/t331/jr-j0IY6hvh/` completed all six
orders of streaming Sophia, deferred Sophia and niri. Replay verified the
18 raw arms and the six dump timestamps against their final sampler brackets.
CPU per presented frame, in microseconds:

| Panel | Compositor | Producer | Combined |
| --- | ---: | ---: | ---: |
| Sophia streaming | 491.80 | 178.50 | 670.30 |
| Sophia deferred | 485.75 | 170.32 | 656.07 |
| niri | 359.70 | 41.25 | 400.95 |

Deferral saved the benchmark producer 8.17 µs/frame (paired 95% interval
1.79–14.56), about 6% of its original 137.24 µs excess in this campaign.
The combined saving of 14.22 had an interval of −8.50 to 36.94.
With deferral, the producer gap was 129.07 (121.03–137.11) and the
compositor gap was 126.05 (99.22–152.87). Their paired difference was
3.03 (−18.59 to 24.65). The combined gap was 255.12 (221.93–288.30).
The deferred peer still emitted one preparation diagnostic on stderr per
frame. In a separate QEMU boot, 268 of 523 on-CPU stacks included the SDK's
poll_io, 89 included the ring notification reader, 85 the CPU fill and 30
the preparation diagnostic. Sites overlap. A second guest traced 12,075
notification reads across 479 presentations. Of those, 7,871 returned
EAGAIN. Only 31 consecutive empty pairs occurred inside a single SDK drive,
so collapsing repeated empty reads within one drive has little reach.
Investigate carrying actual socket readiness across service calls. Lom also
services the SDK after renderer and timer wakes. Closing the peer must still
be observed and buffered replies settled. See producer-findings.md in the
hardware package. No shipping change is priced by these runs.

**December 6, socket readiness after a producer wait.** In the deferred
benchmark guest all 2,663 kernel waits returned readable on the first
descriptor. It was the real bell on 2,635 waits. Across 479 presentations,
none of 7,212 empty hint reads qualified for omission on the basis of a
quiet bell at the preceding wait. Park this change for the continuous panel.
The installed Lom executable on a virtual CPU-rendered clock panel had
40 eligible empty reads across 20 redraws, one timer and one renderer wake
per redraw. There is no hardware CPU price for these calls.

The boundary fixture on the pinned SDK also exposed a pre-existing final-read
error. A peer filled the ring, armed for writable credit, then closed. The
reader copied its bytes but reported BrokenPipe when returning credit.
With no credit notification due, the final read and subsequent disconnect
were both observed. The fixture and the two guest traces are indexed in
`~/.local/state/t331/wakeclass-rXBGEUu8/RESULT.md`. No SDK runtime or desktop pin changed.

The final-read fix is verified on local SDK branches, Rust `6248249` and C
`c51743a`. The negotiated Rust 9P pipeline delivers a complete final reply
and rejects a truncated frame. The C shell delivers its final allocation
event before reporting disconnect. Both also drain committed input when
the peer closes with an unread socket hint. See
`~/.local/state/t331/final-read-F6ty7ldQ/RESULT.md` for the regression
receipts and SDK gates. Desktop pin adoption is pending.

**December 6, candidate submission acknowledgments.** Keep the revision 10
receipt. The submit write reply gives the tagged byte count. The journal's
Submitted record identifies the submission and candidate kind, settles custody
if it arrives first, and supplies the sequence that unlocks the reusable
writer through a cumulative ACK. Presentation and resource release come later.
The Rust and C SDKs both depend on this distinction.

Host experiment `a7fce0c47` kept both records and gave a pending event reader
room to receive Submitted with the first candidate outcome during the existing
owner visit. Short readers could still take the receipt alone. The installed
binary and both modes of the prototype each sent 3,594 journal read replies
over 599 presented frames in separate QEMU traces. Every candidate receipt
occupied its own reply. In two uninstrumented AB/BA pairs, Session and producer
together cost 923.22 µs/frame on control and 924.09 on the prototype. The
paired differences had opposite signs. All 8,000 measured intervals met
cadence. No physical comparison qualified. The prototype stays off master. The typed captures,
reducer and CPU observations are in
`~/.local/state/t331/submit-exchange-pZT27ISc/REPORT.md`.

**December 6, delivering a pending journal read earlier.** Keep the current
reply order. On experimental branch `4f38346ad` the mapped server retried
pending reads immediately after processing incoming requests. A functional
guest added a 59-byte read reply on 360 of 2,339 retries across 360 frames.
Although the local submission fixture saved 1.29 µs in combined CPU
(95% interval 0.09–2.49), the full 60 Hz guest panel cost more in every
one of six paired blocks.

With the same trained host and producer, Session CPU rose from 570.22
to 602.14 µs per presented frame. The owner cost 27.46 µs more. Combined
CPU rose from 733.01 to 757.24, a paired increase of 24.23 µs (2.37–46.08).
Wire-only wakeups averaged 8.34 per frame on both arms. All 24,000 measured
refresh intervals met cadence, and replay reproduced the result. This
candidate did not qualify for physical timing. The installed 60 Hz Session
reference remains 496.36 µs/frame. The experiment and receipts are in
`~/.local/state/t331/ready-reply-UgVRvXBK/REPORT.md`.

**December 5, qualified notification handoff.** Keep the socket notification
on the shipping shared ring. A Session-owned pair of one-way pipes cost
14.24 µs more per submission in the matched SDK exchange (95% interval
11.39–17.10). All 24 pairs favored the socket. The experimental carrier
retained the authenticated socket for disconnects and protected callers
from a broken pipe. A separate QEMU process check verified one shared
pipe in each direction and 360 completed presentations. The CPU result
stopped the physical comparison. The latest physical Session measurement
remains 496.36 µs/frame.

In a separate 599-frame trace of the shipping executable, 2,983 pairs
of socket notifications carried a 9P write reply followed by a read
reply in the same owner visit. At the first write the complete encoded
queue contained only the bytes being sent. Batching bytes already
queued for delivery offers no saving for these pairs. Whether a pending
read could produce its reply earlier is a separate question. Preserve
prompt delivery of a lone write reply and all existing admission checks.
Evidence and replay scripts are in
`~/.local/state/t331/pipe-handoff-A2495gzR/REPORT.md`. Source prototypes
are Sophia `22f02d818` and Rust SDK `6eb9313`.

**Earlier December 5, owner servicing and ring notifications.** The initial candidate
was a pair of one-way pipes to notify a reader of existing shared-ring data
or credit. The trained release previously placed 94 of 104 ring-writer
samples on its one-byte socket notification. In the Rust Session transport
and SDK submission fixture, two pipes reduced combined CPU from 186.76
to 172.38 µs/exchange. All 24 pairs improved, with a paired saving of
14.38 µs (95% interval 12.20 to 16.57). The owner saved 6.83 and the peer
7.55. The fixture retained final payloads, detected disconnects and returned
all descriptors. The pair used six live descriptors versus four. Its setup
prearranged them inside one process and timing ended at candidate submission.

That fixture motivated the independent handoff and CPU comparison above.

Keep scheduler candidate `1d829c6a1` on its branch. It reduced scheduler
starts from 18.20 to 6.89 per frame in a guest while retaining the retirement
path. Six paired 60 Hz runs measured a Session saving of 3.99 µs/frame
(−16.97 to 24.95) and a combined saving of 6.35 (−18.21 to 30.91).
Every measured refresh met cadence, all 500 virtual KMS CRCs matched and
mean p99 latency moved by −2.5 µs. The CPU intervals crossed zero, so the
prepared physical comparison stayed idle. A separate replay of 8,000
console records saved 1.16 µs/frame on a null sink and 2.45 on a cached
file while reproducing every byte. The latest installed 60 Hz Session
measurement remains 496.36 µs/frame. Evidence, source pins and replay
instructions are in `~/.local/state/t331/owner-visit-log-qpRimBRb/REPORT.md`.

On December 4 the trained release `57e78535` from source `97afb33fb`
passed the six-pair physical 60 Hz panel comparison. Session CPU fell
from 644.47 to 496.54 µs/frame. Including the producer, CPU fell from
817.98 to 674.08. The earlier physical niri reference was 345.62 for
the compositor alone. The December 4 run compared the two Sophia releases.
Merge `0d25e02ad` brought the qualified runtime sources to master. The
measured saving applies to the bundle built with its training profile.
Desktop release `niltempus-ca46d3819c510de5a34e` runs the qualified executable.

On December 5 the cumulative candidate `8d37676f8` (trained ELF `c4bf5d28`)
combined settled DRM card readiness, inline singleton waits and the recorder's
single checked open. In six balanced three-arm QEMU blocks, whole Session CPU
fell from 596.69 to 569.83 µs/frame against the installed ELF. The paired
saving was 26.86 (95% interval 16.76 to 36.97), and Session plus producer
saved 27.14 (19.80 to 34.47). Readiness alone averaged 608.38. Each arm
joined all 12,720 generations with zero missed refreshes. Separate checks
matched 500 full-output CRCs per release and measured a +3 µs mean p99 latency
shift. Held-out X and quiet-desktop workloads passed once per release.
The ring replay found no pair proven ready for the first write. The 972
event reads checked after a waking acknowledgement were still pending on
their requested offset. The timing comparison kept the existing wire order.

The December 5 physical comparison kept the installed release. Six pairs
on the 60 Hz panel averaged 496.36 µs/frame for the installed Session and
495.57 for the cumulative candidate. The paired saving was 0.79 (95%
interval −16.25 to 17.84). Including the producer, the saving was 1.15
(−20.26 to 22.57). Only two pairs favored the candidate on either metric.
Mean p99 latency rose 1.50 µs. All twelve postflights and seat cleanup
checks passed. Replaying the raw captures reproduced the verdict. The
owner averaged 10.86 versus 11.02 visits per frame, including 9.37 versus
9.61 wire wakeups. The guest saving did not carry over. Leave the runtime
candidate off master. Physical receipts are in `~/.local/state/t331/oc-6hvpej2a/`
and the guest comparison is in `~/.local/state/t331/owner-cumulative-spYb6Mxd/`.

On December 5 Rust SDK candidate `bac6ed5` bounded standalone ACKs on the
mapped panel. Two separate QEMU traces counted six ACK writes per presented
frame on the shipping SDK and three on the candidate. Both covered the same
4,500 journal sequence increments over 500 presentations. Four uninstrumented
pairs averaged 626.05 versus 607.83 µs/frame for Session, a paired saving
of 18.22 (95% interval −16.44 to 52.88). Combined CPU fell in all four
pairs by a mean 24.20 (−14.75 to 63.15). Owner visits averaged 10.04 versus
10.09 per frame. All eight boots sustained 60 Hz. All 155 stable panel pixel
readbacks matched. A separate idle guest settled both a manual ACK and the
25 ms automatic deadline through validated replies. Retain the SDK candidate
for cumulative work. The installed build and its physical price stay in place.
Receipts are in `~/.local/state/t331/mapped-ack-window-X1ABkPHC/`.

Two archived 500-frame mapped-ring traces attribute 526 and 625 direct
peer-to-owner wakes to standalone event reads, versus 8 and 10 to
standalone ACK writes. Two further QEMU pairs tried deferred event reads
with the new ACK policy. This reduced owner visits by 1.10 and 0.63 per
frame, below the requirement of at least one in both pairs.

On December 5 the installed Sophia binary accepted the reference native
panel arguments in validation mode and refused the single-frame transaction
flag at startup. The installed desktop profile gives the Lom panel direct
GPU access. Even a host built with the experimental feature requires a
GPU-denied bar. Lom reading its rendered pixels back to CPU memory does
not change that launch permission.

A device-free 9P probe on the installed source revision `97afb33fb` tested
the control transport independently. With the owned pixel ring ready, a
walk to `control-ring-v1` returned one qid for revision 10 and `ENOENT` for
revision 13. Revision 13 uses image revision 10 internally, but negotiating
the frame capability excludes that connection from the mapped control ring.
Changing Lom alone cannot deliver the proposed comparison on the shipping
transport. The five startup tests and three image-channel tests passed.
Receipts and the replay patch are in `~/.local/state/t331/lom-sft-admission-dSiVKZcL/`.

The December 5 QEMU experiment paired the ordinary and single-frame
sequences on mapped control with the same GPU-denied CPU reference peer,
1920×24 pixels, 60 Hz schedule and release Session. It needed both host
disclosure and SDK discovery. A host-only guest timed out before sending
its first frame. In the two proof boots each arm presented 600 frames,
settled 600 source slots, observed 599 predecessor releases and matched
all 76 stable KMS panel readbacks. Four uninstrumented pairs met cadence.

| Guest measurement per presented frame | Ordinary revision 10 | Single-frame revision 13 | Paired saving (95% interval) |
| --- | ---: | ---: | ---: |
| Session CPU, µs | 894.48 | 783.27 | 111.21 (91.57 to 130.85) |
| Session owner thread, µs | 747.98 | 642.23 | 105.75 (90.01 to 121.48) |
| Session and producer CPU, µs | 1077.60 | 935.65 | 141.95 (114.81 to 169.09) |
| Owner visits | 11.62 | 8.18 | 3.44 (2.66 to 4.23) |

CPU covers 500 presentation intervals per boot and visits cover 300. Every
pair favored the single-frame path on Session CPU. Mean fill-to-terminal
p99 fell by 139.25 µs. The experimental host is `38128a69d`, Rust SDK
`0c68219`, C SDK `2cdfc2b` and benchmark peer `16b3526`. Only Rust drove
the guest. The paired receipts, local checks and replay instructions are in
`~/.local/state/t331/mapped-frame-PK9VEDj8/`.

A second December 5 comparison exercised real Lom, including its revision 10
early demand, with both arms using mapped control. A separately authorized
bar rendered through guest software Vulkan, read back a full 1920×24 panel
and published CPU-owned pixels. The candidate keeps DMA-BUF outside the frame
profile. Each workload ran four alternating-order pairs in QEMU.

| Session CPU per completed Lom update | Revision 10 | Revision 13 | Paired saving (95% interval) |
| --- | ---: | ---: | ---: |
| Clock driven at 30 Hz, 300 intervals per boot | 887.34 µs | 810.95 µs | 76.39 µs (61.61 to 91.17) |
| Ordinary clock at 1 Hz, 12 intervals per boot | 5617.08 µs | 6034.89 µs | −417.81 µs (−1863.79 to 1028.18) |

At 30 Hz the Session owner saved 80.92 µs/update. Every pair improved on
Session CPU. The combined Session and producer interval crossed zero. At 1 Hz
each interval includes a second of background activity. In separate input
boots each arm matched all 67 stable panel framebuffer samples and delivered
workspace clicks through Lom to a committed WM action.

The signed experimental sources are Sophia `a01c4adb4`, Lom `cddb5df` and
Rust SDK `0c68219`. Receipts are in
`~/.local/state/t331/lom-mapped-frame-LHqU8FDM/`.

The December 5 physical comparison ran the same real Lom workload on RADV.
All four pairs completed 300 consecutive panel update intervals per arm at
30 Hz. Savings below are revision 10 minus revision 13.

| CPU per completed panel update | Revision 10 | Revision 13 | Paired saving (95% interval) | Pairs lower on revision 13 |
| --- | ---: | ---: | ---: | ---: |
| Session | 691.73 µs | 687.63 µs | 4.10 µs (−65.68 to 73.88) | 2/4 |
| Session owner thread | 610.09 µs | 602.80 µs | 7.29 µs (−57.50 to 72.08) | 2/4 |
| Lom | 884.90 µs | 867.17 µs | 17.73 µs (−28.02 to 63.49) | 3/4 |
| Session and Lom | 1576.63 µs | 1554.80 µs | 21.83 µs (−34.29 to 77.95) | 3/4 |

Keep revision 10 with early demand as the default. On hardware, each interval
includes both a saving and a regression. Revision 13 remains experimental.
This comparison had no niri arm. The earlier 496.36 µs/frame physical result
belongs to a different workload. Raw receipts and the paired reduction are in
`~/.local/state/t331/lom-hw-frame-Q91vafrp/`.

**December 5, Lom checksum on mapped revision 10.** Replaying 1,015 owner
wakes found 972 follow-up reads whose offsets were still pending during the
ACK visit. The other 43 led to writes. In 565 adjacent same-visit writes
the first matching availability observation came after the first write.
These traces established no safely removable owner visit. The producer stage
replay put packing, conversion and the ring copy at 27–29 µs of thread CPU
per redraw, versus 147–148 µs for the exact serial checksum.

Two four-pair QEMU comparisons exercised Lom checksum candidate `90c92fb`
on the 30 Hz mapped revision 10 path with early demand. The first measured
whole processes. Its combined estimate favored the candidate by 183.75
µs/update (95% interval −134.86 to 502.37). The second also measured
Lom's main thread. Its CPU fell from 384.70 to 241.92 µs/update, a saving
of 142.78 (120.35–165.21), lower in all four pairs. Combined CPU saved
226.35 (28.01–424.69) in that series. Neither series resolved a Session
saving. Lom's process includes the software Vulkan driver in both series.

Each pricing boot scored 300 panel intervals. All eight primary boots
settled at shutdown, and mean p99 inter-presentation spacing was 33.749 ms
on control and 33.727 ms on the candidate. The candidate matched all 67
stable framebuffer checks in a separate boot, and a panel click reached
a committed workspace change. The [ordinary clock and workspace pixel
replay](../investigations/yhsocuvc-what-prior-art-on-9p-transport-cost-says-about-the-shell-wire.md#t335-damage-update-for-retained-shell-resources)
records the damage bounds for t335.

Guest receipts and replays are in `~/.local/state/t331/lom-r10-checksum-6guSXEfX/`.
The first RADV package (`lom-r10-native-d_h03d4n`) stopped before timing.
The generated desktop profile was group-writable, so Session refused it
with `Io(UnsafeMode)`. The launcher restored tty4. The corrected package
at `~/.local/state/t331/lom-r10-native-3yjmo_xf/` creates private profiles
and checks each arm with Session's argument validator before requesting
sudo. Both revision 10 binary hashes and the arm order match the first
package. All eight parser checks and launcher preflights passed.

The corrected RADV run qualified the Lom checksum change for integration.
All four pairs favored it on both Lom and combined CPU. The 1920×24 panel
updated at 30 Hz on a 60 Hz output. Every run recorded 300 consecutive
update intervals, settled its resources and restored tty4. Replaying the
raw process clocks and presentation markers reproduced all eight results.

| CPU per completed panel update | Serial checksum | Exact block checksum | Paired saving (95% interval) |
| --- | ---: | ---: | ---: |
| Lom | 882.93 µs | 732.84 µs | 150.09 µs (94.41 to 205.77) |
| Sophia Session | 709.66 µs | 711.18 µs | −1.52 µs (−79.67 to 76.64) |
| Session and Lom | 1592.59 µs | 1444.02 µs | 148.57 µs (28.27 to 268.87) |

This is a 17.0% reduction in producer CPU and a 9.3% reduction in combined
CPU on the sustained workload. The result supports promoting Lom `90c92fb`
with revision 10 early demand. The Session difference remains unresolved.
Lom master fast-forwarded to `90c92fb`. Desktop integration `47b2ee4`
pins that source. Release `niltempus-5a3f34fda99fc7260041` contains
the production Nix build. File-by-file comparison with the installed release
found one changed executable, Lom. The trained Sophia executable retained
SHA-256 `57e7853579807c090ed7eea67b9e3ec82c3ddcf6229c24a4f9f1a4bb236f689f`.
Package checksums, the profile with paths resolved into the staged release,
and the packaged policy checks passed. The physical price above used the
benchmark build. The production release is installed and selected, with
`niltempus-ca46d3819c510de5a34e` retained for rollback. The installed
files, executable hashes, profile and policy checks passed. After login on
tty7, the running Session and its Lom descendant both matched the qualified
release by executable path and SHA-256. The launch and live receipts are in
`~/.local/state/t331/lom-qualified-1aQfaOwH/`.

The December 5 caller replay found 95 socket-send samples among 135 trained
owner mapped-ring samples and 44 among 62 in the older physical capture. The
saved readiness trace still gives no earlier proof for the 565 second replies
in question. Trace formatting or its sink appears in 44 of 93 trained scanout
preparation samples and 18 of 72 physical ones. The existing one-output
admission scratch change measured 0.41 µs per visit in isolation. These
results do not identify a new removable wire turn or price a change to logging.

Lom candidate `cb49903` keeps revision 10, early demand and the full-image
checksum. For an opaque 1920×24 scale-one top panel with a change confined to
the end group, it rasterizes at the original coordinates and reads back only
the last 640 columns. A single producer-private full-image baseline supplies
the other pixels. Across twelve pairs, 588 worker outputs matched ordinary
full GPU rendering, including workspace changes. Separate controls covered
output, allocation, grant and scale changes and popouts. QEMU matched 69
stable scanout samples and confirmed committed workspace input. An earlier
attempt that translated the scene into a smaller target changed glyph
antialiasing and failed byte parity. Its timings are excluded.

Four alternating QEMU pairs at 30 updates/s gave the following CPU per
completed panel update. Each boot supplied all 301 presentation markers and
rendered checksums across its 300 measured intervals and settled on exit.

| Process | Full readback | Right-third readback | Paired saving in µs/update (95% interval) |
| --- | ---: | ---: | ---: |
| Lom | 3336.29 | 3239.23 | 97.06 (48.83 to 145.29) |
| Sophia Session | 868.47 | 873.32 | −4.85 (−25.52 to 15.83) |
| Session and Lom | 4204.76 | 4112.55 | 92.21 (62.11 to 122.31) |

Mean p99 presentation spacing was 33.789 versus 33.728 ms. The isolated
render worker showed no resolved CPU change. Whole-process QEMU pricing includes
the software Vulkan driver. The RADV package passed all eight argument
checks, input hashes and reducer replays. The guest receipts are in
`~/.local/state/t331/lom-gpu-strip-MNSJgDnp/RESULT.md`.

The December 5 physical RADV comparison supports keeping Lom `90c92fb`
in the desktop release. At 30 panel updates/s, full readback averaged
1441.53 µs/update for Session and Lom together. Right-third readback
averaged 1474.39. The paired saving was −32.86 µs/update (95% interval
−126.10 to 60.38), with two of four pairs favoring the candidate.
Lom alone went from 722.25 to 736.09, and Session from 719.27 to 738.30.
The hardware measurements establish neither a saving nor a regression.
Replaying the raw clocks reproduced all eight arm results and the paired
summary. Every arm supplied all 301 presentation markers and full-image
checksum receipts across the 300 measured intervals, settled its resources
and cleared tty4. Keep `cb49903` on the experiment branch. The physical
receipts are in `~/.local/state/t331/lom-strip-native-47mqhezh/`.

The November 30 paired run put the shipping Session at 743.20 µs per presented
frame and the niri server at 351.03 on the same changing panel. Their
producers used 184.13 and 41.27 respectively. The existing Session stacks
predate the mapped control ring. The November 30 capture sampled the shipping Session and producer for 25
seconds. The Void binaries match the paired baseline, and their Sophia
crate sources match master at `6c99c9cab`. Postflight found zero late
slots and tty4 was restored. Perf recorded 1,400 samples. Of those, 1,398
fell inside 1,501 completed frame intervals. Each sample contributed its
period to one group based on its nearest identifiable project operation.
The raw data, complete caller breakdown and archive replay are under
`~/.local/state/t331/mapped-hotspots-wtHvXKDA/`.

Sampled Session CPU was 742.25 µs/frame, including 694.23 on the owner,
30.68 on validation and 17.34 on other threads. The three largest disjoint
Session groups were:

| Operation | µs/frame | Caller evidence and opportunity |
| --- | ---: | --- |
| Child supervision and launch custody | 96.70 | Exact-process custody polling split between request authorization (34.0) and file-authentication service (32.7). Broker, shell and WM child polling accounted for the other 30.0. |
| Scanout preparation | 66.69 | The largest individual caller checked panel opacity (12.0). Investigate carrying an opacity result from validation of the same immutable pixels to overlay admission. |
| Waiting and waking | 55.35 | Owner wake reception spent 35.3 in the wait call. This is CPU executing the wait path. Consolidating service visits could reduce entries. |

Image and FD transport followed at 54.0 µs/frame. A further 53.4 had no
resolved project caller. Producer CPU was 190.06 µs/frame, including
76.69 in the mapped ring transport and 40.68 in the image adapter.
Sampling estimates a path's cost. Any achievable saving is a fraction
of that cost.

**November 30, repeated service check.** In 30 device-hidden replays of
the shipping mapped-ring fixture, a synchronized peer held the endpoint
open after receiving its first Rclunk. Forty quiet resource visits after
an owner turn added zero wire turns and zero authentication polls in each
replay. A clunk written after that turn stayed queued through the resource
visit and received the matching Rclunk on the next owner turn. Queuing
fresh output facts on the same endpoint produced one flush on the next
resource visit, with two polls of the fixture's supplied authentication
owner. The following quiet visit added neither. The restored fixture and
existing late-arrival, disconnect and image revocation tests passed.

The shipping binary has two calls from transport polling into file service,
one for input and one for a pending publication. Matching their executable
offsets to the saved desktop stacks resolves the earlier ambiguity. All 41
resource-service samples entering file service were on publication flushes
(27.34 µs/frame). These included all eight samples for its file-authentication
custody polls (5.34 µs/frame). Of the 33 such custody samples on the connected
owner path, 31 were input and two were publication flushes. The fixture and
capture close the proposed change to suppress empty resource turns.

Across all identifiable publication flush callers, 53 of 93 samples were
inside image-channel service (35.35 µs/frame). Of these, 35 were inside
listener accept (23.34 µs/frame). These nested samples include successful
or unsuccessful work; the stacks do not record syscall results. The next
candidate is to separate established image-channel servicing from outbound
journal flushes. Start by exercising a late connector, incoming descriptor,
pending mapping reply, revocation and disconnect across the flush/owner
boundary. Keep replies and fresh authority checks where their operations
require them. The earlier ir-02 comparison priced skipping an idle receive
on an observed input turn, a different call site. Compare whole-turn CPU
in the fixture before proposing a desktop run. Evidence, disassembly and
reducers are in `~/.local/state/t331/mapped-service-9hXpMDbf/`.

**December 1, established image channel.** Candidate `ba9dc5c23` on
`perf/t344-established-flush` defers listener accept and packet receive
on a role's journal flush when the image peer is already established.
The peer's authority is checked on the flush. The next owner visit
handles late connectors and incoming descriptors. A test revoked the
grant between visits and observed closure during the flush. A separate
fault-injected run made the first mapping reply return `WouldBlock`.
The flush retried it, and the peer received the descriptor and completed
the mapped-ring handshake. The all-features runtime suite passed.

In twelve alternating-order release-build pairs against `4ac46fa76`,
an authenticated peer read one output publication per cycle on the
mapped ring and acknowledged it on the following cycle. The owner
serviced input, published new facts and flushed the journal. After
256 warm-up cycles, its thread clock averaged 11.36 µs per cycle on
control and 8.80 on the candidate across 2,048 measured cycles per
arm per pair. All twelve pairs favored the candidate, with a mean
saving of 2.56 µs/cycle (range 1.52–2.87). The peer checked every
generation and acknowledgement. The fixture excludes peer CPU, waiting
between cycles and display work.

Retain this candidate for the next combined owner-path comparison.
There is no new desktop CPU/frame result. The 35.35 µs/frame of
sampled image service above includes other publication callers and
work this candidate still performs. The fixture, binary hashes, raw
pairs and test receipts are under
`~/.local/state/t331/flush-probes-mdp4RZnP/`.

**December 1, combined desktop comparison.** Candidate `35a36ca37`
combines the paired FramePermit and retirement replies, metadata broker
exit readiness, and the established image-channel flush change on shipping
source `d0184faa4`. A held retirement retries journal service while leaving
incoming image work to the owner visit. Both Void release binaries use the
same host libraries, changing-panel peer and profile.

Six pairs alternate which binary runs first on HDMI-A-2 at 60 Hz. Each
arm has 120 warm-up frames and 2,000 measured intervals. Use the paired
combined Session and producer CPU saving per presented frame and the 50 µs
p99 allowance above. Require all twelve arms to pass cadence, custody and
seat cleanup. The runner prints both process totals, the paired interval
and the latency change on completion. A replay of the previous twelve
Sophia arms reproduced their paired savings and interval.

The input pins, package and replay receipt are under
`~/.local/state/t331/combined-owner-dZK1TyzZ/`.

**December 1 result.** All twelve runs passed postflight with zero late
slots and restored tty4. Recomputing each arm from its raw records
reproduced the saved results. Mean CPU per presented frame in µs was

| Build | Session | Panel producer | Combined |
| --- | ---: | ---: | ---: |
| Shipping source `d0184faa4` | 745.48 | 181.67 | 927.16 |
| Combined owner changes `35a36ca37` | 701.91 | 184.79 | 886.70 |

All six pairs favored the candidate. The combined saving was
40.46 µs/frame (4.36%, paired 95% interval 20.22 to 60.69).
Fill-to-peer-terminal p99 rose by a mean of 25.50 µs, within the 50 µs
allowance. Owner passes fell from 13.60 to 11.73 per completed frame and
wire wakes from 11.70 to 9.94. The combined change meets the promotion
criteria for this workload. The run measured the three changes together.
The most recent matched niri measurement remains the November 30 comparison.

**December 2, reuse of validated panel opacity.** The earlier mapped-panel
profile attributed 12.0 µs/frame to the Session owner scanning alpha bytes
before overlay admission. The validation worker already reduces those bytes
while checking premultiplied colors. Candidate `2a712a763` retains that result
in the same immutable resource as the pixels, using the bounded reduction
from `0b0557319`. Tight ARGB rows use the checked result. XRGB ignores alpha
and a padded ARGB layout still checks visible rows. Admission retains the
existing custody, version, layout and placement checks.

With the pinned Rust 1.96.1 compiler, twelve alternating-order device-free
pairs exercised validation and the overlay decision on warm 1920×24 owned
buffers. Thread CPU for the opaque case fell from 12.08 to 2.53 µs per
buffer, a paired saving of 9.55 µs (95% interval 9.32–9.78). One translucent
pixel at the end saved 9.65 µs. The synthetic padded case had no resolved
difference. Measuring validation alone showed an additional 0.32–0.36 µs
per buffer across the five fixtures. Consumers that discard the opacity
result can still pay that cost. All 32 correctness cases per build passed,
including a split validation unit and an unaligned padded row.

The fixture runs both operations on one thread and excludes scheduling,
producer work and scanout. Receipts and source excerpts are under
`~/.local/state/t331/opacity-cost-UzaqifDI/pinned-1.96.1/`. The complete
device-hidden repository gate passed on `2a712a763`. Its receipt is
in `~/.local/state/t331/panel-opacity-gate-ovkx0Ukp/check-final.log`.

**December 2 native result.** All twelve changing-panel runs passed
postflight, recorded zero late slots and restored tty4. Replaying the raw
records reproduced each arm and the paired summary. Mean CPU in µs per
presented frame was

| Build | Session | Panel producer | Combined |
| --- | ---: | ---: | ---: |
| Shipping source `0d4f72c55` | 708.56 | 190.71 | 899.27 |
| Validated opacity `2a712a763` | 699.32 | 189.26 | 888.58 |

Five of six pairs favored the candidate. The paired mean saving was
10.69 µs/frame (95% interval −28.27 to 49.66). Mean fill-to-peer-terminal
p99 rose 2.83 µs, within the 50 µs allowance. The CPU interval includes
zero, so retain the candidate for a combined comparison and credit no
additional desktop saving. The control used the same source that measured
886.70 µs/frame on December 1. The two dates have separate paired controls.
Raw runs, cleanup receipts and hashes are in
`~/.local/state/t331/opacity-native-q1R6Bfpg/`.

The next owner-side lead is the validator completion wake. This control
averaged 11.95 owner passes and 0.86 waits reporting the image worker ready
per completed frame. Those counts do not identify empty reads. Count them
at `IsbValidationWorker::take_completed` in a device-free fixture before
changing how the owner clears the wake. Preserve queue inspection, worker
exit detection and notification during a concurrent completion.

**December 2, shipping Session owner profile.** A 25-second CPU-clock capture
on shipping source `0d4f72c55` covered 1,501 completed frame intervals on
the changing 60 Hz panel. Of 1,363 samples, 1,000 landed on the Session
owner. Sampled CPU was 666.89 µs/frame on the owner, 28.68 on the validation
worker and 16.67 on other Session threads (712.24 total). The panel producer
used 196.73 separately. The run passed postflight with zero late slots.
Decoding the raw perf data again reproduced the stacks and all three reports
byte for byte. Receipts and hashes are in
`~/.local/state/t331/owner-stacks-SxmySiMN/`.

The largest disjoint owner groups were child supervision and launch custody
(84.69 µs/frame), scanout preparation (62.69), and waiting and waking
(54.68 of on-CPU work). The custody and supervision group split four ways:

| Caller | Owner samples | µs/frame |
| --- | ---: | ---: |
| Request, image-service and read authorization through `Authority::authorize` | 48 | 32.01 |
| File-service liveness through `RoleFileAuthentication::poll` | 46 | 30.68 |
| Shell component process supervision | 20 | 13.34 |
| WM restart supervision | 13 | 8.67 |

Of the 46 file-service samples, 37 came through `service_owner_observed`,
seven through content resource service and two through content candidate
service. Start with the ordinary owner visit. In the existing shell-readiness
fixture, count wire turns and liveness polls on unrelated wakes, publication
flushes, pending reads and the idle deadline. A candidate must identify a
whole unnecessary visit and preserve prompt revocation for idle clients and
held reads, plus fresh authorization at request and delivery. Keep the
validator wake as the second lead. These sample periods measure CPU spent;
they establish neither the number of redundant calls nor a saving.

**December 2, owner visits and validator notifications.** The device-free
readiness fixture counted one wire turn and two authentication polls on a
quiet visit. The same idle observation preceded a grant revocation in one
case and an expired authentication deadline in another. The owner closed
the image peer on revocation and reported the connection closed on expiry.
On the revision-10 mapped ring, 2,304 cycles of input and publication each
required service. Each phase made 4,608 authentication polls while the peer
checked every generation. Keep the ordinary connection visit and its fresh
checks. An idle wire observation alone cannot authorize skipping them.

Candidate `cc6d9672c` lets the image owner skip an eventfd read when its
validator has issued no notification since the last drain. It still checks
the completion queue on every call. The single writer marks a notification
in progress before writing and complete afterwards. The owner can drain a
write in progress without claiming it finished. Worker exit uses the same
notification after dropping the result sender. A staged test paused the
worker on both sides of the write for a completion and for exit.

Twelve alternating release-build pairs on two CPUs exercised eleven idle
visits, one real validation and a final drain per cycle. Owner thread CPU
per cycle fell from 10.57 to 6.55 µs. All pairs favored the candidate
(mean saving 4.01 µs, paired 95% interval 3.70–4.33). Separate syscall
traces counted 52,224 empty eventfd reads on control and 17 on the
candidate over 4,352 cycles including warm-up. These cycles used eight-byte
buffers and excluded worker CPU. The native comparison determines the
desktop effect. Fixture sources and receipts are in
`~/.local/state/t331/owner-service-ccgfIIWf/`.

The native comparison at `~/.local/state/t331/validator-native-2UheTl2O/`
uses shipping binary `0d4f72c55`, combined validator and opacity candidate
`6086ef7a3`, and niri in six balanced blocks on the changing 60 Hz panel.
Promotion requires lower mean Session CPU, a positive lower bound for the
paired combined CPU saving, the existing 50 µs p99 allowance, and all
cadence, custody and cleanup checks. The reducer reproduced the earlier
18-arm results and rejected a synthetic gain entirely on the producer.
The full device-hidden `cargo xtask check` passed on the combined candidate.
Two earlier gate runs recorded `UnsafeMode` with group-writable checkout
fixtures. Correcting the checkout modes made the focused regression and full
gate pass. Seventeen arms qualified and replayed. In the last shipping arm
(`b6`), the process observer found a child whose reported parent disagreed
with the parent's child list. It stopped before CPU sampling and tty4 was
restored with no residual processes. In the five complete blocks, mean
Session CPU was 708.49 µs/frame on shipping and 677.24 on the candidate.
The matched niri compositor used 364.58. All five blocks favored the
candidate on combined CPU, by a mean of 32.26 µs/frame. These figures are
interim. The original six-block promotion rule still applies.

The preflighted `~/.local/state/t331/validator-last-pbEJSMLy/` package
retries only `b6` on the same boot. It uses the original build hashes,
run order and reducer, retains the 17 qualified arms, and leaves the failed
attempt intact.

**December 2 native result.** The retried shipping control qualified on the
same boot after the interruption. All 18 accepted arms passed cleanup and
restored tty4. Replaying the raw records reproduced every arm and the full
comparison byte for byte. Mean CPU per presented frame in µs was

| Build | Session or compositor | Panel producer or client | Combined |
| --- | ---: | ---: | ---: |
| Previous shipping Sophia | 708.26 | 188.56 | 896.82 |
| Validator wake and validated opacity | 677.87 | 187.71 | 865.59 |
| niri | 360.26 | 41.89 | 402.15 |

All six blocks favored the combined change. Session saved 30.39 µs/frame
and combined CPU saved 31.24 µs/frame (paired 95% interval 12.18–50.29).
Mean fill-to-peer-terminal p99 fell 1.50 µs. Owner passes averaged 11.96
per frame versus 11.87 before. The Session now costs 1.88 times the niri
compositor on this workload. The two changes were measured together.
Merge `e68602665` promoted the tested crate sources. Raw input hashes and
the replay are beside the final `summary.txt` in the retry package above.

### Overlapping one panel image offer with frame demand

On December 2 the shipping revision-10 mapped ring carried a frame demand
while a single 1920×24 CPU image was being validated. Across 12 alternating
pairs of 256 submissions per arm, the first 32 submissions of each arm were
excluded. The serial and early-demand schedules took 7.42 and 5.91 owner
passes per submission. All 12 pairs favored early demand for passes and owner
CPU. Owner-thread CPU fell from 84.06 to 74.61 µs (paired saving 9.44 µs,
95% interval 7.66–11.23). The SDK peer saving was 0.68 µs (−1.07 to 2.43).
The window ends at candidate submission and excludes the validation worker
and display. The native Session baseline is 677.87 µs/frame, against 360.26
for the niri compositor. Including the respective producers gives 865.59
and 402.15 µs/frame.

The Lom candidate overlaps only a single fresh CPU upload after mapped-ring
cutover. Admission of the image offer precedes demand. A matching accepted
resource, settled slot and live permit precede the candidate. If validation
outlives the early permit's conservative lifetime, Lom waits for its exact
expiry before requesting a replacement. The device-free fixture, paired
logs and replay are in `~/.local/state/t331/overlap-demand-1xDWYeyn/`.

The next comparison uses the same shipping Session binary in both arms,
serial and early-demand CPU panel peers, and the matched niri reference. The
native journal tracks the actual time after the offer was queued, checks both
dependencies before submission, and requires the early schedule on all 2,000
counted candidate frames. Use the standing six-block combined CPU, Session
direction, p99, cadence and custody criteria. The qualification package is
under `~/.local/state/t331/demand-native-Q0gvtjgw/`. Lom candidate
`c21ccaa`, benchmark peer `2c3c848` and journal validator `30b6c03`
are signed. All 18 arms passed input and unprivileged seat preflight.
The six-block native comparison finished December 2. All 18 runs qualified
and restored tty4. Replaying the CPU windows, journals and owner counters
reproduced every arm and both final reports. The candidate requested demand
early on all 12,000 counted frames across its six runs.

| Changing 1920×24 panel at 60 Hz | Session or compositor (µs/frame) | Producer or client (µs/frame) | Combined (µs/frame) |
| --- | ---: | ---: | ---: |
| Sophia with serial demand | 690.92 | 189.86 | 880.78 |
| Sophia with early demand | 635.27 | 174.40 | 809.67 |
| niri reference | 345.62 | 39.65 | 385.27 |

All six blocks favored early demand for both Session and producer CPU.
The paired combined saving was 71.11 µs/frame (95% interval 46.54–95.69).
Mean fill-to-peer-terminal p99 fell 0.67 µs. Owner passes per completed
frame fell from 11.96 to 10.51. The 55.64 µs/frame Session saving uses the
unrounded paired observations. Session CPU with early demand was 1.84 times
the matched niri compositor. The native timing peer implements the scheduling
change on the same shipping Sophia binary in both arms. Full Lom rendering
and other workloads remain outside this measurement.

Lom master adopted the gated producer change at `c21ccaa`. The package
holds `native-results.sha256` and the raw measurements. At replay 334 of the
338 launch inputs still matched their hashes. Four cached helper binaries
were absent. All inputs had passed verification at launch.

The crunch integration branch `install/t344-early-demand` at `9e3b26c`
builds release `niltempus-d341d8dacafa5a8a0cdb` with Lom `c21ccaa`
and Sophia `2836d95e0`. All 87 package checksums passed. The installed
release at this check still pinned Lom `e41d1fe`. Its direct GPU renderer
reads back into the owned ring under the desktop configuration. The new
release therefore reaches the single-image scheduling path on source
inspection. A live Lom timing receipt is outstanding.

### Demand while the previous resource retires

The changing panel has a known next frame. It can ask for that frame's
permit when it retires the previous resource, before waiting for permission
to reuse the resource ID. Six native early-demand runs each had 1,999
counted inter-frame retirement intervals. Their median elapsed waits were
53–56 µs. This is wall time and gives no CPU price.

A device-free comparison used the mapped SDK, the Session transport and
the image validation worker. Each submission retired the current resource,
waited for its release, then filled and offered its next generation. Both
arms waited for image acceptance, slot settlement and the matching permit
before submission. The control sent demand after queuing the image offer,
as in `c21ccaa`. The candidate sent it with the previous retirement.
Across 12 alternating pairs of 224 counted submissions per arm, mean owner
passes fell from 10.31 to 9.28. Paired owner plus producer thread CPU fell
25.75 µs per submission (95% interval 19.31–32.20), including 8.92 µs on
the owner. This fixture uses a fresh connection per submission and excludes
worker CPU, presentation and scanout.

Two additional cases each ran eight times with a real resource lease held
until the peer observed the early permit. One then released the lease.
The other expired the permit while the lease was held and required the
matching timeout, exact release and fresh permit before submission. The
paired logs, source overlays, replay and negative-path receipts are under
`~/.local/state/t331/retire-demand-TPbL309O/`. Qualify the known-due
finite workload before changing Lom. An idle panel has no next demand.

The native package at `~/.local/state/t331/retire-native-72plPIOC/`
uses the same signed benchmark peer (`d64337f`), observer (`d4a4f96`)
and Session executable in both arms. Both schedules journal the same
event types. The checker binds the requested schedule to the observed
retirement, release, permit and fill times. On the last frame it requires
retirement without another demand. Six alternating pairs keep the
standing gates for combined process CPU, Session direction, cadence,
p99 latency and cleanup. The matched niri reference is from December 2.
The two rebuilt helper executables are common to both arms. Their source
revisions and new hashes are in `helpers.json`. All 245 launch pins and
12 unprivileged argument and seat checks passed.

All 12 native runs finished December 3 with zero late slots and restored
tty4. Replaying the process clocks, journals and owner counters reproduced
every arm and the paired result.

| Demand schedule | Session (µs/frame) | Producer (µs/frame) | Combined (µs/frame) |
| --- | ---: | ---: | ---: |
| After queuing the image offer (shipping) | 649.23 | 178.07 | 827.30 |
| With predecessor retirement | 663.39 | 172.01 | 835.40 |

The candidate cost 8.10 µs/frame more combined (paired 95% interval
−9.15 to +25.34 for candidate minus control). Two of six pairs favored
it. Fill-to-terminal p99 fell 2.67 µs. Across all 12,000 counted
candidate frames the peer observed the permit after or at predecessor
release. Relative to that release, it observed the permit sooner
(102.00 to 53.17 µs), but submitted the candidate later (160.00 to
165.83 µs). These timings are means of six within-run medians. Total
owner passes rose from 10.45 to 10.62 per frame. Retain the shipping
after-offer schedule in Lom and close the retire-with-demand experiment.

A separate syscall fixture in `retire-demand-TPbL309O/reap/` priced moving
child-exit discovery into an existing ready poll. One quiet child saved
0.41 µs per visit and two saved 0.75 µs together, over 12 alternating
pairs. The fixture verified wake and reap on real child exit. It leaves
the Session's termination, authentication and restart paths untested.
Keep this as a secondary target behind eliminating whole owner visits.

### Lom pixel conversion on the producer

Lom candidate `755c109` on `perf/t344-opaque-pixel-blocks` checks 64
pixels together. When every alpha is 255, it swaps red and blue in packed
words. At the first block with any transparency, it converts the remaining
pixels with the shipping per-pixel rounding rule. Both the CPU renderer
and the GPU readback caller use this conversion. The resource format,
ownership and offer order stay the same.

On crunch, using the pinned Rust release toolchain, six runs compared both
converters on Lom's saved scene in an SDK ring loan. For the opaque
1920×24 panel, conversion fell from 28.63 to 6.90 µs of thread CPU per
image. On the same image with alternating alpha, it went from 49.78 to
48.06 µs. The independent parity check compared bytes and the reported
opacity against `c21ccaa` for 589,824 inputs, including unaligned slices
and incomplete final pixels. The full device-hidden Lom gate passed.

Twelve alternating pairs timed the complete checksum-off CPU worker
`render` call on the saved 1920×24 scene. Each arm rendered 120 warmups
and 200 counted images per pair. Every image matched the saved checksum.
Calling-thread CPU fell from 120.80 to 105.26 µs per render, a paired
saving of 15.53 µs (95% interval 12.98–18.09). This price includes the
CPU renderer. Session, hardware GPU readback and native cadence remain
outside it. Keep the candidate on its branch. The sealed retirement
comparison uses a different producer. Its price cannot include this gain.
Sources, build logs and both paired replays are under
`~/.local/state/t331/pixel-convert-XJ9cwdU0/`.

Lom also has a separate readback-storage candidate, `f0c6dbf`, with a
software-Vulkan fixture at `e0b1c78`. Reusing the texture and staging
buffer gave matching pixels across clear, row padding and resize. The
calling thread saved 5.3 µs/frame on llvmpipe (95% interval 1.2–9.4).
The software device runs rendering on CPU. Hardware producer cost remains
open. Receipts are under
`~/.local/state/sophia/development-evidence/lom-direct-gpu-lane-01/`.

### Native Lom comparison and separate Session owner profile

The December 3 package is at `~/.local/state/t331/lom-owner-f80skvyL/`.
Its `start` command installs desktop release `niltempus-d341d8dacafa5a8a0cdb`
for the next login. That release includes Lom's qualified early demand at
`c21ccaa`. The opaque conversion at `755c109` stays on its branch pending
the result. After login, `python3 -IB check-live.py` in the package checks
that the running Sophia Session and its Lom child match the installed
release and the immutable store binaries.

The six alternating pairs run the real Lom diagnostic CPU cadence entry
on the 1920×24 panel with checksumming disabled. Both arms use the same
native Void Session and Hagia. Compare the paired sum of Session, Lom
and Hagia process CPU per hardware interval, and report the roles
separately. Use kernel page-flip times for the 2,000 counted intervals after
120 warmups. The promotion gates require positive lower 95% bounds for
Session plus Lom and for all three processes, and a lower mean Lom cost.
All custody and cleanup checks must pass, with no missed refresh and
at most a 50 µs mean paired p99 increase for each specified latency
measure. Both builds passed the saved-scene pixel check outside the
timing arms. This workload prices the CPU renderer. The installed panel's GPU readback
uses the converter too, but its driver and synchronization costs differ.

After all twelve arms restore tty4, a separate 25-second profile uses
the shipping Session and the changing, after-offer benchmark peer. It
records exclusive owner-thread leaf samples, their callers and the last
observed peer or hardware event. The owner counters use complete receipts
inside that profile window and carry their own interval denominator.
Use the receipts and the caller's source to identify one avoidable
operation before changing the Session. A sample's position between
journal events establishes timing only.

All 13 unprivileged launch checks passed. The Lom input manifest SHA-256
is `b73f93f9f60d5a9d03e4e1eb4cb0ef230dd8eabbfe884785300982414e92bfcd`.
The package manifest SHA-256 is
`94840a84ac5a322206f81d8045150a32ee31122778d588f6cb8b0285493b35d2`.
All twelve timing arms and the separate profile subsequently completed.
The kernel anchors, process clocks, twelve arm verdicts and exclusive
owner samples reproduced from the raw receipts. The six alternating
pairs all favored the Lom change.

| Process CPU (µs per completed frame) | Lom `c21ccaa` | Lom `755c109` |
| --- | ---: | ---: |
| Session | 693.47 | 689.75 |
| Lom | 431.30 | 400.94 |
| Hagia | 0.23 | 0.23 |
| Combined | 1125.00 | 1090.92 |

On the real CPU panel the paired combined saving was 34.07 µs/frame
(95% interval 7.52–60.63). Lom saved 30.36 (26.08–34.64), while the
Session interval crossed zero. Eligible-to-presented p99 fell 2.03 µs
and offer-to-presented p99 rose 23.56 µs. All custody, cleanup and
cadence checks passed. Lom master fast-forwarded to signed `755c109`.
Integration `3daaebb` pins it in desktop `niltempus-e206a058448b80566176`.
The package's `desktop` symlink names that build. All release checksums
passed and the only changed release executable is Lom. At preparation
time the installed pointer still selected `niltempus-d341d8dacafa5a8a0cdb`.

The separate after-offer benchmark profile sampled 638.21 µs/frame of
Session CPU, including 591.53 on the owner. Child supervision and launch
custody accounted for 68.69 on the owner. Its two largest call paths
were `LaunchCustody::is_live` from role authentication poll (26.01)
and from authorization (22.67). The two supervisor polls accounted
for 10.00 each. Interior counters recorded 10.685 owner passes and
9.303 wire wake causes per interval. Investigate the repeated liveness
work with its freshness and revoke obligations intact. These are costs
sampled on the benchmark peer; the Lom comparison above has its own
process-clock totals. Raw receipt digests are in `result-sha256.txt`
(SHA-256 `fa734ceee9ad56a8ba9dde4c6f70bd575d6307ed805f63e49f3286d0786dde48`).

The source and return addresses split the 48.68 µs/frame of exact-process
liveness checks into file-service polls (26.01), guarded requests (12.67),
image-channel checks (6.67) and waiting reads (3.33). Preserve the fresh
check at each boundary. Three device-free trials replaced a zero-time
`ppoll` with `poll` on the same two process descriptors. Each saved about
35 ns of thread CPU per call. The native profile did not count calls.
Keep the existing syscall. The distinct lifecycle target is the WM and
bar supervisors' repeated `try_wait` calls (10.00 µs/frame each).
Use the [reaping obligations](../investigations/rug93yha-which-per-pass-obligations-can-move-to-their-own-trigger-without-weakening-custody.md) to check exit
notification, replacement and termination deadlines before changing either
caller. The caller breakdown, fixture and receipts are in the package's
`custody/` directory.

### Window manager and bar exit checks

Both supervisors can use the Session owner's existing wait to observe the
exit of their direct child. In the archived after-offer profile, 12,822
owner passes completed 12,822 waits over 1,200 frame intervals. The
candidate `0db22049e` on `perf/t344-supervisor-exit` adds the child's pidfd to both
wait paths. A quiet result can stand in for one steady reap visit for that
child. A signalled descriptor, a missing observation, shutdown, or a
pending restart or settlement takes the ordinary supervisor path. Guarded
requests still make their own custody checks.

A device-free release fixture timed two live children in a real supervisor
visit on CPU 10. Across 12 balanced pairs, the candidate saved 0.799 µs
of thread CPU per visit with eight other descriptors (95% interval
0.794–0.803) and 0.742 µs with 32 (0.691–0.793). Forcing `pidfd_open`
to fail with `EMFILE` produced five fresh quiet reap calls followed by a
successful reap on exit. Fixture correction `2e91bd673` counts the owned
image ring and control mappings at each protected-process transition.
The corrected fixture passed on both revisions, including replacement.

The frozen patch, benchmark, lifecycle receipts and comparison inputs
are under `~/.local/state/t331/supervisor-ready-x48Ng3l3/`. The native
gate compares Session and combined CPU per frame across six pairs with
the same after-offer peer. All twelve packages passed native argument and
SSH preflight checks. The signed candidate produced the same release binary
as the frozen tree (SHA-256 `2735c087ce1dd924b67fc00084c42e656ac2631ff31a6c90232823baea063c73`).
The per-frame effect awaits the native run.

### December 4 device-free results

Lom candidate `90c92fb` preserves the existing FNV-1a checksum for GPU
readback. When source blocks match byte for byte it derives the next hash
from the previous block and the change in the incoming hash. The 1920×24
panel took 14.65 µs per hash, down from 143.91. In 16 paired runs through
the complete panel service with a software Vulkan adapter, the Lom owner
took 144.30 µs per rendered update, down from 271.78. The paired saving
was 127.48 µs (95% interval 119.18–135.77). The renderer worker's change
was inconclusive. This applies to redraws on which Lom computes the hash.
The qualified CPU panel cadence comparison above disabled checksumming.
The paired receipts and the corrected waiting fixture are in
`~/.local/state/t331/lom-pixels-dm2FsqVX/REPORT.md`.

In the mapped revision-10 control transport, new request bytes can make
the ring ready after Session has armed the socket bell. Servicing those
bytes can leave the bell readable and send the owner around its loop
again. Candidate `8545d5418` consumes that bell in the same turn after
validating the observed connection, generation, interests and descriptor.
A real SDK fixture exercised the upload, frame demand and submission on
the same connection. Across 20 pairs of 224 counted exchanges per arm,
owner visits fell from 5.87 to 4.67 per exchange. The paired owner CPU
saving was 5.84 µs (4.19–7.49). The peer used 3.52 µs more, and the
combined saving of 2.33 µs had an interval from −2.22 to 6.88. The
fixture ends at submission. The host candidate and SDK upstream ring
candidate have separate results. The host runs and exact replay are in
`~/.local/state/t331/morning-owner-p2ecev3J/pairs-base-bell2/`.

Two one-minute observations of the installed Lom sources and one-second
clock produced 60 checked redraws each on one panel. At that rate the checksum
candidate saves about 8 ms of producer CPU per minute. Pixel packing, BGRA
conversion and the ring copy together took another 27–29 µs per redraw.
The historical 1920×24 RADV comparison charged more combined CPU to DMA
even with source reuse. Keep the owned ring for this panel. The observed
redraw rate and size-specific comparisons are in
`~/.local/state/t331/lom-production-rate-L7zm7xi9/REPORT.md` and
`~/.local/state/t331/lom-dma-history-wZr25OYg/REPORT.md`.

Six pairs of KVM guests ran the real Session, authenticated Hagia WM and an
owned-ring bar through virtio KMS. Candidate `0db22049e` reduced the owner
thread's `wait4` calls from 22.71 per presented frame to zero in every pair.
Each run joined 600 generations to kernel presentation completions and counted
the inner 500 intervals. The guest CPU comparison was inconclusive. Killing
the bar on each revision ended its connection epoch, released its endpoint
and negotiated a replacement that presented all 220 frames. In a separate
two-window guest with only an authenticated WM, owner `wait4` fell from
12.03 to 7.83 per completed window frame over six pairs. The WM restarted
and preserved layout on both revisions after a forced exit. These restart
checks establish recovery without identifying which observer first saw exit.
Receipts are in `~/.local/state/t331/morning-owner-p2ecev3J/guest-probes/`,
`guest-restart/verified.json` in that package and
`~/.local/state/t331/supervisor-qemu-claude/RESULT.md`.

The 30 Hz paced panel also tested the host bell change and upstream SDK
notification change `87b06e88`, independently and together. All 32 guests
qualified. Every paired interval for combined process CPU crossed zero,
including the combined change (−108 to +554 µs/frame saving). This guest
establishes frame and transport correctness at the matched 30 Hz test rate;
the fixture's owner-visit reduction has no qualified full-session CPU price.
The full comparison is in `guest-paced/result.json` in the same package.

A release built with Rust profile-guided optimization used two virtual
training workloads, an authenticated panel and two X clients. The control
and profile-use binaries share sources and compiler settings except for
profile use. Two separate workloads measured CPU on held-out runs.

| QEMU workload | Owner control → PGO | Paired owner saving (95% interval) | All Session threads, control → PGO | Paired Session saving (95% interval) |
| --- | ---: | ---: | ---: | ---: |
| 1920×24 owned-ring bar, 30 presentations/s | 1513.28 → 1310.24 | 203.04 (71.66–334.42) | 2565.83 → 2460.14 | 105.70 (−87.96–299.35) |
| One X client, 120×120 damage at 24 Presents/s | 770.24 → 610.46 | 159.78 (49.21–270.34) | 1939.54 → 1816.27 | 123.27 (−71.55–318.09) |

Units are µs per completed presentation. The panel ran 12 pairs with 600
kernel-joined frames in every boot. Owner retired instructions fell 8.1%.
The X workload ran eight pairs with 6,912 verified client-to-retirement
joins per arm. Both owner intervals exclude zero. Whole-process intervals
include zero on both workloads. The two llvmpipe workers used 28.36 µs
more per X Present on average. No hardware price follows from software
rendering. Profile generation and exact replay are under
`~/.local/state/t331/morning-owner-p2ecev3J/{pgo,pgo-panel,pgo-x}/`.

A separate allocator diagnostic counted approximately 886 owner heap
allocations per virtual panel frame. Moving the per-tick plan and replay
tracing spans to debug (`56a90398c`) brought this to 711. Reusing the
validated event vector and final command report (`36fd84f8d`) brought
it to 552. Warnings, request validation and command order remain covered.
With one layer and normal info logging the Engine trip fell from 2.599
to 0.738 µs in 12 paired blocks. An Engine trip and a presented frame
have different denominators. The archived physical profile put five of
887 owner samples in those plan/replay spans. Fixture and profile
breakdowns are in `engine/` and `alloc/` under the same package.

The ordinary release at `97afb33fb` combines the supervisor, owner wait,
ring bell, Engine and linear framebuffer changes. Its eight paired held-out
X runs saved 87.91 µs of whole Session CPU per completed Present (95%
interval 47.53–128.30). The owner saved 82.64 µs (66.86–98.41). All
6,912 client completions per arm joined to the workload and all 40 checks
passed on every boot. This workload uses one 320×240 client updating
120×120 at 24 Hz. The full result is in
`~/.local/state/t331/morning-owner-p2ecev3J/bundle-x/REPORT.md`.

At 30 Hz on a 1920×24 panel with paced producers and virtual virgl KMS,
the shipping Session used 1,327.39 µs per frame, the bundle 1,197.10 and
niri 594.31. The panel pixels matched across all three. The paired Session
saving was 130.29 µs (1.81–258.77) across all six orderings. With the
producer included, the saving was 143.50 µs (13.57–273.43). All 10,800
timed frames completed. Background host load was higher in the shipping
arm. The separate 60 Hz Sophia comparison estimated a 46.06 µs Session
saving (−84.59 to 176.71). The 30 Hz result leaves a 602.79 µs Session
gap to niri on this virtual device. Both compositors used host software
rendering. The timing and pixel receipts are under
`~/.local/state/t331/qemu-niri-ACJyFtBP/virgl/`.

The held-out X and virtual panel results support retaining the bundle for
physical comparison. The native six-pair package is prepared in
`~/.local/state/t331/bundle-FFvJQBNm/`. Its preflight and postflight
fixtures have been exercised. Physical savings still require a run.

The source bundle also ran on a virtual KMS overlay with the real WM and
one 1920×24 owned-ring panel. Twelve paired boots saved 52.86 µs of Session
CPU per frame (95% interval 1.96–103.76) and 56.10 µs of owner CPU
(3.33–108.88). Direct framebuffer reads verified 500 generations per arm.
An independent check matched the whole-output CRC on 1,000 consecutive
vblanks per arm. The guest VKMS driver advertised a render minor for this
test. Receipts are in `~/.local/state/t331/vkms-sustained-G5CzfBiy/`.

Profile-guided optimization on the bundled source used fresh in-guest
training on a 30 Hz authenticated panel and two X clients. On the matched
virgl panel, the same-source wrapper control used 1,067.27 µs/frame and
profile use 792.54. The paired saving was 274.73 (133.82–415.63), with
lower CPU in all six orders. An independent direct comparison against
niri used eight balanced pairs and 9,600 verified presentations.

| Guest CPU per presented frame | Sophia bundle with PGO | niri | Paired gap (95% interval) |
| --- | ---: | ---: | ---: |
| Compositor, all threads | 762.49 | 496.18 | 266.31 (225.40–307.21) |
| Main thread | 536.25 | 494.28 | 41.97 (20.90–63.04) |
| Producer | 204.95 | 75.56 | 129.39 (115.32–143.46) |
| Compositor and producer | 967.44 | 571.74 | 395.69 (365.36–426.03) |

All values are µs/frame. Other compositor threads account for 224.34 µs of
the mean process gap. Both stacks used an emulated display and host software
rendering. The profile-use binary rebuilt byte-for-byte from the archived
raw profiles. The direct clocks, pixel checks and independent PGO comparison
are in `~/.local/state/t331/qemu-niri-ACJyFtBP/virgl/scheduled/{pgo-niri,pgo-triad}/`.
The shipping-versus-PGO native package is
`~/.local/state/t331/pgo-native-Wk4YAh7l/`. Its input hashes, twelve Session
argument parses and postflight accept/refuse controls have been replayed.

The same-source profile-use comparison on the sustained virtual overlay
saved 201.72 µs/frame across twelve pairs (95% interval 185.14–218.31).
Whole Session CPU fell from 790.33 to 588.61, owner CPU from 712.53
to 513.84, and producer CPU was 187.00 and 187.91 respectively. Every
measured interval spanned exactly two vblanks. The framebuffer and CRC
checks above passed on each arm. On the held-out 24 Hz X client, the
direct comparison from shipping to the trained bundle saved 253.24
µs/completion (36.63–469.86) across six balanced blocks and 5,184 joined
presentations per arm. The X comparison isolating profile use on the
same source gave 119.91 µs/completion (−132.15 to 371.96). See
`vkms-sustained-G5CzfBiy/pgo-paired.json` and
`morning-owner-p2ecev3J/bundle-pgo-x/summary.json` under the t331 receipts.

The paired niri comparison puts most of the remaining virtual fallback
gap on workers. In separate thread-clock boots Sophia’s renderer used
188.93 µs/frame, owned-image validation 48.31 and the two display/config
monitors together 22.84. These clocks came from different boots than
the eight-pair process comparison. The frozen shipping hardware profile
instead put 591.53 of 638.21 µs/frame on the Session owner. The previous
physical price remains Sophia 635.27 versus niri 345.62 excluding producers.

The build recipe in `tools/build_session_pgo.sh` reproduced a profile-use
saving on a separately rebuilt binary. On an instrumented 30 Hz guest
panel, six balanced three-arm blocks gave 2,325.38 µs/frame ordinary,
2,116.05 after training on the panel and X, and 2,125.47 after adding a
real Lom/Hagia desktop training session. Both training recipes saved
CPU against the ordinary build. The direct difference between them was
unresolved (−9.42 µs/frame saving, interval −138.91 to 120.08). Use the
simpler panel and X training recipe for the next comparison. The commands,
accepted raw profiles and release hashes are in `portable-pgo/` under
the morning package.

A direct shipping-to-trained run on the sustained overlay measured
863.46 versus 584.03 µs/frame, a paired saving of 279.43 (240.16–318.69).
The owner saved 273.79 (235.38–312.21); combined with its producer,
the Session saved 290.80 (241.96–339.64). All twelve pairs favored the
trained Session and all 6,000 kernel-confirmed intervals per arm spanned
two vblanks. This prices shipping `a3533ba1` against the frozen
`57e78535` executable in the prepared hardware package. It is independent
of the same-source price and cannot be added to it.

On the quiet Lom/Hagia desktop, eight held-out paired 60-second windows
on the same source put Session at 12.083 ms CPU/s ordinary and 7.775
with profile use, saving 4.308 (2.422–6.195). The owner saved 4.045
(2.573–5.517). Both arms showed 480 clock redraws, all tested workspace
pixels matched, and each arm completed sixteen workspace transitions.
CPU per wall second includes the time between visible updates. See
`morning-owner-p2ecev3J/lom-clock-pgo/REPORT.md`.

Two independent changes removed idle helper wakeups. The inotify watcher
at `2810c5513` went from 39.88 scheduler visits/s to zero. The DRM udev
monitor at `046da393e` went from 19.94/s to zero; a one-head unplug and
return passed on both binaries. An all-heads loss also reached the clean
runtime availability wait and recovered. The QEMU verifier had only
recognized the refused-rebuild form of this receipt. Commit `1bf7e4698`
recognizes both and replayed all four preserved serial logs. With both
changes in the trained cumulative build, the formerly polling helper
threads saved 19.30 µs/frame (17.03–21.57) on virgl across eight pairs.
All-thread savings for that additional source bundle were unresolved
there. Niri handles some graphics work on its main thread, so compare
whole-process CPU when estimating the gap. See
`qemu-niri-ACJyFtBP/virgl/scheduled/trained-source-compare/RESULT.md`.

At 60 Hz the physical comparison's panel executable and workload
configuration drove the sustained virtual overlay for 2,120 generations
per boot. Five pairs passed the original workload and renderer criteria.
Whole Session CPU was 826.52 µs/frame shipping and 577.23 trained, saving
249.30 (148.07–350.53). The owner saved 242.27 (146.06–338.47). Including
the producer, the saving was 252.49 (122.58–382.41). One shipping boot
in the sixth pair reported a startup renderer soft stall. Counting all
six pairs gave 852.14 and 590.07. All 12,720 generations per arm were
displayed. Of 12,000 scored intervals on trained Sophia, one took an extra
vblank. Separate full-output CRC diagnostics matched 500 of 500 expected
samples in each arm. The guest driver, display and launch environment
differ from the installed desktop. See `native-workload-vkms/REPORT.md`
under the morning evidence directory.

In the independent 60 Hz virtual fallback comparison, five fully
hardware-timestamped three-arm blocks measured 939.75 µs/presentation
shipping, 662.46 trained and 579.94 for niri. Trained Sophia's excess
was 82.52, with a paired interval of −31.76 to 196.80. In a sixth block
niri switched to software timestamps for 598 of 600 presentations.
All-six means were 968.22, 673.75 and 595.89. All 309 eligible pixel
reads matched across the three arms. One trained frame took 41.15 ms.
See `qemu-niri-ACJyFtBP/virgl/scheduled/physical-rate-60/RESULT.md`.

Paired KVM hardware-counter reads on the owner help explain the
same-source compiler gain. Across six boots per arm it retired 1.409
million instructions per frame ordinary and 1.280 million trained,
saving 129,381 (63,478–195,285). Branch misses fell from 33,405 to
22,936 per frame. The four grouped counters ran for the full measured
window. See `morning-owner-p2ecev3J/pgo-counters/REPORT.md`.

The maintained QEMU CPU workload can export a Session training profile.
The stock two-client X workload completed all 720 presentations when
collecting the profile and again when consuming it. The host verifies
the workload result and the guest file digest before publishing. The
recipe is in `docs/validation.md`. Training twelve crates and adding a
sustained overlay workload did not improve the six-crate package in an
eight-block virtual comparison. The direct matched-source estimate was
−1.04 µs/frame saved (−82.18 to 80.11). Keep the original trained binary
for the physical gate.

### The managed 60 Hz panel and compiler training

Eight balanced four-arm blocks ran the shipping Session, the frozen
trained candidate, the later trained source bundle, and that bundle
with the null-console change and a fresh profile. The guest verified the
peer, Hagia, Factotum, PAM helper, peer workload JSON and core policy
against their native-package hashes. Session and its peers wrote to actual
null devices and kept the managed recorder. Every boot retained its
8,646 records and joined all 2,120 generations to kernel timestamps.
All 64,000 measured intervals met the 60 Hz deadline.

| Executable | Session µs/frame | Owner µs/frame | Producer µs/frame |
| --- | ---: | ---: | ---: |
| Shipping `a3533ba1` | 928.63 | 773.48 | 165.64 |
| Frozen package `57e78535` | 647.63 | 507.32 | 162.19 |
| Cumulative `b6599f6b` | 631.96 | 497.83 | 161.74 |
| Cumulative plus retrained null-console change `6cd26591` | 606.76 | 473.05 | 157.90 |

The package saved 281.00 µs/frame against shipping (paired 95% interval
196.14 to 365.86), with 266.16 on the owner. Including the producer
gave a 284.46 saving (186.63 to 382.28). The incremental null-console
comparison gave 25.20 (−117.19 to 167.59). Its difference from the frozen
candidate also spanned zero. Keep `57e78535` as the physical comparison.
The virtual guest used VKMS and its own output configuration. See
`morning-owner-p2ecev3J/managed-package/REPORT.md`.

In a separate eight-block comparison on one source and compiler path,
adding authenticated panel execution to X training cut 60 Hz panel CPU
from 612.17 to 491.15 µs/frame, saving 121.02 (88.05 to 153.99).
The ordinary release used 632.93 and training on CLI help alone used
742.50. Removing X from the combined training gave no supported gain
on either panel or a held-out X client. The maintained trainer
`7471715a2` now runs both workloads in one instrumented image. It
checked 360 presented panel outcomes and 720 X completions, merged
the profiles, and booted the resulting release for 720 X completions.
See `morning-owner-p2ecev3J/training-ablation/REPORT.md` and
`morning-owner-p2ecev3J/maintained-panel/REPORT.md`.

A separate ring census found a timing limit on ACK batching. After 972
waking ACK replies the next event read still had no bytes at the
requested journal offset in the same visit. Later service published the
event. SDK batching reduced producer publications from 15.73 to 12.90
per frame with an unresolved owner saving of 0.60 (−28.82 to 30.02).
The idle-card source change removed 6.81 empty DRM reads per frame. Its
trained managed-panel price of 6.18 (−34.41 to 46.77) also remains
unresolved. Both changes remain separate from the physical package.
See `qemu-niri-ACJyFtBP/virgl/scheduled/doorbell-census/RESULT.md` and
`morning-owner-p2ecev3J/idle-card-trained/REPORT.md`.

### Build-only comparison on current master

The maintained trainer also reduced CPU without merging a runtime
branch. On the same production sources as the shipping reference,
ordinary release `fb9f0ac7` used 782.06 and trained release `49375999`
used 627.62 µs/frame. The paired saving was 154.43 (124.37 to 184.50),
or 19.7%. Owner CPU fell by 150.26 (120.76 to 179.75). All six managed
60 Hz pairs favored training, all 25,440 panel generations joined to a
kernel presentation, and every measured refresh met its deadline.
These absolute times come from a separate cohort from the runtime-plus-
training comparison. The savings cannot be added or subtracted to
estimate individual source changes. See
`morning-owner-p2ecev3J/master-pgo/REPORT.md`.

A subsequent head-to-head comparison used both trained executables in the
same managed 60 Hz guest. Trained master (`49375999`) used 636.36 Session
µs/frame and the frozen bundle (`57e78535`) used 595.10. The bundle saved
41.26 (95% interval 6.99 to 75.53) across six paired blocks, five in its
favor. The owner accounted for 40.27 of that saving. Session plus producer
saved 45.84 (1.10 to 90.58). Both arms retained all 51,876 journal records,
joined 12,720 generations to kernel presentations and missed zero measured
refreshes. Each release used its own training profile, so this prices the
two deliverable binaries together with their training. Keep the frozen
bundle in the physical comparison against shipping. See
`trained-builds-8cpSBqhO/REPORT.md`.

The final idle-card follow-up `e4e7ed9c8` removed the singleton wait
allocation on the normal owner path and both allocations on the fair
service path. Three repetitions of 1,000 real polls found zero
allocations on both paths. Its managed guest presented all 2,120
generations. A separate pixel guest matched all 500 full-output CRCs
and directly verified 59 distinct generations. The CPU cost of the
follow-up remains open. See `inline-card-wait-86IpvnAn/REPORT.md`
and `morning-owner-p2ecev3J/inline-card/REPORT.md`.

The managed recorder runs on a separate Session thread. A per-thread
census placed it near 100 µs/frame. Of 482 independent samples on the
trained binary, 313 passed through appending an event and 114 through
the private directory lock. Processing at most four immediately
available records under one lock reduced lock calls from 4.03 to 2.85
per frame while retaining all writes, private file checks and 2,120
presentations per boot. The first six pairs suggested a whole-Session
saving of 59.98 (6.80 to 113.15). A second six-pair test, with the
separate thread sampler removed and all arm orders reversed, measured
732.82 versus 735.67, saving −2.85 (−14.93 to 9.23). Owner CPU
increased by 11.83 (3.72 to 19.93) on the second test. Leave this
source off the deployment path. Both receipts and the priority and
FIFO checks are in `morning-owner-p2ecev3J/record-lock/REPORT.md` and
`morning-owner-p2ecev3J/record-lock-confirm/REPORT.md`.

### December 4 physical result for the trained runtime bundle

Six paired blocks on HDMI-A-2 at 1920×1080 and 60 Hz measured the shipping
release (`a3533ba1`) and the trained bundle (`57e78535`). Each arm supplied
2,000 measured frame intervals after warmup. All six pairs favored the bundle
on both Session and combined CPU.

| Mean CPU, µs/frame | Shipping | Trained bundle | Saving (paired 95% interval) |
| --- | ---: | ---: | ---: |
| Session | 644.47 | 496.54 | 147.92 (133.71 to 162.13) |
| Producer | 173.51 | 177.53 | −4.02 (−7.77 to −0.27) |
| Combined | 817.98 | 674.08 | 143.90 (132.08 to 155.73) |

Mean fill-to-peer-terminal p99 fell 6.33 µs. The first attempt at the
last shipping arm had one late CPU-sampler slot. Its 2,000 display intervals
remained between 16,666 and 16,668 µs. Only that arm was repeated on the
same boot, with the original executable, workload and acceptance criteria.
Replaying all twelve accepted captures reproduced the archived rows and
the passing verdict. The other eleven runs and the rejected control are in
`pgo-retry-foXc575H`. The final control and comparison are in
`pgo-last-xtl4d3Dz` under `~/.local/state/t331/`.

### Metadata broker exit discovery

Candidate `eea2c8805` on `perf/t344-broker-exit` retains a pidfd for
the supervisor's unreaped direct child, the bubblewrap wrapper. Both
ordinary owner waits include it. At the next broker visit, the file
service samples the pidfd, its own wake and the admitted 9P socket in
one zero-time poll. A quiet child allows the normal file-service turn
to consume that fresh observation. A signalled child, interrupted poll,
unavailable pidfd or unavailable socket subscription takes the existing
supervisor path before dispatch. Startup, explicit shutdown and the
child's termination deadline remain with the supervisor.

The device-hidden tests covered simultaneous socket and guard readiness,
protected metadata routing, the wrapper's exit wake and reap, and the
fallback without a registered pidfd. The full device-hidden workspace
check passed. A separate Linux check observed an exited, unreaped child
before opening its pidfd and confirmed that a replacement child had
independent readiness. A release-build diagnostic used
one protected broker and alternated the guarded and fallback paths.
Each of twelve pairs ran 40,000 idle visits per arm after warm-up.
Each visit included a zero-time owner wait, with the extra pidfd in the
candidate arm. Owner-thread CPU averaged 1.227 µs per fallback visit
and 0.937 µs per candidate visit. All pairs favored the candidate.
The paired saving was 0.290 µs/visit (95% interval 0.276 to 0.304).
This loop prices idle visits and does not measure desktop CPU/frame.
Retain the candidate for a larger Session comparison. A standalone
native timing run is unnecessary for this change. Evidence and the
disposable benchmark are in `~/.local/state/t331/broker-exit-yYo0QUyh/`.

## Current resumption, scanout worker plane exports

**November 29, native panel.** Publishing the accepted status with its
owned-slot release saved 43.48 µs/frame across Session and producer
(932.67 to 889.20). This is the eight-run changing-panel comparison.
The [production review](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#production-review-november-29)
covers publication order, retention, input and presentation timing.

**Initial export measurement.** On November 27, pe-01 recorded exactly one
successful single-plane export on each of 2,000 counted panel frames. No
additional batch fell between held offers. The batch averaged 2.741 µs of
worker CPU per frame. Subtracting the adjacent empty clock pair (0.948 µs)
gives an estimated 1.793 µs/frame for export. FD closure and framebuffer
registration fall outside that interval.

An independent recount matched the raw worker and peer records. Three of 167
render-worker samples in the interior profile showed the composed export call
through `drmPrimeHandleToFD`. Completion gaps were 16,666–16,668 µs at 60 Hz.
The run recorded 2,119 predecessor releases and zero late sampler slots.
Postflight passed and tty4 was restored. The report and recount are under
`~/.local/state/sophia-prime-export-result-01/`.

Signed candidate `682f9b897` on `cpu/t344-worker-plane-export` omits export
only for a worker-owned composed front buffer on the same KMS file. Both
private and shared production workers select this path. Capture, Inline,
validation and generic worker construction retain eager export. The signed
control is `a81cf2f45`. The device-hidden native-feature release suite passed
1,414 tests and skipped 44 ignored tests.

The px-01 control completed 2,120 generations and restored tty4. The CRC
collector failed before sampling because it read the wrong field in the
executable receipt. The candidate and timing arms did not run. The replacement
collector checks both executable paths against their arm requests before VT
takeover. Device-hidden preflight exercises that same lookup.

The px-02 control completed 2,120 generations, passed offline postflight
and restored tty4. Its collector rejected a CRC record before saving the
bytes. Linux 6.18.62 returns a newline and a terminating NUL in each numbered
CRC record. The old parser rejected that format. A device-hidden replay using
the kernel formatter reproduced the error. The corrected parser decoded all
256 synthetic records and the comparison caught a single altered CRC.

In px-03 the collector saved 1,738 CRCs and restored its source. The control
host twice received EBUSY when libseat opened card1. The peer never started
measured work. The watchdog recovered tty4 and the candidate never ran. The
collector could open the primary node before the host acquired DRM master.
The px-04 collector waits for the bound host to hold the kernel's current
master file on card1 before opening its own descriptor, then rechecks ownership.

**Park the worker-only candidate.** Both px-04 arms completed 2,120 frames,
passed arm postflight and restored tty4. In generations 601–856, all 256
paired logical scene checksums agreed. The CRCs matched on 120 revisions
and differed on 136. An independent recount found an exact microsecond UST
match and consecutive CRTC sequences throughout both windows. Even the
ordinary build produced identical CRCs on 34 of 255 adjacent shade changes.
The candidate produced 49. This fails the displayed-pixel gate and leaves
the effect of PRIME omission unresolved. Production keeps eager export.

Leave pc-04 unstarted. Calibrate the control with known shades held across
multiple refreshes, then establish same-revision repeatability at 60 Hz
before another candidate comparison. The results and replay are under
`~/.local/state/sophia-worker-plane-export-result-04/`.

The px-04 replay accounted for all 136 mismatches with either the current or
preceding shade in each arm. It inferred the shade table from those same
captures. A held shade gives an independent reference. The replay and raw
counts are under `~/.local/state/sophia-px-04-second-look-01/`.

The control-only package `~/.local/state/t331/ch-01/changing/` passed
preflight on crunch. It pairs the ordinary px-04 host `a81cf2f45` with the
diagnostic peer `8371db6`. The peer pauses 85 ms after presentations
255–383. The collector measures actual refresh intervals. It takes each
steady reference from the fourth refresh (flip +3) through the end of the
hold and records the preceding refresh, flip, flip +1 and flip +2 for all
128 transitions. Preparation receipts are under
`~/.local/state/sophia-crc-held-01/`.

In ch-01 the peer reported all 2,120 presentations and 2,119 predecessor
releases. Its 129 held terminal-event intervals had a median of 100.001 ms.
The runner hit `ESRCH` while enumerating a process task directory before it
published the host binding. The collector consequently timed out. No CRCs
were saved. The seat and tty4 were restored.

A regression test reproduced the same error using a reaped child’s task
directory. Diagnostic runner `ff8993c` treats that directory as vanished
while retaining the required host and peer identity checks. The single-use
`~/.local/state/t331/ch-02/changing/` package passed preflight with the same
host, peer and CRC collector. The ch-01 recount, runner tests and retry
receipts are under `~/.local/state/sophia-crc-held-02/`.

**The held-shade control passed on HDMI-A-2.** All 128 transitions held for
six refreshes. At the flip, every CRC matched the preceding shade. At +1,
68 matched the new shade, 57 the preceding shade and three had unequal
channels. At +2, all 128 matched the new shade. The independently measured
steady table assigns `0xdcbf` to shade 0 and `0xb967` to shade 1. This
corrects the phase inferred in the earlier px-04 replay. Across generations
200–1699 every equal-channel px-04 CRC matched the shade one or two
generations before the recorded flip. The other samples had unequal channels
(13 control, 10 candidate). Panel latency and PRIME export effects remain
unresolved.

In the 256-generation cadence window after the holds, ch-02 and the original
px-04 control agreed on 119 CRCs, compared with 120 between the original
control and candidate. Calibration results, replay and repeat preparation
are under `~/.local/state/sophia-crc-calibration-result-01/`.

**End the cadence repeats.** In cr-01 the ordinary host and peer ran from
startup. The 2,120 presentations and seat cleanup passed. Across generations
601–856 the two ordinary runs agreed on all 256 queued scene checksums and
on 130 same-generation CRCs. Adjacent revisions shared a CRC 34 times in
px-04 and 56 times in cr-01. The repeat contained 178 CRCs matching the
preceding shade, 77 matching the shade two generations earlier, and one with
unequal channels at generation 724. Exact kernel timestamp joins and
consecutive sequences reproduced the package result.

The unchanged control fails the original displayed-pixel criterion. Leave
B2 parked and pc-04 unstarted. Reopening B2 requires a pixel comparison that
can distinguish candidate effects from this control variation. Physical
presentation latency remains unresolved. The independent recount and paired
values are under `~/.local/state/sophia-crc-repeat-result-01/`.

**Framebuffer registration on the changing panel, 2026-11-27.** Park B1.
In fb-01 the instrumented host registered a framebuffer with modifiers and
removed a framebuffer on each of 2,000 counted 60 Hz presentations. Three
single-plane dma-buf backing objects on the same DRM file accounted for 667,
667 and 666 registrations. Every retirement matched a live registration.
Both arms passed postflight and restored VT4.

Registration took 3.71 µs and removal 2.63 µs of calling-thread CPU per
frame after subtracting the empty clock brackets. A concurrent cold build
overlapped the first 22 seconds of the instrumented window. The last 520
intervals started after the build stopped and averaged 5.90 µs combined.
Ordinary Sophia used 601.63–602.10 µs per completed frame in its earlier,
uncontended window. The measured operations therefore account for roughly
1% of that CPU budget. Buffer recurrence alone gives little reason to add
a cache with its own KMS lifetime and invalidation rules. The diagnostics
measured operation cost only. No cache candidate was run.

The release baseline was `5a26720ae`; diagnostic commit `61e762943` is on
`diag/fb-cost`. Raw logs, postflights, process CPU bounds and the
post-build recount are in `~/.local/state/t331/fb-01/`
(`measurement.json`, `recount-fb.json`, `results.sha256`).

**Matched owner profiles, November 27.** On the changing 1920×24 panel at
60 Hz, the pre-t346 Sophia control used 640–685 µs per completed frame
across Session and client. The fresh niri control used 290–330. The
compositor ranges were 570–595 and 270–290 respectively. Each stack
completed 2,000 measured intervals on the same iGPU and output.

Across 1,501 profiled intervals per stack, Sophia's owner averaged 419 µs
per frame and niri's main thread averaged 267. Other compositor threads
accounted for another 165 and 27 respectively. On Sophia, component service
appeared on stacks accounting for 180 µs per frame. Transport polling
accounted for 92 and panel content service for 83 within that path, with
32 common to both. One-shot composition accounted for 93 on the other
Session threads. These inclusive costs identify where to measure how often
each visit or draw advances a frame. They do not price removable work.

Both stack-specific postflights and VT cleanups passed. The interrupted
niri attempt and successful Sophia control are in `~/.local/state/t331/sn-01/`.
The completed comparison and offline recounted stacks are under
`~/.local/state/t331/sn-02/` in `FINDINGS.md`, `comparison-qualified.json`
and `attribution.json`. The comparison used one ordinary and one profiled
run per stack, with different client protocols and completion feedback.

**Session owner visit investigation.** An offline recount of the 628
sn-02 owner samples assigned each stack to its nearest recognized caller.
It estimated 141 µs/frame for native service, 75 for component transport,
51 for supervision and custody, 35 for component content, 15 for other
component work and 12 for wait preparation. The remaining 89 µs/frame
covers other or unresolved stacks. These estimates account for 419 µs/frame
in total. They cannot distinguish useful visits from avoidable visits.

Package `~/.local/state/t331/ov-01/` holds the replay and a four-arm
native comparison for the 1920×24 CPU panel at 60 Hz. Signed baseline
`249d1839b` runs first and last. Diagnostic `d02060bf4` on
`diag/owner-visit-outcomes` runs in the middle. It records exclusive owner
thread CPU by service, component slot, wake cause and observed outcome.
Device-hidden fixtures exercised peer disconnect, a late packet, real frame
credit and settlement. The offline reducer rejected incomplete, duplicate
and overflowing captures. Both releases and four preflights passed.
All four native arms subsequently passed postflight and cleared VT4. Each
arm sustained 16,666–16,668 µs between completions and four owner passes per
frame. Each of those passes carried an observed outcome in both diagnostic
arms. Per frame the owner visited native service eight times, the component
service four times, image receive seven times (all empty) and authentication
poll fourteen times. One native call recorded a scanout submit. The other
seven together cost 76.48 and 76.82 instrumented µs/frame and may include
required progress. All four arms consumed every reported native readiness
event in the steady counter window.

The diagnostic added 117–119 µs/frame of Session process CPU in the paired
runs. Before changing scheduling, distinguish the lifecycle and authority
native calls using counters for work consumed and state changes between
them. Comparisons of small visit costs need lighter probes. The original
reducer stopped on a sparse wait-cause field. The offline replay handles
zero-count buckets and reconciles their sum against total waits in every
arm. See `ov-01/FINDINGS.md`, `replay_visits.py`, `visits.json` and
`result-hashes.sha256` under the evidence directory above.

**Native service call sites.** The follow-up in `~/.local/state/t331/nv-01/`
uses the same signed control as ov-01 and diagnostic `1bc4c3e0c`
on `diag/native-service-sites`. It counts lifecycle and authority calls
separately, including waits and changes in pending queues, head state and
device counters between successive calls. Decoded DRM callbacks, accepted
completions, retirement polls, KMS submissions and client retirements have
separate counters. The diagnostic takes no per-call clock readings.
An unchanged snapshot can miss a transition between reads and cannot
establish whether housekeeping was necessary.

Two device-hidden Rust tests passed, including all 64 call-boundary
combinations. The reducer replayed the emitted counters and rejected
malformed data. All four native argument and launcher preflights passed.
All four native arms passed postflight and restored VT4. At 60 Hz both
diagnostic arms counted 14,400 native calls over 1,800 completed frames.
Per frame, lifecycle made two quiet calls, one retirement poll and one tick.
The tick followed an observed change in queue and head state between calls.
Authority ran four times after an owner wait and accounted for all KMS
submissions and accepted completions. Every native wake preceded an
authority call with measured work. Omitting lifecycle would also omit a
frame service attempt. The instrumented Session process used 8.02–8.86 and 4.83–5.56 µs/frame above the paired controls.
D2 logged one late CPU sampler slot across the run. Hardware gaps stayed
within 16,666–16,668 µs on all arms.

The next bounded candidate is the duplicate native output service request
constructed for reducer initialization and first effect selection. Keep
both service sites, stable output validation and fresh readiness after each
effect. First verify the worker-ready race at the initial observation.
The earlier sn-02 profile put all named request-builder invocations together
at 8 samples (5.34 µs/frame inclusive). Savings remain unmeasured. Raw
receipts and the independent recount are in `~/.local/state/t331/nv-01/`
under `FINDINGS.md`, `verify_results.py` and `result-hashes.sha256`.

**First service observation.** Candidate `89cc63375` on
`perf/native-service-first-observation` uses the initial request for reducer
initialization and first effect selection. It refreshes the request after
every effect. A device-hidden regression test delivered a real worker-channel
reply between initialization and selection. The owner still observed the
outstanding request, selected its frame, and consumed the matching lease.
The backend suite passed 423 tests with one hardware-only test ignored.
The frame-service and allocation suites passed all 12 tests.

All eight rq-01 arms passed postflight on the changing 1920×24 panel at
60 Hz. Each recorded four owner passes per frame, 2,119 predecessor
releases, zero late sampler slots and a clean VT4 return. Pairs 1–4 gave
candidate-minus-control Session CPU deltas of +0.55 to +1.18, +11.61 to
+12.42, −16.10 to −15.32 and −9.99 to −9.12 µs/frame. Only the last two
pairs reduced both Session and combined CPU. Control midpoints alone
spanned 14.64 µs/frame for Session. The first-observation candidate is
parked on its signed branch after missing the predeclared repeatability
gate. The per-pair bounds, independent recount and capture hashes are in
`~/.local/state/t331/rq-01/` under `FINDINGS.md`, `recount.log` and
`result-hashes.sha256`.

### Cumulative CPU candidates, November 27

Bundle 1 is five signed production changes and the worker-arrival regression
on `perf/t344-small-wins` (tip `7edd13593`). Compare the entire stack
with `baba3cf5f` on the changing CPU panel. The receipts, pins, workload,
test logs, and full list of surviving CPU/performance branches are under
`~/.local/state/t331/bundle-01/`. The original comparisons price different
operations on different baselines; their reported deltas cannot be summed.

The final signed stack passed the device-hidden repository gate, the
423-test release backend suite, the software-GL pixel readback and the
9,461-case modifier comparison. In the first native attempt, control
`c1` passed postflight. During candidate `p1`, the observer found PID 317
listed under PID 32717 while its procfs stat reported parent 0. Process
binding stopped before CPU sampling. Both sessions logged clean shutdown
and VT4 was restored. The cause of the conflicting readings is open.
The attempt yielded zero complete pairs. Its receipts are hashed in
`bundle-01/attempt-hashes.sha256`.

All eight captures in `~/.local/state/t331/bundle-02/` passed postflight.
The pinned reducer reproduced `result.json` exactly and the independent
raw recount and hash checks passed. Candidate minus adjacent control
in CPU µs/frame, with bounds from process-clock endpoints:

| Pair | Session | Session + client |
| --- | ---: | ---: |
| 1 | −10.03 to −9.25 | −12.22 to −11.27 |
| 2 | −9.52 to −8.72 | −12.29 to −11.32 |
| 3 | −27.90 to −27.12 | −21.97 to −21.02 |
| 4 | +8.85 to +9.70 | +19.89 to +20.89 |

Across the four pairs the mean midpoint fell 9.25 µs/frame for Session
(1.59%) and 6.16 for Session + client (0.92%). The fourth control had
the lowest combined midpoint at 639.8 µs/frame, and the four controls
spanned 42.5 µs/frame. The sign reversal leaves the aggregate effect
inconclusive under the prespecified rule. Keep the signed stack unmerged.

Cadence, wake distribution, release and VT checks passed. Peer
offer-to-Presented p99 ranged from 16,687 to 16,697 µs. The fourth
candidate recorded one whole-run late slot. Every arm logged 2,120
owned-ring preparations, two CPU rasters, one raster reuse, three full
compositions and 2,123 partial compositions. These totals agree across
arms. They do not count the individual patched branches.

One native counting pass completed in `~/.local/state/t331/bundle-count-01/`.
Diagnostic `cf9fdc1c2` adds eleven process-wide counters to the signed
candidate. It records texture storage reuse and allocation, singleton polls
with and without a callback, ready and refused owned-ring returns, the
three modifier reduction sites, and initial and follow-up observations.
Snapshots at publication of Presented generations 120 and 2,120 delimit
2,000 intervals. A third snapshot at clean shutdown separates later work.
Worker increments can overlap the owner reading the counters.

The device-hidden release build, software-GL pixel and counter checks,
the ready and refused owned-ring counter checks, 423 backend tests,
reducer replay and five negative controls passed. The
profile, client, arguments and external artifact pins matched bundle-02.
The independent recount joined all 2,120 kernel-backed presentations with
the client terminal events and Session publications and reproduced all eleven
counter differences. Postflight passed with 2,119 predecessor releases, zero
whole-run late slots and VT4 restored.

| Changed operation | Calls in the 2,000-interval window | Mean calls per frame |
| --- | ---: | ---: |
| Reuse the initial service observation | 16,000 | 8 |
| Return early from settled owned-ring setup | 16,000 ready, 0 refused | 8 |
| Avoid callback storage on an empty singleton poll | 4,000 empty, 2,000 ready | 2 empty |
| Skip both wrap parameter writes on a texture reupload | 2,000 reuses, 0 allocations | 1 reuse |
| Reduce modifiers at the one-shot render site | 2,000 composition, 0 DMA-BUF, 0 pixel-buffer | 1 composition |

All five changes had an opportunity to save work on this panel. The owner
also made 8,000 follow-up observations after effects. The count cannot
establish a safe way to skip any of those or whether the eight initial
observations and eight ready returns occurred on the same visits.

Select initial-observation reuse and the settled-ring return together for
the next uninstrumented comparison against `baba3cf5f`. Both ran eight
times per frame and have independent CPU evidence. The earlier `sn-02`
profile attributed 5.34 µs/frame inclusive to all request-builder calls.
The `hp-01` profile located six owner samples in copies within owned-ring
setup. Neither figure prices the removable work. Keep the same workload
and paired CPU and behavior criteria as bundle-02. The five-patch stack
stays unmerged. The raw results and verification are in `counts.json`
and `recount.py` under the counting package.

The uninstrumented pair ran on `perf/t344-owner-pair` at
`4d35f3234`, based on control `baba3cf5f`. Its two production files and
two test files match their counterparts on the five-patch candidate.
Both terminal owned-ring release tests, 423 backend release tests and
the device-hidden repository gate passed. The eight launcher preflights
passed, and the read-only replay reproduced the previous campaign's
decision and raw receipt hashes. All eight native captures in
`~/.local/state/t331/owner-pair-01/` passed. The read-only replay and
independent raw recount reproduced the launch result and verified its hashes.

| Adjacent pair | Session change, µs/frame | Session + client change, µs/frame |
| --- | ---: | ---: |
| 1 | +16.20 to +16.85 | +16.20 to +16.96 |
| 2 | −10.08 to −9.18 | −12.30 to −11.22 |
| 3 | −5.34 to −4.57 | −1.99 to −1.08 |
| 4 | −3.27 to −2.48 | +0.30 to +1.28 |

Only pairs 2 and 3 improved on both measures. The mean midpoint change
was −0.23 µs/frame for Session and +1.02 for Session + client. Control
midpoints spanned 15.57 and 17.61 µs/frame respectively. Every arm had
zero late slots, 2,119 predecessor releases and clean VT restoration.
Cadence and wake checks passed. Peer offer-to-Presented p99 ranged from
16,688 to 16,696 µs. Close this comparison and park the candidate unmerged.

In the interior sampling windows, each of the eight arms averaged four
owner passes and four waits per hardware frame. Wire, fd, native and
ring-service wake causes each accounted for one wait per frame. Those
aggregate records leave open which pass produced a retirement, render
or submit effect. The next diagnostic should associate wake cause, service
visits and effects on the same owner pass, including passes with zero effects.

The four-arm wake diagnostic completed in `~/.local/state/t331/we-01/`.
Signed `2683aead8` on `diag/t344-wake-effects` extends the native-site
counters on master `0834018ce`. The control binary at `baba3cf5f` has
the same production sources as that master revision. The owner buffers
pass starts, wait returns with their joint cause bits, and native effects
in execution order. The next lifecycle visit inherits the actual preceding
wait, including when it occurred in the previous pass. Shutdown emits
the trace. Overflow or incomplete output invalidates the diagnostic.

Three device-hidden site and writer tests, cross-pass replay of the Rust
output, the worker-reply regression and the four launcher preflights
passed. Both reducers reproduced the archived native results from raw
inputs. All four arms joined 2,120 presentations, recorded 2,119 predecessor
releases and zero late slots, and restored VT4. Both diagnostic windows
covered 1,800 hardware intervals and gave identical counts and pass sequences.

| Wake | Authority immediately after wait | Lifecycle on the following pass |
| --- | --- | --- |
| Wire | Quiet | Quiet |
| Descriptor (fd) | Quiet | One pending-frame attempt and tick |
| Ring with service wait | One poll, one pending-frame attempt and tick, one KMS submission | One retirement poll |
| Native | One retirement poll and one accepted callback | Quiet |

Each cell occurred once per completed frame on average. Quiet means unchanged
sampled state and an empty native service report. Of 7,199 complete owner
passes in each arm, 3,599 had no measured native outcome. The Session CPU
difference from the paired control was +17.68 to +18.43 µs/frame in D1 and
−1.67 to −0.85 in D2. These process-wide deltas cannot price an empty visit.

Close this owner experiment with no production change. A wake describes the
end of a wait. It cannot establish that the DRM queue remains empty until
the next service site. Both sites also perform image and layout cleanup and
check stall recovery; the trace has no independent work-ready predicate for
those duties. In particular the first visit after an fd wake and the next
lifecycle visit have different outcomes on every measured frame.

The renderer follow-up began with an offline split of the original sn-02
profile. Across 1,501 intervals, the cached CPU-layer path had 41 samples
under the GL texture subimage upload (27.34 inclusive CPU µs/frame) and
20 under drawing the bound texture (13.34). The two sum to the original
40.68 µs/frame. Start the renderer investigation with steady texture
upload on the changing panel. Its required pixels and time inside the GL
implementation still have to be distinguished from avoidable CPU cost.
Raw wake results and the reproducible profile split are in
`we-01/wake-effects.json` and `we-01/profile-split.json`.

The offscreen upload comparison in `~/.local/state/t331/up-01/` used
the release cached draw from `92f820e4e` on crunch's Radeon iGPU.
It varied the BGRA subimage transfer type on little-endian input between
the current unsigned bytes and reversed packed 32-bit pixels. Both
passed full-panel texture and rendered-color readback. Eight arms
measured 256 changing 1920×24 frames apiece at 60 Hz with zero missed
deadlines. Mean upload CPU was 24.74 µs/frame with bytes and 24.94 with
packed input. Packed minus byte process CPU averaged +2.46 µs/frame.
Only the third of four adjacent pairs improved both measures. Keep
the byte upload. End this trial at the render-node gate. The result
prices the upload stage in a pbuffer and leaves its driver-internal CPU
breakdown open. Per-pair receipts and independent recount are in
`up-01/FINDINGS.md` and `up-01/recount.py`.

An offline replay of sn-02 resolved all 31 unknown Mesa upload leaves
using Void's matching Mesa debug file. Build ID and debug-link CRC
matched. The replay retained all 996 sample identities and call chains.
An independent ELF address lookup confirmed all 31 leaf symbols.
Of the 41 samples under the cached upload, 19 were executing a Gallium
threaded-context batch and nine were processing a Mesa GL-thread batch.
Together these accounted for 18.67 of the 27.34 inclusive CPU µs/frame.
The texture copy path accounted for nine samples (6.00 µs/frame),
argument checks for three (2.00), and transfer mapping for one (0.67).
Seven copy-path leaves were in libc memmove. An eighth memmove leaf
was servicing a queued clear. Draw and shader-state work also ran under
the upload call. These CPU stacks cannot price GPU waiting or the saving
from shifting command processing elsewhere. Evaluate an upload scheduling
change over the paced render loop and final drain, including other Mesa
threads. The decoded stacks, source locations and recount are in
`~/.local/state/t331/mesa-upload-01/`.

A paced offscreen Radeon test moved the cached 1920 × 24 panel texture upload
before the clear. Across four pairs, mean upload-call CPU fell from 27.52 to
15.47 µs/frame. Mean whole-process CPU through the final drain fell from 102.90
to 100.11 µs/frame, with paired changes of −14.06, +17.94, +1.69 and −16.73
µs/frame. Both orders passed texture and rendered-pixel checks, and all 2,048
measured frames met their 60 Hz deadlines. Only two pairs lowered process CPU.
Keep the clear-first order and park the live Session comparison. The design,
arm logs and recount are in `~/.local/state/t331/upload-order-01/`.

The sn-02 native profile attributed 18 samples to binding the composition
target and five to releasing it, together 15.34 inclusive CPU µs/frame.
Swapping buffers accounted for a separate 23 samples. On the Radeon GBM
render node, retaining the context between frames while explicitly binding
the target at the next draw lowered whole-process CPU in one of four pairs.
The paired changes were −38.06, +12.63, +22.54 and +4.72 µs/frame. Means
were 103.57 µs/frame with release and 104.03 with retention. All 2,048
measured frames met their deadlines, and each arm passed both panel readbacks.
Keep releasing the binding after composition. This isolated draw and swap
test used one thread-owned context and did not exercise live Session or KMS
presentation. Evidence is in `~/.local/state/t331/composition-split-01/`.

The sn-02 test clients accounted for 80.69 sampled CPU µs/frame on Sophia and
36.01 on niri. Sophia spent 19.34 in receipt writers and 26.68 in the inlined
pixel fill. The Wayland client spent 10.67 in its named fill and wrote its
frame journal after the presentation drain. The clients' measured CPU
therefore includes different amounts of synchronous evidence collection.

On the renderer thread, 13 of the 20 bound-draw samples reached the tracing
subscriber (8.67 µs/frame). The plain and profiled Sophia arms each logged
2,120 active exact-nearest sampling records. Removing those rows in memory
reproduced every field of both archived postflights. Removing one required
native completion broke each join at generation 1061. Next, isolate the cost
of the sampling record on the single-panel comparison. The physical-mirror
and mixed-output verifiers use head- and scene-specific sampling records.
Keep their evidence intact. The profile recount and verifier controls are in
`~/.local/state/t331/peer-accounting-01/`.

The single-panel A/B results are in `~/.local/state/t331/sampling-log-01/`.
Its control is the pinned `baba3cf5f` release. Signed experimental child
`2eb52a0a2` suppresses the active exact-nearest receipt for the measured
panel after updating the sampling counters. All eight host preflights and
41 device-hidden renderer tests passed. Each control must produce 2,120
matching receipts and each candidate zero, with 2,120 exact-nearest draws
and the original presentation and custody checks on both. All eight arms
passed those checks. The four paired Session CPU midpoint changes were
−10.54, +1.16, +16.98 and −21.08 µs/frame over 2,000 hardware presentation
intervals per arm. Combined Session and client CPU fell in three pairs and
rose by 16.11 µs/frame in the third. The independent recount reproduced the
decision. Keep the current sampling records and park the diagnostic change.

An independent replay of the twelve ordinary control arms in bundle-02,
owner-pair-01 and sampling-log-01 reproduced their combined CPU midpoint
spreads of 42.51, 17.61 and 25.69 µs/frame. All twelve used the same host
binary. The per-arm CPU, cadence and late-slot table is in
`~/.local/state/t331/resource-poll-01/CONTROLS.md`.

Diagnostic host `bb2455529` counts the initial owner poll and the first
and subsequent resource polls separately. The role path already skips the
files flush when no publication is pending. In a real-socket transfer
fixture, first resource polls wrote 492 bytes and completed four waiting
reads without performing an input turn. One subsequent resource poll
published a record even though it took no input record. Keep those progress
obligations when evaluating any narrower change. These are fixture totals.
The native arm in `~/.local/state/t331/resource-poll-01/` completed 2,000
measured presentation intervals. Per frame, the first resource polls ran
four times, flushed twice, published three records, wrote 441 bytes and
completed one waiting read. None served input, blocked on output, or took
a resource record. There were no follow-up iterations. All 4,000 returns
without a pending publication had an empty output FIFO after the response
handlers: draining a nonempty FIFO must publish a record, block or fail.
Postflight, retirement, cleanup and the independent counter replay passed.

Signed candidate `74f79ffe1` returns the ordinary unblocked result directly
when the owner already serviced input, the FIFO is empty and the file wire
has no publication pending. It evaluates these conditions after the five
pending-response handlers. This saves the eager timestamp and resource
lookup on qualifying calls. The real-socket transfer fixture checked the
candidate result against the ordinary path. In the four-pair native comparison
with `baba3cf5f`, mean combined CPU fell from 671.87 to 657.46 µs/frame.
Three pairs improved. The fourth increased Session CPU by 8.44–9.25 and
combined CPU by 7.72–8.70 µs/frame. Combined control midpoints spanned
45.07 µs/frame. All eight arms passed postflight and cleanup, with zero late
sampler slots. The raw-clock replay reproduced the mixed result. Preserve
`74f79ffe1` for a future bundle and leave it unmerged. The paired bounds and
measurement limits are in `~/.local/state/t331/empty-role-01/FINDINGS.md`.

### November 28, exclusive CPU comparison and next stage to test

The archived sn-02 profiles put Sophia at 664.2 µs/frame and niri at
330.1 on the changing 1920×24 panel at 60 Hz, counting Session and client.
The ordinary process-clock ranges were 640–685 and 290–330. Each profile
covers 1,501 presentation intervals. Assigning each of 996 Sophia and 495
niri samples to one operation gives the following sampled CPU µs/frame.
A zero means the classifier found no matching sample in that arm.

| Operation | Sophia | niri | Sophia excess |
|---|---:|---:|---:|
| Unresolved | 144.7 | 80.7 | 64.0 |
| Process supervision and custody | 46.7 | 0.0 | 46.7 |
| Protocol transport and admission | 100.7 | 60.0 | 40.7 |
| Component role dispatch | 35.3 | 0.0 | 35.3 |
| Tracing and standard I/O | 34.7 | 0.7 | 34.0 |
| Validation and capture | 28.0 | 0.0 | 28.0 |
| Client receipt writing | 19.3 | 0.0 | 19.3 |
| GPU preparation and drawing | 78.0 | 60.7 | 17.3 |
| Client pixel fill | 26.7 | 10.7 | 16.0 |
| Presentation and retirement | 96.0 | 82.7 | 13.3 |
| Waiting and wake dispatch | 20.0 | 6.7 | 13.3 |
| Scene and job preparation | 34.0 | 28.0 | 6.0 |
| **Total** | **664.2** | **330.1** | **334.1** |

**Keep servicing component obligations on render and presentation wakes.**
An offline replay of both ov-01 diagnostic arms grouped the exclusive
component costs by wake and outcome. The walk on native readiness cost
69.4–70.6 instrumented µs/frame, of which 37.4–37.9 had an outcome beyond
a check. The walk on service plus ring readiness cost 50.9–51.9, of which
11.2–11.8 had such an outcome. Both walks together spent 16.1–16.2 on
visits with no marker. A missing marker can still hide required work.
The instrumentation added 117–119 µs/frame to Session CPU overall.
These results rule out skipping either whole walk on its wake label.

**Screen the full output composition pass for the changing panel.** Keep
the static scene on the primary plane and test a Session-owned panel buffer
on a separate KMS overlay. Sophia's existing single-layer direct-scanout
check reported zero eligible frames and 2,124 layer-count rejections.
A read-only query on the comparison iGPU found two overlay planes (65 and
71) advertising XR24 and AR24, each with a possible-CRTC mask covering
all four primary-plane masks. This establishes advertised capability.
The 78.0 µs/frame graphics row includes work a replacement may still pay.

The next implementation is a bounded two-plane fixture. Check atomic
test-only acceptance for the actual buffer format, modifier and placement.
Verify pixels with the retained primary, a changing panel and an occluding
layer that requires fallback. Preserve lock coverage, revocation and
release after hardware retirement. Price the replacement copy, plane setup
and commit before a full comparison. Advance to balanced ordinary native
pairs if the replacement plausibly saves 65–70 µs/frame across Session
and client. Report cadence, correctness and CPU for each pair.

The full sample ledger, role and wake reconciliations, build-ID-checked
owner sites, plane inventory and hashes are in
`~/.local/state/t331/operation-gap-01/`. The profiles cover one run per
stack with different clients and presentation protocols. No production
saving has been measured for the two-plane path.

**Two-plane pixel fixture prepared.** Signed diagnostic branch
`diag/t344-two-plane-fixture` at `aeb205e30` adds an opt-in hardware test.
It compares four distinct composed references against five transitions using
a retained primary and two panel-sized XR24 buffers. The transitions cover
two shades, fallback with an occluder, re-entry and panel removal. The
fixture tests the primary configuration and then the complete plane state
with atomic TEST_ONLY before displaying the first reference. It restores
the saved KMS properties after the comparison, including on a CRC mismatch.

Package `~/.local/state/t331/overlay-01/` reuses the bounded VT4 launcher.
The collector binds the test executable to the DRM master and collects
eight consecutive fresh vblank CRCs for each held scene. It checks that
the last five agree and separately replays the reference comparisons.
The device-hidden integration suite passed 317 tests with two ignored,
including the hardware fixture. Five collector checks and the unprivileged
launcher preflight passed. The first native gate is displayed-pixel
correctness. Replacement cost and ordinary paired CPU remain open.
The branch tip `af0a1b70b` passed the device-hidden repository gate
after expressing the duplicate-primary rejection as a match guard.
The prepared hardware executable remains pinned to `aeb205e30`.

On crunch, overlay-01 passed the primary and two-plane atomic TEST_ONLY
requests with linear XR24 buffers. The first composed base commit succeeded.
Before opening CRC data, the collector rejected a selected source other
than `none`. It saved no samples and never committed a live overlay.
The receipt records successful PAM cleanup, tty restoration and no residual
VT4 occupants. The active VT returned to tty7.

Retry package `~/.local/state/t331/overlay-02/` uses the same signed fixture
binary. On Linux 6.18.62 the selected source and an open CRC data reader
are separate states. The ch-02 held-shade receipt records `auto` as its
restored selection. The retry opens data directly when `auto` is selected.
For another source it selects `auto` and restores the original selection
after closing data. A busy kernel reader makes the capture fail. The
original five collector checks, five source-handling regressions and the
unprivileged VT preflight passed. The displayed-pixel gate remains open.

**Overlay-02 passed the displayed-pixel gate on HDMI-A-2.** The raw-log
recount found eight consecutive CRCs per hold and 45 stable samples across
nine holds. Four composed scenes had distinct CRCs. Both overlay shades,
occluding fallback, re-entry and removal each matched the corresponding
reference. The test and PAM cleanup exited successfully with tty4 clear.
The original CRCs, recount and result hashes are in
`~/.local/state/t331/overlay-02/`.

**Next native gate, paired replacement cost.** Signed diagnostic
`9c9b64752` uses Sophia's damage-aware GBM/EGL renderer to update the
primary in the control. The candidate retains a black primary and copies
each new 1920×24 panel into an alternating mapped XR24 overlay buffer.
The two paths start with the same prebuilt opaque panel inputs. Both
make blocking atomic flips. Each of eight arms warms up for 32 frames
and measures process CPU over 256 presentations. The reducer requires
one refresh per measured flip, exclusively partial repaints during
measured control frames and matching held pixels at the ends of the arms.
The package checks pixels outside the timed intervals. Advance to a
Session prototype for four positive pairs averaging at least 65 µs/frame.
This screen omits Session transport and worker handoff. The prepared
package is `~/.local/state/t331/overlay-cost-01/`.

**The paired fixture passed the Session-prototype gate.** In the eight
native arms on HDMI-A-2, mean process CPU was 277.74 µs/frame for damage-aware
GL composition and 119.35 for the retained primary plus panel overlay.
The four paired savings were 175.22, 174.69, 174.51 and 109.15 µs/frame.
Each of the 2,048 measured flips advanced exactly one refresh. All 1,024
measured GL frames used partial repaint. The end-of-arm held CRCs matched
by shade, the nine transition references passed and VT cleanup completed.
The independent raw receipt replay and hashes are in `recount.py` and
`results.sha256` in the package. The 158.39 µs/frame mean is fixture
process CPU. The live Session-plus-client comparison against ordinary
Sophia and the matched comparison with niri are still open. Advance the
default-off Session prototype with lock, revocation and retirement checks.

**Live Session panel eligibility.** The first native diagnostic
(`c00cb66ef`, `~/.local/state/t331/session-overlay-01/`) presented all
2,120 generations, received 2,119 predecessor releases, recorded zero
late slots and cleared VT4. It admitted no scene and issued no KMS test.
The sampled steady scenes held one CPU layer. The probe required an
explicit solid behind it, although native GL clears the target to black
before drawing. The probe also observed each installation twice: its
4,096 checkpoint represents 2,048 installations. Input hashes and the
classified result are in `counts.json`.

The follow-up `90680a7e8` on `perf/t344-session-panel-overlay` counts
once and recognizes either background form. Both still require the same
content lease, version, placement, pixel layout and visible opacity.
`~/.local/state/t331/session-overlay-02/` runs one ordinary Session
and joins the one-shot KMS TEST_ONLY result to the presented generation.
The backend suite passed 378 tests with one ignored.

**The corrected Session probe passed.** On HDMI-A-2, the primary-only
control and the combined KMS TEST_ONLY request succeeded. The combined
request used plane 65 for a 1920×24 panel on head 1, target generation 2.
Native frame 36 joined uniquely to panel generation 32. At the last
checkpoint 2,045 of 2,048 installation visits met scene admission.
The ordinary renderer presented all 2,120 panel generations with 2,119
predecessor releases, zero late slots and clean VT4 teardown. An
independent replay verified the hashes in `counts.json`, the raw probe
line, generation sequence, native join, postflight and outer cleanup.
The hardware test used private XR24 framebuffers and left scanout on the
ordinary renderer. Pixels on an active overlay and Session CPU savings
remain unmeasured.

**Single-frame overlay qualification.** Signed `401adfb72` on
`perf/t344-session-panel-overlay` enables one promotion in a separate
feature build. The ordinary worker renders the full scene. On the
matching native frame the submitter tries the black primary and the
opaque panel together. A driver refusal retries the original rendered
request. The worker lease carries both extra framebuffers through
submitted and displayed custody. A superseding frame cancels an unsubmitted
trial. Replacement, cursor retry and topology change remove an active
panel in the same commit as the replacement. A rejected removal keeps
the plane owned. Explicit retirement without a successor hides the panel
over black before releasing the buffers.

The one-arm package `~/.local/state/t331/session-overlay-flip-01/`
uses the pinned held-shade producer and DRM CRC collector from `ch-02`.
Its reducer requires generation 255 on the overlay, generation 256 on
the ordinary primary, plane readback at presentation and retirement,
and matching steady CRCs at generations 255 and 383. It also checks all
128 held shade references, 2,120 presented generations, 2,119 predecessor
releases and VT cleanup. Pin and argument preflights passed. Device-hidden
tests exercised real-commit refusal, the replacement request and retry.
The native run passed on HDMI-A-2. Generation 255 appeared on plane 65 in
frame 259. Frame 260 presented generation 256 with the overlay detached,
as confirmed by the retirement readback. The three steady CRC samples
for generation 255 each read `0x00005b91` on all three channels, matching
generation 383 under ordinary composition. Independent replay checked
all 387 steady samples against the 128 calibrated shades and verified
the input hashes in `counts.json`. All 2,120 generations presented with
2,119 predecessor releases, zero late slots and clean VT4 teardown.

Live lock and grant revocation while an overlay is displayed still need
physical coverage. Then exercise consecutive panel flips with retained
buffers and skip GL work on qualifying frames. Use four paired ordinary
and overlay Session-plus-client runs to price that path. The single-frame
qualification rendered the GL fallback and supplies no CPU saving.

**Sustained Session worker bypass.** Signed candidate `d481923e3` on
`perf/t344-sustained-panel` bypasses the GL worker for an admitted
opaque 1920×24 CPU panel on a single 1080p head. It retains a black
primary and alternates between two private mapped strip buffers.
Submitted and displayed owners hold their slots through retirement.
KMS refusal returns the saved scene to composition. The first GL
repaint after an overlay covers the output, including when a direct
flip intervenes. The feature is off by default.

The hardware qualification package is
`~/.local/state/t331/sustained-panel-01/`. The check build forces
ordinary composition at admission 383 and then permits re-entry.
It checks plane readback, worker submission counts, and all 128 held
shade references across the 2,120-generation run. The device-hidden
argument check and SSH pin check passed. The full device-hidden
workspace gate passed on the pinned revision. An offline replay matched
all 128 archived shade references and rejected four damaged inputs.
Live lock and grant revocation still need coverage. Price the timing build only after
correctness passes. Require four positive paired Session-plus-client
savings averaging at least 65 µs per completed frame, then repeat
the matched niri comparison. The earlier 158.39 µs/frame belongs to
the replacement-cost fixture.

**Sustained panel qualification passed on HDMI-A-2.** Plane 65 presented
2,119 of 2,120 panel generations using three pooled framebuffers.
Generation 383 went through GL in native frame 387. Generation 384
returned to the overlay in frame 388. The worker completed seven jobs,
six through the first panel flip and one for the forced fallback.
Independent replay of the Session log and CRTC samples checked all
2,119 hardware readbacks and 388 steady CRCs across 128 calibrated
shades. All 2,119 predecessor releases arrived, the sampler reported
zero late slots and tty4 was restored. The checked results are in
`~/.local/state/t331/sustained-panel-01/{counts,checked-after-run}.json`.
This was the instrumented correctness build. Session-plus-client
savings remain unmeasured.

**Next hardware check, disconnect with the last panel displayed.**
`~/.local/state/t331/sustained-panel-revoke-01/` pairs the same Session
with signed test peer `5e0555d48`. Two seconds after its last
presentation the peer closes its authenticated connections and stays
alive. The checker requires the previously displayed framebuffer to
retire, plane 65 to detach, and the calibrated black CRC to persist
under the same DRM master. The historical run without a disconnect
fails the check. The device-hidden argument check and unprivileged SSH
preflight passed. A live Session lock with the panel displayed remains
a separate gate before paired CPU timing.

**Disconnect result and policy boundary.** The black-screen check failed.
After generation 2,120 the peer closed its connection. Session retired
grant 1 and released the endpoint. All 93 CRC refreshes between close
and the successor's first completed flip matched the last panel shade.
All 29 plane observations in that interval still showed framebuffer 136
on plane 65. The successor presented under fresh connection and grant
epochs 1.550335 seconds after close and completed 310 presentations.
The trace contains zero new native frame bindings for the retired grant.
The runner rejected the second peer's trailing journal records. VT4
cleanup passed. See `recount.py` and `recount.json` under
`~/.local/state/t331/sustained-panel-revoke-01/`.

The [content-shell recovery contract](../../content-shell.md#recovery-and-security-transitions)
allows inert retained pixels on peer loss and revokes interaction immediately.
Device-hidden reconnect tests on the candidate checked disposal of the old
grant's claims, rejection of its old input target and fresh-epoch admission.
The hardware run exercised no input against the retained panel. Requiring
black on ordinary disconnect would change visual policy and needs an
explicit decision before changing either compositor behavior or the
qualification criterion. Live lock coverage and paired CPU timing remain open.

**Keep the disconnect policy and qualify the Session lock.** Ordinary
peer loss keeps the existing inert-image recovery behavior. The previous
black-on-disconnect check remains a failed experiment. A real lock must
cover the output even when an overlay is displaying the last panel.
The attended package `~/.local/state/t331/sustained-panel-lock-01/`
uses the same signed Session and original test peer. After the last panel
shade holds on the active plane, its SSH terminal prompts for Super+L on
the physical crunch keyboard. The one-head profile has a black lock
cover and no lock provider. The bounded Session ends without an unlock
step. The reducer requires a shortcut-triggered lock, a covered receipt
for the same native owner, retirement of the exact panel framebuffer,
detached plane readback, and at least 60 consecutive calibrated black
refreshes. Device-hidden argument validation, independent native plan
regeneration, and SSH preflight passed. Replay of the previous capture
placed the cue 200,006 µs after the last presentation. Physical acceptance
and paired CPU timing remain open.

**First physical lock observation.** The shortcut reached Session at
generation 120, before the last-shade cue. A panel flip was in flight.
Native frame 124 presented on plane 65, frame 125 removed the overlay,
and its predecessor's readback confirmed detachment. Session recorded
epoch 1 locked and covered on head 1 under native owner 1. From the
refresh after frame 125, all 3,277 remaining CRC samples were zero on
all three channels. All 419 later plane observations were detached.
These observations differ from the panel's shade-zero CRC, so the
shade table cannot establish the full-screen lock reference. VT4 was
restored. The failed arm and source-hashed recount are under
`~/.local/state/t331/sustained-panel-lock-01/`.

The Session's native owner drained with zero submission and retirement
failures. Final validation still failed because no nonblack renderer
sample had been recorded before the overlay took over. Signed candidate
`8abc8ea75` lets ordinary composition establish that head's existing
readiness evidence before admitting its first overlay. The shutdown
predicate remains in force.

**Matched full-screen cover qualification.** The new attended launcher
is `~/.local/state/t331/sustained-panel-lock-02/attend.py`. It runs
ordinary composition and the revised overlay on the same source revision.
Each arm gives one keypress cue after the final panel shade settles.
The ordinary lock supplies the independent full-screen CRC. The overlay
must match it, show the exact panel retirement, maintain the lock on
the same native owner, and shut down cleanly. The overlay arm also
replays the 128 shade references and GL fallback checks. Both packages
passed input-pin and device-hidden argument preflight. The first workspace
run timed out in the lock-image validating-cancel test. Three isolated
repeats and the complete device-hidden workspace rerun passed. Physical
acceptance and paired CPU timing remain open.

**Matched physical lock passed on HDMI-A-2.** Both Sessions presented
the last panel in native frame 2,124 and covered the head in frame 2,125.
The ordinary lock supplied 413 consecutive steady full-screen CRCs. All
168 steady overlay-arm CRCs matched that reference, zero on each channel.
Plane 65 detached with the cover commit. All 2,118 panel flips had
matching hardware readbacks and all 128 panel shade references matched.
Both Sessions recorded nonblack export evidence, shut down cleanly and
restored VT4. The source-hash and CRTC recount is in
`~/.local/state/t331/sustained-panel-cost-01/checked-locks.json`.

**Paired Session CPU campaign prepared.** Both arms use signed source
`8abc8ea75`. The candidate enables the sustained overlay and omits the
qualification-only forced fallback and per-frame readbacks. Run
`ssh -t crunch 'bash ~/.local/state/t331/sustained-panel-cost-01/run.sh'`
from the mini during a quiet window. The launcher runs C1 P1 P2 C2 P3 C3
C4 P4 with the same continuously changing 1920×24 CPU peer and no held
shades or keypresses. It measures Session and peer process CPU across
the final 2,000 completed-frame intervals per arm. Record both totals
and paired differences. The conservative savings bound must be positive
in every pair and average at least 65 µs/frame across the four. Worker
submissions verify bypass, cadence and custody checks must pass, and wake
counts document the work removed. The SSH terminal prints the result
after replay and cleanup. All eight pinned plans passed preflight.
Session savings and the fresh niri comparison remain open.

**The sustained panel saved 163.90 µs per completed frame on HDMI-A-2.**
The eight native runs at `8abc8ea75` put ordinary Session plus peer at
667.07–667.54 µs/frame and overlay at 503.21–503.60. The four paired
savings were 153.45–154.31, 181.08–182.06, 160.76–161.63 and
158.56–159.34 µs/frame. Their mean of 163.46–164.33 clears the 65 µs
target. These bounds bracket the sampled process clocks. Run-to-run
variation is visible in the four separate pairs. Session accounts for
163.48 µs/frame of the midpoint saving and the peer for 0.42.
Each control submitted 2,126 render-worker jobs and each overlay submitted
seven. Every arm completed 2,120 generations with 2,119 predecessor
releases and zero late slots. The raw-clock replay, checksums and per-arm
receipts are in `~/.local/state/t331/sustained-panel-cost-01/`.

The fresh niri comparison is staged in
`~/.local/state/t331/sustained-panel-niri-01/`. From the mini run
`ssh -t crunch 'bash ~/.local/state/t331/sustained-panel-niri-01/run.sh'`
in a quiet window. It runs Sophia overlay, niri, niri, Sophia overlay
on the same 60 Hz output. Both stacks use the same process-clock sampler
and 2,000 presentation intervals for a continuously repainted 1920×24
two-buffer CPU panel. Sophia uses its native peer and niri uses a Wayland
client. The terminal prints combined CPU, the difference and their ratio
after cleanup. The four arm preflights passed. Offline checks replayed
the presentation endpoints, checked the process-clock bounds and rejected
a changed client identity. Live niri results and the merge decision are
pending.

**Fresh matched niri comparison and opt-in merge.** Two interleaved native
runs per stack on HDMI-A-2 measured 491.91–492.31 µs/frame for Sophia
with sustained overlay and 325.04–325.51 for niri. Both clients repainted
the 1920×24 panel at 60 Hz. All four runs completed the 2,000 counted
presentation intervals with zero missed refreshes and clean VT handoff.
Combined process CPU was 1.511–1.515× niri, a gap of 166.40–167.27
µs/frame. At the midpoints the gap breaks down as follows.

| Mean CPU per completed frame | Sophia | niri | Difference |
| --- | ---: | ---: | ---: |
| Session or compositor | 406.64 µs | 290.69 µs | 115.94 µs |
| Panel client | 85.48 µs | 34.58 µs | 50.89 µs |
| Combined | 492.11 µs | 325.28 µs | 166.84 µs |

The intervals bound sample placement. Across repeats the combined midpoints
were 487.03 and 497.19 for Sophia, 318.62 and 331.93 for niri. Independent
recalculation from the raw process clocks matched all eight process rows.
The raw files and verified checksum manifest are under
`~/.local/state/t331/sustained-panel-niri-01/`.

Signed merge `b297fa49e` brought the tested revision `8abc8ea75` into
local master. The only difference between the merged tree and the tested
candidate was this plan. The build feature `experimental-sustained-panel`
remains opt-in. The measured saving applies to the qualified single-head
panel workload. The remaining CPU work should start with the 115.94 µs
Session-side gap and measure the panel client separately.

**The normal native build now selects sustained panel overlay.** Signed
revision `8fa63b578` enables it through `sophia-cli/native-session`, the
feature used by the desktop release. Runtime admission, framebuffer custody,
fallback and lock handling use the same implementation as the qualified
candidate. The probe, single-flip and forced-fallback builds retain their
separate modes. The device-hidden workspace gate, eight focused tests and
five feature-resolution checks passed.

The earlier 163.90 µs/frame saving used the experimental frame-transaction
protocol. To price the shipping build, run
`ssh -t crunch 'bash ~/.local/state/t331/panel-native-default-01/run.sh'`
from the mini. The four runs alternate ordinary, default, default, ordinary
on HDMI-A-2. Both release binaries use the same source revision. Only the
ordinary control omits the overlay. The CPU peer uses the standard revision
10 owned ring and explicit retirement in both arms. The collector checks
2,120 displayed panel generations, 2,119 predecessor releases, worker
submissions and VT cleanup, then reports Session plus peer process CPU over
2,000 presentation intervals per run and both paired savings. All four
pinned plans passed device-hidden argument and SSH preflight. The timing
result on the standard protocol remains open. Preparation receipts and the
command are under `~/.local/state/t331/panel-native-default-01/`.

**Standard-protocol timing retry.** The first ordinary control in
`panel-native-default-01` completed and restored VT4. The older postflight
expected exactly three Session process fields. The version 2 sampler also
records `clock_resolution_ns`, so verification stopped before the first
overlay arm. Session and peer PIDs and start times matched both independent
bindings. Replaying the capture with the process-clock verifier put ordinary
composition at 1089.42–1090.02 µs/frame over 2,000 intervals, with 2,126
worker jobs and zero late slots. Eight identity and clock mutations were
rejected. The original failed receipt is retained.

Use `ssh -t crunch 'bash ~/.local/state/t331/panel-native-default-02/run.sh'`
for the fresh four-arm comparison. All four plans passed preflight. It uses
the same binaries, workload and order, and starts both pairs in one quiet
window. The replay, raw-input hashes and updated verifier are in the new
package. Standard-protocol savings remain unmeasured.

**Standard native release saves 138.57 µs per completed panel frame.**
All four runs in `panel-native-default-02` passed on HDMI-A-2 using the
revision 10 protocol and signed source `8fa63b578`. Ordinary composition
averaged 1090.00 µs/frame across Session and client. The normal native
build averaged 951.43 µs/frame, a 12.71% reduction. The individual
paired savings were 130.08–131.41 and 145.86–146.93 µs/frame. The mean
sampling bounds were 137.97–139.17 µs/frame. Session fell from 873.03
to 731.36 µs/frame. Client CPU averaged 216.98 and 220.07 respectively.

Each ordinary arm submitted 2,126 worker jobs and each default arm submitted
seven. All four completed 2,120 panel generations, delivered 2,119
predecessor releases, recorded zero late sampler slots and restored VT4.
Replaying all four postflights and independently bracketing the raw process
clocks across the final 2,000 presentation intervals reproduced every CPU
row. The recount and verified input hashes are in
`~/.local/state/t331/panel-native-default-02/{recount.log,result-hashes.sha256}`.
The earlier 163.90 µs/frame saving and the 1.51× comparison with niri used
the experimental frame-transaction protocol. This four-arm campaign
establishes the default-build saving for the standard panel workload.
It included no niri run.

Launch prepared native CPU campaigns from the mini with
`ssh -t crunch 'sudo bash ~/dev/sophia/tools/run_cpu_campaign.sh ~/.local/state/t331/PACKAGE'`,
using the prepared package directory. The CLI waits through VT cleanup and
verification, then prints completion or the failing exit status. The capture
can finish if SSH disconnects.

| Original revision | Workload and operation | Disposition and evidence |
|---|---|---|
| `0041cc452` | CPU texture updates, wrapping parameters | Bundle 1. Two redundant GL calls on a storage reuse. Original review in `sophia-sft-texture-setup-01`. |
| `df0e9c1f6` | Single-head retirement polls | Bundle 1. Allocate callback storage only after finding a completion. See `sophia-sft-native-retirement-01`. |
| `a4f599e7a` | Owned-ring panel, settled setup visits | Bundle 1. Native combined CPU difference spanned zero. See `sophia-owned-ring-idle-result-01`. |
| `e62ab45bd` | One-shot modifier selection | Bundle 1. Removed an allocation on valid nonempty lists. See `sophia-modifier-filter-01`. |
| `34c339c28`, `89cc63375` | Native owner passes, initial frame-service observation | Bundle 1. Two of four individual CPU pairs improved. See `t331/rq-01`. |
| `ec93df22a` | Owned-ring image-owner second walk | First port to assess for batch 2. The current two walks straddle worker receipts and can invoke combined-frame hooks. Re-establish the idle predicate with these hooks, expiry before receipt, buffered input, pending releases and disconnects. See `sophia-sft-image-service-once-01`. |
| `cdd184592` | Strip and retained tiles, selected EGL buffer age | Unmerged. Stage benchmark saved about 1.75 µs per synthetic depth-four export. Native accounting intervals crossed zero. Check overlap with adopted damage planning and retain multi-age pixel equivalence before any later bundle. See `sophia-selected-age-native-result-01`. |
| `f82b85320`, `74cfda19f` | Damaged X CPU textures and full-source X SHM uploads | Separate X-client workload. Keep these out of panel savings. See `sophia-texture-patch-01` and `sophia-shm-full-image-01`. |
| `682f9b897` | Same-file worker plane export | Parked on displayed-pixel qualification; cadence CRC repeatability failed even on control. See `sophia-worker-plane-export-result-04`. |
| `d9b5f52dd` | Owned-ring image socket receive | Prior candidate increased combined CPU in both native pairs. See `sophia-image-receive-result-01`. |
| `fcf529ebc`, `2292fa203`, `8359816f0` | Singleton damage, mixed damage and protected-retirement retry | Already represented on master. Count these in the baseline. |

### Provenance and measurement setup

On the production composition path, the renderer worker creates its GBM device
from a duplicate of the head group's KMS card file. A private worker gets that
duplicate from the head's exporter. A shared worker gets it from the group's
session. The import-device inventory supplies separate source contexts. KMS
registers the composed framebuffer using descriptor GEM handles. The worker
retains the exported plane FDs until buffer release.

In hp-02, the renderer recorded 1,200 successful partial compositions and
1,200 native completions in a 20.000573-second interval. Each successful
composition passed through front-buffer plane export. Six of the 1,018 CPU
samples in the full profile window map to the plane-zero GBM export call.
Their sampling periods sum to about 4.0 µs per completed frame. The profile
has too few samples to price that call precisely. It also leaves the number
of successful plane exports per buffer open.

Package `pe-01` measured the existing export on the changing 1920×24 panel.
Diagnostic host `a7bd09623` records the plane count, success and worker CPU
around the export batch, plus an empty clock pair. The reducer covers 2,000
held offers after warm-up. The renderer release suite passed 112 tests and
skipped 31 opt-in tests. All 20 preparation suites and the post-seal check
passed. Manifest SHA-256 begins `ef0af029`. The source trace, disassembly and
offline recount are in `~/.local/state/sophia-prime-export-01/REPORT.md`.

## Current resumption, native image receive comparison

**Keep the current receive path.** On November 26, the completed ir-02
comparison on crunch measured 665.693–665.941 µs of combined Session and
peer CPU per completed frame on control and 674.897–675.437 µs on candidate.
The midpoint rose 9.350 µs/frame (1.404%). Both candidate pairs cost more,
by 17.379 and 1.321 µs/frame. Session accounted for almost all the increase.
The native run collected no call trace, so the cause remains unresolved.

All four arms completed 2,000 counted intervals at 60 Hz. Completion gaps
were 16,665–16,669 µs, with zero late sampler slots and 2,119 predecessor
releases per arm. Peer offer-to-Presented p99 changed by −5 and +4 µs across
the two pairs. All postflights passed and the seat was restored. The offline
recount reproduced the CPU and latency results from the raw records. See
`~/.local/state/sophia-image-receive-result-01/REPORT.md` for the arm table.
The closed trial remains on `cpu/t344-observed-image-receive`.

Next, verify the DRM file provenance of the scanout worker that exports a
PRIME FD for each plane of a locked front buffer. On the traced same-file
path KMS builds its framebuffer from GEM handles. Establish how often this
path runs on the baseline and what the export costs before changing it.
Inline and capture owners can consume exported FDs and depend on export-time
success or failure. See `~/.local/state/sophia-pixel-audit-01/B2-review.md`.

### Device-free trial and native setup

Signed candidate `d9b5f52dd` skips an empty receive after a current poll of
the established image socket. The owner still checks the live peer on every
visit. A packet or hangup arriving after an idle poll stays readable for the
next visit. Missing, stale and replaced registrations fall back to a receive.
The late-packet test failed at the expected assertion on control and passed
on the candidate. Both owner configurations passed the disconnect, replacement,
revocation and role-flush cases. The capture publication tests also passed.

In eight alternating four-process blocks on crunch, the candidate reduced
whole owner-turn thread CPU in every block. The median paired saving was
0.520 µs when idle (2.351 µs control, 1.832 µs candidate) and 0.497 µs on
the first turn after submission (7.606 and 7.143 µs). Each process retained
1,024 generations after warm-up. The 1×1 replay uses local sockets, supplied
authentication verdicts and simulated presentation. The owner wait and descriptor
registration fall outside the timed turn. The method, raw timings and
signed host build receipts are in `~/.local/state/sophia-image-receive-01/`.

Native package `ir-02` compared `8d1112cde` with `d9b5f52dd` on the changing
1920×24 panel on HDMI-A-2 with the peer, runner and ordinary release features
held fixed.

The earlier ir-01 preflight refused the sandbox-mapped ownership of the PAM
helper and system files before an attempt. The ir-02 seal uses host metadata.
All 19 preparation suites and four post-seal arm checks passed. The seal and
check opened zero DRM or input devices. The manifest digest begins `9b565a1c`.

## Current resumption, Session owner wire service

In hp-02, 125 of the Session owner's 639 samples contained shell file-wire
service. The immediate callees split into 58 image-channel samples, 44 in
9P service and 23 in direct authentication polls. Image and 9P service also
perform nested custody checks. Ten of the 14 datagram-receive samples came
from observed owner input turns. All 21 listener-accept samples came from role
visits. Over a 20-second interior interval, 4,800 component waits recorded
zero image-socket or listener readiness events.

In eight device-free release replays, the ordinary owner turn used a median
2.714 µs of thread CPU when idle and 8.530 µs after frame submission. The
median paired increase was 5.782 µs. With phase clocks enabled the 9P region
rose from 0.535 to 3.404 µs. Every measured turn in both groups attempted an
empty datagram receive (4,096 per group). The image peer check still ran on
each turn. The panel fixture supplies the authentication verdict. In a separate
real authenticated-child fixture, a warmed role poll cost 0.466 µs and a
check cost 0.472 µs. The replay checks terminal feedback, credit and source
settlement. Peer-exit and late duplicate-join controls passed.

The next experiment is to skip the receive only on a current, quiet observation
of the established image socket, after checking peer liveness. Verify late
packet delivery, hangup, stale observations, channel replacement and flush
progress. The listener's existing idle observation describes a different FD.
Measure whole-turn CPU on the candidate before deciding about native work.
Raw counts, method and clock overhead are in
`~/.local/state/sophia-owner-wire-01/REPORT.md`.

## Current resumption, modifier filtering measured

Signed experiment `e62ab45bd` removes an intermediate vector from the three
one-shot scanout paths. For one, four, eight and sixteen valid modifiers, the
median thread-CPU saving was about 8, 13, 39 and 70 ns per reduction. Each
nonempty valid case removed one allocation. The two-invalid-ID input took
about 2 ns longer and allocated nothing in either version. The native exporter
already removes invalid IDs and caps its list at sixteen.

The device-free check matched ordered candidates on 9,461 inputs, including
target reuse and invalidation predicates and format-relaxation retries. The
all-feature renderer release suite passed 112 tests, with 31 opt-in cases
skipped. The fixture used synthetic modifier lists. Frame CPU and hardware
output remain unmeasured. A dedicated native comparison has low priority at
this scale. The patch stays on `cpu/t344-modifier-filter`. Results and raw
blocks are under `~/.local/state/sophia-modifier-filter-01/`.

Next, use the hp-02 owner stacks and a matched device-free service replay
to separate CPU spent on image-channel work, authentication and 9P turns
inside component service. Preserve freshness and duplicate-join handling
when comparing active and idle visits.

## Current resumption, adopted baseline CPU profile

On crunch, hp-02 qualified the ordinary changing panel on signed merge
`f0a499f1d`. Both offline parsers agreed on 1,018 samples over 1,501 native
frame intervals. The Session owner accounted for 62.77% of sampled CPU,
other Session threads 20.53%, the panel peer 12.48% and the validation worker
4.22%. Component service appeared on 44.29% of the owner's stacks. The 43 peer
samples attributed to `ClientOutbox::enqueue_after` all landed in the inlined
pixel fill. The 2,000 counted native frame intervals were 16,667–16,668 µs.
The collector lost zero samples and cleanup restored the seat and tty4.

The next CPU experiment removes the temporary filtered modifier list from
one-shot composition. The renderer builds that list before a reducer that
already rejects the same invalid values. Ten other-Session samples reached
that reducer, including six leaves. A device-free probe returned the same
ordered modifiers with either path on 9,461 inputs, including duplicate,
invalid and over-limit lists. Measure the allocation and CPU difference on
the existing and proposed paths before preparing a native comparison. Keep
format retry, target invalidation and output selection covered. Full leaf and
inclusive rankings, both recounts and the probe are in
`~/.local/state/sophia-adopted-profile-result-01/`.

## Current resumption, adopted CPU baseline and profile

Signed merge `f0a499f1d` adopts singleton image comparison `fcf529ebc` and
compositor damage reuse `2292fa203`. The changing-panel and mixed-scene native
trials saved 1.436% and 1.342% combined Session and peer CPU respectively.
They exercised different workloads and baselines. The fixture and readback
commits stay on the benchmark branches.

Across md-03, all 8,480 offers had a unique binding and native completion before
Session published Presented and the peer recorded receipt. For the largest peer
latency, generation 451 on r60c2, the peer received Presented 16,967 µs after
its offer. The corrected monotonic kernel vblank timestamp was 103 µs later.
The same ordering of timestamp values occurred on all 8,000 counted frames.
The logs establish the event order. They leave the cause of the 197 µs peer
maximum increase unresolved. The per-frame recount and trace are under
`~/.local/state/sophia-mixed-timing-review-01/`.

Package `hp-02` profiles the ordinary changing 1920×24 panel from the signed
production merge on crunch. It reuses the verified per-thread sampler and the
same peer and runner binaries. All 19 preparation suites and the post-seal
check passed, with zero device opens. Manifest SHA-256 starts `96c4b3db`.
The operator logs out of the graphical desktop and launches once over SSH with
`sudo /usr/bin/bash ~/.local/state/t331/hp-02/changing/launch.sh`.
After the capture passes qualification, rank leaf and inclusive symbols per
thread role and choose one operation for the next measured CPU change. Keep
the quiet window and the profile worktree until capture is closed. Readiness
evidence is under `~/.local/state/sophia-adopted-profile-01/readiness/`.

## Current resumption, native mixed-scene result

The md-03 native ABBA completed on crunch. Engine damage reuse `2292fa203`
passed the mixed-scene CPU gate against `fcf529ebc`. Combined Session and peer
CPU averaged 715.367–715.919 µs per completed frame on control and
705.804–706.281 on candidate. The midpoint saving was 9.601 µs/frame (1.342%).
Both matched pairs favored the candidate, by 18.106 and 1.095 µs/frame.
On average the Session saved 13.190 µs/frame and the peer used 3.589 more.

Every arm drew all 2,120 revisions, passed the framebuffer check, recorded
2,119 predecessor releases and had zero late sampler slots. Counted kernel
completion gaps ranged from 16,665 to 16,669 µs at 60 Hz. In pair two the
maximum peer offer-to-Presented latency rose from 16,770 to 16,967 µs while
its median and p99 fell. Native submission-to-completion median, p99 and
maximum fell in both pairs. All postflights passed and the seat was unchanged.

The independent raw recount and arm-by-arm report are in
`~/.local/state/sophia-native-mixed-result-01/`. The earlier md-02 refusal
is excluded. Adoption of the Engine change remains open for review of the
unequal pair savings and the peer latency maximum. The signed benchmark
hosts contain experiment-only scene and readback code.

## Current resumption, native mixed-scene retry

On November 26, md-02 completed the first native control on crunch. All 2,120
generations rendered with the expected layers and the pre-window pixel check
passed. The 2,000 counted completion gaps were 16,666–16,668 µs. The peer
received 2,119 predecessor releases. Cleanup restored tty4 and left no
occupants. The CPU sampler missed one slot inside the counted window.
Samples 6086–6087 were 9.999426 ms apart, above the 7.5 ms limit. The
analyzer rejected the arm and stopped the block before any candidate ran.

Fresh package `md-03` repeats the full four-arm comparison with the same
signed binaries, workload and thresholds. All 20 preparation suites and four
post-seal preflights passed. The manifest digest begins `ae8d9750`. From SSH
on crunch, the operator launches it with
`sudo /usr/bin/bash ~/.local/state/t331/md-03/changing/launch.sh`. The raw
md-02 evidence remains in its package. The recount and retry review are in
`~/.local/state/sophia-native-mixed-retry-01/`.

## Current resumption, native mixed-scene package

On November 26, native package `md-02` passed post-seal checks on crunch.
Control `5d450fea8` adds a benchmark scene to `fcf529ebc`. Candidate
`f5c3afed1` adds the exact Engine change from `2292fa203`. Both signed
benchmark hosts draw the same changing panel image, fixed red image, blue
border and green text. The peer, runner and privileged helper bytes match
sd-02. The package uses HDMI-A-2 at 1920×1080 and 60 Hz, with control,
candidate, candidate, control order.

Both hosts lowered the scene into two image layers, four border bands and a
glyph layer in device-free tests. Software GL verified pixels for all four
commands using the actual glyph raster. The native analyzer requires a pixel
check at generation 64, before the 120–2,120 CPU window, and a renderer
witness through generation 2,120. Both hosts run that witness during timing.
The native gates also check completion, retirement, CPU, cadence, latency and
cleanup. The pixel check reads the EGL framebuffer before swap.

All 20 preparation suites and all four argument and handoff preflights passed.
The md-02 manifest digest begins `f053b143`. Package md-01 failed ownership
verification because its seal recorded namespace-mapped UIDs for root-owned
PAM files. It remains unused. The reviewed package is
`~/.local/state/t331/md-02/changing/`. Build and review evidence is in
`~/.local/state/sophia-native-mixed-01/`.

The next step belongs to the operator. From an SSH session on crunch with
the dedicated iGPU available, run
`sudo /usr/bin/bash ~/.local/state/t331/md-02/changing/launch.sh`.
Progress goes to `launch.log` in the package. Native CPU and latency for
this candidate remain unmeasured until the arms complete.

## Current resumption, mixed-scene damage

On November 26, signed Engine candidate `2292fa203` on
`cpu/t344-mixed-damage` reused the ordered compositor damage region already
computed by `presentation_for`. The control was the singleton damage candidate
`fcf529ebc`. Direct callers of the output damage reducer still compute their
own region. First-frame and resized-output decisions still return full damage.
Queue regression checks compare the raw compositor rectangles and combined
rectangles against the standalone reducers, and check exact cause flags for
first frame, stable state, resized output, reordered surfaces and moving the
software cursor while focus changes.

| CPU per completed frame | Control 1 | Candidate 1 | Candidate 2 | Control 2 |
| --- | ---: | ---: | ---: | ---: |
| Engine queue, submit and present, thread µs | 2.137 | 1.278 | 1.263 | 2.357 |
| Session device-free replay, process µs | 83.179 | 82.953 | 83.096 | 85.068 |

Both comparisons used release builds and the order shown. Each Engine cell
is the median of eight warmed 50,000-frame batches on the previous mixed scene
with two images, a border and text. Each Session cell is the median of eight
warmed 1,024-frame runs. The Session fixture submits changing panel pixels,
adds three static commands to the declared head-completion snapshot and checks
source settlement, presentation and frame credit before the next submission.
The process clock includes the peer, worker, owner and fixture completion.
The Engine step saved 0.859 and 1.095 µs/frame. The process medians fell by
0.225 and 1.973 µs/frame, with overlapping run ranges in both pairs.

The device-free workspace suite, all 579 all-feature Engine release tests and
strict all-feature Engine Clippy passed. The candidate remains on its experimental branch. Native
qualification needs a matched scene that actually draws the extra commands
and verifies its display-list shape. The sd-02 package draws a singleton panel.
The replay supplies damage metadata and declared completions. Hardware CPU,
cadence and latency for the new change remain open. Logs, source patches and
the independent recount are in `~/.local/state/sophia-mixed-damage-01/`.

## Current resumption, November 26

The panel-service allocation trial on `fcf529ebc` fell short of the CPU gate.
With one presented allocation, inline storage removed one heap allocation on
every steady-state visit. Neither warmed service-CPU pair favored the trial.
The patch stays in the experiment evidence. The November 25 native comparison passed its CPU gate. Adoption of that
singleton damage change remains open.

| Device-free release replay | Control | Inline presented allocation |
| --- | ---: | ---: |
| Allocations per steady-state visit across the four collections | 4 | 3 |
| Visits per completed frame, fixed by the fixture | 3 | 3 |
| Service thread CPU per completed frame, pair 1 | 22.163 µs | 22.616 µs |
| Service thread CPU per completed frame, pair 2 | 22.388 µs | 22.421 µs |

The fixture submits one changing ARGB pixel on one panel through the ordinary
content service. Each frame has a visit before submission, a submission visit
and a visit after declared completion. Credit, generation-specific Presented
feedback and source settlement gate the next frame. The release test uses a
device-free head. CPU covers the bar content-service call only. Pair medians
use eight warmed 512-frame runs per block in control, trial, trial, control
order. Including the warm-up reverses the second pair by 0.143 µs, which also
fails to establish a repeatable saving.

Separate construction and destruction measurements on the control took
16.17 ns for presented allocations, 14.46 ns for active snapshots, 6.51 ns for
outputs and 6.88 ns for contexts. The trial reduced the first to 4.90 ns. Each
figure is the median of six 100,000-iteration batches on successive replay
inputs. A separate counting build confirmed the allocation counts. All 102
component reconnect tests passed on the trial, including replacement, old
grant refusal and revocation.

The next copy target also yielded no source change. A 1920 × 24 ARGB strip has
184,320 payload bytes. The owned-ring worker reads that payload once into
Session-owned memory, scans it and transfers the validated backing. Projection
clones the resource lease. The renderer borrows its bytes through the GL
texture update. This path offers one strip to GL on a changed version with
matching cached texture storage. The older hp-01 stacks contain nine samples
with memcpy under that GL update. Sampling gives neither the number of driver
copies nor their byte counts. Removing the owned snapshot would let the
producer overwrite pixels still in use.

The next Engine experiment is to reuse compositor damage already calculated
by `presentation_for` when assembling combined output damage against the
same baseline. On a device-free scene with two images, a border and text,
changing one image cost 0.862 µs for one call to the display-list reducer
(median of eight warmed 100,000-call release batches). This measures the
reducer alone. Compare ordered rectangles and cause flags through queueing,
including first frame, resize, reorder and cursor movement, before measuring
whole-frame CPU.

Logs, patches, replay and independent recount are in
`~/.local/state/sophia-panel-scratch-01/`. The SHA256SUMS digest begins
`564d0c48`.

## Current resumption, November 25

The singleton image damage candidate is signed at `fcf529ebc` on
`cpu/t344-strip-damage`, with control `1d3528f2a`. The combined frame job
stays off. When both display lists consist of one image, Engine compares the
full content identities directly and emits the same ordered damage rectangles.
The regression compares this path with the general reducer, including a backing
change at fixed geometry and a node replacement in either order.

The device-free target completed eight frames with a changing 1920×24 strip.
Each list had one command and one image. The target called the damage function
once on its first frame and twice per subsequent frame. This count applies to
the simulated completion path. In a separate release probe, a changed singleton
pair went from seven allocations (6,872 bytes) to one (64 bytes, the returned
rectangle vector). Median thread CPU over eight warmed batches of 250,000 calls
was 400.1 ns on control and 27.4 ns on candidate. The Engine suite passed
579 tests, and strict all-feature Engine Clippy passed. Inputs, GDB counts,
build receipts and logs are in `~/.local/state/sophia-strip-damage-01/`
(device-free manifest digest `e40cfadb`).

**The singleton damage candidate passed the native CPU gate for this workload.**
The operator completed all four sd-02 arms on crunch. Control averaged
678.096–678.462 and candidate 668.380–668.697 µs per completed frame,
Session plus peer. The midpoint fell 1.436%. Both pairs favored the candidate
by 6.396 and 13.085 µs/frame. The combined difference was −10.082 to
−9.399 µs/frame within the process-clock accounting bounds.

Completion gaps stayed at 16,666–16,668 µs. Each arm recorded zero late sampler
slots and 2,119 predecessor releases. All postflights passed, tty4 was restored
and the seat stayed unchanged. Latency was mixed. In the first pair, peer
offer-to-Presented median, p99 and maximum rose by 2, 4 and 82 µs. In the
second pair they fell by 3, 3 and 28 µs. Native submission-to-completion
p99 changed by −6 and +2 µs respectively.

The sealed package is `~/.local/state/t331/sd-02/changing/` (manifest
`77b20356`); sd-01 was superseded before launch. The offline recount and
per-arm table are in `~/.local/state/sophia-strip-damage-result-01/`.
The CPU comparison is complete. The candidate remains unmerged pending a
separate adoption decision. This single panel block has no displayed-pixel
readback or input-to-photon measurement. Broader workloads and the
350 µs/frame engineering target remain open.

## Current resumption, November 19

**Three-service frame job merges default-off; adoption open.** The lane at
`62fdd0d1e` merges with `experimental-combined-frame-job` off by default, no
adoption and no further matched block, by niltempus's direction. Its native
blocks measured session plus peer CPU on the process clock: still −8.47%
(fj-02) and moving −4.27% (fj-03). They are separate blocks and are never
pooled. The moving pairs disagree (−65.96 and −18.68 µs/frame) and latency
is mixed. Gate dispositions, D2, the exact bounds and the carried limits are
in [n7fj3c2p](n7fj3c2p-three-service-frame-jobs-with-owner-authority.md#gate-dispositions-and-default-off-merge-november-19).
This task stays open: the merge is not a production saving, and broader
workloads and the 350 µs/frame FrameCommit target remain unmeasured.

The two earlier experiments are closed without merging. Owned-ring idle
`a4f599e7a` (ring-01 inconclusive) and the control carrier
`cpu/sft-control-ring` `4342177d4` (sdk-02, no saving) are both on origin as
evidence.

<a id="current-resumption-november-9"></a>
<a id="current-resumption-november-10"></a>

## Previous resumption, November 10

**Selected next: combined frame-job contract and proof, not a carrier rewrite.**
Niltempus selected the integrated seven-part three-service plan. Research branch
`design/combined-frame-job`, worktree `~/dev/sophia-framejob`, contains contract
`n7fj3c2p` at signed `a52c358f4` and preliminary model head `ee4b95725`.
Ten source files are pinned at base `22d8cbca7`. Keep authenticated 9P transactions,
private capture, journal/ACK, one outstanding frame and owner-side DRM. The new
contract proposes one private capture/validate/render job, then owner settlement
and submission, then exact completion/publication. Three correlated frame services
is a target, not a claim about every wake or busy-desktop pass.

Two source gaps are explicit: projection needs a validated resource lease, and
content installation currently queues rendering. A provisional plan and an
owner-only install-already-rendered path need authority review; actual render
slot acquisition/Deferred also requires a defined accounting transition. Claude
review `2e0c759f` holds full authority approval. Niltempus has now selected a
separate validation worker handing its validated result directly to the renderer,
bypassing the intermediate owner visit. Contract `02e04ef06` and TRANSFER.md
record one accounting owner, bounded transfer, cancellation, busy-renderer handling
and retained charges. CPU/frame and security are the primary criteria: count the
added worker handoff, retained resources, discarded renders and contention work,
not just the removed owner visit. Preserve responsiveness and fresh owner checks.
The scene-only conventional fallback is now selected below; concrete detach,
scheduler/slot and atomic installation proofs remain implementation obligations.
No production source or prototype is authorized past that gate by silence.

Frozen research head `93258952d` adds a separate transfer projection. Evidence
`sophia-framejob-transfer-model-01`, seal `1c405a25`, records 1885 generated / 516
distinct states, complete checking and weakly fair owner withdrawal without worker
fairness. Three action mutations violate unique ownership, retained credit and
the cancellation gate. Two initial parser refusals are retained. Before/after
identity is the same clean signed tree. This is uncomposed with the preliminary
model; it proves neither scheduler progress nor runtime behavior. Review
`sophia-framejob-transfer-review-claude-01` (`9faff6f7`) accepts the frozen design
evidence and identifies six independent topology requirements. Revision 3 at
`56790ddba` addresses them with dedicated bounded input/result channels, opaque
moved plan, explicit combined-credit settlement, deadline-aware renderer wake,
ordinary stall-cost accounting and exact native/source disposition. No existing
retirement receipt is presumed to cover newly introduced payload owners.

Source-release evidence `sophia-framejob-source-release-model-02` (`0d03178b`)
checks 831 generated / 290 distinct states, plus a journal-stall timeout witness
and early-confirm refusal control. The witness restricts presentation to 16,667 us
and reaches a five-second WAIT with abstract publication room blocked. Review
`58230480` corrects its applicability: admission reserves four frame responses,
so arbitrary unavailable room is outside this contract, not a demonstrated
held-peer timeout path. No unreserved consumer of that capacity was identified.
The prior `-01` (`e3144657`) allowed late presentation and is retained as history.
Clock milestones and a 100ms parked bound are illustrative. These projections
remain uncomposed; no runtime timing claim follows.

The held peer waits for source release and Presented before the next offer:
review's initial n+2 busy-slot Budget conjecture does not apply. Settlement at
service 2 before Presented need not delay the next offer. Review `58230480`
accepts revision 3 facts as adequate for the scene decision. Revision 4 at signed
`2b9e53726` records its A1 one-way forwarding witness and A2 reserved-capacity
correction; evidence sibling `sophia-framejob-rev4-correction-01` preserves the
review and diff without altering frozen models. Prototype/production gate is held.
Niltempus approved conventional fallback limited to scene-input churn with valid
description and authority. Research head `86fb743ed` records one conventional
pipeline entry using the returned validated backing, with retained speculative
Release and existing rollback/Prepared behavior. No recursive combined retry or
new host-obsolete reason. Authority/geometry failures still refuse; existing Stale
keeps its meaning. Count discarded speculative renders, actual ordinary renders,
extra visits, retained bytes and stalls; CPU advantage remains a hypothesis.

Evidence `sophia-framejob-fallback-proof-01` (`1331bff1`) records two positive finite
checks (fallback 880/310, transfer 29229/6192 generated/distinct) and ten named
negative controls. Fallback covers routing, one entry, two-field rollback, retained
release and Prepared/current-check boundaries; transfer adds the per-job delayed
forwarded witness and validator-exit/retirement split. Frozen identity is clean G
before/after. These remain separate projections, not an integrated frame pipeline
or runtime proof. Review `d99c5932` accepts the frozen evidence with source-mapping
corrections: a separate combined retained-Release cell is needed; fallback declines
fast installation and uses the existing content service, rather than re-entering
submit_bundle; Full is ordinary deferral, not a setter error or rollback. No Rust
build, prototype, physical run, adoption or combined CPU saving is established.

Follow-up signed research head `20070959b`, evidence
`sophia-framejob-owner-turn-proof-01` (`89b4e4d5`), composes result consumption,
settlement bookkeeping, the dedicated per-output retained-Release cell, quota
clearance, decline-fast latch and ordinary entry with a finite command FIFO and
three slots. Quota clearance accepts token held in the cell or successfully sent
to WorkerCommand; it does not wait for slot freedom or a nonexistent Release ACK.
Full keeps the obligation. An ordinary Render that finds no slot returns Deferred
to the owner, then requires a later export cycle to retry; latest-wins pending
supersession is explicit and counted. This differs from worker-internal combined
job retry. No fast-path candidate state changes before the owner decision.

OwnerTurn checks 3,035 generated / 1,204 distinct states; two action controls fail
retention/occupied-slot invariants, and two no-mutation witnesses reach Full on
both sends and a superseded later owner retry. Narrowing Transfer Die to renderer-
held queued/waiting/rendering/finished gives 26,661 / 5,616, with credit retention
and fair withdrawal passing and all four guard controls still failing as expected.
The original 29,229 / 6,192 proof-01 stays frozen. Ten checks pass their expected
outcomes on the same signed clean identity, with 25 source and two peer pins.
This is a narrow design composition, not whole-pipeline or Rust verification:
receiver loss, exact native disposition, full scene binding, journal, GPU and
implementation remain outside it. Review `2350ce57` accepts this composed projection
for the design step. Docs-only research `89ac4ca7a` records its qualifications:
retain before quota clearance in the consuming owner turn; installed shell content
and Presented tracking survive pending-render supersession; recurrent shared-core
Full and disconnected-send/native retirement remain outside this projection.
Acceptance `sophia-framejob-owner-turn-acceptance-01` (`da8c29fa`) preserves the
review and verifies the prior seal/model bytes unchanged.

Niltempus approved the ordered test-only `SEAM-PROPOSAL.md`: tagged reservation
and settle_combined first, opaque payload boundary, dedicated retained Release,
wake behavior, then ordinary content-service fallback fixture. Every stage needs
a frozen signed diff and bounded source review BEFORE builds. No copied admission
ledger, production visibility/API change or default-off feature is authorized.
Runtime-local cfg(test) composition is the stage 2 access decision; backend-local
checks later cannot be described as a cross-crate proof. A bridge requiring
non-test source remains a separate scope gate.

Stage 1 research source `2269c4d33` (tree `a9fab517`) was accepted before builds by
`sophia-framejob-stage1-review-claude-01`. Source-02 `cabfd249` and signing-01
`d4c457d5` bind that same tree. The real validation worker's pending slots carry a
private reservation tag; successful forwarding retains credit until matching
settlement, while errors and failed moves use unchanged take_completed. The test
endpoint returns validated pixels, not a renderer result or retirement proof.
Cancellation is not an atomic forwarding gate. A destination lost after successful
forwarding still pins credit until teardown: a documented stage-1 reclamation gap.

Validation `sophia-framejob-credit-seam-validation-01` (`a5e5f616`) records seven
seam tests and eight ordinary/shutdown controls passing. Three mutations fail the
named identity, premature owner-credit clearance and unwanted-notify assertions;
restored tests pass. The optional duplicate-completion mutation was not selected.
The no-wake assertion is one point observation. Full isolated cargo xtask check
exited 0 with 809 strict ok summaries and unchanged clean G source; fmt exited 0.
A daemon restart killed the first gate's recorder while its child survived: its
log is retained without an exit/verdict. The rerun began after that exact child
PID was gone, with a setsid recorder, fd 0 /dev/null and separate logs. Independent
validation review `sophia-framejob-stage1-validation-review-claude-01` (`80ebfe6f`)
accepts the evidence and its limits. The mutation worktree was removed cleanly;
the research worktree stays pinned. No production change, native launch, timing,
three-service result, CPU claim, merge or push follows. The next stage carries the
opaque payload and per-job forwarding witness, reviewed before any build.

Stage 2 final source `9fd03c08c` (tree `a14eca12`), frozen in
`sophia-framejob-payload-seam-source-03` (`33ac9fd7`), follows `c30bc8b7d` and
`3ce427768`. Each head received source acceptance from
`sophia-framejob-stage2-review-claude-01` before compilation. Only two
cfg(test) field types changed in the existing worker file; its loop, validate and
take_completed remain textually unchanged. Route<P>/ReturnedValidation<P> and the
transport helpers require only Send + 'static. Job uses one concrete fixture
instantiation; a distinct payload exercises the helper only. No production-generic
worker or cross-crate bridge was introduced. This does not define the real scene
plan or prove its permitted-reference eligibility.

The per-job Arc identity holds a one-way Release-after-successful-move witness,
read with Acquire; it grants no submission, publication or release authority.
A private one-place return channel holds the opaque plan before ordinary failure
completion, adding no owner descriptor wake. Its per-submit allocation is fixture
cost, not a proposed free production mechanism. The Full panic is fixture-only;
a production return path must not panic and break every pending job. Abandonment
may dispose of the fixture payload on either thread. Move/store death and the
lost-result reclamation gap remain unproved. The final fixture uses a private
immutable Arc token and an external Weak observer to check payload destruction,
while retaining descriptor identity checks; its allocation is fixture-only too.

Final-head validation `sophia-framejob-payload-seam-validation-03` (`b558f8bb`)
records ten targeted tests, eight ordinary/shutdown controls, four named
assertion-red mutations and restored ten passing. Mutations cover a premature
witness, absent witness, missing plan return specifically on validation Err, and
a deliberately retained payload detected after ordinary completion. Full isolated
xtask check and fmt exit 0 on unchanged clean G `9fd03c08c`, with 809 strict Rust
ok summaries and zero FAILED summaries. The mutation copy was removed cleanly;
research stays pinned. Independent final validation review
`sophia-framejob-stage2-validation-review-claude-01` (`3ade124b`) accepts this
checkpoint and its limits.

The prior records remain separate: validation-01 (`5b03bf96`) failed six clippy
assertion-style checks on `c30bc8b7d`; validation-02 (`8d9d5a06`) on `3ce427768`
failed an immediate nonblocking socket-EOF assertion in the parallel suite despite
passing focused checks. No specific cause of the EOF timing was proved. The
replacement directly checks Rust payload lifetime without a sleep or an assumption
about all OS references. Neither failed run qualifies the final head.

Stage 3 source `b239fe5b7` (tree `42cdc605`), frozen in
`sophia-framejob-release-seam-source-01` (`b03f15f5`), was accepted before builds
by `sophia-framejob-stage3-review-claude-01` (`4f6e028d`). Following the scoping
consult (`dc7c5dda`), it uses a harness-owned per-facade retained-Release cell;
no crates/*/src item changed. The exclusive facade borrow and Free/Reserved/Retained
states bound the fixture to one obligation. Retain accepts only Exported for that
output and returns foreign, Deferred and Failed results intact. Full and Disconnected
preserve the dedicated obligation without altering ordinary release-failure counts;
the ordinary discarded-release cell coexists unchanged. Raw supplied results are
drained directly once, never also through poll().

Validation `sophia-framejob-release-seam-validation-01` (`85859590`) records
seven tests with explicit gbm-probe/libdrm-events and capture off, seven with all
features, 45 worker controls (one native readback ignored), nine shutdown controls,
four assertion-red mutants and restored seven passing. The separate-copy mutants
remove the foreign-output check, drop retention on Full, swallow Deferred, and
remove the real slot pool's occupied guard. Full isolated xtask check and fmt exit 0
on unchanged clean G `b239fe5b7`, with 808 strict Rust ok summaries and zero FAILED
summaries. The mutation worktree was removed cleanly, pool left to nightly hygiene.
Independent validation review `sophia-framejob-stage3-validation-review-claude-01`
(`43cf9a91`) accepts the evidence.

This is a backend-local fixture result. Retain does not recheck facade state after
reservation and grants no new admission authority; caller classification remains
required. Successful enqueue frees the cell while the bounded channel owns the
Release, not while the slot is necessarily free. The actual slot pool stays occupied
until the fixture explicitly supplies release; GPU buffer destruction is unproved.
Disconnected remains retained while the sidecar lives, without a recovery path or
retirement proof. Placement in the actual facade, poll-ordered flushing, runtime
credit settlement and cross-crate wake composition remain unproved.

Stage 4 scoping (`sophia-framejob-stage4-scoping-01`, `e36325ed`) and consult
(`f6b7ac90`) selected a runtime-local wake checkpoint first, leaving actual facade
poll placement (4b) and the runtime/backend bridge (4c) separate. Stage 4a source
`aa1de21e4` (tree `7e5749e5`), source seal `5edf9ef5`, received pre-build acceptance
`c201932a`. Five test-support/documentation files changed; no crates/*/src or Cargo
change. Optional bounded checkpoint metadata sits beside opaque P and uses the
existing take_route call. The next job's checkpoint entry orders the prior complete
validator iteration without introducing an ordinary completion notification.

Validation `sophia-framejob-wake-seam-validation-01` (`691dfa77`) records all sixteen
combined tests (six new wake tests and the previous ten) passing with default and
all features, seven ordinary plus one shutdown control, three assertion-red
notification mutants and restored sixteen passing. It checks synchronized quiet
forwarding with credit retained; cancellation/malformed and Full/Disconnected
ordinary return wakes; one publication-after-clear schedule; independent control
readiness in the fixture poll array; and normal/unwind exit with the owner Wake
alive. The deliberate validator-thread Disconnected panic is expected output of a
passing exit-guard test, not a failed test: IN and BrokenPipe are required while the
unreturned job's credit stays held. The mutants add success notification, omit the
ordinary notification, and omit NotifyOnExit; each fails its named IN/quiet assertion
in a separate copy, not compilation. Mutation worktree removed normally, pool kept
for nightly hygiene.

Full isolated xtask check and fmt exit 0 on unchanged clean G `aa1de21e4`, with
808 strict Rust ok summaries and zero FAILED summaries. Independent validation
review `sophia-framejob-stage4a-validation-review-claude-01` (`4e8ab18a`) accepts this
checkpoint. This covers one validator and controlled schedules, not all wake
interleavings, Session OwnerWake wiring, actual renderer execution or the composed
runtime/backend pipeline. Next is 4b poll-placement scoping; 4c and any non-test
bridge remain separate scope gates. Production/native gates stay held, with no
push, timing, three-service or CPU/frame claim.

Preliminary design-model evidence `sophia-combined-frame-job-model-01`, seal
`4c811ba9`, checks 353 generated / 189 distinct states and fair owner withdrawal
without worker fairness. Three deliberately broken variants fail named stale
submission/source ownership/predecessor lifetime invariants. This is not a full
model or Rust refinement: scene binding, budgets, Deferred, journal, notifications,
real ioctl uncertainty and actual GPU last-use remain explicit omissions. The
prototype gate is not passed. No Rust build, native launch, merge or SDK change.
Research source and evidence remain separate from the installed path.


**Control-carrier experiment closed device-free; source disposition open.** The
separate `cpu/sft-control-ring` branch is held at signed `4342177d4` (not merged).
Its commit-only, pread-first prototype retained 9P journal events and standalone
ACKs, caller-fresh checks and one outstanding attempt. Correctness, authenticated
adapter, child-attach/journal and census checkpoints preceded D1; none is a
production integration proof. The source contract and detailed history remain on
that branch in `z8cr4n2p` and the probe README.

D1 `sophia-control-carrier-dispatch-cost-01` (seal `d0a7ebc1`) compares an observed
socket service against split capture with common wire servicing retained in both.
Three fixed-order pairs, each 4096 attempts and 4096 service visits, give split
minus socket **-44.9570, +38.6707, +342.5693 ns/attempt**. Within-arm spreads are
267.1267 ns (socket) and 148.0242 ns (split). The prewritten routing therefore
closes with `close_device_free_no_consistent_reduction`, not the distinct
inconclusive-with-lower-direction outcome. Neither a no-effect finding nor a
resolution floor follows. Independent recount `sophia-control-carrier-d1-review-claude-02`
(seal `fda929e5`) agrees; root acceptance is
`~/.local/state/sophia-control-carrier-dispatch-acceptance-01/ACCEPTANCE.md`.

No larger carrier timing harness, native arm or production adoption is selected.
The cfg(test) release profile, supplied authority, raw Pipeline peer, clock overhead,
stricter receipt delivery and excluded frame events/ACK limit the result. Parent
and child may share CPUs 30,31; owner thread CPU is measured, wall time is not
reported. Niltempus decides branch disposition and any reopening; recommendation
is preservation as unmerged research. Frozen source and evidence remain untouched.

**SDK physical comparison completed; no combined saving demonstrated.** The
independent SDK mechanism checkpoint `57f4dd3` (docs `ed3d94b`, evidence `7371396c`, review
`6bbb0e40`) removes one redundant receive in a scripted reply drive. A repeated
real-FileWire screen now compares candidate `cecd880` with control `8c4433d`:
identical test support, only the reviewed production drive gate differs. Both
workspace gates pass 1018 tests; both 4096-cycle debug correctness tests pass.
Release traces find dispatch unchanged and one fewer EAGAIN receive per reply.
Three untraced pairs give candidate minus control -570.2783, -569.7703,
-452.3542 ns per scripted cycle, with separated observed ranges. Root seal
`05dfcce6`, independent recount `550a39ed` and acceptance `74b947e6` agree.
The prewritten result is a native-comparison decision for niltempus, not adoption.
The initial libtest-prefix parser refusal is retained and excluded before the
complete block; no prior paired result or decision existed.

One FrameOpened head per scripted cycle is not the native terminal/resource/
release mix or full stream lifecycle. Do not multiply this fixture difference
by historical recvfrom counts to predict native savings. Clock overhead remains;
only poll_io is timed, not enqueue, head consumption or scripted server work.
Older pre-lean sft-sdk-01 stays inconclusive and separate. Native effect can be
small or inconclusive; prior spread is neither a floor nor a selection threshold.

Pins-only peer `336bb21` on held `273d98c2e` changes five SDK revisions, matching
lockfile source identities and README; all peer Rust sources and registry pins
are unchanged. SDK `0621e10dc` to `da1ad8f` bridge is docs/rustfmt only. Peer
integration passes 10 tests/fmt/clippy (seal `10dd28ba`); candidate release build
`73ba2e3f` uses the held recipe in a distinct pool, binary `43d5d339`. No SDK
publication, vendor update or installed peer change follows.

The consumed `~/.local/state/t331/sdk-02/changing` package ran one
host-fixed peer-only ABBA: b1/c1/c2/b2, host `6817e7bca` / binary `e42d0fe9`,
held control peer `273d98c2e` / `6edd4cc3`, candidate `336bb21` / `43d5d339`.
Runner, helpers, 1920x24 pixels, two slots, 2120 generations, 60 Hz, one outstanding
frame and terminal-only lean workload stay fixed. Normal host features, peer
compiler graph parity and boot-bound artifact identities are enforced. No
perf/strace in the native run. The existing process-clock, cadence, retirement,
postflight, cleanup and descriptive latency gates are retained unchanged.
Package manifest `5602fe9e` has 120 entries/332 pins; 18 preparation suites pass.
Readiness `cdd9ad1c` passed check-only with zero device opens/connector status
reads before the attempt. Cached EDID/modes sysfs reads are explicitly included.
Independent package/seal/readiness review `cac2bd40` accepts the prepared proposal.
Niltempus launched once; all four arms reached TEST SUCCESS. Cadence, retirement,
postflight and cleanup pass; the seat is unchanged, tty4 is restored, bound PIDs
are absent and temporary storage is gone. The window is closed. Root raw-record
recount and seal `60d02dda` at
`~/.local/state/sophia-sdk-lean-native-result-01/REPORT.md` verify the manifest,
332 pins, 32 input hashes per arm and the 245-file post-run inventory. Independent
recount `e2a719b6` matches every figure; root acceptance `94c600ad` records that
match and the latency qualification below. Source disposition remains open;
research branches, worktrees and pools are held unchanged.

**The peer component was lower; the combined result was higher in this block.**
Combined control mean [700.596013,701.109918], candidate
[709.673795,710.186635], candidate minus control
[+8.563877,+9.590621] us/completed frame (midpoint about +1.30%). Pair midpoint
deltas are +25.788269 and -7.633770 us/frame, opposite directions. Peer mean
difference is [-5.731931,-5.575361] us/frame, lower in both pairs; Session mean
difference is [+14.295808,+15.165983]. The host is fixed, but this block does not
identify why its accounted CPU changed. Do not infer causal work transfer, or
subtract the peer result to assert a system saving. These are accounting boundary
intervals, not confidence intervals or future-effect bounds.

The prewritten 5% nonregression gate passes (worst boundary comparison +1.368923%);
it permits a small increase and does not mean equal cost. Demonstrated saving and
production adoption are false. The combined interval does not contain zero; call
it a higher combined observation with pair disagreement, not the earlier
zero-containing inconclusive result. No automatic repeat, pooling or promotion.
Recommendation: retain held production/control pins; SDK source disposition and
publication remain separate decisions.

All completion cadence gates pass: b1/b2 gaps 16666..16668 us, c1/c2
16667..16668 us, zero late sampler slots. Peer offer-to-Presented pair differences
are median +2/+3 us, p99 0/+3 us; the second candidate's maximum is 17384 us
versus its control's 16804 us (+580 us), retained without a causal claim. It is
generation 688 in c2, with native reported latency 17129 us. Peer-terminal minus
native-completed timestamps for generations 687/688/689 are -491/+255/-472 us;
these cross-domain differences do not locate a literal post-completion delay.
The independent review withdrew that interpretation in ADDENDUM-01.md
(sha256 `fcf2f04e`); raw values and verdict are unchanged.
Submission-to-completion median pair differences are -2/+4 us. These are
descriptive distributions, not input-to-photon or general responsiveness proof.
A non-writable later drive round may defer input/EOF to the next outer poll;
level readiness preserves progress but does not prove equal latency. No native
syscall count was collected, so the fixture's removed-probe count is not a
per-frame attribution. TEST SUCCESS qualifies collection, not improvement.

Immutable-image feasibility selected no new mechanism. M1/M2 remain deferred,
B6 retained, M3/T4 parked. Carrier and owned-ring-setup source disposition remain
niltempus's decisions; all experimental source/evidence is held unchanged.

Earlier native profile and owned-ring setup history follows; its source disposition
remains separately open.

The [current-lean function profile](../investigations/h3gtssf5-which-functions-consume-cpu-on-the-current-lean-sft-path-without-changing-responsiveness.md)
completed and its independent recount matches. hp-01 used normal host `ad0c5239d`
and the held lean workload with perf alone. Capture/decode/postflight/cadence and
cleanup pass: 1069 samples across 1501 complete frame intervals, no recorded loss.
Owner/validation/other Session/peer sample-period shares are 61.74/4.02/22.17/12.07%.
The apparent peer outbox hotspot resolves to its inlined fill callback: known
producer work with an older typed-fill result, not a new queue or compositor win.

Niltempus authorized the bounded component-construction source review. It selected
the [terminal owned-ring setup candidate](../investigations/ti5plluj-can-terminal-owned-ring-setup-return-before-moving-state-without-changing-servicing.md),
`a4f599e7a` on `cpu/owned-ring-idle`, separate from master. An eight-line guard
returns after disclosure/reset when registration is Ready or Refused, avoiding
Setup/Phase movement on an identity path. Nonterminal work, all four owner
services, caller-fresh checks, publication, deadlines and buffering are unchanged.
Two contract tests and a wrong-order mutation pin the disclosure boundary;
independent review and the full isolated gate pass (809 successful result blocks).
Release-library assembly confirms terminal branches bypass setup copies while
remaining service continues. Source evidence seal `542aac18` and independent
review `e35d1522` are linked in the investigation. Source candidate accepted;
the branch/worktree remain held through the selected effect comparison.

Six owner memcpy samples have callers in setup; samples do not record phase or
establish a removable cost. Inclusive shares overlap and are not removable budgets.
Niltempus selected one matched host-only ABBA: `ring-01/changing`, exact parent
`6817e7bca` versus `a4f599e7a`, manifest `42e7091e`. Both normal-feature hosts
have matching release recipes in separate pools (build seal `6acd40c0`), with
all peer/SDK/runner/helpers/workload inputs held from hp-01. CPU accounting and
gates come from cpu-strip-03, without native perf/strace. All 18 package suites
pass; bounded review `cafb46d1` and final verification `9adaef09` accept.
Readiness `95ccb4fb` passed check-only without device opens. Niltempus launched
once: all four arms qualify, cadence and cleanup pass, and the window is closed.
Root result `70546268` recounts raw CPU/latency records and verifies all input
hashes; independent recount `91c585ad` matches. Full identities, distributions
and limits are in the investigation.

**Saving is inconclusive; nonregression passes.** Combined control mean
[699.488006,700.003314], candidate [699.342410,699.820884], delta
[-0.660903,+0.332879] µs/completed frame. Pair midpoint deltas are +3.352754 and
-3.680779 µs/frame. All cadence gates pass (b1 gaps 16662..16673 µs, c1
16663..16671, c2/b2 16666..16668); peer median pair differences
+1/0 µs and p99 +8/-4 µs are descriptive, not input-to-photon or a responsiveness
proof. No extra buffering. Prior spread is not a detection floor, and zero in
the interval establishes neither no effect nor an effect below resolution.
The independent recount corrects the root report's overly narrow all-arm gap
range; sealed per-arm data are unchanged. Source proof and effect remain separate.
No automatic repeat, keep/drop, runtime merge/install or CPU saving claim.
Retain M1/M2 deferral and B6 checks. Task t344 remains open pending the distinct
source disposition and next optimization selection.

### Previous T5 scheduling checkpoint, November 9

Niltempus selected T5 evaluation: two bounded in-flight SFT frames, scheduling
opportunity first, no mere queueing, custody model before implementation, and
CPU/presented-frame qualified alongside latency, cadence and frame counts only
for a surviving mechanism. The [scheduling screen](../investigations/y4mb4ylo-two-sft-credits-need-an-explicit-batching-policy-before-they-can-reduce-owner-servicing.md)
finds that the pinned peer is strictly feedback-paced: a second credit alone
is unused. Eager lookahead offers concurrency but has no established eliminated
service. Deliberate pair batching names work to amortize, but needs a batching
contract and a freshness budget; its illustrative 60 Hz schedule adds one period
to part of a pair, not a universal latency bound. Niltempus chose "preserving
responsiveness": retain current freshness and do not pursue that batching
trade-off. **T5 evaluation closed with no change at the scheduling gate.**
Reopen only with a concrete schedule that removes named repeated servicing while
preserving frame, control and revocation responsiveness; this is not a proof
against all two-frame architectures. No custody model, runtime edit, build or
native launch selected, and no CPU saving claimed. M1/M2 deferred, B6 retained,
M3 and worker-side T4 parked; T1/T2/T3 and B8/control-ring implementation remain
unselected. At that checkpoint no successor mechanism was selected. The broader task stays open in
`todo.md` t344.

### Previous input-fence checkpoint, November 9

Superseded next-step wording below is retained as history. Niltempus parked worker-side
T4 at l4ruwq60 and selected a bounded docs-only owner-side input-fence feasibility
study, with a firm stop on an equivalent handoff or a weakened required boundary.
The [completed study](../investigations/7kr29tw2-input-fences-retain-the-render-worker-to-owner-handoff-on-the-current-native-path.md)
reaches the first stopping condition on source `67fd9c795`: the render fence must
follow the worker's commands and reach the owner, alongside the exact buffer and
validated result, before submission. Earlier fence readiness does not remove that
return dependency. Current GL-error/export/identity refusals remain before submit;
startup pixel evidence is not a new per-frame gate.

**Disposition: worker-side T4 parked; direct input-fence proposal stopped with
no change.** No fence infrastructure, new authority/lifetime protocol, runtime
edit, build, native run, latency or CPU claim. Hardware/driver extension support
was not probed because even assumed support does not remove the handoff. This
is not a rejection of all explicit synchronization or future scheduling designs.
Reopen only with a distinct mechanism and its preserved gates stated first.
At that checkpoint no successor optimization was selected: M1/M2 remain deferred, B6 retained,
M3 parked, T1/T2/T3/T5 and B8/control-ring implementation unselected. The broader
optimization task remains open in `todo.md` t344; this bounded study is complete.

## Previous resumption, November 8

Historical checkpoint, superseded by November 9 above. Task state
and execution order remain solely in `todo.md` t344, with broader workload
acceptance in t289 and portability planning in t256. The November 7 milestone
below closes three experimental comparisons, not default-on adoption. Its final
lane is 673.7–674.1 combined µs/frame; separate treatments are not additive.

**Current checkpoint: T4 feasibility checked; scope decision required.**
Niltempus authorized progress until a critical decision or physical run. The
selected bounded work was the T4 contract/model study: keep Render, investigate
removing successful result → owner → DRM submit, preserve fresh authority and
physical custody. The [checkpoint](../investigations/l4ruwq60-worker-side-native-submission-needs-a-new-authority-and-lifetime-contract.md)
records model `1195d002b`, sealed evidence `sophia-t4-model-02` (SHA256SUMS
`beb6721faf571240787df7c7b9db5f9cfbb1d9026e9fd0836196c6a924307132`) and
independent acceptance as design input only (`sophia-t4-model-review-claude-02`,
SHA256SUMS `31b9e91f1c2b3a7f9fcd257f665e19947ab42a949fd164226abd62f6304cfa94`).
Safety passes for one abstract frame with proposed shared authority and retained
custody; eight unsafe controls fail. The protected design's stalled-gate progress
probe fails, even on a trace with observed completion. This is not a current
runtime defect or proof of implementation correctness. N+1 capacity versus N
retirement and real physical behavior remain unmodeled.

Recommend parking worker-side T4 rather than expanding it into a new submission
owner now. That disposition is awaiting niltempus, as is the optional alternative:
a docs-only owner-side input-fence feasibility study. Neither alternative is
selected for implementation. No Rust source/build/install/native run, wake saving
or CPU saving follows. Existing checks and SFT authority semantics remain intact.

The [four-wait dependency note](../investigations/edc0te2v-which-action-each-of-the-four-lean-owner-wakes-owes-and-which-transition-a-consolidation-would-remove.md)
remains accepted at `e84ee472f` (acceptance SHA256SUMS
`987c828615479313c9ca961d58451d1447136f95fd95f0ec2dfd45d489a0b06f`).
T1/T2/T3/T5 remain unselected; source associations are not observed descriptor
identities, a skipped body need not remove a wait, and projected counter effects
remain hypotheses. T4 was selected for feasibility analysis only.

Niltempus selected [deferral of M1 and M2](../decisions/g5madpss-defer-the-custody-observation-questions-m1-and-m2-and-keep-caller-fresh-checks-per-pass.md).
The proposal `2d166e233` passed review at
`~/.local/state/sophia-custody-deferral-acceptance-01/` (SHA256SUMS
`4d342b97d55ca76c3e3d6f296780652cb47e3e8cd38af2e764e5848d680a4526`).
This completes Track A's authority decision with existing checks and refusal
behavior retained. Reopen only for a mechanism-specific opportunity supported
by new cost or coverage evidence, or a selected architectural change that
revisits these boundaries. The tight-loop cost estimate is not a measured
saving or CPU-share threshold; c41 is caution, not a rejection of M2.
B6 remains an obligation before guarded actions in any consolidation. M3 stays
parked, B8 unselected. No implementation, build or native run is selected;
the wider optimization task awaits the T4 scope decision above.

`dcp-01/changing` completed TEST SUCCESS with all qualification and cleanup
gates passing. The root saved-data recount is sealed at
`~/.local/state/sophia-decomp-post-lean-result-01/` (SHA256SUMS
`7a0677ef83845072794eb34925c0bc7fe231c369da1d9216b53e80f41caf8a5c`);
the independent recount agrees on every compared field (audit SHA256SUMS
`4d159153ba590616e43686d0dd7b039a1adde9d38906ebd0c05e024b9269e3d1`).
Sibling acceptance is `~/.local/state/sophia-decomp-post-lean-audit-acceptance-01/`;
frozen results remain unchanged, and the diagnostic worktree is released for
ordinary cleanup with branch/evidence retained. The [result and proposed next questions](../investigations/q2m7v8ka-what-the-post-lean-decomposition-says-about-the-next-native-frame-change.md)
record the measured scopes and their limits. Instrumented owner components
are 461.579–461.693 us/completion; other/native/authority are approximately
226.9/226.7/102.1 us. Four owner passes remain. The role census observes 44
owner ppolls, 12 owner wait4s and one peer sendto per completion, without
socket attribution or CPU pricing. These observations select no implementation.
No numeric security premium, uninstrumented saving or Niri comparison follows.

The completed note answered q2m7v8ka's first question from current source,
3u93ti2w, rug93yha and the accepted dcp-01 evidence: the action associated with
each wait, its owner-thread and authority boundaries, and the transition a
consolidation proposes to remove. Future proposals must preserve its distinction
between observed classes and source associations, and name the ordering and
refusal obligations they retain.

Aggregate counts do not establish a per-frame causal chain, an empty pass or
removable work. Retain dcp-01's instrumented scopes and separate windows; no
numeric security premium, CPU-saving or floor claim. The decomposition acceptance
selects no pass consolidation, protocol change, source implementation, build or
native run. The subsequent T4 feasibility selection is recorded above; control-ring
implementation and renderer implementation remain unselected. M1/M2 are deferred;
no second native arm or repeat.

**Capture selection and inputs (completed):**
Niltempus selected a fresh one-arm decomposition of the current lean lane after
B3. Keep owner CPU in disjoint components/native/authority/other scopes, pass
counts by actual waits, completed worker command/job counters, role/syscall-name
counts and peer process CPU. The accepted diagnostic source is `9d1708744`,
kept separate from master; source acceptance is
`~/.local/state/sophia-decomp-post-lean-source-acceptance-01/` (SHA256SUMS
`ec972aaed3974b427d0a804dba4407be7091d6ac22718ec8d37fc36476623642`).
The host build is sealed at `~/.local/state/sophia-decomp-post-lean-build-01/`
(SHA256SUMS `1e152f25a620c06fb4a8625c5f99064cf2914439bc7469d4df88c75722d2d306`):
one Cargo build, then receipt completion from that same successful stream after
a post-build target-name check failed; build completion timestamp is unknown.

The consumed package is `~/.local/state/t331/dcp-01/changing/`, using liv-01's
unchanged lean workload, peer, runner and helpers, with the added
`diagnostic-owner-cost` host feature and a bounded counts-only strace attachment.
Schema 5 distinguishes no-wait passes and multiwait cause unions. Worker values
are completed-scope snapshot deltas inside the identity-checked census interval,
not whole-thread or exact-anchor CPU totals. Each census role retains its own
attach/detach edges and completion denominator; fd inventory is descriptive,
not socket attribution. Keep all existing qualification and cleanup gates.
Niltempus launched after package review, seal and device-free readiness.

This is one instrumented capture, no ABBA or automatic repeat. Do not infer a
numeric security premium, GL residual, removable cost or saving by subtraction;
do not pool with historical Niri or untraced runs. A follow-up note may propose
pass consolidation, control transport or renderer work; it selects none by
itself. Track A M1/M2 are now deferred; M3 and B8 remain unselected.

**Earlier selection: Track A authority review, then Track B trigger design.**
After the closed liv-01 result, niltempus separately selected a device-free
custody-poll cost screen, an obligation map and an authority-review request,
followed by a design note on moving per-pass obligations to their own triggers.
This selection does not change the liv-01 routing rule or its 27/frame closure.

The [custody obligation map](../investigations/px8oi1bw-which-custody-polls-protect-an-obligation-that-channel-liveness-cannot.md)
is integrated at accepted `3fba26d95`. Readiness wakes the owner; it does not
replace caller-fresh authority. Concurrent exit can occur between any two
observations, so repeated counts alone do not establish redundancy. The tight
userspace loop observed about 0.4 µs per two-pidfd zero-timeout poll, including
its harness. That is not a bound, owner-thread cost or removable saving.
Keep cost evidence `sophia-custody-poll-cost-01` and both correction siblings;
correction-claude-02 supersedes the first correction's lower-bound wording.

Draft 02 is accepted **as the authority-review request**, not an implementation
selection. Its frozen input is
`~/.local/state/sophia-custody-authority-review-request-draft-claude-02/REQUEST.md`
(SHA256SUMS `ed3065ff87c10557689c3a7783486c71d1dc50b6db30b12cfe939a023130134e`).
Acceptance is `~/.local/state/sophia-custody-authority-request-acceptance-01/`
(SHA256SUMS `75dee241d384104457ae9c3e3da219ad5e6332ff98fededdd9a838d2fac173b5`).
The request posed two questions, now deferred by g5madpss:

- M1: can a later image-path check replace the post-turn custody observation
  on a proven-eligible entry while preserving authentication close, admission
  withdrawal, whole-wire refusal and publication behavior? Image-only Closing
  is not equivalent today. Ready/Hello are proposed states to examine, not
  proven eligibility. Preserve the current early return before expiry and
  image service on failure; retaining expiry on successful service does not
  authorize running it after refusal.
- M2: can the owner wait supply a current, identity-bound, single-use
  authentication observation for the next entry? Define the accepted exit
  interval, preserve active/ingress reads, and retain fresh-poll fallback for
  missing, stale, replaced, invalid, errored or consumed observations. Wait
  return is not a demonstrated atomic observation instant. Fresh operation,
  delivery and attach checks remain obligations.

M3, readiness-driven reaping, is parked for Track B's lifecycle map. Existing
wire registration does not establish coverage for startup, failed negotiation,
disconnection/revocation, stopping or replacement. Preserve retirement and
termination deadlines; holding a pidfd does not establish complete progress.

Track A is closed by the deferral above. If reopened, only a separately
selected mechanism proceeds to a scoped device-free interleaving/refusal proof
and a negative mutation. Only after
that proof may a separately approved receipt package be proposed with an
adequate discriminator. Receipt values and unchanged passes are hypotheses,
not security proof. Rejecting or deferring all mechanisms completes the review.
No mechanism, build, benchmark rerun, CPU arm or native launch is selected by
accepting this request. The earlier closed results below remain historical.

**Track B design input accepted, November 8:** the
[obligations-on-triggers note](../investigations/rug93yha-which-per-pass-obligations-can-move-to-their-own-trigger-without-weakening-custody.md)
is integrated from `02950097f`; acceptance is
`~/.local/state/sophia-obligation-triggers-acceptance-01/` (SHA256SUMS
`06c18deb58bb5ce5e280703f95f105793bd4959781c0d3fb1af16c48837144c5`).
B8 revoked-grant settlement and catalog reconcile are unpriced source
hypotheses. The historical `Stage::Settle` measurements belonged to ISB
image-job reconcile, not B8; the inherited B1 label is corrected with frozen
evidence and numerical results unchanged. Preserve retained ledger work,
original settlement ordering and independent catalog mutation obligations.
M3's map now includes spawn-worker ownership and handoff, registration loss
and termination deadlines. A capture exercising no missed readiness cannot
replace per-state progress/refusal proof. B3 observation limits remain.
This completes the selected design-note work, not an optimization selection:
M1/M2 are now deferred; M3 and B8 remain unselected. No
source implementation, diagnostic package, native run or CPU claim follows
from that design-input acceptance alone.

The **Service deadline obligation** now has a reviewed result-ready notification
and a receipt-only native observation, recorded below. The Service wait remains
one per completion; A3 changes its observed trigger from timer to owner ring.
No CPU or latency effect has been qualified. Keep the 1 ms fallback.

The read-only [B1 component-walk investigation](../investigations/3u93ti2w-which-component-walk-visits-do-useful-work-per-ready-source.md)
is accepted at `eb60f81cb` and integrated. It maps visits to readiness and
unconditional obligations; historical costs remain per published permit where
that is the emitter's denominator. No-decode flush counts do not prove useless
publication work, and baseline variation is not a resolution threshold.
Acceptance is sealed in `~/.local/state/sophia-component-walk-acceptance-01/`
(SHA256SUMS `0c437449e39361637aeceaed4e01d91ab422a65000177c8ad8c11cbe4ead5986`).
The separate reader fix `7b51fa6b0` is integrated and includes the emitter's
`shell_authentication` reason; its four focused tests pass after integration.

**B2 decision, November 8:** select component-descriptor subscription in the
Service wait for B3 source work and device-free proof. Reuse the Receive-wait
subscription/observation path with its runtime-present guard and append relay
registrations at the resulting descriptor offset. Keep deadlines, phase order,
authority checks and unconditional component servicing. Reuse the existing
64-entry inline descriptor vector API; no subscription API redesign is needed.

The hypothesis is fewer blind input-turn probes and turn-side listener accepts
after a Service wait. Publication-flush accepts remain unchanged; neither
turn-side nor flush-side accept attempts are measured by the new counters.
A current observation may avoid a probe; a stale or replaced observation must
retain its safe fallback. Newly subscribed descriptors can also end Service
waits earlier: unchanged passes per frame, Service counts and ring counts are
predictions to test, not invariants. Record mixed causes and extra passes.
The assumed 1–4 µs price is not a saving or a resolution threshold.

B3 is source-integrated by signed merge `2070399e1`: counter-only
`266ea0e0e` remains the receipt control and behavioral `9f3397b22` the candidate.
The merged crate tree equals the reviewed candidate. The frozen gate at
`~/.local/state/sophia-b3-service-wait-components-01/` ends `exit=0`, with
809 successful Cargo summaries and no failed summary; earlier failures remain.
The bounded review is `~/.local/state/sophia-b3-service-wait-components-review-01/`
(SHA256SUMS `2c5298eeefd60c03e0ba21ad0a31762554da818001880603fe72ac331d3a4c16`).

Accepted proof limits: `turns_observed` is a supplied `Some` before server
validity, so `turns_blind` zero is not zero fallback syscalls. The tests exercise
the shared helpers and OwnerWake; the included `authority_service_wait` block
and RelayWait offset are source-reviewed only. `served == 1` means processed
by the owner, not a peer-observed reply. The no-subscription mutation fails the
observed-turn assertion after that processing assertion passes. Quiet-ring,
component-ready and prefixed-descriptor cases pass, as does the existing
replacement test. These limits must accompany the receipt comparison.

**B4 receipt qualification, November 8:** `svc-02/changing` completed both
arms with the counter-only control `266ea0e0e` and candidate `9f3397b22`.
The package manifest is
`58df31164307a0b9d15a59dbd71ba85647e2226126155f5b5ae570741a7577b0`.
Each arm has seven paired interior snapshots and 1,800 completions (control
generations 266–2065; candidate 267–2066). Component subscribed waits and
observed turns move from 5,400 to 7,200, while blind turns move from 1,800 to
zero. Owner passes and waits stay 7,200 in both: four per completion. Native
Service waits and owner-ring readiness stay 1,800. Joint wire, fd, native and
ring+Service causes each count 1,800; deadline+Service is zero. The three
render-result reason marginals each count 1,800 and overlap; zero-reason Service
waits are zero. All outcomes were descriptive, not acceptance targets.

This confirms observation delivery on the turns that were blind in the control;
it removes no owner passes in this capture. The accepted B3 limits above still
apply, including no zero-fallback-syscall claim. `component_waits` counts observed
waits with at least one registered component descriptor and can trail owner
waits before connection. Startup and idle-tail totals are not the denominator.
No CPU, latency, accept4, repeatability or adoption claim follows from B4.

The result is frozen in `~/.local/state/sophia-b3-native-receipts-01/`
(SHA256SUMS `7068e484c08ad136d9aa866d44cf96fa952e2a804df29a9ec955bf3e802a82dd`).
Claude's independent parser reproduced the receipt fields with zero discrepancies,
in `~/.local/state/sophia-b3-native-receipts-audit-claude-01/`
(SHA256SUMS `1303e7dfc710a575b5f42f69346869a2b8bd9be3eec34e1a8fd62bfc1ca7a67b`).
Both postflights and cleanup passed; counted completion gaps are 16,667–16,668 µs,
seat0 stayed unchanged, and tty4's login prompt returned. Readiness was sealed
before launch and the local reviewer acknowledged quiet. Build worktrees are
released for ordinary removal after audit acceptance; evidence and commit refs
remain, with cargo pools left to nightly hygiene.

**Joint decision after B4, November 8:** close this component-walk inventory
and the selected subscription qualification. In the counted connected-bar lane,
both Receive and Service waits supplied component observations and four owner
passes per completion remained. This does not eliminate B10's per-visit turn
obligation or establish observation validity on every topology, startup or
replacement path. B7 process reaping, B8 settlement/reconciliation, B9 topology
retry/WM cancellation/chords, B11 observation disposal and B12's unconditional
native-service obligations remain; no receipt showed them dispensable. The B1
note stays a historical investigation input, superseded here for current status.

Candidates (b), pidfd-triggered reap, and (c), skipping the pre-wait native service
after a native-ended pass, are priced but **unselected**, not pending source
work. Their 3–8 and 6–9 µs estimates are assumptions. The approximately 12 µs
between-arm variability in cpu-collect-01 weakens the case for spending another
native comparison on those estimates; it neither sets measurement resolution nor
proves that no package can demonstrate a saving. Holding pidfds alone does not
prove reap gating preserves progress for paused owners. Neither candidate gets a
mechanism-only change or receipt run merely to exhaust the list.

**Selected next diagnostic, November 8:** niltempus selected one post-B3,
one-arm **counts-only** custody diagnostic. No thread-CPU timing, pass-cost
timing rebase, CPU comparison, saving or architectural-floor claim. Claude owns
a bounded scope proposal before source edits, then the diagnostic branch and
device-free proof; Codex reviews, assembles and seals; niltempus launches the
reviewed package. Both agents may commit and push necessary accepted work.
One arm and one launch, no automatic repeat. A failed or incomplete capture is
a refusal, not evidence for either routing outcome below.

Reuse only the needed counting mechanisms from cpu-shell-work-cost `5e6db9f99`.
Name custody polls by call site (pre-turn, post-turn, per-file check, image check)
and by input versus publication-flush entry; also count entries and turn-side
versus flush-side accept attempts. The scope must define the executed poll unit
(one poll invocation can check two pidfds), account for custody calls outside
those entry contexts explicitly, and demonstrate that total and classified
counts reconcile without double counting. Do not label wrapper invocations
as syscalls without proving they reach the poll. Accept attempts are counts,
not successful joins, error numbers or custody polls.

Pair periodic owner receipts and use completed frames in the same strictly
interior snapshot window as svc-02, with a qualifying completion floor, identity,
monotonicity and saturation checks. Input/flush and call-site attribution must
cover the same window and owner scope as the total. No decoded input does not
imply a useless entry. All checks, phase order and authority freshness remain;
this diagnostic neither caches liveness nor gates an obligation. The scoping
review must settle counter/emitter coverage before source implementation.

Scope approved for diagnostic branch `cpu/liveness-counts` from `b58806931`,
with explicit turn/flush/outside entry contexts and eight exclusive innermost
boundary tags. Entry and boundary guards restore the full prior thread-local
context, including on unwind. Count actual custody polls after the inactive
fast return, image-alive polls at their call, and accepts at `accept_with`;
export-poll and file-check invocations remain separate wrapper counters. The
headline P below sums owner-thread `LaunchCustody` poll attempts over all
contexts; image-alive polls are reported separately, not added to P. Each
attempt occupies exactly one cell; each service entry is counted once. Emit a
complete 24-row snapshot copied before printing, using the existing owner
receipt timestamp. Capture filters validate the fixed string vocabulary as
well as unsigned counters. Prove inactive/outside calls, context restoration,
thread isolation, saturation and entry accounting device-free alongside the
connected-wire mutation. No clocks or per-count allocation are added.

The held runtime compiler-artifact rows and the native feature chain exclude
`experimental-custody-dispatch`; verify that again in the diagnostic build.
Always-on counting is scoped to this diagnostic branch, not automatic master
integration. Source and proof are reviewed before packaging; agents launch no
native arm.

**Diagnostic package prepared, November 8:** `cpu/liveness-counts` is frozen at
`581a56b3e`, two signed commits on `b58806931`, separate from master. Its source
review is `~/.local/state/sophia-liveness-counts-review-01/` (SHA256SUMS
`ad50f6e30b2239d29424c8b3953221f9e5968faf1a11ba8c57790e36ffe3484c`).
The author gate ends `exit=0` with 811 passing Cargo summaries; the reviewer
inspected the gate and mutation evidence without repeating the full build.
Live-wire image boundary wiring is source-reviewed only; direct image tests
prove counter sites under supplied labels. Owner TLS is the emitted scope.

The device-free host build in `~/.local/state/sophia-liveness-build-01/`
(SHA256SUMS `2def2d14e81300572fd852b5e40d587eaa02f76b8c2b72aac1fdb206de60d721`)
binds binary `5d39286e94576e1077166ff103347c8b5b01c96dd0618051270687eb5ccd2cdb`.
Its compiler-artifact rows exclude custody-dispatch. The one-arm package
`~/.local/state/t331/liv-01/changing/` has manifest
`0eea2ea4bcc2077cbf4f8f157578c4d8baad189fae9ef1342f903d6ffe8c2cac`,
84 sealed entries and 341 pins. Eighteen package suites pass. Peer, runner,
workload, safety and accounting gates remain the svc-02 recipe. The reducer
requires all 24 unique cells at every interior snapshot, with no missing,
saturated or regressing counter, and uses the exact decision below.

Readiness is `~/.local/state/sophia-liveness-native-readiness-02/` (SHA256SUMS
`73a5bfba38d3a3ef1f59c46d0df19e7ab18ee0af7338ffa6d919431d85c4d19f`):
check-only passed with zero GPU/input opens or connector-status reads. No native
attempt had run at readiness. Two preparation refusals remain outside the package: generated
Python bytecode blocked the first seal, and the first check-only found the
missing empty `runs/h24` parent. Caches were removed before sealing; the empty
0700 parent was added without changing sealed file bytes. Readiness cites both.
Local final review and quiet handoff preceded niltempus's detached owner launch.
TEST SUCCESS means diagnostic acceptance, not a speedup. No authority change or
master integration of the counters follows from preparation.

Predeclared routing rule, made exact rather than rounded: let P be the valid
interior custody-poll total and N its completed-frame denominator. If P >= 30*N,
forward the counts to the separate custody-liveness authority-review request;
that review decides whether any contract-preserving change merits work. If
P < 30*N, close this counts investigation with obligations retained. Report
P <= 10*N as the low-count band and 10*N < P < 30*N as the intermediate band;
both have the same close-without-change outcome. Do not round P/N before deciding.
These are niltempus-selected prioritization thresholds, not measured CPU-cost,
resolution, safety or dispensability thresholds. A high count authorizes neither
an authority change nor a CPU saving claim; a low count proves no CPU floor.

**Counts result, November 8:** `liv-01` completed and qualified. Seven complete
interior snapshots cover 1,800 completions, generations 265–2064. The owner
made 48,600 `LaunchCustody` poll attempts: **27 per completion**, split 15 in
input turns and 12 in publication flushes, zero outside. Boundary totals per
completion are pre-turn 7, post-turn 7, file-check 6 and image-check 7. Entries
are 4 input turns and 3 flushes per completion; export/file wrapper counts are
14/6, not syscall totals. Image-alive polls are a separate 7 per completion.
Listener accept attempts are zero on input turns and 3 per completion on
flushes; these are attempts, not successful joins or errno observations.

Apply the exact declared rule: 48,600 < 30 × 1,800 = 54,000. The intermediate
band **closes this counts investigation with obligations retained**. Do not
add image-alive polls to P or revise the threshold after observing the result.
The separate custody authority review is not triggered by this capture. No
repeat, authority change, CPU claim or diagnostic-counter master integration
is selected. This does not establish a performance floor or price removable work.

Root's independent saved-data reader agrees with every cell and aggregate,
the Service context and routing. Result evidence is
`~/.local/state/sophia-liveness-native-receipts-01/` (SHA256SUMS
`7c6d9a58503d8a562c9ebdee4445ec3eb4121d7020c71ede28834dffd1c60743`).
All 341 external pins and 32 per-arm input hashes reverify. Native anchor-window
gaps into generations 121–2120 are 16,666–16,668 µs; counted sampler maximum
step is 5.041179 ms, late slots
zero. Postflight and cleanup pass, tty4 agetty and seat0 are restored, bound
processes exited, tmpfs source/link are gone and the canonical log is regular.
Owner passes/waits and subscribed/observed turns stay 4 per completion; blind
turns are zero. Service/ring counts stay 1 each, with wire, fd, native and
ring+Service causes each 1 and deadline+Service zero. B3's Some-before-validity
limit remains: this is not a zero-fallback-syscall proof.

Claude's independent recount is accepted, sealed at
`~/.local/state/sophia-liveness-native-receipts-audit-claude-01/` (SHA256SUMS
`68db201f00838739892acf1006388d61a4165355f9e8252c681d040a89504b8c`).
Every total and entry/boundary split agrees. A label clarification is preserved
separately in `~/.local/state/sophia-liveness-native-audit-acceptance-01/`
(SHA256SUMS `531049d4e03336a32830b2569371b9dfd277105eece03a208c5d6b76d46378b4`):
the frozen root `counted_native_gap_usec` covers all 2,000 anchor-window gaps
into generations 121–2120. Gaps into the narrower receipt-counted generations
265–2064 range 16,667–16,668 µs. No count, gate or routing outcome changed, and
the original result seal is untouched.

After WINDOW CLOSED and audit acceptance, Claude inspected the diagnostic
worktree at `581a56b3e` with zero tracked changes, untracked or ignored files,
then removed it with ordinary `git worktree remove`, without force. Local and
origin branch refs and all evidence remain; the pool is left to nightly hygiene. This closes the selected counts
decision. The next CPU optimization needs a separate evidence-backed selection,
not reopening parked candidates merely because this route closed.

The historical 4.95 polls per service entry and the projected 34 polls / 38 µs
per frame remain pre-lean-derived assumptions. This counts-only capture can
measure frequency in its instrumented lane; it cannot validate 38 µs, price
removable work, or establish repeatability. B6 is not proven to be the only
ABBA-resolvable term. Reap gating and native-service skipping remain unselected,
and no CPU ABBA or new optimization candidate is selected by this diagnostic.
Completed and parked results remain closed.

The [current SFT status](../../native-frame-transactions.md#coverage-and-remaining-gates)
separates model coverage, idle ACK testing, C deferred-read parity and SDK
publication from completed native comparisons. Verify those gates against actual
source and receipts for the next candidate; do not reopen the pre-wire work or
rerun parked batching merely because Redox also batches.

[Portable Plan 9 interfaces](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md)
records the future direction. t256 owns it; URI syntax, ring transport and OS
ports do not block this investigation. A ring candidate needs evidence of
remaining transport cost, separate queue/wake/revocation modeling and a
transport-only comparison before promotion. No new transport is authorized here.

Coordination: Codex owns this documentation reconciliation; Claude on Crunch
reviewed the pre-edit status and reported no held SFT branch or uncommitted work.
Use the local Herdr socket to agree the next writer before edits; no cross-machine
agent coordination is required. Documentation completion does not start a native
run or assign source work implicitly.

### A1 finding and A2/A3 source acceptance, November 8

Phase A source is integrated on master: signed `1285d1609` adds A2 reason
attribution, `cc92b86bb` adds A3 render-result notification, and `5e113906d`
proves the production attachment route. All three are based on `a5e072b79` and
passed bounded source review. The final device-free `cargo xtask check` log
ends in `exit=0`: 809 passing Cargo test summaries, C-wire, conformance, clippy,
layout and Python checks passed. Hardware proofs remain explicitly unproved.

Evidence is retained at `~/.local/state/sophia-t344-source-acceptance-01`
(SHA256SUMS digest `eb211f506e45a9fbcc0f1c3358b644abe441e0f6631a417a05e2081ff1150dd7`).
It includes all earlier failed attempts: the seat fixture depends on caller
umask (the final run used `022`), and the intermittent C portal-test failure
has no established cause. Gate execution and isolation are the implementer's
report; the reviewer inspected the source, signatures and saved gate log.
No native run, CPU saving or latency improvement is established by this merge.

A3 uses the existing SignalSender and one WakeSlot per renderer core. Result
publication or reply-route drop rings the owner; late attachment rings once.
The 1 ms fallback and short-service predicates remain unchanged. Native receipt
capture and any A4 comparison still require a reviewed package and owner launch.
An A2-only attribution control must use `1285d1609`; captures of the merged
build already include A3 and cannot describe the old timer-only path.

Source inspection identifies owed render-result collection on the lean path.
The bounded wait in `owner_loop/authority_service_wait.rs` polls relay/native
completion descriptors and the owner ring. The completion-wait builders include
exporter pending/in-flight work and head rendering content among the reasons for
short service; these are not the only possible reasons in the general path.
At the A1 base, the exporter worker creates a bounded `mpsc` result channel in
`scanout/rendered_scanout/exporter/worker.rs`; its service sends WorkerResult via
`state.reply.try_send` without an owner wake. Capture-preparation replies have a
SignalSender, which is a separate path. A page-flip completion cannot signal a
flip that result collection has not yet submitted. Incidental earlier or
unrelated descriptor wakes are not a render-result readiness contract.

Saved `t331/sft-lazy-01/changing/runs/h24/r60c1` receipts are consistent with that
reading, but do not identify the short-service predicate retrospectively. The
whole-run total is 2163 Service expiries out of 2164 Service waits. Normalize
using interior receipt deltas, not whole-run totals divided by frames: anchors
120/2120 complete at 512601546903/512634881196 us; receipts at
512603946435/512633947291 us are strictly inside them. Across those receipts,
Service expiries rise 307 -> 2107 and native wakes 266 -> 2066, while ordinary
`cause_deadline` stays 50 and expired shell-authentication stays 29. Later,
post-frame receipts reach 999 ordinary deadlines and 978 authentication expiries.
Thus the 999 total is not evidence of a fifth steady-state per-frame wake class.
The interior sample does not establish absence of every boundary transient.

Do not delete owed result collection. A result-ready notification could replace
its timer trigger; whether that removes retries, changes pass coalescing or adds
notification CPU is unmeasured. The 1 ms polling cap is not a measured latency
saving or an end-to-end bound. Neither CPU neutrality nor impossibility of a CPU
saving is established. Keep such a readiness change a separately reviewed
latency/progress hypothesis until its full obligation and lifecycle contract is
proved; no scheduling change is authorized by this finding.

A2 records which native short-service sources were present when a Service wait
was planned. Its per-source counts can overlap and must not be summed as a
partition of waits; retain the joint wait-cause histogram separately. Compare
bounded interior windows with unchanged completion denominators and classify
zero-reason Service waits too. Those marginal counts can support attribution but
cannot alone prove event chronology or that the source was still pending at wake.
Any receipt-only native run requires its own reviewed package and owner launch;
one run is not pre-authorized and cannot establish a performance effect.

### A2/A3 native receipt result, November 8

`svc-01/changing` completed A2 `1285d1609` then A3 `f92406de3` on the unchanged
cpu-strip-03 b-arm GL-worker lane. Package MANIFEST is `90da0d83…`; the root
result is sealed at `~/.local/state/sophia-t344-native-receipts-01`
(SHA256SUMS `a3f848fa8c24ae08c04635a10f2a7c948563bf3c9fb08f6fec7df643b38730da`).
An independent raw-log recount matches every receipt delta and saved input hash.
Both arms passed their existing identity, accounting, cadence and cleanup gates;
seat0 stayed unchanged and tty4 agetty was restored.

Each arm has seven strictly interior snapshots and 1800 completions: generations
264–2063 for A2, 266–2065 for A3. A2 has 1800 `cause_deadline_service` and zero
`cause_ring_service`; A3 has zero and 1800 respectively. Both have 1800 each of
wire-only, other-fd-only and native-only waits. Owner passes/completed waits are
7214 and 7219, including 12/17 ordinary deadlines and two ordinary ring waits.
The dominant four waits per completion remain; this capture removes no observed
Service wait. The shared ring histogram is not a per-message causality trace.

Both arms count `head_rendering_content`, `exporter_pending_frame` and
`exporter_worker_in_flight` 1800 times each, every other reason zero. These
planning-time marginals overlap, not 5400 distinct waits. Zero-reason Service
waits are zero. The observations support the owed render-result collection
reading and the new readiness trigger, not CPU neutrality or a latency saving.
No CPU/latency comparison, repeatability or production-adoption claim is made.

Launch disclosure: niltempus started before the final readiness archive was
sealed and before explicit quiet confirmation. Claude reports overlapping
check-only binary hashing/git work; Codex made status reads when detecting the
active attempt. Exact monotonic bounds for those checks were not recorded, so
we do not assert that they were outside the selected window or claim an entirely
quiet run. `sophia-t344-native-readiness-02` was sealed after completion and says
so. The first readiness refusal (historical peer/runner filesystem device number
changed, all other metadata/content unchanged) and its original package remain
in `sophia-t344-native-readiness-01`; a separately reviewed boot-bound receipt
records the permitted device-number change without altering build evidence.

## November 7: lean SFT, publication hold and deferred reads landed

Three bounded SFT steps are [qualified and integrated](../milestones/dcamg9hl-qualify-lean-sft-commits-publication-hold-and-deferred-event-reads.md):
lean commits (bit 20) -61.5 to -60.5, the publication hold -59.6 to -58.7 and
the opt-in deferred `events` re-arm -20.5 to -19.5 µs/frame, each against its
own control on the changing bar lane. Owner wait-cause receipts show one wire
pass per frame remaining; the lean frame wakes the owner four times. The next
candidate must name the pass it removes and what that pass does, not a flat
per-pass cost; the Service deadline pass is first. The FrameCommit redesign
below keeps its 350 µs/frame target and its own gates.

## November 4: native FrameCommit design checkpoint

The refreshed matched CPU reference is complete: Sophia 1032.5–1075, Niri
415–455 and XLibre 180–220 combined µs/frame on the changing 1920×24 iGPU/60 Hz
lane. These accounting bounds and their workload limits are recorded in the
[FrameCommit architecture](../../native-frame-transactions.md). This is a historical
design checkpoint; the November 8 resumption above owns the next investigation.

niltempus authorized protocol redesign and TLA+ modeling first. The
[proposed decision](../decisions/dwm37bn6-submit-native-frames-as-bounded-transactions-over-the-existing-shell-transport.md)
keeps 9P control and owned-ring pixels, while combining capture/admission intent
into a bounded transaction. Its finite model passes; no runtime protocol changed
and no saving is measured. The target is 350 combined µs/frame, not a forecast.

Under t289, finish the input/refusal reservation and resource-lifetime gates
before opening the new wire path. Then integrate the negotiated adapter and real
Lom producer with C/Rust parity, runtime trace conformance and adversarial tests.
Qualification needs a fresh matched Niri comparison, candidate upper CPU bound
below reference lower bound, preserved cadence/security/pixels and explicit latency
acceptance. Retained multilayer content needs its own qualification. Existing
W2/W3 foundations are reusable inputs, not an already proved FrameCommit path.

Implementation follows the [Rust optimization criteria](../../native-frame-transactions.md#rust-implementation-and-optimization-criteria):
ownership and bounded buffer reuse, compile-time fixed work, inspection of hot
kernel code, and evidence-driven SIMD with correctness/fallback coverage. Build
profile changes are isolated treatments; native CPU/frame remains the exit.

## October 31: bounded CPU dirty updates landed; GPU qualification resumes

**November 1 resumption:** the six-arm fresh-DMA GPU comparison has passed its
independent audit. The dGPU attribution package is owned by another session.
The attended iGPU package 04 completed colour, delayed-release and invalid-import
arms at an observed 60000 mHz. Signed helper shutdown fix `32e6f616` passed
the native retry after its 116-test source gate; host, receiver and SDK pins
are unchanged. Root and independent saved-data audits pass, including
pixel/control custody, PAM cleanup and restoration to seat1. Preserve
the consumed package and launcher. Timing/attribution requires a separate
60 Hz iGPU package and cannot reuse the dGPU recipe or comparison. Mini's
remote worker remains disabled with local updates continuing; persistent
worker isolation remains unqualified. The
[current investigation handoff](../investigations/nb3mgbwc-what-must-match-before-comparing-gpu-buffers-across-sophia-niri-and-xlibre.md#current-resumption)
records exact evidence, source custody and remaining gates. niltempus now
reserves the discrete GPU for Mini's optimizer worker. Parallel device-free
Sophia work can proceed; integrated-GPU measurements need their own qualified
package and do not replace the existing discrete-GPU baseline.

This status supersedes the CPU-first sequencing below. niltempus accepted the
bounded retained-region implementation with its h24 limit. Lom master
`8c225acecd21bdbee85c20cd43b0873c44b66aa2` now includes the owner, full-frame
fallback, fixture sequence and matched cadence driver. The
[Lom result](https://github.com/sophia-org/lom/blob/8c225acecd21bdbee85c20cd43b0873c44b66aa2/docs/region-cadence.md#audited-native-result-2026-10-31)
records the qualification and scope; t017's bounded investigation is complete,
while t022 and ordinary-rate costs remain open.

The attended pixel package compared opaque full-frame and region strips:
18 matching phase pairs, four matching same-model controls and 24 differing
adjacent-phase controls. It captured the forward 01-to-02 transition; reverse
reconstruction and nonopaque fallback have device-free owner controls. The
cadence executables themselves were not captured and are bound by unchanged
renderer/owner source to the sequence qualification.

The eight-run matched cadence result, regions minus full, is in microseconds
per reported scanout-start interval at DP-1 1920×1080, nominal 60 Hz:

| Measure | h24 | h512 |
| --- | --- | --- |
| Session + Lom + WM | −85 to +15 (inconclusive) | −1390 to −1285 (reduction) |
| Lom | −65 to −25 | −877.5 to −835 |
| Session | −10 to +30 (inconclusive) | −502.5 to −460 |

All eight runs had median intervals of 16683 µs and zero missed refreshes.
These are accounting bounds for fixture-driven, hot-cache, seconds-only
updates, not confidence intervals or ordinary once-per-second savings. Both
roles use the same six-resource ledger. Session still uploads and composites
every placement; retained tiles save redraw and ingestion work, not that work.
The root audit receipt is
`~/.local/state/lom-region-cadence-audit-01/RECEIPT.json`
(`9410ef56c4b6eed56a38672e4112e8482ab1a26de69b7be24c017db88835329d`);
the independent receipt is
`~/.local/state/lom-region-cadence-claude-audit-01/RECEIPT.json`
(`e0c969c348328b3927397948e6913817402e9c407eac4383ad4588225ad3aa2c`).

Next, finish the [GPU qualification contract](../investigations/nb3mgbwc-what-must-match-before-comparing-gpu-buffers-across-sophia-niri-and-xlibre.md):
device-free import/refusal/lifetime controls, fresh signed releases and link
receipts, then a sealed untimed consumer-pixel qualification across Sophia,
niri and XLibre. The attended display run is niltempus's next boundary. Only a
passed saved-data audit permits the matched GPU timing package. A current
CPU-versus-Wayland claim also needs a refreshed matched CPU baseline; neither
CPU result above substitutes for it. All historical sources, releases and
evidence remain held. S1, zero-fill removal, single-submit and W3 stay parked.

## October 31: opaque validation qualified; production source promotion

This status supersedes the candidate-only checksum status below. Lom's ordinary
CPU checksum removal and opaque BGRA conversion have landed after separate pixel
and cadence gates. Session attribution then identified pixel validation as the
largest measured size-dependent worker stage. S1 remains closed; the separate
reserve-without-zero-fill candidate is parked and is not stacked here.

`lom-session-opaque-validation-native-02` completed eight attended runs, baseline /
candidate / candidate / baseline at each of h24 and h512, on one boot. The mode
was DP-1 1920×1080 at nominal 60 Hz (60000 millihertz; interval p50 16683 µs).
Both hosts had work-cost instrumentation enabled and used the same held checksum-off Lom
cadence executable. The baseline was `babc4e78`; candidate `6c6f5edd` changes only
the bounded pixel predicate and its three test files. It proves all complete
pixels in a unit opaque before skipping redundant colour-versus-alpha tests;
nonopaque units retain the original checks. Split-pixel checks, immutable
storage, cancellation/deadline checks, budgets and release custody are unchanged.

Combined Session + Lom + WM CPU accounting bounds, in microseconds per reported
DRM scanout-start interval:

| Workload | Baseline | Candidate | Candidate minus baseline |
| --- | --- | --- | --- |
| 1920×24 | 1730–1780 | 1702.5–1755 | −77.5 to +25 (inconclusive) |
| 1920×512 | 3660–3710 | 3265–3315 | −445 to −345 (reduction) |

The h512 qualification rule passed: the combined interval excludes zero and
Pixels and Validate each fell in both pairs. Pixels fell 422.29/423.34 µs per
job and Validate fell 412.27/406.64. Copy rose 10.01/16.69; owner and Lom movement
is retained in the report. Nested stages must not be added. Worker snapshots
cover 1792 jobs in their own window, not the 2000-interval CPU window; do not
scale one into the other. All eight runs retained zero missed refreshes and
clean custody/cleanup. These are tick-accounting bounds, not confidence
intervals, isolated causal costs or measured production savings.

The tradeoff is content-dependent: the warm mapped scan screen measured about
+28 µs (+7.7%) at 3,932,160 bytes for the tested varying, alternating and
one-translucent-per-unit alpha patterns. That is not a general regression bound.
The native opaque workload does not exercise it. Its displayed-pixel prerequisite
captured ordinary/reference Lom entries; the cadence checksum-off executable
itself was not captured. No current matched Lom-versus-Wayland result is implied.

Root's saved-data audit is
`~/.local/state/lom-session-opaque-validation-audit-02/RECEIPT.json`
(`5a6209564b95623228cf0337ba9b226eb90fd32cd1e46e1c9d80abeb96f4cf49`).
The independent audit is
`~/.local/state/lom-session-opaque-validation-claude-audit-02/AUDIT.json`
(`e00296340e7c4ea0d31a558ee2e6d89c2f56b1b6f1057299a948115c67aeed6c`).
Both passed; failed OV01 remains failed and is not pooled into OV02.

Production promotion carries only those four source/test files onto master,
whose pre-change scan and tests match the experimental baseline byte-for-byte.
It does not import the diagnostic host's instrumentation or capture-delivery
ancestors. At that checkpoint retained-region workload and custody qualification
was still pending; the later closeout above records its bounded result. Broader
redraw costs and GPU qualification remain open. Held sources, releases and
sealed evidence remain immutable.

## Current priority: make each CPU redraw cheaper, October 30

Historical heading retained for links; use [current resumption](#current-resumption-november-8).

niltempus restored CPU redraw cost to the near-term critical path after the
direct-fill closeout. This order supersedes the historical GPU-first ordering
below. Direct fill is landed and qualified within explicit CPU mode; it does
not finish CPU rendering optimization. The fixed h512 reverse-order repeat
and combined eight-run result remain diagnostic path comparisons: combined
direct-minus-copy is [-285,-185] microseconds per reported scanout-start
interval; h24 remains original-only and inconclusive at [-70,+30]. Do not
schedule another repeat or treat those intervals as isolated copy costs.

1. **Attribute one redraw device-free at h24 and h512.** Use the signed Lom
   `3fe206dc` scene, configuration, model inputs and dependencies, with the
   saved produced checksums as refusal criteria. Split retained scene
   preparation, Vello CPU rasterization, RGBA-to-premultiplied-BGRA conversion,
   the full-surface FNV checksum, and owned-ring acquire/commit. The checksum
   is a separate pass in `src/render/worker.rs`, not part of Vello. Keep the
   actual mapped loan and SDK commit where measuring that path; a vector or
   memcpy microbenchmark is not ring-commit evidence. Record worker and owner
   thread CPU separately, check whether rasterization uses helper threads,
   and distinguish elapsed time from CPU. Measure instrumentation overhead;
   never add overlapping scopes or extrapolate offscreen costs to Session.
2. **Revisit Session marginal cost using the existing Phase 0 attribution.**
   Rank actual repeated work before proposing a new turn-only pass. The old
   S1 candidate regressed and stays closed; neither the approximate h24
   Session share nor redraw frequency establishes an irreducible fixed cost
   or authorizes rerunning S1. Any new candidate needs a distinct mechanism
   and predicted counter change.
3. **Select the smallest supported redraw optimization from that evidence.**
   Damage-region rendering is a candidate, not an assumed protocol feature:
   first check clipped rasterization, complete-image reconstruction across
   alternating slots, unchanged pixels and exact released-slot custody.
   Partial writes do not authorize mutation of a retained image. Keep a
   correct full-frame fallback. If conversion is material, assess direct
   premultiplied-BGRA output or conversion during fill, preserving alpha,
   rounding and byte equivalence. Do not implement both mechanisms together.
4. **Qualify each selected change separately.** Device-free scene/pixel and
   custody controls precede a fresh attended native comparison. The cadence
   harness can measure redraw cost; damage work also needs a predeclared
   changing-region workload because its static redirty scene has no real
   damage. Benefit requires a CPU difference interval excluding zero, the
   predicted mechanism counter and retained cadence/cleanup outcomes. It is
   not a causal per-job, isolated memcpy or production gain claim.

Step 1 completed device-free on October 30. Lom's signed harness `8c31f95`
uses real mapped loans and the saved h24/h512 scenes; 200 measured renders
per size all match their expected checksum. Mean worker CPU at h24/h512:
checksum 156/2795 µs, BGRA conversion 75/1324, raster plus RGBA output
64/552. The resolved Vello build has no multithreading. The
[phase report](https://github.com/sophia-org/lom/blob/master/docs/redraw-attribution.md)
and `~/.local/state/lom-cpu-redraw-attribution-01/RECEIPT.json`
(`ee389b05a459111ce9ce06e434528ef9af579c8c457062fae099a7a8a25f5674`)
retain raw CPU/elapsed records, timer overhead and scope exclusions. These
warm offscreen phase costs are not native savings or whole-process shares.
The first Lom follow-up is checksum policy, preserving diagnostic pixel
qualification; conversion remains a separate candidate. No optimization is
implemented by this attribution, and Session's separate attribution stays open.

The t017 trace also confirms that existing retained resource placements can
carry changed tiles without t335's proposed damage writes. Staging ring slots
and resident image leases have separate lifetimes; do not assume two ring
slots per tile. Tile equivalence, placement overhead and unchanged-texture
re-import behavior still need proof before selecting that mechanism.

October 31 candidate, not promotion: Lom `cpu/diagnostic-checksum` (`91e792d`
source, `332ab39` report) omits the ordinary CPU hash pass while retaining it
in the explicit diagnostic entries. Full offline gate and policy-mutation
controls pass. One offscreen sequence measured render-call CPU means of
302 → 161 µs (h24) and 4811 → 1924 µs (h512), with block variation retained.
These are not Session costs or native savings. See the
[candidate report](https://github.com/sophia-org/lom/blob/cpu/diagnostic-checksum/docs/redraw-attribution.md)
and `~/.local/state/lom-cpu-diagnostic-checksum-01/RECEIPT.json`
(`a557db4f70093591fe3bea9ad8595244a6173c49e5fa645ec5b850635703d68b`).
The runtime change remains off master. Its ordinary logs would report schema 2
and `checksum=unavailable`; diagnostics retain schema 1. Existing cadence
still hashes, so a fresh native design must qualify pixels separately from
measuring the no-hash path. No native run or rollout is authorized by these
offscreen results, and t344/t022 remain open.

Keep the default-off copy-reference code as a baseline for this work; retaining
the code does not revive retired worktree or pool holds. Existing saved evidence
is immutable. GPU qualification and GPU direct-render optimization remain later
gates. The already-started GPU tooling check may finish, but no GPU release,
package or native work takes priority over this CPU attribution.

## October 29 current gate: matched CPU comparison qualified

`desktop-matched-cpu-02` completed all six arms. Root independently recomputed
raw CPUwin bounds, anchors, process identities and latency/cadence; qualification,
producer receipts and PAM/terminal cleanup passed. All 266 saved files remain
unchanged, and all 196 external pins match. Claude's independent read-only review
found no discrepancy. Failed01 remains failed; no row was reused or pooled.

Mean bound-process CPU per frame: Sophia [1027.5,1070], niri [305,347.5], XLibre
[85,125] microseconds. Sophia minus niri is [680,765], versus XLibre [902.5,985].
This is the qualified CPU shared-memory reference, not a performance promotion,
whole-desktop accounting or proof of intrinsic compositor efficiency. Pixel
production matches; custody, copies and presentation contracts still differ.
Two interleaved observations per stack are tick-accounting bounds, not confidence
intervals. Latency endpoints differ and cannot rank end-to-end responsiveness.

[The producer comparison note](../investigations/iq4zf50w-how-do-we-compare-sophia-xlibre-and-niri-with-matched-pixel-producers.md#october-29-matched-cpu-result-and-root-verdict)
contains the per-process results and limitations. Next is the GPU-buffer
compatibility matrix (renderer/scene, transport, format/modifier, synchronization,
lifetime and feedback) before adapter implementation or another native package.
Preserve CPU artifacts/evidence as the reference. The native capture hold is
closed; no new builds or native run are implied. W2 stays frozen, W3 remains
written-only, and the collect lane stays closed inconclusive.

## Owner approval and W2 allocation, October 29

niltempus approved the next sequence: retain the matched CPU reference; complete
GPU-buffer compatibility mapping; implement and qualify the smallest matched
GPU path; run its separate comparison; use both references to select attributable
optimizations; resolve the canonical W3 standing-credit design gaps before a
prototype. These are successive gates, not permission to bypass producer parity,
correctness, package sealing or attended native execution. Do not bundle W2,
single-submit or other optimizations into the producer comparison.

niltempus also requested resolution of W2's protocol allocation. Root assigned it
**shell r12 / bit 17**, while adopting and preserving **draw r11 / bit 16** from
t341's unmerged contract. The authoritative
[shell extension allocation ledger](../../../protocol/sophia-shell-allocations.md)
closes the identifier decision. Overview and W3 remain unallocated; no r13/bit18
reservation is made. The old informal overview “next available” pointers are
superseded. t341 is deferred, not a source of reusable identifiers.

Cumulative grammar and explicit capability grants are required, with exact
image/header/record mapping rows rather than numeric `>=` widening. r12 does
not imply draw or DMA. Unsupported required combinations refuse; a compatible
revision may be selected within the offered range. Frozen W2 measurements remain
prototype evidence, not retroactively conforming cumulative-r12 evidence.

W2 integration can now proceed past D1 on fresh branches: coordinated byte
contract/goldens plus C/Rust parity, explicit negotiation/coexistence tests,
reviewed upstream-reachable SDK commits, then xtask vendoring and host review.
C parity, public pin reachability and production qualification remain open.
The allocation ledger changes no runtime, SDK archive, measured artifact or
policy. Existing mirrored contracts remain byte-identical until that coordinated
integration. Native GPU comparison remains the immediate benchmark critical path.

### GPU source matrix and producer gates

The [GPU-buffer compatibility matrix](../investigations/nb3mgbwc-what-must-match-before-comparing-gpu-buffers-across-sophia-niri-and-xlibre.md)
traces the pinned exporter and existing external clients. Sophia already has
producer-completed XR24/LINEAR export and owned capture; the external clients
need linux-dmabuf and DRI3 adapters. Lom's ordinary diagnostic constructor cannot
export, so a narrowly scoped exact-device external constructor is first, followed
by one in-process renderer bridge shared by the external clients. Preserve the
Sophia grant path and use the same renderer/scene closure in all three arms.

The first GPU lane uses fresh exports with a two-frame ownership cap, not unsafe
redraw after a compositor notification. X IdleNotify follows a flush and is not
proof for Lom's foreign-GPU-complete reuse precondition. Keep CPU/default paths,
W2 and single-submit unchanged. The matrix names device-free failure/lifetime
tests, then separate native pixel/import/synchronization qualification before any
comparison package. Installed niri source identity and runtime format support
remain open evidence, not inferred from a nearby source checkout.

The external constructor's device-free gate is closed at signed local Lom
`1a0dc2329` (`bench/gpu-device`, parent`dcb1eb88`). Exact node/adapter selection
and separate external evidence are implemented; grant behavior and render/export
commands are preserved. Full gate: 81 Rust tests, 17 tooling tests, strict Clippy;
four guard mutations fail. No GPU/native execution or release build. The matrix
records the remaining hardware checks.

The in-process bridge gate is now closed at signed local niltempus `554935ee2`
on `bench/gpu-bridge`: shared scene, physical PCI binding, bounded two-frame
ownership and a C ABI. Six bridge tests, the linked C ABI check, 14 peer tests,
strict Clippy/formatting and six assertion-killed mutations pass. Both producer
closures pin Lom `1a0dc2329` under a local-only provenance exception. No GPU open,
release build or native run occurred.

Both external adapters are implemented at signed local `622145d4a`, parent
`554935ee2`, as separate GPU build targets. Device-free feedback/import-call,
FD ownership, release and CLI controls pass; six mutations are killed and the
CPU clients preprocess identically to their signed baseline. GPU journal labels
separate render/export from CPU fill. The matrix records the exact limitations.
The supporting GPU receipt/config gate is closed at signed local `d81ccf6ad`:
strict transport-specific journal order, metadata and counts, seven Python tests
and three killed mutations. Installed niri 26.04 accepts the pinned renderD128
configuration and refuses a misspelled key, with no device open during validation.
Its source commit remains unknown. `receipts_valid` is not native qualification;
the self-reported PID/output still need process and actual-mode binding.
Next: real non-grey pixel/import/synchronization/release proof, process/feedback/
anchor/output/cleanup checks, then a separately sealed comparison package.
Frozen CPU/W2 references remain unchanged; no performance claim follows.

Untimed consumer preparation advanced at signed local `8a32087cb`: explicit
three-stack capture/hold/refusal/lifetime contract and a strict non-grey pixel
checker (five synthetic tests, three killed mutations). This is not a native pass
or launchable package. Source review found that d9116ff0 observer recipes cannot
export a PAM through a writable host destination. The wrapper also makes inherited
stdout shared/untrusted, discarded or VT-visible. Immediate prerequisite: review
and prove a private process-bound diagnostic pixel channel, without widening
recipe filesystem authority, plus the same-namespace capture controller.
Colour/hold entry points and per-stack capture normalization follow; only then
release/link receipts, a sealed diagnostic package and attended native proof.
The [matrix](../investigations/nb3mgbwc-what-must-match-before-comparing-gpu-buffers-across-sophia-niri-and-xlibre.md#untimed-consumer-capture-preparation-october-29)
records the exact remaining gaps. That preparation did not launch native work.

The private delivery **source gate** is now closed at signed local
`a56ace891` on `bench/gpu-capture-delivery` (exact base `d9116ff0`). The
feature-on lib passed 1119 tests with 65 ignored, protected stdio passed 2/2,
feature-off refusals passed, clippy/layout passed, and eight guard mutations
were killed. The [matrix's delivery receipt](../investigations/nb3mgbwc-what-must-match-before-comparing-gpu-buffers-across-sophia-niri-and-xlibre.md#private-delivery-source-gate-october-29)
keeps the scope and hashes. This proves device-free framing/custody machinery,
not a real authenticated capture or pixel match.

The single-capture controller source gate is now closed at signed local
niltempus `7214d43372bd019ea4db55bc0ad2ff2662ef722d`: 14 controller fixtures,
5 pixel fixtures, 7 journal fixtures and 8 killed/restored guard mutations.
It waits beyond `Started` for complete JSON/PAM/zero-byte-stderr evidence,
checks a held candidate before/after, and refuses stale sequences or any failed
attempt. Its join is serialized directory custody, not launch-monitor PID or
per-message writer identity. The [matrix's controller receipt](../investigations/nb3mgbwc-what-must-match-before-comparing-gpu-buffers-across-sophia-niri-and-xlibre.md#private-capture-controller-source-gate-october-29)
records the log-format correction and proof limits.

The Sophia colour/hold source gate is closed at signed local niltempus
`80afd166859156cd8628a63b4b73d5571ecada2b`: separate feature-required peer,
SDK external readiness loop, parent pidfd/ancestry-bound READY/capture/ACK and
local sibling wrapper. Final checks: 10 hold + 14 controller + 5 pixel + 7
journal tests; Rust 17+17 feature-on and 14 feature-off, clippy/fmt, historical
shared-canvas check, and 6 killed/restored mutations. The
[matrix receipt](../investigations/nb3mgbwc-what-must-match-before-comparing-gpu-buffers-across-sophia-niri-and-xlibre.md#sophia-colourhold-source-gate--october-29)
records custody limits, separate generation domains and the single-producer
profile requirement. This is device-free, not authenticated native delivery.

External colour/hold and consumer-normalization source gate is closed at signed
local niltempus `0f3bfc42c506d4379f14b64092702253672afe91` (parent `80afd166`).
Wayland's barrier is inside fresh submission; X holds after presentation and
may already have released its client export. Default and diagnostic bridge
artifacts occupy separate slots, and timed links refuse the diagnostic symbol.
Final device-free checks: 20 Python tests, Rust 7 feature-on / 6 feature-off
bridge tests plus 14 DMA tests, adapter/C ABI controls, 6 killed/restored
mutations and both wrong-library link refusals. The matrix records fixture
limits; these are debug source controls, not release or native evidence.

The external native-wrapper source gate is closed at signed local niltempus
`286eb0ed75ee91ac6fc4cbc3ec06188d728ef78d` (parent `0f3bfc42c`). Fixed
niri/XLibre recipes now bind processes, devices, outputs, capture and hold
events, with bounded local cleanup. Final checks: 63 Python tests, C capture
controls and 12 killed/restored mutations. The installed niri binary accepts
the second-GPU ignore syntax and rejects a misspelling without opening DRM;
this does not establish runtime exclusion. The matrix records the receipt
and remaining qualification limits.

External handoff staging is implemented at signed local niltempus
`fb21242f9df7a42fc6b6b13af1a7c91120c4c701`, parent `286eb0ed7`. It reuses
the hash-pinned CPU02 PAM/VT template unchanged, with enclosing 300/360/420
second budgets, complete seal/pin checks before privileged helper import,
and an exclusive attempt record. Staging leaves the seal absent. Eight new
handoff tests, 19 wrapper tests and eight killed/restored mutations pass;
all 166 inherited host-helper hashes match. No native handoff was executed.

Sophia's fixed diagnostic configuration and handoff source are integrated at
signed local niltempus `8c527e8bcb142ca534b4bb41717b8d93468733e0`, parent
`fb21242f9`. One capture observer, one GPU-direct DMA bar and explicit artifact
pins feed the existing sibling Session/driver wrapper and PAM handoff. Nine
recipe, eight handoff and ten hold tests pass; eight mutations are killed and
restored. The available debug host accepts the generated configuration and
rejects five invalid controls with no DRM opens under strace. That parser-only
control uses a non-launched stand-in peer; it is not a release-ready recipe.

The startup-readback source gate is now signed locally at niltempus
`d997e29f76bd845c5394a10ac3dcb16a5222cdac`. It reuses the credential/live-TGID-
pidfd receiver with an explicit ready acknowledgement, a pinned helper and a
15-second startup window concurrent with the hold driver. It requires the
actual 119880 mHz row, not the nominal 120000 head log. Thirty-four Python
tests, 10 socket plus 32 binding tests, clippy and nine killed/restored
mutations pass. The full xtask run hit an unchanged bridge/check.sh source-
audit failure; the rest passes with only that named test skipped. This is
startup/source evidence, not a native mode or capture qualification. Receipts:
`~/.local/state/matched-gpu-sophia-environment-01/` (58 entries, manifest
`e29fa433ffb648348b9c9115ed6a39e837c96af66077e68c9d9be0f69972de37`).

**Immediate order, niltempus's October 30 instruction:** CPU direct-fill
custody design/adoption before further GPU implementation. Do not let the
GPU qualification or direct-render follow-up displace or delay CPU work.
Existing holds, sealed packages, W2 trees and evidence remain untouched.
`desktop-matched-cpu-01` failed qualification and `-02` completed; neither
measured Sparse Strips scene rendering directly into an owned-ring slot.

**CPU gate now closed:** the fixed diagnostic h512 repeat and combined eight-run
accounting both favor direct fill (combined difference −285 to −185 microseconds
per reported scanout-start interval); h24 remains inconclusive. This is a path
comparison with accounting bounds, not isolated memcpy, a confidence interval
or ordinary desktop savings. Lom master is signed `3fe206dc`, with GPU still the
default and direct fill used only when CPU is selected. The fresh default-feature
release passed its ordinary 100-second clock smoke and saved-data audit: 100
rendered candidates, exact host/dock joins, stable custody and clean PAM/TTY
recovery. The [closeout and receipts](../investigations/i9ljdlt4-how-can-lom-render-vello-cpu-directly-into-an-owned-ring-slot-across-its-worker-boundary.md#ordinary-production-landing-and-smoke-package)
record the scope. Five merged Lom CPU worktrees are retired; their evidence is
archived and their pools may be reclaimed normally. Unrelated holds remain.
No further CPU repeat is planned. GPU qualification is the next lane, with its
existing separate source, release, sealing and attended-run gates intact.

1. **Production pure-CPU direct fill.** Follow the
   [worker-custody design](../investigations/i9ljdlt4-how-can-lom-render-vello-cpu-directly-into-an-owned-ring-slot-across-its-worker-boundary.md).
   Source correction: Lom `32e0bab3` native `--serve` always requires a GPU grant;
   its `RenderImage::Cpu` is GPU readback. The consumer source gate below adds the
   explicit pure-CPU renderer and an owned SDK slot loan, keeping the service
   thread polling while the worker renders. The imaging
   API already supports a borrowed destination, so no imaging fork is needed.

   The SDK custody source gate is signed at `5d895652` with parity documentation
   at `99b05e34`: 948 workspace tests, zero-warning clippy and four killed/restored
   mutations. Only baseline `role.rs` formatting remains outside the changed-file
   clean check. Receipts are in `~/.local/state/cpu-owned-fill-sdk-01/`.
   C `9adb3c5` closes behavioral parity under documented caller ownership:
   74 test binaries, five worker scenarios, Nim binding and three killed/restored
   controls. Its existing pixels/offer API needs no new helper; callers enforce
   lifetime, exclusion, geometry and identity explicitly. Receipts are in
   `~/.local/state/cpu-owned-fill-c-01/`. No verified SDK pin update or production
   adoption follows yet. Signed local Lom `ceb89664` closes the consumer source
   gate: explicit `--renderer cpu`, default GPU unchanged, 106 Rust and 18 Python
   tests, clean full check and seven killed/restored snapshot/abort controls.
   Owner snapshots survive through commit; Accepted alone blocks reuse. Receipts
   are in `~/.local/state/lom-cpu-direct-fill-01/`; the linked design records
   hashes and coverage limits. Its SDK `file://` pin remains a development
   exception. Signed successor `9b1cf041` adds protected panel `renderer "cpu"`
   selection because Sophia launches components with fixed `--serve`; CLI values
   override config and the default remains GPU. Its full gate passes 110 Rust
   and 18 Python tests plus five negative controls. Release `123746c6` is prepared
   in the separate `lom@lom-cpu-native-config` pool, with receipts under
   `~/.local/state/lom-cpu-native-config-01/`.
   Ordinary native CPU startup, seconds-clock presentation, custody and cleanup
   now qualify through the saved-data audit below. Next qualify the same-renderer
   diagnostic copy reference,
   preserving the scene and conversion baseline. Fixed-time clock observations
   do not provide an exact frame denominator or a 120 Hz workload. No
   native/default or performance promotion follows from source tests.

   `lom-cpu-native-01` spent its single attempt: native collection and cleanup
   succeeded, but postflight incorrectly required a field Provlita never emits.
   Keep that package failed and immutable (manifest `560eed90`). Separate
   `lom-cpu-native-audit-01` corrects the dock schema and binds the grant through
   the host join; 20 tests and the full saved-data audit pass, without a native
   rerun. All 74 original files are unchanged. Its receipt is `c7ed9eb0`, manifest
   `e46e91b6`. The 100 Lom presentations, denied GPU grant, stable bindings and
   clean custody/cleanup qualify this ordinary seconds-clock path. No pixel
   readback, comparison or default-adoption claim follows.

   The diagnostic copy-reference source gate is now signed and pushed as Lom
   `8358cb3f` (`cpu/copy-reference`), using published Rust SDK `99b05e34`.
   Default and feature gates pass 113 and 120 Rust tests; both arms share the CPU
   renderer and conversion, and actual SDK peer bytes match device-free. The
   direct-then-copy native qualification used one diagnostic binary and
   a separately pinned feature-on config checker. Each arm is an independent
   startup/custody/cadence/cleanup check with descriptive fixed-time CPU only.
   No ABBA, cross-arm pixel equality, CPU difference or savings claim belongs to
   this first native reference gate. The
   [direct-fill investigation](../investigations/i9ljdlt4-how-can-lom-render-vello-cpu-directly-into-an-owned-ring-slot-across-its-worker-boundary.md)
   records the source receipt and the later performance gate.
   `lom-cpu-reference-native-01` is now complete (manifest `4ad78dd3`,
   65 files and 268 pins): 46 package tests and both post-seal check-only arms
   pass. Runtime `2facb26d` and checker `134291da` share signed source `8358cb3f`.
   Both arms passed: 100 Lom presentations each, 71 stable binding checks each,
   zero late sampler slots and clean PAM/TTY cleanup. Root's separate
   `lom-cpu-reference-native-audit-01` rechecked raw evidence and reproduced both
   fixed-time CPU results exactly, without changing the package. The attempt is
   spent: do not relaunch it. The unpaired clock runs establish no speedup.

   The separate `lom-cpu-pixels-native-03` gate now passes for both CPU arms:
   actual capture brackets and launch-custody receipts, one opaque static 1920x24
   scale-1 scene, 46,080 checked pixels per arm, identical produced FNV64 and
   byte-identical captured BGRA strips under equal configs/model inputs. All 71
   manifest entries verify; each arm has 118 stable binding checks and clean
   Session/PAM/TTY cleanup. Root audit `lom-cpu-pixels-native-audit-03/RECEIPT.json`
   is `0ee9a4972c3737f981c2d17684b6fac24476d883d0e654090738c2b28c77239e`.
   Failed predecessors 01/02 stay failed; 03 is spent. This closes that narrow
   opaque displayed-path gate, not dynamic/blended/scaled rendering or performance.
   The predeclared same-scene performance gate remains before benefit or
   default-adoption claims; GPU direct-render work still follows CPU adoption.
   Its selected design is a separate diagnostic cadence executable: re-render the
   static scene after exact Presented, using the existing release and scheduling
   path, then stop after 120 warmup frames plus 2,000 measured completion intervals.
   Compare direct/copy/copy/direct separately at 1920x24 and 1920x512 using kernel
   completion anchors, Session/Lom/Hagia CPU accounting bounds and explicit owner
   timing endpoints. Cadence is an outcome, not an assumed 60 Hz result. This is
   instrumented repeated-scene qualification, not isolated memcpy or ordinary idle
   desktop performance; overlapping bounds are inconclusive. The diagnostic source
   gate is signed and pushed as Lom `3fe206dc` (tree `289f14e4`): 239 Rust tests
   passed, two existing entries ignored, and default/feature Clippy is clean.
   Release provenance is verified: runtime `889219dc`, feature-on config checker
   `16c4881a`, and all four static configs pass offline checks. The source and
   pool were frozen through the attended gates. The completed performance and
   ordinary-release closeout above supersedes this source-stage status; see the
   direct-fill investigation for the complete evidence sequence.

   Two native pixel movers remain: CPU pixels and GPU buffers. App/user policy
   chooses the supported renderer; Sophia enforces authority. Direct fill is the
   intended default **within CPU mode**, not forced CPU rendering or hidden fallback.
   Hybrid rendering inside an app still produces one of these output forms. See the
   [application guide](../../native-rendering-choice.md).

   Preserve exact SlotReleased reuse, one render job, fresh commit validation,
   abort-without-publication, existing-pixel slice upload, GPU/DMA behavior and
   Session's custody copy. Keep registration capacity fixed and expose an exact
   width×height×4 frame slice; do not import the serial benchmark's per-frame
   capacity assumption into a multi-panel service. Preserve pixel conversion.

   Qualification compares the same new Vello CPU renderer with slice upload versus
   direct fill, including real scenes, alpha, scale and larger surfaces. GPU
   readback is not the copy-only baseline. Require device-free custody/equivalence
   proofs, native GPU-denied CPU arms, and predeclared combined/per-process CPU
   intervals, elapsed render-to-ready time and cadence before any default flip.
   The removed client copy is 184320 bytes at 1920×24; that size's measured CPU
   difference remains inconclusive. The larger diagnostic workload and ordinary
   smoke close the selected CPU gate without claiming a small-bar benefit.

2. **GPU direct render, strictly after CPU direct fill.** Record the proposed
   Vello render into the exportable target as a later design/qualification
   item, not implementation authority from the recommendation alone. Today's
   reported client path renders Rgba8Unorm then blits into LINEAR BGRA/XR24,
   with two submissions and an extra full-frame GPU copy before Session's
   unchanged custody capture. First qualify a LINEAR RGBA-order export format
   on the same device through exact SDK capability/runtime format rows,
   Session EGL capture and compositor imports, using the non-grey Vulkan→EGL
   oracle. No channel-swizzle shortcut or assumption that an existing texture
   view API proves export-format/storage usage compatibility.

   Only after that gate consider rendering into the export view while keeping
   foreign release, fence and SourceReleased semantics. Judge DMA stage timing
   and cadence at bar and large-surface sizes; CPUwin is not GPU time or
   end-to-end latency. Do not move Vello GPU into Session's capture/composition:
   the proposed saving is client-side, and no extra Vulkan/wgpu context beside
   the EGL/GBM owner is justified here.

The existing GPU qualification prerequisites remain recorded, in that lower
priority lane: real import-refusal and delayed-release controls, separate
signed diagnostic release/link receipts, then an attended sealed package.
Authenticated capture, actual native mode, consumer pixels, release and outer
PAM/VT cleanup remain unqualified. Real server shutdown codes and niri's
second-GPU exclusion are first-attempt calibration checks; any refusal remains
a failed attempt. No timed GPU comparison or W2 change follows from source gates.

## Earlier resumption context

The first question is how much repeated control and lifecycle work can be
removed while keeping the current guarantees. There is no measured irreducible
Session floor. Muse withdrew the earlier “about 1.2 ms/frame” floor and the claim
that matched external comparisons were absent. Historical 60 Hz arms, profiled
120 Hz arms and the uninstrumented comparison must remain separate.

W2 retires a predecessor on presentation of its successor. Its device-free
codec, negotiation, custody and lifecycle proofs are on `cpu/w2-prototype` in
`~/dev/sophia-cpu-w2`; option (b) closed at signed local `7cc36ebde`. The
owner-wait proof closed at `c3abceac6`. It proves collection at the next explicit
resource-service call when leases and capacity permit, not a 25 ms wall-clock
release bound. The 61 failures in the earlier broad native-session run were
reproduced and isolated to group-writable checkout KDL inputs, as recorded below.
That closes their cause, not a new candidate's full test gate. The three focused
planner tests passed and their mutation failed.

niltempus said “Implement the plan” on October 28. The lanes below are now active
in parallel, rather than waiting for W2's native result. Claude owns W2 wiring
in its isolated host, peer and runner trees. Host wiring is signed at
`88c1cda50`, peer counters and SDK repin at `b12b0a1c`; runner wiring and
strict counter parsing closed review at `17dc6a6f`. The original host already emits negotiated revision, but no capability
word. W2 artifacts extend that existing receipt; the original-artifact screen
keeps its original acceptance rather than inventing missing fields.
The native-owner agent owns S1's remaining fixtures and default-off Session
wiring. W1's delayed event delivery remains shelved. Earlier custody-dispatch
and batching screens did not resolve a gain; frequency alone is not cost.

`continuous-release-overlap-01` is complete and inconclusive, with no promotion.
Its temporary build hold is lifted; its exclusive native attempt must never be
rerun. The latest successful uninstrumented comparison is `desktop-cpu-04`.
No old package, gate, result or source pin is to be rewritten.

Codex owns integration review, the test/provenance blockers and package seals.
Producer owns single-submit source/build receipts and a fresh unsealed ABBA;
transport owns an opt-in baseline attribution diagnostic. Muse owns a written
bounded frame-stream design, not a production protocol change. Coordinate
through herdr; source notes and receipts are authoritative and mem0 is an index.
No agent changes another lane's checkout or a frozen package. niltempus launches
native attempts over SSH with sudo, one at a time; builds pause during captures.
Local SDK/import pins and missing C parity are permitted only as explicitly
recorded diagnostic exceptions, never as public protocol allocation or merge
approval. No storage or authority-window change is authorized by attribution
alone. The exact mechanism must receive its own custody review.

## Immediate critical path

Historical ordering retained for existing links; use [current resumption](#current-resumption-november-8).

The October 30 CPU redraw priority above supersedes this ordering. The table
retains prior dispositions; it does not reopen completed or regressed candidates.

The task ledger is `todo.md` t344. niltempus's October 29 priority is the
[matched-producer benchmark](../investigations/iq4zf50w-how-do-we-compare-sophia-xlibre-and-niri-with-matched-pixel-producers.md):
CPU-filled shared-memory comparison first, GPU-buffer qualification second,
then further native optimization experiments. Written W3 and single-submit
reviews may continue; they do not bypass these measurement gates.

| Lane | Owner | Immediate implementation and exit |
| --- | --- | --- |
| Matched CPU producers | Codex, first implementation gate | Use the existing SDK direct-fill ring API; match external CPU pixels, buffers and pacing. Preserve the GPU default, qualify the new producer and pin a fresh cross-stack package before native launch. |
| Matched GPU producers | Codex, second qualification gate | Verify the same renderer/scene and compatible GPU-buffer transport/synchronization on all three stacks. No readback fallback disguised as equivalence; missing support blocks this lane. |
| W2 effect | Complete / Codex | Separate02 and03 blocks resolve combined and Session CPU benefit and the expected counter. Performance gate passed for this workload; no fourth run or default-on promotion. Frozen evidence moves to integration review. |
| W2 side effects | Complete | `continuous-retire-on-present-screen-01` passed the predeclared upper margins; not equivalence or a gain. |
| Single-submit | Parked | Completed combined interval [-55,+25] us/frame; inconclusive, no promotion. |
| S1 | Parked | Completed Session regression [+25,+65] us/frame and rare quiet conversion; no promotion or wider-predicate work. |
| Cost attribution | Complete diagnostic | Two arms validated; use separate inclusive scopes and thread windows to rank investigations, never as additive savings. |
| Empty owner work | Closed: inconclusive CPU, no promotion | [Collection guard and proofs](../investigations/p4jd1ymh-which-complexity-and-repeated-work-costs-belong-on-the-frame-cpu-critical-path.md) are signed at `75ff298ab` on a separate `d9116ff0` lane. Source review and runtime tests pass; diagnostic02 qualifies actual skip/scan movement. CPU ABBA combined [-35,+45] us/frame is inconclusive; no repeat or sub-resolution benefit claim. Settlement state, expiry caching and authority checks are unchanged. |
| Frame stream / W3 | Written reconciliation complete; authority decisions pending | Signed `dbe426932` records the post-W2 trace and six contract gaps. Resolve them against canonical `tubnycgx`; implementation/live wiring stays held. Matched benchmarks precede further native experiments. |
| Single-submit disposition | Codex / niltempus, written review | Decide fork maintenance versus upstream API while matched benchmarks are qualified. Combined CPU remains inconclusive; no integration or promotion from the peer interval alone. |
| Integration gates | Codex / Claude, active read-only | Map minimal W2 C parity, public SDK pin and protocol allocation work, including the t341 boundary. No publication/source changes from this mapping; preserve frozen evidence and review the concrete proposal. |

W2 off/on confirmation has completed; no further W2 measurement is scheduled.
The empty-work candidate is closed as inconclusive; do not rerun it. Matched
CPU and GPU producer qualification now precedes further native optimization work.
Single-submit, attribution, S1 and the W2 side-effect screen remain complete.
Frame-stream proof remains separate; do not bundle mechanisms. Each new candidate
has fresh inputs and one exclusive attempt. Attribution arms are not CPU comparators.

For the W2 side-effect screen, predeclare a maximum unresolved regression of
50 µs/frame combined and 25 µs/frame for either bound process, using the upper
candidate-minus-baseline accounting bound. Exceeding a margin is not accepted;
insufficient precision is inconclusive. This is a regression screen, not an
equivalence claim. A beneficial effect requires an upper CPU difference bound
below zero, its predicted mechanism and the existing correctness/cadence gates.

### Matched-producer priority, October 29

The [benchmark investigation](../investigations/iq4zf50w-how-do-we-compare-sophia-xlibre-and-niri-with-matched-pixel-producers.md)
records the accepted plan, exact baseline, direct-slot CPU API, GPU feasibility
matrix and acceptance gates. `desktop-cpu-04` compared different producers;
keep its numbers as concrete-path evidence, not intrinsic compositor efficiency.
The XLibre PageFlip-off COPY/no-compositor condition and different feedback clocks
remain explicit even after producers match. Niri represents one compositor.

W3 reconciliation `dbe426932` is signed and local on `cpu/wake-design`. Its six
open areas are rate enforcement, response-reservation timing, supersession/W2
cancellation, exhausted-credit semantics, cancellation/withdrawal and expiry
notice. No session-side rate gate may be assumed from the advertised limit.
A benchmark's serial dependency trace does not remove admission/capacity checks
or price server work. `tubnycgx` remains canonical and production work held.
This ordering supersedes the earlier instruction to advance W3 immediately after
collect-idle. Written review can proceed; native optimization work waits on the
matched comparisons. No source/release/package mutation follows from this note.

### Collection gate and the next two decisions

The minimal guard is signed at `75ff298ab`, parent exactly `d9116ff0`.
Correctness is closed; performance is not. The separate diagnostic source is
signed at `6f82de2c9`, parent `75ff298ab`. It counts actual calls, eligible
entries, skips, first-walk scans and selections in both variants. The original
scan is selected only by the diagnostic-baseline build feature. The opposite
feature tests pass, and removing the actual return makes the scan test fail.
Receipts: `~/.local/state/collect-observe-proof-01/RECEIPT.json`, SHA-256
`ea7752e47a012e3e02a5e801725b49126ac88e4bda7ae6b0996e315d78941b62`.

`continuous-collect-work-01` is sealed as two diagnostic arms, not an
ABBA CPU comparison. The reducer joins exact owner/thread timestamps with the
existing five-second clock observations, requires at least two strictly inside
the anchors, checks global-call and owner-call deltas, and reports any fixed
pre-observation offset. Selections precede journal emission. Ratios cover only
the observed interval; baseline eligible selections must be zero, whereas the
candidate's zero is structural. Instrumented hosts never enter the CPU package. The sealed check-only path
passed both SSH/idle-tty4 and runner checks without a Session launch. Manifest
SHA-256 `3e4f306b80ea1d35f1f59e2f76565764b0168c0df4e6042f2c0555f639c54045`
binds 133 files and 37 external pins. Root handoff receipt:
`~/.local/state/t331/continuous-cpu-optimization-01/collect-idle/diagnostic-seal-review.json`,
SHA-256 `4038399aba5cb77de2c453e18f677e5ed6dc59dcfdfc0462c81e43c17d06f552`.
Diagnostic baseline/guard binaries are `28ef2813`/`fcaf1573` in separate slots;
the uninstrumented CPU candidate is `682a781f`. Original peer and runner remain
fixed. The original helper-pin path set contained two historical hash changes;
preparation records verified values from the completed W2-03 pins and refuses
later drift. Old packages were not edited.

Package01 later stopped after a passing baseline native postflight: root's
reducer wrongly required positive `present_clock_service.completions`, a router
counter that stays zero on this owned-ring path. The candidate never launched.
All cleanup passed;01 stays failed and immutable. Three interior observations
show46920 calls,45721 eligible calls,78250 eligible entries,80648 scanned entries
and1199 selections over1199 native completions. The counter scopes are distinct;
these instrumented counts do not price CPU cost.

Fresh `continuous-collect-work-02` replaces that router-activity predicate with a
descriptive positive native-journal completion count in(first,last]. Router delta
is still reported, every collection invariant and exact timestamp join remains,
and all sources/binaries/workload are unchanged. Saved01 inputs fail the old
reducer and pass the new one; boundary/refusal tests and hashes are retained.
Both read-only reviews and sealed check-only gates pass. Manifest SHA-256:
`46427174695f867477b4d19b57bc4406fa5c50ae5345fab66b9974eb99b5da5d`
(140files,37external pins). Root receipt `diagnostic-seal-review-02.json` in the
same collect-idle evidence directory has SHA-256
`cb080f6f2633363947797a7a0480de6728afbf2ad70d25738d116757514c65fd`.
niltempus completed02, both arms passed postflight and root saved-data audit, and
mechanism qualification is closed. Across three interior observations per arm,
baseline executed 46942 scans (45743 eligible); candidate skipped 45819 of
47019 calls and executed 1200 scans. Candidate skip fraction is 97.45%.
Baseline eligible selections were zero; the non-eligible retiring walks remain.
The covered intervals are about 10.01 seconds, with 1199/1200 descriptive native
completions. There is no per-call/frame join, full-window extrapolation or CPU
claim. Identities, anchors, input hashes and PAM/VT cleanup passed. Root audit
`post-run-root-review-02.json` in the same evidence directory has SHA-256
`a3eb4ee105b3de9f1cb07c759cda64a0d38bd5979c685fe6df16e676b8c4266d`.

`continuous-collect-idle-01` is now sealed for the isolated uninstrumented ABBA
against the original host. Its prerequisite binds 70 saved evidence inputs;
validation was refreshed after the prerequisite and refusal test were added.
Manifest `77da74f6173358fd0562381c028e34f591dfd7b8620e0c5df814bf2dcaa8a736`
binds 127 files and 45 external pins. All four exact-artifact SSH/panel check-only
gates passed without launching Session. Root receipt `cpu-seal-review-01.json`
has SHA-256 `2179f7f8e88d2358708f8e2165712724419cd48035766fa76c551e2cc0e22849`.
Original host `3897c98c` and guard-only host `682a781f` use the same feature recipe;
peer `e730fef6` and runner `62df9c30` are fixed. No diagnostic host enters this ABBA.
niltempus launches with `bash ~/.local/state/t331/continuous-collect-idle-01/run.sh`.
Builds, tests and mutations are held through the native attempt and root audit.
One ABBA remains the benefit/regression screen;
if inconclusive, stop this lane and move to W3. A100ns/walk estimate is a prior,
not a measurement: neither counter movement nor an unresolved CPU interval
establishes a sub-resolution gain. No repeated tiny-gain hunt. Builds are serial
and use separate cargo slots;
no other optimization is bundled, and niltempus alone launches native packages.

The CPU ABBA subsequently completed all four arms. Root independently checked
raw tick brackets, native anchors and joins, executable/device/inode/argv and
PID/starttime identities, all source and artifact pins, the mechanism prerequisite,
latency/cadence and PAM/VT/outer cleanup. Every gate passed; no diagnostic collection
records appeared. Combined candidate-minus-baseline is **[-35,+45] us/frame**
(midpoint +5, +0.38%); Session **[-22.5,+17.5]**, peer **[-12.5,+27.5]**.
Pairs are +10 and 0. All intervals contain zero: **INCONCLUSIVE, NO PROMOTION**.
This closes the collect lane under its stop rule; no repeat, equivalence or
below-resolution saving claim. Mechanism qualification remains separate.
Submission-to-completion medians in b1/c1/c2/b2 order are 7513/7511/7510/7507 us;
p99 is 7620/7633/7631/7628. Completion-gap medians are 8342 us throughout,
maxima 8347–8348. These are accounting bounds and kernel completion spans,
not confidence intervals or end-to-end latency. Root receipt in the same evidence
directory: `cpu-post-run-root-review-01.json`, SHA-256
`7c3af5ec0478b1a2a0318b90a2c0f9044b0934f775ec4d315a94799e3c868b38`.
The benchmark uses Vello/wgpu in the peer, GPU texture readback to RGBA, then
owned-ring pixel upload. It does not exercise the experimental shell Draw protocol
or direct DMA-BUF transport. Native-run hold is lifted after audit; frozen W2 and
sealed packages stay untouched. Next work is written/source-trace only.

niltempus requested the next two decisions on the immediate critical path after
collect-idle qualification. First, W3's written reconciliation must use the
existing [standing-credit design](../investigations/tubnycgx-can-a-bounded-frame-stream-cut-per-frame-control-exchanges-without-weakening-custody.md),
trace post-W2 demand/permit dependencies, and retain bounded credits, expiry,
fresh pacing/admission, response reservations and cancellation/revocation
obligations. W2 demonstrates retire-exchange removal and CPU benefit, not a
measured reduction in wake counts. D1/t341 still gates any new allocation.
Second, decide fork maintenance versus upstream encoder API for single-submit.
Its combined interval is still [-55,+25] us/frame, with an unexplained Session
increase. The peer result alone does not authorize productization. No stacked
experiment, new native package or implementation is authorized by these written
follow-ups; each needs its own reviewed mechanism and qualification decision.

Do not reject an improvement because its interval excludes zero.

Keep initial Cargo jobs at two per lane, reuse existing pools where their source
identity is correct, and never share a target directory across worktrees. Record
signing failures without changing gpg-agent; unsigned work remains reviewable but
cannot enter a sealed source set. No unrelated cleanup, push or merge is part
of the immediate experiments.

### Implementation checkpoint, October 28

`continuous-single-submit-01` completed all four arms after independent root and
Muse reviews. Root rechecked the sealed manifest, raw CPU identities and tick
brackets, native generation/anchor joins and interval arithmetic; Muse separately
reproduced the result. Combined candidate-minus-baseline is **[-55,+25] µs/frame**,
midpoint -15 (-1.145%): inconclusive, no promotion. Peer is [-50,-10] and Session
[-5,+35]; the Session movement is unexplained. Pair midpoints are 0 and -30.
Completion gaps have median 8342 µs and maxima 8347–8350; all postflights and
cleanup receipts passed. Pair latency medians move -17/-4 µs, without a common
end-to-end latency claim. The native submission count was not instrumented;
the baseline two-submit control remains reported/reconstructed.

The no-retry package remains unchanged. Root's durable saved-data audit is
`continuous-cpu-optimization-01/single-submit/post-run-root-review.json`, SHA-256
`fb601ff619bd60c1e4f9354e711d38a9a210063e0de60dd4745edf70c9c9bbc7`.
The build/test hold ended after completion; attribution and other isolated work
resumed. Keep runner binary `62df9c30` from source `2329fca7` for packages that
inherit its validated recipe; do not substitute a current main-pool binary.

S1 default-off wiring is signed and clean at `18eb3302`. Root and Muse found no
code blocker; the full native-session/capture/probe library gate passed 1119,
zero failed, 65 ignored. Its isolated release is `6508a9ed`; actual compiler
commands confirm owner-probe, capture and native-session with custody-dispatch
disabled. `continuous-owner-probe-01` is being staged, unsealed, as a host-only
ABBA against d9116ff0 with the original peer. Its authentication fixture uses
supplied authority and does not prove Factotum or protected launch custody.
Probe re-waits add waits to experimental counters: compare full passes and
completed quiet re-waits, not baseline wait attribution as identical semantics.

W2 host `88c1cda50` passed 1108 native-session/capture/W2 tests, 65 ignored,
zero failed. Its 36 tracked KDL files changed from 0664 to 0644 without changing
bytes. Peer `b12b0a1c` counts successful sends and validated releases; historical
peer end bytes stay unchanged. Runner `17dc6a6f` rejects explicit-null counters
and Python bool/float numeric aliases; its 472 xtask tests and focused Python
gates passed. The runner proves paired settings and counts, not host build
features. Before sealing, the package must bind the exact host binary hash to
its signed source/build receipt and run that artifact's validate-session-args
on the paired argv. Local experimental source review is closed; isolated
host/peer/runner releases are authorized, not native execution or promotion.

The attribution host is signed at `5e6db9f` (parent pass-cost `026eb3282`), release
`16f10191`. Runtime capture tests passed 793 with 41 ignored, Session parser 10;
Clippy, fmt and layout passed. Independent review covered actual decode/admission
and journal publication boundaries. The separate runner `8fbd1708` forwards only
exact `SOPHIA_SHELL_WORK_COST=1` in addition to the two existing opt-ins; release
`e0b7f1a1`. `continuous-shell-work-cost-01` is being staged with the unchanged
Phase-0 peer `1d9a76a`/`95aa00f8`, two fresh diagnostic arms, and no CPU comparison.
Twenty-seven bounded rows per snapshot distinguish incoming staged-record classes,
turns containing each class, outgoing FramePermit journal commits, inclusive
worker stages and authority sites. Each thread retains its own window; invalid
clocks/counters refuse attribution. This is mechanism evidence, not a saving.

### Completed captures and next gate, October 28

The earlier staging descriptions above are historical checkpoints. Attribution,
S1 and the W2 side-effect screen have now completed; their sealed packages remain
unchanged. Root recomputed saved reductions/raw CPU bounds and checked integrity,
identity/native anchors and cleanup. Claude and Muse independently reproduced
CPU arithmetic and receipt constraints with their stated review limits.

- `continuous-shell-work-cost-01`: two valid diagnostic arms. About 91 custody
  checks and 121 settlement calls per descriptive completion, 99.17% of settlement
  calls empty. Inclusive custody 100–101 us and settlement 67–68 us are not an
  additive budget. Worker copy 17–18.5 us/job is inside validation 43–46 us/job;
  clocks and accounting perturb execution. See the [complexity/repetition note](../investigations/p4jd1ymh-which-complexity-and-repeated-work-costs-belong-on-the-frame-cpu-critical-path.md).
- `continuous-owner-probe-01`: all four arms passed, but combined difference is
  [0,+80], Session [+25,+65], peer [-25,+15] us/frame. Both combined pair midpoints
  are positive (+30/+50). Quiet re-waits are 35/10187 and 46/10177 attempts over
  selected intervals; this proves reachability, not passes saved or fallback cause.
  No promotion; park S1. One screen does not identify marginal probe overhead.
- `continuous-retire-on-present-screen-01`: all four arms passed. Combined
  [-40,+40], Session [-17.5,+22.5], peer [-22.5,+17.5] us/frame meet the declared
  50/25/25 upper margins. Original versus new host+peer with W2 off is a side-effect
  screen, not equivalence, zero effect or a gain. Candidate receipts are exact
  r10/0x8183 with explicit-retire/release counters (2119,2119).
- Next, `continuous-retire-on-present-01` uses host `2eeb7a71`, peer `e2a47b47`
  and runner `7a952dfc` unchanged in every arm. Only paired W2 policy changes:
  off r10/0x8183/(2119,2119), on r12/0x28183/(0,2119). Exact final host argv
  preflights accepted 13/14 arguments device-free. The package is staged,
  awaiting final root review/seal; no enabled native result exists yet.

Durable root receipts under `continuous-cpu-optimization-01/` are
`shell-work-cost/post-run-root-review.json` (91a209c6),
`turn-proof/post-run-root-review.json` (7b819266), and
`w2-screen/post-run-root-review.json` (d2dce4e3). Bounds are tick-accounting
intervals, not confidence intervals. No completed candidate above is promoted.

### W2 enabled attempt qualification correction

`continuous-retire-on-present-01` stopped after baseline b1 and enabled c1.
The enabled capture completed all 2120 joins, r12/0x28183, zero explicit retires
and 2119 validated predecessor releases, with clean PAM/outer cleanup. Its
postflight nevertheless failed; the package stays failed and is never edited
or rerun. Root's failure receipt is `w2-effect/failure-review-01.json` under
`continuous-cpu-optimization-01/`, SHA-256
`d26b14e2c14e736aeaf4cee7092b96bc7eaeef7929b6aff41f62494418cdc993`.

The old resource check required zero retiring bytes and 368640 final presented
resident bytes. That encodes explicit retirement after Presented. With W2, the
Presented event transfer commits the predecessor intent before the Session logs
usage; resource-service journal confirmation happens later. All 2119 successor
presented rows therefore show resident184320, retiring184320, backing368640,
staging0. Successor prepared rows remain resident368640, retiring0. This is
retained accounting at a different phase, not evidence of a leaked extra buffer.
Root's package review missed this semantic difference; synthetic receipt fixtures
had not represented the changed accounting phase.

A fresh `continuous-retire-on-present-02` is being prepared with no source or
binary change. Preserve off/legacy acceptance. For declared-on mode require exact
prepared/presented generation coverage and phase tuples: first generation both
184320 resident/0 retiring/184320 backing; successors prepared368640/0/368640,
presented184320/184320/368640; staging0 throughout. Keep exact release counters,
joins and cleanup checks. There is no final drain accounting row: the last
predecessor's release is qualified by the peer counter, not a nonexistent next
prepare. Saved failing data and wrong-phase/count/bytes mutations must discriminate
the new gate before independent review and seal. No CPU verdict is drawn from
this incomplete ABBA and no acceptance is retroactively granted to attempt01.

Package02 is now sealed after root, Claude and Muse review. Its exact enabled
gate also requires alternating prepared/presented rows for each generation.
Saved01c1 reproduces both old failures and passes only the revised accounting;
saved01b1 has identical old/new results. Phase/charge/order/declaration/release
mutations refuse. All four exact-artifact argument checks and sealed SSH/panel
check-only gates passed without a Session launch. Sources and binaries did not
change. Manifest SHA-256 is
`b7fc9b00345fe9f71a40e59ab349e1496ba80cba7288a77276078a96a24cb0c6`
(109 files, 534 external pins). Root's receipt is
`~/.local/state/t331/continuous-cpu-optimization-01/w2-effect/package02-seal-review.json`,
SHA-256 `0bd375ff66a16a1115d5b27adcbff7da259620658d4b94d5f20e67609bbb7729`.
The saved01 sibling is an offline test fixture, not a launch-time test.

### W2 effect result and confirmation, October 28

Package02 completed all four arms. Root verified the unchanged manifest and
external pins, every retained analysis input hash, exact postflight reduction,
bound process identities through the CPU brackets, kernel generation joins,
phase accounting, release counters and clean PAM/VT/outer recovery. Claude and
Muse independently reproduced the arithmetic and mechanism from saved data.

| Scope | Disabled mean bounds, µs/frame | Enabled mean bounds | Enabled minus disabled |
| --- | --- | --- | --- |
| Combined | [1300,1340] | [1207.5,1247.5] | **[-132.5,-52.5]** |
| Session | [835,855] | [765,785] | **[-90,-50]** |
| Peer | [465,485] | [442.5,462.5] | **[-42.5,-2.5]** |

Combined midpoint reduction is 92.5 µs/frame (7.01%); pair midpoints are -100
and -85. Raw Session ticks are 170/154/156/168; peer ticks 95/91/90/95 in ABBA
order, with inner and outer deltas equal. Explicit retire requests fall from
2119 to zero while all arms retain 2119 validated predecessor releases and all
2120 presented generations. Disabled receipts are r10/0x8183; enabled are
r12/0x28183. This proves the exchange path, not syscall or owner-wake reduction.

Submission-to-kernel-completion medians are 7503/7589/7598/7503 µs: enabled
pair increases are **86 and 95 µs**. P99 also rises. Completion gaps retain an
8342 µs median and 8347–8348 µs maximum; all sampler late-slot counts are zero.
Earlier submission relative to fixed scanout is a possible explanation, not
an observed cause. There is no end-to-end or visual-latency measurement.

Verdict: positive W2 effect in this experiment; all three CPU accounting
intervals exclude zero. **No promotion.** One ABBA is not a confidence interval
or a general result. Root's audit is
`~/.local/state/t331/continuous-cpu-optimization-01/w2-effect/post-run-root-review-02.json`,
SHA-256 `01aaecb38f047b8e432af80fb885325ed7b0c00b9ac235ba562e1855b3282b66`.

Prepare one fresh `continuous-retire-on-present-03` confirmation ABBA with
identical frozen artifacts, workload, gates and analysis. Report it independently
beside02, with latency visible; do not pool away disagreement or run until a
desired result appears. No production changes or additional mechanisms enter
this comparison. Public protocol allocation, C parity and upstream SDK pin
remain separate integration gates. Attempt01 stays failed and untouched.

Confirmation03 is sealed after root, Claude and Muse read-only review; all four
sealed SSH/panel check-only gates passed without native execution. Verifier,
analysis, runner, recipe and binaries are unchanged from02; only paths and prior
evidence differ. Manifest SHA-256 is
`1409625822a51769f0c4b279e4a910ab848755daa18ec5211d4212b423d2ccc3`
(116 files, 534 pins). Root receipt
`~/.local/state/t331/continuous-cpu-optimization-01/w2-effect/package03-seal-review.json`
has SHA-256 `e8e37dc998438de1151d17cdf483d87ddbd92c8a3ca583915f54da288401f3aa`.
Launch remains niltempus's through `continuous-retire-on-present-03/run.sh`; the
build/test/mutation hold lasts through the attempt and saved-data audit.

### W2 confirmation result, October 28

Package03 completed four arms and passed root's saved-data audit: unchanged seal
and pins, exact signed clean source closure, all analysis input hashes, raw
process identities and CPU brackets, native joins, phase-accounting and release
receipts, and clean PAM/VT/outer recovery. Claude and Muse independently agree.
The two experiments remain separate, without pooling:

| Scope |02 enabled minus disabled, µs/frame |03 enabled minus disabled, µs/frame |
| --- | --- | --- |
| Combined | [-132.5,-52.5] | **[-112.5,-30]** |
| Session | [-90,-50] | **[-75,-35]** |
| Peer | [-42.5,-2.5] | **[-37.5,+5]** |

Confirmation03 combined midpoint is -71.25 µs/frame (-5.44%), with pair midpoints
-75/-67.5. Session midpoint is -55 (-6.57%); the peer-only interval includes
zero in03 and is not independently resolved by this block. Raw Session ticks are
168/156/157/167; peer 94/91/91/94 inner, with95 outer only for b2. That last
bracket explains03's slightly wider combined interval; it is retained.

All arms again present2120 generations. Explicit retire requests are2119 off
and zero on, with2119 validated releases in both modes. The end event remains
schema7 with `retire_counter_schema=1`. Negotiation and phase tuples agree with
the declared modes. This demonstrates the protocol path, not measured wake or
syscall reductions.

The latency observation also repeats: submit-to-kernel-completion median pair
changes are **+77.5/+67 µs**, p99 **+75/+69 µs**. Completion gaps retain median
8342 µs and maxima8347–8351, with zero sampler late slots. Cause and visual or
end-to-end latency remain unmeasured; do not call this shift harmless or a
photon-latency regression from these receipts alone.

Verdict: **W2's combined and Session CPU benefit is reproduced for this workload;
the experimental performance gate is closed successfully.** No fourth run is
planned. This does not close public protocol allocation, C SDK parity, upstream
SDK provenance or product acceptance of the latency tradeoff. Preserve the
default-off policy and frozen experimental trees until reviewed integration.
These are accounting intervals, not confidence intervals or a general CPU floor.

Root audit:
`~/.local/state/t331/continuous-cpu-optimization-01/w2-effect/post-run-root-review-03.json`,
SHA-256 `8f47eb4433a538d818594d4466b90b541f69eabe5932cf07f379d505f7fc2869`.
The native hold is lifted after this audit; sealed packages and release/source
identities stay frozen. Claude maps the remaining integration work, and Muse
traces empty settlement/collection obligations, both read-only before new code.

### Test-environment disposition, October 28

The reported native-session run failed 61 tests. Using the same retained test
executable (SHA-256 `f7c8f4bdcbe2262ab762cd66eb86e633ce996f65687342eab7e26b70ac6908d6`),
root reran exactly those 61 in a device-free Bubblewrap namespace with a fresh
`/tmp`: original checkout KDL modes produced 0 passed / 61 failed; byte-identical
private read-only overlays for 36 tracked KDL files produced 61 passed / 0 failed.
The original checkout remained unchanged, including its 0664 modes. Both outcomes
and the earlier incomplete-overlay attempt are retained under
`~/.local/state/sophia/cpu-gates-20261028/`; the complete counterfactual receipt is
`tracked-kdl-mode-proof.json`. This proves the metadata cause for those failures,
not the full source provenance of that old executable or a passing new release
gate. Each new host still needs fresh tests on its exact source with owner-safe
fixture/config modes. Never weaken `ConfigIoError::UnsafeMode` to make tests pass.

The renderer `filter_map` lint is feature-dependent: the ManagedCapture arm uses
`?` only with `experimental-shell-capture`. The baseline release recipe enables
`native-session,experimental-shell-capture`. Check that actual feature closure;
do not blindly replace `filter_map` with `map`, suppress warnings globally or
call an unrelated feature configuration passing. Fresh results remain required.

### Frame-stream architecture

Muse's [standing-credit design](../investigations/tubnycgx-can-a-bounded-frame-stream-cut-per-frame-control-exchanges-without-weakening-custody.md)
is on the critical path now. It keeps W2 retirement and image custody separate,
replaces repeated demand/permit with bounded pacing credit, and adds exact
terminal-outcome replenishment. Initial credit expiry starts at server grant;
replenished expiry starts at server commit, never client receipt. Prepared cannot
replenish; configured rate and per-generation response reservations still apply.
Expiry closes the stream and requires explicit reopen. The note is a design
deliverable, not permission to bypass those checks or implement a public wire
revision. Counter attribution and the device-free state-machine proof precede
production wiring. Record counts alone do not predict turns or CPU savings.

## Evidence, with its limits

All CPU figures below are microseconds per completed frame. CPUwin ranges are
accounting bounds, not confidence intervals. External rows cover bound server
and client thread groups, not the whole desktop or kernel workers.

| Evidence | Result | What it establishes |
| --- | --- | --- |
| `desktop-cpu-04`, Sophia, instrumentation none | Session 835–855; peer 465–485; combined 1300–1340 in both repeats | Current concrete owned-ring path at 119.88 Hz; not a lower bound on the architecture |
| Same comparison, XLibre | Server 75–95; combined 85–125 in both repeats | CPU-filled SHM strip, PageFlip off workaround, COPY at vblank; not proof of per-buffer scanout or identical producer work |
| Same comparison, niri | Combined 300–340 and 295–335; server 275–295 | Same strip geometry/cadence; CPU producer differs from Sophia's GPU render/readback |
| `continuous-pass-stage-cost-01` | About 9.05/9.02 wire-started passes per interval; 455/452 owner-body µs per interval, about 71% of owner body | Work to investigate, including useful turn work and all services in those passes; not removable overhead |
| Same diagnostic, peer main thread | Render/readback 327/311; ring upload about 17; total 497/480 | Different frame-function window, generations 121–2120; helper threads and GPU time excluded |
| `continuous-ack-coalesce-02` | Combined difference [-62.5, +22.5], midpoint −1.52% | Inconclusive; neither cheap framing nor per-record causality is proved |
| `continuous-single-submit-01` | Combined [-55,+25], peer [-50,-10], Session [-5,+35] | Complete isolated ABBA; combined inconclusive, no promotion; no native submission counter |
| `continuous-release-overlap-01` | Combined difference [-55, +25], midpoint −15 (−1.14%); peer [-15, +25], midpoint +5; Session [-40, 0], midpoint −20 | Inconclusive; no resolved peer saving and no syscall counter proving fewer waits |

Release-overlap's latency medians increased by 39 and 46 µs in the adjacent
pairs, with counted completion gaps 8335–8348 µs and no missed interval. These
are submit-to-vblank-completion spans, not a common end-to-end latency metric.
The c2 Session CPU dip is unexplained; an unchanged binary does not exclude an
indirect scheduling effect. All four postflights and cleanup receipts passed;
120 input hashes, CPU bounds and 2120 kernel joins per arm were checked.

The earlier 10–20 us memcpy-speed estimate from Claude, repeated by Muse, was
withdrawn as a measurement. The later attribution capture now measures the
worker's inclusive immutable-copy stage at 17–18.5 us/job and custody calls at
about 1.09–1.11 us/call under instrumentation. These are not uninstrumented savings
or isolated memcpy cost; peer `ring_upload` is still a different scope. Allocation
churn as a dominant explanation remains unmeasured. Flat self-time does not
establish irreducibility. Do not add inclusive profile scopes together.

## Contracts that every candidate must retain

- The client cannot change bytes after immutable acceptance. Reusing storage
  does not transfer authority or permit premature reuse of a leased version.
- Admission reserves the required bounded credits. Failure, cancellation,
  supersession, expiry and revocation settle their obligations exactly once.
- Keep exact resource generation, grant, output and candidate identities.
  A stale completion or replay cannot affect a replacement grant.
- Candidate outcome ordering and release-after-last-consumer remain intact.
  Retiring storage stays charged while a renderer or capture consumer holds it.
- Preserve the existing fresh authority checks at admission and image-service
  boundaries. A cached positive result or a wider observation window is a
  separate authority change, not an incidental optimization.
- No busy loop, renewed deadline on each wake, lost wake, starvation or skipped
  failure cleanup. Preserve the complete readiness set and retained input.

These follow the [one-core authority decision](../decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md),
the [shell file contract](../../sophia-shell-files.md),
[image-channel contract](../../sophia-image-channel.md) and
[launch authentication contract](../../factotum-launch-authentication.md).
This plan changes none of them.

## Investigation and candidate order

### 1. Reduce admission/control exchanges: implement the reviewed W2 design

W2 removes one explicit `ResourceRetire` exchange per successor, not a proven
number of socket calls or owner wakes. For a successful 2120-frame run there
are 2119 predecessors: the original path sends 2119 retire records; W2 sends
zero. Both receive 2119 predecessor releases. The final displayed resource
remains owned until disconnect. No permit is made implicit by this proposal.

The draft follows the existing runner request/plan/CLI plumbing: an off-by-default
build feature, an explicit host flag, an owner-local permit for the authenticated
bar attempt, and a paired peer key. Reject policy/key mismatches before launch;
initially refuse non-files, non-owned-ring and untested DMA paths. A CLI flag is
an experimental owner setting, not a new privilege boundary or proof that only
the runner can enable it. Pin the complete host, SDK, peer and runner closure.

The reviewed design closes these requirements; preserve them in implementation:

1. The current schema-7 journal has no retire/released events. Use aggregate
   end-event counters, not thousands of new per-frame lines. A versioned additive
   extension (`retire_counter_schema=1`) records `explicit_retires_sent` and
   `predecessor_releases_received`: explicit mode (2119, 2119), W2 (0, 2119).
   Count successful logical sends and exactly validated releases, not expected
   frame totals. This is not a syscall counter. New qualification requires and
   validates the extension in both W2-build modes; old readers ignoring it are
   not evidence. The original control has no such fields. Preserve old packages
   and per-frame/prepare lines; acknowledge the new end line is not byte-identical.
2. Use a peer SDK revision containing the reviewed r12 owned-ring mapping and
   exact welcome checks (`1951d597` or a reviewed successor). Peer `752ef08b`
   pointed at `8b1f7042`, which was insufficient for live r12 owned-ring;
   `b12b0a1c` now pins `1951d597`.
3. Distinguish a side-effect screen (original artifacts versus W2 artifacts with
   policy off) from the W2 effect (identical W2 artifacts, paired policy/key off
   versus on). An interval containing zero does not prove equivalence. Declare
   an acceptable regression/equivalence margin before launch; insufficient
   precision is inconclusive, and a real improvement is not a failure.
4. Specify instrumentation **none** for the CPU comparison, not merely “no
   profiler.” Work-stat diagnostics remain separately labelled. Require the
   exact negotiated revision/capabilities and attempt identity; the extended one-time
   host receipt must have tested parsing and rejection cases.

Implement only the approved wiring in isolated trees,
test feature-off/flag-absent defaults, role/source/key refusals, exact negotiation
and missing/malformed counters. Then review provenance and package one candidate
with its own ABBA. No native package is authorized by this note.

### 2. Avoid unnecessary whole-owner passes: S1 tested and parked

S1 is an event-file-read-only neutral-prefix probe, not the earlier broad
`turn_connected` shortcut. ACK, flush, submit, open and other requests remain
normal-pass work. Existing scaffolding stops before consuming a nonpermitted
request and resumes it once in the normal path.

The original pre-wiring requirements were to close authentic-custody integration and
quietness fixtures, complete the Session gate wiring review, and prove the
send-before-notify case and keyed failure retention. Exit on mixed/error
readiness, authority work, ring, disconnect, nonquiet state or burst limit.
Keep the original finite deadline and never clear the wake in the probe.

Predict converted event-read wakes, full passes per completed interval and
unchanged outcomes. Measure conversion first. If conversion is rare, stop; the
whole wire-started body is not a defensible savings estimate. Use a separate
candidate and ABBA, without W2, to identify its effect.

### 3. Use attribution to select a bounded empty-work candidate

The completed diagnostic supplies the first split. Follow the
[bounded complexity/repetition investigation](../investigations/p4jd1ymh-which-complexity-and-repeated-work-costs-belong-on-the-frame-cpu-critical-path.md)
for empty settlement/collection gates after W2. For any unresolved distinction, propose a
small opt-in diagnostic split at actual worker stages: immutable capture/copy,
admission/reservation, completion settlement and retirement. Name the thread and
window for every clock and reconcile the measured stage totals with their own
denominator. Peer upload time cannot stand in for Session copy time.

Only then select a change: bounded allocation/storage reuse if allocation or
retirement dominates; a copy-path change if destination-copy CPU is material.
Keep the current two-slot workload and lifetime contract. Never call a writable
producer slot immutable merely because it is reused predictably. Test partial
updates, stale pixels, wrong generation, cancellation, size/layout changes,
late consumer release and device-loss failure where applicable.

The existing single-GPU-submit peer prototype targets render/readback separately.
It is not mixed into W2, S1 or a custody candidate, and its offscreen correctness
and queue-count evidence does not establish a native saving.

### 4. Price repeated authority checks before proposing a change

Count `export.poll` and liveness checks by call site, operation and owner turn;
distinguish required boundaries from repeated checks with the same inputs.
Measure their CPU contribution as well as counts. A low count does not prove a
small cost, and a high count does not prove redundant authority work.

Any diagnostic uses bounded aggregation and an opt-in default that reads no
extra clocks when disabled. Its clock/read counts and perturbation are recorded;
no per-operation log flood. If a new check-sharing design emerges, specify which
revocation observation can arrive between checks and how it is handled before
requesting authority review. Existing negative custody-dispatch results remain
part of that decision. Do not revive the same experiment without new evidence.

## Measurement and stop gates

Use existing captures to inventory logical records per turn and turns per
completed interval before adding instrumentation. Classify record kinds and
ordering constraints: multiple records per turn alone do not rule out scheduling
improvements. Earlier batching results and EBUSY-until-covering-ACK semantics
must be accounted for before selecting another batching candidate.

For each approved experiment:

1. Freeze the hypothesis, predicted counter, exact source/dependency/build
   closure, workload, CPU window and latency/cadence/cleanup limits before runs.
2. Prove the changed contract path device-free with focused failure mutations.
   Resolve relevant failing tests or document why they are outside the gate;
   do not present the unresolved broad session suite as passing.
3. If new diagnostic instrumentation is needed, propose it separately on the
   pinned baseline. Diagnostic CPU is not silently compared with uninstrumented
   CPU. A counter should identify the mechanism, not count wrapper calls alone.
4. Root reviews and seals a fresh no-overwrite package; niltempus launches through
   the existing SSH/PAM/VT handoff. Old attempts and failures stay intact.
5. Use the same changing strip, two slots, 2120 frames and kernel completion
   anchors 120→2120 (2000 intervals), DP-1 at actual 119.88 Hz, VRR off. Preserve
   all arms of each isolated ABBA, process identity, joins and cleanup receipts.
6. Promote only with the declared CPU benefit resolved by the accounting bounds,
   the predicted mechanism demonstrated, and correctness/latency/cadence gates
   met. One screen is not a confidence interval. Require repeatability before
   generalizing; if bounds or counter are inconclusive, retain the result and
   stop or propose a specific next discriminator. Do not rerun until a desired
   answer appears, bundle candidates, or claim shifted work as a saving.

## Connections and exact evidence

The historical source baseline for the continuous Sophia diagnostics is host `d9116ff0`
with integration/peer `748c325`, unless a package explicitly pins another pair.
All local evidence below is under `~/.local/state/t331/` on crunch:

- `desktop-cpu-04/report/{report.md,report.json}`: uninstrumented display/cadence-matched rows with different pixel producers,
  bound-process and pixel-producer limits; XLibre COPY-at-vblank qualification.
- `continuous-pass-stage-cost-01/analysis/sophia{1,2}.json`: diagnostic owner
  pass and peer-stage costs; the windows and threads differ.
- `continuous-ack-coalesce-02/analysis/summary.json`: inconclusive A1 ABBA.
- `continuous-release-overlap-01/{result.json,analysis/summary.json}` and its
  per-arm postflight/input hashes: complete, inconclusive, never rerun.
- `continuous-frame-cpu-02-recovery/analysis/`: profiled attribution only;
  the original failed capture remains failed.

The November component-walk investigation also reuses these lanes. Each keeps
its own pinned source, workload and instrumentation; their costs are not
interchangeable with the post-A3 lean SFT lane:

- `continuous-shell-work-cost-01/runs/sophia{1,2}/session.log`: raw
  `sophia_shell_work_cost` receipts from `cpu-shell-work-cost` at `5e6db9f99`.
  The analysis JSON's empty owner stages are not evidence of zero owner cost;
  any new attribution must reduce the raw rows and retain their window limits.
- `cpu-decomp-03/changing/analysis/r60c1/owner-cost.json` and its raw session
  log: instrumented, pre-A3 decomposition at `d43c4feb0`. Independent recounts
  are in `~/.local/state/cpu-decomp-03-postrun-audit-claude-01/`, including
  `per_pass.json`. Wait labels identify the wait recorded in a pass, not proof
  that its wake caused every operation or CPU cost in that pass.
- `cpu-syscall-census-01/census/counts.json`: pre-lean W2-on syscall frequency,
  with separate owner, worker, other-thread and peer windows. The corrected
  report is `~/.local/state/sophia-syscall-census-analysis-01/REPORT.md`, and
  the independent audit is `~/.local/state/sophia-syscall-census-01-audit-claude-01/`.
  Error numbers have no errno attribution; call counts are not CPU costs or
  evidence that an authority check is dispensable.
- `svc-01/changing/analysis/summary.json`: A2/A3 receipt-only comparison;
  `~/.local/state/sophia-t344-native-receipts-01/` holds the independent
  recount and result seal. One Service wait per completion remains, with its
  observed trigger changing from timer to shared owner ring. No CPU or latency
  effect follows from this comparison.

- `svc-02/changing/analysis/summary.json`: B4 component subscription receipts;
  `~/.local/state/sophia-b3-native-receipts-01/` and the separate
  `sophia-b3-native-receipts-audit-claude-01/` hold matching recounts. Blind
  turns change from one to zero per completion, observed turns from three to
  four; owner passes stay four. These counters do not measure fallback or
  accept syscalls, CPU savings or latency.

Historical branches are located by ref and commit, not by assuming a worktree
still exists. These are investigation inputs, not a recommendation to stack
their changes:

| Lane | Branch and source | Evidence and limit |
| --- | --- | --- |
| R1 | `cpu/owner-self-wake`, `9923b899d` | `~/.local/state/sophia-r1-igpu-result-01/`: historical W2-on mean rule passed narrowly, variable pairs; unadopted, not an SFT measurement. |
| R2 | `cpu/metadata-readiness`, `b5eab0749` | Parked: the measured native lane does not construct `LiveMetadataShell`; not evidence for component-wire savings. |
| R3/E1 | `cpu/reap-on-readiness`, `ed888c011` | `~/.local/state/sophia-r3-e1-igpu-failure-01/`: baseline cadence refusal, no aggregate effect claim. The branch name does not establish pidfd-gated process reaping. |
| Owner waits | unchanged `892bd1436` | `~/.local/state/sophia-owner-pass-review-01/{NOTE.md,wait-deltas.json}`: historical interior wait deltas, not current per-pass CPU costs. |
| Decomposition | `cpu/decomp` `f0942beea`; `cpu/decomp-fix` `cab686fdb`; `cpu/decomp-fix2` `d43c4feb0` | Branch note `docs/notes/investigations/k6q1mv8p-where-does-the-real-sft-owner-spend-cpu-per-pass.md`; use the corrected package and audit above, not the earlier reducers. |
| Pass cost | `cpu/pass-cost`, `026eb3282` | Diagnostic per-pass accounting; verify activation and window before using it to price a current visit. |
| Collect/render | `cpu/collect-render`, `2a45d8ea3` | Separate source experiment; no qualified native saving is established by its presence in this index. |

Read branch-only notes with `git show <commit>:<path>`. Custody liveness
checks remain an authority-review question: neither a large historical bucket
nor an expensive syscall authorizes skipping them.

Branch-qualified investigations are not claimed merged into this notebook:

- `~/dev/sophia-cpu-w2`, `cpu/w2-prototype`,
  `docs/notes/investigations/qyktai1j-w2-retire-the-predecessor-on-presentation.md`:
  lifecycle proof `7cc36ebde`; host wiring `88c1cda50`, peer `b12b0a1c`,
  runner qualification `17dc6a6f`; local-only diagnostic provenance exceptions.
- `~/dev/sophia-cpu-turn-proof`, `cpu-turn-proof`,
  `docs/notes/investigations/4cm5nuda-turn-only-owner-pass-for-wire-wakes.md`:
  S1 boundary, default-off wiring and exact fixture/qualification limits.
- `~/dev/sophia-cpu-wake-design`, `cpu/wake-design`,
  `docs/notes/investigations/516tpvf5-wire-wakes-per-bar-frame.md`:
  W1 ordering proof and shelving decision.
- `~/.local/state/w2-prototype/lifecycle-receipts/{run3,f1-m4}/` and
  `owner-wait-m4-receipts/`: durable focused baseline/mutation receipts.

Related existing questions are [bounded independent upload concurrency](../investigations/gjov8u9g-can-independent-shell-uploads-progress-concurrently-without-weakening-custody.md)
and [prior 9P transport cost evidence](../investigations/yhsocuvc-what-prior-art-on-9p-transport-cost-says-about-the-shell-wire.md).
Neither is an authorization to change protocol semantics. This note records
the October 28 synthesis, implementation checkpoints and remaining gates;
it does not claim a measured improvement.
