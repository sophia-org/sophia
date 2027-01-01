---
id: queue-17
date: 2026-09-06
kind: plan
tags: [plan, milestone]
---
# Compositor graphics and effects

This plan retains the scope, constraints, and task details from the roadmap
cutover. Task status and order live only in [todo.md](../../../todo.md)
and the [monthly completion history](../../../done.md). Follow the
[work-tracking contract](../../work-tracking.md).
Historical candidate identities in the details require revalidation before use.

[Parent scope](queue-12-candidate-queue.md).



## t047

**Cancelled by niltempus on 2026-12-27, not done.** No client asks for blur. The review below stays for a later decision.

**Decision, 2026-12-24.** Implement configurable background blur, off by
default. The Engine samples the scene and retains the pixels. Keep
transition work under t285 and t287. Blur is the reference effect for
[t048](#t048).

**Source review at `ac174e802`.**

| Original part | Current owner or state |
| --- | --- |
| Transition parameters, replacement and Engine clock | [t285](bzofyaco-compositor-driven-transitions-for-wm-presentations-and-shell-components.md#t285) defines them. Window translation already runs on the Engine's clock under its [contract](../../window-transitions.md). |
| Transition fallback | t285 snaps to the target when a change exceeds its budget or motion is reduced. |
| Shell capability for transitions | [t287](bzofyaco-compositor-driven-transitions-for-wm-presentations-and-shell-components.md#t287). |
| Transitions across several heads | t285 samples one progress by time. Input, receipts and ghosts remain open in that plan. |
| Scene-sampling effects | Not implemented. The Rust crates contain no blur, effect registry or effect provider. The shell schema has an `effect_mask` field that must be zero. |

niltempus approved the engine shape for t285 on 2026-10-02. That did not
approve capability bits, the open semantics or replacing the existing
translation.

**Driving client.** None. Lom `dd1f45a`, Provlita `01035e6` and Bemenu
`c501482` do not request blur. Narthex `11eb033` mentions it only to
explain why Engine must own it.

**Exit.** Define the allowed region, radius, cost limits, supersession
and fallback. Keep protected content out of sampling. Compare the same
scene with blur disabled and enabled, recording GPU time, damage and
direct scanout eligibility. Inactive blur must leave direct scanout
available. Measure GPU cost before considering broader enablement.
Use the [pixel and damage tests](#t048) for the first implementation.

### Original scope

Before broadening the shell schema with effects, model capability admission,
bounded parameters, supersession, Engine-clock cancellation, provider
absence/failure, deterministic fallback, and atomic multi-head presentation.

## t048

**Cancelled by niltempus on 2026-12-27, not done**, together with [t047](#t047), its reference effect.

**Decision, 2026-12-24.** Allow independently developed effect providers
to describe effects through a bounded, versioned 9P interface. Session
admits providers. The Engine controls rendering, GPU memory,
synchronization and protection of scene content. Providers receive no
framebuffer access and cannot submit renderer programs. This replaces
the original build-linked-only proposal below.

**Source review at `ac174e802`.**

| Original part | State |
| --- | --- |
| One transition on the Engine's clock | Superseded. `crates/sophia-engine/src/translation.rs` ships the position spring. [t285](bzofyaco-compositor-driven-transitions-for-wm-presentations-and-shell-components.md#t285) owns its extension to size, clip and opacity. |
| Direct-scanout fallback for transitions | Done for translation. `set_translation_motion_active` disables direct scanout during motion. |
| One scene-sampling effect | Not implemented, with no client. See [t047](#t047). |
| Registry and provider interface | Still to implement. See the [graphics design](../../compositor-graphics.md#visual-policy-and-effect-extensibility). |

`crates/sophia-engine/tests/translation.rs` covers retargeting, identical
requests, motion off, and output, epoch and size changes. Physical
acceptance of window translation is still open in its own contract. This
review does not claim it.

**Exit.** Define admission, version negotiation, request limits,
revocation and recovery on the shared 9P core. Update the contract,
fixtures and both SDKs together. Exercise [blur](#t047) through an
independent provider. Test refusal of oversized or unauthorized work,
provider stalls and restart under load. Verify the following properties.

- CPU reference pixels, and native pixels within a stated tolerance.
- Damage below the effect grows by its sampling radius. Unrelated damage
  does not repaint it.
- A frame containing the effect is composed. Direct scanout becomes
  eligible again after removal.
- An unavailable or failed effect draws the declared legible fallback.
- Every mirrored head shows the effect or every head shows the fallback.
- The client never receives sampled pixels.
- A locked output draws only the lock cover.

**Smallest first test.** A CPU head plan with a two-colour scene and one
blurred rectangle. Change one pixel just outside the rectangle but inside
the sampling radius. The edge inside must repaint, and pixels beyond the
radius must not change.

### Original scope

Implement one protocol-neutral Engine effect registry and private
build-linked provider seam. Prove one scene-sampling effect and one
Engine-clocked transition, including damage/pixel gates and direct-scanout
fallback. Do not expose shader programs or reopen frozen WM revision 3.

## t049

**Decision, 2026-12-24.** Support an independent background provider with
separate settings for each output. Start with solid colours and static
wallpapers. Follow with slideshows and animated or procedural backgrounds.
Use the configured solid colour if the provider fails.

**Linux 0.1 scope, 2026-12-31.** Mason included wallpaper in the
[release](queue-01-critical-path.md#linux-acceptance). Start with a static
image and a solid fallback for each logical output. Keep the provider
independent of the bar and window manager. A still image needs no periodic
updates. Slideshows, animation and procedural backgrounds can follow
after 0.1.

**Implementation, 2026-12-31.** Session reads a [static image](../../configuration.md#static-wallpaper)
from the committed desktop profile. The loader has no role endpoint
or grant. The bar and WM cannot submit a wallpaper. The
[reload and output tests](../investigations/8tjtezjh-how-session-keeps-a-static-wallpaper-through-reload-and-output-replacement.md)
cover the independent pixel account and replacement. Keep the two-head
desktop run and physical scanout check in the exit below.

**Source review at `ac174e802`.**

| Original part | State | Evidence |
| --- | --- | --- |
| Generic target regions | Done. Content candidates carry bounded targets that become active only when presented. | `input/content_capture.rs`. Test: `exact_presented_target_activates_only_after_its_matching_release`. |
| Client-rasterized textures | Done through `ContentImage`. | `compositor_graphics.rs` and `output_composition.rs`. |
| Other drawing primitives | No measured need. [t050](#t050) already requires a workload and a fresh ID. | None requested by a current client. |
| Desktop background | Missing. Every shell layer is drawn after the application windows. | `LiveShellContentLayer` has Shell, Dock, Edge and Launcher. `output_composition.rs` appends them above applications. |

**Gap at that revision.** No component could draw below applications.
[t109](1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t109)
is complete, but its edge provider reserves work area, draws above the
dock and may take input. A background must do none of these.

Hagia proposed a session operation to request a change. Session now
selects and loads the image independently of the WM.

Two costs need an answer before a role is designed:

- **Memory.** A 2560 × 1440 image at four bytes per pixel is 14.1 MiB. The
  [content limits](../../sophia-shell-files.md#content-limits) allow 4 MiB
  per resource, and 8 or 12 MiB resident for ordinary roles. With all four
  roles selected, their stores already reserve 53 of the shared 64 MiB.
- **Direct scanout.** `direct_scanout.rs` composes every frame that contains
  a `ContentImage`. A background hidden by an opaque fullscreen window
  must be removed from that frame's plan, or fullscreen applications lose
  direct scanout.

### Static image budget for Linux 0.1

Use the [Session wallpaper budget](../../configuration.md#static-wallpaper) for the Linux desktop. Session chooses the
source for each logical output and owns one pixel account across reloads
and changes of layout. Keep that account separate from the shell. Charge
the full, tightly packed image before allocating it. An output and its
mirrors share the same immutable CPU pixels.

| Storage for two logical outputs | Bytes |
| --- | ---: |
| 2560 × 1440 at four bytes a pixel | 14,745,600 |
| 1920 × 1080 at four bytes a pixel | 8,294,400 |
| Both images plus both replacements | 46,080,000 |
| Wallpaper pixel limit of 44 MiB | 46,137,344 |
| Two paired bar sources and a launcher, including destinations | 54,579,200 |
| Both wallpaper generations and that shell reservation | 100,659,200 |

The last row counts actual image bytes in this example. The shell's
separate 64 MiB limit leaves 12,529,664 bytes for other shell work.
The bar calculation uses five extents per output and the launcher uses
three. Each 4 MiB extent costs 4,198,400 bytes under the
[transfer accounting rule](../../../crates/sophia-runtime/src/private_transfer.rs).
Neither total includes decoding, metadata or GPU storage.

Allow one load at a time. Keep at most two full images per output,
including any being filled or still used by a renderer. Keep only the
latest pending request if another arrives. The final reader releases
the charge. Removing an output or changing a setting cannot reset the
account. Reserve room for the configured solid fill first. An opaque
one-pixel fill needs four bytes per logical output. If an image cannot
fit, the fill must still work. Bound encoded input and decoder scratch
separately before enabling file loading. Never poll for a new frame on
a timer.

On two physical heads the renderer can use up to three
[target slots](../../../crates/sophia-renderer-native-egl/src/gbm_platform/scanout/context.rs)
per head. Each has a [texture cache](../../../crates/sophia-renderer-native-egl/src/gl/cpu_cache.rs)
shared by CPU layers, with limits of 32 entries and 64 MiB. A copy of
each wallpaper in every slot would occupy 69,120,000 bytes for one
generation, twice that for two. Measure actual uploads and retention.
These estimates exclude temporary uploads, scanout buffers, driver
overhead and overlap during a topology change.

A fullscreen client can hide the image only when the layer covers the
head and the exact buffer proves opacity. Test a single matching XRGB
DMA-BUF against ARGB at full layer opacity, an ambiguous source and a
retained renderer image. The latter three must keep the background.
Cover the transition back to composition and verify that the pixels
reappear after a resize.

The [live-save check](../investigations/8tjtezjh-how-session-keeps-a-static-wallpaper-through-reload-and-output-replacement.md#saving-the-personal-desktop-file)
covers a packaged profile that opts in to personal changes. Repeat it on
the selected package. Keep image file replacement at a fixed path separate
from saving the desktop settings.

**Linux 0.1 exit.** Demonstrate separate static images on two outputs.
Set explicit memory and update limits before choosing the image transfer
mechanism. Account for the visible images and replacements awaiting
retirement alongside the configured bar and launcher.
Keep the other roles' grants unchanged. Verify the following cases.

- The background sits below applications and shell content, reserves no
  work area and takes no input or focus. Refuse missing and foreign grants.
- Resize, scale changes, removal and return use the current output geometry.
- Omit fully obscured backgrounds from rendering. An opaque fullscreen
  window retains direct scanout eligibility. Shrinking it reveals the
  image again. A locked output shows only the lock cover and its content.
  Check that the static background causes no periodic presentation.
- A provider crash restores the configured fill and releases storage
  after retirement.

**Smallest first test.** An Engine head-plan test with a background image
below one opaque fullscreen DMA-BUF window. The plan must omit the hidden
image and remain eligible for direct scanout. Shrink the window and the
image must return below it. This needs no protocol change.

Future animation must pause while hidden or locked and resume only on
a visible output.

### Original scope

Settle remaining display-list vocabulary from a driving client: generic
target regions, desktop background, and only measured additions beyond
client-rasterized textures.

Background work means an authorized placement/lifetime contract, not a wallpaper
application or a new drawing primitive for images clients can rasterize. Reuse
t109 admission and existing content resource owners. Exit: below-application
placement, output/topology replacement, denied/foreign grants, input exclusion,
bounded ownership and disconnect/retirement tests with a minimal producer.

## t050

Keep these rendering ideas in the plan. When a measurement justifies one,
open a separate task with a fresh ID, the workload, observed cost or defect
and a measurable exit. Keep t050 as the reference for the original group.

- Bound raster storage.
- Improve filtering when scaling up.
- Blend and apply opacity in linear light.
- Handle mode changes on mirrored outputs.
- Size raster work to the presented extent.
- Pool CPU GBM buffers.
- Configure semantic cursor themes, nominal size, named shapes, hotspots
  and deterministic fallback. Pin the same theme and size across comparison
  profiles.
- Measure contention between concurrent producers.
- Clone scanout across outputs with matching modes.

Cross-drawable `CopyArea` (done 2026-09-24): a copy from a pixmap into a
window, which is how every double-buffered client presents, poisoned the
window's density journal as `UnsupportedCrossDrawableCopy`. It is now
journaled as the source pixels it wrote, inside the source's bounds, under
PutImage's retention rule, so an unconditional copy replays exactly and
anything else is still refused. Red first:
`a_copy_from_a_pixmap_replays_the_pixels_it_carried` in
`x11_wire/replay_stacking.rs` fell back before and replays exactly after.

## t392

A presentation receipt for one logical output can arrive before its second
head shows the candidate. In the mirrored fixture at `7a206be4d`,
`a_projection_between_sibling_flips_issues_the_receipt_early` observes a
receipt after only the primary flips. The fixture supplies flips. It does
not show how often this happens on hardware.

Trace the production retirement and publication paths separately. A primary
head snapshot can establish what that head shows. It cannot establish that
the mirror group has finished. Check ordinary components independently of
the [background omission rule](#t049).

**Exit.** Define when an output-wide receipt is owed. Drive both flip
orders, a missing sibling, a head replacement with the same output ID and
a repaint on an unrelated output. Require the exact grant, candidate and
resource generations on every current head before claiming presentation
on all heads. Check removal against newer frames on every head. Test that
supersession and topology changes settle pending work without leaking a
retirement claim. Keep single-head receipt timing unchanged.

## t395

Changing which connector is primary can leave it later in the head table.
The target list follows table order and the frame list starts with the
primary. Pairing them by index can reject a visible tab bar and a Session
notice on mirrors of unequal size. The fixture at `74f277c5d` reproduces
both refusals with supplied flips.

**Exit.** Check each enabled head against its own retired frame. Exercise
both primary choices and both flip orders with equal and unequal sizes.
A missing frame or an empty output must fail the check. Ignore disabled
heads and heads of other outputs. Preserve primary-first observations for
existing callers and keep [receipt timing](#t392) separate.

At `6b5bba6f6` both checks visit each enabled head with its own frame.
Restoring positional pairing broke both unequal-size cases. Allowing
a missing frame broke the head-table test. Bean passed the workspace
check at `bd838302d`. The signed record is `bean-mirrors.EsaPTMAr`,
manifest prefix `7b98c0bbfc61`. These tests supply retired frames.
They establish no physical display behaviour.

## t476

Direct scanout shows a client's own buffer on the primary plane. It is off
unless a session sets `SOPHIA_ENABLE_DIRECT_SCANOUT=1`, and stays off until all
of this holds, each shown by a test on real buffers:

- The renderer and the screen each own the handles they close. Retiring a
  directly shown image leaves every handle of the renderer valid.
- One client buffer can be composed, shown directly and composed again, in any
  order and on every output, with the pixels compared after each change.
- The client ends, or its buffer is replaced, while the image is on the screen:
  the image stays whole until the next one has replaced it, and then nothing of
  the buffer is left open.
- A refused direct image is composed instead and leaves no handle behind.
- The hardware smoke test passes the renderer's images to the screen in the same
  way as a session, by `shares_kms_drm_file`.

The handle tests need only a render node. Showing the image needs a run on a real
screen, on each graphics driver the switch is offered for.
