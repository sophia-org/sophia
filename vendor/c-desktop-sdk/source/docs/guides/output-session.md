# Output codec and session

`sophia_output_files.h` encodes and decodes the output file records in
`spec/sophia-output-files-v1.kdl`. A published Topology is authoritative, so
decoding also applies the snapshot invariants in `spec/sophia-output-files.md`;
proposals decode structurally and reach the server's topology owner for
semantic validation.

`sophia_output_session.h` owns one output attach: bootstrap, negotiation,
submission custody, cumulative acknowledgements and topology fetches. Each
ObjectPublished event is presented only after the SDK has read that exact
object (matching Qid path and epochs) and released its handle, so the ack
that follows consumption never precedes the full read. The next proposal opens
its transaction only after the previous Submitted is acknowledged. EAGAIN
retries identical bytes; other refusals settle the ticket. A negotiation
refusal ends the session after its acknowledgement.
`sophia_desktop_output_environment` requires `SOPHIA_OUTPUT_9P_SOCKET` and
refuses the retired `SOPHIA_OUTPUT_SOCKET`.

Revision 1 does not publish a head's current transform or VRR policy, and a
proposal restates them for every enabled head. Callers must obtain explicit
values rather than defaulting them.
