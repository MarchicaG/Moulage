//! The strips that finish the borders of a garment, on the fabric: the bias of a neckline and of
//! the armholes, the straight one of a waist. They are no pieces of the pattern, only a length and
//! a width said on the cover, and they are cut last, from the fabric opened out.
//!
//! [`crate::sheet::fabric_need_either_way`] lays them for real on what the cutting lines of the
//! pieces leave: a straight one along the fabric or across it, one on the bias at 45 degrees, in
//! one length if that takes no more fabric, else in up to [`MAX_PARTS`] parts. Each goes to the
//! highest place found, longest first, and what sticks out below the pieces is more fabric to buy.
//!
//! The search goes down the fabric by rows of [`ROW_MM`]. In a row a piece takes all from its
//! leftmost to its rightmost point, so a place that is found is free, and one that is hidden in a
//! hollow of a piece is not found.

use glam::DVec2;
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

/// What each join of a strip cut in parts takes, mm: two seam allowances of 1 cm.
pub const JOIN_MM: f64 = 20.0;
/// The most parts a strip is cut in, where the fabric is wide enough for them.
pub const MAX_PARTS: u32 = 3;
/// What is left between a strip and a piece, mm.
pub const CLEAR_MM: f64 = 5.0;
/// A strip is not cut in parts shorter than this, mm.
const PART_MIN_MM: f64 = 150.0;
/// The height of a row of the search, mm.
const ROW_MM: f64 = 10.0;
/// Two shapes that touch do not overlap, mm.
const TOUCH_MM: f64 = 1e-6;

/// A strip to cut, with its margins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    pub long_mm: f64,
    pub wide_mm: f64,
    /// At 45 degrees to the grain; otherwise straight, along the fabric or across it.
    pub bias: bool,
}

/// A strip, or a part of one, on the fabric opened out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StripPlacement {
    /// Index of the strip in the slice given.
    pub strip: u32,
    /// Its corners, in order: x from one selvedge to the other, y along the length.
    pub corners: [DVec2; 4],
}

/// How a strip lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Across,
    Along,
    /// On the bias, down to the right.
    Down,
    /// On the bias, up to the right.
    Up,
}

/// The corners of a strip `long` by `wide`, its box from the origin.
fn corners(way: Way, long: f64, wide: f64) -> [DVec2; 4] {
    let rectangle = |w: f64, h: f64| {
        [
            DVec2::ZERO,
            DVec2::new(w, 0.0),
            DVec2::new(w, h),
            DVec2::new(0.0, h),
        ]
    };
    let (l, w) = (long * FRAC_1_SQRT_2, wide * FRAC_1_SQRT_2);
    let down = [
        DVec2::new(w, 0.0),
        DVec2::new(l + w, l),
        DVec2::new(l, l + w),
        DVec2::new(0.0, w),
    ];
    match way {
        Way::Across => rectangle(long, wide),
        Way::Along => rectangle(wide, long),
        Way::Down => down,
        Way::Up => down.map(|p| DVec2::new(l + w - p.x, p.y)),
    }
}

/// Where along x the middle line of a strip on the bias is at `y = 0`.
fn across_bias(way: Way, shape: &[DVec2; 4]) -> f64 {
    let middle = 0.5 * (shape[0] + shape[2]);
    if way == Way::Down {
        middle.x - middle.y
    } else {
        middle.x + middle.y
    }
}

/// What is taken: from `row` on, in each row, a stretch of the width.
#[derive(Debug, Clone, Copy)]
struct Taken {
    row: usize,
    /// Of the stretches, `first..end`.
    first: usize,
    end: usize,
    /// A strip on the bias: how it lies, and [`across_bias`] of it.
    bias: Option<(Way, f64)>,
}

