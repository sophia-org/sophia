---
id: oovhom2g
date: 2026-12-26
kind: plan
status: proposed
tags: [plan, architecture, performance, portability, t466]
---
# Compare Orbital-style pixel transport with private snapshots

[Task t466](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t466)
asks how much CPU Sophia can save per presented frame while keeping each
application isolated. Compare a reusable snapshot with direct composition.
Measure wakeups separately so that either path can benefit.

**The snapshot remains required.** This plan opens an experiment. A change
to the [pixel contract](../../sophia-shared-pixel-memory.md) needs a decision
from niltempus. No host qualifies through this comparison.

## 1. Architecture

Follow [Redox Orbital](https://gitlab.redox-os.org/redox-os/orbital/-/tree/2e3a4157a664b76a94a97677fa49ba335d556a1a)
in letting an application draw into persistent memory the server owns.
Keep pixel bytes off 9P.

| Owner | Work |
| --- | --- |
| 9P | Carry control records, input, configuration and frame metadata. Enforce the file permissions Session grants. |
| Application | Borrow a free slot, draw into it and offer the completed frame with its damage. |
| Session | Allocate the pool, check each offer, account for memory and track every loan until release. |
| Engine | Composite accepted images, present them and report when each reader is done. |
| Host adapter | Share the storage, enforce access and prove its lifetime on that host. |

Reuse Sophia's host channel to pass handles. Keep the C and Rust interfaces
equivalent. Borrow ideas from iceoryx2 without adding a dependency or a
second way to grant access.

## 2. Rendering model

Reserve a bounded pool at creation or resize. Budget separately for slots
being drawn, queued or held by readers, including readers of the previous
size. Count private images until their last reader leaves. Refuse work that
cannot fit and keep the last good picture.

- Fill a [loaned buffer](https://github.com/eclipse-iceoryx/iceoryx2/blob/7c84394296474018eb425ccdaaaced7e0264a422/iceoryx2/src/port/publisher.rs#L922-L954)
  in place. Reuse each client's storage. Never expose an earlier client's bytes.
- Pass small image references between trusted owners. Test a bounded,
  lock-free queue of indices only where one producer feeds one consumer.
  Keep a separate return queue and verify the window, grant, generation
  and slot on every return. An index alone grants no access.
- Publish work before waking its owner. Following the iceoryx2
  [notification rule](https://github.com/eclipse-iceoryx/iceoryx2/blob/7c84394296474018eb425ccdaaaced7e0264a422/iceoryx2-cal/src/event/common.rs#L313-L359),
  skip a redundant write once a wake has been posted. Drain the wake,
  reset its state, then inspect the queues before sleeping. If a turn
  ends with work left, schedule another turn. Preserve every record.
  An idle desktop needs no frame timer.
- Supersede only an eligible [unread offer](../../sophia-shared-pixel-memory.md#supersession).
  Protect the first answer to a Configure. Report the outcome before
  release. Carry damage forward. Redraw only changed regions when the
  baseline is known and valid. Otherwise redraw the whole window.
- Try direct composition first for opaque windows. Treat direct scanout
  as a separate hardware experiment. It also requires a compatible output,
  complete coverage and proof that the display has stopped reading.

## 3. Security model

| Path | Cost | What the reader can rely on |
| --- | --- | --- |
| Reused private snapshot, required in version 1 | One checked copy into reserved storage for a full frame. Engine receives a reference. | Once accepted, the image stays stable even if the application writes again. Session can release the slot after its last read. |
| Direct composition from a writable loan, isolated comparison only | Saves the intermediate copy. Holds the slot longer. | The application can change pixels during composition or after validation. A generation check or a promise to wait cannot make those pixels stable. This path cannot serve ordinary clients. |
| Direct composition with enforced exclusive reading, candidate | May save the copy. Count any remapping, synchronization, hidden copies and extra slots. | The host must exclude writes through every alias from validation through the last read. A sealed single-use buffer also has to pay for replacement. |

Session owns allocation, bounds and the record of every loan. No
application may read another's memory or make Session, Engine or another
application wait on it. Require all four
[host guarantees](../../sophia-shared-pixel-memory.md#3-host-storage-guarantees)
on every path. Preserve stronger isolation for sensitive surfaces.

The direct candidate must keep the source charged and unavailable for reuse
until the last reader, including the display, is done. An acknowledgement,
presentation or client exit alone proves neither reuse nor storage release.
Demonstrate progress when readers retain a frame across resize, close or
revocation. If a proof is missing, leave that path closed. Where no path
qualifies, refuse images.

## 4. Portability

Keep one public contract. Only the adapter names the host. Each entry below
is a candidate for a test, with no claim of qualification.

| Host | First comparison and evidence needed |
| --- | --- |
| Linux | Session-owned buffers. Compare a reused snapshot with a sealed source. Count the cost of a fresh source when sealing prevents reuse. Keep GPU buffers in a separate series. |
| FreeBSD | Try native shared memory. Check which rights survive a handoff and whether the host can exclude writers while a reader holds the image. |
| macOS | Compare Mach memory entries for CPU access and IOSurface for display use separately. Account for synchronization, wired memory and retained references. |
| PureDarwin | Start with Mach entries and headless ownership tests. Verify the wake and display prerequisites independently. Do not infer them from macOS. |
| Redox | Evaluate a scheme-backed mapping. Check who can still write and what ends a mapping when a window changes size or closes. |

Report unavailable operations and unrun cases by name. A guest can show
correctness. Only native hardware can qualify performance. Follow the
[portability rules](wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#portability)
for other hosts.

## 5. Performance goals

Use the [frozen application method](wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#measurement-method-frozen-2026-12-24)
and both of its pass rules. Record build IDs, host, output, workload and
limits before scoring. Keep failed and incomplete runs. A change of method
starts a new series.

- Compare 1920 × 1080 and 3840 × 2160 at four bytes per pixel. Match three
  buffers, fill, damage, scale, output rate and delivered frames. Run idle,
  full redraw, one 64 × 64 change and twice-refresh offers with and without
  supersession. Compare pixels with ordered playback. Report a separate
  two-application run with one steady window and one overproducing window.
- Use 120 warm-up frames, 2,000 presentation intervals and six balanced
  same-boot blocks, extending to twelve as the frozen method specifies.
  Run on Crunch and then the x13. Compare with the native niri reference.
  Keep CPU and GPU rows separate. A headless copy loop cannot score a frame.
- Report application and server CPU separately and together per presented
  frame, logical bytes copied, allocations, wake writes, service turns,
  superseded frames, missed refreshes and peak bytes per window. Record
  idle CPU per second. Give p50, p95 and p99 for input, fill and submission
  to presentation separately. Identify each clock and completion signal.
- Require a paired 95% interval showing lower combined CPU and at most
  50 microseconds more p99 from fill to presentation. An unresolved CPU
  difference favors stronger custody. Against niri the upper end of the
  paired difference must be at most 10% of niri's mean. Unmatched runs
  are inconclusive. A performance win cannot waive a guarantee.

One full 3840 × 2160 copy reads and writes 33,177,600 bytes each way.
At 60 frames per second, skipping it could avoid **3.71 GiB/s** of logical
traffic. Actual memory traffic and CPU savings must be measured.

**Separate wake experiment.** Hold the pixel path and queue fixed. Compare
one write per notification with suppression of redundant writes. Run bursts
of 1, 4 and 16 ordered records, 65,536 records per trial, ten alternating
pairs per size. Use a 32-place queue. Report median process CPU per record
and writes per burst. Then repeat the frame comparison changing only the
wake policy. Test a send during clear, two concurrent senders, a full pipe,
a bounded drain, disconnect and cancellation. Any missing, duplicate or
reordered record, lost wake or shutdown hang fails the test. A queue saving
alone cannot justify a frame claim.

A preliminary single-thread observation on an M4 Pro running macOS 27.2.1
at Sophia `d0c9542d6` used the real wake pipe. Median CPU fell from 260 to
140 ns per record in bursts of four and from 200 to 50 ns in bursts of
sixteen. Single records cost 503 and 506 ns. This predates the plan and
measures neither contention nor a compositor. Source and raw data are in
`~/.local/state/sophia-mini/parallel-9992ae751/ice-review/` on the Mini.

## 6. Implementation order and exit

1. Keep [t379](93fqmk14-critical-path-to-portable-shared-pixel-memory-and-native-application-windows.md#t379)
   image-free. Start the isolated queue and buffer measurements alongside it.
2. Compare the [Orbital investigation](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md)
   and [earlier queue work](wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md#when-the-producer-outruns-the-display)
   with the current contract. Map each guarantee to a check on each host.
3. Establish the reused snapshot baseline. Test wake suppression separately.
   Only test a replacement queue where the profile warrants it.
4. Prototype direct composition in isolation. Separate the cost of a
   cooperative writable buffer from a path that enforces stable reads.
   Keep the snapshot available throughout.
5. Run matched comparisons. Deliver a table by path and host with costs,
   security properties, failures, missing evidence and the recommended
   choice to niltempus. Leave the task open where required comparisons
   cannot run.
6. Before enabling any new path, obtain an explicit decision, revise the
   contract and both SDKs together where needed, and qualify each host.
   Keep the SDK pin decision separate. This work does not reopen t463.
