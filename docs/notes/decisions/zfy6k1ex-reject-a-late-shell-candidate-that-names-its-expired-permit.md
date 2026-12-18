---
id: zfy6k1ex
date: 2026-12-18
kind: adr
status: proposed
tags: [adr, shell, protocol]
---
# Reject a late shell candidate that names its expired permit

## Context

The [pacing contract](../../sophia-shell-files.md#negotiation-and-pacing-outcomes-normative)
revokes a component if a candidate names an expired permit. The client
can receive `Submitted` before Session checks the deadline. It cannot
calculate that deadline from receipt time.

In [two startup replays](../investigations/vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#startup-recovery-december-18),
Session saw the second output's candidate at ages 388 and 384 ms
against a 250 ms limit. Each refusal cost both outputs their panel
connection. In another replay two permits expired together and the
first output's candidate failed first.

## Decision

For the expiry case in t262, propose a new negotiated revision for
demand-paced base, native launcher and persistent catalog candidates.
Existing revisions keep revocation, including demand pacing at
revision 13. Frame streams keep their own credit rules.

Allow one late candidate to receive a rejection when Session can prove
that its permit expired unused. Expiry still ends permission to render.

1. Queue the existing `FramePermit` timeout (state 2, reason 6) on the
   permit transaction. Remember the most recent unused expired permit
   ID per live output, scoped to both grant epochs, output ID and
   output generation. Retain no image, candidate slot or input right.
2. At Begin, preserve the existing framing, role, grant and close checks.
   A current permit follows ordinary admission. For a late match require
   a valid transaction and a fresh candidate generation. Consume the
   saved ID and advance the generation once. Discard the rest of this
   candidate only. Queue one `CandidateOutcome` Rejected (kind 3,
   reason 1 Stale) on its transaction after the timeout. Never prepare
   or present it.
3. Preserve any newer permit, standing demand, other output and prior
   presentation. Keep resource retirement independent. The client can
   request fresh work after settlement and must use a new generation.
4. Replace the saved ID on the next unused expiry for that output.
   Forget it on output invalidation, opening teardown or grant loss.
   Unknown, consumed, cancelled, displaced, repeated and wrong-output
   permits still revoke. A stale cancel is unchanged.

### Bound the reply before granting work

The [candidate store](../../../crates/sophia-runtime/src/shell_content/candidates.rs)
reserves two future replies per issued permit. Today expiry releases
both credits and queues one timeout. Transfer the other credit to the
saved ID. Exchange it for the rejection or release it exactly once
when the ID is replaced or invalidated. Count saved credits and queued
events against the existing control limit.

Bound saved IDs by output capacity. For N outputs, budget at least
2N + 2 control records for this part of the protocol. After ordinary
events drain, N saved IDs and N standing demands can occupy 2N records.
[Granting a demand](../../../crates/sophia-runtime/src/shell_content/candidates/demands.rs)
trades its one credit for a grant event and two reserved replies.
With no pending candidate to replace that takes two more slots.
Two such grants before either event drains need four extra slots.

A [small capacity check](../investigations/vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#response-capacity-december-18)
found a stalled state with two outputs and five records even when the
journal was empty. Six records let a demand advance in that model.
This is a lower bound for granting one demand. The
[transport budget](../../../crates/sophia-runtime/src/shell_transport/control_budget.rs)
also charges other owners, FIFO records, reserved control bytes and
total queued bytes. The [grant path](../../../crates/sophia-runtime/src/shell_transport/content_candidates.rs)
checks two additional slots for a standing demand and three for a
direct permit. When that exact output has a pending candidate, its
terminal reply leaves one credit for reuse. Each check then needs
one fewer slot. A failed check returns `ContentQueueSaturated`.

Protect that minimum throughout admission. Checking the negotiated
limits once cannot guarantee progress. An accepted resource keeps a
credit for release even after the client acknowledges acceptance.
In a [transport check](../investigations/vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#shared-reply-budget-december-18),
62 such credits and one standing demand prevented a grant with an
empty FIFO. Waiting for acknowledgements cannot free those credits.

### Protect progress across outputs

For each proposed role, bound the reply credits it can still owe
when a demand is eligible and all queued replies have drained.
Count outstanding work across output generations, including frames
held by the renderer. The limit of two open candidates counts permits
and assemblies. Pending and submitted frames can outlive those slots.

* Reserve N saved IDs, N standing demands and room for one grant.
  Apply both record and byte limits.
* Charge other work separately. An unprepared submission can still
  need two replies. After Prepared reaches the journal it needs one.
  On [two outputs with one delayed flip](../investigations/vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#retirement-at-capacity-december-18),
  this raises the minimum from six records to seven before counting
  resource releases and other independent obligations.
* Enforce the bound before accepting new work that could keep a
  credit until another frame arrives. Include obligations the grant
  itself may leave behind on the next visit. Never take back a
  promised reply.
* Allow settlement against an existing credit even at capacity.
  A valid retirement can use its reserved release. Wait for the
  last renderer lease and journal transfer before reclaiming backing
  bytes. A refusal needing a new reply still requires its own credit.

The [revised calculation](../investigations/vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#replacement-credit-december-18)
allows six records for a launcher opening and eleven for a stable
two-output bar or dock, before other owners. At 16 outputs the
conservative allowance reaches 65. Do not offer the revision on the
strength of the default 64 records. Require a demonstrated budget
for each role, including output transitions, resource releases and
input obligations. Decline negotiation if it cannot fit. Keep the
current limits on existing revisions.

The [current scheduler](../investigations/vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#permit-progress-under-pressure-december-18)
already protects a ready grant from a new demand and can wait for
earlier frame work or journal handoff. It still reports saturation
when neither can help.

Size the proposed reserve for the largest topology allowed during
the grant. With 16 outputs, 16 saved IDs and 16 demands, at most 30
other credits may remain tied up after settlement if one grant must
fit within 64 records. Include releases owed to older attachments.
Checking only at startup misses growth. A saved ID for an invalidated
output must also stay gone if its unused permit expires later.
Test both cases before admitting this revision. The bound after
settlement does not guarantee progress during overlap.

In the proposed revision, leave the demand pending when transient
pressure prevents a grant. Check capacity before advancing the permit
ID. End the grant loop for that visit and continue servicing candidates,
releases and acknowledgements. Resume after capacity returns.
A full journal must retain ordered replies without reapplying the
candidate. Disconnect ends delivery without transferring any credit
or reply to a successor.

## Alternatives

Keeping revocation avoids extra state but makes a scheduling delay
restart healthy streams on other outputs. A longer lifetime moves
the same race and holds slots longer. Rejecting every unknown ID
would let a peer request replies without reserved capacity.

Sharing one late reply credit across outputs saves space but can
delay a valid candidate behind a second late one. In a
[full journal experiment](../investigations/vup982br-retained-panel-pixels-can-block-fresh-component-admission-after-disconnect.md#one-shared-rejection-december-18),
that delay consumed the third output's entire permit lifetime.
Keep the credit with each saved ID.

## Consequences

A second unused expiry can displace an older late submission on the
same output. Other outputs cannot displace it. SDKs must distinguish
candidate custody from permit timeout and handle both events even
when the submit reply is still outstanding.

## Acceptance and connections

Proposed only. The [role outcomes](../../sophia-shell-files.md#role-family-outcomes-normative)
remain authoritative. No revision number or capability is allocated.

Before adoption, model response capacity, ordering, retry and
disconnect. Test the last valid millisecond and expiry, simultaneous
expiries, a newer live permit, replay, cancellation, output reuse, full
journals and lock or close during recovery. Show that the original
grant can present on both outputs again without restoring stale input.
Keep negative tests on older revisions. Pin the revised specification
and KDL together, verify both wire paths and the C and Rust SDKs
independently, then run the export gates before adopting new pins.