/// The buffers of the search, kept from one call to the next.
#[derive(Debug, Clone, Default)]
pub(crate) struct StripWork {
    /// The pieces, then the strips laid.
    taken: Vec<Taken>,
    stretches: Vec<[f64; 2]>,
    /// How many of `taken` and of `stretches` are of the pieces.
    pieces: [usize; 2],
    order: Vec<u32>,
    /// Work: the stretches of the shape being laid, and where its left side cannot be.
    shape: Vec<[f64; 2]>,
    barred: Vec<[f64; 2]>,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn row_of(y: f64) -> usize {
    // Finite and not negative; past the largest number it stays there.
    (y / ROW_MM).max(0.0) as usize
}

#[allow(clippy::cast_precision_loss)]
fn row_top(row: usize) -> f64 {
    row as f64 * ROW_MM
}

/// Widens the stretches `out`, which start at row `first`, by the segment from `a` to `b` with
/// `clear` round it.
fn add_segment([a, b]: [DVec2; 2], clear: f64, first: usize, out: &mut [[f64; 2]]) {
    let (top, bottom) = if a.y <= b.y { (a, b) } else { (b, a) };
    let slope = if bottom.y > top.y {
        (bottom.x - top.x) / (bottom.y - top.y)
    } else {
        0.0
    };
    let rows = row_of(top.y - clear)..=row_of(bottom.y + clear);
    for row in rows {
        let Some(stretch) = row.checked_sub(first).and_then(|k| out.get_mut(k)) else {
            continue;
        };
        let y = row_top(row);
        let mut take = |x: f64| {
            stretch[0] = stretch[0].min(x - clear);
            stretch[1] = stretch[1].max(x + clear);
        };
        if bottom.y > top.y {
            for y in [y - clear, y + ROW_MM + clear] {
                let y = y.clamp(top.y, bottom.y);
                take(top.x + (y - top.y) * slope);
            }
        } else {
            take(top.x);
            take(bottom.x);
        }
    }
}

const NOTHING: [f64; 2] = [f64::INFINITY, f64::NEG_INFINITY];

impl StripWork {
    /// Forgets the pieces of before.
    pub(crate) fn start(&mut self) {
        self.taken.clear();
        self.stretches.clear();
        self.pieces = [0; 2];
    }

    /// A piece on the fabric opened out: its cutting line, closed, y from the first row; finite.
    pub(crate) fn piece(&mut self, ring: impl Iterator<Item = DVec2> + Clone) {
        let (mut top, mut bottom) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in ring.clone() {
            (top, bottom) = (top.min(p.y), bottom.max(p.y));
        }
        if top > bottom {
            return;
        }
        let (row, first) = (row_of(top - CLEAR_MM), self.stretches.len());
        let end = first + row_of(bottom + CLEAR_MM) + 1 - row;
        self.stretches.resize(end, NOTHING);
        for (a, b) in ring.clone().zip(ring.skip(1)) {
            add_segment([a, b], CLEAR_MM, row, &mut self.stretches[first..]);
        }
        self.taken.push(Taken {
            row,
            first,
            end,
            bias: None,
        });
        self.pieces = [self.taken.len(), self.stretches.len()];
    }

    /// Lays `strips` between `left` and `right`, from `top` down, each in one part or in up to
    /// `parts`; how far below `top` they go, or `None` if one is too long for the fabric.
    pub(crate) fn lay(
        &mut self,
        strips: &[Strip],
        parts: u32,
        ([left, right], top): ([f64; 2], f64),
        out: &mut Vec<StripPlacement>,
    ) -> Option<f64> {
        out.clear();
        self.taken.truncate(self.pieces[0]);
        self.stretches.truncate(self.pieces[1]);
        self.order.clear();
        self.order.extend(0..u32::try_from(strips.len()).ok()?);
        // The straight ones first, which take the most room, then the longest.
        self.order.sort_unstable_by(|&a, &b| {
            let [p, q] = [a, b].map(|i| strips[i as usize]);
            (p.bias.cmp(&q.bias))
                .then(q.long_mm.total_cmp(&p.long_mm))
                .then(a.cmp(&b))
        });
        let mut bottom: f64 = 0.0;
        // Where the last strip as long as this one looked first: above there is no room for it.
        let mut from = (f64::NAN, [0; 2]);
        for k in 0..self.order.len() {
            let index = self.order[k];
            let Strip {
                long_mm,
                wide_mm,
                bias,
            } = strips[index as usize];
            let most = if bias { parts } else { 1 };
            let enough = |n: &u32| *n == 1 || part_mm(long_mm, *n) >= PART_MIN_MM;
            let cut = (1..=most).rev().find(enough).unwrap_or(1);
            let long = part_mm(long_mm, cut);
            #[allow(clippy::float_cmp)] // the same strip again, or one as long
            if from.0 != long {
                from = (long, [0; 2]);
            }
            let ways = if bias {
                [Way::Down, Way::Up]
            } else {
                [Way::Across, Way::Along]
            };
            for _ in 0..cut {
                let mut best: Option<(f64, Way, DVec2)> = None;
                for (way, from) in ways.into_iter().zip(&mut from.1) {
                    let Some((row, x)) = self.highest(way, [long, wide_mm], [left, right], *from)
                    else {
                        continue;
                    };
                    *from = row;
                    let at = DVec2::new(x, row_top(row));
                    let low = corners(way, long, wide_mm)[2].y + at.y;
                    if best.is_none_or(|(least, ..)| low < least) {
                        best = Some((low, way, at));
                    }
                }
                let (low, way, at) = best?;
                bottom = bottom.max(low);
                let shape = corners(way, long, wide_mm).map(|p| p + at);
                self.take(way, at, &shape, low);
                out.push(StripPlacement {
                    strip: index,
                    corners: shape.map(|p| p + DVec2::new(0.0, top)),
                });
            }
        }
        Some(bottom)
    }

