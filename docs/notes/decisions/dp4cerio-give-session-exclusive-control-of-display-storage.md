---
id: dp4cerio
date: 2026-12-27
kind: adr
status: accepted
tags: [adr, 9p, rendering]
---
# Give Session exclusive control of display storage

## Context

A client can change the pages it draws into. The display must keep
working if that client stops, sends an incomplete frame or exits.
A snapshot protects a finished picture. It still leaves the question
of how Session reads the source while taking that snapshot.

## Decision

Use one 9P pixel standard for shells, desktops and ordinary applications on
every host. Keep control, permissions, configuration, frame metadata and
feedback on authenticated 9P. Keep pixel bytes off 9P.

The client draws in its own storage. Session chooses a bounded region in
an unused private image. A local data channel delivers the requested bytes
there. Only Session's trusted receiver can write that image. The client
gets neither a handle nor a mapping of it. Session publishes an immutable
reference to trusted display readers after checking the entire transfer.
The last reader determines when those bytes can be reused.

Keep all four guarantees. The evidence for each host must cover this
ownership boundary and the path into it. A nonblocking operation alone
proves none of them. A host without the evidence refuses the new path.
Optimize within these rules.

### Userspace intake, 2026-12-30

A trusted, isolated part of Session may read a fixed producer source
during a loan. Copy directly to an inactive Session image, with one
outstanding job. Disable writes before reporting success. Display readers
never map the source. Keep both destinations and the job charged until
a stopped writer is known to have exited. Keep every held image through
its last reader. An uncertain retirement consumes the reservation.

Bound Session's memory and outstanding work before admission. Enforce
a separate launch budget for producer tasks, aliases and operating
system costs. Either side can fail admission. A successful helper wait
proves nothing about the last client alias. A host must supply evidence
for both sides of this boundary. Use the [same 9P pixel file](../../sophia-pixel-pull-v1.md)
for applications and shell components, with the appropriate role
authority at admission and publication.

### Installed native clients, 2026-12-30

The installed shell and native Sophia applications must use the same
9P pixel protocol by default. It is the only native pixel protocol
available to them. Session grants the role-specific file and each
producer requests that protocol directly. Neither side advertises,
negotiates or retries a legacy pixel path. Missing host support,
authority, budget or protocol support ends the attempt with an explicit
refusal. Drawing on a GPU does not grant a separate delivery protocol.

Upgrade Session, the helper, both SDKs and the installed clients as a
single release. Keep the previously installed release available for
operator rollback. Switching releases is an operator action. A failed
client connection cannot select a different release or carrier. Existing
X11 compatibility and role permissions are unchanged.

### Acceptance of the native release, 2026-12-30

The owner retired the revision 10 performance comparison for the
unified 9P path. This supersedes the side-by-side requirement in the
earlier step 7 migration plan for t461 and the speed condition for
t492. It makes no claim about relative speed. Keep the existing
measurements as historical evidence.

Qualify the new path on its own. Require correct pixels, independent
progress, bounded work, safe settlement and recovery under pressure.
Keep the four host guarantees, the SDK checks and the protected login
test. Removing the old ring still requires a replacement for every
supported use and a separate change. The frozen ring contract and its
published records are unchanged.

## Alternatives

Reading client-writable pages for each snapshot still requires evidence
about those pages. Direct composition also lets the producer change an
image after acceptance. A private texture needs proof of when the upload
has stopped reading the source. Keep these comparisons in t466. A list
of reviewed binaries cannot establish the four properties for all clients.

## Consequences

Use the same grant, frame and release rules across roles. Give the
transfer an explicit capability. The existing shared-memory records
describe a handle and mapping. They cannot stand in for this transfer.
Keep their published meanings for old releases and comparison tests.
Exclude them from native negotiation in the replacement release.
Retire the earlier ring implementation through t492.

Prefer direct receipt into the final private allocation, two reusable
destinations, damage tracking and existing frame transactions. Account
for all sender, kernel and receiver work, including any hidden copies.

## Acceptance and connections

On 2026-12-27 niltempus approved this direction and explicitly required
all four guarantees and isolation through ownership. This accepts the
design direction only. The [t533 plan](../plans/xzv9dytc-keep-display-pixels-in-session-owned-storage.md)
sets out the proposed contract change and evidence. The
[current contract](../../sophia-shared-pixel-memory.md) remains in force.
No host, release, publication, installation or live test is approved here.
