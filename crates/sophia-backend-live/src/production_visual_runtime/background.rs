//! Static pixels for the base of a logical output. No role, surface or
//! presentation promise owns these entries.
use super::*;
use sophia_runtime::image_budget::{ImageBudget, ImageCharge};
use sophia_runtime::{CpuPixelValidation, SharedPixels, ValidatedCpuPixels};
use std::{num::NonZeroU64, sync::Arc};

const ONE_PIXEL: Size = Size {
    width: 1,
    height: 1,
};

/// Reserve before producing the pixels. Dropping unfinished work refunds it.
pub struct LiveBackgroundReservation {
    size: Size,
    len: usize,
    charge: ImageCharge,
    release_wake: Option<sophia_wake::Notifier>,
}

struct ReleaseWake(sophia_wake::Notifier);

impl Drop for ReleaseWake {
    fn drop(&mut self) {
        self.0.notify();
    }
}

/// Only the complete, charged image can travel to a frame. Never hand out
/// the inner SharedPixels independently of its debit.
pub struct LiveBackgroundImage {
    pixels: SharedPixels,
    _charge: ImageCharge,
    version: NonZeroU64,
    size: Size,
    solid: bool,
    // Fields drop in declaration order. The owner may reserve again as
    // soon as it wakes, so both pixels and charge must drop before this.
    _release: Option<ReleaseWake>,
}

impl BackgroundPixels for LiveBackgroundImage {
    fn bytes(&self) -> &[u8] {
        &self.pixels
    }
    fn pixel_version(&self) -> NonZeroU64 {
        self.version
    }
    fn size(&self) -> Size {
        self.size
    }
}

impl LiveBackgroundImage {
    pub fn reserve(
        budget: &ImageBudget,
        size: Size,
    ) -> Result<LiveBackgroundReservation, &'static str> {
        let stride = u32::try_from(size.width)
            .ok()
            .and_then(|w| w.checked_mul(4));
        let len = stride
            .and_then(|stride| {
                usize::try_from(size.height)
                    .ok()?
                    .checked_mul(stride as usize)
            })
            .filter(|len| *len > 0 && *len <= isize::MAX as usize)
            .ok_or("invalid background size")?;
        let charge = budget
            .reserve(len as u64)
            .map_err(|_| "background budget exhausted")?;
        Ok(LiveBackgroundReservation {
            size,
            len,
            charge,
            release_wake: None,
        })
    }

    /// The fallback costs four bytes on every output size.
    pub fn solid(budget: &ImageBudget, color: CompositorRgb8) -> Result<Arc<Self>, &'static str> {
        let reserved = Self::reserve(budget, ONE_PIXEL)?;
        let mut validation =
            CpuPixelValidation::from_owned(Box::new([color.blue, color.green, color.red, 255]))
                .map_err(|_| "invalid background color")?;
        validation.step().map_err(|_| "invalid background color")?;
        reserved.complete(
            validation
                .finish()
                .map_err(|_| "incomplete background color")?,
            true,
        )
    }
}

impl LiveBackgroundReservation {
    /// The exact dimensions the loader must match before allocating pixels.
    pub fn size(&self) -> Size {
        self.size
    }

    /// Wake the owner when the finished image loses its last reference.
    /// An abandoned reservation or failed validation never arms the wake.
    pub fn with_release_wake(mut self, wake: sophia_wake::Notifier) -> Self {
        self.release_wake = Some(wake);
        self
    }

    /// Validation is done in bounded steps by the producer before installation.
    pub fn finish(
        self,
        pixels: ValidatedCpuPixels,
    ) -> Result<Arc<LiveBackgroundImage>, &'static str> {
        self.complete(pixels, false)
    }

    fn complete(
        self,
        pixels: ValidatedCpuPixels,
        solid: bool,
    ) -> Result<Arc<LiveBackgroundImage>, &'static str> {
        if pixels.bytes().len() != self.len || !pixels.opaque() {
            return Err("background requires exact, opaque pixels");
        }
        let pixels = pixels.into_shared();
        Ok(Arc::new(LiveBackgroundImage {
            version: pixels
                .pixel_version()
                .ok_or("background pixel versions exhausted")?,
            pixels,
            _charge: self.charge,
            size: self.size,
            solid,
            _release: self.release_wake.map(ReleaseWake),
        }))
    }
}

/// A producer captures this before allocating. A removed and returned output
/// with the same id and size is still a different target.
#[derive(Clone)]
pub struct LiveBackgroundTarget {
    owner: Arc<()>,
    generation: u64,
    output: HeadlessOutput,
}

