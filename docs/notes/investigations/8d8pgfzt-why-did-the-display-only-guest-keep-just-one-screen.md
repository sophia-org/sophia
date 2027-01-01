---
id: 8d8pgfzt
date: 2027-01-01
kind: investigation
status: investigating
tags: [investigation, rendering, session]
---
# Why did the display-only guest keep just one screen?

## Question

Can the managed login use one card to render a frame for a second
card that has no render node? This is a prerequisite for the
[x13 DisplayLink test](../plans/cmoaia7z-complete-adaptive-output-policy-and-gpu-admission-t310.md#t552).

## Evidence

On 2027-01-01 two disposable Void guests ran the private package
`niltempus-ff87485a036b898cdc29`. Sophia `a0f125e3b` is on
`refs/mini-private/t552-managed-log`. Niltempus `ae27de661` sets
`SOPHIA_ENABLE_DISPLAY_ONLY_SCANOUT=1` in the managed entry. Hagia was
`e02b88e6b` and Konche was `b1465600a`. The six client hashes matched
the review in Niltempus `da06920ec`.

- Run 9 upgraded from `niltempus-1e115aa4e0b5202087bd` with only the
  rendering card present. The switch reached Sophia. The guard armed
  without adding the account to the input group. Lock rejected the wrong
  password and accepted the right one. Normal logout returned 0. A second
  login ended by the emergency chord with status 130 and restored the
  console. Rollback restored the prior release, which logged in without
  the switch and exited cleanly.
- Run 10 loaded vkms alongside virtio-gpu before either login. The prior
  release left the console on vkms. The trial did too. These are different
  releases, so this comparison does not isolate the switch.

The Mini holds the receipts under
`~/.local/state/sophia/x13-guest-20270101/`. The SHA-256 digests of
the two verified checksum lists are

| File | Digest |
| --- | --- |
| `run9/SHA256SUMS` | `3357cea039fe33e0be0b888c212139b108967d80b5f6c8e753f33b63d34a0409` |
| `run10/SHA256SUMS` | `9d4f50a8f91e29a897d08c4ec25ed3465b64acee37ebcd596853cded978f5360` |

## Finding and resolution

In `run10/101-decoded.txt`, records 7 and 8 mark both heads ready.
Record 27 resolves two outputs. Record 31 reports
`GbmSurfaceUnavailable` on the second renderer's first request.
Record 38 refuses startup and records 41 and 73 resolve and commit a
single output. In `101-screens.txt`, virtio-gpu scans out Sophia's
3840×2160 frame while vkms still scans out the console's 1024×768
frame. Logout returned 0 and the groups drained.

The failure lies after display discovery and before a borrowed frame
reaches the display card. The first error alone cannot identify which
buffer layout failed last. In the native EGL renderer,
`output_candidates.rs` already offers XRGB8888 with linear usage and no
modifier list. In `candidates.rs`, `preferred_scanout_failure_detail`
can retain an earlier error across later attempts.

## Validation and remaining work

Keep [t552](../../../todo.md) open. Capture the failed allocation stage,
requested layout and available error number for each attempt before
changing the allocator. Verify a borrowed frame on the virtual card.
This run established single-screen recovery. It did not exercise import,
the first flip or its retry. The real AMD and DisplayLink pair, lock
coverage, unplug and reconnect still need the installed-session test.
