# Namespace discovery and launch authentication

## Namespace discovery

`sophia_namespace.h` implements the pinned
[`namespace-discovery` contract](../../spec/namespace-discovery.md). Parsing uses
caller-owned bounded storage. On Linux, `sophia_ns_open()` pins an absolute
generation directory and reads its discovery file; the caller closes the
returned directory descriptor. `sophia_ns_connect()` returns an owned,
nonblocking, close-on-exec socket for a declared endpoint. Check the endpoint's
protocol, interface and version, then perform its normal authentication.
`SOPHIA_NAMESPACE_DIR` is a location, never a credential. Lookup rejects
symlinks, supports long logical names and never changes working directory.
Local socket tests cover these properties; Session launch integration remains
a separate qualification.

## Several endpoints from one recipe

To authenticate another endpoint from the same approved recipe, use
`sophia_la_next_endpoint()` with a completed conversation and a fresh role
client. It transfers exclusive use of the quiescent launch relay, refusing
pending requests, replies or fids. The earlier role client and root remain
unchanged. Never drive the previous authentication conversation again or share
the relay between concurrent drivers. Failure handling retains the existing
launch-client contract; no endpoint falls back to unauthenticated attach.

## Launch authentication

The development authentication API, `sophia_launch_auth.h`, borrows fresh role
and launch-channel 9P clients and caller-supplied monotonic time. Initialize it
with `sophia_la_init`, advance it with `sophia_la_service`, and poll both fds plus
`sophia_la_next_wake` until ready or terminal. It relays only the challenge from
its own afid and never falls back to ordinary attach. The total deadline is
five seconds, including cleanup; the caller owns descriptor closure on failure.
The helper performs no environment lookup or principal selection.

## Continuing on the admitted root

On success, `sophia_la_root` names the admitted role root. For lock providers,
pass it to `sophia_lc_init_attached`; that constructor starts at `api`, preserving
the authentication and transport identity. It refuses a busy wire or unknown
root. Output clients pass that same wire and root to `sophia_os_open_attached`,
which starts at `api` without resetting or reattaching the transport. It borrows
the quiescent wire with its root as the only fid; output state and storage must
be disjoint from that wire and its storage. Its lifecycle tests run through both
the fresh-wire and admitted-root constructors. WM and shell clients likewise use `sophia_ws_open_attached` and
`sophia_ss_open_attached`, respectively.
This is a candidate API, not an automatic migration of existing applications.

## Local provisioning

The [local provisioning extension](../parity/launch.md#independent-grants-december-16)
adds a Linux worker call for a protected issuer and keeps role authentication
on the existing launch client.
