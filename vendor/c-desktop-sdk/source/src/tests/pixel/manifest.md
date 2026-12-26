# t444 byte manifest for independent review, draft 3

Reviewed against Sophia a8d5a0365, shared pixel memory draft SHA-256
dbcb221e2b4f9136362241284c3fb10184d167462537acd71744c4085a5eab11,
sections 3–6, 7, 9 and 10. Also native-application-files.md (Records,
Creating and retiring a window, Frames) and sophia-owned-ring-v1.kdl
(Offer and SlotReleased). D3 adds the four
application-only reuse checks agreed in the review of open item 14.
No allocation, production protocol, host qualification or pin change.

## Byte boundary

The caller supplies an expected role (app or shell) and family (control,
source, event, frames, app). Decode exactly one whole record of that family.
Use unsigned little-endian integers, exact lengths and exact discriminants.
Every zero field below and every reserved byte must be verified. '+' means
nonzero, 'pair' means both zero or both nonzero, 'gen' means nonzero even
slot generation. Other generations are nonzero with no parity requirement.
Check before narrowing. Invalid below means shape refusal (EINVAL for a
malformed write). No authority follows from a well-formed record.

The first three families have u32 total length at 0, four ASCII bytes at
4 and u64 words from 8, starting with kind. In the rows below the lists
are in wire order AFTER kind. E is connection epoch+, grant epoch+,
channel generation+. R is ring id+, ring generation+. A ring id in an
app record, including a returned id, must fit u32. Shell ids are u64.
G is slots 2..4, capacity 4..33177600 (shell 4194304), divisible by 4.
F is format 1 BGRA or 2 BGRX. A slot is 0..3.

| Family | Kind | Bytes | Record | Words after kind |
| --- | ---: | ---: | --- | --- |
| control PXC1 | 1 | 96 | RingRequest | E, request+, target, G, F, returned R pair |
| control PXC1 | 2 | 152 | ShellOffer | E, R, offer+, slot, gen, resource+, resource generation+, allocation+, allocation generation+, output+, output generation+, topology generation+, width, height |
| control PXC1 | 3 | 56 | RingMapped | E, R |
| control PXC1 | 4 | 56 | RingReturn | E, R |
| control PXC1 | 5 | 56 | RingDiscard | E, R |
| source PXF1 | 1 | 72 | RingSource | E, R, G |
| event PXE1 | 1 | 120 | RingGranted | E, R, sequence+, request+, G, F, guarantees, 0, reused |
| event PXE1 | 2 | 120 | RingReady | E, R, sequence+, request+, 0, 0, 0, 0, 0, 0 |
| event PXE1 | 3 | 120 | RingRefused | E, R pair, sequence+, request+, 0, 0, 0, 0, reason, 0 |
| event PXE1 | 4 | 120 | SlotReleased | E, R, sequence+, offer+, slot, gen, resource+, resource generation+, release reason, changed |
| event PXE1 | 5 | 120 | RingClosed | E, R, sequence+, 0, 0, 0, 0, 0, reason, 0 |

Target is zero on shell and nonzero on app. Interpret the 16 lowercase
hex digits as one integer, then store it LE. ShellOffer and SlotReleased
are shell only. **Reuse is application only.** On shell refuse a
nonzero returned pair in RingRequest, any RingReturn, reused=1 in
RingGranted and reason 1 in RingClosed. Shell sends RingDiscard.
Width and height each fit a nonzero u32. Guarantees must
be exactly 15 or 31. Reused and changed are each 0 or 1. RingRefused and
RingClosed reasons are 1..5 as listed in section 4. Release reason is
0..65535, required nonzero if changed, following the existing KDL.
RingSource needs one handle on the carrier. There is no handle count in
the bytes. Check custody, count and truncation outside the byte codec.

The other two families are app only. ASCII SAW1 at 0, u16 kind at 4,
zero u16 flags at 6 and nonzero u64 serial at 8. In FrameOffer the
serial is the frame number. Otherwise Session issues it. Fields in the
following rows start at 16. Z(n) is n zero bytes. S is u32 ring id+,
u32 slot, u64 gen. T is u64 frame+, u32 result, u32 cause, u64 time in
microseconds, u64 refresh count.

| Family | Kind | Bytes | Record | Body |
| --- | ---: | ---: | --- | --- |
| frames | 1 | 80 | FrameOffer | u64 Configure+, u32 width+, height+, x, y, damage width, damage height, S, Z(16) |
| frames | 2 | 80 | Outcome | T, Z(32) |
| frames | 3 | 80 | Released | S, Z(48) |
| frames | 4 | 80 | Presented | T, Z(32) |
| app | 3 | 48 | CreateRefused | u64 request+, u32 cause 1..5, Z(20) |

Outcome has result 2 or 4 with cause zero, or result 3 with cause 1..5.
Both counters are always zero. Presented has result 1 with zero cause and
both counters carried as supplied, or result 2 with cause 1..3 and both
counters zero. The app family covers only the changed Refused record.
No generic SAW1 dispatch by kind alone. Outer channel discovery, Hello,
limits, revision and capability negotiation remain separate work.

## Reviewed boundaries pending KDL

1. Apply the absolute role ceiling in G on request, grant and source.
   An individual grant may impose a lower limit. Match actual geometry,
   grant, epoch, window, request, returned memory, sequence and previous
   generation against state only after shape checks. Slot count is a preference on fresh
   requests. Never reduce capacity. Exceeding the grant's per-slot
   byte limit within the role ceiling is a state error (EINVAL). RingRefused's pair
   is absent before grant and present afterwards.
2. Check width and height as individual u32 values at decode. Check their
   product against actual capacity separately at admission (section 6
   steps 2–5). Require non-wrapping in-bounds damage at admission.
   Empty in-bounds damage means no change. First frame after Configure still needs full coverage.
3. Do not impose nonzero on shown counters without a rule for zero time
   or refresh count. Refuse nonzero unused bytes in CreateRefused too.
4. Candidate shell revision 14 and bit 23. The frame transactions spec
   reserves r11 for draw and r12 for W2. Frame transactions use r13.
   Keeping r10 bits 21 and 22 unchanged for the workspace wheel and
   focused label on r14 remains a proposal. Bit 3
   of source_kinds (value 8) and application role code 3 are distinct
   namespaces. No negotiation values are encoded by these 16 records.

## Corpus interface

UTF-8 plain ASCII TSV with a # header. Each record row is name, role,
family, ok or reject, lowercase contiguous hex of the entire record, and
a comma-separated decimal list (a single dash for rejection). Positive
values start with kind. For PXC1, PXF1 and PXE1 the remaining values are
every u64 word after kind in order including zeros. For SAW1 they are
serial then the body fields in order without Z padding. Variable-width
values are represented as unsigned decimals. Decode and compare fields,
then encode the expected values and compare all bytes independently.

Layout TSV columns are name, role, slots, capacity, slot extent and total
source bytes. Invalid geometry has both outputs zero. Admission TSV columns
are name, capacity, width, height, x, y, damage width, damage height,
first-after-Configure (0 or 1), previous generation, offered generation
and expected image bytes (zero means refusal). Capacity is already
validated. All numeric TSV fields are decimal. Previous is the last
offered value, zero for an unused slot. These tests cover neither host proofs nor
state transitions. All drafts remain outside pinned spec until review.
