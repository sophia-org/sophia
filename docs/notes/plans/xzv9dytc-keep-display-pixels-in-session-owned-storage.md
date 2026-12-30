---
id: xzv9dytc
date: 2026-12-27
kind: plan
tags: [plan, 9p, rendering]
---
# Keep display pixels in Session-owned storage

## Stock userspace intake, 2026-12-30

The [common 9P file](../../sophia-pixel-pull-v1.md) is the current
experiment. Both roles use the same discovery, offer, requested area,
status and loan return. One Session helper reads the requested rectangle
from a completed source into an unused destination. The byte-stream
rules below still describe the historical stream profile. For a pull,
a short read ends the job, no further input is expected after the offer
and a stalled job never blocks the owner thread. Check the original
deadline and publication authority separately. Require the host evidence
below before changing any production grant.

## Implementation update, 2026-12-29

The [GPU panel guide](../../panel-sheet.md) describes the revision 17
bar deployed in the paired Linux desktop. The revision 16 CPU rehearsal
below is historical. The [ordinary window trial](../investigations/btvms1il-when-a-native-window-stops-sending-pixels.md)
reuses its bounded receiver in Session tests. Production application
support, SDK parity and host qualification remain separate tasks.

## Scope and exit

This private plan implements the [ownership decision](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md).
The same client contract serves a shell, a desktop and an ordinary
application. Session can display the last accepted image without waiting
for anyone to send the next one. No client can address a display image.

For t533, deliver an explicit contract proposal, a working receiver for
both roles, controls that distinguish partial from complete frames, and
a candidate ready for t466. Host qualification and adoption have their
own gates. Task order lives in [the ledger](../../../todo.md).

## Proposed contract change

### Authority and storage

Keep discovery, grants, budgets, offers, damage, withdrawal, expiry,
release, revocation and presentation on authenticated 9P. Negotiate a
distinct byte transfer capability before offering it. No frozen word,
role number or revision changes meaning. Never claim a mapping, a handle,
or a guarantee that the client did not receive. Refuse an unavailable
profile explicitly. Do not retry under a weaker profile.

One local channel carries pixel bytes outside 9P. Bind it to one admitted
connection, grant and channel generation. A grant names the role and
authorized target. For an application, require a live window and Configure.
For a shell, require the live resource, allocation, output and topology.
Keep the single shell journal, transaction credits and lean ACK rules.
Retain the application outcome, release and presentation rules.

Only the producer writes its source. A trusted intake helper may read
that fixed source during the loan. All storage used for display belongs
to Session from allocation until the last display reader finishes.
Pass a completed image by reference inside that trust boundary. Do not
let the producer name a destination address, hand in backing or modify
a previous image. Keep two reusable destinations for a steady stream.
Charge each allocation, queue and outstanding reader under the applicable
grant and parent limits. A room check alone is insufficient. Reserve real
capacity before receiving. Admission fails without losing the old frame.

### Transfer, acceptance and recovery

1. Check the offer against the current authority and the role's limits.
   Validate nonzero dimensions, tight stride, format, arithmetic, frame
   order and in-bounds damage. Request full coverage for the first image
   and after a geometry change. Give the client a fresh transfer number,
   the exact rectangle to supply and the exact byte count.
2. If a free destination still holds an older image, include the damage
   since that image. Ask for a whole image after a gap in history. A
   sender must retain its completed picture until source release. It
   supplies rows of the requested rectangle, tightly packed, in order.
3. Allow one unfinished transfer per receiving lane. Bound total lanes,
   bytes, messages and work per owner turn. Drive input only on readiness,
   completion, cancellation or expiry. Start the producer deadline
   when Session makes the request readable. Time waiting for a display
   reader or the byte channel belongs to Session. Progress never extends
   the producer deadline. At expiry, stop waiting for input. Make
   one bounded receive per turn. If it fills the whole offered slice,
   finish or schedule another turn alongside other work without
   waiting. A short read or a would-block result ends the transfer.
   No receive can exceed the remaining frame. A row vector may limit a
   slice before the byte limit does. Record a late owner visit separately.
   An available byte says nothing about its time of arrival. No display
   or control task waits for a transfer.
