//! Byte cursor of one issued transfer. The owner retains the raster.
use super::{Area, Key, Progress};
use std::io::{self, IoSlice, Write};
pub(super) struct Cursor {
    key: Key,
    stride: usize,
    first: usize,
    row: usize,
    length: usize,
    head: [u8; 16],
    sent: usize,
}
impl Cursor {
    pub(super) fn new(key: Key, area: Area, bytes: u64) -> Self {
        let mut head = [0; 16];
        head[..8].copy_from_slice(&key.number.to_le_bytes());
        head[8..].copy_from_slice(&bytes.to_le_bytes());
        // Bounds and extent were checked before the cursor was created.
        let stride = key.target.width as usize * 4;
        let first = if bytes == 0 {
            0
        } else {
            area.y as usize * stride + area.x as usize * 4
        };
        Self {
            key,
            stride,
            first,
            row: area.width as usize * 4,
            length: bytes as usize,
            head,
            sent: 0,
        }
    }
    pub(super) fn step(&mut self, image: &[u8], out: &mut impl Write) -> io::Result<Progress> {
        const MAX: usize = 65536;
        if self.sent == self.length + 16 {
            return Ok(Progress::Sent(self.key));
        }
        let mut spans = [IoSlice::new(&[]); 16];
        let mut left = MAX;
        let mut n = 0;
        if self.sent < 16 {
            spans[n] = IoSlice::new(&self.head[self.sent..]);
            left -= spans[n].len();
            n += 1;
        }
        let mut pos = self.sent.saturating_sub(16);
        while n < spans.len() && pos < self.length && left != 0 {
            let skip = pos % self.row;
            let start = self.first + (pos / self.row) * self.stride + skip;
            let run = if self.stride == self.row {
                self.length - pos
            } else {
                self.row - skip
            };
            let count = run.min(left);
            spans[n] = IoSlice::new(&image[start..start + count]);
            left -= count;
            pos += count;
            n += 1;
        }
        match out.write_vectored(&spans[..n]) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) if count <= MAX - left => self.sent += count,
            Ok(_) => return Err(io::ErrorKind::InvalidData.into()),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                return Ok(Progress::Waiting);
            }
            Err(e) => return Err(e),
        }
        Ok(if self.sent == self.length + 16 {
            Progress::Sent(self.key)
        } else {
            Progress::More
        })
    }
}
