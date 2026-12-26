---
id: mywfw51i
date: 2026-12-26
kind: adr
status: accepted
tags: [adr, architecture, 9p, portability]
---
# Give shared pixel memory one contract with a storage guarantee proved on each host

## Context

Pixel memory is handled in several places that each split by operating
system name. An inventory of master `e656f277e` on 2026-12-26
(`~/.local/state/t331/t379/host-code-inventory.md`, source reading
only) found ring geometry in five copies, sealed memory creation in
seven, and the ring wire records, the copy with its generation check
and the Darwin Mach storage in three each. Sophia admits a ring with
the grow and shrink seals; the SDK's experimental importers ask for
four seals. The Mini's Darwin branch `b9b79178e` raises the count of
macOS conditions in Sophia's crates from 6 to 367 and of "not macOS"
from 4 to 263, which in shared modules sends the BSDs and Redox into
Linux-shaped code.

The [application plan](../plans/wkiixyrn-design-the-native-protocol-for-ordinary-application-windows.md)
chose a pixel ring with one copy at acceptance. Sophia's ring receiver
makes that copy with one positioned read into a new buffer
(`crates/sophia-runtime/src/shell_content/owned_ring.rs`). No product
code copies a pixel ring through a mapping.

Measurements on 2026-12-26. All are stage observations from one process
pair, not bounds. Receiver CPU for one copy, mean microseconds:

| Host | Path | 1080p burst | 1080p at 60 Hz | 4K burst | 4K at 60 Hz |
| --- | --- | --- | --- | --- | --- |
| Linux, Crunch, sealed memfd | mapped | 139 | 298 to 364 | 1567 to 1577 | 1495 to 1748 |
| Linux, Crunch, sealed memfd | positioned read | 414 to 415 | 766 to 770 | 3162 to 4051 | 4066 to 4811 |
| macOS, M4 Pro, Session's memory | mapped | 112 | 768 | 472 | 3486 |
| macOS, M4 Pro, Session's memory | Mach read | 615 | 7245 | 3017 | 7045 |
| macOS, M4 Pro, producer's memory | mapped | 108 | 732 | 479 | 3510 |

The Linux rows are `~/.local/state/t331/t379/mapped-probe/`: 600
copies a cell, two slots, the producer rewriting the slot from another
core before every copy, other builds running. The macOS rows are the
Mini's (`~/.local/state/sophia-mini-crunch/t379-map-b9b79178e/`): four
blocks and 432 copies a cell, two separate peers a run, three source
slots and three private destinations. The same
probe in a FreeBSD 15.2 guest did not separate the two paths (mapped
698 to 794, read 548 to 1501 at 1080p); a plain private copy there
took 316 against 133 on the host, so the guest does not settle
FreeBSD's speed.

Safety controls, each run on the host named:

- Linux and FreeBSD 15.2: an object sealed against growing and
  shrinking refused both, its mapping read cleanly afterwards, and the
  producer kept a writable mapping. The control, an unsealed object
  shrunk under a reader, killed the reader with SIGBUS.
- macOS 27.2.1 and PureDarwin 25.5 (the Mini), with a headless receiver
  standing in for Session, a C fixture: the receiver created a fresh
  named memory entry, mapped it with read-only as its own current and
  maximum protection, and handed the writable entry to the producer.
  The receiver's view kept working after the producer set its own view
  to no access and unmapped it. In both controls the receiver then saw
  a changed byte at an unchanged generation, so the producer can still
  change its pixels.
- macOS: a region query on a producer's entry before mapping told the
  tested file-backed object from ordinary anonymous memory, but its
  external pager flag alone also marked a purgeable object as internal.
  A separate state query succeeded on the purgeable control; a failed
  query is inconclusive. On the PureDarwin guest neither query
  resolved. So the design does not rely on inspection.

These controls show known backing by construction. They do not claim
that ordinary paging cannot happen, that a copy never stalls, or that
a fault is impossible in the absolute.

