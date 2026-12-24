# Shell sessions

The bounded shell session (`sophia_shell_session.h`) provides atomic local queue
admission, per-record custody tickets, paced retries, object acknowledgement
barriers, sealed-image adapters, and poll integration. Applications still consume events,
fetch announced objects, acknowledge progress, and enforce role deadlines.
The native launcher layer (`sophia_shell_native_session.h`) adds opening,
allocation, candidate, focus and input acknowledgement state. Its unit tests
use a scripted session; Sophia maintains separate production-export harnesses.
Permit deadlines are advisory and cannot guarantee server validity at ingest.

The record-level API and explicit nonblocking connection helper
(`sophia_desktop_connection.h`) are also available. The helper
requires `SOPHIA_SHELL_9P_SOCKET`, refuses the retired `SOPHIA_SHELL_SOCKET`,
authenticates the same-user peer and transfers its fd to the file client.
The caller polls and enforces a connection deadline. See
[the shell API notes](../../src/README-shell.md) for buffer lifetimes and wire behavior.

## Descriptor records

Descriptor codecs and profile selection use the native layouts in
`spec/sophia-shell-files-v1.kdl` and the rules in `spec/sophia-shell-descriptors.md`.
Scripted tests cover readiness and snapshot custody. Sophia's independent C
production-export, descriptor host and protected presentation gates cover this
SDK's descriptor role; see provenance for the candidates and limits.
See [coverage](../coverage.md#parity-gate) for the remaining migration work.

## Terminal-only SFT

Experimental terminal-only SFT uses explicitly required r13 capability bit 19;
no default changes. See [API parity](../parity/api.md#terminal-only-sft-2026-11-06).

## Status

`sophia_ss_request_status` asks the server for its one-line view of this
session: the epoch, the selected capabilities and how many unacknowledged
events it holds readable for this connection. Keep dispatching and call
`sophia_ss_take_status` after each turn; it returns `SOPHIA_9P_AGAIN` until
the read completes. An older server without the file gives `available == 0`.

The counts are occupancy when the server opened the file. They are not
remaining credit and do not say when a stalled reader is closed. Request
again for a fresh count.

The read uses the session's own connection and moves neither the event nor
the acknowledgement cursor. It shares one file reader with image discovery:
a request returns `SOPHIA_9P_BUSY` while a status read is in flight, a result
is untaken, or a discovery pass is running, and discovery waits for a status
read in flight. A result nobody took blocks nothing but the next request.

A malformed line, one that disagrees with the negotiated epoch or
capabilities, or any refusal other than a missing name at walk ends the
session during dispatch, whether or not the result is taken.

There is no deadline, as for an object fetch. A server that never answers
leaves the request in flight. Bound the wait yourself and close the session
if it expires; the journal acknowledgement timer is unrelated and must not be
used for this.
