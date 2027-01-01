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

The Linux build used for the focused checks is `5d37ec4965e8a46934d1ede96612cb59409af6a8`,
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

### Desktop image and missing-file control

On Crunch two disposable 1280 × 800 guests used the Niltempus
`b629c4c2a77c` package with the candidate Sophia executable and a
fixture profile. The first check assumed an opaque bar. Konche draws
the workspace labels, clock and icons on a transparent bar. That
assumption caused both first attempts to stop before a clean shutdown.
The revised check required marks in each of those three regions. It
kept the comparison below row 26 unchanged.

With a P6 fixture, all 990,720 pixels below the bar matched the file
at startup, after 30 seconds without input and after unlock. With a
missing file, all matched the configured `#142E50` instead. Session
reported `ppm-open` once in the missing-file guest. On both lock
screens all 1,024,000 pixels differed from the expected desktop
background. A separate byte comparison of the retained PPM
screen dumps confirmed the counts. Both revised runs drained and
powered down with Session status zero.

Crunch retains all four attempts under
`~/.local/state/sophia/development-evidence/t049-guest-5d37ec496/`.
The SHA-256 of the 49-file manifest is
`8fdc0581f0adff4bf79f05f1d55242112b203d1dea26306217dd21eeee06b621`.

### Package image preparation

The private Niltempus preview used an original SVG and produced P6
images with librsvg and Netpbm. The following two inputs passed the
same full-size scratch check.

| Pixel dimensions | File size | SHA-256 |
| --- | ---: | --- |
| 2560 × 1440 | 11,059,217 bytes | `0445943a18525e3f4b961f1d984c2e4a786bb4ef59578a4ff6f9c9bd149f95b7` |
| 1920 × 1080 | 6,220,817 bytes | `63f9dd29de566185410c04151ae7d3ee2a2d6a0bea7f7258f06f32fdb97874c4` |

The Mini retains the comparison under `package-check/` beside the
focused results. Its `SHA256SUMS` has SHA-256
`18e2c2b5ef9392771348d65a3300567a9aa3a9e4554f4899bfc23e50dc03a246`.
The full-size check used supplied output descriptors. The published
launcher package at `931b0d4cb` contains neither of these images.

### Connector selection on a GPU with an identity

The Niltempus preview at `122534f89` used a local Sophia pin for
`5d37ec496`. On a 2560 × 1440 virtual display, the rule for
`Virtual-1` produced the fallback colour. The rule for
`pci-0000:00:02.0/Virtual-1` produced the expected Strait image at
startup, after 30 seconds and after unlock. The lock covered the image.
Crunch retains both attempts in the same evidence directory under
`t049-preview-122534f/`. The SHA-256 of the 35-file manifest is
`20f558317c0faa6504031d1cdbc4c4408190b41fcabf4e1a245d926d9c92898b`.

The adopted head table already held the GPU-qualified connector key.
The lookup added a second prefix and passed the original key as the
short name. That explains why only the qualified rule worked. The
initial test supplied both forms separately and missed this mistake.
At `1d5ac4079` Session uses the stored key directly. It tries an exact
match first, then the part after the slash, then the wildcard. The
regression test starts with a single key, as the real head table does.

Two guests ran the complete private preview
`niltempus-218504a62a691e14718d` with this change and the same two P6
digests. The drive and comparison rules stayed fixed. Both the bare
name and the GPU-qualified name selected the correct picture. Every
pixel below the bar matched the 2560 × 1440 file at startup, after 30
seconds without input and after unlock. While locked, every pixel in
that area differed from the wallpaper. Neither guest logged a wallpaper
failure. Both exited with status zero and powered down.

### Independent pictures on two outputs

The same private preview ran once on two virtual cards, each with
one 1280 × 800 output. The profile selected a different fixture on
each connector. The check read each display separately at startup,
while locked and after unlock.

| Connector | Desktop comparison at startup and after unlock |
| --- | --- |
| `pci-0000:00:02.0/Virtual-1` | Every pixel below the bar matched `left.ppm`. |
| `pci-0000:00:10.0/Virtual-2` | Every pixel on the display matched `right.ppm`. |

Neither output showed the other picture. While locked all 1,024,000
pixels on each display differed from its picture. The guest logged no
wallpaper error, exited with status zero and powered down. The frozen
rules, profiles, connector reports and screen dumps for these three
runs are on Crunch in
`~/.local/state/sophia/development-evidence/t049-preview-1d5ac4079/`.
The SHA-256 of the 56-file manifest is
`fb7a8dfc0ffd916b2938204af2bf875b177d9506e14f2a10825a4277442f1000`.
The preview used a local pin for Sophia and injected input.

### Workspace checks

