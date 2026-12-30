//! A trial stream uses a 16-byte prefix (frame and packed byte count,
//! little endian). Both words are comparisons against the admitted offer.
//! The receiver computes every destination and slice length itself.
use super::*;
use crate::shell_content::valid_unit;

const ROWS: usize = 16;
pub(super) struct Incoming {
    pub(super) storage: WindowImageStorage,
    pub(super) offer: Offer,
    pub(super) skipped: bool,
    pub(super) request: Request,
    header: [u8; 16],
    received: usize,
    due: bool,
    pub(super) opaque: bool,
}

impl Incoming {
    pub(super) fn new(
        storage: WindowImageStorage,
        offer: Offer,
        request: Request,
        skipped: bool,
    ) -> Self {
        Self {
            storage,
            offer,
            skipped,
            request,
            header: [0; 16],
            received: 0,
            due: false,
            opaque: true,
        }
    }
    pub(super) fn whole(&self) -> bool {
        self.offer.layout.bytes() == Some(self.request.bytes)
    }

    pub(super) fn complete(&self) -> bool {
        self.received == self.header.len() + self.request.bytes
    }

    #[cfg(all(
        feature = "experimental-resident-transfer",
        target_os = "linux",
        target_arch = "x86_64"
    ))]
    pub(super) fn pulled(&mut self, opaque: bool) {
        self.received = self.header.len() + self.request.bytes;
        self.opaque = opaque;
    }

    pub(super) fn step(
        &mut self,
        input: &mut impl Input,
        now: std::time::Instant,
    ) -> Result<Step, Failure> {
        if self.complete() {
            return Ok(Step::Complete);
        }
        #[cfg(all(
            feature = "experimental-resident-transfer",
            target_os = "linux",
            target_arch = "x86_64"
        ))]
        if let Some(intake) = input.intake() {
            return intake.finish(self, now);
        }
        self.due |= now >= self.offer.deadline;
        let head = self.header.len();
        let before = self.received.saturating_sub(head);
        let row_bytes = self.request.area.width as usize * 4;
        let stride = self.offer.layout.stride as usize;
        let x = self.request.area.x as usize * 4;
        let y = self.request.area.y as usize;
        let pixels = self.storage.bytes_mut();
        let mut left = MAX_TURN;
        let mut spans: [IoSliceMut<'_>; ROWS] = std::array::from_fn(|_| IoSliceMut::new(&mut []));
        let mut n = 0;
        if self.received < head {
            left -= head - self.received;
            spans[0] = IoSliceMut::new(&mut self.header[self.received..]);
            n = 1;
        }
        if before < self.request.bytes {
            if row_bytes == stride {
                // One contiguous receive for adjacent full-width rows.
                let offset = y * stride + before;
                let count = (self.request.bytes - before).min(left);
                spans[n] = IoSliceMut::new(&mut pixels[offset..offset + count]);
                left -= count;
                n += 1;
            } else {
                // One vector per row, including a partial leading pixel.
                let first = before / row_bytes;
                let top = (y + first) * stride;
                let end = (y + self.request.area.height as usize) * stride;
                let mut skip = before % row_bytes;
                for row in pixels[top..end].chunks_exact_mut(stride) {
                    if n == spans.len() || left == 0 {
                        break;
                    }
                    let count = (row_bytes - skip).min(left);
                    spans[n] = IoSliceMut::new(&mut row[x + skip..x + skip + count]);
                    skip = 0;
                    left -= count;
                    n += 1;
                }
            }
        }
        let got = match input.try_receive(&mut spans[..n]) {
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                return if self.due {
                    Err(Failure::Deadline)
                } else {
                    Ok(Step::Waiting)
                };
            }
            Err(_) => return Err(Failure::Link),
            Ok(0) => return Err(Failure::Interrupted),
            Ok(count) if count > MAX_TURN - left => return Err(Failure::Link),
            Ok(count) => count,
        };
        // At expiry, draining can continue only with no renewed wait.
        // A short span list can be the full turn for narrow rectangles.
        // Filling it says nothing about the actual arrival timestamp.
        if self.due && got != MAX_TURN - left {
            return Err(Failure::Deadline);
        }
        let was_header = self.received < head;
        self.received += got;
        if self.received < head {
            return Ok(Step::Progress);
        }
        if was_header
            && (self.header[..8] != self.request.frame.to_le_bytes()
                || self.header[8..] != (self.request.bytes as u64).to_le_bytes())
        {
            return Err(Failure::WrongTransfer);
        }
        // Validate each completed pixel once, also when a read ended in
        // the middle of its alpha channel or in the middle of a row.
        let mut from = before & !3;
        let to = (self.received - head) & !3;
        while from < to {
            let (start, len) = if row_bytes == stride {
                (y * stride + from, to - from)
            } else {
                let skip = from % row_bytes;
                (
                    (y + from / row_bytes) * stride + x + skip,
                    (row_bytes - skip).min(to - from),
                )
            };
            let unit = &mut pixels[start..start + len];
            if self.offer.layout.format == 2 {
                for pixel in unit.as_chunks_mut::<4>().0 {
                    pixel[3] = 255;
                }
            } else {
                self.opaque &= valid_unit(unit, 0, len).ok_or(Failure::Format)?;
            }
            from += len;
        }
        Ok(if self.complete() {
            Step::Complete
        } else if self.due {
            Step::Draining
        } else {
            Step::Progress
        })
    }
}
