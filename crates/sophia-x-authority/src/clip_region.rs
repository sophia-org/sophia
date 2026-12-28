//! A client's clip list, prepared once when it is set.

use std::sync::Arc;

use sophia_protocol::Rect;
use sophia_protocol::region_algebra::{RegionTooComplex, canonicalize};

/// The area a clip list covers: rows of rectangles from top to bottom, those
/// of a row from left to right, none over another. An empty one admits
/// nothing. It is what `CreateRegionFromGC` copies, and shared rather than
/// copied with the graphics context.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct XClipRegion(Arc<[Rect]>);

impl XClipRegion {
    pub fn new(rects: &[Rect]) -> Result<Self, RegionTooComplex> {
        canonicalize(rects).map(|rects| Self(rects.into()))
    }

    pub fn rects(&self) -> &[Rect] {
        &self.0
    }

    /// Its rectangles in the coordinates of what is drawn to.
    pub(crate) fn placed_at(&self, x: i32, y: i32) -> Vec<Rect> {
        let place = |rect: &Rect| crate::software::translate_rect(*rect, x, y);
        self.0.iter().map(place).collect()
    }
}

/// What a drawing request is clipped to: a region and its origin, or nothing.
#[derive(Clone, Copy, Debug)]
pub(crate) struct XClip<'a> {
    pub region: Option<&'a XClipRegion>,
    pub origin: (i16, i16),
}

impl<'a> XClip<'a> {
    /// The part of the region that one row of pixels crosses.
    pub fn row(self, y: usize) -> XClipRow<'a> {
        let y = i64::try_from(y).unwrap_or(i64::MAX) - i64::from(self.origin.1);
        XClipRow {
            rects: self.region.map(|region| {
                let rects = region.rects();
                let above = |rect: &Rect| i64::from(rect.y) + i64::from(rect.height) <= y;
                let rects = &rects[rects.partition_point(above)..];
                &rects[..rects.partition_point(|rect| i64::from(rect.y) <= y)]
            }),
            origin: i64::from(self.origin.0),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct XClipRow<'a> {
    rects: Option<&'a [Rect]>,
    origin: i64,
}

impl XClipRow<'_> {
    #[inline]
    pub fn admits(self, x: usize) -> bool {
        let Some(rects) = self.rects else {
            return true;
        };
        let x = i64::try_from(x).unwrap_or(i64::MAX) - self.origin;
        let left = |rect: &Rect| i64::from(rect.x) + i64::from(rect.width) <= x;
        rects
            .get(rects.partition_point(left))
            .is_some_and(|rect| i64::from(rect.x) <= x)
    }
}
