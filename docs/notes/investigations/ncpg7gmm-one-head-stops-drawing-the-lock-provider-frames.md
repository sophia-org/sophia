---
id: ncpg7gmm
date: 2026-10-05
kind: investigation
status: investigating
tags: [investigation, lock, session, diagnostics]
---
# One head stops drawing the lock provider's frames

## Question

Why did one of two heads stop showing new lock frames for six hours while the
other kept animating, with no error record, until the session was unlocked?

## Evidence

Read-only evidence is under
`~/.local/state/sophia/development-evidence/dp2-frozen-lock-20261005/`
(`SUMMARY.txt`, thread samples and the operator's kernel-stack capture). The
operator's desktop, running Sophia ba763f0c4, locked at 22:42 local on 2026-10-04
with the kleis provider.
The ratio of composed target pixels to composed frames in
`sophia_live_render_work` was the mean of both heads until about 00:04, exactly
DP-1's 2560x1440 from about 00:06 to 06:15, and DP-2's 1920x1080 again after the
06:23 unlock. DP-2 therefore composed no frame for six hours; DP-1 composed at
about 58 per second throughout. No thread of Sophia or kleis was in a DRM, fence
or GPU wait. Per-output present records had been suppressed by the record budget.

Lock frames follow a handshake per allocation: the provider demands a frame,
Session permits it only while that allocation has no candidate in flight, the
provider sends a candidate, and Session reports Presented only after every head
retired that exact candidate. Neither side has a timeout, and Session drops a
command silently when the provider's command queue is full. Any lost step
leaves that allocation idle until the next lock or connection, which matches
the recovery at unlock. The candidates are a dropped permit or outcome, an
in-flight candidate that never retires on its head, a frame admitted but never
rendered, and the provider marking the output blocked. None is established.

## t308

1. Record every command the lock provider queue drops, by kind, so a lost permit
   or outcome is never silent.
2. Behind a default-off opt-in, sample each allocation's pacing: lock and
   connection identity, allocation generation, output, held demand, in-flight
   candidate generation, and saturating counts of demands, permits, candidates
   and outcomes. Count only events of the current lock, connection and
   allocation generation, keep only allocations the current lock object names,
   and bound the rest with an explicit untracked count. A repeated in-flight
   generation, an idle allocation with drops, and an idle allocation without
   them then name different causes.
3. Reproduce the stall under the opt-in, or capture it on the operator's
   desktop, before changing pacing. A repair needs a regression that fails
   without it and keeps presentation pacing the provider at its slowest head.

Task state and execution order live in [todo.md](../../../todo.md).

## Current resumption, December 10

On Crunch the lock covered both heads. The Radeon Dell continued animating
and showed the color change during password entry. The iGPU Dell stayed on its
last lock frame. Its next recorded presentation came 73.966 seconds later,
14 ms after unlock. Both displays returned to the desktop. This login recorded
per-head completions but lacked the per-allocation pacing sample.

A two-device QEMU guest running the installed Sophia and Kleis executables
reproduced the single frozen output with CPU-rendered Matrix frames. Across
two boots, output 1 stopped after three presentations and output 2 stopped
after 21, respectively. The other output passed 2,600 presentations in each
run. All issued demands on the affected allocation had reached Presented.
Kleis reported blocking that allocation after an upload refusal. A third boot
printed the reason carried by ResourceStatus: 6 (budget). This refusal happens
before the next FrameDemand. The rejected-candidate counter stayed at zero.

In a guest-only Kleis experiment, an accepted image occupied one negotiated
resource slot until ResourceReleased. Kleis deferred its next image offer when
all four slots were occupied and continued processing the other events. Both
outputs advanced in every five-second interval for a minute, reaching 1,962
and 1,976 presentations. A second boot showed the configured password-entry
color on all pixels of both virtual outputs and unlocked successfully.

Kleis commit 192c6cb on `master` implements connection-local accounting. The
scripted peer held retired images across unlock and relock and supplied both
a wrong-generation and a duplicate release. The old build sent an offer
early. The candidate waited for a matching release. Its packaged executable
advanced both guest heads for over a minute and showed the entry color across
both scanouts in the unlock run.

On the physical dual-GPU desktop the operator confirmed the rain and password-entry color on both monitors and a successful unlock. The provider executable
matched the tested package. During 77.889 seconds of confirmed lock coverage,
the Radeon Dell recorded 2,998 kernel-timestamped frame completions and the
iGPU Dell recorded 3,110. Both advanced in every five-second interval of the
first minute. After unlock, their first completions arrived at 12 ms and 13 ms
respectively. The physical receipt is in
`~/.local/state/t331/t308-credit-release-LCSdl5eg/`.

Desktop integration commit de4ba2f pins that Kleis revision. Greetd now selects
`niltempus-32445029ea6e3008a443`. Its rollback target is
`niltempus-cc6897937f9b06bf1184`. Kleis is the only executable that differs
between those releases. Its installed SHA-256 matches the provider tested on
both Dells. After activation, all installed checksums matched the sealed
package, the native policy executables verified, and the desktop profile and
all 22 login arguments passed preflight. The activation command and package
comparison are in `~/.local/state/t331/kleis-promotion-7SrTA7iA/`.

The physical timing and guest receipts are under
`~/.local/state/t331/live-recovery-KYLWIylB/locked-freeze/` and
`~/.local/state/t331/t308-dual-0nkcozxf/`. The guest used two virtio graphics
devices at 1280×800. The physical rejection reason remains unobserved.

## Connections

- [Session lock rendering and latency plan](../plans/qrstyyjn-restore-lock-animation-and-input-responsiveness.md)
  introduced the provider's frame pacing.
