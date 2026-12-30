# Retained frames for revision 18 shell transfers

This optional conformance profile extends `sophia-shell-transfer-v1.md`
only when both the owner and peer explicitly select retained frames.
The transfer-only profile remains exact. Neither profile has production
host approval.

## Selection

Require exactly revision 18 and `0x08040781`. The welcome selects 18 and
exactly `0x08040783`. This adds FRAME_TRANSACTIONS (bit 18) to the bar
transfer profile. Refuse a mismatch, any extra bit or a missing grant.
Do not inherit frame permissions from a previous connection or from the
ordinary revision 13 launch policy. Keep image discovery, image source
registration, owned-ring offers, drawing, terminal-only and lean mode
unavailable. There is no fallback between these profiles.

## Wire and custody

Keep the ST1 records, stream, authority checks, deadlines and ordinary
shell records unchanged. Add only the existing base frame record layouts
in `sophia-frame-transactions-v1.kdl`, with the restrictions in
`sophia-shell-transfer-frames-v1.kdl`. Use the ordinary transaction file
and Submitted receipts. Use the same events journal, sequence and ACK
as ST1. A codec may use its revision 13 layout selector after verifying
the revision 18 profile. The revision 13 negotiation and its requirement
for bit 15 are unchanged.

Apply the existing frame transaction rules for stream identity, open,
one credit, expiry, close, scene validation, outcomes and predecessor
retirement. Every placement must reference an accepted CPU resource
under the current grant. Bit 0 of FrameCommit flags is forbidden. Refuse
a commit containing an image before taking submission custody. A retained
scene may include a predecessor intent using flag 2. Authorize again at
admission and before publication. Keep every lease through its last use.

ST1R returns the source. A commit uses the retained Session resource.
Keep the previous resource on failure. Only successful transfer of the
Presented outcome commits the predecessor retirement. ResourceReleased
must follow that outcome and the final reader. Closing the frame stream
does not release the current image. Disconnect revokes authority and
leaves outstanding reader charges with their existing owners.

The golden table classifies complete request records from the existing
frame corpus by layout. A row allowed by layout still needs the live
grant, allocation, stream, credit and accepted resources. No new pixel
format or frame record is assigned.
