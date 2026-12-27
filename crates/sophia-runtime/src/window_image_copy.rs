//! The copy of one frame from a client's pixel ring into private storage, and
//! what changed between accepted images. The contract is
//! `docs/sophia-shared-pixel-memory.md`, "Session, on the copy worker" and
//! "Damage".
use crate::{WindowImageDamage, WindowImageLayout, WindowImageStorage};
use sophia_linux_peer::PixelView;
use sophia_protocol::{Rect, Size};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering, fence};
use std::time::Instant;

/// Bytes of a slot before its pixels.
const SLOT_HEADER: usize = 4096;
/// Most bytes between two looks at the deadline.
const COPY_UNIT: usize = 1 << 20;

/// One frame's copy. The owner has checked everything; the worker only runs it.
pub struct WindowImageCopy {
    pub source: Arc<PixelView>,
    /// The slot's first byte in `source`.
    pub slot: usize,
    pub generation: u64,
    pub layout: WindowImageLayout,
    /// Passed when it is reached.
    pub deadline: Instant,
    pub cancelled: Arc<AtomicBool>,
    pub storage: WindowImageStorage,
}

/// The storage comes back with every failure.
pub struct WindowImageCopyFailed {
    pub cause: WindowImageCopyCause,
    pub storage: WindowImageStorage,
}

/// The first four are the causes 1 to 4 of an application's Refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WindowImageCopyCause {
    Generation,
    Format,
    Deadline,
    Cancelled,
    /// The job names bytes outside its source or storage, which no client can
    /// cause. Nothing was read. It is no error of the host.
    Outside,
}

impl WindowImageCopy {
    /// Runs on any thread. The storage then holds the whole image. The owner
    /// checks authority and the deadline again before it accepts it.
    pub fn run(self) -> Result<WindowImageStorage, WindowImageCopyFailed> {
        let Self {
            source,
            slot,
            generation,
            layout,
            deadline,
            cancelled,
            mut storage,
        } = self;
        let job = Job {
            slot,
            generation,
            layout,
            deadline,
            cancelled: &cancelled,
        };
        match job.copy(&*source, storage.bytes_mut()) {
            Ok(()) => Ok(storage),
            Err(cause) => Err(WindowImageCopyFailed { cause, storage }),
        }
    }
}

/// The two ways to read memory that another process writes.
trait Source {
    fn length(&self) -> usize;
    fn generation(&self, offset: usize) -> Option<u64>;
    fn copy(&self, offset: usize, to: &mut [u8]) -> bool;
}

impl Source for PixelView {
    fn length(&self) -> usize {
        PixelView::length(self)
    }
    fn generation(&self, offset: usize) -> Option<u64> {
        PixelView::generation(self, offset)
    }
    fn copy(&self, offset: usize, to: &mut [u8]) -> bool {
        PixelView::copy(self, offset, to)
    }
}

struct Job<'a> {
    slot: usize,
    generation: u64,
    layout: WindowImageLayout,
    deadline: Instant,
    cancelled: &'a AtomicBool,
}

impl Job<'_> {
    fn copy(&self, source: &impl Source, to: &mut [u8]) -> Result<(), WindowImageCopyCause> {
        use WindowImageCopyCause::{Format, Outside};
        self.may_go_on()?;
        let pixels = self.slot.checked_add(SLOT_HEADER).ok_or(Outside)?;
        let to = self
            .layout
            .bytes()
            .filter(|len| {
                pixels
                    .checked_add(*len)
                    .is_some_and(|end| end <= source.length())
            })
            .and_then(|len| to.get_mut(..len))
            .ok_or(Outside)?;
        self.same_generation(source)?;
        let mut offset = pixels;
        let mut valid = true;
        for unit in to.chunks_mut(COPY_UNIT) {
            if offset != pixels {
                self.may_go_on()?;
            }
            if !source.copy(offset, unit) {
                return Err(Outside);
            }
            offset += unit.len();
            valid &= self.finish(unit);
        }
        fence(Ordering::Acquire);
        self.same_generation(source)?;
        // Pixels of another generation say nothing about this frame's.
        if !valid {
            return Err(Format);
        }
        self.may_go_on()
    }

    fn may_go_on(&self) -> Result<(), WindowImageCopyCause> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(WindowImageCopyCause::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(WindowImageCopyCause::Deadline);
        }
        Ok(())
    }

    fn same_generation(&self, source: &impl Source) -> Result<(), WindowImageCopyCause> {
        match source.generation(self.slot) {
            Some(found) if found == self.generation => Ok(()),
            Some(_) => Err(WindowImageCopyCause::Generation),
            None => Err(WindowImageCopyCause::Outside),
        }
    }

    /// Private bytes only. Whether they keep the format's rules.
    fn finish(&self, unit: &mut [u8]) -> bool {
        let (pixels, _) = unit.as_chunks_mut::<4>();
        if self.layout.format == 2 {
            for pixel in pixels {
                pixel[3] = 255;
            }
            return true;
        }
        // No early end, so that it can be done for many pixels at once.
        pixels.iter().fold(true, |valid, [b, g, r, a]| {
            valid & (b <= a) & (g <= a) & (r <= a)
        })
    }
}

/// What changed in one window since its last accepted image. The owner keeps
/// it and has checked that each rectangle lies inside its image.
#[derive(Debug, Default)]
pub struct WindowImageChanges {
    accepted: Option<u64>,
    missed: Option<Missed>,
}

#[derive(Debug)]
struct Missed {
    size: Size,
    /// None: images of different sizes were missed.
    rect: Option<Rect>,
}

impl WindowImageChanges {
    /// An admitted offer that was superseded or refused.
    pub fn missed(&mut self, size: Size, damage: Rect) {
        let rect = match &self.missed {
            None => Some(damage),
            Some(missed) if missed.size == size => missed.rect.map(|rect| union(rect, damage)),
            Some(_) => None,
        };
        self.missed = Some(Missed { size, rect });
    }

    /// An accepted one: its damage with all that was missed, relative to the
    /// accepted frame before it.
    pub fn accepted(&mut self, frame: u64, size: Size, damage: Rect) -> WindowImageDamage {
        let since = self.accepted.replace(frame);
        let rect = match self.missed.take() {
            None => Some(damage),
            Some(missed) if missed.size == size => missed.rect.map(|rect| union(rect, damage)),
            Some(_) => None,
        };
        let whole = Rect {
            x: 0,
            y: 0,
            width: size.width,
            height: size.height,
        };
        WindowImageDamage {
            rect: rect.filter(|_| since.is_some()).unwrap_or(whole),
            since,
        }
    }
}

/// The smallest rectangle around both. An empty one adds nothing. Both lie
/// inside an image, so no sum wraps.
fn union(a: Rect, b: Rect) -> Rect {
    let empty = |rect: Rect| rect.width <= 0 || rect.height <= 0;
    if empty(a) {
        return b;
    }
    if empty(b) {
        return a;
    }
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect {
        x,
        y,
        width: (a.x + a.width).max(b.x + b.width) - x,
        height: (a.y + a.height).max(b.y + b.height) - y,
    }
}

#[cfg(test)]
#[path = "../tests/support/window_image_copy.rs"]
mod tests;
