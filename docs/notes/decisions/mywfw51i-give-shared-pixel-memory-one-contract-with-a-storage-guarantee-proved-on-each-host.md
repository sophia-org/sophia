---
id: mywfw51i
date: 2026-12-26
kind: adr
status: proposed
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

### Proposed, not yet decided

- **Session creates the memory.** It makes a fresh object for each
  grant and hands the writable handle to the client. On Darwin this
  gives known backing by construction, and the mapped copy cost
  measured in the trusted fixture was similar whichever side created
  the memory. It gives Session known provenance on every host. Today the
  client allocates, after `RingAdmitted`, so this changes the ring
  contract and both SDKs. Storage is never lent again after a client
  leaves.
- **A host states which guarantees it holds from a short fixed list**,
  and shared code picks the copy path from them: the source cannot
  shrink; a read cannot fault; the reader's handle cannot write. A new
  host fills in the list and passes the tests. It adds no branch
  elsewhere.
- **Proof is a test that runs on the host**, with a control that must
  fail. A written claim or a successful build is not proof. Without a
  pass the ring is off on that host.
- **One implementation serves both ends.** Sophia's receiver and the
  SDK's producer use the same crate for layout, records and the copy.
- **The layout must not assume the slowest path.** Slot layout and
  publication stay fit for a mapped copy.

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

Proposed on 2026-12-26. The approach and the four statements are
niltempus's decisions of that day, as is the rule for a host that has
proved nothing; the items under "Proposed" await theirs. The Mini's
Codex reviewed the Darwin statements and the unproved-host rule. Supporting evidence is under `~/.local/state/t331/t379/` and
`~/.local/state/sophia-mini-crunch/`. Related:
[side channels on each host](../investigations/xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md),
[portable interfaces](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md),
[the image channel](../../sophia-image-channel.md) and
[the pixel ring](../../sophia-owned-ring.md). Tasks: t377, t378, t379.