Hosts not yet run. A reading of man pages and source on 2026-12-26
(`~/.local/state/t331/t379/host-capabilities-bsd-redox.md`), nothing
run on any of them:

| Host | Way to a read that cannot fault | Records and descriptors | Peer |
| --- | --- | --- | --- |
| OpenBSD | `mmap` with `__MAP_NOFAULT` gives zero pages after a truncation; undocumented, used by the base X server | SEQPACKET, SCM_RIGHTS | uid, gid, pid |
| NetBSD 11 | memfd with a shrink seal | SEQPACKET, SCM_RIGHTS | pid, euid, egid; not on a socket pair, by one reading |
| DragonFly | none found; SysV shm, or fault recovery where the signal is SIGSEGV | SEQPACKET, SCM_RIGHTS | uid and groups, no pid |
| Redox | a shared mapping holds its page frames, by inference; a receiver that is a scheme shares its own memory | stream or datagram only; a stream may merge messages | pid, uid, gid from socket creation |

No host of the four has an equivalent of a Linux pidfd.

## Decision

`sophia-shared-memory` gets one contract for layout, grant,
publication, copy and release. A client behaves the same on every host.
Each host proves its own storage guarantee before the ring is enabled
there. niltempus agreed to this approach on 2026-12-26, in the Mini's
words: "one layout, grant, publication and release protocol. Each host
should prove its own storage guarantees before enabling the ring."

### What Session may rely on

niltempus chose the strict reading on 2026-12-26. These four statements
replace "Session must never read storage the application can still
change or shrink" in the application plan.

1. The producer can never cause a fatal fault in Session by what it
   does to the backing of the source, and can never make Session's read
   block under its control. The source cannot shrink while Session can
   read it. This is the target on every host, so that Session may map
   the source and copy at memory speed.
2. Session samples each header field it decides on once, into private
   memory, and trusts only that copy. A second look at the generation
   after the copy is for coherence only.
3. Pixels are copied once, at acceptance. Nothing the producer does
   afterwards reaches the accepted image.
4. The producer may write at any time. A change during the copy affects
   only its own window. The generation check detects an honest producer
   caught mid-write, so that Session keeps the last valid image. It is
   not a security boundary.

The lock provider is outside this decision and keeps its sealed source.

### A host that has proved nothing

niltempus decided on 2026-12-26: no ring on a host that has proved
nothing, and a positioned read only as a separately proven
implementation. There is no transparent fallback. Image negotiation is
refused on such a host, and roles that carry only metadata work as
contracted.

A positioned read is not exempt from proof. It qualifies on a host only
by its own test and control, showing fixed backing, progress that the
producer cannot hold up, exact copies and known resource cost. It was
considered as a floor and rejected: the reading of OpenBSD calls file
operations on a shared-mapped file unpredictable without a sync, on
Redox the read is a call to the daemon that owns the object, and on
Darwin the Mach read cost 6 to 7 milliseconds a frame at 60 Hz.

Bringing up a port does not need the ring. Darwin's first pixels came
from a local scene, then private snapshots, then supervised rings read
by bounded Mach calls, all outside public admission. A port keeps a
headless diagnostic and a private test producer, with no release
Session entry and no advertised capability. No role has to show pixels
through the ring before a proof exists: the engine owns the lock cover,
and the lock provider's CPU path uses the sealed source.

Sophia's own ring receiver reads by a positioned read today. It is not
kept as a floor. It moves to a mapped copy under the shrink seal, or
its read is qualified by a test like any other.

The SDK capability reports (`capabilities()` in Rust,
`sophia_sm_capabilities()` in C) name compiled features only. They
carry no guarantee, allocation direction or proof, and no role client
admits on them. The contract has to say how a proved guarantee is
reported.

### Decided in the walk-through of 2026-12-26

niltempus decided each of these on 2026-12-26, one at a time, against
the draft contract at `~/.local/state/t331/t379/contract-draft.md`. The
record of the answers is `~/.local/state/t331/t379/decisions-walkthrough.txt`.