4. Receive directly into the inactive destination. Check format and
   length, including when a read splits a pixel. Reject extra or missing
   data for the transfer. Once transfer completes, stop the producer's
   clock. Before publication confirm the epoch, grant, target and any
   independent expiry of authority. A late owner cannot turn finished
   work into a producer timeout. Never expose an incomplete destination.
5. On failure, spend no acceptance or presentation credit. Settle each
   obligation once. Quarantine the channel if the next byte's identity
   is uncertain. Invalidate a partially changed baseline. Keep the last
   good picture subject to the normal rules for closing or revoking it.
6. On success, publish one immutable image. Source release means the
   producer may reuse its drawing storage. Acceptance, reader completion
   and presentation are separate events. Carry damage forward through
   supersession and withdrawal. Release memory only when all readers
   and outstanding operations have finished with it. The last reader
   wakes the owner after dropping its hold. If a destination is busy,
   keep at most one pending offer per output and retry on that wake,
   even if the client never draws again. Service the oldest ready offer
   first. A blocked output must leave the common byte channel free for
   the others. Only an issued request owns it, until complete or failed.
   Offers may be requested out of admission order across outputs. Match
   each request and release to the exact offer. If Session abandons an
   unrequested offer, cancel it once and preserve the channel. Repair
   the next baseline for that output. A failure after requesting bytes
   can invalidate the whole stream.

The prototype can use a local test frame prefix to delimit a byte stream.
Its values are private fixture data. A public encoding, capability number,
error mapping and cross-language vectors require review in t444. The
prototype must never pass a test by inventing a v1 RingMapped or by
lowering the required mask.

## Evidence before enabling a host

Clients must never obtain the backing that Session publishes for display.
Qualify the isolated intake path and the private destinations independently.
The earlier mapped source confers no evidence on either.
Keep t463 cancelled. A missing control or missing host result stays open.

| Property | Positive evidence at this boundary | Required failing control |
| --- | --- | --- |
| SIZE_FIXED | Check extent and destination lifetime. Inventory all issued capabilities. The receiver alone chooses each slice within the reservation. | Give the test owner a reservation one byte short. It must refuse before touching storage. |
| PAGES_FIXED | Account for actual backing through final use. Prove that the producer cannot remove, change or replace it and that a display read needs no fallible refill. Record the host's residency or equivalent argument separately. | Supply an incomplete backing receipt through a test adapter. No image may become readable. |
| READ_CANNOT_FAULT | Audit all aliases and lifetime transitions. Keep a real reader while the connection closes. Verify the exact bytes through its last read and reclaim only afterwards. | Try to reuse the destination while that reader is still present. Reuse must fail. |
| PEER_CANNOT_BLOCK | Show that no display read depends on producer work or memory. Check the native channel's copy semantics, scheduling, queue bounds and cancellation. A second stream must progress while the first has only a prefix. | Withhold the suffix in an ordinary fixture. The unfinished image must expire without publication. The second stream must still present. |

These are minimum controls. Passing a fixture does not prove a native
memory or scheduling guarantee. Require a per-host review of allocation,
resource exhaustion, kernel buffers, release, credentials, transfer of
authority and any native mechanism that can retain another process's
memory. Refuse a host where the argument stops.

Run one portable suite on Linux, FreeBSD, macOS and PureDarwin first.
Bring the same suite to the other BSDs and Redox. Select the local byte
channel in the host layer. A stream, native message transport or scheme
must satisfy the same rules. Record in-memory, headless, guest and
physical results separately. A clean refusal is useful evidence of a
closed gate only.

## Costs and migration

Reuse the [t466 comparison](oovhom2g-compare-orbital-style-pixel-transport-with-private-snapshots.md).
Keep its existing limits and controls. Compare identical frames, full
changes and a 64 by 64 patch. Count producer work, kernel traffic, queue
memory, receive and validation work, baseline repair and upload separately.
Report CPU per presented frame, idle CPU, image age, latency, missed
refreshes and memory per window. A 64 by 64 BGRA patch contains 16 KiB
before framing or repair. A full 1080p image contains 8,294,400 bytes.
Neither figure is a measured saving.

