# Sophia desktop SDK for Rust

Rust clients for the [Sophia](https://github.com/sophia-org/sophia) desktop.
A window manager, shell, output tool or lock screen uses these crates to speak
Sophia's file contracts over 9P2000.L. None of them needs a Sophia checkout
to build.

The [C SDK](https://github.com/sophia-org/sophia-desktop-sdk-c) covers the
same roles, and the two are kept in step. [API parity](docs/parity/api.md)
records how their operations correspond.

The SDK is experimental. Public types and functions can change between 0.x
releases.

## Crates

Most roles have two crates. The protocol crate holds passive records and
their codecs. The client crate holds a session that drives them over a
connection.

| Crate | Purpose |
| --- | --- |
| `sophia-9p-records` | 9P2000.L value records: tags, fids, qids, wire error numbers, requests and replies. Sophia's server shares them. |
| `sophia-9p-client` | Bounded 9P2000.L clients: a blocking read-only client and the nonblocking pipeline that the role clients drive. |
| `sophia-application-protocol` | Draft native window, input and keymap records. |
| `sophia-application-client` | Native application login, window files and [opt-in application pixels](spec/sophia-application-pixels-v2.md). |
| `sophia-ring-transport` | Experimental shared-memory ring transport for Linux. |
| `sophia-shared-memory` | Experimental frozen regions, reusable slots and private snapshots for supervised processes on Linux and macOS. The application client can write a Session source on Linux. |
| `sophia-desktop-ids` | Identifiers shared by every role contract. |
| `sophia-launch-client` | Launch-channel authentication, which ends with an admitted role root. |
| `sophia-namespace-client` | Discovery of the endpoints in a namespace directory. Seeing an endpoint grants nothing. |
| `sophia-shell-protocol`, `sophia-shell-client` | Shell records and the shell client for bars, launchers and docks. |
| `sophia-wm-protocol`, `sophia-wm-client` | Window manager codecs and session. |
| `sophia-output-protocol`, `sophia-output-client` | Output topology records and session. |
| `sophia-admin-protocol`, `sophia-admin-client` | Administrative catalogs, commands and status. |
| `sophia-broker-protocol`, `sophia-broker-client` | Metadata broker requests and responses. |
| `sophia-service-protocol`, `sophia-service-client` | Host services: provider and reader sessions for facts such as processor and memory use. |
| `sophia-portal-protocol`, `sophia-portal-client` | Portal recipient and requester sessions, with the clipboard, handoff, policy and notification trials. |
| `sophia-text-protocol`, `sophia-text-client` | Native text and input-method trial. |
| `sophia-lock-protocol`, `sophia-lock-client` | Lock provider codec and session. Experimental, against a draft contract. |
| `sophia-image-producer` | Image upload for the shell and lock roles: sealed buffers, owned rings and optional DMA-BUF capture. |
| `sophia-isb` | Builder for a mapped Immutable Shared Buffer. It permits `unsafe` in one private module; the other library that does is `sophia-shared-memory`. |

A session owns its connection. The caller supplies the clock, drives
`dispatch` from its own event loop and reads the socket interests and the
next wake deadline before it sleeps. No session reconnects or replays work by
itself.

Roles differ in how far they have been tested, and several clients are still
in development. The [release qualification](docs/release-qualification.md)
and the parity records in [docs/parity](docs/parity/) say what has been
checked and against which revisions.

## Build and test

The toolchain is pinned in `rust-toolchain.toml`.

```sh
cargo build --workspace
cargo test --workspace
```

The tests use scripted peers over Unix sockets. They never look for a running
desktop or connect to one.

The [native colour example](docs/release-qualification.md#native-colour-window)
builds as `sophia-colour-rs`. It uses a Session launch and explicitly accepts
the risks of application pixels v2. It cannot grant itself a window.

For a protected bar and one optional popout on Linux x86-64, use
`sophia-shell-client` with default features. The [panel
profile](docs/contracts.md#private-bar-and-popout-profile) requires a
matched Session, its authenticated launch attachment and one exclusive
pixel source.

## Contracts

Sophia owns the contracts. The `spec/` directory holds copies of them, and
`spec/SHA256SUMS` holds their digests. Sophia refuses to vendor an SDK whose
copies differ from its own. [Pinned contracts](docs/contracts.md) says which
file is which, and the [provenance record](docs/provenance.md) names the
Sophia commit each crate and contract came from.

Tests against Sophia's real exports live in the Sophia repository. A scripted
test passing here says nothing about a live desktop.

One rule about custody applies to every role. Queuing a record locally, the
server reporting it Submitted and the server reporting its outcome are three
separate stages. If the connection drops after a record is sent and before
Submitted is seen, the client cannot know whether the server has it, and it
must not send the record again on a new connection.

## Platforms

Linux x86_64 is the tested platform. [Platforms](docs/platforms.md) lists the
others and the known gaps.

## Documentation

The [documentation index](docs/README.md) lists the guides for each role, the
parity records, the release notes and the provenance record.

## License

BSD-3-Clause. See [LICENSE](LICENSE).
