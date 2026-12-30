# Documentation

These pages cover the Rust SDK. Many of them describe the C SDK alongside it,
because the two are kept in step and the same text is carried in both
repositories. The contracts themselves are in [`spec/`](../spec/), and
[Pinned contracts](contracts.md) says which file is which.

## Guides

Start with the guide for the role you are writing. Each one says who owns the
connection, how to drive the session from an event loop and what to do after
an error.

| Guide | Covers |
| --- | --- |
| [The generic 9P client](guides/generic-9p.md) | Version negotiation and handing a pipeline to a role client. |
| [Namespace discovery and launch authentication](guides/namespace-and-launch.md) | Finding endpoints and reaching an admitted role root. |
| [Shell connection](guides/shell-connection.md) | Event loop, content reservation, batches, queue limits and the native launcher. |
| [Caller-driven shell startup](guides/shell-startup.md) | Starting a shell session from a connected socket or an admitted root. |
| [Shell record sizing](guides/shell-sizing.md) | Sizing a candidate without allocating. |
| [CPU images and shared buffers](guides/images.md) | Immutable Shared Buffers and the mapped builder. |
| [Worker-owned CPU ring fills](guides/owned-ring-worker.md) | Rendering into ring pixels on a worker thread. |
| [WM protocol and session](guides/wm-session.md) | Startup, events, custody and snapshots. |
| [WM client ownership and errors](guides/wm-client.md) | Ownership and error handling in both SDKs. |
| [Output session](guides/output-session.md) | Startup, proposals and topology. |
| [Output client ownership and recovery](guides/output-client.md) | Ownership and recovery in both SDKs. |
| [Administrative client ownership and recovery](guides/admin-client.md) | Startup, catalogs and command custody. |
| [Broker session](guides/broker-session.md) | Requests, responses and explicit retry. |
| [Host services session](guides/service-session.md) | Providing and reading host facts such as processor and memory use. |
| [Portal trials](guides/portal-trials.md) | Notifications, file and URI handoff, the policy provider and frame buffers. |
| [Native text trial](guides/native-text.md) | The text and input-method client. |
| [Experimental shared memory](../crates/sophia-shared-memory/README.md) | Storage for supervised processes; no role client uses it. |
| [Experimental lock clients](guides/lock-client.md) | The lock provider session against its draft contract. |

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

[Release qualification](release-qualification.md) records the audit of both
SDKs. [Release notes](release-notes.md) lists what changed in each release.
[Platforms](platforms.md) says where the crates are tested.
[Provenance](provenance.md) names the Sophia commit each crate and contract
came from.
