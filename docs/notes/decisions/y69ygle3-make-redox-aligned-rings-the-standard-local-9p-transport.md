---
id: y69ygle3
date: 2026-12-16
kind: adr
status: accepted
tags: [adr, architecture, 9p]
---
# Make Redox-aligned rings the standard local 9P transport

## Context

The [panel decision](nimr6g0p-negotiate-the-linux-panel-control-ring-over-the-authenticated-descriptor-channel.md)
proved a way to move an existing 9P connection onto mapped queues.
Its [v1 handshake](../../sophia-control-ring.md) binds an owned pixel ring
and an authenticated image channel. An inspection tool has neither. A new
role should be able to use a fast local transport without receiving image
authority or maintaining its own queue implementation.

Redox keeps developing user-space queues, waiting and bulk storage. A
one-time copy makes Sophia responsible for rediscovering each subsequent
fix. We want a small, reviewable boundary through which a change can reach
all eligible roles, together with a way to test that change against Sophia's
own invariants.

## Decision

Make a pair of bounded, Redox-aligned shared queues the standard transport
for qualified local native 9P connections. The SDK negotiates it automatically.
Applications use ordinary file operations. Each admitted connection owns
its own pair. A common implementation across exports never pools trust,
memory or queue credit across clients.

The public protocol remains 9P2000.L. Keep [one 9P core and separate exports](zsx0tk4k-serve-every-public-role-from-one-9p-core-with-namespaces-as-composed-trees-and-portals-as-binds.md).
Keep a socket for setup, liveness and compatibility. Existing socket clients
remain first-class peers. Remote access would require its own admission and
transport review. This decision enables no listener.

### Target block diagram

```text
    WM          Shell          Observer          Portal       Future 9P apps
     |            |               |                |                |
     +------------+---------------+----------------+----------------+
                                  |
                    Native Rust or independent C SDK
                                  |
                Local socket, authentication and attach
                 Session checks role, grant and budget
                                  |
                  +---------------+--------------+
                  |                              |
        Eligible negotiated peer         Compatible socket peer
        +-----------------------+         +--------------------+
        | requests  client -> S |         | ordinary 9P stream |
        | replies   client <- S |         +--------------------+
        | conditional wakeups   |                    |
        +-----------------------+                    |
                  +----------------+-----------------+
                                   |
                    Same connection in sophia-9p
                Private decoding, tags, fids, pending I/O
                                   |
              Separate role exports and delivery checks
                                   |
                        Visual operations only
                                   v
    Authorized image buffers -> Session validation <- X11 authority
                                   |
                      Protocol-neutral transactions
                                   v
             Engine owns input, scene, commits and scanout
```

Here S is the Session endpoint. The upper branches are alternatives for a
single connection. An observer can read a snapshot without submitting a
visual operation. A shell can reference separately admitted immutable
pixels. The queue carries control bytes and completion records. Neither
the WM nor an observer acquires image handles by negotiating it. The
future 9P application authority has a separate admission milestone.

### What is shared

| Owner | Responsibility |
| --- | --- |
| Redox reference and reusable primitives | Bounded single-producer, single-consumer queues, cache-separated cursors, wrap and distance checks, waiter registration and notification |
| Sophia transport | Peer validation, fragment framing, credit, dispatch fairness, ordered switch, close and rollback rules, common test vectors |
| Host adapter | Mapping rights, descriptor transfer, memory accounting, wake hints and hangup observation |
| SDKs | One transport per language across roles, automatic negotiation, event-loop integration and the same observable errors. C remains usable without Rust |
| Session and exports | Authentication, namespace, current permissions, role limits, revocation and checks through delivery |
| Engine | Input, accepted pixels, atomic presentation and release after the last lease |

Linux goes first. The current panel uses sealed mappings and socket hints.
A BSD port must prove the corresponding protections on that host. On
Redox evaluate its native queues and wait primitives behind the same
contract. [Portability](../concepts/fp9o6pdb-portable-plan-9-interfaces-with-native-frame-mechanisms.md)
does not require identical native layouts. Unqualified hosts keep their
existing transport. A general shared buffer pool remains separate under
t348. A queue entry never extends the life of a pixel lease by itself.

### Connection lifecycle

1. Establish the ordinary connection and prove the role. Provisioning and
   authentication can finish entirely on sockets. Establish a live grant
   before disclosing an upgrade. Possession of a descriptor, name or
   generation alone confers no authority.
2. Negotiate a distinct, versioned capability for a role-independent
   transport. Use a separately authenticated descriptor channel. Bind the
   offer to the exact connection, role grant, channel generation and
   negotiated version. Charge both mappings and all pending setup state
   before accepting them. Check sender, rights, size, seals and deadline.
   Preserve panel v1 byte for byte. Never send zero or invented image IDs.
3. Pause new writes at an ordered barrier, drain prior replies through
   their guards, and acknowledge the switch on the new path. Preserve
   fids, tags, outstanding reads, flush ordering, journal credit and
   deadlines. Each byte has one transport owner. No automatic replay.
4. Each endpoint writes only its own mapping and reads the peer's mapping
   read-only. Bound cursor distance and fragment length. Copy untrusted
   words atomically to private storage and validate the resulting message
   before interpretation. Fragments may split a message or carry parts of
   several. The negotiated 9P message limit still applies.
