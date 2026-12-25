---
id: cdgeu3t3
date: 2026-12-25
kind: investigation
status: investigating
tags: [investigation]
---
# Running the portable Sophia scene on macOS and PureDarwin ARM64

## Current resumption

The native half-hour CPU measurement is complete on the M4 Pro. The guest
framebuffer and virtual input checks below cover the macOS-built ARM64 scene
on PureDarwin. Before admitting an untrusted client, agree on t378/t379 file
ownership and the candidate revision with the Linux lead, then establish peer
lifetime, descriptor custody and buffer immutability on Darwin.

## Question

How much of the desktop can be developed and timed on the Mac mini while keeping the path to a native PureDarwin host testable?

## Evidence

The Mini and Crunch used the same signed changes f65587402 and 546913619 on 87cca80a5. The Mini ran macOS 27.2.1 on Apple M4 Pro, with SDK 27.3 and Rust 1.96.1. On the Mini, run the checks in this order from the checkout.

```sh
tools/darwin/run check
tools/darwin/run bench 5
tools/darwin/run guest
```

The first command builds a selected native subset and checks the hidden AppKit window. The second measures two synthetic 640 by 360 outputs per pair. The third uses QEMU with HVF and a private disk copy. Its dependencies include Homebrew bash and flock for cargo-slot, libxkbcommon, Python with hashlib.file_digest, QEMU, mtools and e2fsprogs. The guest uses the [minimal ARM64 virt image](https://github.com/PureDarwin/PureDarwin/releases/tag/v2026.12.1), [kernel fix](https://github.com/PureDarwin/PureDarwin/releases/tag/v2026.12.1-kernel-fix) and [PDGOP](https://github.com/PureDarwin/PureDarwin/tree/v2026.12.1/src/Libraries/PDGOP). The driver verifies downloads before use. The initial TCG boot failed a kernel VARANGE assertion.

Mini evidence lives under ~/.local/state/sophia-mini. The check-hidden log contains 438 selected test passes and the hidden-window check. In bench1.json through bench3.json, the pair p95 was 322, 321 and 321 microseconds. A one-microsecond limit failed as expected in reject. The short runs preceded synchronization of the signed commits. Their release binary hash matched the later build. The CPU test includes periodic full redraw comparisons. Pacing sleeps affect wall time and CPU utilization. The per-pair histogram excludes them and caps buckets at 10,000 microseconds.

The pd/peer-2 log records a Darwin 25.5.0 ARM64_VIRT boot. The macOS-built scene ran inside PureDarwin and wrote through a guest framebuffer helper. A virtual USB Space key changed the focus. Both sampled regions matched the expected 640 by 360 RGB image on the 1280 by 800 surface. No host input injection was used.

## Finding and resolution

The portable core can reconcile geometry, hit-test, update focus and compose CPU pixels under both systems. AppKit hosts the Mac demonstration. The guest uses its own display and input paths. Neither result establishes a complete desktop or a bare-metal driver.

## Native half-hour timing, 25 December 2026

From 17:51 to 18:21 UTC, Mini ran the native CPU scene at
`546913619b5f43575df79388a08bc617790b09c8`. The release executable's
SHA-256 was `cf788f75bee039c211ded5f9eddcc0781d314c77387c45eafa5b37f3875694c0`.

| Elapsed | Timed output pairs | Checked frames | Pair p50 | Pair p95 | Slowest pair | Accepted |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| 1,800,020 ms | 2,595,207 | 1,522 | 266 µs | 324 µs | 2,127 µs | true |

The first 128 pairs checked both outputs against full redraws. During timing,
633 more pairs underwent the same check, accounting for the other 1,266
checked frames. The histogram counts only the timed pairs. The handoff's
expected count of 256 covered initialization alone.

The timing wrapper recorded 1,800.14 seconds wall time, 665.85 seconds user
CPU, 1.96 seconds system CPU and 7,094,272 bytes maximum resident set size.
The original timestamps, JSON and metrics are under
`~/.local/state/sophia-mini/long-546913619/`. The launcher left all four
files. Mini generated `SHA256SUMS` after completion and verified all four
entries with `shasum -a 256 -c SHA256SUMS`. The manifest's SHA-256 is
`88593ea733d99459b8a809fafb8da63f94d65da87c9aea05bf8700305567dfeb`.

## Validation and remaining work

Crunch owns the Linux gate at the timed revision. Its earlier targeted
checks are under `~/.local/state/t331/t018-87cca80a5` on Crunch.
Native desktop presentation, GPU timing, client isolation and physical
device acceptance each require separate evidence.

## Connections

Review t378 and t379 before expanding the client boundary. The local socket probe returned errno 43 for SOCK_SEQPACKET and succeeded at reading the peer PID for a same-process stream. These results leave peer lifetime, descriptor custody and immutable buffers unproved. Keep the shared 9P contract and existing isolation checks intact.
