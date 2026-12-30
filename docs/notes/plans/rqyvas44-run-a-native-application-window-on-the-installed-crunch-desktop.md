---
id: rqyvas44
date: 2026-12-26
kind: plan
status: active
tags: [plan, session, rendering, t469]
---
# Run a native application window on the installed Crunch desktop

## t469

An ordinary application launched by Session opens one window on Crunch.
A key or click changes its colour. It draws at the new size when resized,
retires the window and starts fresh on reconnect. The operator sees this
in an installed desktop with the usual panel and launcher running.

[The critical path](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md)
puts this after t379 and t466. The former supplies the application files
and input. Without a proved pixel path, Create still answers
`NoPixelPath`. The latter compares two ways to read pixels from one
cooperating client. Neither result by itself enables a window.

## One 9P core and one pixel path

Follow the [one-core decision](../decisions/zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md).
Use the same 9P2000.L operations, launch authentication and SDK transport
for every role. Session grants each connection a view of the files it
may use. A panel can reserve an edge. A window can set its own label
and acknowledge its own input. Creating a window grants no shell rights.
Keep pixels out of 9P. Use it for control, frame metadata and receipts.

Start with the [shipping ring](../../sophia-owned-ring.md). Keep its
persistent slots, exact identities, generation checks, bounded work,
ordered outcomes and releases, and the separate lifetime of an accepted
image. Reuse the measured work on wakeups and frame pacing. Record what
the candidate keeps, changes and costs. A 1920 × 1080 BGRA image takes
8,294,400 bytes, more than the shell's 4 MiB per slot. Check sizes
against each grant. Never raise the shell limit to admit an application.

