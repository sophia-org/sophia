---
id: rqyvas44
date: 2026-12-26
kind: plan
status: proposed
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

## Open decision for niltempus

Which path should production use once [t466](oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md)
has reported its numbers and the guarantees each path can keep?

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

Compare two and three slots for the colour clients and demo before
choosing a default. At 540 × 352 and scale 120, two 1 MiB slots would
charge 2 MiB for the source. Three slots at the current 4K ceiling
charge 96 MiB. These figures exclude private images. Count all earlier
sources still charged, even after discard. Growing through every size
can cost more than reserving the maximum at launch.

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

### Before one ring can follow another in Session

Neither can happen today, since a ring that was ready ends only with its channel.

1. Each private image remembers its ring, and `Window::reclaim` drops those of
   another one. Otherwise a smaller image of the old ring is used for the new
   one, and frames are refused again and again.
2. When the end of a grant refuses an offer, the next accepted image counts as
   whole. Session does not hear of that offer, so its change would be lost, both
   for the partial copy and for the upload.

Test that a larger second ring takes frames without a refusal, and that an offer
refused by the end of the first shows its change in the first image of the second.

### Exit

Run the same cases with the C and Rust clients. Check pixels in a
disposable Session. Record the peak charge, CPU per frame and latency
for each slot count. A control must fail for each row.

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

niltempus wants the installed release to include and enable
`sophia-agent` for testing `sophia-focus-demo` in the live session.
Make the tool available at login. Start with no active grant.
Keep this item open until the agent can exercise that one window
and niltempus can stop it.

**Current gap.** The [installed launcher](../../agent-context.md#disposable-development)
starts a disposable desktop. Its native trial uses the second window
of the older `surface-v1` protocol. The [one-window grant](../../sophia-operator-security.md#window-input-approval)
can name a single target there. Ordinary login issues no operator
grants. There is no way today to bind that grant to a live `app-v1`
window. Installing the script alone cannot pass this check.

The missing part is t472, owned by the Crunch lead session. It comes after
Session routes live input to a native window and before the installed test. It
is built and refused, allowed and stopped on a disposable desktop first. Having
it built approves no run in the live session.

### Approval for a live run

This approval remains open. Before each run, niltempus must name the
installed session, the demo window, the agent, the actions permitted
and when access ends. Show the target, allowed actions and expiry on a
trusted surface. Wait for local approval. Keep a visible activity notice
and a local stop control outside the agent's reach for the whole run.
Never carry approval over to the next run or login.

Session must bind the grant to the approved seat, session generation,
application admission, namespace and exact window instance. A title,
command name or current focus cannot select the target. Recheck the
binding and focus at delivery. Allow only the approved synthetic actions
and the demo's own test results. Never give the agent desktop input,
screen capture, clipboard access or arbitrary typing as a substitute.
Exclude the greeter, lock, authentication prompts and real signing tools
even if one takes focus during the test.

End access on local stop, expiry, loss of focus, a change of target,
retirement, disconnect, lock or logout. Drop pending actions. Release
held input only within its original grant where still safe. Never send
it to the next window. If the notice, stop control or target checks are
unavailable, refuse the run.

### Evidence required

1. On a disposable desktop, check both the allowed path and refusal
   controls first. Use a second harmless test window. A request for it,
   a stale window or an expired grant must change neither window.
2. In the approved installed session, verify the release and agent build,
   then check that the demo starts with DEMO visible and access off.
   Approve one bounded sequence of Space, Backspace and a click on
   Add mark. Check the tile count after each action and match the
   presented frame to the demo's report. A driver reply alone cannot
   show what the application drew.
3. Stop during a sequence. Check that later actions have no effect.
   Repeat with a focus handoff to the harmless window. Reopen the
   demo and confirm that the old grant cannot reach it. Use simulated
   protected targets for refusal tests. Never exercise a real prompt.
4. Record the build, approved scope, counts, stop reason and verdict.
   Keep raw input and screen contents out of the record. Software input
   proves only the software path. Keep the physical keyboard, layout,
   pointer and display checks on niltempus's attended list.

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
| Exercise the demo with sophia-agent | Require the [single-window checks](#test-the-demo-with-sophia-agent-on-crunch) and a verified stop. A disposable run alone leaves this row open. |
| Leave the desktop idle | Check for unexpected frames or wakeups. Keep the panel, launcher and input responsive during the run. |

Record a result for every row and each SDK. Keep the task open on a
missing physical run, a failed control or a regression. A release that
only starts the existing shell does not establish ordinary-window support.