1. **Session creates the memory.** A fresh object for each grant and
   configuration, one writable handle to the authenticated client.
   Memory is never lent to another client and never reused after
   revocation.
2. **Whole images, by opt-in.** A grant may state a slot of up to
   33,177,600 bytes, one 3840 x 2160 frame. No bands in version 1. The
   shell's 4 MiB limit is unchanged. The totals for one launch account
   and for all have rules but no numbers, below.
3. **Three slots asked for by default; Session may grant two.** A client
   must work with two.
4. **Four required guarantees**: the source cannot shrink; the client
   cannot lose, remove or change what Session reads, except by writing
   pixels (reworded on 2026-12-26, below); nothing the client does
   turns Session's read into a signal or error; nothing the client does
   makes Session's read wait on it. A fifth, that Session's view cannot
   be made writable, is optional. A guarantee is established by a
   recorded pass of its named test, with a control that must fail, for
   the host and kernel line, and by a self-check at Session start that
   withdraws the ring if a refusal is allowed.
5. **An old source stays charged** until the host proves, from the
   memory object itself, that the last handle and mapping are gone. A
   process exit is not proof, since another process may hold the
   handle. A host with no such proof charges until Session ends, under
   a stated limit, and the application is refused plainly at that
   limit. No host has a proof. On Linux a watch on the object was the
   candidate and it failed on 2026-12-26: it fires when the object goes,
   while a pipe, an io_uring buffer or a DMA-BUF can still hold its
   pages. Darwin has none: the Mini's Codex showed that a no-senders
   notice is refused on a named entry and that a handle passed on
   outlives the process it was given to. A live connection may use its
   own returned memory again under a new ring identity, with seals and
   backing checked again. It keeps its mapping; no new handle is sent,
   since the last Linux seal refuses a new writable mapping. Reuse
   stays inside one disclosure domain, because whoever held the old
   ring can read the later pixels. niltempus refined this item later on
   2026-12-26, after both reviews.
6. **A slot is released at acceptance**, after the copy. The outcome
   that precedes release is superseded, refused or accepted. A separate
   presented record follows for an accepted frame.
7. **The client stores an odd generation before it writes a slot.**
   Session keeps the last valid image if either reading is odd or the
   two differ. This corrects statement 4 above: without it the check
   does not catch an honest client mid-write, because the Rust SDK
   wrote the word only at publication.
8. Ring records live in a file for each window,
   `windows/<name>/pixel-ring-v1`. The frame record names the ring, the
   slot and the slot generation.
9. The application's image channel is admitted as a new role on the
   existing checked path, joined to the verified connection and the
   pinned peer process, with its own grant and limits. A handle on the
   socket inherited at launch is not a credential.
10. An opaque format is in version 1. Session writes the alpha byte
    into its private copy.
11. One ring for a window, replaced only when the image no longer fits,
    with a second only during the change.
12. The carrier for the handle on a host without `SOCK_SEQPACKET` is
    left to t378, and decided before such a host is admitted.
13. The shell moves to memory Session creates after the application
    role has passed.
14. Engine receives a reference to Session's private image, with its
    identity, damage and release. The design of its lifetime rule is
    below.
15. The sealed buffer is dropped from the scored comparison. The pixel
    ring is compared with niri only.
16. **Closing a window.** A client that wants its memory back returns
    the ring before it retires the window. Retire stays as the
    application draft has it: the window's files are stale at once.
    There is no draining phase. Memory left by a window that Session
    closes by policy stays charged. The Mini's Codex found this sound.

### What the guarantees found on 2026-12-26

On Linux 6.18 the grow and shrink seals do not stop a producer from
punching holes in the source. In one run a peer punching holes in a
loop held a mapped pass over 8 MiB to 100 ms on average and 497 ms at
worst, against 7 microseconds idle. The future-write seal refuses the
punch while a writable mapping made before it keeps working. A client
can punch before it reports that it has mapped; the seals then all
read as set while the object has no backing. So Session, after adding
the last seal, allocates the whole object before it maps or reads, and
a failure at any step is a refusal. After that the producer's punch and
its `MADV_REMOVE` are refused and it still writes
(`~/.local/state/sophia-mini-crunch/shared-memory-contract/linux-refill-after-seal.c`).

