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
[`sophia_wm.py`](../../../examples/window-manager/sophia_wm.py) with the Python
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

### What only the SDKs know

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

None of these is started. Each needs a task before work begins.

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
