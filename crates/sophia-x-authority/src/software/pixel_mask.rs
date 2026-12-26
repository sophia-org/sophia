//! Which pixels of an image are meant, a bit for each. What it costs to use
//! follows the image or what changed in it, never the length of a client's
//! list of rectangles (t437).

use std::ops::Range;

use sophia_protocol::{Rect, Size};

use super::AuthorityCpuBufferSnapshot;
use super::areas::{Selection, for_each_band_of};
use super::presentation::intersect_rects;

/// Pixels of a row that share a word.
const IN_WORD: usize = u32::BITS as usize;

/// What it takes to begin a span, as the bytes that could be copied instead.
const SPAN_BYTES: usize = 24;

/// The bits of `range`, which is inside one word.
fn bits(range: Range<usize>) -> u32 {
    let below = |end: usize| 1u32.checked_shl(end as u32).map_or(u32::MAX, |bit| bit - 1);
    below(range.end) & !below(range.start)
}

/// The words `range` touches, and its bits in each.
fn words(range: Range<usize>) -> impl Iterator<Item = (usize, u32)> + Clone {
    (range.start / IN_WORD..range.end.div_ceil(IN_WORD)).map(move |word| {
        let first = word * IN_WORD;
        let end = (range.end - first).min(IN_WORD);
        (word, bits(range.start.saturating_sub(first)..end))
    })
}

/// The columns set in a row, those side by side as one span.
fn spans(row: &[u32]) -> impl Iterator<Item = Range<usize>> + '_ {
    let end = row.len() * IN_WORD;
    let next = move |from: usize, set: bool| {
        let mut wanted = u32::MAX << (from % IN_WORD);
        for (at, word) in row.iter().enumerate().skip(from / IN_WORD) {
            let word = if set { *word } else { !*word };
            let found = word & wanted;
            if found != 0 {
                return at * IN_WORD + found.trailing_zeros() as usize;
            }
            wanted = u32::MAX;
        }
        end
    };
    let mut from = 0;
    std::iter::from_fn(move || {
        let start = next(from, true);
        from = next(start, false);
        (start < end).then_some(start..from)
    })
}

fn row_of(words: &[u32], across: usize, row: usize) -> &[u32] {
    &words[row * across..][..across]
}

/// Copies part of a row between two images that have it in the same place.
pub(super) fn copy_span(
    source: &AuthorityCpuBufferSnapshot,
    target: &mut [u8],
    target_stride: u32,
    row: usize,
    span: Range<usize>,
) -> Option<()> {
    let place = |stride: u32| {
        let start = row * stride as usize;
        start + span.start * 4..start + span.end * 4
    };
    target
        .get_mut(place(target_stride))?
        .copy_from_slice(source.bytes.get(place(source.stride))?);
    Some(())
}

/// Some pixels of an image, to be copied from the top a few rows at a time.
#[derive(Debug, Default)]
pub(super) struct PixelMask {
    columns: usize,
    across: usize,
    words: Vec<u32>,
    next_row: usize,
    rows: usize,
}

impl PixelMask {
    pub(super) fn of(size: Size, selection: Selection<'_>) -> Self {
        let across = (size.width as usize).div_ceil(IN_WORD);
        let rows = size.height as usize;
        let mut words_of = vec![0; across * rows];
        // The visitor never stops it.
        let _ = for_each_band_of(size, selection, |band| {
            // All its rows are alike: one is worked out, the others copy it.
            let first = band.rows.start * across;
            for span in band.spans {
                for (word, bits) in words(span.clone()) {
                    words_of[first + word] |= bits;
                }
            }
            for row in band.rows.skip(1) {
                words_of.copy_within(first..first + across, row * across);
            }
            Some(())
        });
        let empty = words_of.iter().all(|word| *word == 0);
        Self {
            columns: size.width as usize,
            across,
            words: words_of,
            next_row: if empty { rows } else { 0 },
            rows,
        }
    }