    /// `shape` is a strip now, which lies `way` with its box at `at`.
    fn take(&mut self, way: Way, at: DVec2, shape: &[DVec2; 4], bottom: f64) {
        let (row, first) = (row_of(at.y + 0.5 * ROW_MM), self.stretches.len());
        let end = first + row_of(bottom - at.y - TOUCH_MM) + 1;
        self.stretches.resize(end, NOTHING);
        for k in 0..4 {
            let side = [shape[k], shape[(k + 1) % 4]];
            add_segment(side, 0.0, row, &mut self.stretches[first..]);
        }
        self.taken.push(Taken {
            row,
            first,
            end,
            bias: matches!(way, Way::Down | Way::Up).then(|| (way, across_bias(way, shape))),
        });
    }

    /// The highest row from `from` on where a strip that lies `way` is free of what is taken, and
    /// its leftmost place there; `None` if it is wider than the fabric.
    fn highest(
        &mut self,
        way: Way,
        [long, wide]: [f64; 2],
        [left, right]: [f64; 2],
        from: usize,
    ) -> Option<(usize, f64)> {
        let shape = corners(way, long, wide);
        let size = shape.into_iter().fold(DVec2::ZERO, DVec2::max);
        if size.x > right - left + TOUCH_MM {
            return None;
        }
        self.shape.clear();
        self.shape.resize(row_of(size.y - TOUCH_MM) + 1, NOTHING);
        for k in 0..4 {
            add_segment([shape[k], shape[(k + 1) % 4]], 0.0, 0, &mut self.shape);
        }
        let rows = self.shape.len();
        let last = self.taken.iter().map(|t| t.row + t.end - t.first).max();
        for row in from..=last.unwrap_or(0).max(from) {
            self.barred.clear();
            for t in &self.taken {
                let count = t.end - t.first;
                if t.row >= row + rows || t.row + count <= row {
                    continue;
                }
                if let Some((_, across)) = t.bias.filter(|(other, _)| *other == way) {
                    // Side by side, a width apart across the bias.
                    let down = DVec2::new(0.0, row_top(row));
                    let level = across - across_bias(way, &shape.map(|p| p + down));
                    let apart = wide * SQRT_2;
                    self.barred.push([level - apart, level + apart]);
                    continue;
                }
                let both = row.max(t.row)..(row + rows).min(t.row + count);
                for r in both {
                    let taken = self.stretches[t.first + r - t.row];
                    let own = self.shape[r - row];
                    self.barred.push([taken[0] - own[1], taken[1] - own[0]]);
                }
            }
            // From stretch to stretch, to the right.
            let mut x = left;
            loop {
                let past = self
                    .barred
                    .iter()
                    .filter(|b| b[0] + TOUCH_MM < x && x < b[1] - TOUCH_MM)
                    .map(|b| b[1])
                    .fold(x, f64::max);
                if past <= x || past + size.x > right + TOUCH_MM {
                    if past <= x {
                        return Some((row, x));
                    }
                    break;
                }
                x = past;
            }
        }
        None
    }
}

/// How long each of the `parts` of a strip `long` is, with the joins.
fn part_mm(long: f64, parts: u32) -> f64 {
    let n = f64::from(parts);
    (long + (n - 1.0) * JOIN_MM) / n
}