On macOS 27.2 and PureDarwin 25.5 the Mini's Codex found that a
producer can mark the pages of memory Session created as free. On a
PureDarwin debug kernel, with a forced page-out, the reader then saw
every byte as zero and took 64 minor faults; no fatal fault was seen.
A release macOS kernel refuses the forced page-out but still clears the
dirty flags. Both Darwin hosts fail the second guarantee and offer no
ring until a mechanism is found.

No host has a guarantee qualified: the named tests have not run
anywhere. On Linux the first two were observed in probe runs, the
second in one process only.

## Alternatives

- A positioned read on every host, or as the floor for an unproved one. It is one path and needs no seal. It
  costs Linux about 270 microseconds a frame at 1080p in burst and
  about 400 to 470 at 60 Hz, and on Darwin about 6500 at 60 Hz.
- Let the client allocate and have Session inspect the object. Darwin
  gives no reliable inspection.
- Keep "storage the application cannot change". Only a sealed buffer
  per frame satisfies it, and the shell retired that for its cost.
- Recover from a fault with a signal handler, as libwayland does for
  `wl_shm`. Not examined here; it would be considered only for a host
  with no seal and no fixed-size object.

## Consequences

The ring receiver moves from a positioned read to a mapped copy where a
host has proved the first guarantee, which should lower the shell's
copy cost on Linux as well. The ring contract changes if Session
allocates. The duplicated geometry, records and copy collapse into one
crate. The Darwin branch's storage code is the third copy of the Mach
code and would move behind the same contract before it lands.

Open: the slot limit of 4 MiB holds neither 1080p nor 4K; FreeBSD's
copy speed on real hardware; a run on each of OpenBSD, NetBSD,
DragonFly and Redox to replace the reading above; whether a reader-limited handle is still needed once Session
copies privately.

## Acceptance and connections

Accepted on 2026-12-26 by niltempus's decisions of that day: the
approach, the four statements, the rule for a host that has proved
nothing, and the fifteen items of the walk-through. Still open: the
numbers of the memory totals, now under t379, and the carrier of
item 12, now under t378. The Mini's
Codex reviewed the Darwin statements and the unproved-host rule. Supporting evidence is under `~/.local/state/t331/t379/` and
`~/.local/state/sophia-mini-crunch/`. Related:
[side channels on each host](../investigations/xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md),
[portable interfaces](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md),
[the image channel](../../sophia-image-channel.md) and
[the pixel ring](../../sophia-owned-ring.md). Tasks: t377, t378, t379.

## Replaced pages, decided on 2026-12-26

A Linux client can have the kernel merge its small pages into a huge page
after all seals (`MADV_COLLAPSE`). niltempus chose option A: the kernel
may move unchanged content to other pages, and each source is charged
rounded up to 2 MiB on Linux. The alternative was to keep "cannot replace
backing pages" as it stood, which Linux fails.

This does not qualify Linux. The contract lists what a host must prove
while pages are replaced, and two things stay open: old pages that a pin
keeps alive beside a refill, and slow 4K copies that nobody has explained.

## Limits and accounts, decided on 2026-12-26

niltempus approved each of these three, with the Mini's Codex agreeing.

- **The number of sources.** Two limits, for one application and for all.
  A source counts from before its creation until it is proved free,
  revoked ones included, and reuse does not count again. File handles,
  mappings and queue space have a separate budget from the machine's real
  limits, with room for everything else. A window size whose smallest
  usable window does not fit is not offered. The numbers are policy: 256
  and 1,024 are starting limits for testing only.
