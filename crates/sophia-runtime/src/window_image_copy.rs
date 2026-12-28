//! The copy of one frame from a client's pixel ring into private storage, and
//! what changed between accepted images. The contract is
//! `docs/sophia-shared-pixel-memory.md`, "Session, on the copy worker" and
//! "Damage".
use crate::{MAX_WINDOW_IMAGES, WindowImageDamage, WindowImageLayout, WindowImageStorage};
use sophia_linux_peer::PixelView;
use sophia_protocol::{Rect, Size};
use std::collections::VecDeque;
use std::ops::Range;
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
    /// All that differs from the image that `storage` holds, as
    /// [`WindowImageChanges::since`] gives it. None: the whole image is copied.
    pub changed: Option<Rect>,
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
            changed,
        } = self;
        let changed = changed.filter(|rect| {
            storage.holds().is_some_and(|held| alike(held, layout)) && inside(*rect, layout.size)
        });
        let job = Job {
            slot,
            generation,
            layout,
            deadline,
            cancelled: &cancelled,
            changed,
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
    /// Inside the image. None: all of it.
    changed: Option<Rect>,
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
        let mut valid = true;
        let mut unchecked = 0;
        for run in self.runs(to.len()) {
            let mut offset = pixels + run.start;
            for unit in to.get_mut(run).ok_or(Outside)?.chunks_mut(COPY_UNIT) {
                if unchecked + unit.len() > COPY_UNIT {
                    self.may_go_on()?;
                    unchecked = 0;
                }
                if !source.copy(offset, unit) {
                    return Err(Outside);
                }
                unchecked += unit.len();
                offset += unit.len();
                valid &= finish_pixels(self.layout.format, unit);
            }
        }
        fence(Ordering::Acquire);
        self.same_generation(source)?;
        // Pixels of another generation say nothing about this frame's.
        if !valid {
            return Err(Format);
        }
        self.may_go_on()
    }

    /// The bytes to copy of an image of `length`: all, or a run for each
    /// changed row. The source is read from multiples of eight, so a run may
    /// start one pixel early.
    fn runs(&self, length: usize) -> impl Iterator<Item = Range<usize>> + use<> {
        let stride = self.layout.stride as usize;
        let (first, run, rows) = match self.changed {
            None => (0, length, 1),
            Some(rect) if rect.is_empty() => (0, 0, 0),
            Some(rect) => {
                let first = rect.y as usize * stride + rect.x as usize * 4;
                if rect.width == self.layout.size.width {
                    (first, rect.height as usize * stride, 1)
                } else {
                    (first, rect.width as usize * 4, rect.height as usize)
                }
            }
        };
        (0..rows).map(move |row| {
            let start = first + row * stride;
            start & !7..start + run
        })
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
}
/// Check a whole number of private pixels. Both receivers use the same
/// premultiplication check and convert opaque BGRX exactly once.
pub(crate) fn finish_pixels(format: u32, unit: &mut [u8]) -> bool {
    let (pixels, _) = unit.as_chunks_mut::<4>();
    if format == 2 {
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

/// What changed in one window since its last accepted image. The owner keeps
/// it and has checked that each rectangle lies inside its image.
#[derive(Debug, Default)]
pub struct WindowImageChanges {
    accepted: Option<u64>,
    missed: Option<Missed>,
    /// The last accepted images, oldest first.
    history: VecDeque<Accepted>,
    /// The newest frame that Engine gave back. Every copy is whole until a later
    /// one was shown with full damage.
    withdrawn: Option<u64>,
    /// The newest frame that was shown with full damage. Zero before the first.
    shown_full: u64,
}

#[derive(Debug)]
struct Accepted {
    layout: WindowImageLayout,
    /// What it changed. None: more than the client's next image lay between it
    /// and the one before.
    changed: Option<Rect>,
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

    /// What to copy of the next image into storage that still holds `held`:
    /// its own damage and that of every image accepted since. None: all of it,
    /// because an offer was `skipped`, superseded or refused in between, an
    /// image was never shown, one that was withdrawn is not made up for yet, or
    /// the two are not alike.
    pub fn since(
        &self,
        held: Option<WindowImageLayout>,
        next: WindowImageLayout,
        damage: Rect,
        skipped: bool,
    ) -> Option<Rect> {
        let held = held.filter(|held| alike(*held, next))?;
        let at = self.history.iter().position(|one| one.layout == held)?;
        let follows = !skipped && self.missed.is_none() && self.withdrawn.is_none();
        let mut later = self.history.range(at + 1..);
        follows
            .then(|| later.try_fold(damage, |sum, one| Some(union(sum, one.changed?))))
            .flatten()
    }

    /// Engine will not show an accepted image. Every storage gets a whole
    /// image next.
    pub fn never_shown(&mut self) {
        self.history.clear();
    }

    /// Engine gave this accepted frame back. A later one may have made up for it
    /// before this was heard.
    pub fn withdrawn(&mut self, frame: u64) {
        if frame > self.shown_full {
            self.withdrawn = self.withdrawn.max(Some(frame));
        }
    }

    /// This frame is on screen, and all of the window was drawn for it.
    pub fn shown_full(&mut self, frame: u64) {
        self.shown_full = self.shown_full.max(frame);
        self.withdrawn = self.withdrawn.filter(|withdrawn| *withdrawn >= frame);
    }

    /// An accepted one: its damage with all that was missed, relative to the
    /// accepted frame before it.
    pub fn accepted(
        &mut self,
        layout: WindowImageLayout,
        damage: Rect,
        skipped: bool,
    ) -> WindowImageDamage {
        let size = layout.size;
        let before = self.history.back();
        let follows = !skipped
            && self.missed.is_none()
            && before.is_some_and(|before| alike(before.layout, layout));
        self.history.push_back(Accepted {
            layout,
            changed: follows.then_some(damage),
        });
        if self.history.len() > MAX_WINDOW_IMAGES {
            self.history.pop_front();
        }
        let since = self.accepted.replace(layout.frame);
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

/// Whether a pixel has the same place and meaning in both.
fn alike(a: WindowImageLayout, b: WindowImageLayout) -> bool {
    (a.size, a.stride, a.format) == (b.size, b.stride, b.format)
}

pub(crate) fn inside(rect: Rect, size: Size) -> bool {
    let within = |from: i32, length: i32, room: i32| {
        from >= 0 && length >= 0 && from.checked_add(length).is_some_and(|end| end <= room)
    };
    within(rect.x, rect.width, size.width) && within(rect.y, rect.height, size.height)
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