The [t466 decision](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t466)
keeps the private snapshot and defers the broader performance study.
The [shell migration](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t461)
can proceed in a disposable build. Its production exit still needs
all four properties, both SDKs, independent progress, frame
transactions and [protected login acceptance](../decisions/dp4cerio-give-session-exclusive-control-of-display-storage.md#acceptance-of-the-native-release-2026-12-30). Only t492
retires the old ring, after every supported caller has migrated.

The approved direction changes the ownership boundary. It does not
authorize a public contract change, a real display run, a pin, an
installation, or an exception for a particular program.

## First panel trial

The owner approved this order and the scope of the disposable trial.
Lom's top panel goes first. Use the simple drawing entry in a private
build. Keep its switcher, content surface, discrete input, indicators
and indicator activation. Omit frame transactions, the control ring and
DMA-BUF import for this trial. These omissions do not relax the four
guarantees or complete the shell migration.

1. Confirm that only the reviewed pilot can select the new path. Check
   discovery, the owner of the channel, the reservation for each output,
   the two panel sizes (1920 by 24 and 2560 by 24), the first complete
   image, clock changes, workspace selection, scaling, close and restart.
   Verify each output independently, including a quiet output while the
   other receives an update.
2. Use one attempt per login. In a disposable desktop, exercise failure
   before the first image and after a successful change. The supervisor
   must enforce a bounded start and progress deadline. An idle panel
   with no work due has no missed deadline.
3. On failure the supervisor stops the trial, revokes its authority,
   releases input leases and closes its channels. Start the known good
   panel with the previous profile and a fresh connection. Keep charges
   until the last reader finishes. Record the cause once, leave the trial
   disabled for that login and check that other components still work.
   Spend only the trial. If the known panel fails to start or exits,
   report the failure and use its ordinary retry delay. Keep a late
   ordinary panel alive. A VT change or suspend spends the trial too.
   Only the two controls disable the ordinary replacement.
   The trusted display owner retains a reference at actual use. During
   recovery it may repaint that same picture wherever visibility policy
   still allows it. An unshown acceptance cannot become a replacement.
   With the old reader gone a replacement Engine receives a full repaint.
   Drop the hold when the layer is replaced or removed. No new producer
   operation is allowed through that hold.
4. Before an attended pilot, require the four host results, a reviewed
   cost comparison, recovery evidence and separate owner approval of
   the builds, grant, installation and run. A physical measurement needs
   its own approval. Keep the production default unchanged meanwhile.
5. After the panel, use an ordinary colour window to test the same
   receiver and control rules. Then bring up the launcher and remaining
   roles. Finish transaction and control support before general migration.
   Exercise each supported host before enabling that host.

### Session profile for the panel

The installed desktop currently uses lean frames on revision 13. The
first protected guest confirmed that this combination refuses the
trial and that an ordinary bar returns on revision 13. The pilot needs
a session configured for plain revision 10 with a matching ordinary
Lom executable for recovery. Disable the transaction, terminal-only
and lean options in that separate profile. The trial itself still
requires its exact private negotiation. A refusal cannot switch an
existing connection to another revision.

Name this session-wide difference in any request to try the panel
on the installed desktop. The pilot also omits workspace scrolling
and the focused label. Changing the installed profile, installing
either program, enabling a grant and running a login each remain
subject to the owner's decision.

### Private Linux rehearsal

The protected role receives its own directory as a read-only mount.
After the exact private welcome, Session binds a second socket within
that directory and publishes the output facts. Lom connects before it
requests either allocation. At the second allocation the owner accepts
once without waiting and compares the kernel user and process numbers
with the protected 9P peer. The 9P admission must still be valid on
each visit, including publication. Session owns the size and both
destinations. The carrier is sequential and carries raster bytes only.

This pilot spends one attempt. A different process first in the accept
queue ends it and causes a fresh ordinary launch. That limits
availability. Before general use, choose how to deliver the channel
to exactly the launched process without relying on a single place
in a shared accept queue. Each host must justify its own binding.

A wire flush may consume a journal notification. The image scheduler
keeps its own wake and clears it before checking the lanes. The store
arms for retirement and checks real pixel ownership again. Its own
lease lasts through publication of the release. A renderer dropping
the last external lease must wake the collector before that publication.
No idle timer is needed to advance the transfer.

Keep the two-output guest evidence separate from evidence for the
installed desktop. The trial's revision and bit are temporary. A
successful rehearsal makes no permanent allocation or host claim.
