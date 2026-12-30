# Adopt a Session namespace

Status: t318 candidate, qualified in isolated tests; signed integration and
installed acceptance are separate. This guide applies to independently built
tools. Ordinary installed applications use Session's configured application
assignments and need no manual socket or authentication setup to launch.

## Launch under approved policy

An administrator selects the recipe. For a developer tool, the core policy can
enable an observer recipe:

```kdl
session {
    namespace-policy {
        recipe "tools" profile="observer" developer-launch=#true
    }
}
```

The developer interface also requires explicit host-admin access. With both
enabled, Session logs its private launch socket. Start an independent program
using the [developer launcher](developer-launch-files.md):

```sh
sophia launch --socket /absolute/session/launch.sock --recipe tools -- /absolute/tool --flag
```

The recipe grants visibility and bounded participation; it does not approve a
capture or confer administration or input injection. Starting the program
directly from a shell does not provision its launch capability. A Started
result means process readiness, not a successful role operation or a window.

## Capture one output

For output capture, the observer recipe also needs explicit trusted approval:

```kdl
recipe "capture" profile="observer" developer-launch=#true {
    capture-output "pci-0000:03:00.0/DP-1"
}
```

Launch the installed CLI through that recipe, using the output ID from the
admitted output view:

```sh
sophia launch --socket /absolute/session/launch.sock --recipe capture -- /absolute/sophia capture OUTPUT_ID
```

The child reports the output incarnation, presentation generation, dimensions
and pixel checksum. `--output NEW_FILE.pam` also writes an image when its
namespace explicitly admits a writable destination; the standard observer
recipe does not grant access to the host's home directory. The CLI pipelines
bounded reads under one expiring grant. Lock, revocation or output replacement
can cancel a read; it does not retry with a different grant. This path remains
under release and physical qualification.

