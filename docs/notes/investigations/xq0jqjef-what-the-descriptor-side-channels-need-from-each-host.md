---
id: xq0jqjef
date: 2026-12-23
kind: investigation
status: investigating
tags: [investigation, portability, freebsd, darwin, redox, isb]
---
# What the descriptor side channels need from each host

## Question

Sophia passes descriptors on Unix `SOCK_SEQPACKET` channels beside 9P and
trusts sealed memory. Which parts of that hold on FreeBSD, PureDarwin and
Redox, and what must each host supply before it can carry images?

## Evidence

- Sophia `51e93c175`: the [image channel](../../sophia-image-channel.md),
  [owned ring](../../sophia-owned-ring.md), [control ring](../../sophia-control-ring.md)
  and [portal handoff](../../portal-handoff-files.md) contracts were read. The
  operator channels in [operator security](../../sophia-operator-security.md)
  were only skimmed.
- FreeBSD 15.2-RELEASE, amd64, in QEMU, on 2026-12-23. Small C probes were run
  and not kept.
- PureDarwin `03eebbd96`: [uipc_proto.c](https://github.com/PureDarwin/PureDarwin/blob/03eebbd9634905d2a15504a6e996118accdc340d/src/Kernel/xnu/bsd/kern/uipc_proto.c),
  [socket.h](https://github.com/PureDarwin/PureDarwin/blob/03eebbd9634905d2a15504a6e996118accdc340d/src/Kernel/xnu/bsd/sys/socket.h) and [fcntl.h](https://github.com/PureDarwin/PureDarwin/blob/03eebbd9634905d2a15504a6e996118accdc340d/src/Kernel/xnu/bsd/sys/fcntl.h) were read.
- Redox relibc `05799d8d7`: [socket.rs](https://gitlab.redox-os.org/redox-os/relibc/-/blob/05799d8d7a27115eacd6d69ade31714cee382d05/src/platform/redox/socket.rs) and
  its socket, `fcntl` and `mman` headers were read.
- Neither PureDarwin nor Redox was run. Every statement about them below is
  from those files only, and a missing name in a header proves little.
- A `cargo check` of the workspace for `x86_64-apple-darwin`, cross-compiled
  from Linux. It is not a PureDarwin build.

## Finding and resolution

Images stay off the 9P stream on every host. The October 18 decision in the
image channel contract already removes byte upload from the target
architecture. A 9P-only image path for new hosts was considered here and
dropped for that reason.

The socket type is the smaller problem. A side channel needs three things from
its host.

### Whole records

The image, ring and portal records are a fixed size. The image Hello is 40
bytes with no descriptor. The others carry exactly one: the portal handoff is
40 bytes, control-ring Offer and Ready are 48, ring registration is 72 and an
image source is 200.
The operator login channels are not covered. They pass several descriptors in
one message, and the t364 owner reports variable-length records there.

A receiver that knows the expected record may not need a length prefix on a
stream socket. That does not settle a stream transport. It would still need
rules for short reads and writes, which descriptors belong to which record and
how many, truncation, end of file, close-on-exec before any inheritance, and
cleanup after a refusal.

| Host | Unix `SOCK_SEQPACKET` | Evidence |
| --- | --- | --- |
| Linux | Yes | In use |
| FreeBSD | Yes, but only a sender's `MSG_EOR` keeps a boundary | Probe on 15.2 |
| PureDarwin | The local domain registers stream and datagram only | Source only |
| Redox | relibc's `socket` accepts stream and datagram only for `AF_UNIX` | Source only |

`MSG_CMSG_CLOEXEC` does not appear in the PureDarwin socket header read. Redox
relibc handles the flag. Whether PureDarwin can set close-on-exec atomically
on a received descriptor stays open.

### Memory the peer cannot change or shrink

Two different guarantees are in use, and a host may offer one without the
other.

A whole-object seal binds every holder. An ISB source needs write, grow,
shrink and seal seals so that nobody, the producer included, can change it.
Linux and FreeBSD both have these. No seal support was found in the
PureDarwin or Redox files read.

A limited reader handle binds only the receiver. The producer ring uses
`F_SEAL_FUTURE_WRITE` so the producer keeps writing while a reader cannot.
FreeBSD lacks that seal. One FreeBSD probe replaced it with Capsicum
descriptor rights: the producer sealed a memfd against growing and shrinking,
kept its writable mapping, limited a duplicate to `CAP_MMAP_R` and
`CAP_FSTAT`, and passed that over `SCM_RIGHTS`. The receiver saw the
producer's writes. Its descriptor was refused a writable mapping, `mprotect`
to writable, `write`, `pwrite`, `ftruncate` and a request for wider rights,
also after `dup`. A control descriptor passed without limits was allowed all
of those except shrinking, which the seal refused. This is one observation.
It needs a test in the tree before anything relies on it, and it is not a
substitute for a whole-object seal.

The owned ring contract already requires other hosts to prove their own
source policy before support is advertised. PureDarwin and Redox have none
yet.

### Knowing the peer

Linux pins the connecting process with `SO_PEERPIDFD`. FreeBSD reports a
peer PID but offers no descriptor for it. The launch channel is an inherited
socket pair, which every host has. The image endpoint is found by path and
checks the peer process, so it needs an answer on each host. None is proposed
here.

## Validation and remaining work

Nothing here is implemented or admitted. The FreeBSD rights probe is one run
with a control case, not a test in the tree.

Candidates:

### t377

**Merged into t256 on 2026-12-27** by decision of niltempus. The description below stays valid.

On 2026-12-23 niltempus deferred promotion until after t364.
Keep this row a candidate pending a separate promotion decision.

FreeBSD side channels. Set `MSG_EOR` on every side-channel sender in the
runtime, Session, portal and CLI crates; the receivers already refuse unmarked
records (t376). Support the producer ring with a rights-limited reader handle,
proved by a test in the tree. Agree the timing of the Session senders with the
t364 integration.

Exit: each side channel carries its records on FreeBSD under the existing
tests, the producer ring's reader cannot write or resize it, and Linux
behavior is unchanged.

### t378

**Merged into t256 on 2026-12-27** by decision of niltempus. The description below stays valid.

PureDarwin and Redox. Find a source policy for shared memory and an answer
for peer identity, with probes on each running system. Decide whether the
side-channel contracts may use a stream socket on hosts without
`SOCK_SEQPACKET`, with the rules listed above; that would change public
contracts and both SDKs. Until a source policy exists, neither host can show
images.

Exit: a written decision for each host, backed by probes run on that host.
No port is admitted by this task.

## Connections

- [Port the socket-peer and 9P adapters to FreeBSD](q7vb2xfp-port-the-socket-peer-and-9p-adapters-to-freebsd.md)
  holds the t376 result this builds on.
- The [portable interface direction](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md)
  is the plan t256 owns. This note supplies evidence for it and admits nothing.
  t256 keeps its scope.

## t424

**Closed on 2026-12-27** at `e24e66331`, by reading. The pinned C SDK includes `fcntl.h` on every host in
`src/image_producer/offers.c` (ec4800f27). No installation on macOS at this pin is recorded here.

On 2026-12-26 the Mini found that installing the C SDK on macOS stops at
`src/image_producer/offers.c:151`. That line calls `fcntl` with
`F_DUPFD_CLOEXEC`, but the file includes `fcntl.h` only under
`__linux__` (lines 4 to 8, read at C SDK `dba275e2a`). Linux builds are
not affected.

Decide whether the DMA-BUF source belongs in a non-Linux build at all,
then either guard the code with the include or include the header
everywhere. It is a change to library source, so it was kept out of the
pin move that carried the shared-memory experiment.

The Mini reports that signed C SDK commit `97ebe1bbe`, on its Darwin line
and not in the pinned candidate, already moves the include. Start from
that hunk.
