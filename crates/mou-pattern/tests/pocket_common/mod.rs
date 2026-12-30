//! A piece made by hand for the tests of the pocket bag: one edge is a seam
//! that bends as an arc, the rest is far away.

#![allow(dead_code)]

use glam::DVec2;
use mou_pattern::outline::{PatternEdge, PatternPiece};
use mou_pattern::piece::{NO_ARC, RimKind};

/// A seam and the piece on one side of it.
#[derive(Debug, Clone, Copy)]
pub struct Seam {
    /// Length of the seam, mm.
    pub len: f64,
    /// Its curvature, 1/mm: positive bends towards the piece.
    pub bend: f64,
    /// A point of the outline every so much, mm.
    pub step: f64,
    /// Whether the edge starts at the top of the seam.
    pub top_first: bool,
    /// How much the piece is turned on the table, radians.
    pub tilt: f64,
}

impl Seam {
    /// The point of the seam `mm` from its top, before the piece is turned:
    /// the seam leaves the origin downwards (y is down) and its heading
    /// turns by `bend` each mm, towards +x, where the piece is.
    fn at(&self, mm: f64) -> DVec2 {
        if self.bend.abs() < 1e-9 {
            return DVec2::new(0.0, mm);
        }
        let turn = self.bend * mm;
        DVec2::new((1.0 - turn.cos()) / self.bend, turn.sin() / self.bend)
    }

    /// The piece: edge 0 is the seam, the piece is on its left as the
    /// outline runs, counter-clockwise on the table.
    pub fn piece(&self) -> PatternPiece {
        // Walking down with the piece on +x is the right way round where y
        // is down. Half a turn more and the same edge runs up.
        let turn = self.tilt
            + if self.top_first {
                0.0
            } else {
                std::f64::consts::PI
            };
        let (sin, cos) = turn.sin_cos();
        let turned = |p: DVec2| DVec2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
        let count = (self.len / self.step).ceil().max(1.0);
        let mut points = Vec::new();
        let mut k = 0.0;
        while k <= count {
            points.push(turned(self.at(self.len * k / count)));
            k += 1.0;
        }
        let seam = points.len();
        let end = self.at(self.len);
        points.push(turned(DVec2::new(1000.0, end.y + 100.0)));
        points.push(turned(DVec2::new(1000.0, -100.0)));
        points.push(points[0]);
        let mut piece = PatternPiece::new();
        let last = points.len() - 1;
        for (from, to) in [
            (0, seam - 1),
            (seam - 1, seam),
            (seam, seam + 1),
            (seam + 1, last),
        ] {
            let line = &points[from..=to];
            piece.edges.push(PatternEdge {
                arc: NO_ARC,
                curve: u32::MAX,
                kind: RimKind::Free,
                line: small(from)..small(to + 1),
                len_mm: line.windows(2).map(|w| w[0].distance(w[1])).sum(),
            });
        }
        piece.rim_at = (0..=small(last)).collect();
        let (mut min, mut max) = (points[0], points[0]);
        for p in &points {
            min = min.min(*p);
            max = max.max(*p);
        }
        piece.bbox = [min, max];
        piece.points = points;
        piece
    }
}

fn small(n: usize) -> u32 {
    u32::try_from(n).expect("a few points")
}