The image covers the selected output's full primary-head composition, with
visible occlusion and clipping preserved. It omits Session's pointer sprite;
there is no crop or window-capture option. See the
[image semantics](portal-client-files.md#image-extent-occlusion-and-cursor).

## Read host services

A recipe can let its programs read host facts such as processor and memory use,
if the desktop profile configures a provider:

```kdl
recipe "facts" profile="observer" developer-launch=#true {
    services "system"
}
```

Discovery then lists an endpoint with interface `service-reader`. Sign in with
that name and use it as a reader of the
[service files](sophia-service-files.md). The C SDK's `examples/system` is a
complete program:

```sh
sophia launch --socket /absolute/session/launch.sock --recipe facts -- /absolute/path/to/sophia-system-c
```

It reports each change on standard error, which a recorded login keeps. Find its
launch with `sophia session launches latest`, then read it with
`sophia session stderr latest --launch=ID --raw`. While it runs, the provider
samples. `sophia run` cannot start it, because an independent grant includes no
services.

## Discover, authenticate, then use the role

```text
Session policy -> supervised program + private launch capability
                            |
                   SOPHIA_NAMESPACE_DIR
                            |
                  pin directory + discovery
                            |
             check endpoint protocol/interface/version
                            |
                connect the pinned endpoint inode
                            |
          own Tauth challenge -> private launch relay
                            |
                   attach with verified afid
                            |
                  use returned role root
                            |
          retained handles stay with that service/grant
```

1. Pin the directory supplied in `SOPHIA_NAMESPACE_DIR`. The Rust SDK exposes
   `sophia_namespace_client::Namespace::from_env()`; the C SDK exposes
   `sophia_ns_open()`. Keep the namespace object or directory descriptor for
   later lookups in that view. The environment path is a location, not a
   credential.
2. Read discovery and select a declared endpoint. Check protocol, interface and
   version before connecting. Availability is descriptive and can change; it
   does not replace the result of an operation. The
   [discovery contract](namespace-discovery.md) defines bounds and identities.
3. Use Rust `Namespace::connect(path)` or C `sophia_ns_connect()`. These pin the
   endpoint inode, reject symlink traversal and support logical paths longer
   than a Unix socket address. Do not reconstruct a mutable pathname yourself.
4. For 9P, transfer the role stream and the exclusively owned launch relay to
   Rust `sophia_launch_client::Client::over`, or the C launch client. Adopt the
   provisioned descriptor through the platform bootstrap described in the
   [launch authentication contract](factotum-launch-authentication.md). Never
   treat an arbitrary descriptor number as authority. Relay only the challenge
   from this role connection's own afid.
5. Drive authentication until ready, respecting its deadline. Use the returned
   authenticated role pipeline and root directly. Do not perform a second plain
   attach. Read the role's API and use its documented files and codecs.
6. For another endpoint, transfer the quiescent relay using Rust
   `Client::over_relay` or C `sophia_la_next_endpoint`. Keep earlier role roots;
   never drive two authentication conversations on the relay concurrently.

X11 endpoints continue to use their X authority's DISPLAY/XAUTHORITY setup;
discovery does not turn X11 into a 9P role or bypass X admission.

## Generic observer example and failure handling

The shipped observer view names its inspection endpoint `roles/status`. A tool
checks that endpoint's advertised inspection contract, authenticates with the
inspection audience, reads `api`, then reads the role's `snapshot`. Its returned
bytes are a snapshot, not permission to control the desktop. The generic
[joined observer peer](../crates/sophia-session/tests/support/namespace_inspection_dispatch.rs)
demonstrates the independent Rust SDK discovery/authentication sequence and
retained/waiting-read revocation. Its test bootstrap supplies the launch relay
through stdin; that fixture convention is not an application ABI. The independent
[Rust SDK](../vendor/rust-desktop-sdk/source/README.md) and
[C SDK](../vendor/c-desktop-sdk/source/README.md) document their public APIs.

A replacement view affects new lookups, not the service or permission of an
existing fid. Keep service identity, generation and permission separate from
the visible name. ESTALE or lost admission ends the affected operation: do not
silently reconnect to a same-named service or retry a possibly submitted side
effect. An unrelated grant can remain usable after one endpoint is revoked.
Authentication failure has no unauthenticated fallback.

### Automatic inspection transport

On 64-bit Linux the native Session offers a private `transport` socket
for an independently issued inspection grant. Supervised observers,
the provisioning relay and the portal stay on their existing streams.
The [local transport contract](local-9p-transport-trial.md) defines
eligibility and the switch.

After authenticated attach, call Rust `Namespace::open_inspection_snapshot`
or C `sophia_ns_inspection_open` once on a worker. Supply the pinned
directory, idle role connection and its sole root fid. In C, supply a
zeroed local object at a stable address. Keep it until the connection
ends. The opener takes up to three seconds. It returns a read-only
snapshot fid on the same connection. No client flag is needed.
Missing discovery, a clean refusal or a two-fid limit keeps the socket.

Rust callers keep driving the pipeline. C callers with `local.wire`
set use `sophia_9p_local_interest` and `sophia_9p_local_service`, then
`sophia_9p_local_end` before closing the stream. Otherwise they keep
using the ordinary client. Existing socket-only callers need no changes.

The [Rust peer](../vendor/rust-desktop-sdk/source/crates/sophia-namespace-client/examples/provision_peer.rs)
and [C peer](../vendor/c-desktop-sdk/source/src/tests/provision_peer.c)
open a snapshot before discovery and read that fid afterwards.

The SDK binds a fresh 32-byte abstract name to both client socket types.
Session uses that name to find one stream in the issuing view, checks
the exact grant, current admission and live peer, then requires the
one-use Offer. The ordinary round trip lets the worker accept the
channel before discovery. Where the protected PID namespace hides
Session's PID, the clients require matching live pidfs identities.
An ambiguous transfer or failed identity check ends the attempt.
Retire the connection without replay.

For rollback, use a prior socket release with independent grants.
The library control builds `sophia-session` with
`--no-default-features --features native-session`. The standard
`sophia-cli` `native-session` feature enables `observer-transport`
explicitly. Check that the paired CLI
supports `sophia grants` and `sophia run --recipe`. Older panel benchmarks
can predate both commands. Start a fresh issuer, request a new grant
and authenticate a new connection. Verify that the same client can read
the snapshot over the socket. Never reuse a grant directory, open fid
or pending request from the previous Session.

Capture requests use the separate portal recipient contract and still require
approval and a live target generation. Renderer capture bytes are t319 work;
this example neither captures pixels nor injects input. The native 9P
application frontend is also a separate deliverable.
