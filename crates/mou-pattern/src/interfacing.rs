//! The interfacing to buy: one length for all the pieces that are cut in it, the facings, the
//! collar, the cuffs and the waistbands. The cover of the print and the table say the same.

use glam::DVec2;

use crate::allowance::CutLine;
use crate::sheet::mirror_across;

/// The width interfacing is sold in, and the room between two pieces on it, mm.
pub const INTERFACING_WIDE_MM: f64 = 900.0;
const INTERFACING_GAP_MM: f64 = 10.0;

/// A piece as it is cut in interfacing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interfaced {
    /// Its box, opened out if it is cut on the fold, mm: across the interfacing and along it.
    pub size: DVec2,
    /// How many.
    pub count: u32,
}

impl Interfaced {
    /// `count` pieces with this cutting line. `either_way`: they may lie across the interfacing, as
    /// a waistband may, and do if they fit.
    pub fn new(cut: &CutLine, count: u32, either_way: bool) -> Self {
        let start = [DVec2::INFINITY, DVec2::NEG_INFINITY];
        let [low, high] = cut.points.iter().fold(start, |[low, high], &p| {
            let q = cut.fold.map_or(p, |fold| mirror_across(fold, p));
            [low.min(p).min(q), high.max(p).max(q)]
        });
        let mut size = high - low;
        let long = size.max_element();
        if either_way && long <= INTERFACING_WIDE_MM {
            size = DVec2::new(long, size.min_element());
        }
        Self { size, count }
    }
}

/// The length of interfacing that `parts` take, side by side across it in rows, the longest first,
/// mm; 0 without any. `boxes`: a buffer.
pub fn interfacing_mm(parts: impl IntoIterator<Item = Interfaced>, boxes: &mut Vec<DVec2>) -> f64 {
    boxes.clear();
    let finite = parts.into_iter().filter(|p| p.size.is_finite());
    boxes.extend(finite.flat_map(|p| (0..p.count).map(move |_| p.size)));
    // Not a stable sort: that would allocate.
    boxes.sort_unstable_by(|a, b| b.y.total_cmp(&a.y).then(b.x.total_cmp(&a.x)));
    let (mut long, mut x, mut row) = (0.0, 0.0, 0.0);
    for size in &*boxes {
        if x > 0.0 && x + size.x > INTERFACING_WIDE_MM {
            long += row + INTERFACING_GAP_MM;
            (x, row) = (0.0, 0.0);
        }
        x += size.x + INTERFACING_GAP_MM;
        row = f64::max(row, size.y);
    }
    long + row
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(w: f64, h: f64, fold: bool) -> CutLine {
        let points = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h), (0.0, 0.0)];
        CutLine {
            points: points.map(DVec2::from).to_vec(),
            fold: fold.then_some([DVec2::ZERO, DVec2::new(0.0, h)]),
            ..CutLine::default()
        }
    }

    #[test]
    fn a_piece_on_the_fold_is_counted_opened_out() {
        let part = Interfaced::new(&cut(200.0, 80.0, true), 1, false);
        assert_eq!(part.size, DVec2::new(400.0, 80.0));
    }

    #[test]
    fn a_band_lies_across_if_it_fits() {
        let size = |long| Interfaced::new(&cut(100.0, long, false), 1, true).size;
        assert_eq!(size(780.0), DVec2::new(780.0, 100.0));
        assert_eq!(size(1000.0), DVec2::new(100.0, 1000.0));
    }

    #[test]
    fn the_pieces_go_in_rows() {
        let part = |w, h, count| Interfaced::new(&cut(w, h, false), count, false);
        let mut boxes = Vec::new();
        assert_eq!(interfacing_mm([], &mut boxes), 0.0);
        // Two of 100 and one of 600 side by side, then the one that no longer fits.
        let parts = [
            part(600.0, 200.0, 1),
            part(100.0, 500.0, 2),
            part(300.0, 150.0, 1),
        ];
        assert_eq!(interfacing_mm(parts, &mut boxes), 500.0 + 10.0 + 150.0);
    }
}
