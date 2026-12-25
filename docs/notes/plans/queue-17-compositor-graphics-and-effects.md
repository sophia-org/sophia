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

**Scope review, 2026-12-24, at `ac174e802`.** This is a proposal. It
retires nothing until niltempus decides.

This task mixes transitions with effects that sample the scene.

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

**Proposed disposition.** Fold the transition parts into t285 and t287.
Retire the rest with t048. Modelling an effect protocol without an effect
or a client would only guess at its parameters.

**Reopening.** Use a fresh ID when a client names one effect. The model
and the effect then belong in one task. Its exit is under
[t048](#t048).

**Owner decision.** Retire this task as described? The recommendation is
yes.

### Original scope

Before broadening the shell schema with effects, model capability admission,
bounded parameters, supersession, Engine-clock cancellation, provider
absence/failure, deterministic fallback, and atomic multi-head presentation.

## t048

**Scope review, 2026-12-24, at `ac174e802`.** This is a proposal. It
retires nothing until niltempus decides.

| Original part | State |
| --- | --- |
| One transition on the Engine's clock | Superseded. `crates/sophia-engine/src/translation.rs` ships the position spring. [t285](bzofyaco-compositor-driven-transitions-for-wm-presentations-and-shell-components.md#t285) owns its extension to size, clip and opacity. |
| Direct-scanout fallback for transitions | Done for translation. `set_translation_motion_active` disables direct scanout during motion. |
| One scene-sampling effect | Not implemented, with no client. See [t047](#t047). |
| Registry and provider interface | Not implemented. One effect does not need either. The [graphics contract](../../compositor-graphics.md#visual-policy-and-effect-extensibility) keeps them as target architecture. |

`crates/sophia-engine/tests/translation.rs` covers retargeting, identical
requests, motion off, and output, epoch and size changes. Physical
acceptance of window translation is still open in its own contract. This
review does not claim it.

**Exit for a future effect.** A named client requests one effect, such as
blur behind its panel. Engine draws it as one built-in operator with
bounded parameters. Add a registry only when a second implementation
needs one. Tests must show:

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

**Owner decision.** Is background blur wanted now? If yes, name the client
and open one task with the exit above. If no, retire t048 with t047. The
recommendation is to retire both.

### Original scope

Implement one protocol-neutral Engine effect registry and private
build-linked provider seam. Prove one scene-sampling effect and one
Engine-clocked transition, including damage/pixel gates and direct-scanout
fallback. Do not expose shader programs or reopen frozen WM revision 3.

## t049

**Scope review, 2026-12-24, at `ac174e802`.** This is a proposal. It
promotes nothing and approves no component role.

| Original part | State | Evidence |
| --- | --- | --- |
| Generic target regions | Done. Content candidates carry bounded targets that become active only when presented. | `input/content_capture.rs`. Test: `exact_presented_target_activates_only_after_its_matching_release`. |
| Client-rasterized textures | Done through `ContentImage`. | `compositor_graphics.rs` and `output_composition.rs`. |
| Other drawing primitives | No measured need. [t050](#t050) already requires a workload and a fresh ID. | None requested by a current client. |
| Desktop background | Missing. Every shell layer is drawn after the application windows. | `LiveShellContentLayer` has Shell, Dock, Edge and Launcher. `output_composition.rs` appends them above applications. |

**Real gap.** No component can draw below applications.
[t109](1sxw3fyj-native-desktop-protocol-gaps-after-the-three-component-baseline.md#t109)
is complete, but its edge provider reserves work area, draws above the
dock and may take input. A background must do none of these.

No current client supplies a background. Hagia lists wallpaper as a wanted
session operation, which would trigger a change and not draw one.

Two costs need an answer before a role is designed:

- **Memory.** A 2560 × 1440 image at four bytes per pixel is 14.1 MiB. The
  [content limits](../../sophia-shell-files.md#content-limits) allow 4 MiB
  per resource, and 8 or 12 MiB resident for ordinary roles. With all four
  roles selected, their stores already reserve 53 of the shared 64 MiB.
- **Direct scanout.** `direct_scanout.rs` composes every frame that contains
  a `ContentImage`. A background hidden by an opaque fullscreen window
  must be removed from that frame's plan, or fullscreen applications lose
  direct scanout.

**Proposed scope.** Narrow this task to the background contract. Use one
grant, one full-output surface per output and discrete updates.

**Exit.** A minimal independent producer shows a still image on two
outputs. Tests cover:

- Applications, WM previews, other components and the lock cover all draw
  above it.
- It reserves no work area. Pointer input and focus behave as they do on
  an empty desktop.
- A missing or foreign grant is refused.
- Output resize, scale, removal and return use current geometry.
- Disconnect shows the plain fill and releases storage after retirement.
- Its memory limit is explicit and leaves the other roles' grants unchanged.
- An opaque fullscreen window keeps direct scanout.

**Smallest first test.** An Engine head-plan test with a background image
below one opaque fullscreen DMA-BUF window. The plan must omit the hidden
image and remain eligible for direct scanout. Shrink the window and the
image must return below it. This needs no protocol change.

**Owner decisions.**

1. Is a desktop image wanted now? If not, leave the task as a candidate.
   The recommendation is to wait for a named producer.
2. Would a plain colour from the profile be enough? That needs no client,
   role or image memory, and would replace this task.
3. If an image is wanted, choose the memory limit first. Decide whether
   the producer may send a smaller image for Engine to scale.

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
