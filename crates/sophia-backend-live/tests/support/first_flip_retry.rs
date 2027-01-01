#![cfg(test)]

use super::*;
use std::cell::{Cell, RefCell};

const BUSY: i32 = 16;

/// Runs the repeats against `answers`, the last of which stays. The clock
/// moves only in pauses, each `late` longer than asked.
fn flip(
    answers: &[Result<u8, i32>],
    late: Duration,
) -> (Result<u8, i32>, Option<BusyFirstFlip>, usize) {
    let zero = Instant::now();
    let clock = Cell::new(Duration::ZERO);
    let calls = Cell::new(0);
    let (result, busy) = flip_while_busy(
        || {
            let call = calls.replace(calls.get() + 1);
            answers[call.min(answers.len() - 1)].map_err(io::Error::from_raw_os_error)
        },
        || zero + clock.get(),
        |wait| clock.set(clock.get() + wait + late),
    );
    (
        result.map_err(|error| error.raw_os_error().unwrap()),
        busy,
        calls.get(),
    )
}

#[test]
fn an_accepted_or_otherwise_failed_flip_is_submitted_once() {
    assert_eq!(flip(&[Ok(1)], Duration::ZERO), (Ok(1), None, 1));
    for errno in [11, 13, 22] {
        assert_eq!(flip(&[Err(errno)], Duration::ZERO), (Err(errno), None, 1));
    }
}

#[test]
fn a_busy_flip_is_repeated_until_the_driver_takes_it() {
    let (result, busy, calls) = flip(&[Err(BUSY), Err(BUSY), Ok(7), Ok(8)], Duration::ZERO);
    let busy = busy.unwrap();
    assert_eq!((result, calls), (Ok(7), 3), "never again once accepted");
    assert_eq!((busy.retries, busy.end), (2, BusyFirstFlipEnd::Accepted));
    assert_eq!(busy.waited, Duration::from_millis(3));
}

#[test]
fn another_error_ends_the_repeats_as_itself() {
    let (result, busy, calls) = flip(&[Err(BUSY), Err(22), Ok(1)], Duration::ZERO);
    assert_eq!((result, calls), (Err(22), 2));
    assert_eq!(busy.unwrap().end, BusyFirstFlipEnd::Failed);
}

#[test]
fn one_limit_holds_for_all_repeats_together() {
    let (result, busy, calls) = flip(&[Err(BUSY)], Duration::ZERO);
    let busy = busy.unwrap();
    assert_eq!((result, calls), (Err(BUSY), 8));
    assert_eq!((busy.retries, busy.end), (7, BusyFirstFlipEnd::StillBusy));
    assert!(busy.waited < LIMIT);

    // Slow pauses leave fewer repeats, and none starts after the limit.
    let (_, busy, calls) = flip(&[Err(BUSY)], Duration::from_millis(50));
    assert_eq!((busy.unwrap().retries, calls), (2, 3));
    let (_, busy, calls) = flip(&[Err(BUSY)], LIMIT);
    assert_eq!((busy.unwrap().retries, calls), (0, 1));
}

struct Card {
    busy: Cell<usize>,
    flags: RefCell<Vec<drm::control::AtomicCommitFlags>>,
}

impl LibdrmNativeAtomicCommitDevice for Card {
    fn submit_atomic_commit(
        &self,
        flags: drm::control::AtomicCommitFlags,
        _: drm::control::atomic::AtomicModeReq,
    ) -> io::Result<()> {
        self.flags.borrow_mut().push(flags);
        if self.busy.get() == 0 {
            return Ok(());
        }
        self.busy.set(self.busy.get() - 1);
        Err(io::Error::from_raw_os_error(BUSY))
    }
}

#[test]
fn only_an_asked_for_page_flip_is_repeated_through_the_device() {
    use drm::control::AtomicCommitFlags as Flags;
    let flip = Flags::NONBLOCK | Flags::PAGE_FLIP_EVENT;
    for (asked, flags, accepted, calls) in [
        (true, flip, true, 3),
        (false, flip, false, 1),
        (true, Flags::TEST_ONLY, false, 1),
        (true, flip | Flags::ALLOW_MODESET, false, 1),
        (true, Flags::ALLOW_MODESET, false, 1),
    ] {
        for fenced in [false, true] {
            let card = Card {
                busy: Cell::new(2),
                flags: RefCell::default(),
            };
            let cache = crate::NativePrimaryPropertyCache::default();
            let device =
                crate::TargetPropertyDevice::new(&card, &cache, 0, 1).repeat_busy_flip(asked);
            let result = if fenced {
                device
                    .submit_atomic_commit_with_out_fence(
                        flags,
                        Default::default(),
                        drm::control::from_u32(2).unwrap(),
                        drm::control::from_u32(3).unwrap(),
                    )
                    .map(drop)
            } else {
                device.submit_atomic_commit(flags, Default::default())
            };
            assert_eq!(result.is_ok(), accepted, "{asked} {flags:?} {fenced}");
            assert_eq!(*card.flags.borrow(), vec![flags; calls]);
            assert_eq!(device.busy_flip().is_some(), calls > 1);
        }
    }
}
