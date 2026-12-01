use super::{AuthorityCpuBufferPatch, AuthorityCpuBufferPatchRegion, AuthorityCpuBufferSnapshot};
use std::sync::Arc;

use sophia_protocol::{Rect, Size};

use super::raster_ops::clipped_bounds;

mod tests;

/// What a core drawing operation did, without the pixels it did it to.
///
/// Core drawing rebrands the drawable's snapshot with a fresh handle and then
/// composes it into the toplevel's presentation buffer, which is the update the
/// session actually publishes. Every caller of a drawing operation reads only
/// the handle from this half, so returning the snapshot meant cloning a whole
/// buffer for a caller that indexed one field out of it -- for a 1080p toplevel,
/// eight megabytes copied and dropped per draw.
///
/// Passive by construction: it names what happened and owns nothing.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct XAuthorityCpuDrawResult {
    pub handle: u64,
    pub size: Size,
    pub generation: u64,
}

impl XAuthorityCpuDrawResult {
    #[must_use]
    pub const fn handle(&self) -> u64 {
        self.handle
    }

    #[must_use]
    pub const fn size(&self) -> Size {
        self.size
    }
}

/// Whether a damage rectangle names bytes this buffer actually holds.
///
/// Every refusal `packed_patch` can make about a rectangle is made here, so a
/// caller that only needs the answer does not have to copy the bytes to get it.
/// Splitting them apart is what lets a drawing operation validate its damage
/// without building an update nobody reads; keeping one implementation is what
/// stops the two answers drifting.
pub(super) fn patch_is_representable(
    buffer: &AuthorityCpuBufferSnapshot,
    rect: Rect,
) -> Option<()> {
    let (left, top, right, bottom) = clipped_bounds(buffer.size, rect)?;
    let width = right.saturating_sub(left);
    let row_bytes = width.checked_mul(4)?;
    let source_stride = usize::try_from(buffer.stride).ok()?;
    row_bytes.checked_mul(bottom.saturating_sub(top))?;
    for y in top..bottom {
        let offset = y
            .checked_mul(source_stride)?
            .checked_add(left.checked_mul(4)?)?;
        buffer
            .bytes
            .get(offset..offset.checked_add(row_bytes)?)
            .map(|_| ())?;
    }
    i32::try_from(left).ok()?;
    i32::try_from(top).ok()?;
    i32::try_from(width).ok()?;
    i32::try_from(bottom.saturating_sub(top)).ok()?;
    Some(())
}

pub(super) fn packed_patch(
    buffer: &AuthorityCpuBufferSnapshot,
    rect: Rect,
) -> Option<AuthorityCpuBufferPatch> {
    patch_is_representable(buffer, rect)?;
    let (left, top, right, bottom) = clipped_bounds(buffer.size, rect)?;
    let width = right.saturating_sub(left);
    let height = bottom.saturating_sub(top);
    let row_bytes = width.checked_mul(4)?;
    let source_stride = usize::try_from(buffer.stride).ok()?;
    let mut bytes = Vec::with_capacity(row_bytes.checked_mul(height)?);
    for y in top..bottom {
        let offset = y
            .checked_mul(source_stride)?
            .checked_add(left.checked_mul(4)?)?;
        bytes.extend_from_slice(buffer.bytes.get(offset..offset.checked_add(row_bytes)?)?);
    }
    Some(AuthorityCpuBufferPatch {
        handle: buffer.handle,
        drawable: buffer.drawable,
        size: buffer.size,
        stride: buffer.stride,
        format: buffer.format,
        generation: buffer.generation,
        rect: Rect {
            x: i32::try_from(left).ok()?,
            y: i32::try_from(top).ok()?,
            width: i32::try_from(width).ok()?,
            height: i32::try_from(height).ok()?,
        },
        bytes: Arc::new(bytes),
    })
}

pub(super) fn packed_patch_region(
    buffer: &AuthorityCpuBufferSnapshot,
    rect: Rect,
) -> Option<AuthorityCpuBufferPatchRegion> {
    let patch = packed_patch(buffer, rect)?;
    Some(AuthorityCpuBufferPatchRegion {
        rect: patch.rect,
        bytes: patch.bytes,
    })
}
