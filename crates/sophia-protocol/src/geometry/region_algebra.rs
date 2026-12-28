//! Set algebra over rectangle lists, in a canonical YX-banded form.
//!
//! Adapted from yserver's `crates/yserver/src/kms/render/region.rs` (MIT
//! License, Copyright (c) 2026 Jos Dehaes). The half-open band
//! decomposition, the shared one-dimensional interval merge, and the
//! canonical-form invariants are theirs. The rectangle type, the overflow
//! discipline, and the removal of their bounded-collapse cap are Sophia's.
//!
//! Binary operations sweep down the `y` edges of both operands. Between two
//! neighbouring edges the rectangles that are open there give each operand's
//! `x` spans, a merge of the two sorted lists combines them, and adjacent
//! slices carrying identical spans become one band.
//!
//! # Bounded work
//!
//! The result of a combination can be much larger than its operands, and the
//! way to a small result can be long, so [`RegionWork`] counts the spans an
//! operation visits and refuses past a limit. yserver's implementation
//! collapses a region to its bounding box past thirty-two rectangles instead.
//! That is absent here: a region that is collapsed and then *added*
//! over-covers, which costs work, but one that is collapsed and then
//! *subtracted* over-subtracts, which is a wrong answer. A refusal leaves the
//! choice to the caller, who knows which side is the right one.
//!
//! # Canonical form
//!
//! Every function here returns rectangles that are sorted by `(y, x)`,
//! pairwise disjoint, and vertically coalesced -- adjacent bands never carry
//! identical `x` spans. Two canonical lists are equal exactly when they
//! cover the same area, which is what lets a caller treat a change in the list
//! as a change in the shape.

use super::Rect;

/// A half-open span `[start, end)` on one axis.
///
/// Half-open bounds are what keep this free of the off-by-one that inclusive
/// rectangle algebra invites: two spans abut exactly when one's `end` equals
/// the other's `start`, with no adjustment.
type Span = (i64, i64);

/// An operation that would have visited more spans than it was allowed to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegionTooComplex;

/// The spans that operations may still visit. One value serves several
/// operations when they belong to one piece of work.
#[derive(Debug)]
pub struct RegionWork(usize);

impl Default for RegionWork {
    fn default() -> Self {
        Self(Self::LIMIT)
    }
}

/// Which way two span lists combine.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Op {
    Union,
    Intersect,
    Subtract,
}

/// One `y` band of a decomposed region: the slice `[top, bottom)` and the
/// `x` spans covered within it.
struct Band {
    top: i64,
    bottom: i64,
    spans: Vec<Span>,
}

/// One rectangle's edges.
struct Open {
    top: i64,
    bottom: i64,
    span: Span,
}

/// One operand on the way down: what is still to come, what is open in the
/// present slice, and the spans that covers.
struct Sweep {
    /// The next one to open is the last.
    waiting: Vec<Open>,
    /// Sorted by its left edge.
    open: Vec<Open>,
    spans: Vec<Span>,
}

impl Sweep {
    fn new(rects: &[Rect]) -> Self {
        let mut waiting: Vec<Open> = rects
            .iter()
            .filter(|rect| !rect.is_empty())
            .map(|rect| {
                let (left, top) = (i64::from(rect.x), i64::from(rect.y));
                Open {
                    top,
                    bottom: top + i64::from(rect.height),
                    span: (left, left + i64::from(rect.width)),
                }
            })
            .collect();
        waiting.sort_unstable_by_key(|rect| std::cmp::Reverse((rect.top, rect.span)));
        Self {
            waiting,
            open: Vec::new(),
            spans: Vec::new(),
        }
    }

