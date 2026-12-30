//! Fronts of trousers for the tests of the fly: made by hand, and those of
//! the reference trousers at the nine sizes.
//!
//! `tests/data/fly/pantaloni.txt` holds the seam line of the front of
//! `tests/golden/pantaloni` as the engine has it once settled, written once by
//! a throwaway test of `mou-core` (this crate cannot open a document). For
//! each size: `size <n>`, then for every edge `<edge|dart> <points>` and its
//! points, both ends included. Edge 0 is the centre front, from the waist
//! down. It is geometry, not expectations.

#![allow(dead_code)]

use glam::DVec2;
use mou_pattern::outline::{PatternEdge, PatternPiece};
use mou_pattern::piece::{NO_ARC, RimKind};

const TROUSERS: &str = include_str!("../data/fly/pantaloni.txt");

/// The front of the reference trousers at each size; edge 0 is its centre,
/// from the waist down.
pub fn trousers() -> Vec<(u32, PatternPiece)> {
    let mut out = Vec::new();
    for block in TROUSERS.split("size ").skip(1) {
        let mut lines = block.lines();
        let size = lines.next().expect("a size").parse().expect("a size");
        let mut edges = Vec::new();
        while let Some(head) = lines.next() {
            let (kind, count) = head.split_once(' ').expect("an edge");
            let count: usize = count.parse().expect("a count");
            let point = |line: &str| {
                let (x, y) = line.split_once(' ').expect("a point");
                DVec2::new(x.parse().expect("x"), y.parse().expect("y"))
            };
            let line = lines.by_ref().take(count).map(point).collect();
            edges.push((kind == "dart", line));
        }
        out.push((size, piece(&edges)));
    }
    out
}

/// The piece whose edges, one after the other, are `edges`: whether each is a
/// lip of a dart, and its points, both ends included.
pub fn piece(edges: &[(bool, Vec<DVec2>)]) -> PatternPiece {
    let mut out = PatternPiece::new();
    out.points.push(edges[0].1[0]);
    for (dart, line) in edges {
        let first = out.points.len() - 1;
        out.points.extend_from_slice(&line[1..]);
        out.edges.push(PatternEdge {
            arc: NO_ARC,
            curve: u32::MAX,
            kind: if *dart { RimKind::Dart } else { RimKind::Free },
            line: small(first)..small(out.points.len()),
            len_mm: line.windows(2).map(|w| w[0].distance(w[1])).sum(),
        });
    }
    assert_eq!(out.points.first(), out.points.last());
    out.rim_at = (0..small(out.points.len())).collect();
    let (mut min, mut max) = (out.points[0], out.points[0]);
    for p in &out.points {
        min = min.min(*p);
        max = max.max(*p);
    }
    out.bbox = [min, max];
    out
}

/// The mirror image of `of` as a piece: again the right way round, so its
/// edges are in the opposite order. Edge `k` becomes edge `n - 1 - k`.
pub fn mirrored(of: &PatternPiece) -> PatternPiece {
    let edges: Vec<_> = (0..of.edges.len())
        .rev()
        .map(|k| {
            let line = of.edge_points(k).iter().rev();
            let dart = matches!(of.edges[k].kind, RimKind::Dart);
            (dart, line.map(|p| DVec2::new(-p.x, p.y)).collect())
        })
        .collect();
    piece(&edges)
}

/// A front made by hand, that of the left of the wearer: right side up its
/// centre is on its left and runs down.
#[derive(Debug, Clone, Copy)]
pub struct Front {
    /// How long the centre is before it turns under the body, mm.
    pub straight: f64,
    /// Its curvature there, 1/mm: positive bends into the front.
    pub bend: f64,
    /// A point of the centre every so much, mm.
    pub step: f64,
    /// How much the waist rises from the centre to the side, as a slope.
    pub rise: f64,
    /// How much the piece leans on the table, radians.
    pub lean: f64,
}

impl Default for Front {
    fn default() -> Self {
        Self {
            straight: 220.0,
            bend: 0.0,
            step: 11.0,
            rise: 0.1,
            lean: 0.0,
        }
    }
}

impl Front {
    /// The piece; edge 0 is the centre, from the waist down, and the last is
    /// the waist, from the side to the centre.
    pub fn piece(&self) -> PatternPiece {
        let mut centre = vec![DVec2::ZERO];
        // The heading turns by `bend` each mm, then away from the front at the
        // radius of a crotch; y is down and the front is at +x.
        let (mut at, mut heading, mut run) = (DVec2::ZERO, -0.5 * self.bend * 160.0, 0.0);
        let total = self.straight + 90.0;
        while run < total {
            let step = self.step.min(total - run);
            let turn = if run < self.straight {
                self.bend
            } else {
                -1.0 / 70.0
            };
            heading += 0.5 * step * turn;
            at += DVec2::new(heading.sin(), heading.cos()) * step;
            heading += 0.5 * step * turn;
            run += step;
            centre.push(at);
        }
        let hem = [
            at + DVec2::new(60.0, 600.0),
            DVec2::new(260.0, at.y + 600.0),
        ];
        let mut waist = Vec::new();
        for k in (0..=12).rev() {
            let x = 20.0 * f64::from(k);
            // Level at the centre, the more risen the farther.
            waist.push(DVec2::new(x, -self.rise * x * (0.5 + x / 480.0)));
        }
        let mut edges = vec![
            centre,
            vec![at, hem[0]],
            vec![hem[0], hem[1]],
            vec![hem[1], waist[0]],
            waist,
        ];
        let (sin, cos) = self.lean.sin_cos();
        for p in edges.iter_mut().flatten() {
            *p = DVec2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
        }
        piece(&edges.into_iter().map(|e| (false, e)).collect::<Vec<_>>())
    }
}

fn small(n: usize) -> u32 {
    u32::try_from(n).expect("a few points")
}
