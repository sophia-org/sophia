---
id: yd2tkc9r
date: 2026-12-24
kind: investigation
status: investigating
tags: [investigation, tooling, policy]
---
# What a desktop client can build from the documents without an SDK

## Question

The published 9P files are Sophia's interface and the SDKs are optional
([SDK choice](../../building-on-sophia.md#sdk-choice-and-api-parity)). Is that
true in practice? Which facts does a client still need from SDK or Sophia
source?

## Evidence

The base is Sophia `dea4c444b`. Two checks were made (t382).

**A window manager written from the documents.** An agent received copies of
`docs/`, `protocol/*.kdl` and `protocol/golden` in a separate folder. It was told
to read nothing else: no Sophia source, SDK or existing WM. That limit was an
instruction, not a sandbox. It wrote
`examples/window-manager/sophia_wm.py` with the Python
standard library and listed each fact it could not find. Its first version
passed the placement and focus scenario that the C test WM passes, against the
real WM file export and policy reducer.

**A comparison of the SDK source with the contracts.** The pinned C SDK's launch
authentication, connection, image and session code was read beside the documents
that own each subject. This was a reading, not a second client.

## Finding and resolution

The WM record layouts were sufficient. The rules around them were not. The agent
recorded 30 gaps, mostly about start-up order, bit values, which side chooses an
identity, and how a session ends. The answers came from the owning Sophia code
and are now in
[Writing a client from these files](../../sophia-wm-files.md#writing-a-client-from-these-files).
The agent then revised the example from the corrected documents, and its second
list of problems was used to correct them again. One gap remains: the golden
corpus has WM rows but no complete records, submissions or acknowledgements.

Two statements in the WM API contradicted the code and were corrected:

- A response was said to repeat the transaction ID. It repeats the request ID,
  and the transaction ID is the client's own.
- Ordinary geometry was said to stay inside the work area. Sophia `8f756e289`
  removed that rule on purpose.

### What only the SDKs knew at the first comparison

| Subject | Status | Missing from the documents |
| --- | --- | --- |
| Launch authentication: records, claims, order | Documented, but scattered | [The contract](../../factotum-launch-authentication.md) covers the owner and the child together. No section gives the child's steps in order. |
| Launch authentication: `Tauth` answering `EAGAIN` | SDK only | Session answers it when the transport budget is full, which includes old attempts that are still draining. The SDK waits 10 ms and retries within its original five-second deadline. |
| Launch authentication: a second endpoint | Partly documented | The launch channel can be used again after a fresh `Tversion`. The SDK also requires that no relay request or fid is outstanding. |
| Checking the server when connecting | SDK only | The SDK requires a socket owned by, and a peer running as, its own user. No role document tells a client to check this. |
| Image channel, pixel ring and control ring | Documented | None found. The [image channel](../../sophia-image-channel.md), [pixel ring](../../sophia-owned-ring.md) and [control ring](../../sophia-control-ring.md) give layouts, order, seals and failure rules. No client has been written from them alone. |
| Reconnect | Documented | Nothing is replayed, and a new connection gets a new epoch. Each role document says so. |
| Retry timing after `EAGAIN` | SDK only, and a choice | The SDK waits 4 ms, doubling to 256 ms. The documents ask for a bounded backoff and give no example. |

### Rules the WM KDL does not declare

These are decoder checks, not layout differences. Every field sits at its
declared offset.

- Limits with `profile_required` set must include `profile_activation` in the
  ceiling.
- A PresentationAction's `target_id` and `target_generation` are both zero or
  both nonzero.
- An enabled focus ring or frame has a width of 1 to 64. A disabled one has
  width 0.

The last two are now in the WM files document. The KDL is unchanged.

### Proposed follow-ups

The [child sign-in guide](../../building-on-sophia.md#signing-in-a-supervised-child)
now covers item 1 for an already provisioned launch. I checked it against
the C client's `desktop_connection.c` and `launch_auth/client.c`. The
[layout audit](#file-contracts-on-december-24-t259) covers items 2–4.
Item 5 remains a proposal.

1. Add a short child-side section to the launch authentication contract: the
   steps in order, `Tauth` and `EAGAIN`, reuse for a second endpoint, and the
   server check.
2. Declare the three rules above in the WM KDL, or state there that the document
   owns them.
3. Correct the first line of `sophia-broker-files-v1.kdl`, which still says the
   export is pending.
4. Add golden vectors for complete WM records, submissions and acknowledgements.
5. Decide whether a bar written from the documents alone is worth building. It is
   the only way to test the pixel path claim above.

## Validation and remaining work

The WM example has no launch authentication. It runs only against the private
test adapter and cannot serve a real session. The result therefore covers the
record contract. It does not cover admission, the pixel path, latency or a
physical desktop.

`wm_file_schema` and `broker_file_schema` compare the codecs with the KDL. Row
contents are generated from the KDL, so those tests check row sizes, kinds and
limits rather than each row field.

### Integration on crunch, 2026-12-24

At `93470d103` the Python client answered a Cycle while the test
advanced the scene generation. The real reducer refused the stale
proposal and committed the next one. The client received both outcomes
and exited cleanly when the harness closed the connection. The surfaces
stayed the same. This used the private admitted test connection.
The placement and focus scenario also passed.

At `34de42605` an accepted value differing from the original sample
could pass as a refusal. The corrected check at `2f7815223` requires
a decoder error. Raising only the broker submit minimum from 40 to 41
and the WM minimum from 32 to 33 in separate scratch copies now fails
on 40 and 32 respectively. No real layout was changed.

The first integration check stopped on C SDK contract drift. Signed
C `12a0c7ff8c087cca84e1cd6a5361b8cc6dbc6c38` and Rust
`317fad1c09845e135e90ac1060a352c06829ba0a` synchronize the two WM
documents from `3ae1ec43f`. Both SDK suites passed. Sophia imported
both snapshots in `f3d2e6658`. That tree passed the Rust tests and
Clippy but failed the development seat bootstrap fixture under umask
`0002`. The fixture made its bundle group writable. The isolated case
reproduced that refusal with `0002` and passed with `0022`. The trust
check and fixture are unchanged.

The combined candidate `b097a794e` passed `cargo xtask check` on crunch
with umask `0022`. It included the WM and broker schema suites, both
Python WM scenarios and the C recovery test. The private client has no
launch credentials. No production sign-in or client pixel path was
tested by that example. The local logs are in
`~/.local/state/sophia/development-evidence/t259-t382.um1BgGCI`.

## File contracts on December 24 (t259)

Items 2, 3 and 4 above landed in `ca51da154` and `2d11c972a`. The WM
layout now names the three decoder rules and gives offsets for 167
fields across 23 row layouts. The [record examples](../../../protocol/golden/sophia-wm-files-v1.records)
cover Limits, Negotiate, submit, Negotiated and ack. The generator checks
the offsets and reproduced the existing codec. The broker layout now
describes its existing export. The [admin grammar](../../../protocol/sophia-admin-files-v1.kdl)
uses token positions because its lines have variable width.

Both SDKs passed their own checks. The C and Rust imports pin
`d9d1ca3f6` and `c38c6641d` respectively. The first pin check caught
a stale test count of 34 Rust contract pairs. With the count corrected
to 38, both pin suites passed. All 13 WM, broker and admin schema tests
passed on crunch and again on Bean. These checks leave child sign-in
and an independent pixel client outside their evidence.

### Final role layout audit

At `debc34180` I counted every `field` declaration in the six binary
`protocol/sophia-*-files-v1.kdl` files. Each gives a byte offset.
The corresponding native suites passed on Bean. The shell codec lives
in the pinned Rust SDK, whose own check ran on crunch.

| Role | Field declarations | Conformance evidence |
| --- | ---: | --- |
| WM | 298 | 8 schema tests and 2 shared record corpus tests |
| Broker | 78 | 4 schema tests |
| Lock | 204 | 6 schema tests |
| Output | 105 | 7 schema tests |
| Portal | 72 | 5 schema tests |
| Shell | 903 | 43 shell file and 5 image layout tests |
| Admin | Variable width | 1 test of line order and bounds |

The [WM generator tests](../../../tools/sophia-policy-protocol-gen/tests/support/wm_rows.rs)
reject shifted and missing offsets. Generation checks the row codec and
golden corpus for drift. The [record tests](../../../crates/sophia-protocol/tests/policy_record_corpus.rs)
exercise the shared codec against that corpus. Generated rows and their
examples share a source, so this alone cannot detect a coordinated mistake
in the source and both regenerated files.

The [shell checks](../../../vendor/rust-desktop-sdk/source/crates/sophia-shell-protocol/tests/shell_files_kdl.rs)
read the declared positions and compare them with encoded fixture values.
The SDK log at
`~/.local/state/sophia/development-evidence/t385-t259-t018.C3ryVIUb/sdk-rs.log`
also records the owned ring golden test. Historical shell upload records
remain documented for decoding. The active r10 CPU path uses the ring.
This closes the t259 layout audit. An independent pixel client and a
supervised login by the Python example remain outside this evidence.

## Published developer guide on 2026-12-24 (t044)

Signed website commit `7547826` generated the
[developer guide](https://sophia.gg/docs/building-on-sophia/) from Sophia
`72b6499f9`. The Markdown bodies matched after replacing the title with site
metadata and resolving relative links against the Sophia repository. The
live HTML and the local Zola build both had SHA-256
`cf8c28d3764f9cc49d6fde06755a70569b613966e5c01b1b1ebf5b297a796891`.
Regenerate the site copy when the checked-in guide changes.

## Connections

- [Authenticated attach, transport state and Factotum
  handoff](etyvymxi-authenticated-attach-transport-state-and-factotum-handoff.md)
  holds the evidence for launch authentication.
- [Converge public roles on one 9P
  core](../plans/jsschoen-converge-public-roles-on-one-9p-core.md#t370) records
  the Python and Go scripting clients, which need no launch channel.
- [Publish native C and Rust desktop SDKs with pinned
  contracts](../decisions/gs6l7tuk-publish-native-c-and-rust-desktop-sdks-with-pinned-contracts.md)
  is the decision that keeps the SDKs equivalent.
