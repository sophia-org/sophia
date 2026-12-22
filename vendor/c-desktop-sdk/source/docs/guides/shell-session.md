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