5. Process bounded batches of ready work. Arm interest and recheck before
   sleeping. Signal a waiting peer on data or returned credit. Never
   hold a lock needed by the consumer while waiting for space. A full
   peer cannot monopolize Session. Preserve caller-fresh custody checks
   wherever the role requires them.
6. A clean refusal before commitment can continue on the socket. Invalid
   identity, lost authority, malformed state, ambiguous cutover or a
   transport fault after commitment ends the affected connection. Stop
   delivery, settle or cancel pending work, disarm waiters and reclaim
   charges exactly once. Reconnect with fresh authority. Do not retry a
   possibly executed write. Revocation cannot retract already visible bytes.

## Upstream relationship

Prefer the smallest compatible, pinned upstream component. Keep host
mechanisms and Sophia's trust checks outside it. The [source and compile
review](../investigations/sy7lhvb8-which-redox-ring-and-orbital-patterns-can-reduce-sophia-frame-overhead-safely.md#stable-rust-and-ownership-probe-december-16)
found that the current crate cannot directly implement the panel ABI.
Keep the qualified implementation as the control and working path while
testing reuse. The following is the recommended integration policy. The
exact dependency and wire format await [qualification](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t349).

- Try a stable-compatible upstream core with a narrow adapter. Seek
  upstreamable changes for general capabilities such as optional compiler
  hints or separate cursor storage. Keep policy out of the queue library.
- If a small change is essential, evaluate a temporary downstream patch
  series against an exact upstream revision. Keep the base unmodified,
  retain the MIT notice and record each patch's purpose, test, upstream
  status and removal condition. A source snapshot follows the same rules.
- If compatibility requires rewriting the memory model, retain Sophia's
  implementation and share algorithms, failure cases and conformance
  vectors. Reconsider direct reuse on the next relevant change. Keep
  one production implementation per language, including an independent C
  implementation. A Rust FFI dependency would break the standalone C SDK.
- Review upstream releases and relevant fixes before each transport
  release, and promptly when a correctness issue is identified. Compare
  pinned and candidate revisions, including callers that exercise full
  queues, cancellation and failure cleanup. Record each applicable change
  as imported, adapted, already covered or deferred with a reason. Test
  both languages and retain the last qualified pin for rollback. Never
  build from a moving branch or pull code during Session startup.

For each review retain the following record with the transport evidence.

| Field | What the maintainer records |
| --- | --- |
| Inputs | Upstream URL and old/new commit IDs, source hashes, lockfile, license and supported toolchains |
| Changes | Queue and caller diffs, affected hosts, behavior visible to C and Rust, local patch list and conflicts |
| Disposition | Reason per change, upstream issue or patch if available, new regression vector, remaining local differences |
| Adoption | Peer and host revisions, compatibility matrix, CPU and latency evidence, previous working pins and rollback result |

A dependency update follows the same process as a local transport edit.
Review memory ordering and layout changes before running compatibility
tests. Changes that alter observable wire behavior need explicit version
negotiation. If upstream carries an equivalent fix, retire the local patch
and run its regression case against the unmodified pin. Keep upstream
submissions separate from the local change and obtain approval before
publishing them.

## Alternatives

An unconditional import couples stable builds to Redox's toolchain and
queue layout. A permanent fork makes every upstream change a private
maintenance decision. Per-role queues multiply lifecycle and SDK work.
A socket-only policy would discard the qualified panel design. Mandatory
shared memory would exclude conventional clients and hosts lacking the
necessary protections.

## Consequences

Fixes have one review point per language. Setup, mappings and wake state
cost memory and CPU even for idle connections. Measure short-lived and
idle peers alongside continuous producers. Enable each supported pairing
only after demonstrating safe progress, bounded cost and compatibility.
The [release plan](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md) preserves the
existing performance floor and separates implementation from rollout.

## Acceptance and connections

On December 16, 2026 niltempus approved the local default, shared
architecture and ongoing Redox alignment. This extends the first-release
scope of the panel decision. Its v1 contract remains in force. No new
opcode, dependency, default switch or application frontend ships from
this decision. See the [public interface](../../sophia-9p-control-bus.md)
and [authority boundaries](../../architecture.md).

### December 18 rollout decision

On December 18, 2026 niltempus directed automatic selection for
eligible local connections despite the unmet panel CPU bounds.
Redox continues to invest in rings and the shared buffers behind
them. Keeping one queue implementation aligned with that work lets
Sophia evaluate future improvements once for all eligible roles.
The decision supersedes the rollout hold for the independently granted
inspection role. It leaves the [registered comparison](../plans/jfmho1h0-qualify-one-shared-ring-transport-for-native-9p-roles.md#t351)
and every result intact. The change carries no performance claim.

The first default is the [inspection snapshot opener](../../namespace-client-guide.md#automatic-inspection-transport)
on 64-bit Linux. Both SDKs select the transport after authentication.
The socket remains available to older clients, provides setup and
liveness, and carries traffic after a clean refusal. An ambiguous
switch closes the connection. Panel v1 stays separate. Additional
roles still need their own admission, custody and progress checks.
