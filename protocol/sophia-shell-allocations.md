# Shell extension allocations

Authoritative identifier decision, 2026-10-29, following niltempus's approval to
resolve W2 allocation. This ledger assigns identifiers; it does not declare a
codec, SDK, host policy or release integrated. Existing measured binaries and
vendored snapshots retain their historical contracts and evidence.

## Assignment

| Shell revision | Shell capability bit | Owner | Status |
| --- | --- | --- | --- |
| 10 | 15 (`OWNED_RING`, `0x8000`) | Owned-ring CPU source | Existing mainline contract |
| 11 | 16 (`DRAW`, `0x10000`) | t341 bounded drawing | Adopt the identifier assignment from the unmerged t341 contract; integration remains deferred |
| 12 | 17 (`CONTENT_RETIRE_ON_PRESENT`, `0x20000`) | W2 predecessor retirement on presentation | Allocated here; production integration pending |
| 13 | 18 (`FRAME_TRANSACTIONS`, `0x40000`) | Sophia Frame Transactions (SFT), native CPU profile | Allocated for default-off integration; codecs, owner/producer integration and qualification pending |
| 13 | 19 (`FRAME_TERMINAL_ONLY`, `0x80000`) | Terminal-only SFT notices; requires bit 18 | Allocated explicit owner/peer opt-in; qualification pending |
| 13 | 20 (`FRAME_LEAN`, `0x100000`) | Lean SFT commits: header-word ACK, no Submitted; requires bits 18 and 19 | Allocated explicit owner/peer opt-in; qualification pending |
| 10, 14 | 21 (`WORKSPACE_WHEEL`, `0x200000`) | t040 workspace wheel steps | Allocated for an explicitly enabled bar with bits 7, 8, 9 and 10; default off |
| 10, 14 | 22 (`FOCUSED_LABEL`, `0x400000`) | t043 per-output focused label | Allocated for an explicitly enabled bar with bits 7 and 9; default off |
| 14 | 23 (`0x800000`; its constant is named with the codec) | [Shared pixel memory contract](../docs/sophia-shared-pixel-memory.md), version 1 | Reserved, 2026-12-26. Its byte contract is frozen. Not enabled: no host offers it |
| 15–17 | 24–26 | Earlier experiments and the GPU sheet | Keep these identifiers separate from Session transfers |
| 18 | 27 (`SESSION_TRANSFER`, `0x08000000`) | [Session-owned shell transfers](../docs/sophia-shell-transfer-v1.md) | Exact bar profile, default off. No qualified host |
| 18 | 18 with 27 | [Retained frame transactions](../docs/sophia-shell-transfer-frames-v1.md) | Separate exact test profile. No embedded image or owned ring |
| 19 | 28 (`0x10000000`) | [Shell pixel intake](../docs/sophia-shell-pull-v1.md) | Four exact profiles. Only the two retained bar profiles also use bit 18 |
| 19 | 29 (`0x20000000`) | Retained bar with one optional popout | Requires bits 18 and 28 in the exact paired bar profile |
| 20 | 30 (`TARGET_POINTER`, `0x40000000`) | [Target-based pointer input](../docs/notes/decisions/s41omo34-tell-a-component-about-the-pointer-by-target-not-by-position.md) (t535) | Reserved for the revision 20 bar |
| 20 | 31 (`CONTENT_OVERLAY`, `0x80000000`) | [Input-transparent overlay](../docs/notes/decisions/k3v8qd2m-admit-an-input-transparent-overlay-and-raise-two-component-content-limits.md) (t537 stage 1) | Reserved for the revision 20 bar with surface role 4 |
| 21 | 32 (`NAMED_OPENINGS`, `0x100000000`) | [Named openings](../docs/notes/decisions/ei8cndcv-let-a-key-or-a-granted-caller-ask-a-component-for-a-named-opening.md) (t540) | Reserved for the revision 21 draft |
| 21 | 33 (`POPOUT_KEYS`, `0x200000000`) | [Keys in a popout](../docs/notes/decisions/207bij6b-let-a-popout-hold-the-keys-while-the-user-types-in-it.md) (t536) | Reserved for a presented bar popout |
| 22 | 34 (`MULTI_OUTPUT_BAR`, `0x400000000`) | [One bar connection for every logical output](../docs/notes/decisions/xy78yqjg-let-one-bar-connection-serve-every-output.md) (t543) | Reserved for the revision 22 draft |

