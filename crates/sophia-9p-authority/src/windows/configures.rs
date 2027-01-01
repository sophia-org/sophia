//! Which sizes an Offer may still answer.

/// A side of an image in pixels, from a logical one and a scale in 120ths. It
/// need not fit 32 bits.
pub(super) fn pixels(logical: u32, scale: u32) -> u64 {
    ((u64::from(logical) * u64::from(scale) + 60) / 120).max(1)
}

/// A Configure that was sent, with its size in pixels.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Sized {
    pub serial: u64,
    pub width: u64,
    pub height: u64,
}

/// At most three are live. Every other one that was sent is retired.
#[derive(Default)]
pub(super) struct Configures {
    /// The pull source keeps its first delivered capacity even after that
    /// serial retires. An unsent Configure can still be replaced in the queue.
    pub(super) first_pixels: Option<u64>,
    answered: Option<Sized>,
    oldest: Option<Sized>,
    newest: Option<Sized>,
}

impl Configures {
    pub(super) fn sent(&mut self, size: Sized) {
        if size.serial == 1 {
            self.first_pixels = size.width.checked_mul(size.height);
        }
        if self.oldest.is_none() {
            self.oldest = Some(size);
        } else {
            self.newest = Some(size);
        }
    }

    /// A frame for `size` was accepted. It may have retired meanwhile.
    pub(super) fn accepted(&mut self, size: Sized) {
        if size.serial <= self.answered_serial() {
            return;
        }
        self.answered = Some(size);
        self.oldest.take_if(|old| old.serial <= size.serial);
        self.newest.take_if(|new| new.serial <= size.serial);
        if self.oldest.is_none() {
            self.oldest = self.newest.take();
        }
    }

    /// Zero before the first accepted frame.
    pub(super) fn answered_serial(&self) -> u64 {
        self.answered.map_or(0, |size| size.serial)
    }

    pub(super) fn live(&self, serial: u64) -> Option<Sized> {
        [self.answered, self.oldest, self.newest]
            .into_iter()
            .flatten()
            .find(|size| size.serial == serial)
    }
}
