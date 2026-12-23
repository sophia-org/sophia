---
id: q7vb2xfp
date: 2026-12-23
kind: investigation
status: closed
tags: [investigation, portability, freebsd, 9p]
---
# Port the socket-peer and 9P adapters to FreeBSD

## Question

Can `sophia-9p` and `sophia-linux-peer` build and run on FreeBSD without
weakening what their callers rely on?

## t376

niltempus admitted this work on 2026-12-23. It covers those two crates only.
Session, runtime, factotum and every message sender are out of scope. Planning
for other ports stays with t256.

Exit: both crates pass their tests on FreeBSD, Linux keeps its behavior under
`cargo xtask check`, and each operation FreeBSD cannot guarantee equally
returns `Unsupported`.

## Evidence

- Base: Sophia `51e93c175`.
- FreeBSD: 15.2-RELEASE, amd64, in QEMU. Small C probes supplied the kernel
  behavior below. They were not kept; the tests cover what the code relies on.

## Finding and resolution

FreeBSD has equivalents for peer credentials (`LOCAL_PEERCRED`), close-on-exec
ranges, no-new-privileges, parent-death signals (`procctl`) and sealed
read-only mappings. The peer PID is a number, as it is with `SO_PEERCRED`.
Nothing pins the process.

These return `Unsupported`:

- `socket_peer_pidfd` and `socket_peer_start_time`: FreeBSD offers no descriptor
  for a socket's connector, so a start time could belong to a reused PID.
- `mask_directories_on_exec`: it needs a private mount namespace.
- `ProducerRing`: there is no `F_SEAL_FUTURE_WRITE`, so a reader could map the
  ring writable.

Three kernel differences affect shared code:

- `SOCK_SEQPACKET` merges records sent without `MSG_EOR` and splits long ones
  without `MSG_TRUNC`. The rest stays queued and would read as the next record.
  `receive_rights` and `recv_plain` accept only a read that ends on the marker.
  Otherwise they shut the socket down, including when they also refuse the
  message for its ancillary data or truncation.
- `MSG_PEEK` returns the kernel's internal form of `SCM_RIGHTS`. Its bytes are
  not descriptors and must not be closed.
- Control type `0x04` is `SCM_BINTIME`, not a pidfd.

## Validation and remaining work

- FreeBSD: 185 tests pass and one is ignored. Clippy reports no warnings. Each
  `sophia-linux-peer` test program passed 400 consecutive runs.
- Linux: `cargo xtask check` passed on its third run, with 10,349 tests passed
  and 279 ignored. The first run failed 186 tests, nearly all because the
  worktree's files were group-writable and Session refuses such configuration.
  The second failed one Session test,
  `semantic_rights_never_open_an_input_stream_or_survive_presentation_loss`,
  which read `WouldBlock` where it expects end of file. That test calls none
  of the changed code and passed 25 consecutive runs alone. The source
  was identical across the three runs.
- Not tested: FreeBSD on physical hardware, or any Sophia session on FreeBSD.
- Senders in the runtime, Session, portal and CLI crates do not set `MSG_EOR`.
  Their channels will be refused on FreeBSD until they do. The sender
  work belongs to [t377](xq0jqjef-what-the-descriptor-side-channels-need-from-each-host.md#t377).

## Acceptance on 2026-12-23

Commit `8f0811fd7` landed through `62a11cde4`. The two adapters passed
the FreeBSD VM checks above. On Linux the integrated `cargo xtask check`
passed at `50bb776f4`. This includes the independent test correction
in `5ad5884a3`, which allows two seconds to observe EOF after revocation
while still refusing any data. This closes the two-crate scope. A full
FreeBSD desktop remains untested.

## Connections

- The [portable interface direction](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md)
  records the wider plan that t256 owns.
- The [Plan 9 integration points](../concepts/ernn0bkv-plan-9-integration-points-for-sophia.md)
  name this crate as one of the operating-system adapters.
