---
id: 93fqmk14
date: 2026-12-26
kind: plan
tags: [plan, 9p, portability]
---
# Critical path to portable shared pixel memory and native application windows

## Scope and exit

On 2026-12-26 niltempus put cross-platform portability and the native
application protocol (t379) ahead of acceptance work on the installed
desktop, and approved this order. The Mini's Codex agreed to it the same
day, with the two dependencies and the recommendations recorded below.

The path has four stages. Each waits for the one before it.

1. Fix the shared pixel memory contract (t443). Done on 2026-12-26.
2. Build it once for both ends and prove it on each host (t444, t445).
3. Build the application protocol on it (t379), portable from its first part.
   Portability is part of this stage and of its exit, not left to stage 4.
4. Enable the pixel path on further hosts behind the contract: Darwin (t446),
   then FreeBSD (t377). The rest of the protocol already runs there.

**Changed on 2026-12-26:** t379 ends [without images](#t379), so the exit below is
not reached by it and has no date.

Exit: an ordinary application shows and replaces its frames over 9P on
Linux through the one pixel path, by the acceptance in the
[application plan](wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md);
the same client code runs against a headless receiver on macOS,
PureDarwin and FreeBSD with each host's storage guarantee proved by a
test that runs there; and a host that has proved nothing refuses image
negotiation.

**Two ways to run an app, 2026-12-26.** niltempus: "ah, the goal of running an
app on sophia across all platforms should have two goals: 9p (when 379 is
complete) and also x-authority...". So there are two tracks: native 9P (t379),
which is this path, and X11 through the X authority ([t460](#t460)). The X
track runs beside the path. It does not hold up t443, t444 or t379, and does
not wait for them.

Each track has one [proof app](#proof-app). Both run without a screen first. A
real display on another system is a later goal, and has no task yet. That order
is the lead's, not niltempus's words.

Beside the path, not on it: the X authority on other hosts (t460), the 9P
core's portability (t256, t447, t378), X authority hardening (t437, t420, t441,
t442) and Hagia's own ledger.

Off the path unless niltempus says otherwise: physical acceptance, the
release, install and lock runs, and acceptance of the Lom desktop. Those
rows keep their recorded state.

What is decided is in the
[shared memory decision](../decisions/mywfw51i-give-shared-pixel-memory-one-contract-with-a-storage-guarantee-proved-on-each-host.md):
one contract, the strict reading of what Session may rely on, and no ring
on a host that has proved nothing.

## Task details

### t443

On 2026-12-26 niltempus decided the fifteen items of the draft contract;
they are in the [shared memory decision](../decisions/mywfw51i-give-shared-pixel-memory-one-contract-with-a-storage-guarantee-proved-on-each-host.md).
What follows is the reasoning that was put to them.

**Done on 2026-12-26.** The [contract](../../sophia-shared-pixel-memory.md) is
accepted as version 1, after three independent reviews and the review of the
owner of both SDKs. That owner's signature names the closing commit, so it is
recorded in the ledger after it, and the commit lands on master only with it.
No host is qualified by this. What only a test, a measurement or a port can
settle went to t444, t379, t377, t378, t446 and t461, as each says below.

**Signed on 2026-12-26** by the Mini's Codex, owner of both SDKs, for C and
for Rust, naming commit `d91b2e83dfb30414e560ff754ec6c9af7d86242d`. The full
check on that commit ended with status 0: 10772 passed, 0 failed, 290
ignored. Before it, the Rust SDK check failed in one of five runs (t433).

Stage 1. Decide what is still open in the contract, then write it down as
one normative document that replaces the allocation rules in
[the pixel ring contract](../../sophia-owned-ring.md). Decisions, in the
order they unblock work:

1. **Allocator and handoff, first.** It fixes the first writable mapping,
   the seals, the direction of the messages and the lifetime. Codex
   recommends: Session creates fresh backing for each grant and
   configuration, maps it read-only, sends one writable handle bound to
   the authenticated client, and never reuses revoked storage. The
   controls on macOS, PureDarwin, Linux and FreeBSD support this. Today
   the client allocates after `RingAdmitted`.
2. **Byte budget.** A slot is limited to 4 MiB and holds neither
   application size: a tightly packed BGRA image is 8,294,400 bytes at
   1920 x 1080 and 33,177,600 at 3840 x 2160. Codex recommends whole
   images by opt-in up to 33,177,600 bytes, lower caps per grant, checked
   sizes, the rounded backing and the private retained frames charged
   before issue, no automatic rise of the old limit, and no bands in the
   first version. Bands of 4 MiB would need 2 offers a frame at 1080p
   and 8 at 4K, with rules for partial frames. The 4-slot limit would
   have to rise for 4K only if all bands must be resident together; an
   assembler that copies and releases each band could reuse slots, at
   the cost of completion, timeout and cancellation state for a frame.
   On 16 KiB pages three slots and two private images cost 41,492,480
   bytes at 1080p and 165,904,384 at 4K, before overhead.
3. **Slots and memory for a window.** Two slots are the least that lets a
   client draw while Session reads; three add one queued frame. With two
   private images that is 33 or 41 MB a window at 1080p and 133 or 166 MB
   at 4K. With three slots at 60 Hz a producer found its slot busy in 0
   of 24,000 frames at 1080p and 212 of 24,000 at 4K, all under load
   (`~/.local/state/t331/t379/first-step.md`). 4K does not fit the
   shell's shared 64 MiB store. Decide the limit for one application and
   for all, and whether a very large window gets two slots.
4. **The list of host guarantees and how a proof is reported.** No proof
   is inferred from the operating system or from bits the client sets.
   Say what proves that a producer cannot stall Session, as well as that
   it cannot shrink the source or make a read fault.
5. **The rest of the contract**, from Codex's review: negotiation of
   incompatible versions, explicit behaviour where unsupported, stale and
   replayed offers, revoke and resize with leases outstanding, and
   accounting that includes old grants.

A finding of 2026-12-26 that the contract must carry, run on Linux
6.18: the grow and shrink seals, which are all Sophia's receiver asks
today (`crates/sophia-runtime/src/shell_content/owned_ring/setup.rs`),
do not fix the pages of the source, so they are not enough for a mapped
read. `F_SEAL_FUTURE_WRITE` is needed as well, and a writable mapping
made before that seal keeps working. If Session creates
the memory, the handoff therefore needs an order: create, size, seal
grow and shrink, send the handle; the client maps writable and says so;
Session adds the future-write seal and checks the seals before it maps
or reads. A client that sets `F_SEAL_SEAL` first makes that add fail,
which is a refusal. "The producer cannot remove or replace backing
pages" is a guarantee of its own in the list, with its own test and
failing control. The Darwin and BSD equivalents are open.

Smaller questions from the first step, to settle in the same document:
one ring for a window, replaced when it grows; whether opaque XR24 is
allowed, which could skip a scan of 0.7 to 1.1 ms at 4K; whether Engine
receives owned bytes or a reference; whether the sealed buffer stays in
the scored comparison.

Exit: the contract document is accepted, the decision note's proposed
items are each decided, and both SDK owners agree it can be implemented.

### t444

**Done on 2026-12-29.** The [host results](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md)
cover both SDKs pinned by Sophia `bc63bcfb5`. The shared Rust crate
serves both ends on master. Linux, macOS and the FreeBSD and PureDarwin
guests passed the conformance checks. Both SDKs caught both changed
rows on each system. The inventory explains why the remaining readers
and checks differ.

Item 5 has a negative result. Linux pages remained readable after
object deletion. Keep sent sources charged until Session ends. A
separate Linux stream exceeded the proposed queue allowance. The
four guarantees remain unproved as a set on every host. Keep all
host gates closed. The byte contract and SDK pins stay fixed.

**2026-12-27, with t533:** the frozen records and limits stay. The exit now also needs the storage boundary of t533
stated, conformance rows for C and Rust, and evidence for all four guarantees on each host, with failures and blocked
hosts recorded. A writable mapping handed to a client gets no new evidence, and t463 is not needed for this.

**2026-12-27:** the state below is old. The byte contract is frozen and in both SDK pins, and the receiver reads shell
sources with the code of the SDK (8c286f514). Left: the release proof on Linux, the result of three hosts and the list
of duplicates.

**State on 2026-12-26:** protection of the source holds in the draft tests. The
whole copy does not yet meet its limit, so Linux is not qualified.

Stage 2. One Rust implementation of layout, records, copy and the
guarantee list, used by Sophia's receiver and the Rust SDK. The C SDK is
written independently against common test vectors. The Mini's opt-in
prototypes for receiver-created memory are the start; they change no
admission, public protocol or pin.

Conformance tests carry a control that must fail. They run natively on
Linux, FreeBSD and Darwin during this stage. A refusal on an unsupported
host is useful, but it is not a positive qualification. Both
cross-language directions are tested with a real handle passed between
processes.

The inventory at `~/.local/state/t331/t379/host-code-inventory.md` lists
what collapses: ring geometry in five copies, sealed memory creation in
seven, and the ring records, the copy with its generation check and the
Darwin Mach storage in three each. `sophia-protocol` already re-exports
the SDK's ring codec.

Exit: one crate serves both ends on master, its tests pass on the three
hosts with their controls failing as they should, and the duplicates
named in the inventory are gone or listed with a reason.

Moved here from t443 on 2026-12-26, by the numbers in the
[contract's list](../../sophia-shared-pixel-memory.md#moved-to-other-tasks):

- 5: a release proof on Linux, by `storage-release`.
- 10, settled by the SDK pin move: the record sizes and codes are frozen. The
  headers of the byte contract and of its four tables changed with it. No
  record, code or table row did.

The exit also needs 5 to have a recorded result on Linux. The byte contract
is frozen.
Items 6, 16 and 17 went to [t463](#t463) on 2026-12-26. On Linux the tests of
this task use a cooperating client and qualify nothing. Until 5, 6, 16 and 17
pass, Linux offers no pixel ring under the contract.

### t463

**Cancelled by niltempus on 2026-12-26, not done.** It had no owner. Nothing here
was proved, so Linux stays unqualified: Session offers no pixel ring to
applications there. Whoever wants to change that needs a new task with the exit
below. [t379](#t379) no longer waits for it.

The [contract's list](../../sophia-shared-pixel-memory.md#moved-to-other-tasks)
names this task beside items 6, 16 and 17. Both SDKs carry that text byte for
byte, so it stays as they have it. It means only that the items are open. The
task remains cancelled, and publishing the SDKs or moving Sophia's pin proves no
guarantee on any host.

**Images on Linux, decided by niltempus on 2026-12-26.** Only installed
applications that niltempus names get them, at first the colour client and the
demo of [t469](#t469). Every other application is refused as before. This
accepts, for those programs only, the risk that one which misbehaves holds up
the desktop. Linux is not qualified by it. The totals are 512 MiB for a launch
account and 1 GiB for all applications.

niltempus widened this the same day: for the colour client and the demo, and
for no other application, it also accepts that one which misbehaves ends the
desktop session. Session still states only the guarantees that are proved,
which today are none, and the client must ask for images under those terms.
The contract revision that says so is published only with a further approval.

It was split from [t444](#t444) the same day.

Qualify Linux against a client that does not cooperate. By the numbers in the
[contract's list](../../sophia-shared-pixel-memory.md#moved-to-other-tasks):

- 6: the four named storage tests on Linux, between two processes.
- 16: old pages that a pin keeps alive beside a refill are bounded, charged
  or ruled out.
- 17: Session's copy keeps its limit against a hostile client, and the
  storage tests also ran with swap in use.

The last recorded run failed its rules and stays failed.

Exit: 6, 16 and 17 each have a passing recorded result on Linux with the
controls failing, under limits fixed before the run, and an independent reviewer
agrees.

### t448

**Done on 2026-12-26.** The checks A1, A2 and A4 passed in the full check of
`066287c45`: exact pixels, settlement, idle cost, a stalled and a busy
neighbour, and a panel killed in its own process. The numbers of A3 are
recorded, and B1 is dropped. The two findings of A4 went to [t445](#t445).

It needed neither the contract nor the shared crate. The
baseline that t445 is measured against, then reused buffers alone so
that their gain is known apart from the mapped copy. From the plan at
`~/.local/state/t331/t379/t445-shell-baseline-plan.md`:

- A1: a harness that checks exact pixels for every frame and counts
  settlement over a long run, built on the ring peer that already runs
  against the real transport (`examples/shell_timing_peer_ring`).
- A2: idle cost through the image owner.
- A3: receiver CPU for each frame, in burst and at 60 Hz. A slot holds
  at most 4 MiB today, so the baseline uses 1920 x 24 and 1920 x 512.
- A4: a stalled neighbour and a busy one beside a panel sending ring
  frames, and a producer killed mid-stream, first as a Session test.
- B1: reused buffers, with tests that one frame's pixels can never
  appear in another, since this is the first code that could do that.
  Spare buffers are charged within the epoch limit, at most two.

Exit: the numbers for today's receiver are recorded, every missing
check named above exists and passes, and B1 is kept or dropped on the
measured gain.

**B1 is dropped (2026-12-26).** `c9156da51` on `t448-neighbours` reuses the
receiver's buffers and passes its tests. Over 20 interleaved pairs the
median frame was 11 to 22 percent cheaper, but the parts of the frame with
identical code in both builds moved by about as much, so the gain cannot be
credited to it. The machine was loaded throughout. The slots were at most
1920 x 512; the cost of a new 4K buffer is a question for application
windows and stays open there.

### t445

**Cut down on 2026-12-27** by decision of niltempus to its second half: the flooding neighbour. The mapped copy and
the reused buffers were for the old shell path, which t492 removes.

**Changed on 2026-12-26:** with [t463](#t463) cancelled, the reused buffers go
ahead and the shell keeps its positioned read. The mapped copy waits, because
the storage tests for it were part of that task.

Stage 2, after t444 and t448. Requiring the further seal waits for
t443. Move Sophia's ring receiver from a positioned read
into a new buffer for each frame
(`crates/sophia-runtime/src/shell_content/owned_ring.rs`) to a mapped
copy into reused buffers. The application plan requires the shell
workload to be automated first, with pixel correctness, settlement, idle
cost and CPU for each frame checked, and the shell invariants kept. That
baseline comes before the switch.

On Crunch a mapped copy of one 1080p frame cost 139 microseconds in
burst and 298 to 364 at 60 Hz, against 414 and 766 to 770 for a
positioned read. A new buffer for each frame adds about 5 ms at 4K,
which the mapped copy does not remove and reused buffers do. Stage
observations, not bounds.

Moved here from [t448](#t448) on 2026-12-26. Its neighbour tests found two
things that are not faults against a contract:

- A neighbour that floods Session with requests costs it about 12 ms in each
  owner pass, which held the panel to about 13 frames a second. That is a
  debug build. Measure a release build, then decide whether one component
  needs a smaller share of a pass.
- When one owner pass finds two finished copies, it accepts them in job
  table order, which can be the reverse of the offers.

Exit: the shell's checks pass before and after on the same workload, the
copy cost for each frame is recorded for both, and no shell invariant is
weakened. The release build with a flooding neighbour is measured, and the
share of a pass is decided on it.

### t379

Stage 3. The [application plan](wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md)
owns its scope.

**Closed on 2026-12-26, without images and without a screen.** The evidence comes
in pieces, on Linux, FreeBSD 15.2, macOS 27.2.1 and PureDarwin 25.5.0:

- The C and the Rust client drive the real 9P core and window files through a
  whole window. The test supplies the admission, the image producer and the
  input.
- The way from routed input to an application's thread is tested by itself.
- A real program started by Session's host launch logs in and opens `app-v1`. A
  wrong grant is refused, and its access ends when it exits.

No single test joins the three, and none ran in an installed desktop. Not proved
here: Session's owner loop, a window with committed content, a size from the
window manager, and a protected recipe off Linux. Those that a desktop needs are
with [t469](#t469), and display timing is with [t466](#t466). The shared pixel
memory of [t444](#t444), once a prerequisite here, is now one of [t469](#t469). What only images
need stays listed below, without a task of its own.

**Relaxed by niltempus on 2026-12-26**, after cancelling [t463](#t463). t379 ends
without images. No host has a proved pixel path for applications today, so
each one, Linux included, runs the rest and is shown to refuse images. The
contract refuses Create there, so an application cannot open a window yet: the
window and input files are tested on windows that a test-only producer opens.
That leaves out what only images need: items 1, 2 and 18 to 21 below, the code for Engine's references,
its state tests and the drawing part of the proof app. They stay open, have no
task, and are still required before any host gives an application a pixel ring.
Where the exits below ask for images, this paragraph holds instead.

Sending the pixels through the 9P connection is not the way round this.
niltempus, the same day: "we previously decided not to push pixel over 9p
because it's too slow". The [image path
investigation](../investigations/cerml352-what-a-fast-shell-and-lock-image-path-looks-like-beside-9p.md)
has the reasons.

**Portability, 2026-12-26.** niltempus: "t379 should also be portable and
cross platoform". The list below is how the work reads that. It is not in
niltempus's words.

- The protocol, both client libraries and Session's side of it name no
  operating system outside the host layer.
- Each part lands with its tests run on Linux, FreeBSD, macOS and PureDarwin,
  without a display where the host has no Sophia display.
- NetBSD and OpenBSD join when their guests exist (t451). For DragonFly and
  Redox no design choice shuts them out, and each gap is written down.
- A host without a proved pixel path runs all the rest, and refuses images.
- A Sophia display on another host is not implied.

**Done on 2026-12-26, behind the test-only producer:** labels, focus, keys, the
pointer, layout changes, stalls and the `keymap` file, with their records.
Session also serves these files to a launched program. In a test on Linux one
finds its endpoint, logs in, is refused a window and loses access when its grant
is revoked. `WindowSeat` turns routed input into what each window hears, in
order: a new window waits until the old one has acknowledged the end of its
focus, and at most 16 records wait for it meanwhile. `WindowLink`
carries this to the thread that serves the application and brings back which
window has finished, stalled, recovered or ended. `WindowInputs` holds the links
of all applications and finds the window by the surface that Session routes to.

The recipe profile `native` publishes the endpoint to an application.

Server side on the other hosts, 2026-12-26. FreeBSD 15.2 at 5d10786e5: the 9P
authority and protocol crates, 479 tests passed, none failed, one ignored that
needs a separate client; two faults put in on purpose were found. macOS 27.2.1
and PureDarwin 25.5.0 at ee1e155e9: the 57 window tests passed on each.

Both client libraries exist as private candidates. On Linux each was launched by
a native recipe, logged in and was refused a window, twice. A program that does
nothing fails that test.

Both ended the connection when a window went while its files were being opened.
That is fixed: only that file fails to open. The demo of [t469](#t469) finds its
login channel by itself and passes the same launch.

With test admission and a test-only image producer, each library's client also
ran one whole window through the served files: create, label, keymap, focus, key,
button, resize, close and retire. Every pixel it drew in software was right. This
passed on Linux, FreeBSD, macOS and PureDarwin; a program that does nothing fails.
On the same four hosts each client also dropped its connection with a window
open, came back, found nothing of the old one, and was refused two windows for
want of a pixel path.

The verified login, 2026-12-26. A real program started through
`start_host_namespace_client` logs in through its launch channel, opens `app-v1`,
is refused with the grant of another, and loses its access when it exits. The
same test passed on Linux 6.18, in a FreeBSD 15.2 guest, 11 of 11 runs, and on
macOS 27.2.1, 25 of 25. On FreeBSD both controls failed as they must; on macOS
the program could not start before its exec hook was written. This is the host
launch, without a protected launcher: grants for further recipients are refused
off Linux.

PureDarwin 25.5.0 passed the same test 25 of 25 times, with the wake pair that
it lacked ([t447](#t447)). With its default of 256 descriptors a Session there
runs out of them before it reaches 64 launches; that is [t478](#t478).

Calling `WindowInputs` from
Session's owner loop moved to [t469](#t469): Session routes input only to a
surface with committed content, and a native window has none without an image.

Moved here from t443 on 2026-12-26:

- 1: the numbers for the two memory totals, before the application grant.
  They need t444's release result and niltempus's decision. 512 MiB for one
  launch account and 1 GiB for all are suggestions.
- 2: measured numbers for the counts of sources. 256 and 1,024 are for
  tests only.
- 18, open: how Session establishes which launcher started a program.
- 19, open: the size of the account that programs with no established
  launcher share.
- 20, open: what happens to a launch account, and to the charges on it,
  when its policy entry changes or is removed.
- 21, open: the length of an application's deadlines, for a ring and for a
  copy.
- 22, settled on 2026-12-26: the rounding of a window's size at a fractional
  scale. Codex confirmed the contract's
  [rule](../../sophia-shared-pixel-memory.md#size-in-pixels).

Code for the contract's
[rule on Engine's references](../../sophia-shared-pixel-memory.md#handing-the-accepted-image-to-engine),
from a design read against `88cf0d83f`:

- A window form of `ContentResourceLease`, with the identity that the
  contract names and storage that Session takes back through `Arc::get_mut`.
- One leased form of window content in the renderer.
- A short waiting list for each window in Engine, with `use` and `withdraw`,
  that holds back no other change to the window. `SurfaceContentStream`
  cannot serve as that list as it is.
- A retired list for each launch account, and a count of all outstanding
  images of a window that does not depend on its rings.

Exit, beside that of its plan: both totals are decided, both counts are
measured and 18 to 21 are settled before an application gets a pixel ring, and
the contract's state tests for Engine's references pass, each with its control
failing. The portability list above holds: every part has a recorded test run
on Linux, FreeBSD, macOS and PureDarwin, a host without a proved pixel path
passes all of them but those that need images and is shown to refuse images,
and the gaps on the other hosts are written down. The native [proof
app](#proof-app) passes in C and in Rust, without a screen, on each of those
four hosts that has a proved pixel path. On the others it is refused as the
contract says.

### t377

Stage 4. Its scope is in the
[side channel investigation](../investigations/xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md#t377).
Moved here from t443 on 2026-12-26:

- 8: whether a client can discard pages of a source on FreeBSD, which has
  no future-write seal. Each later BSD host answers the same for itself.

Exit, beside the one there: a test on FreeBSD with a failing control shows
the answer, or FreeBSD offers no pixel ring.

### t378

Its scope is in the
[side channel investigation](../investigations/xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md#t378).
Moved here from t443 on 2026-12-26:

- 7: the carrier for the handle on hosts without `SOCK_SEQPACKET`: macOS,
  PureDarwin and Redox.

Exit, beside the one there: the carrier is decided, keeps whole records and
attaches exactly one handle, before such a host is admitted.

### t466

**Closed on 2026-12-29.** Under the approved [scope decision](../milestones/oqwiva5r-keep-private-snapshots-and-defer-pixel-performance-qualification.md),
the exit was to choose a path for continued development, record
the evidence and state what remains unproved. Keep the private
snapshot. The [1080p rehearsal](../investigations/zys46xgi-how-many-bytes-a-window-requests-for-a-small-redraw.md#one-longer-rehearsal-with-memory-logging)
met that exit. The full comparison remains deferred. The earlier
scope and exit below describe the original performance study.

**2026-12-27, with t533:** the comparison also covers the transfer into storage that Session owns, beside the present
paths. It counts sender, receiver, kernel work, bytes, repair, image age and latency. The old baseline, the limits and
the permission for the run on the monitor stay as they are.

From t102: the comparison starts from a matched baseline of CPU time, latency and bytes of the byte path.

Added on 2026-12-26. The Mini's Codex reports that niltempus asked it directly
for this plan and for its place on the critical path. Codex owns
[the plan](oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md).

Compare two paths by measurement: one where Session owns the pixel memory and
Engine composites from it directly, as Redox's Orbital can, and the snapshot that
the [contract](../../sophia-shared-pixel-memory.md) requires today. Measure also
what coalesced wakeups save, an idea from iceoryx2. No dependency is added.

It decides nothing by itself. The snapshot stays required, no host is admitted,
the SDK pin does not move, [t379](#t379) stays without images and
[t463](#t463) stays cancelled. A direct path needs niltempus's decision and a
change of the contract. Since 2026-12-27 [t469](#t469) no longer waits for it,
and t481 and t461 come after its result.

Coalesced wakeups, measured on Crunch on 2026-12-26 with one thread that sends
and reads in turn: a write saved is worth about 0.3 microseconds. With the 7 to
8 needless writes for each image that were counted, that is about 2.5
microseconds an image by calculation. It is not worth a second state word, so it
is not built.

The original exit required the fixed comparison of both paths and
wakeups, the security property of each path and a report to niltempus.
The remaining measurements were deferred on 2026-12-29.

### t469

Added on 2026-12-26. niltempus, as the Mini's Codex passed it on: "we are not
doing all this work for fun, lol. of course i want to get into my live session".
[t379](#t379) ends without images and [t466](#t466) only measures, so an
ordinary native window on the installed desktop is a task of its own. The work,
the open pixel path decision and the acceptance are in
[its plan](rqyvas44-run-a-native-application-window-on-the-installed-crunch-desktop.md#t469).

**First on the path since 2026-12-26.** niltempus, as the Mini's Codex passed it
on: "make the production pixel path a priority". The chain from Create to the
first frame shown is built next, ahead of optional work. It runs behind test
admission until niltempus decides on Linux. The priority itself admits no host.

**First frame, 2026-12-26.** On Crunch a separate client program asked for
memory, drew one frame and read Accepted, Released, Shown and Retired. It used
the real 9P core, image socket, memory, copy and Engine queue. The test supplied
the login and the report that the frame was shown. Nothing was on a screen.

**No recipe grants images under version 1 of the contract on Linux.** Its
RingGranted always states four guarantees that Linux is not proved to hold. The
applications that niltempus names need a further revision that states what
holds, and that a client must ask for.

Left: Session's owner loop, a place from the window manager, a real flip, input
to the window, that revision, and the installed acceptance.

### t446

**2026-12-27, with t533:** the goal is no longer a Mach mapping that a client can write, but the portable destination
of t444. Left here: application frames without a screen on macOS and PureDarwin, with the evidence of each host. The
older questions about the mapping stay below as history and qualify nothing.

Stage 4. Enable the pixel path on Darwin behind the contract. The Mini's
branch `b9b79178e` is held as evidence, not merged whole. Its duplicate
Mach storage is retired in favour of t444's crate, only the transport
and identity glue that is needed stays, and no other target is sent
through Linux-shaped code by a "not macOS" condition: on that branch
those conditions go from 4 to 263 in Sophia's crates. Private Session
diagnostics stay isolated. Darwin decisions are Codex's and niltempus's.

Exit: a headless Session on macOS and PureDarwin shows application
frames through the contract with its storage guarantee proved there, and
the Linux full check passes on the result.

Moved here from t443 on 2026-12-26: 9, a mechanism that fixes the pages of a
source, and one that proves release, on macOS and on PureDarwin. The exit
needs the first. Without the second, sources stay charged until Session ends.
The candidate for the first is that Session locks the pages of its own
read-only mapping. The control lost pages on PureDarwin and not on macOS, so
macOS first needs a control that fails. There is no candidate for release.

Two questions about the candidate are open:

- Can a hostile writer make the read of locked pages wait or fail? It is not
  tested. The Mini declined that test, so it has no owner yet.
- Which control really loses pages on macOS? Without one, no test there can
  show that the lock keeps them.

### t533

**2026-12-29, private prototype.** The [window controls](../investigations/btvms1il-when-a-native-window-stops-sending-pixels.md)
exercise the same bounded receiver as the CPU panel. An incomplete
window can expire while another presents. The first window keeps its
previous picture. The [evidence rules](xzv9dytc-keep-display-pixels-in-session-owned-storage.md#evidence-before-enabling-a-host)
apply separately on each host. [t444](#t444) owns that proof and the SDK
work. [t466](#t466) owns the cost comparison.

**2026-12-29.** The [paired Linux bar](../../panel-sheet.md) now uses the
Session-owned GPU copy by default on one active output. This updates the
earlier rollout plan for that profile. Production application transport
remains unchanged.

The original plan from 2026-12-27 follows.

Direction approved by niltempus on 2026-12-27, for every host: one standard for shells, desktops and ordinary
applications. 9P stays control only. A bounded local transfer moves the pixels into storage that Session owns, and only
trusted display components share that storage. This replaces reading a client's writable pages as the goal.

The four guarantees of the [contract](../../sophia-shared-pixel-memory.md) stay. What proves each of them at this
boundary has to be written down first. The cost is compared in [t466](#t466).

Nothing changes yet in production, in the SDK pins, in permissions or in which hosts qualify, and [t463](#t463) stays
cancelled.

Exit: the rules for the evidence are written, the shell role and the application role can both exercise the same
bounded transfer into storage that Session owns, the controls tell an incomplete frame from an accepted one, and the
candidate is ready for t466. Its cost is decided there, not here.

### t461

**2026-12-30, current path.** Use the [common 9P pixel file](../../sophia-pixel-pull-v1.md)
and a trusted userspace receiver for both windows and components. Keep
the stream and kernel slot investigations as historical evidence. No
custom kernel, device or module is needed by the current path.

The [protected guest runs](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#protected-launches-and-mixed-settlement-on-crunch)
cover six authenticated application launches, both protected SDK bar
producers, stalled and busy neighbours, retained frames and producer
death. The one-loan workload checks 960 mixed attempts and exact pixels
at both panel sizes. Keep 16 sources per component and 32 across Session
within the 64 MiB shell budget. A source slot stays charged through the
last reader and writer retirement. A lost receipt consumes that place.

**Steps 6 and 7 completed on Crunch, 2026-12-30.** The
[protected login](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#protected-login-on-crunch)
qualified one matched Linux release. The bar, launcher, Focus and
both Colour applications ran together. Replacing a client preserved
the other allocations. The
[host evidence](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#scope-of-the-linux-storage-result)
combines live mapping checks with isolated tests of pressure, faults
and retained readers. Keep uncertain charges through replacement.
The [pressure record](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#replaying-the-packaged-pressure-workload)
preserves the failed runs and limits of the result.

On 2026-12-30 the owner
[retired the revision 10 performance comparison](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md#acceptance-of-the-native-release-2026-12-30).
This decision supersedes earlier comparison requirements below.
Keep t448's correctness, lifetime, idle and independent progress checks
on the new path, including the SDK window and shell joins.
The [combined desktop](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#combined-desktop-and-return-to-view)
now runs both Colour applications, Focus, Lom and Bemenu together.
Keep the higher receiver CPU samples visible. The pressure tests
establish continuity in a disposable guest and carry no performance score.

The operator selected the release after logout and retained the
previous release for rollback. Revision 10 removal belongs to t492.

#### Installed native release

The [single-protocol decision](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md#installed-native-clients-2026-12-30)
applies to both roles in the same release. The
[Crunch installation](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#installed-baseline-on-crunch)
identifies the daily clients. Make the following checks in order.

1. Move admission, source handoff, the authenticated window worker and
   protected shell negotiation out of the test harness. Package the
   trusted helper with Session. Provision the launch groups and memory
   lock allowance before login. Check the real host and role policy.
2. Use that path in Lom and Bemenu and the C and Rust native clients.
   Handle the actual allocation sizes, resize, damage, retained frames,
   input, exit and restart. Exercise the full desktop in a disposable
   session. Require a first frame and a changed frame from each client
   and verify Session received them on the shared 9P file. Check that
   legacy requests fail and that a denied launch cannot fall back.
3. Build one matched release. Keep the prior release intact for rollback.
   From a fresh login verify the panel, launcher and native windows
   together under normal user limits. No per-client switch is required
   or offered. Keep the previous release available for rollback.

The older migration entries below describe earlier experiments. The
installed native policy above supersedes their compatibility choices.

#### Historical carrier investigations

**2026-12-29, transport decision.** Reject the revision 18 Unix stream
for protected admission on Crunch. The [single-writer checks](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#one-writer-with-default-socket-settings)
exceeded the reservation before and after accept. A ceiling on the
sender's counter leaves setup, destruction and final retirement
unproved. Stop launch integration for this carrier. Keep revision 18,
bit 27 and its explicit retained variant available for conformance only.
The installed profile and existing wire meanings stay unchanged.

#### Superseded copy slot design for step 6

Try **one fixed copy slot per channel**. The [portable model](../../../crates/sophia-runtime/tests/support/copy_slot.rs)
uses a 64 KiB slot and the existing receiver. It supplies host events
in one process. The [Linux guest](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#protected-copy-slots-in-a-linux-guest)
now exercises the copy and final file release under the protected
supervisor. No host yet meets the full requirements below.

1. **Reserve before exposure.** Session reserves the slot, host
   overhead, maximum concurrent copy and teardown costs, and both
   destinations under the applicable parent limits. Keep a single
   channel charge across targets. Bind the endpoint to one protected
   launch. An unsupported launch fails before the peer can use it.
2. **Arm one request.** Use a fresh, explicitly negotiated capability
   in both SDKs. Keep grants, offers, requests, status, source release
   and retained-frame outcomes on authenticated 9P. Use a separate
   local copy operation for bytes. The peer gets no slot mapping or
   display address. No automatic fallback and no descriptor on 9P.
3. **Copy once per claim.** The host matches connection, grant,
   channel, target, transfer and next byte offset. Take the only slot
   before reading producer bytes. Copy exactly the lesser of 64 KiB
   and the outstanding length. Refuse extra calls without queuing
   their payloads. The model counts the existing private prefix in
   the first chunk. A host completion must identify the original claim.
4. **Consume and revoke.** Session polls only complete chunks. A short
   row vector keeps the unused tail in place. The next claim waits for
   the final byte. Keep the original deadline, one bounded receive per
   turn, fair service across channels and the final authority check.
   A short copy ends the channel. Revocation immediately stops delivery.
   Discard a late completion and keep the charge until the host accounts
   for every writer, in-flight operation and local reference. Missing
   confirmation leaves permanent debt. Each displayed image has its
   own lifetime through the last reader.

The first Linux candidate must copy in the submitting task or an
independently bounded host worker. A stalled submitter must hold no
lock needed by Session, another channel or the display. Require a
preallocated destination, bounded entry and wake costs, an enforceable
limit on simultaneous callers and a host-observable retirement event.
A slot behind the rejected stream still incurs the stream's costs.
Count each staging copy and its storage. Reject adapters that cannot
account for the entire path, including calls refused before the copy.

Before assigning wire values, exercise that native boundary in a
disposable launch with the real protected supervisor. Include the
wrapper and descendants in the limits. Require independent progress
under a stalled copy, cancellation during setup and transfer, exact
and short budgets, loss of the last receipt and replacement with a
held reader. Then join the application dispatcher with live worker
authority, grant and Configure generation. Require all four host
guarantees and the same contract and controls in both SDKs before
step 7. Other hosts qualify separately.

**2026-12-29, native boundary.** Two diskless boots passed the
six-launch fixture, including a real deadline, a concurrent refusal,
progress on another channel, replacement with a held reader and loss
of a retirement receipt. The fixed pool bounds staged payload. Keep
the fixture private. The next decision is whether a deployable host
adapter can bound entry work, file references and deferred teardown
along with the pool. Charge or isolate those costs before admitting
clients. Preserve the receiver and the same tests across hosts.
The [authenticated dispatch test](../investigations/btvms1il-when-a-native-window-stops-sending-pixels.md#publication-after-authenticated-dispatch-on-crunch)
published only the current reply. With supplied pixels it refused
both a retired Configure and a revoked recipe after receipt.

**2026-12-29, joined application.** The [same publication controls](../investigations/btvms1il-when-a-native-window-stops-sending-pixels.md#application-dispatch-through-a-fixed-slot)
passed in the guest with the authenticated application supplying the
pixels. Revoking a grant during a held copy also kept the old frame.
The [guest limits](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#accounting-for-the-joined-guest)
bound the task making accepted copies and the total claims per binding.

**2026-12-29, ordinary service.** [Six protected applications](../investigations/btvms1il-when-a-native-window-stops-sending-pixels.md#progress-on-the-application-worker)
repeated the publication checks, including a second application
making progress during a stalled copy. A silent client kept its
writer through expiry. The [accounting checks](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#two-active-applications)
separate the reader's last debit from the writer's retirement.
Step 6 still needs a deployable bound on refused calls, file references,
wakeups and overlapping cleanup. Keep SDK numbers and defaults unchanged
until the host passes.

For step 7 count one source per funded shell target. Keep the
[tested limits](../investigations/7f77hzg1-which-shell-transfers-a-private-session-can-settle.md#sources-and-storage)
of 16 per component and 32 across Session, including replacements,
within a separate 64 MiB account. This settles the private policy
decision. Carry it into the next coordinated contract and SDK update.
Repeat the limits on the qualified carrier with the retained t448
checks. The frozen version 1 contract and both SDK
pins stay unchanged for this experiment.

#### Earlier trials

**2026-12-29, writer copies.** The [private owner](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#known-writer-copies)
keeps one queue debit until every recorded writer retires. A second
process could still send after the original process group emptied.
Step 6 needs the protected launcher to control every copy and bound
all transport allocations before it can admit a client. The test
inventory alone gives no host that authority. Keep step 7 open.

**2026-12-29, portable accounting.** [Queue retirement](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#portable-queue-accounting)
and the supplied receiver passed the same checks on Linux, macOS,
FreeBSD and PureDarwin. Keep process and transport limits in host
code. [Both SDKs ran within guest limits](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#linux-guest-launch-limits)
on the existing Unix stream. Step 6 still needs a bound on all
transport costs, final writer evidence and protected application
admission on one path. Keep step 7 open.

**2026-12-29, confined sender.** The [private Linux test](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#one-confined-sender-per-queue)
checked cancellation and final writer retirement with one confined
task per queue. A missing retirement receipt left a lasting charge.
That restriction would prevent an ordinary application from running.
Keep the queue rejected for general use. Step 6 needs a bounded cost
for all copies and references and an enforceable launch policy for
real clients before application admission. Leave step 7 open.

**2026-12-29, Linux carrier decision.** Reject the
[two-message queue](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#two-message-queues-on-crunch)
before public integration. Queue depth leaves concurrent sends outside
the account. Closing the reader leaves a writer able to send. Keep
step 6 closed until the launcher can bound all outstanding work and
account for the final writer, or another carrier can prove both.
The [large resident panel](../investigations/nifmad90-which-pixel-storage-checks-pass-on-each-host.md#resident-panel-replacement-on-crunch)
passed the isolated pixel and lifetime controls. Step 7 still needs the
full comparison.

For the first application profile keep the existing ceilings of 1 GiB
across Session, 512 MiB per launch entry, 256 MiB per grant and 2 s
for validation. Keep the 500 ms handshake separate. Reduce these ceilings
where host evidence requires it. Application source counts still need
measurement. The shell keeps its separate 64 MiB account and the limits
of 16 sources per component and 32 across Session.

**2026-12-29, private Linux checks.** Session now
[charges the pixel queue before bind](../investigations/7f77hzg1-which-shell-transfers-a-private-session-can-settle.md#pixel-listener-and-window-checks-on-crunch-2026-12-29).
Both SDKs settled retained frames beside a stalled window. The
[registered window test](../investigations/btvms1il-when-a-native-window-stops-sending-pixels.md#resident-window-on-crunch-2026-12-29)
checked the last reader, wake and replacement under one launch account.
The sender can still exceed the queue allowance. Keep host admission
closed. Step 6 needs a bounded channel and application admission through
the launch dispatcher. The full step 7 comparison remains outstanding.

**2026-12-29, revision 18.** [Both producers and the Session owner](../investigations/7f77hzg1-which-shell-transfers-a-private-session-can-settle.md#revision-18-on-crunch-2026-12-29)
pass the transfer and retained frame cases in disposable builds. The
explicit [retained profile](../../sophia-shell-transfer-frames-v1.md)
uses accepted CPU resources with no ring offer. The comparison still
needs the full step 7 workload, a qualified host and step 6 application
admission. Keep t461 open. Deployment and revision 10 removal remain
separate decisions.

**2026-12-29, approved change of carrier.** Use
[revision 18 and bit 27](../../sophia-shell-transfer-v1.md) for
[Session-owned storage](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md).
Update Session and both SDKs together. The bar has a single user and
needs no compatibility interval for the private revision 16 experiment.
Revision 14 stays frozen. The initial transfer profile excludes frame
transactions. Require an explicit replacement and demonstrate parity
before t492. Keep all host, application and workload gates below.

**2026-12-29, earlier revision 16 build.** [The Session checks](../investigations/7f77hzg1-which-shell-transfers-a-private-session-can-settle.md)
cover 16 sources per component, 32 across Session and one 64 MiB
receiver budget across replacements. Both private SDK producers ran
beside revision 10. The frame tests use an internal owner. Revision 14
remains frozen to a mapped ring. Public negotiation, the application
gate, host evidence and end-to-end frame transactions were open in that build.

**2026-12-29.** The [t466 decision](#t466) clears the comparison
dependency for development. Keep the private snapshot. Decide and
test the shell source limit in a disposable build. The [t444
review](#t444) recorded host limitations. Before production use,
prove all four guarantees, support both SDKs and show ordinary
applications and shell roles on the same path, including frame
transactions and independent progress.

Keep the independent progress requirement from t102 and t332.
A stalled component cannot hold up another component.

On the critical path since 2026-12-27, after [t481](rqyvas44-run-a-native-application-window-on-the-installed-crunch-desktop.md#t481).
niltempus, as Mini's Codex passed it on: finish t469, then t466 and the choice of
path, then t481, then this with the shell's optimizations kept, then
[t492](#t492).

This is step 7 of the contract's
[migration](../../sophia-shared-pixel-memory.md#11-migration). The shell moves
from its revision 10 ring to Session storage over a qualified carrier.

#### Current exit

Qualify the host and verify the matched desktop at a protected login.
Require the tested shell source limits, both SDKs on the same 9P path,
correct pictures, retained transactions, exact settlement, independent
progress and recovery. Old-ring performance parity is no longer a gate.
Removing the ring belongs to [t492](#t492).

### t492

**2026-12-27, with t533:** this stays last. Every supported application and desktop has left the old carrier, and no
client needs the former writable mapping. There is no permanent second protocol.

Added on 2026-12-27, step 8 of the contract's
[migration](../../sophia-shared-pixel-memory.md#11-migration). The old ring goes
only when all of this is shown:

- The shell runs on the shared contract and meets the t461 exit.
- The [per-output bar](ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t543)
  covers the supported multi-monitor layouts on that path.
- The replacement for [revision 13 frame transactions](../../sophia-frame-transactions-wire.md)
  passes their cases on the same path.
- No supported client, SDK release or installed desktop still asks for the ring.

Exit: the old ring's code, records and tests are gone from Sophia and both SDKs, a
client that asks for it gets a clear refusal, and the full check passes.

### t447

**Merged into t256 on 2026-12-27** by decision of niltempus. The description below stays valid.

Beside the path, with t256. Extract the smallest pieces that can be
tested alone behind host interfaces: peer metadata, identity and
lifetime of a directly spawned process, and the socket wait. Connection
credentials alone never authorize. None of this needs to land before
stage 1. `sophia-linux-peer` already holds a FreeBSD port under a Linux
name; this is where it gets a host-neutral shape.

In the 9P core the wire is already the same on every host: the dialect
is 9P2000.L with fixed Linux error numbers. Three clients read those
numbers as the local host's own, which is wrong off Linux, and there is
no Sophia error type yet (t256). No host among OpenBSD, NetBSD,
DragonFly and Redox has an equivalent of a Linux pidfd, so the
connection or an inherited socket pair is the only common identity that
cannot be reused. Redox has no `SOCK_SEQPACKET` and a stream there may
merge messages with their descriptors, so t378's question about stream
sockets needs framing rules.

On PureDarwin 25.5.0 there is no `pipe2`. Since 2026-12-26 `wake_pair` opens a
private FIFO there, twice, nonblocking and close-on-exec from creation, and
removes its name before it returns. Its poll need not report that the last writer
has gone, so an owner keeps both ends and wakes with a byte, as both users do.

Run on macOS by the Mini on 2026-12-26, C SDK `4be5e9d20`
(`~/.local/state/sophia-mini-crunch/sdk-portable-b9b79178e/t256-wire-mac.tar.gz`):
at three portal sites and four read states, 8 of 28 outcomes were
wrong. A wire 11 was taken as terminal and a wire 35 as idle. With the
reply compared to the literal 11, 28 of 28 were right. The SDK's own
tests send the host's `EAGAIN`, so they cannot see this. The rule for
t256: wire numbers are named constants owned by the protocol, never the
host's errno macros, and each peer test carries the literal positive
and a wire-35 negative control. The design and its twelve steps before
t443 are in `~/.local/state/t331/t379/9p-core-portability-design.md`.

Exit: each piece has its own tests on Linux and one other host, and no
Sophia crate outside the host layer names an operating system for these
three things.

### t478

Beside the path. A Session with the default limit of 256 descriptors cannot hold
its 64 launch registrations: on PureDarwin the test of that bound stops with
EMFILE, and passes with 2,048. Either Session raises its own soft limit when it
starts, as far as the hard limit allows, or it states a bound that fits the
limit it finds. Refusing a launch must stay a clean refusal in both cases.

Exit: the test of the bound passes with each host's default limits.

## Connections

Decision: [shared pixel memory](../decisions/mywfw51i-give-shared-pixel-memory-one-contract-with-a-storage-guarantee-proved-on-each-host.md).
Plans: [application windows](wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md),
[one 9P core](jsschoen-converge-public-roles-on-one-9p-core.md).
Investigation: [side channels on each host](../investigations/xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md).
Concept: [portable interfaces](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md).
Evidence outside the tree: `~/.local/state/t331/t379/` (first step,
inventory, host capabilities, mapped copy probe) and
`~/.local/state/sophia-mini-crunch/` (the Mini's Darwin runs).

The first three steps (one credentials call for every host, the wake
pair, named refusing arms: `7afde68a1`, `48de54ff6`, `bb11b8ded`)
passed 245 tests of their three crates in the FreeBSD 15.2 guest, and
the Mini's Codex compiled the libraries and ran the refusal tests on
macOS. They are NOT on master. On 2026-12-26 I pushed them, with the
t448 baseline tests, past a full check that had ended with status 1:
my landing script used `set -e`, which has no effect in the shell it
ran in. A rerun on that master failed as well, in sophia-session's
grant isolation tests, which is not the known intermittent SDK test
(t433) of the first run. Master was reverted to the tree of
`068254813` in `771e8ab82`. The same
failure, at the same lines, is in logs of 2026-12-21 and 2026-12-25,
before the branch existed (t452); whether the branch makes it more
frequent is being measured.

A third full check, of `5102f7012`, ended with status 0 but tested
neither branch. The reverted merges left both as ancestors of master,
so merging them again changed nothing. They must be restored by a
commit that brings their files back, as `fd99ce7e7` does for t448.

### t451

**Merged into t256 on 2026-12-27** by decision of niltempus. The description below stays valid.

Asked for by niltempus on 2026-12-26. Hagia at `69ada4c93` with C SDK
`331c4aa5a` builds for NetBSD and OpenBSD: Hagia and its 30 test
programs, and the SDK's 81 file tests. Nothing has run on either
system. A guest of each on Crunch, as the FreeBSD one in
`~/crunch-bsd.md`, would run the C SDK's `check`, Hagia's policy gate
from a cross-built package, and the tests of `sophia-linux-peer` and
`sophia-9p`. Known before the first run: the logging library Hagia
uses reads a clock number that NetBSD does not have (reported upstream
by someone else), so the first log line may fail there.

### t460

**Merged into t256 on 2026-12-27** by decision of niltempus. The description below stays valid.

Beside the path. Build and test the X authority on FreeBSD first, then on
macOS and PureDarwin with Codex.

- **Baseline on every host:** core X11, with images over the socket
  (`PutImage`). It needs no shared memory, so it does not wait for the pixel
  memory proof.
- **MIT-SHM, DRI3 and DMA-BUF** are advertised only where the host has them and
  has proved them.
- **Who connected** is decided by the host's peer rules, in part B.2 of
  `~/.local/state/t331/t379/9p-core-portability-design.md`. A host that cannot
  say who connected must refuse, or use a stated admission rule. **Open:**
  which of the two. macOS and PureDarwin are such hosts today.
- NetBSD and OpenBSD join when their guests exist (t451). For DragonFly and
  Redox the gaps are written down.

Exit: the X [proof app](#proof-app) passes without a screen on FreeBSD, macOS
and PureDarwin, with its control failing; an extension that the host has not
proved is not advertised, and a test shows it; the admission rule is decided
for hosts that cannot say who connected; and the Linux full check passes on
the result.

**Landed with `9992ae751`:** `x11_first_window.c` and `first_window.rs`,
which runs it from connect to close; MIT-SHM offered only on Linux, where its
attach path was tested, and refused elsewhere; and file authentication in a
crate of its own, so the portal needs the runtime only on Linux.

#### Results so far

2026-12-26, X authority and portal in a FreeBSD 15.2 guest. Runs 1 and 2 and
the Linux checks are of `9992ae751`:

| Run | Result |
| --- | --- |
| Guest run 1 | Failed: the build stopped at `-lxkbcommon` |
| Guest run 2, the small application | Passed: 3 tests |
| Guest run 2, portal | 146 passed, 3 ignored |
| Guest run 2, X authority suite | Failed: 2467 passed, 32 failed, 1 hung. The time limit ended the suite, so some tests never ran |
| Guest run 3, at `066287c45`, X authority suite without the test that hung | Failed: 2480 passed, 19 tests failed, 10 ignored |
| Guest run 4, at `9be6cd307`, X authority suite, no test left out | Failed: 2487 passed, 19 tests failed, 10 ignored, none hung |
| Full check on Linux, run 1 | Failed: 218 failures. The checkout was group-writable, which Session refuses for its configuration |
| Full check on Linux, run 2 | Passed, after group write was removed. The commit was the same |

So a plain X11 application opened, drew, took a key, resized and closed on
FreeBSD, with a test in the place of the Engine. Nothing was shown on a
screen, and the suite does not pass there.

Of the 32 failures in run 2, 17 need MIT-SHM, which is not offered there. The
other 15:

- 13 tests assume Linux. Three need `ipcmk`, four count threads through
  `/proc`, one looks for headers in one place only, four expect a socket to
  fill as early as it does on Linux, and one expects `shutdown` to succeed
  after the peer has closed.
- 2 expect the credentials of the connecting process. The X authority does
  not have them on FreeBSD, and the live policy refuses a client without
  them. This is a gap in the product.

The 13 were changed (`bb4bb5ec9`, `6f84e52f5`): the socket ones now fill a
socket until it blocks. In run 3 six of them passed on FreeBSD and seven were
skipped, with the reason. The 19 that still fail in run 4 are the 17 and the
2, by name. They stay until MIT-SHM is proved there or its tests are left out
on that host, and until the credentials are read.

#### Fixed: a stop could wait forever on FreeBSD

`a_peers_copy_of_a_press_is_relative_to_the_window_it_selected_on` hung in
runs 2 and 3. The server had shut the client's socket down and relied on
`poll` to wake the waiting worker. A probe in the guest showed when it does
not:

- After our own shutdown, while the client keeps its end open, FreeBSD reports
  `POLLRDHUP` once and no `POLLHUP`. The wait then asked for nothing more, and
  such a `poll` never returns there, not even when the client closes.
- The same holds for a client that ends its writing half and then leaves.
- Darwin has no `POLLRDHUP`, and an empty interest is as silent there.

Two commits, with no case for one host:

- `51a6000f2`: a stop, a drain or a revoked admission marks the connection as
  ended and wakes its waits, beside shutting the socket down.
- `9be6cd307`: a wait whose client has ended its writing half looks once a
  second whether the client has gone. It never looks at what the caller waits
  for, so a missing wake still shows as a hang.

| `tests/connection_wait.rs` on FreeBSD | Result |
| --- | --- |
| Before the fix | 18 passed, 2 failed: our own shutdown, and the client that leaves |
| After the fix | 21 passed |

The test that hung for 45 s passes there in 0.01 s. On Linux the crate passes
(2523 passed, 0 failed, 4 ignored). Without the wake, or without the service's
mark, the test for it fails. Darwin was not run: the X authority does not
build there yet.

#### Settled: which path frees a blocked worker

`a_service_stop_collects_a_worker_blocked_in_a_wire_write` passed with both
the service's own shutdown of the client's socket and the worker's interrupt
made to do nothing. A stop first closes admission, and the input watchdog
then shuts every client's socket down. That test shows that a stop frees the
worker, not by which path, and now says so.
`the_services_own_shutdown_frees_a_worker_blocked_in_a_wire_write` uses a
drain, which leaves the watchdog out (`7dae14cb9`). On Linux it passes, and with the
service's shutdown removed it fails: the write ends as `TimedOut`, not as
`WriteFailed`.

### Proof app

niltempus, 2026-12-26: "the app should be bare-bones simple just to prove it
works". The rest of this section is the lead's reading.

There is one for each track, the smallest that can prove it. It connects, opens
one window, fills it with one solid colour, changes the colour on a key or a
click, takes one resize and closes. The test reads the pixels back and checks
them after each step, with a control that must fail.

- No toolkit. The source file is the same on every host.
- The X one uses only core requests. It belongs to t460.
- The native one uses the SDK, once in C and once in Rust. It belongs to t379.
- It is a test, not a product.

### t453

**Closed on 2026-12-27** at `c7fdb67e2`, by reading the code, its tests and the kept evidence. On master: the contract
sentence, the C change and the Rust tests in the vendored SDKs, and the server test with its empty-file control
(d48a1cdfe). The one rare exception named in the text was found by reading and never seen.

Found by the Mini's Codex on 2026-12-26 during t256. When the server
answers wire number 11 (`EAGAIN`) for an image discovery file
(`image-channel`, `image-limits`, `image-formats`), the C SDK reads the
set again with a delay of 4 to 256 ms; its `docs/parity/api.md` says so.
The Rust shell and lock clients treat it as a failed discovery, which
ends images for that connection. I read the Rust lock path
(`sophia-lock-client/src/image.rs`, `read_complete`) and the Rust shell
path (`sophia-shell-client/src/files/image_adapter.rs`,
`fail_image_fetch`): only a missing first file is told apart, all else
is a failure. The shell's comment says it mirrors the C adapter, retry
included, so one of the two is out of date. Both behaviours have tests or documents. The t256
candidates keep the split.

**Decided by niltempus on 2026-12-26,** as the Mini's Codex and the
coordination lead recommended. Sophia must never use `EAGAIN` to say that
one of the three files is not ready. A client that receives it anyway ends
image discovery for that connection and keeps its role running. Every
other retry stays, the one for files whose generations differ included.

What it rests on. In the source of `2c67105d8` the shell installs both
companion files in the same exclusive call that discloses them, and the
lock builds all three before any can be seen. One rare exception was
found by reading and never seen: an error from a separate login exchange
on the same connection. Tests with a server that answers 11 at each of
three files and three operations, for both roles: both earlier C trees
read the set again and sent Hello in all 18 cases, the changed C client
and the Rust client ended discovery in all 18, and the role worked
afterwards. The first round failed because of its fixtures and is kept.
Report: `~/.local/state/sophia-mini-crunch/t453-round2/REPORT.md`.

Waiting for the next SDK pin move, which niltempus decides separately:

- C `8f1fab052`, the change, and Rust `f0e398034`, tests and notes only.
  Both are signed and local on the Mini.
- The sentence for the snapshot paragraph of `docs/sophia-image-channel.md`,
  in the report. Both SDKs carry a checked copy of that file.
- A server test: all three names readable at the first turn after
  negotiation, with a control that discloses an empty companion slot.

Done when those three are on master.
