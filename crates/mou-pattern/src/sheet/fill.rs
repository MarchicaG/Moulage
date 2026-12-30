//! Pieces laid in the holes the others leave: the second way of [`layout`](super::layout).
//!
//! The shelves see the box of a piece; here a piece is what its cutting lines go round, on a grid
//! of cells ([`Shapes`]). In a given order each goes to the first free place: on A4 the one that
//! prints fewest new sheets, then the highest, then the leftmost; on A0 the highest of the first
//! sheet with room. The grid is rounded outwards, so two cutting lines are never nearer than
//! [`PIECE_GAP_MM`].
//!
//! A row of the grid is the bits of a number: all the places along it are tried at once.

use std::cmp::Reverse;
use std::ops::Range;

use glam::DVec2;

use super::{EDGE_PAD_MM, Layer, PIECE_GAP_MM, Paper, Turn};

/// The side of a cell, mm: two are the gap between two pieces, and the widest A4 strip fits in a
/// row. Larger for a piece that makes the strip wider.
const CELL_MM: f64 = 0.5 * PIECE_GAP_MM;
/// Cells in a row.
const ROW: u32 = u128::BITS;
/// The next line tried under one with no place.
const STEP: usize = 3;

/// A row of a shape: bits `from..=to`.
#[derive(Debug, Clone, Copy)]
struct Run {
    row: u32,
    from: u32,
    to: u32,
}

/// A piece on the grid, turned one way: every cell that a cutting line touches or goes round.
#[derive(Debug, Clone, Default)]
struct Shape {
    rows: Vec<u128>,
    runs: Vec<Run>,
    wide: u32,
}