    pub(super) fn untouched(&self) -> bool {
        self.next_row == 0 && self.rows > 0
    }

    pub(super) fn finished(&self) -> bool {
        self.next_row == self.rows
    }

    /// Copies rows until `left` bytes are used up, by at most one row more.
    /// Pixels beside those meant are copied along: a word is as soon copied
    /// as looked at more closely.
    pub(super) fn copy_rows(
        &mut self,
        source: &AuthorityCpuBufferSnapshot,
        target: &mut AuthorityCpuBufferSnapshot,
        left: &mut usize,
    ) -> Option<()> {
        if self.finished() {
            return Some(());
        }
        let stride = target.stride;
        let target = super::raster_ops::bytes_mut(target);
        while !self.finished() && *left > 0 {
            // Looking at a row costs something too.
            let mut cost = IN_WORD;
            let mut from = 0;
            for run in row_of(&self.words, self.across, self.next_row)
                .chunk_by(|a, b| (*a == 0) == (*b == 0))
            {
                let to = from + run.len() * IN_WORD;
                if run[0] != 0 {
                    let span = from..to.min(self.columns);
                    cost += span.len() * 4 + SPAN_BYTES;
                    copy_span(source, target, stride, self.next_row, span)?;
                }
                from = to;
            }
            *left = left.saturating_sub(cost);
            self.next_row += 1;
        }
        Some(())
    }
}

/// The pixels of an image that changed. However they are drawn, they add up to
/// no more than there are.
#[derive(Debug)]
pub(super) struct ChangedPixels {
    size: Size,
    across: usize,
    words: Vec<u32>,
}

impl ChangedPixels {
    pub(super) fn new(size: Size) -> Self {
        let across = (size.width as usize).div_ceil(IN_WORD);
        Self {
            size,
            across,
            words: vec![0; across * size.height as usize],
        }
    }

    /// The rows and columns of `area` inside the image.
    fn inside(&self, area: Rect) -> Option<[Range<usize>; 2]> {
        let whole = Rect {
            x: 0,
            y: 0,
            width: self.size.width,
            height: self.size.height,
        };
        let area = intersect_rects(area, whole)?;
        let range = |from: i32, length: i32| from as usize..(from + length) as usize;
        Some([range(area.y, area.height), range(area.x, area.width)])
    }

    pub(super) fn note(&mut self, damage: &[Rect]) {
        for area in damage {
            let Some([rows, columns]) = self.inside(*area) else {
                continue;
            };
            for row in rows {
                for (word, bits) in words(columns.clone()) {
                    self.words[row * self.across + word] |= bits;
                }
            }
        }
    }

    /// About how many bytes it takes to copy them.
    pub(super) fn copy_bytes(&self) -> u64 {
        self.words
            .iter()
            .map(|word| {
                let begins = word & !(word << 1);
                u64::from(word.count_ones() * 4 + begins.count_ones() * SPAN_BYTES as u32)
            })
            .sum()
    }

    /// Visits those inside `area`, and inside `mask` if there is one.
    pub(super) fn for_each_span(
        &self,
        area: Rect,
        mask: Option<&PixelMask>,
        mut visit: impl FnMut(usize, Range<usize>) -> Option<()>,
    ) -> Option<()> {
        let Some([rows, columns]) = self.inside(area) else {
            return Some(());
        };
        let mut line = vec![0; self.across];
        for row in rows {
            let changed = row_of(&self.words, self.across, row);
            for (word, bits) in words(columns.clone()) {
                line[word] = changed[word] & bits;
            }
            if let Some(mask) = mask {
                let wanted = row_of(&mask.words, mask.across, row);
                line.iter_mut()
                    .zip(wanted)
                    .for_each(|(word, wanted)| *word &= wanted);
            }
            for span in spans(&line) {
                visit(row, span)?;
            }
        }
        Some(())
    }
}
