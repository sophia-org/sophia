---
id: 8tjtezjh
date: 2026-12-31
kind: investigation
status: investigating
tags: [investigation, graphics, session]
---
# How Session keeps a static wallpaper through reload and output replacement

## Question

Can the user change an image on one output while an older picture is
still being displayed, without delaying desktop input or charging the
shell for a second set of pixels?

## Evidence

The Linux candidate is `5d37ec4965e8a46934d1ede96612cb59409af6a8`,
tree `39fdfe32b11e231ea5b4e8327fdfefb6f88c707b`, based on
`164a19669`. The [settings](../../configuration.md#static-wallpaper)
belong to Session. A desktop profile can select a regular P6 file, a
solid colour or both. The normal native session chooses the primary
connector of each committed mirror group. The bar and window manager
receive neither a filename nor an input target for the background.

### Ownership and retirement

A file gets a reservation for the output extent before decoding.
The reader checks the dimensions against that reservation. A 1 × 4
file cannot satisfy a 2 × 2 reservation even though both need 16 bytes.
The only image that stretches to the output is a one-pixel solid.

The backend checks the output, owner, generation and revision when
installing an image. On a topology change it also checks the primary
and the set of enabled heads. A replacement with the same dimensions
but a different head exposed two bugs. Rebind kept the previous
image and resume could show it in the first frame. The staged copy
now drops an image whose mapping cannot be verified. The live copy
survives a failed preparation. After adoption the backend filters the
committed entries again before composing. Session can reapply a
retained choice after rollback.

A renderer holding the last copy can outlive the output. When that
copy goes away it releases its pixels and budget before notifying
Session. Two lowered mirrors exercised this path on Linux. Releasing
the first did not signal. Releasing the second produced one event and
the budget was reusable. The damage history still existed.

The backend checks ran in an x86-64 Linux guest with software emulation.
The final group at `2ed501fc5` passed 47 tests. The Mini retains the
logs, bundles and checksums under
`~/.local/state/sophia/t535-p5.8yCdWWik/t049/`. The SHA-256 of
`wake/SHA256SUMS` is
`82d23e89d318a55236f8818e1d98034378204ee4b1240001dd761b1f1c448f0d`.

### Loading and reloading

A single worker reads the chosen file and signals after returning its
result. A completed read belongs to its original target and revision.
The owner ignores results for a departed output or a superseded
setting. Installing changed pixels wakes the ordinary repaint path.
An idle test made 100 more passes without another notification or
revision change. The tests also installed a result under the lock and
checked that the cover survived until unlock.

Two [Session tests](../../../crates/sophia-session/tests/support/background.rs)
first failed with the previous reload rules.

- A keybinding change and a file replacement at the same path in one
  reload left the old image in place. Applied, unchanged and
  restart-required reloads now request a reread. Declined and deferred
  changes leave the selection alone.
- A 3840 × 2160 image left too little room for a 2560 × 1440
  neighbour. When the large output changed to a solid colour, the
  smaller one stayed on its fallback. Session now reconsiders a missing
  image on the next committed selection. For a temporary shortage it
  keeps the newest request pending until old copies retire.

The 20 wallpaper tests passed in the native Session build and again
with `experimental-target-pointer`. Ten neighbouring output tests
passed in the latter build. Both passed strict targeted Clippy. These
tests were cross-built on the Mini and run on Crunch in a private Linux
namespace. The two profile tests passed on the Mini.

### Full-size inputs

A separate scratch test on the same source added one fixture and used
two supplied outputs. It read the proposed static artwork at both
sizes through the profile parser and Session reader. It compared every
decoded pixel against the source RGB triples and checked opaque alpha.
It retained both originals during an applied reload, then dropped the
old copies and removed both settings.

| Point in the test | Charged CPU pixels including both fills |
| --- | ---: |
| 2560 × 1440 and 1920 × 1080 installed | 23,040,008 bytes |
| Originals and replacements held together | 46,080,008 bytes |
| Old frames released | 23,040,008 bytes |
| Both settings removed | 0 bytes |

The limit is 46,137,344 bytes. These numbers exclude the decoder's
scratch space, metadata and GPU allocations. This test supplied images
rendered from the same SVG at different sizes. The small output test
used different images to check routing. Neither test drives a monitor.

The Mini retains the focused results and scratch test in
`~/.local/state/sophia/t535-session.yDl66RYf/t049-join/`.
The SHA-256 of `SHA256SUMS` is
`c10de9f67f13c37be05cf6d5eefe53feffefb36e9858ed4242577ad7370f1732`.

## Finding and resolution

The current and replacement images share one account separate from
shell memory. With room for two copies, an unreadable replacement at
the same path leaves the last good image visible. One 4K image fits
but two do not. Session switches to the solid colour so the displayed
copy can retire before retrying. A failed read then leaves the colour.
A single slow read can hold up all following file loads. The worker
does not interrupt a stalled filesystem operation.

## Validation and remaining work

The [Linux wallpaper exit](../plans/queue-17-compositor-graphics-and-effects.md#t049)
still requires a two-output desktop. Check removal, return, resize,
scale, lock and unlock on the selected package. Verify that an opaque
fullscreen client remains eligible for direct scanout and that the
image returns below a smaller window. An ARGB buffer at full layer
opacity does not establish that every pixel is opaque. Measure GPU
retention and idle presentation on hardware.

## Connections

The [release plan](../plans/queue-01-critical-path.md#linux-acceptance)
tracks the desktop check. The [launcher package](c6z62h49-native-launcher-sdk-audit-exposes-timing-and-generation-assumptions.md#konche-in-both-roles-on-niltempus-master)
predates these settings.