Revision 11 / bit 16 remains owned by draw even while t341 is deferred. Its
DrawSettled event kind 54 also remains assigned to draw. Deferral does not make
these identifiers available for reuse. This adopts the branch's assignment;
it does not assert that mainline already implements that branch's protocol.

The parked overview proposal has **no allocation**. The older “currently
r11/bit 16” and t341's “next available candidate is r12/bit17” text are superseded
by this ledger. Revival requires a fresh later allocation. The earlier W3
standing-credit proposal has no independent allocation. The SFT amendment below
assigns r13/bit 18 to the complete frame protocol, not the parked W3 wire sketch.
Capability masks are scoped to their protocol: WM/policy bit 17 for output launch
context is unrelated to shell bit 17 and is not a collision.

## W2 wire assignment

W2 uses the existing whole `Candidate` submission, kind 262. It assigns bit 0 of
the candidate body's u16 at offset 78 (the earlier candidate grammar's reserved word) to “retire intent
present”. With permission, that flag appends exactly three little-endian u64s
**after all surface, placement and target rows**: retire transaction, resource
id, resource generation. All three are nonzero. There is at most one intent.
Unknown flag bits, truncation, trailing bytes and a flagged record without the
explicit grant are refused. Flag zero preserves the old bytes and admits no
trailer. The existing complete-record size cap includes the 24-byte trailer.
The neutral codec omits the outer transaction word; its offsets must not be
confused with the complete file body above.

No new event kind, release reason, file name, image source kind or envelope
version is assigned to W2. CandidateOutcome remains kind 35; ResourceReleased
remains kind 34 and retains its grant/resource/transaction identity and last-lease
release obligation. DrawSettled kind 54 is not used for W2. Shell envelope
`api_version` remains 1. The lifetime/admission contract and shared golden corpus
must accompany production integration; this ledger alone is not that proof.

## Negotiation and exact mappings

The wire grammar is cumulative. A revision never grants a capability. Every
capability use requires an explicit grant and existing role/admission authority.
A required capability cannot disappear: choose a compatible supported revision
inside the client's range, or refuse. An unavailable combination must be refused,
not made available merely because its grammar is known.

These are explicit target rows for integration, not a `>=` rule:

| Selected shell revision | Owned-ring image mapping when bit 15 is granted | Draw vocabulary when bit 16 is granted | W2 intent when bit 17 is granted |
| --- | --- | --- | --- |
| 10 | Image revision 10, source kind 4, existing D4 layouts | Not available | Not available |
| 11 | Image revision 10, source kind 4, existing D4 layouts | t341 draw-v1 and DrawSettled 54 | Not available |
| 12 | Image revision 10, source kind 4, existing D4 layouts | Same t341 draw vocabulary; optional explicit grant | Candidate flag/trailer above |
| 13 | Image revision 10, source kind 4, existing D4 layouts | Existing r11 assignment; optional explicit grant | Existing r12 assignment; optional explicit grant, separate from SFT's own predecessor field |
| 14 | No mapping. Its pixel ring is that of the shared pixel memory contract, source kind 8, when bit 23 is granted | No mapping established | No mapping established |
| 18 | No mapping. Session requests bytes into its own storage | Unavailable | Unavailable |
| 19 | No mapping. Use the [exact pull profiles](sophia-shell-pull-v1.kdl) | Unavailable | Unavailable |
| 20 | No mapping. Reserved for the [retained pull bar](#retained-pull-bar-2026-12-30) | Unavailable | Unavailable |
| Unallocated later revision | No mapping established | No mapping established | No mapping established |

No bit 15 means no owned-ring source, including on a draw-only connection.
Bit 17 does not imply bit 15 or bit 16; the initially qualified W2 host profile
still requires the bar's content grant and owned-ring capability separately.
The first production W2 profile must refuse bit 17 without bit 15 until a W2
lifecycle without owned-ring is separately qualified.
Other W2 roles, sources or draw+W2 combinations require their own admission and
lifecycle qualification before being offered. Implementations may refuse those
combinations meanwhile. A W2-only r12 grant does not disclose draw-v1 or accept
DrawSettled. r12 grammar must not erase the r11 draw vocabulary when draw is
explicitly supported and granted.

Image mapping, shell envelope framing and record availability are separate.
Do not generalize image/header checks to `>= 10`, treat selected shell revision
as image revision, or widen unrelated r9 ImageBegin/ResourceStatus/Submitted
rules by raising a decoder's maximum. Each codec/record family needs an exact
revision-and-grant table with refusal cases. Retired sealed ingress stays retired;
DMA retains its independent grant, availability and synchronization contract.

## Evidence and integration gates

The measured W2 SDK `1951d597` and host `a6f16af50` are experimental predecessors,
not a conforming cumulative r12 implementation. Their image helper excludes r11,
the low-level intent helper accepts `>= 12`, and live negotiation chooses exactly
r10 or r12 and refuses bit 16 as unknown. Preserve those trees, releases and packages. Do not
rename their measurements as production-r12 qualification after this assignment.

The inspected t341 heads were Sophia `06ffcd007` (qualification) and `c3c591591`
(vello-draw), with Rust SDK `7b62524` and C SDK `2c4d1bc`. These local branches
remain unmerged; their old informal overview pointers must be replaced when
forward-integrated. No branch's stale “next available” prose overrides this ledger.

Remaining production work, in order:

1. Use fresh integration branches; forward-integrate the current SDK baselines
   and reconcile t341/W2 using the explicit rows above. Keep measured branches
   untouched. An implementation need not enable an unavailable combination.
2. Complete the authoritative KDL/prose lifecycle amendment, C/Rust APIs and
   byte-identical golden cases together. Replace stale overview pointers with
   “fresh later allocation”, including current master
   `docs/sophia-shell-files.md:1219` and t341
   `docs/sophia-shell-files.md:1333` at the inspected revisions. Test r10/r11/r12,
   required/granted masks, unknown
   revisions/flags, both handshakes, draw coexistence/refusal, image mappings,
   release ordering, cancellation, revocation and replacement grants.
3. Publish signed, reviewed SDK commits to the intended upstream so both pins
   are reachable, then vendor through the existing xtasks and run both contract
   checks and independent-client tests. Publication is a separate action.
4. Review host integration and qualification before any release/default change.
   Allocation alone changes no feature flag, owner permission or desktop profile.

This ledger is separate from the SDK-mirrored byte contracts so the allocation
can be settled without editing immutable vendor archives or making their current
contract checks inconsistent. During coordinated SDK integration, carry this
assignment into the authoritative byte contracts and their checked SDK copies.

## SFT assignment, November 4

The approved native frame architecture owns r13 / bit 18. Its exact initial
grammar is [sophia-frame-transactions-v1.kdl](sophia-frame-transactions-v1.kdl),
with lifecycle/admission rules in [the SFT wire contract](../docs/sophia-frame-transactions-wire.md).
Candidate kinds 279/280/281 are FrameStreamOpen, FrameStreamClose and FrameCommit;
event kinds 55/56/57/58 are FrameStreamOpened, FrameStreamClosed, FrameRefused and
FrameOutcome. DrawSettled 54 is untouched. Shell envelope api_version remains 1;
there is no new transport or source kind.

Revision 13 SFT requires explicit bit 18 and owned-ring bit 15 with the existing content-role
authority, selecting exactly r13. It grants neither draw nor W2. Its integrated
predecessor intent reuses W2 ownership semantics, but does not authorize a W2
trailer on ordinary Candidate. An unsupported combination refuses. Neither
knowing r13 grammar nor accepting a required range authorizes silently dropping
a required capability. First integration remains default-off; this assignment
alone changes no offered revision, client default, SDK pin or launch profile.

The [CPU critical path](../docs/notes/plans/4rifczhw-reduce-continuous-frame-cpu-without-weakening-custody.md)
tracks implementation order. The frozen W2 note is
`cpu/w2-prototype:docs/notes/investigations/qyktai1j-w2-retire-the-predecessor-on-presentation.md`;
its historic “not an allocation” labels remain correct for those experiments.

## Terminal-only SFT capability, November 6

Shell capability bit 19 (`FRAME_TERMINAL_ONLY`, `0x80000`) is allocated as an
additive, explicitly required option at exactly r13. It requires bit 18 and
all existing SFT prerequisites; it is not a new revision or record layout.
The owner must separately permit this option for this authenticated SFT handshake. A request
without bit 19 retains Prepared notices. A host without this option refuses
the required bit, rather than accepting it and silently keeping or removing
notices. An unsolicited bit 19 grant is invalid.

Only the informational Prepared FrameOutcome is omitted. Internal preparation,
its deadline, native completion, terminal credit and independent source and
predecessor releases are unchanged. Admission initially reserves the same two
candidate response records. Preparation consumes its obligation without a
queued record or frame-credit return. See the terminal-only section of the
SFT wire contract. Allocation does not enable SFT by default or qualify CPU
savings, latency or installed-desktop behavior.

## Lean SFT capability, November 7

Shell capability bit 20 (`FRAME_LEAN`, `0x100000`) is allocated as an
additive, explicitly required option at exactly r13. It requires bits 18 and
19 and all existing SFT prerequisites; it is not a new revision or record
layout. The owner must separately permit it. A host without the option
refuses the required bit. An unsolicited bit 20 grant is invalid.

Only complete FrameCommit writes to `frame-submit` change: the header
sequence word carries the cumulative journal acknowledgement and the host
publishes no Submitted record, the exact-count Rwrite being acceptance; the
reusable writer is recycled at admission. Open, Close and paired submissions
are unchanged. See the lean section of the SFT wire contract. Allocation does
not enable SFT by default or qualify CPU savings.

## Bar extensions, 2026-12-24

Bits 21 and 22 are independent assignments for the bar at revision 10, and
since 2026-12-26 at [revision 14](#shared-pixel-memory-2026-12-26).
Neither applies to other roles or to any other revision, including 13.
Each requires a separate operator setting on that component. An existing
content or input grant enables neither. Only negotiation grants
a requested capability.

Shell file **object kind 8** is allocated to `FocusedLabels` under bit 22.
The first delivery is limited to application classes. It conveys no
window identity, title or action. Bit 21 reserves no WM identifier and
does not authorize an arbitrary indicator action.

Shell event **kind 59** is allocated to `WheelSteps` and submission
**kind 282** to `IndicatorStep`, both under bit 21. The answer to a step
reuses `IndicatorActivationOutcome`, kind 45.

These assignments do not enable either extension. Keep the server,
both SDKs, the schema and the fixtures in step when adding support.
The existing `ObjectPublished` schema lists 1 through 4. The pinned
codecs also accept descriptor kinds 5 through 7. Cover that discrepancy
when adding kind 8, including refusal of unsupported roles and grants.

## Shared pixel memory, 2026-12-26

niltempus approved these reservations on 2026-12-26. Nothing is switched on.

Shell revision 14 and shell capability bit 23 are reserved for the [shared
pixel memory contract](../docs/sophia-shared-pixel-memory.md). Bit 23 selects
exactly revision 14. Neither implies the other: a client asks for both, and
only negotiation grants the bit. Its records, file and source kind are in the
[byte contract](sophia-shared-pixel-memory-v1.kdl), which is frozen.

Bits 21 and 22 may also be used at revision 14, for the bar only, with the same
meaning, records and conditions as at revision 10. Revision 14 excludes bits 18, 19
and 20 and has no frame transactions. Bits 15, 16
and 17 have no assignment at revision 14.

A server that does not offer revision 14 refuses a client that requires it. A
required bit 23 at another revision is refused, and so is a required bit at
revision 14 that this ledger does not assign there. An unsolicited grant of bit
23 is invalid.

## Retained pull bar, 2026-12-30

Revision 20 reserves one profile for a bar with one optional popout on one
output. It uses the revision 19 paired bar as its base. All revision 19
profiles keep their masks, layouts and limits. The launcher stays on its
own profile. These reservations do not enable a revision 20 host or client.

Both ends of the revision range must be 20. The client chooses either,
both or neither of bits 30 and 31. Let `E` be the union of the chosen bits
in the existing unsigned 64-bit mask. The request must equal
`0x30040781 | E` and the reply must equal `0x30040783 | E`. Bit 1 is the
work area reservation in the reply. There is no second mask.

| Requested extensions | Required | Welcome |
| --- | --- | --- |
| None | `0x30040781` | `0x30040783` |
| Pointer | `0x70040781` | `0x70040783` |
| Overlay | `0xb0040781` | `0xb0040783` |
| Pointer and overlay | `0xf0040781` | `0xf0040783` |

An extension is optional to request. Once requested, it is required.
Refuse a missing base bit, any other bit or an unsupported combination.
The client refuses a different revision or any mismatch in the reply.
Neither peer may silently drop an extension or fall back to revision 19.

Selection establishes which records the peers understand. Session grants
hover, press and drag separately, each subject to content input. Wheel
steps require press. Overlay permission is independent of all three.
All four permissions default to denied. A selected extension can have no
permissions. Every revision 20 selection understands the higher ceilings
of 2048 pixels per popout axis and 128 targets per scene. Session still
sets the actual limits within its byte, coverage and residency budgets.

Reserve allocation and surface role 4 for an overlay under bit 31.
Roles 1, 2 and 3 retain their panel, popout and native meanings. An overlay
takes no input or work area and requires a live grant. The profile keeps
the existing image, frame and envelope revisions.

### Pointer records

Reserve these shell file identifiers for revision 20 with
`TARGET_POINTER`. Each record still requires the relevant grant and
target flags.

| Direction | Kind | Record |
| --- | --- | --- |
| Event | 60 | `PointerHover` |
| Event | 61 | `PointerPress` |
| Event | 62 | `PointerPressEnd` |
| Event | 63 | `PointerDrag` |
| Event | 64 | `PointerSteps` |
| Candidate | 283 | `PointerAck` |

Within the existing `Action` event (37), reserve `Action.kind` 4 for
secondary activation under the press grant. Its reply remains `ActionAck`
(265). The panel's `ContentTarget.action_kind` stays 1. Without the new
extension, the reserved records and action value are invalid.

Keep the earlier assignments of `DrawSettled` (54), `WheelSteps` (59)
and `IndicatorStep` (282). The target step event has its own identifier
and gives no authority to activate a window manager indicator.

## Named openings and popout keys, 2026-12-31

Reserve revision 21 for the joint draft. Revision 20 keeps its exact
selection rules. No revision 21 record or capability is valid at revision 20.
Keep the existing unsigned 64-bit mask throughout negotiation.

For the retained bar, both ends of the range are 21. Let `E` be the union
of the requested extensions from bits 30 through 33. Require exactly
`0x30040781 | E` and welcome exactly `0x30040783 | E`. As in revision 20,
an unsupported selection fails as a whole. The bar mask assigns no profile
to another role.

| Extension | Direction | Kind | Record |
| --- | --- | --- | --- |
| `NAMED_OPENINGS` | Candidate | 284 | `NamedOpenings` |
| `POPOUT_KEYS` | Event | 65 | `KeyLeaseBegin` |
| `POPOUT_KEYS` | Event | 66 | `KeyLeaseInput` |
| `POPOUT_KEYS` | Event | 67 | `KeyLeaseEnd` |
| `POPOUT_KEYS` | Candidate | 285 | `KeyLeaseAck` |

Reserve `Action.kind` 5 for an opening under bit 32. Keep event 37 and
`ActionAck` 265. Reserve bit 6 in the target word at offset 44 for
`TAKES_KEYS` under bit 33, independently of the six pointer flags.

An opening alone cannot grant keys. A click can start a lease without
named openings. Starting one from a key-requested opening requires both
extensions and Session's one-use association with the opening event.
A control caller cannot create that association. The key grant defaults
to denied. The launcher keeps its own records.

These identifiers reserve space for the draft. The administrative catalog
has its own version and limits. Its existing grammar stays unchanged.

## One bar connection for several outputs, 2026-12-31

Reserve revision 22 and bit 34 for the retained bar under the explicit
multi-output launch selection. Both ends of the revision range are 22.
Bit 34 is required even when only one output is attached. Let `E` be
any subset of bits 30 through 33, as in revision 21. The required mask
is exactly `0x430040781 | E` and the welcome mask is exactly
`0x430040783 | E`. With all four extensions these are `0x7f0040781`
and `0x7f0040783`. Both masks remain unsigned 64-bit values.

Session selects the source set from the trusted profile before launch.
The offer must match that selection. Neither peer may drop a required
bit or retry with the other launch selection. The bit gives no grant and
promises no particular number of funded outputs. Earlier revisions and
the launcher keep their existing selections.

Reserve object kind 9 for `OutputBindings` under revision 22 and bit 34.
The existing `ObjectPublished` event (19) may name kind 9 only in that
profile. Earlier revisions keep their existing checks. Reserve the read-only
root name `output-bindings` for that profile after negotiation. It follows
the pinning rules for `outputs`. The envelope version stays unchanged. The draft layout and cases are in
[revision 22](../docs/sophia-shell-r22.md#the-bindings-object).