- **Who carries the charge of an ended program.** The launch account of
  its entry in Session's policy, and the total for all, from reservation
  on. Closing moves nothing. A program started from a terminal or by
  another program counts against its launcher. One without an established
  launcher uses a small account shared by the user's programs of that
  kind; refusing it was the alternative. Restart, rename or reconnect
  gives no fresh allowance.
- **The totals.** No numbers yet: 512 MiB and 1 GiB stay suggestions until
  the Linux release tests are done. The rules hold now. The full cost is
  reserved before anything is created, with no borrowing and no eviction.
  A refusal changes nothing else. A request may wait until its original
  deadline, and the application learns whether to try again. It never gets
  fewer slots or a smaller size without being told.

Codex's review corrected three things in the text. Private images are
counted by themselves, because a window that grows twice could reach a
fifth. The place for the answer is reserved before a request is accepted,
and all else before creation. Dropping a handle does not end a charge.

## Engine's use of an accepted image, 2026-12-26

**Decided by niltempus:** if the image grant ends after Engine began using
an image but before it was shown, the image may appear and stay. Closing
the window or removing the application still removes it.

**Designed, not decided item by item.** The rest of the rule is a design
under the plan for t443 that niltempus approved the same day. Engine may
read an accepted image while it holds a counted reference to it. It uses
the image or gives it back, once. Session writes to the storage again only
when no reference is left, and a window has at most four outstanding images,
whichever rings they came from. The design, with the alternatives it
rejected, is `~/.local/state/t331/t443/engine-image-lifetime.md`. Its own
bound, two images for each ring, was too small a count and was corrected.

The rule is checked on paper only, and no code or test exists for windows.
It relies on Engine and Session sharing one process in version 1. A separate
Engine first needs its own proof on each host.

## How an application learns its image settings, decided on 2026-12-26

niltempus chose one small read-only file, `pixel-channel-v1`, which an
application reads when it connects, over giving applications the shell's three
files. It shows only the limits of the application's own image grant. The
Mini's Codex agreed, with conditions on reopening, flushing, the time limit of
Hello and delivery after the grant has ended. They are in the contract's
[section on the file](../../sophia-shared-pixel-memory.md#the-settings-file-of-an-application).

## An outdated first answer may be dropped, decided on 2026-12-26

On 2026-12-24 niltempus approved that a frame that answers a Configure is never
skipped. A hidden window that was resized three times could then get no image
space until it was shown. niltempus changed the rule: Session may drop the
first picture for an older Configure once a picture that answers a newer one is
accepted, and only if Engine has not used it. The Mini's Codex agreed. The
[rule](../../sophia-shared-pixel-memory.md#the-first-answer-to-a-configure) says
what does not permit it, and that a wait inside one ring can still block.

## A hidden window may run out of room, agreed on 2026-12-26

A hidden window whose client drew more than once at a size can still get no
memory for its next ring until it is drawn. niltempus agreed, with "yes", to
leave an extra rule for this out of version 1 and to state the
[limit](../../sophia-shared-pixel-memory.md#the-limit-for-a-hidden-window) in
the contract. The Mini's Codex and the lead had recommended it. A rule to drop
any older waiting picture when a resize waits was withdrawn: the places for
records answer `EAGAIN` before it could begin.

## The contract is accepted, 2026-12-26

The [contract](../../sophia-shared-pixel-memory.md) is accepted as version 1,
after three independent reviews and the review of the owner of both SDKs. Their
findings are in the text. The byte contract stays a draft until the SDK pin
move, which niltempus decides separately. No host is qualified, and nothing is
switched on.

What stays open, and who has it:

- t444: the Linux storage and release proofs, and freezing the byte contract.
- t379: the memory totals and source counts for applications, the launch
  accounts and the length of an application's deadlines.
- t377: whether a client can discard pages on FreeBSD.
- t378: how the handle travels on hosts without `SOCK_SEQPACKET`.
- t446: fixed pages and a release proof on macOS and PureDarwin.
- t461: how many sources the shell may have, and its move to this contract.
