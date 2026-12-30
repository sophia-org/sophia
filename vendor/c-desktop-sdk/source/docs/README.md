# Documentation

These pages cover the C SDK. Many of them describe the Rust SDK alongside it,
because the two are kept in step and the same text is carried in both
repositories. The contracts themselves are in [`spec/`](../spec/). The shell
and window manager API notes sit beside the headers in
[src/README-shell.md](../src/README-shell.md) and
[src/README-wm.md](../src/README-wm.md).

## Guides

Start with the guide for the role you are writing. Each one says who owns the
descriptor and storage, how to drive the session from an event loop and what
to do after an error.

| Guide | Covers |
| --- | --- |
| [The generic 9P client](guides/generic-9p.md) | Secret writes, attributes and directory pages. |
| [Namespace discovery and launch authentication](guides/namespace-and-launch.md) | Finding endpoints and reaching an admitted role root. |
| [Shell sessions](guides/shell-session.md) | The shell session, the native launcher layer and the connection helper. |
| [Caller-driven shell startup](guides/shell-startup.md) | Starting a shell session from a connected socket or an admitted root. |
| [Shell record sizing](guides/shell-sizing.md) | Sizing a candidate without allocating. |
| [CPU images and shared buffers](guides/images.md) | Immutable Shared Buffers and the mapped builder. |
| [Direct rendering on a worker](guides/owned-ring-worker.md) | Rendering into ring pixels on a worker thread. |
| [WM codec and session](guides/wm-session.md) | Record codecs, generated rows and the session. |
| [WM client ownership and errors](guides/wm-client.md) | Ownership and error handling in both SDKs. |
| [Output codec and session](guides/output-session.md) | Topology records, proposals and custody. |
| [Output client ownership and recovery](guides/output-client.md) | Ownership and recovery in both SDKs. |
| [Administrative client ownership and recovery](guides/admin-client.md) | Startup, catalogs and command custody. |
| [Broker session](guides/broker-session.md) | Requests, responses and explicit retry. |
| [Host services session](guides/service-session.md) | Providing and reading host facts such as processor and memory use. |
| [Lock provider](guides/lock-provider.md) | The experimental lock codec, client and sealed images. |
| [Experimental lock clients](guides/lock-client.md) | The lock provider session in both SDKs. |
| [Experimental shared memory](shared-memory.md) | Storage for supervised processes; no role client uses it. |

## Parity records

The parity records map each C operation to its Rust counterpart and say which
tests cover both. They are dated logs, newest entry first, and they keep
their history.

| Record | Role |
| --- | --- |
| [API parity](parity/api.md) | Every role; the main record. |
| [Transport and namespace](parity/transport.md) | Generic 9P and namespace discovery. |
| [Launch authentication](parity/launch.md) | Launch channel and provisioning. |
| [WM](parity/wm.md) | Window manager. |
| [Output](parity/output.md) | Output. |
| [Administration](parity/admin.md) | Administration. |
| [Metadata broker](parity/broker.md) | Metadata broker. |
| [Host services](parity/service.md) | Host services. |
| [Portal](parity/portal.md) | Portal recipient and requester. |
| [Lock](parity/lock.md) | Lock provider. |

## Status and history

[Coverage](coverage.md) says what each role must do, what is implemented and
what has been tested. [Release qualification](release-qualification.md)
records the audit of both SDKs. [Release notes](release-notes.md) lists what
changed in each release. [Provenance](provenance.md) names the Sophia
revision behind each imported file and contract copy.