    /// Move to the slice that begins at `top`. Every edge of either operand
    /// begins a slice, so no rectangle can begin or end inside one.
    fn advance(&mut self, top: i64, work: &mut RegionWork) -> Result<(), RegionTooComplex> {
        work.spend(self.open.len())?;
        self.open.retain(|rect| rect.bottom > top);
        let kept = self.open.len();
        while let Some(rect) = self.waiting.pop_if(|rect| rect.top <= top) {
            self.open.push(rect);
        }
        work.spend(self.open.len() - kept)?;
        if self.open.len() > kept {
            // Two sorted runs, which the stable sort merges.
            self.open.sort_by_key(|rect| rect.span);
        }
        self.spans.clear();
        for (start, end) in self.open.iter().map(|rect| rect.span) {
            match self.spans.last_mut() {
                // Abutting counts as overlapping: [0,5) and [5,9) are one
                // span, which is what keeps the canonical form minimal.
                Some(last) if start <= last.1 => last.1 = last.1.max(end),
                _ => self.spans.push((start, end)),
            }
        }
        Ok(())
    }
}

/// Combine two sorted lists of spans that do not touch into another one.
fn combine_spans(a: &[Span], b: &[Span], op: Op) -> Vec<Span> {
    // The starts and ends of a list in order; past an odd number of them a
    // point is inside.
    let edge = |spans: &[Span], index: usize| match spans.get(index / 2) {
        Some((start, _)) if index.is_multiple_of(2) => *start,
        Some((_, end)) => *end,
        None => i64::MAX,
    };
    let (mut in_a, mut in_b) = (0, 0);
    let mut began = None;
    let mut out = Vec::new();
    loop {
        let (next_a, next_b) = (edge(a, in_a), edge(b, in_b));
        let at = next_a.min(next_b);
        if at == i64::MAX {
            return out;
        }
        in_a += usize::from(next_a == at);
        in_b += usize::from(next_b == at);
        let (inside_a, inside_b) = (in_a % 2 == 1, in_b % 2 == 1);
        let keep = match op {
            Op::Union => inside_a || inside_b,
            Op::Intersect => inside_a && inside_b,
            Op::Subtract => inside_a && !inside_b,
        };
        match began {
            None if keep => began = Some(at),
            Some(start) if !keep => {
                out.push((start, at));
                began = None;
            }
            _ => {}
        }
    }
}

impl RegionWork {
    /// Many times what the outline of a window of text needs, and a few
    /// milliseconds at most.
    pub const LIMIT: usize = 1 << 19;

    /// Work that ends sooner than [`Self::LIMIT`].
    pub const fn limited(spans: usize) -> Self {
        Self(spans)
    }

    fn spend(&mut self, spans: usize) -> Result<(), RegionTooComplex> {
        let left = self.0.checked_sub(spans);
        self.0 = left.unwrap_or(0);
        left.map(|_| ()).ok_or(RegionTooComplex)
    }

    /// Decompose two rectangle lists into shared `y` slices and combine each.
    fn combine(&mut self, a: &[Rect], b: &[Rect], op: Op) -> Result<Vec<Rect>, RegionTooComplex> {
        self.spend(a.len().saturating_add(b.len()))?;
        let (mut a, mut b) = (Sweep::new(a), Sweep::new(b));
        let mut edges: Vec<i64> = a
            .waiting
            .iter()
            .chain(&b.waiting)
            .flat_map(|rect| [rect.top, rect.bottom])
            .collect();
        edges.sort_unstable();
        edges.dedup();

        let mut bands: Vec<Band> = Vec::new();
        for window in edges.windows(2) {
            let (top, bottom) = (window[0], window[1]);
            a.advance(top, self)?;
            b.advance(top, self)?;
            let spans = combine_spans(&a.spans, &b.spans, op);
            if spans.is_empty() {
                continue;
            }
            // Vertical coalescing: a band with the same spans as the one it
            // abuts is the same band. Without this the form is not canonical
            // and equality stops meaning what it should.
            match bands.last_mut() {
                Some(last) if last.bottom == top && last.spans == spans => last.bottom = bottom,
                _ => bands.push(Band { top, bottom, spans }),
            }
        }

        let mut out = Vec::new();
        for band in bands {
            for (start, end) in band.spans {
                // The inputs are i32 rectangles and every edge is one of
                // theirs, so this cannot lose information; the arithmetic ran
                // wider only so intermediate sums could not wrap.
                out.push(Rect {
                    x: start as i32,
                    y: band.top as i32,
                    width: (end - start) as i32,
                    height: (band.bottom - band.top) as i32,
                });
            }
        }
        Ok(out)
    }

