# Namespace discovery and launch authentication

## Namespace discovery

`spec/namespace-discovery.md` defines namespace discovery. On Linux,
`sophia_namespace_client::Namespace::from_env()` pins the exact directory in
`SOPHIA_NAMESPACE_DIR`; `discovery()` exposes passive endpoint metadata and
`connect(path)` returns an owned, nonblocking, close-on-exec Unix stream.
Check protocol, interface and version before connecting, then use the existing
protocol authentication client. Keep the namespace object for subsequent
lookups in the same generation. No method follows a mutable `current` symlink
or changes the process working directory. Local tests are not yet a production
Session launch qualification.

## Several endpoints from one recipe

For several 9P endpoints in one approved recipe, keep the admitted role pipeline
and pass its returned relay pipeline to `sophia_launch_client::Client::over_relay`
with the next endpoint stream. This transfers exclusive relay ownership and
refuses outstanding work. Only the relay is reset; existing role roots remain
untouched. Do not duplicate the relay between drivers. Authentication failure
closes the relay and can revoke the launch; there is no unauthenticated retry.

## Launch authentication

An authorized supervisor supplies the private generation channel; the
application supplies its already-connected role stream. Adopt those descriptors
in the platform bootstrap and transfer exclusive ownership of both Unix streams
to `sophia_launch_client::Client::over`. Descriptor adoption from an environment
variable is outside this API; a number is not an authority claim.

```text
role stream                     private generation channel
    |                                      |
    +-- Tauth -> afid                       +-- attach/open rpc
    +-- read own challenge ----------------+-- relay exact challenge
    |                                      +-- read relay result
    +-- read afid status
    +-- attach WITH afid -> role root
    +-- clunk afid                          +-- clunk rpc/root
    |
    +-- return role pipeline + root, retain generation pipeline
```

`over` negotiates both 9P versions with bounded blocking I/O. That time and the
subsequent nonblocking exchange share one five-second deadline; `with_timeout`
may shorten it. Drive `poll`, then `wait_for_io` when idle, until `ready`.
`into_authenticated` returns both pipelines and the admitted root. Use that
root directly; do not issue a plain attach. Claims are bounded to 255 bytes and
must match Session policy; they do not choose a principal or namespace.

Shell clients pass that role pipeline and root to
`ShellConnection::from_attached`. It takes exclusive ownership and starts with
the shell `api` read, without another version or attach. The pipeline must be
healthy and quiescent, with the root as its only live fid. Keep the separate
generation-channel pipeline alive for the launch. Failure closes the role
connection; it does not trigger an anonymous fallback. The shell negotiation
has its own configured timeout after authentication. Scripted tests cover bar,
launcher, dock and descriptor handoffs; a production authentication join and
application migration remain separate qualifications.

Only `Tauth`'s `EAGAIN` is retried, without renewing the deadline. Malformed
records, refusals and cancellation never fall back to anonymous admission.
Dropping an unfinished conversation shuts both streams. Keep the returned
generation pipeline for the launch lifetime. `Authenticated::reauthenticate`
requires no outstanding requests, resets both wire conversations and verifies
the same claims again. Old role fids are invalidated; Session retains its
immutable transport identity. The generic pipeline does not interpret any of
this policy.

The crate's tests use independently scripted peers. Real protected-process
interoperability belongs in Sophia and must be recorded separately; scripted
success is not a Factotum verification claim. Linux x86_64 is the qualified
platform; no remote authentication or prevention of intentional delegation is
claimed.

## Caller-driven startup

Launch authentication now supports caller-driven version negotiation, timers
and bounded I/O from startup through root handoff. The existing blocking
constructors remain available; see [launch parity](../parity/launch.md).

## Local provisioning

The [local provisioning extension](../parity/launch.md#independent-grants-december-16)
adds a Linux worker call for a protected issuer and keeps role authentication
on the existing launch client.