The first local layout check flagged two new test declarations inside
the source tree. The run at `9ec6ed145` was stopped. Both fixtures now
select test builds inside `tests/support`, like the Session harness.
At `5d37ec496` all 1,033 Rust test groups passed on Bean, with 12,444
tests passed and 421 ignored. Rust 1.101 Clippy then rejected three
constant-size chunk loops in the fixtures. That run exited with status
one. Its log has SHA-256
`3d84156dfb7c7b9723a8805f70d26d9781b824ec5e54a1e061e285e5169a67fd`.

The next candidate, `04dc9de37542bec14ec1bdc6be081828d8e4b994`,
tree `d7b1486ebad35902230890d1b0ea00343f9234e6`, uses four-byte
arrays in those tests and includes the [named bar guest](ldrcw6um-what-the-pull-path-ships-by-default-and-how-many-outputs-a-pull-bar-can-use.md#a-supervised-bar-on-a-named-output).
Its production sources, contracts and vendored SDKs are identical to
those at `5d37ec496`. Standalone workspace Clippy passed. We stopped
the full check after the connector failure in the desktop guest. The
first 142 groups reported 2,125 passes, 21 ignored tests and no
failures. The SHA-256 of the partial log is
`82f3775360048f7b5f3fe65995ddf9e5b0ad169df9329cef2d0be4483a1065c0`.

The next check used `1d5ac4079c1442de20a5e68c257020f8088be1ce`,
tree `1faef57fc8ec2266794d1d62fac124411f61caf3`. The focused Linux
Session build with pointer input enabled passed all 21 wallpaper
tests, including selection by bare name on a GPU-qualified head.
Ten neighbouring output checks passed. The supervised bar guest is
ignored in this invocation and has its own evidence above. Targeted
Clippy, formatting and the layout check passed on the Mini. The Mini
holds the focused logs in
`~/.local/state/sophia/t535-session.yDl66RYf/gate-1d5a/`. The SHA-256
of `focused-SHA256SUMS` is
`5af0ca060aa51c5d803394238abbc84d234cd5e9bdc8d38e93a7477267fc4d8b`.

On the same signed tree, strict workspace Clippy and a complete offline
`cargo xtask check` passed on Bean. The full check took 828 seconds.
The 1,033 Rust groups reported 12,445 passes, zero failures and 422
ignored tests. The 24 Python runs reported 285 passes and 21 skips.
The existing portal client deprecation and ring transport manifest
warnings remained. This host had no graphics device for buffer age,
GLX or EGL pixel checks and no direct scanout archive. The full log
has SHA-256
`02f78ea7f9ecb988c95c8e2fcf0a4678b20e2bc8fbaca2c401c91940659f67f5`.

### Saving the personal desktop file

The earlier P6 and exact-size checks above describe the first reader.
The [current reader](../../../crates/sophia-wallpaper/src/lib.rs) uses
`image` for PNG, JPEG and WebP, a restricted `resvg` renderer for plain
SVG, and a P6 reader. It scales off the owner thread. The new
[configuration file specification](../../config-files.md#packaged-desktops)
describes opt-in and per-output precedence.

On Crunch, three disposable Linux guests used Sophia
`eb88b786f4aa66c20f136ab6e28c0d0c9454ddbe` in place of the Sophia
programs in `niltempus-b629c4c2a77c0b78cbf5`. The first three attempts
stopped before Sophia started. The fixture called three file utilities
absent from the guest. The runner fixed that step, froze the same
acceptance rules again and kept all six attempts.

On one 1280 × 800 virtual output all nine combinations of PNG, JPEG
and SVG with fit, fill and stretch passed. The judge checked interior
pixels below the bar, excluding a 16-pixel boundary around colour
changes. The tolerance was one level per channel for PNG and SVG and
six for JPEG. No sampled pixel exceeded it. Omitting the mode selected
fill. The guests locked and unlocked, logged out successfully and
powered down.

Saving the personal `desktop.kdl` by rename changed the picture without
a reload action. Removing it brought back the packaged colour. One run
used no reload key and the bar started once. The personal shell setting
did not turn the packaged bar off. A bad mode and a truncated document
kept the preceding picture, including across an explicit reload in the
second run. The next valid save applied. Changing only the image at the
same path took effect on an explicit reload.

The 125 files in `t049-live-save-eb88b786f` under
`~/.local/state/sophia/development-evidence/` on Crunch have a
`SHA256SUMS` digest of
`9598a87c3445a73541448e6f6b5cedf4a0442ba0e845e370355ff2fb90b6b86b`.
These runs used a temporary home. They did not exercise a physical
display, the final package or a second monitor.

### Reload and control requests

The subsequent join at `4cfc1cb9b` preserves a pending control request
when a save is deferred. It settles the previous WM replacement before
starting another. Focused Linux runs passed 24 background tests, the
include watcher test, 179 desktop launch and reload tests with five
ignored, and six CLI tests. The first background run used a connector
the parser rejected. The first combined reload run lacked the helper
build environment for two tests. The counts above come from the
corrected runs. The earlier pixel guests did not test the later control
request changes.

### Linux verification and package preview

Bean ran strict workspace Clippy and the full offline `cargo xtask check`
on signed Sophia `4cfc1cb9b8c513415e4321cd150c6c4836c0fdaa`, tree
`3e7fdcc38786cd8e5835e1acc35e75359ca9d542`. Both exited zero. The
1,039 Rust test groups recorded 12,504 passes, no failures and 422
ignored. The 24 Python runs reported 306 tests including 21 skipped.
All five watcher tests and the include-change test passed on Linux.
The atomic replacement test needs Linux inotify and failed on macOS,
where the other 248 configuration and image tests passed.

The portal deprecation and SDK manifest warnings remain. Bean had no
device for buffer age or GLX and EGL pixel proofs. The direct scanout
archive was absent. The [later pointer tests](ulo6gcgm-how-bar-input-and-button-releases-survive-a-new-picture.md#interruption-and-backpressure)
had their own focused run. The Mini holds copies of the Linux logs under
`~/.local/state/sophia/t535-p5.8yCdWWik/t049/gate.aDTpXSJf`.

| File | SHA-256 |
| --- | --- |
| `gate.log` | `a8765b675cb3388919b74a5575936ddd3b433abbcc37037353a46306498259b8` |
| `clippy.log` | `ef8074e623b80e52bfac2a3d0b35f811fc7dea837e9b76806e42ad16b6063f4c` |

Crunch built `niltempus-eb96d78f67c086fa79b7` from Niltempus
`3dbd54cad` with an unsigned local pin to this Sophia revision.
At 2560 × 1440 an older personal file with no wallpaper rule left
the packaged picture unchanged, including after an explicit reload.
Adding a rule applied it on save and removing it restored the packaged
picture. Four changes under lock covered JPEG fill, an invalid mode,
SVG stretch and deletion. Neither wallpaper was visible while locked.
Unlock showed the expected picture each time.

The first run passed the wallpaper checks then failed to show a native
window. After three diagnostic runs, the wallpaper-only repeat exited
cleanly. All five runs are retained. The [native window and logout
findings](uen9g46f-which-linux-dependencies-block-a-portable-sophia-session.md#large-native-windows-and-logout-charges)
remain open. The `SHA256SUMS` digest for the 130 files in
`t049-preview-4cfc1cb9b` on Crunch is
`0e89c2f9d8a4b7a43bd0c5feaa425c6c5b25c82f2518b19aa4ad20c297b75740`.

## Finding and resolution

The current and replacement images share one account separate from
shell memory. With room for two copies, an unreadable replacement at
the same path leaves the last good image visible. One 4K image fits
but two do not. Session switches to the solid colour so the displayed
copy can retire before retrying. A failed read then leaves the colour.
A single slow read can hold up all following file loads. The worker
does not interrupt a stalled filesystem operation.

## Fallback on one of two unequal outputs

On 2027-01-01 the Crunch guest ran the desktop from
`niltempus-8f8563a5b13458386d53` with Sophia `3e5a9e649`. One virtual
card drove Virtual-1 at 1280×800 and Virtual-2 at 1920×1080. The guest
user's settings selected a different PNG for each. Only the path on
Virtual-2 changed, to a missing absolute path with fill `#142E50`.
The first settings file was then restored in the same login.

Below the 26 bar rows, output 1 stayed byte-identical across 48
samples and five saved stages. Two samples three seconds apart on
output 2 showed exactly the configured fill. Session logged one
`sophia_wallpaper schema=1 output=2 status=unavailable reason=ppm-open`.
After restoration two samples matched the original picture on output
2 byte for byte. The bar was present only on output 1. The test
excluded the top 26 rows on both outputs.

The guest exited normally, drained the application groups and left no
child. The 31 files listed by `w3p7-t049-two/SHA256SUMS` on Crunch
verified. The manifest's SHA-256 is
`3d48110f97bd6b6f5ff58934ffdf8b5a515c3f04f964c30a0436a045be6e6d31`.
This tests a change of path. A file that becomes unreadable in place
uses the separate retention rule above.

## Validation and remaining work

The [Linux wallpaper exit](../plans/queue-17-compositor-graphics-and-effects.md#t049)
still needs removal, return, resize, scale, lock and unlock checks
on the selected package. Verify that an opaque
fullscreen client remains eligible for direct scanout and that the
image returns below a smaller window. An ARGB buffer at full layer
opacity does not establish that every pixel is opaque. Measure GPU
retention and idle presentation on hardware.

## Connections

The [release plan](../plans/queue-01-critical-path.md#linux-acceptance)
tracks the desktop check. The [launcher package](c6z62h49-native-launcher-sdk-audit-exposes-timing-and-generation-assumptions.md#konche-in-both-roles-on-niltempus-master)
predates these settings.