    /// Everything either list covers.
    pub fn union(&mut self, a: &[Rect], b: &[Rect]) -> Result<Vec<Rect>, RegionTooComplex> {
        self.combine(a, b, Op::Union)
    }

    /// Everything both lists cover.
    pub fn intersect(&mut self, a: &[Rect], b: &[Rect]) -> Result<Vec<Rect>, RegionTooComplex> {
        self.combine(a, b, Op::Intersect)
    }

    /// Everything `a` covers and `b` does not.
    pub fn subtract(&mut self, a: &[Rect], b: &[Rect]) -> Result<Vec<Rect>, RegionTooComplex> {
        self.combine(a, b, Op::Subtract)
    }
}

/// The canonical form of a rectangle list: sorted, disjoint, coalesced.
///
/// Empty rectangles drop out, overlaps merge, and the result covers exactly
/// the area the input did.
pub fn canonicalize(rects: &[Rect]) -> Result<Vec<Rect>, RegionTooComplex> {
    union(rects, &[])
}

/// Everything either list covers.
pub fn union(a: &[Rect], b: &[Rect]) -> Result<Vec<Rect>, RegionTooComplex> {
    RegionWork::default().union(a, b)
}

/// Everything both lists cover.
pub fn intersect(a: &[Rect], b: &[Rect]) -> Result<Vec<Rect>, RegionTooComplex> {
    RegionWork::default().intersect(a, b)
}

/// Everything `a` covers and `b` does not.
pub fn subtract(a: &[Rect], b: &[Rect]) -> Result<Vec<Rect>, RegionTooComplex> {
    RegionWork::default().subtract(a, b)
}

/// Move every rectangle, saturating rather than wrapping at the edges of the
/// coordinate space.
pub fn translate(rects: &[Rect], dx: i32, dy: i32) -> Result<Vec<Rect>, RegionTooComplex> {
    let moved: Vec<Rect> = rects
        .iter()
        .filter(|rect| !rect.is_empty())
        .map(|rect| Rect {
            x: rect.x.saturating_add(dx),
            y: rect.y.saturating_add(dy),
            width: rect.width,
            height: rect.height,
        })
        .collect();
    canonicalize(&moved)
}

/// The smallest rectangle containing every rectangle, or `None` when the
/// region is empty.
pub fn extents(rects: &[Rect]) -> Option<Rect> {
    let mut bounds: Option<(i64, i64, i64, i64)> = None;
    for rect in rects.iter().filter(|rect| !rect.is_empty()) {
        let left = i64::from(rect.x);
        let top = i64::from(rect.y);
        let right = left + i64::from(rect.width);
        let bottom = top + i64::from(rect.height);
        bounds = Some(match bounds {
            Some((l, t, r, b)) => (l.min(left), t.min(top), r.max(right), b.max(bottom)),
            None => (left, top, right, bottom),
        });
    }
    bounds.map(|(left, top, right, bottom)| Rect {
        x: left as i32,
        y: top as i32,
        width: (right - left) as i32,
        height: (bottom - top) as i32,
    })
}

/// Whether a point falls inside the region.
pub fn contains_point(rects: &[Rect], x: i32, y: i32) -> bool {
    rects.iter().any(|rect| {
        !rect.is_empty()
            && x >= rect.x
            && y >= rect.y
            && x < rect.x.saturating_add(rect.width)
            && y < rect.y.saturating_add(rect.height)
    })
}
