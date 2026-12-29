//! Timing observations on Session's single native owner thread. No timer,
//! cross-thread synchronization, sampling of pixels or change to scheduling.
//! A long interval is a measurement, not evidence for a particular cause.
use crate::LiveNativeFrameIdentity;
use std::cell::RefCell;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Setup,
    Ready,
    Copy,
    Retirement,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frames {
    pub measured: u64,
    pub over_period: u64,
    pub maximum_us: u64,
    pub unmeasured: u64,
}

#[derive(Default)]
struct Book {
    frames: [Frames; 4],
    phase: Option<Phase>,
    active: [Option<Work>; 2],
}

struct Work {
    id: LiveNativeFrameIdentity,
    start: u64,
    period: Duration,
    phases: u8,
}

thread_local! {
    static BOOK: RefCell<Book> = RefCell::new(Book::default());
}

/// One scope for the process's sole attempted sheet. The native owner
/// calls these on the same thread that services scanout and callbacks.
pub fn begin() {
    BOOK.with_borrow_mut(|b| {
        *b = Book::default();
        b.phase = Some(Phase::Setup);
    });
}

pub fn phase(next: Phase) {
    BOOK.with_borrow_mut(|b| {
        if b.phase.is_some() && b.phase != Some(next) {
            b.phase = Some(next);
            for work in b.active.iter_mut().flatten() {
                work.phases |= 1 << next as usize;
            }
        }
    });
}

pub fn finish() -> Option<[Frames; 4]> {
    BOOK.with_borrow_mut(|b| {
        b.phase.take()?;
        for slot in 0..b.active.len() {
            if let Some(work) = b.active[slot].take() {
                b.record(work, None);
            }
        }
        Some(b.frames)
    })
}

pub(crate) fn active() -> bool {
    BOOK.with_borrow(|b| b.phase.is_some())
}

pub(crate) fn start(id: LiveNativeFrameIdentity, now: u64, period: Duration) {
    BOOK.with_borrow_mut(|b| {
        let Some(phase) = b.phase else { return };
        if b.active.iter().flatten().any(|w| w.id == id) {
            return;
        }
        let work = Work {
            id,
            start: now,
            period,
            phases: 1 << phase as usize,
        };
        // A pending submission and one frame being prepared. If a tick
        // was abandoned, account for the displaced observation as unknown.
        if b.active[1].is_some()
            && let Some(previous) = b.active[0].take()
        {
            b.record(previous, None);
        }
        if b.active[1].is_some() {
            b.active[0] = b.active[1].take();
        }
        b.active[1] = Some(work);
    });
}

pub(crate) fn completed(id: LiveNativeFrameIdentity, kernel_us: Option<u64>) {
    BOOK.with_borrow_mut(|b| {
        if let Some(index) = b
            .active
            .iter()
            .position(|w| w.as_ref().is_some_and(|w| w.id == id))
        {
            let work = b.active[index].take().unwrap();
            b.record(work, kernel_us);
        }
    });
}

impl Book {
    fn record(&mut self, work: Work, kernel_us: Option<u64>) {
        let elapsed = kernel_us
            .filter(|_| work.start != 0 && !work.period.is_zero())
            .and_then(|end| end.checked_sub(work.start));
        // Work can straddle phases. Report it in each active population,
        // but keep Ready as a disjoint baseline with no activity observed.
        let quiet = 1 << Phase::Ready as usize;
        for (index, frames) in self.frames.iter_mut().enumerate() {
            let bit = 1 << index;
            if work.phases & bit == 0 || (bit == quiet && work.phases != quiet) {
                continue;
            }
            if let Some(us) = elapsed {
                frames.measured = frames.measured.saturating_add(1);
                frames.maximum_us = frames.maximum_us.max(us);
                if Duration::from_micros(us) > work.period {
                    frames.over_period = frames.over_period.saturating_add(1);
                }
            } else {
                frames.unmeasured = frames.unmeasured.saturating_add(1);
            }
        }
    }
}

#[cfg(test)]
#[path = "../tests/support/sheet_cadence.rs"]
mod tests;
