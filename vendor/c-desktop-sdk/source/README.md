# Sophia desktop SDK for C

C99 client libraries for the [Sophia](https://github.com/sophia-org/sophia)
desktop. A window manager, shell, output tool or lock screen links them to
speak Sophia's file contracts over 9P2000.L. The libraries build without a
Sophia checkout and contain no Rust. Other languages can bind to the C API,
as [Hagia](https://github.com/sophia-org/hagia) does from Nim.

The [Rust SDK](https://github.com/sophia-org/sophia-desktop-sdk-rs) covers the
same roles, and the two are kept in step. [API parity](docs/parity/api.md)
records how their operations correspond.

The SDK is experimental. A release is a pinned source revision, and the ABI
can change between 0.x releases.

## What it contains

There are two static libraries. `libsophia-9p.a` is a nonblocking 9P2000.L
client with no knowledge of any desktop role. `libsophia-desktop.a` builds on
it and holds the record codecs and sessions for each role: window manager,
shell, output, administration, metadata broker, host services, portal and
lock provider. It also holds launch authentication, namespace discovery and
the image adapters that pass CPU pixels to Sophia in sealed shared buffers.

The draft native application client uses `sophia_application_client.h`
and `sophia_application_files.h` for window files and input. The Linux
pixel producer remains in the experimental archive. Its private header
is available in the source tree. [Application pixels v2](spec/sophia-application-pixels-v2.md)
requires a separate choice on each connection.

A session borrows a descriptor and storage that the caller owns. The caller
runs the event loop, polls the descriptor and enforces its own deadlines. No
session reconnects or replays work by itself.

Roles differ in how far they have been tested. The lock provider follows a
draft contract and can change incompatibly. [Coverage](docs/coverage.md) says
what each role must do, what is implemented and what has been tested, and
[compatibility.json](compatibility.json) states the same facts for tools.

## Build and test

You need a POSIX system, a C99 compiler, GNU make, `ar` and `sha256sum`.

```sh
make -j"$(nproc)"
make -j"$(nproc)" check
make install PREFIX=/usr/local DESTDIR=/path/to/staging
```

The tests use Unix socket pairs. They never look for a running desktop or
connect to one.

Headers install under `include/sophia-desktop`, except the experimental
`sophia_shared_memory.h`. The pkg-config packages are `sophia-9p` and
`sophia-desktop`. To use the role clients, link `-lsophia-desktop -lsophia-9p`.
For the transport alone, link `-lsophia-9p`.

The default library includes `sophia_shell_panel.h` for a protected bar
and one optional popout on Linux x86-64. Open the authenticated shell
session with `sophia_panel_hello()` and drive it with `sophia_ss_panel`. The [profile and ownership
rules](docs/coverage.md#private-bar-and-popout-profile) still require a
matched Session and an exclusive source from the launcher.

It also includes `sophia_shell_launcher.h`, for a native launcher that
[draws in one inherited source](docs/coverage.md#launcher-over-shared-pixels).

The [native colour example](docs/coverage.md#native-colour-window)
builds as `sophia-colour-c`. It uses a Session launch and explicitly accepts
the risks of application pixels v2. It cannot grant itself a window.

## Contracts

Sophia owns the contracts. The `spec/` directory holds copies of them, each
pinned to a Sophia revision in the [provenance record](docs/provenance.md),
and `make check-spec` verifies their digests. Changing a copy means naming a
new source revision and updating its digest.

The tests here run against literal file vectors, scripted peers and Sophia's
golden records. Tests against Sophia's real exports live in the Sophia
repository.

One rule about custody applies to every role. Queuing a record locally, the
server reporting it Submitted and the server reporting its outcome are three
separate stages. If the connection drops after a record is sent and before
Submitted is seen, the client cannot know whether the server has it, and it
must not send the record again on a new attach.

## Platforms

Linux runs the full suite. macOS, FreeBSD, NetBSD and OpenBSD use
`getpeereid` to check the effective user on a local desktop connection.
On these systems `make check` names the four Linux image and handoff
fixtures it leaves out. It still checks that invalid image requests fail
and that a valid request for unsupported sealed storage leaves the caller's
outputs unchanged.

Building the adapter alone does not qualify a desktop or enable pixel
transport. 9P2000.L error numbers are wire values independent of the
host's errno.

## Documentation

The [documentation index](docs/README.md) lists the guides for each role, the
parity records, the release notes and the provenance record. The shell and
window manager API notes sit beside the headers in
[src/README-shell.md](src/README-shell.md) and
[src/README-wm.md](src/README-wm.md).

## License

BSD-3-Clause. See [LICENSE](LICENSE).