impl LiveBackgroundTarget {
    pub fn output(&self) -> HeadlessOutput {
        self.output
    }
}

#[derive(Clone)]
struct Entry {
    output: HeadlessOutput,
    heads: Option<Arc<NativeOutputHeads>>,
    revision: u64,
    image: Option<Arc<LiveBackgroundImage>>,
}

#[derive(Clone, Default)]
pub(super) struct Backgrounds {
    owner: Arc<()>,
    entries: BTreeMap<OutputId, Entry>,
}

impl Backgrounds {
    /// The first ordinary composition can run before Session refreshes its
    /// placements. Carry pixels across adoption only on the same native heads.
    pub(super) fn retain_native(
        &mut self,
        outputs: &[HeadlessOutput],
        adopted: &LiveProductionOutputRuntimeSet,
    ) {
        self.entries.retain(|&output, entry| {
            outputs.contains(&entry.output)
                && entry
                    .heads
                    .as_ref()
                    .is_some_and(|heads| adopted.native_heads(output) == Some(heads))
        });
    }

    /// Filter the staged copy only. No headless or prior-owner entry can
    /// vouch for the candidate, even when its connector numbers recur.
    pub(super) fn retain_provisional(
        &mut self,
        current: &LiveProductionOutputRuntimeSet,
        proposed: &LiveResolvedOutputTopology,
    ) {
        self.retain_native(&proposed.outputs, current);
        self.entries.retain(|&output, entry| {
            entry
                .heads
                .as_ref()
                .is_some_and(|heads| heads.matches_candidate(output, proposed))
        });
    }

    pub(super) fn image(
        &self,
        output: OutputId,
    ) -> Result<Option<sophia_engine::CompositorContentImage>, CompositorDisplayListError> {
        let Some(entry) = self.entries.get(&output) else {
            return Ok(None);
        };
        entry
            .image
            .as_ref()
            .map(|image| {
                sophia_engine::CompositorContentImage::background(
                    output,
                    entry.output.size,
                    image.clone(),
                )
            })
            .transpose()
    }
}

impl LiveProductionVisualRuntime {
    pub fn background_target(&self, output: OutputId) -> Option<LiveBackgroundTarget> {
        if self.native_suspended {
            return None;
        }
        Some(LiveBackgroundTarget {
            owner: self.backgrounds.owner.clone(),
            generation: self.content_layout_generation,
            output: self
                .outputs
                .output_descriptor(self.outputs.output_index(output)?)?,
        })
    }

    /// Check a captured target before loading its pixels. Installation
    /// repeats the check in case the layout changed during the load.
    pub fn background_target_current(&self, target: &LiveBackgroundTarget) -> bool {
        !self.native_suspended
            && Arc::ptr_eq(&target.owner, &self.backgrounds.owner)
            && self.content_layout_generation == target.generation
            && self
                .outputs
                .output_index(target.output.id)
                .and_then(|i| self.outputs.output_descriptor(i))
                == Some(target.output)
    }

    /// A clear retains the high-water mark until this output leaves. An
    /// unchanged image can advance the revision without scheduling a repaint.
    pub fn replace_background(
        &mut self,
        target: &LiveBackgroundTarget,
        revision: u64,
        image: Option<Arc<LiveBackgroundImage>>,
    ) -> Result<bool, &'static str> {
        if !self.background_target_current(target) {
            return Err("stale background output");
        }
        let output = target.output;
        if image
            .as_ref()
            .is_some_and(|i| !i.solid && i.size != output.size)
        {
            return Err("background size does not match output");
        }
        let old = self.backgrounds.entries.get(&output.id);
        let changed = old
            .and_then(|entry| entry.image.as_ref())
            .map(|i| i.version)
            != image.as_ref().map(|i| i.version);
        if revision == 0
            || old.is_some_and(|entry| {
                revision < entry.revision || (revision == entry.revision && changed)
            })
        {
            return Err("stale background revision");
        }
        self.backgrounds.entries.insert(
            output.id,
            Entry {
                output,
                heads: self.outputs.native_heads(output.id).cloned(),
                revision,
                image,
            },
        );
        // Initial pictures and unlock already rebuild the complete list.
        if changed && self.session_lock.is_none() && self.outputs.native_initialized(output.id) {
            self.ordinary_repaints_pending.insert(output.id);
        }
        Ok(changed)
    }
}
