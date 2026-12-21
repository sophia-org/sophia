# Native semantic files

**Private trial, version 1.** The
[t364](notes/plans/jsschoen-converge-public-roles-on-one-9p-core.md#t364)
trial exercises the
[t112 accessibility boundary](notes/plans/1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t112)
with one application-supplied toggle. It has no public listener or desktop
discovery. Use the Session harness or the
[disposable installation](sophia-operator-security.md#one-native-toggle).
The personal desktop issues no semantic grants.

## Authority

The owner binds one lease to a presented, focused window and its
application admission, a distinct recipient admission in another
confined namespace of the same Session, permission to read the toggle,
optional permission to activate it and a monotonic expiry. It supplies
a freshly authenticated stream for each party and tells each the lease
number. Never reuse a number
or a stream within a Session. An admission, executable name, attach
argument or driver grant alone authorizes neither operation.

The producer opts in by publishing its first snapshot. It may withhold
activation on any update. An observer sees only whether the toggle is
checked and whether it may activate it. There are no labels, typed values,
identifiers for other windows, screen coordinates or pixels. Only publish
a toggle whose state and changes can be disclosed to this recipient.
Even a bit can carry private information. The producer controls the truth
of the report. The service cannot detect a lying application.

The [signed owner](sophia-operator-security.md#toggle-approval) must
exclude protected content, keep the admissions, grant
and presentation stable through each service turn and end the lease
before changing them. Pass no current scope on withdrawal, loss of
either party, loss of focus, lock, cover, topology loss or any uncertainty.
A replacement requires new approval even for the same application.
Only the owner can start a service. The Session harness exercises the
signed grant with supplied scene and transport facts. It does not
authenticate the external test programs as desktop participants.
In the disposable installation, the supervised [native witness](native-surface-files.md)
connects twice before negotiating either file. Session checks both
connections against the same supervised launch and closes the private
listener. The first carries surface traffic. The second serves only
`offers-v1` after approval. The separately supervised recipient receives
only the `semantics-v1` stream.

Sophia never infers semantics from the raster. An adapter to a standard
accessibility API must obtain its own grant and must not broaden disclosure.
The files expose no global input, capture, clipboard or
[text editing](native-text-files.md). Speech and automation remain client
responsibilities.

## Files

Use the shared [9P2000.L profile](sophia-9p-profile.md), maximum message
size 8192, one attach per stream with empty names and no afid. The
producer can walk only `offers-v1` and the recipient only `semantics-v1`.
An unknown name gives `ENOENT`. Open the file once with flags 2. Even a
read-only recipient uses this mode. The grant controls accepted records.
Use flags 0 for the directory. Other flags and nonempty attach names
give `EACCES`. A second attach or file open gives `EBUSY`.

All requests use offset zero. Read exactly 24 bytes or write one complete
24-byte record. A successful write returns count 24. All integers use
little-endian order.

| Bytes | Field |
| --- | --- |
| 0 | Kind |
| 1 | Checked, 0 or 1 |
| 2 | Activation allowed, 0 or 1 |
| 3..8 | Zero |
| 8..16 | Lease, 1 through 2⁶²−1 |
| 16..24 | Revision, nonzero u64 |

| Kind | Producer | Recipient |
| --- | --- | --- |
| 1 Snapshot | Publish the next revision | Read the latest revision |
| 2 Activate | Read the pending request | Request activation of this revision with both flags zero |
| 3 Complete | Commit the requested toggle and publish its new state | Never |

Snapshots start at revision 1 and advance exactly one step without
wrap. Reads can repeat or skip revisions. The service keeps only the
latest publication. It clears the activation flag unless the producer
and the grant both allow activation. A read before publication, or a
producer read without a request, returns `EAGAIN`.

Activation requires the exact current revision and both permissions.
Submission reserves one cell. Another request while occupied gives
`EAGAIN`. Activation at revision 2⁶⁴−1 gives `ESTALE` because no later
revision can complete it. The producer reads the same request until it
completes or cancels it. A read counts when the server hands the record
to the 9P core. Flushing that reply leaves the producer free to complete.
Complete must name the next revision and invert the checked
bit. The service commits it on acceptance. The producer applies the
change only after the full write reply. An ordinary publication cancels
any request and supersedes its revision. A recipient can check the
resulting state by reading a fresh snapshot. That observation cannot
distinguish a coincident application change or prove a visible effect.
Never retry a write whose result is unknown.

The service refuses malformed sizes, offsets, flags, reserved bytes,
wrong directions, unknown kinds and a completion without a state change
with `EINVAL`. A masked action gives `EACCES`. A different lease,
stale revision or completion before the producer reads the request gives
`ESTALE`. Refusals leave the previous state intact.

## End

The service closes both streams on loss of scope, expiry, disconnect,
clunk of either opened file, version renegotiation after attach or an
activation left pending for two seconds. It discards queued work.
A read already returned can describe a superseded revision. It cannot
authorize a later change. A committed operation can outlive a lost
reply. Reconnection never restores a lease. Each pair has its own
server with four fids and four outstanding requests per connection.
Slow readers cannot grow a history of snapshots or stall another lease.

## Independent peers

Run these commands inside a disposable Linux build environment with
devices hidden. From the checkout enter `cargo-slot sophia bash`.
The [Session test](../crates/sophia-session/tests/support/window_driver.rs)
starts the [C](../tools/probes/semantic_peer.c) and
[Rust](../crates/sophia-session/examples/semantic_peer.rs) peers on
connected sockets. Use only trusted test executables.

```sh
set -eu
sdk=vendor/c-desktop-sdk/source
objects=$(mktemp -d)
trap 'rm -r "$objects"' EXIT
make -C "$sdk" BUILD="$objects" "$objects/libsophia-9p.a"
export SOPHIA_SEMANTIC_C="$objects/semantic_peer"
cc -std=c11 -Wall -Wextra -Werror -I"$sdk/src" tools/probes/semantic_peer.c \
  "$objects/libsophia-9p.a" -o "$SOPHIA_SEMANTIC_C"
cargo build --locked --offline -p sophia-session --features operator-trial \
  --example sophia-semantic-peer
export SOPHIA_SEMANTIC_RUST="$CARGO_TARGET_DIR/debug/examples/sophia-semantic-peer"
cargo test --locked --offline -p sophia-9p-authority --test served_root semantics
cargo test --locked --offline -p sophia-session --lib --all-features \
  independent_semantic_peers -- --ignored
```

The test runs all four language pairings with each permission and two
ways of ending the grant. Each starts on a fresh test seat with lease 1.
The owner either withdraws the grant or retires the reviewed window
and registers the same application and surface under a new window name.
Both peers retain their streams until they observe EOF. The test requires
both to exit successfully and the owner to retire the indicator.