impl Shape {
    /// Reads piece `i` of `layers`, with its box `b` before the turn; `false` if it is too large.
    fn read(
        &mut self,
        (layers, i): (&[Layer<'_>], usize),
        b: [DVec2; 2],
        turn: Turn,
        cell: f64,
        round: &mut Vec<u128>,
    ) -> bool {
        let b = turn.apply_box(b);
        let Some((wide, high)) = cells((b[1] - b[0]).x, cell).zip(cells((b[1] - b[0]).y, cell))
        else {
            return false;
        };
        if wide > ROW as usize {
            return false;
        }
        self.rows.clear();
        self.rows.resize(high, 0);
        self.wide = to_u32(wide);
        for layer in layers {
            let Some(piece) = layer.pieces.get(i) else {
                continue;
            };
            let shift = layer.shift(i);
            let points = &piece.cut_line.points;
            let at = points
                .iter()
                .map(|&p| (turn.apply(p + shift) - b[0]) / cell);
            self.draw(at, round);
        }
        self.runs.clear();
        for (row, &bits) in (0..).zip(&self.rows) {
            let mut left = bits;
            while left != 0 {
                let from = left.trailing_zeros();
                let long = (left >> from).trailing_ones();
                self.runs.push(Run {
                    row,
                    from,
                    to: from + long - 1,
                });
                left &= !span(from, from + long - 1);
            }
        }
        // The longest first: they are the first to find no place.
        self.runs
            .sort_unstable_by_key(|r| (Reverse(r.to - r.from), r.row, r.from));
        true
    }

    /// Adds the ring of the points `at`, in cells. `round`: a buffer.
    fn draw(&mut self, mut at: impl Iterator<Item = DVec2>, round: &mut Vec<u128>) {
        /// Of a cell: a line this near to one touches it.
        const NEAR: f64 = 1e-6;
        let Some(first) = at.next() else { return };
        let last = self.rows.len().saturating_sub(1);
        let wide = self.wide as usize - 1;
        let column = |x: f64| to_u32(to_cell(x, wide));
        round.clear();
        round.resize(self.rows.len(), 0);
        let mut before = first;
        for next in at.chain([first]) {
            let (p, q) = if before.y <= next.y {
                (before, next)
            } else {
                (next, before)
            };
            before = next;
            let (top, end) = (to_cell(p.y - NEAR, last), to_cell(q.y + NEAR, last));
            let slope = (q.x - p.x) / (q.y - p.y);
            let on = |y: f64| p.x + (y.clamp(p.y, q.y) - p.y) * slope;
            for (row, (bits, round)) in
                (top..=end).zip(self.rows[top..=end].iter_mut().zip(&mut round[top..=end]))
            {
                #[allow(clippy::cast_precision_loss)]
                let y = row as f64;
                let (from, to) = if top == end || !slope.is_finite() {
                    (p.x, q.x)
                } else {
                    (on(y - NEAR), on(y + 1.0 + NEAR))
                };
                let (from, to) = (from.min(to) - NEAR, from.max(to) + NEAR);
                *bits |= span(column(from), column(to));
                // What the ring goes round, by the middle of the row: what an odd number of its
                // sides is to the left of.
                if (p.y <= y + 0.5) != (q.y <= y + 0.5) {
                    *round ^= u128::MAX << column(on(y + 0.5));
                }
            }
        }
        for (bits, round) in self.rows.iter_mut().zip(round) {
            *bits |= *round;
        }
    }
}

/// Bits `from..=to`.
fn span(from: u32, to: u32) -> u128 {
    (u128::MAX >> (ROW - 1 - (to - from))) << from
}

/// The places `x` where bits `from..=to`, moved by `x`, meet `bits`.
fn meets(bits: u128, from: u32, to: u32) -> u128 {
    let mut out = bits >> from;
    let (long, mut done) = (to - from + 1, 1);
    while 2 * done <= long {
        out |= out >> done;
        done *= 2;
    }
    out | out >> (long - done)
}

/// The cells `mm` takes; `None` if they are too many.
fn cells(mm: f64, cell: f64) -> Option<usize> {
    let count = (mm / cell).ceil().max(1.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    (count < 4096.0).then_some(count as usize)
}

/// The cell `x` is in, of `0..=last`.
fn to_cell(x: f64, last: usize) -> usize {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cell = x.max(0.0) as usize;
    cell.min(last)
}

/// A count on the grid: a few thousand at most.
fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// The rows or the columns of cells that only sheet `k` of a line of them prints, of a grid
/// `count` long that starts [`EDGE_PAD_MM`] in: a cell all in the overlap is on both.
fn only_on(k: usize, printable: f64, step: f64, cell: f64, count: usize) -> Range<usize> {
    #[allow(clippy::cast_precision_loss)]
    let first = k as f64 * step;
    let overlap = printable - step;
    let low = if k == 0 { 0.0 } else { first + overlap };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let at = |mm: f64| (((mm - EDGE_PAD_MM) / cell).max(0.0)) as usize;
    let end = ((first + step - EDGE_PAD_MM) / cell).ceil().max(0.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let end = (end as usize).min(count);
    at(low).min(end)..end
}

/// The pieces on the grid, and the buffers of the fill.
#[derive(Debug, Clone, Default)]
pub(super) struct Fill {
    /// Of every piece, as it is and, on A0, a quarter turned.
    shapes: Vec<[Shape; 2]>,
    cell: f64,
    /// What is taken, the gap round it too: on A0 a sheet after the other.
    taken: Vec<u128>,
    /// The sheets of the A4 grid with something on them: the bits of a row are its columns.
    sheets: Vec<u32>,
    /// The columns, as bits, and the rows of cells that only a column, or a row, of sheets prints.
    columns: Vec<u128>,
    lines: Vec<Range<usize>>,
    round: Vec<u128>,
}

impl Fill {
    /// Reads the pieces for strips up to `widest_mm` wide; `false` if the grid has no room.
    pub(super) fn read(
        &mut self,
        layers: &[Layer<'_>],
        boxes: &[Option<[DVec2; 2]>],
        widest_mm: f64,
        turned: bool,
    ) -> bool {
        self.cell = CELL_MM.max((widest_mm - 2.0 * EDGE_PAD_MM) / f64::from(ROW));
        if self.cell.is_nan() || self.cell > PIECE_GAP_MM {
            return false;
        }
        if self.shapes.len() < boxes.len() {
            self.shapes.resize_with(boxes.len(), Default::default);
        }
        for (i, (b, shapes)) in boxes.iter().zip(&mut self.shapes).enumerate() {
            let Some(b) = *b else { continue };
            for (turn, shape) in [Turn::None, Turn::Quarter].into_iter().zip(shapes) {
                if turn != Turn::None && !turned {
                    break;
                }
                if !shape.read((layers, i), b, turn, self.cell, &mut self.round) {
                    // Too wide this way: it goes the other, or nowhere.
                    shape.rows.clear();
                }
            }
        }
        true
    }

    /// The gap, in cells.
    fn gap(&self) -> usize {
        if self.cell * 2.0 >= PIECE_GAP_MM {
            2
        } else {
            3
        }
    }

    /// Takes the cells of a shape at `(x, y)` of the rows from `base` to `end`, and the gap.
    fn take(&mut self, (i, turn): (usize, usize), (x, y): (u32, usize), rows: Range<usize>) {
        let gap = self.gap();
        let shape = &self.shapes[i][turn];
        for (k, &bits) in shape.rows.iter().enumerate() {
            let bits = bits << x;
            let grown = (1..=gap).fold(bits, |b, g| b | bits << g | bits >> g);
            let row = rows.start + y + k;
            let low = row.saturating_sub(gap).max(rows.start);
            for taken in &mut self.taken[low..(row + gap + 1).min(rows.end)] {
                *taken |= grown;
            }
        }
    }

    /// The places along line `y`, from row `base` on, where a shape is on nothing taken.
    fn free(&self, shape: &Shape, row: usize, room: u128) -> u128 {
        let mut free = room;
        for run in &shape.runs {
            let taken = self.taken.get(row + run.row as usize).copied();
            if let Some(taken) = taken.filter(|&t| t != 0) {
                free &= !meets(taken, run.from, run.to);
                if free == 0 {
                    break;
                }
            }
        }
        free
    }

    /// The pieces of `order` in a strip `columns` sheets wide, `limit` mm: `at` is where their
    /// origins go. `None` if one has no place, or it takes more than `most` sheets.
    pub(super) fn strip(
        &mut self,
        boxes: &[Option<[DVec2; 2]>],
        order: &[u32],
        (columns, limit): (usize, f64),
        most: usize,
        at: &mut [DVec2],
    ) -> Option<()> {
        let paper = Paper::A4Tiled;
        let (printable, step) = (paper.printable_mm(), paper.step_mm());
        let cell = self.cell;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let wide = (((limit - 2.0 * EDGE_PAD_MM) / cell) as u32).min(ROW);
        self.columns.clear();
        self.columns.extend((0..columns).map(|c| {
            let on = only_on(c, printable.x, step.x, cell, wide as usize);
            if on.is_empty() {
                0
            } else {
                span(to_u32(on.start), to_u32(on.end - 1))
            }
        }));
        self.lines.clear();
        self.taken.clear();
        self.sheets.clear();
        at.fill(DVec2::ZERO);
        let mut count = 0;
        for &i in order {
            let i = i as usize;
            let Some(b) = boxes[i] else { continue };
            let shape = &self.shapes[i][0];
            let high = shape.rows.len();
            if high == 0 || shape.wide > wide {
                return None;
            }
            let room = span(0, wide - shape.wide);
            while (self.lines.last()).is_none_or(|l| l.start < self.taken.len() + high) {
                let row = self.lines.len();
                let on = only_on(row, printable.y, step.y, cell, usize::MAX);
                self.lines.push(on);
                self.sheets.push(0);
            }
            // Fewest new sheets, and where.
            let mut best: Option<(u32, u32, usize)> = None;
            for y in (0..=self.taken.len()).step_by(STEP) {
                let mut new = Counts::default();
                for (row, bits) in self.by_sheet(shape, y) {
                    let (from, to) = (bits.trailing_zeros(), ROW - 1 - bits.leading_zeros());
                    let used = self.sheets[row];
                    for (c, &on) in self.columns.iter().enumerate() {
                        if used >> c & 1 == 0 && on != 0 {
                            new.add(meets(on, from, to));
                        }
                    }
                }
                // Room is looked for only where it would be better.
                let better = best.map_or(room, |(least, ..)| new.below(least, room));
                if better == 0 {
                    continue;
                }
                let free = self.free(shape, y, better);
                if free == 0 {
                    continue;
                }
                let (few, places) = new.fewest(free);
                best = Some((few, places.trailing_zeros(), y));
                if few == 0 {
                    break;
                }
            }
            let (few, x, y) = best?;
            count += few as usize;
            if count > most {
                return None;
            }
            for k in 0..self.lines.len() {
                let bits = self.on_sheet(&self.shapes[i][0], y, k) << x;
                for (c, &on) in self.columns.iter().enumerate() {
                    self.sheets[k] |= u32::from(bits & on != 0) << c;
                }
            }
            let gap = self.gap();
            let end = self.taken.len().max(y + high + gap);
            self.taken.resize(end, 0);
            self.take((i, 0), (x, y), 0..end);
            #[allow(clippy::cast_precision_loss)]
            let corner = DVec2::new(f64::from(x), y as f64) * cell;
            at[i] = DVec2::splat(EDGE_PAD_MM) + corner - b[0];
        }
        Some(())
    }

    /// What of `shape`, at line `y`, only row `row` of the sheets prints: its rows one on the other.
    fn on_sheet(&self, shape: &Shape, y: usize, row: usize) -> u128 {
        let lines = &self.lines[row];
        let own = lines.start.max(y) - y..lines.end.clamp(y, y + shape.rows.len()) - y;
        let bits = shape.rows.get(own).unwrap_or(&[]);
        bits.iter().fold(0, |a, b| a | b)
    }

    /// The rows of sheets that `shape` is on at line `y`, and what is there.
    fn by_sheet(&self, shape: &Shape, y: usize) -> impl Iterator<Item = (usize, u128)> {
        let lines = self.lines.iter().enumerate();
        let lines = lines.skip_while(move |(_, l)| l.end <= y);
        let on = lines.take_while(move |(_, l)| l.start < y + shape.rows.len());
        let on = on.map(move |(row, _)| (row, self.on_sheet(shape, y, row)));
        on.filter(|&(_, bits)| bits != 0)
    }

    /// The pieces of `order` on whole sheets, one under the other, fewer than `limit`: where they
    /// go and how they are turned; how many sheets.
    pub(super) fn sheets(
        &mut self,
        boxes: &[Option<[DVec2; 2]>],
        order: &[u32],
        limit: usize,
        at: &mut [DVec2],
        turns: &mut [Turn],
    ) -> Option<usize> {
        let printable = Paper::A0.printable_mm();
        let inner = (printable - DVec2::splat(2.0 * EDGE_PAD_MM)) / self.cell;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (wide, high) = ((inner.x as u32).min(ROW), inner.y as usize);
        self.taken.clear();
        at.fill(DVec2::ZERO);
        turns.fill(Turn::None);
        let mut count = 0;
        for &i in order {
            let i = i as usize;
            let Some(b) = boxes[i] else { continue };
            let mut sheet = 0;
            let (turn, x, y) = loop {
                if sheet == count {
                    count += 1;
                    if count >= limit {
                        return None;
                    }
                    self.taken.resize(count * high, 0);
                }
                let mut best: Option<(usize, usize, u32, usize)> = None;
                for (turn, shape) in self.shapes[i].iter().enumerate() {
                    let long = shape.rows.len();
                    if long == 0 || long > high || shape.wide > wide {
                        continue;
                    }
                    let room = span(0, wide - shape.wide);
                    for y in (0..=high - long).step_by(STEP) {
                        if best.is_some_and(|(end, ..)| end <= y + long) {
                            break;
                        }
                        let free = self.free(shape, sheet * high + y, room);
                        if free != 0 {
                            best = Some((y + long, turn, free.trailing_zeros(), y));
                            break;
                        }
                    }
                }
                if let Some((_, turn, x, y)) = best {
                    break (turn, x, y);
                }
                sheet += 1;
            };
            self.take((i, turn), (x, y), sheet * high..(sheet + 1) * high);
            turns[i] = [Turn::None, Turn::Quarter][turn];
            #[allow(clippy::cast_precision_loss)]
            let corner = DVec2::new(f64::from(x), y as f64) * self.cell;
            #[allow(clippy::cast_precision_loss)]
            let top = DVec2::new(0.0, sheet as f64 * printable.y);
            at[i] = top + DVec2::splat(EDGE_PAD_MM) + corner - turns[i].apply_box(b)[0];
        }
        Some(count)
    }
}

/// A count for each place of a row, up to 31, a bit of it in each number.
#[derive(Default)]
struct Counts([u128; 5]);

impl Counts {
    /// One more at `places`.
    fn add(&mut self, places: u128) {
        let mut carry = places;
        for bit in &mut self.0 {
            (*bit, carry) = (*bit ^ carry, *bit & carry);
        }
    }

    /// Which of `places` have a count under `limit`.
    fn below(&self, limit: u32, places: u128) -> u128 {
        let (mut under, mut same) = (0, places);
        for (k, bit) in self.0.iter().enumerate().rev() {
            if limit >> k & 1 == 1 {
                under |= same & !bit;
                same &= bit;
            } else {
                same &= !bit;
            }
        }
        under
    }

    /// The least count at `places`, of which there is one, and where it is.
    fn fewest(&self, mut places: u128) -> (u32, u128) {
        let mut least = 0;
        for (k, bit) in self.0.iter().enumerate().rev() {
            if places & !bit == 0 {
                least |= 1 << k;
            } else {
                places &= !bit;
            }
        }
        (least, places)
    }
}
