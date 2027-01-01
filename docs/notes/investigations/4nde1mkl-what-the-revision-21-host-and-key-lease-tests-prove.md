---
id: 4nde1mkl
date: 2027-01-01
kind: investigation
status: investigating
tags: [investigation]
---
# What the revision 21 host and key lease tests prove

## Question

Can Runtime distinguish revision 21 from adjacent bar profiles, and can
Session enforce a popout's key lease before a real client can use it?

## Evidence

These private candidates are on `private/t540-host`. The Linux logs
from 2027-01-01 are under `~/.local/state/sophia/t547-p5.qSHhLr49/`
on the Mini.

| Bean log | SHA-256 |
| --- | --- |
| `gate-72a8681f8/gate.log` | `8cc4a40a740ba196f32ba8e356b9279f4a77180454813767f02da12fce9fac5a` |
| `gate-67c408d25/gate.log` | `00e595d0d5c9038574e76d8f50a7a58e22b64106537372d041710d79aed5854e` |
| `sdk-t540-033b085ba-af211ec28/gate.log` | `59b8a047e99245131b0db8b8df1d022ffb03948da304168858ec8c0906ac1f91` |
| `sdk-t540-a5562f55b-e8349a655/gate.log` | `3f2534bac8c994c9ab546a5561fc1c8a6bca72e2ca4dd2466c7ee8977312e9bf` |

At `72a8681f8`, all five focused Runtime tests passed with
`experimental-shell-r21,experimental-output-bindings`. The broader
negotiation filter passed 20 tests there and 17 with
`experimental-target-pointer` alone. Each ignored one external peer
test. The socket tests ran with descriptor passing available. Strict
Clippy passed in both configurations.

At `67c408d25`, eight Engine suites passed 110 tests. The Session
checks used `native-session,native-pixel-pull,native-pixel-popout,experimental-linux-shell`
and repeated with `experimental-output-host`. In each build 13 lease
tests passed. The routing filter passed 183 and 190 tests respectively,
including all 18 popout cases in each. It ignored nine in each build.
Strict Clippy passed for Engine and Session with the extra feature.

At `42866dff0`, the paired SDK inputs were C `f71543edf` and Rust
`e8349a655`. All eight shared tables were byte-identical. On the Mini
the seven C revision 21 tests passed, including 90 tracker traces
with 685 steps. The Rust protocol tests with revisions 21 and 22
enabled passed 387 tests. Runtime compiled with the private feature
and output bindings. Logs are under
`~/.local/state/sophia/x13-pressure.wx7l69Uq/bar-sdk/gate-lease-tracker/`.

On Bean, GCC rejected the C commit encoder at `033b085ba`. With zero
targets the encoder passed the address of an uninitialized array. C
`a5562f55b` now passes a null pointer for zero targets and checks the
round trip. At `3a9f00517`, with that C correction and Rust `e8349a655`,
all seven revision 21 programs passed on Linux. The Rust protocol suite
passed 348 tests with revision 21 and 387 with revisions 21 and 22.
Strict Clippy passed with revision 21.

## Finding and resolution

The dedicated Runtime listener selects the base revision with no
extensions. It sends the 312-byte Limits payload and requires a
136-byte allocation request. Recognizing a welcome with named
openings does not permit selecting it. Requests using a different
revision's size failed in the socket tests.

The host supplies the lease number. Session rejects a reused number
and returns the two credits reserved for the lease. Once the oldest
input reaches its deadline, even an acknowledgement above the highest
sequence must leave the timeout in control. Otherwise a late fault
could return typing to the window before the stalled popout disappears.
Disabling each check separately failed its own Linux regression test.

## Validation and remaining work

The routing tests supply a bar's answers. The production host still
refuses key reservations and supplies no key-taking targets. Connect
the records, acknowledgements and forced withdrawal before enabling a
grant. Use the input clock to judge deadlines and a monotonic timestamp
for the outgoing record. The tests did not exercise a named opening
from a real binding or typing into a real popout.

## Connections

The [revision 21 draft](../../sophia-shell-r21.md) describes the wire
records. The exit criteria for [named openings](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t540)
and [key leases](../plans/ex9t6sny-component-contracts-for-a-full-native-desktop-shell.md#t536)
still require working callers and clients.