Use one implementation of the common storage, copy and lifetime rules
on the server. Share the common records and slot operations across roles
in each SDK. Leave role-specific budgets, discovery, file names and
journal order at the edge. [t461](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461)
moves the shell to the same contract. Keep the old ring until the
[migration gates](../../sophia-shared-pixel-memory.md#11-migration)
pass, including a replacement for [revision 13 frame transactions](../../sophia-frame-transactions-wire.md)
and evidence that no supported client still uses it.

## Production decision and comparison

On 2026-12-29 niltempus approved the distinct
[revision 18 shell transfer](../../sophia-shell-transfer-v1.md) for
[Session-owned storage](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md).
The [t466 decision](../milestones/oqwiva5r-keep-private-snapshots-and-defer-pixel-performance-qualification.md)
keeps private snapshots and defers performance qualification. The
application and host gates still apply.

The original [comparison](oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md)
considered two paths for production.

- A reusable private snapshot costs one copy. The accepted image stays
  stable after Session releases the slot. This is the current contract.
- A direct read may save that copy. The application keeps write access
  in the comparison fixture. Before admitting ordinary applications,
  show how the host excludes changes through every alias until the last
  reader is done. Count any cost of enforcing that rule and of holding
  the slot longer. A faster cooperative run alone cannot decide this.

Keep the measured shell baseline and compare at the same workload.
Use the [frozen method](wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#measurement-method-frozen-2026-12-24)
and its pass rules. Separate copy cost from texture upload, application
CPU from server CPU, and offers from actual presentations. Use 1920 × 1080
and 2560 × 1440 on the display. Use 3840 × 2160 for correctness only.
Rerun the [shell checks](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t448)
and the frame transaction cases before replacing anything. Record exact
pixels, settlement, idle work, CPU per frame and progress beside a busy,
stopped or disconnected neighbour. Preserve failures and missing results.

## Implementation

1. Run the same small [proof app](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#proof-app)
   in C and Rust. Discover `roles/application` in the launch namespace,
   authenticate for `application` and use the [application files](../../native-application-files.md).
   Start with the image-free t379 tests. A refusal must leave no phantom
   window. A test producer cannot stand in for a production grant.
2. Settle the [pixel contract](../../sophia-shared-pixel-memory.md) items
   deferred from t379. Measure source counts and budgets. Decide the launch
   account, shared fallback budget, policy changes and deadlines. Prove
   storage, charge and release on the chosen host. Keep a charge when
   release is unproved. No path qualifies on a missing guarantee.
   A change to the contract needs an explicit decision and matching
   changes to the schema, vectors, both SDKs and Session.
3. Session admits Create, assigns the identity and routes placement
   through the window manager. The client reads Configure and the image
   grant, draws into a free slot and offers the matching serial and damage.
   Verify the first full frame, replacement, damage after a skipped frame
   and resize. Show nothing before the first accepted image.
4. Engine holds each image through the last read. Check the outcome,
   release and presentation records independently. An Ack cannot free a
   slot. A window may return a ring before Retire. Retire makes its files
   stale immediately. Pending readers retain their storage and charges.
5. Exercise the same control path on Linux, FreeBSD, macOS and PureDarwin.
   Record each blocked live test. A host without a proved pixel path must
   still refuse images. A software run proves no physical presentation.

## Limits of the first version

A window image takes the software Present path to the screen, so there is
one way to a flip and not two. That sets these limits:

- Presented waits for every output that got a frame with the image. A slow
  or stuck output holds back a window that is only on another one. Before
  windows on several displays count as supported, a window must wait for its
  own outputs and no longer than a set time for any of them.
- The image is copied to the GPU for each frame that needs it. An image of
  more than 64 MiB is refused.
- An image keeps its size when its window gets another one. The window cuts
  it off or shows what is behind it until the application draws anew. A
  preview still scales the whole older image into its place.
- The refresh count is zero on a display that has no counter.

Two private images are enough for a new frame at each refresh: an application
that draws at each Presented did so for 120 refreshes on a simulated device.
No real display has shown it yet.

## t481

**Closed on 2026-12-27** at `c7fdb67e2`. A native window replaces its pixel ring when it outgrows it and uses returned
memory again, with two slots and one account per recipe. The guest cases passed with the files that a release installs.
It has not run on a real screen yet.

Let a window grow beyond its first pixel ring. Keep the existing
[resize](../../sophia-shared-pixel-memory.md#resize) and
[return](../../sophia-shared-pixel-memory.md#returned-and-revoked)
rules in both SDKs and Session. Keep the channel and window files open.
No new record or capability is needed.

### Choosing a size

Start from the first Configure in pixels. Try rounding the size of the
image plus its 4,096-byte header up to 1, 2, 4, 8, 16 or 32 MiB. Subtract
the header for the requested capacity and cap it at the grant's slot
limit. Check both dimensions and the complete image against the grant.
Keep a fitting ring even when the window shrinks. Jump straight to the
size needed when it grows.

Ask for [two slots](#two-slots). At 540 × 352 and scale 120, two 1 MiB
slots charge 2 MiB for the source. Three slots at the current 4K ceiling
charge 96 MiB. These figures exclude private images. Count all earlier
sources still charged, even after discard. Growing through every size
can cost more than reserving the maximum at launch.

### Two slots

**Decided on 2026-12-27.** The colour clients and the demo ask for two slots. Ask for
three only for a client that draws ahead and needs nearly a whole refresh to draw, and
measure that client first.

A third slot costs half as much memory again until Session ends and gained nothing in
48 runs with a C client at 540 × 352, 1920 × 1080 and 2560 × 1440. Medians for a client
that draws whole frames as fast as its slots allow:

| | Size | Two slots | Three slots |
| --- | --- | ---: | ---: |
| End of drawing to Accepted | 1920 × 1080 | 2.3 ms | 3.3 ms |
| | 2560 × 1440 | 4.0 ms | 5.7 ms |
| Age of the image at the refresh | 1920 × 1080 | 17.7 ms | 17.8 ms |
| | 2560 × 1440 | 18.7 ms | 18.6 ms |
| Session's CPU per shown frame | 1920 × 1080 | 2.06 ms | 2.11 ms |
| | 2560 × 1440 | 3.4 ms | 3.5 ms |

With three slots one more offer waits in line, so each is accepted later. With one
frame at a time, or small changes, the two do not differ beyond the noise.

These are software times with a simulated 60 Hz refresh, not latencies on a screen. A
client that needs nearly a whole refresh to draw was not tried, nor a Session that is
late because of other windows.

### Known cost: how many rings one recipe gets

Session cannot see when a source that it sent is free again, so each one stays
charged until Session ends. The account of one policy recipe holds 512 MiB. All
starts of every program with that recipe pay from it. Discarding a ring or ending
the program gives nothing back. Once the account is full, none of these programs
gets window memory until the next login. The configuration on Crunch gives both
colour clients the recipe `window`, so they share one account; the demo has its own.

**Condition for a release:** one account for all starts of a recipe must not ship
before the clients ask by the steps under [Choosing a size](#choosing-a-size). The
colour clients and the demo ask for three slots at the 4K ceiling, 96 MiB, so a recipe
would get no window memory after 4 starts.

Starts of one recipe until the next login, one after the other, with one ring each.
Calculated, with room left for the private images of the last ring:

| First size | Two slots | Three slots |
| --- | ---: | ---: |
| 540 × 352 | 255 | 127 |
| 1920 × 1080 | 31 | 20 |
| 2560 × 1440 | 15 | 10 |
| Any, at the 4K ceiling | 7 | 4 |

A client that asks once more for two slots when three are refused gets 128, 21, 10 and 5
in the last column. Each ring for a larger size costs as much as a start at that size.

Counted in a guest with two slots and 2560 × 1440: 127 starts at 245 × 1398, 31 at half
the width and 15 at the full width, as calculated. After 31 starts of `colour-c`,
`colour-rs` got no window.

Memory that is returned and used again costs nothing more. The shell has the same
question, with numbers of its own to be decided:
[t461](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461).

### Changing rings

1. Request B while A can still serve sizes that fit. Keep taking input
   and reading both files. A refusal leaves A and the last good picture
   intact. On a fresh grant match the source and grant in either order.
2. Session stops new offers on A when it queues B's RingReady. The client
   may still be reading it. On a stale A write check the ring change
   before throwing away the Configure. Never switch at RingGranted or
   restart A after B was ready. Draw a complete first frame on B.
3. Keep frame numbers and event order across the switch. Match a late
   Released to its ring, slot and generation. Settle A's offers and stop
   all its writers. Return A before Retire if its memory is to be kept.
   A pending Presented need not delay the return.
4. Keep the mapping. Only RingClosed reason 1 confirms a return. One
   window at a time may claim the memory within the same connection,
   grant and channel. Require a fresh identity and the original geometry.
   Reuse sends no handle and no RingMapped. Wait for RingReady and
   continue each physical slot's generation, even after an abandoned draw.
   On disconnect forget every returned source.

### What Session needs so that one ring can follow another

Today a ring that was ready ends only with its channel. Read from the source, not run:

1. Each ring keeps its own private images until its last offer is settled. If the
   new ring takes them, a smaller image refuses its frames again and again. If they
   are dropped at once, an offer still waiting on the old ring blocks the new one.
2. A copy that is refused on the old ring shows its change in the first image of the
   new one.
3. An offer supersedes only offers that it may, whichever ring they are on.
4. Memory that is used again is sealed already. Securing it must check the seals and
   not add them a second time.

A window that is hidden and changes its size stops at its third ring until it is
shown, since Session never asks Engine to give an image back. That is
[t498](queue-13-authority-and-lifecycle-hardening.md#t498).

### Exit

Run the same cases with the C and Rust clients. Check pixels in a
disposable Session. Record the peak charge, CPU per frame and latency.
A control must fail for each row.

| Case | Expected | Control |
| --- | --- | --- |
| Fit, refusal, growth and shrink | A survives refusal. B takes over at Ready and stays on shrink. | Switch at Granted |
| Crossed receipts | A late release on A leaves the same slot on B busy. Its presentation still resolves. | Free by slot number alone |
| Return and reuse in a second window | One mapping and source charge. A smaller request keeps the old stride. | Reset a generation or require a second handle |
| Competing claims and loss | Only one writer. A revoked source or new login cannot reuse the mapping. | Keep a claim across disconnect |
| Limits | Record and image limits leave input and close responsive. No source credit without proof. | Wait for presentation on the input loop or credit a discard |

## First real workflow, a passphrase prompt as a demo

Approved on 2026-12-26 by niltempus, as the Mini's Codex passed it on. After the
small colour window in C and Rust, `sophia-focus-demo` is the first real
workflow, a passphrase prompt modelled on pinentry-egui. It is the only binary
of a separate private Rust project, `pinentry-sophia`. It checks native launch, focus, keyboard layouts, masked redraw,
resize, cancel, the return of focus and a clean reopening.

It accepts only synthetic marks and shows DEMO on its surface at all times. It
takes no credentials, is installed under no pinentry name, talks to no GPG agent and changes no agent configuration, installed
prompt or policy on trusted prompts. Passing it says nothing about whether a
native window may ask for a real passphrase.

Session launches it like any other native application, through the same recipe.

## Test the demo with sophia-agent on Crunch

niltempus wants an agent to test `sophia-focus-demo` in the live session. Make
the tool available at login, and start with access off. Keep this item open
until an agent has used that window there and niltempus has stopped it.

**Decided on 2026-12-27.** Sophia draws nothing for this: no prompt, code or
notice. This replaces the earlier plan here, which asked for an approval on a
trusted surface before each run and a visible notice during it. The desktop
profile lists a key chord and the applications. The chord is the approval.
[Access by key chord](../../sophia-operator-security.md#access-by-key-chord)
states what Session guarantees and what it cannot. It is slice 1 of t472.

### Approval for a live run

Pressing the chord in the session approves access to the listed applications
until it ends, 15 minutes by default. No approval carries over to a next access
or login. The chord, Pause, lock, logout, a VT switch, a change of the outputs
and the time limit end it. A loss of focus ends nothing: input to a window
without the focus is refused.

List only the demo at first. The list never holds a terminal, a real
authentication prompt or a signing tool. The agent gets keys, clicks, motion and
the start of listed applications. It gets no other desktop input, no screen
capture and no clipboard. Installing the release and adding the entry
to the profile stay niltempus's separate approvals.

On 2026-12-27 niltempus approved one exception to the list, for
[t497](queue-13-authority-and-lifecycle-hardening.md#t497): with `reach="desktop"`
in the profile, the same chord opens the whole desktop, terminals included,
within [its limits](../../sophia-operator-security.md#the-whole-desktop). There is still
no screen capture and no clipboard. A native authentication prompt must have the
mark `agent-access="never"` before it is used with this entry.

### Evidence required

1. In a disposable guest with the ordinary greeter, start with access off and check
   that an agent is refused. Switch it on with the emulated keyboard. The
   agent starts the demo, then sends Space, Backspace and a click on Add mark.
   Check one, no and one tile on the screen after each and match them with the
   demo's own report. A driver reply alone cannot show what was drawn.
2. Close the demo with Escape and reopen it. The old window name reaches nothing.
   Input to an application that is not listed is refused as an unknown window.
3. End access by the chord, Pause, lock, a VT switch, the time limit and logout. After
   each, the old connection is dead and nothing stays held.
4. In the installed session, niltempus presses the chord and the agent repeats step 1.
   They stop it once with Pause. Reopen the demo within the same login and
   check that the old name is dead.
5. Record the build, counts, reasons and verdict. Keep raw input and screen
   contents out. The guest's emulated keyboard proves only the software path. The
   physical keyboard, layout, pointer and display stay on niltempus's attended list.

## Installed acceptance on Crunch

The integration repository owns the release and rollback under
[desktop acceptance](../../validation.md#desktop-acceptance-and-benchmarks).
Pinning the SDKs, installing a release and an attended login each need
niltempus's separate approval. Record the source revisions, SDK hashes,
profile, release ID and previous working release. Check the candidate on
a disposable desktop first. Keep an active desktop untouched. Installation
selects the release for the next login.

| Exercise | Evidence and control |
| --- | --- |
| Start the desktop and launch each client in turn | Record the installed identities, visible panel, launcher and one managed native window. A client without a grant gets no window. |
| Draw and redraw | Read back the expected colour and the changed region. A deliberately wrong expected pixel must fail. Match the presented serial. |
| Type, change layout and click | Check the keymap, active group, modifier mask and pointer coordinates. Transfer focus with a key held. The next window gets no stray release and a silent former owner cannot hold it forever. |
| Resize and close | Check the new bounds, the first complete image at that size and one retirement. A late old frame cannot replace the new size. |
| Disconnect and reconnect | Verify fresh admission, no old window, no replay and no access to another client's files. Check retained charges through the last reader. |
| Exercise the demo with sophia-agent | Require the [agent checks](#evidence-required) and a verified stop. A disposable run alone leaves this row open. |
| Leave the desktop idle | Check for unexpected frames or wakeups. Keep the panel, launcher and input responsive during the run. |

Record a result for every row and each SDK. Keep the task open on a
missing physical run, a failed control or a regression. A release that
only starts the existing shell does not establish ordinary-window support.

### Result, 2026-12-27

Accepted on Crunch in three logins of niltempus, with two real outputs, the panel and
the launcher. The first two ran release `niltempus-e7a5e5b1d2f65e964eaa`, the third
`niltempus-d89a20ae40aac63321b8`. That one is Sophia `385ee6457` with the change that
this entry lands beside. Both use the C SDK `e3ddf91a7` and the Rust SDK `b80b26580`.

| Exercise | Result |
| --- | --- |
| Launch each client | The demo and the C and Rust colour clients opened one managed window each. An unlisted program got none. |
| Draw and redraw | 65 of 65 images accepted, shown and released in the first login. Pixels were read back, with a wrong one as control, in guests only. |
| Type and click | Real keyboard and pointer. A key held in the terminal was released when focus moved to the demo. Layout changes were tested in guests only. |
| Resize and close | Widths from 628 to 1266 were drawn anew and shown. Escape and a close request ended the windows with exit 0. |
| Disconnect and reconnect | The demo started again as a new window without marks. Access to another client's files is covered by tests only. |
| The demo with sophia-agent | Two runs passed. Space, Backspace and a click gave one, no and one tile. The old window name was dead. niltempus ended one run with the chord and one with Pause. |
| Idle | The demo made no image for 73 seconds without input. |

Limits: version 2 gives no memory guarantee on this host. An image source stays charged
until Session ends, so about ten starts of these three clients fit in one login, by
calculation. Under heavy load the clients can miss their own limit of two seconds for
the first ring and open no window. [t481](#t481) reduces both. Before this release was
installed, one guest login ended for an unknown reason
([t503](queue-13-authority-and-lifecycle-hardening.md#t503)).

An agent's access ended by lock, a VT switch, the time limit (one minute) and logout in a
guest, not on Crunch.
