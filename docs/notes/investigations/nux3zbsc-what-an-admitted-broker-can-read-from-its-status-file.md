---
id: nux3zbsc
date: 2026-12-24
kind: investigation
status: implemented
tags: [investigation, validation, 9p]
---
# What an admitted broker can read from its status file

## Question

Can the metadata broker inspect its connection while responding to a
request, without consuming another event or delaying acknowledgement?

## What the connection exposes

The [broker contract](../../sophia-broker-files.md#status) defines a
read-only snapshot. Each open pins the epoch, negotiated revision and
unacknowledged journal counts. Counts describe the records already
readable on this connection. The caller cannot infer remaining credit
or the request watermark from them.

At Sophia `91793c19c` the extra file needed one more reserved file
identity. Restoring the old reservation made the first staging object
share the identity of `status`. The filesystem test catches that collision.
The service test reads the line through an admitted 9P connection and
checks reopen after acknowledgement, write refusal and closure.

## Two independent clients

Sophia `8eb15b172` pins C `7b8ce6c` and Rust `eef8527`. Status uses
a fourth request slot and a sixth file identifier. On a smaller
connection the client reports insufficient capacity locally. Ordinary
traffic still works with three requests and five identifiers. A caller
must bound its own wait for a status read.

On Crunch on December 24, adapted versions of the upstream broker peers
asked for status after submitting a response. Each required one result
at epoch 7, revision 2 and completed both single-row retirement and
two-row disclosure. Both clients passed both tests in the runtime
`broker_sdk` target. The socket pair supplied protection evidence. The
second test launched a protected process with the real supervisor and
admitted the peer through the broker listener. The owner counted the
effects in a fixture. No installed desktop participated.

Both scripted peers returned `ENOENT` at open in a separate check. Both
clients ended the session. Only that error at walk means the file is
absent on an older implementation. Letting C accept the error at any
stage failed the check. Ignoring the open's 24-byte read limit also
failed. The original Rust session suite passed all 19 tests after the
temporary change to the peer.

The signed bundle on Crunch is
`~/.local/state/t331/t257-broker.jlP9DsBm`, manifest prefix
`016a8a4ac3de`. It contains the peers, checks, logs and upstream pins.
The full workspace check and formatting passed on `bbd9378be` with
896 successful test summaries. The deliberately interrupted WM child
logged a connection reset and the parent verified cleanup. The signed
gate log is in `~/.local/state/t331/t257-broker-gate.DF2sIs4c`, manifest
prefix `cdeec3751ec0`.

The [role survey](../../sophia-9p-control-bus.md#dialect-transport-and-api-identity)
tracks the wider t257 scope. The broker result leaves portal and lock
disclosure and capability discovery open.
