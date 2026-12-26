//! Borrowed, tightly packed BGRA output for the supervised Darwin producer.
//! No cursor, retained content, texture sampling or frame evidence requested.
use super::{LiveCpuCompositionElementRef as Element, Size, clip_rect, output_rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DarwinSlotError {
    InvalidExtent,
    UnsupportedScene,
}

/// Paint the complete slot in display order. Reject unsupported input before
/// touching any byte. A full opaque base is mandatory on every reuse.
pub fn compose_opaque_solids_into(
    size: Size,
    elements: &[Element<'_>],
    slot: &mut [u8],
) -> Result<(), DarwinSlotError> {
    use DarwinSlotError::*;
    if size.width <= 0 || size.height <= 0 {
        return Err(InvalidExtent);
    }
    let stride = (size.width as usize).checked_mul(4).ok_or(InvalidExtent)?;
    if stride.checked_mul(size.height as usize) != Some(slot.len()) || slot.len() > 64 * 1024 * 1024
    {
        return Err(InvalidExtent);
    }
    let bounds = output_rect(size);
    if !matches!(elements.first(), Some(Element::Solid {geometry, ..})
        if clip_rect(*geometry, bounds) == Some(bounds))
        || !elements
            .iter()
            .all(|e| matches!(e, Element::Solid { opacity: 255, .. }))
    {
        return Err(UnsupportedScene);
    }
    for element in elements {
        let Element::Solid {
            geometry, color, ..
        } = element
        else {
            unreachable!("opaque solids validated above")
        };
        let Some(target) = clip_rect(*geometry, bounds) else {
            continue;
        };
        let pixel = [color.blue, color.green, color.red, 255];
        // Clipping proved nonnegative coordinates and complete row bounds.
        let top = target.y as usize * stride;
        let bottom = top + target.height as usize * stride;
        let left = target.x as usize * 4;
        let right = left + target.width as usize * 4;
        for row in slot[top..bottom].chunks_exact_mut(stride) {
            row[left..right].as_chunks_mut::<4>().0.fill(pixel);
        }
    }
    Ok(())
}
