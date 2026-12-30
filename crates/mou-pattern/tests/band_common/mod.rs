//! A garment made by hand round half a body, for the tests of the band:
//! panels from the centre front to the centre back, each a trapezoid with a
//! dart in its waist or not, sewn side to side.

#![allow(dead_code)]

use glam::DVec2;
use mou_pattern::flatten::FlatPiece;
use mou_pattern::outline::{CentreKind, OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, RimArc, RimKind};
use mou_pattern::rings::{RingPiece, Rings, rings};
use mou_pattern::seams::{SeamInput, SeamTable, seams};
use mou_pattern::sheet::CentreSide;

/// Height of the panels, mm.
pub const TALL_MM: f64 = 400.0;
/// Depth of the darts, mm.
pub const DART_MM: f64 = 100.0;

/// A panel, seen from outside.
#[derive(Debug, Clone, Copy)]
pub struct Panel {
    /// Printed width of the waist, the mouth of the dart apart, mm.
    pub waist: f64,
    /// How much wider the hem is, the mouth of the dart included, mm.
    pub flare: f64,
    /// Width of the mouth of a dart in the middle of the waist, mm; 0 for
    /// none.
    pub dart: f64,
    /// What the waist is gathered by.
    pub gather: f64,
}

/// The panels, from the front to the back, and what the centres are.
#[derive(Debug, Clone)]
pub struct Skirt {
    pub panels: Vec<Panel>,
    pub front: CentreKind,
    pub back: CentreKind,
}

/// The skirt as the band reads it.
pub struct Cut {
    pub table: SeamTable,
    pub outlines: Vec<PatternPiece>,
    pub centres: Vec<Vec<Option<CentreKind>>>,
    pub sides: Vec<Vec<Option<CentreSide>>>,
    pub gathers: Vec<Vec<f64>>,
    pub copies: Vec<bool>,
    pub rings: Rings,
}

fn small(n: usize) -> u32 {
    u32::try_from(n).expect("a small number")
}

impl Panel {
    /// Edge 0 is the hem, 1 the right side, 2 the waist, or its right half,
    /// followed by the two legs of the dart and the left half; the last the
    /// left side. Seen from outside, y up, anticlockwise.
    fn corners(&self) -> Vec<DVec2> {
        let v = DVec2::new;
        let top = self.waist + self.dart;
        let half = 0.5 * top;
        let hem = half + 0.5 * self.flare;
        let mut corners = vec![v(-hem, 0.0), v(hem, 0.0), v(half, TALL_MM)];
        if self.dart > 0.0 {
            let mouth = 0.5 * self.dart;
            corners.extend([
                v(mouth, TALL_MM),
                v(0.0, TALL_MM - DART_MM),
                v(-mouth, TALL_MM),
            ]);
        }
        corners.push(v(-half, TALL_MM));
        corners
    }

    /// The edges of the waist, from right to left.
    pub fn waist_edges(&self) -> &'static [u32] {
        if self.dart > 0.0 { &[2, 5] } else { &[2] }
    }
}

impl Skirt {
    pub fn cut(&self) -> Cut {
        let n = self.panels.len();
        let (mut meshes, mut outlines) = (Vec::new(), Vec::new());
        let (mut centres, mut sides, mut gathers) = (Vec::new(), Vec::new(), Vec::new());
        let mut copies = Vec::new();
        for (i, panel) in self.panels.iter().enumerate() {
            let corners = panel.corners();
            let count = corners.len();
            let last = count - 1;
            let mut mesh = PieceMesh::new();
            mesh.rim = (0..small(count)).collect();
            mesh.source = (0..small(count)).collect();
            let mut centre = vec![None; count];
            let mut side = vec![None; count];
            let mut gather = vec![1.0; count];
            if i == 0 {
                centre[last] = Some(self.front);
                side[last] = Some(CentreSide::Front);
            }
            if i + 1 == n {
                centre[1] = Some(self.back);
                side[1] = Some(CentreSide::Back);
            }
            for &e in panel.waist_edges() {
                gather[e as usize] = panel.gather;
            }
            for e in 0..count {
                // The line between panel i - 1 and i is arc i.
                let (arc, reversed, kind) = if e == last && i > 0 {
                    let region = small(i - 1);
                    (small(i), true, RimKind::Seam { region })
                } else if e == 1 && i + 1 < n {
                    let region = small(i + 1);
                    (small(i + 1), false, RimKind::Seam { region })
                } else if panel.dart > 0.0 && (e == 3 || e == 4) {
                    (small(500 + i), e == 4, RimKind::Dart)
                } else {
                    let region = 99;
                    (small(1000 + 10 * i + e), false, RimKind::Seam { region })
                };
                mesh.rim_arcs.push(RimArc {
                    arc,
                    curve: arc,
                    reversed,
                    rim: small(e)..small(e + 1),
                    kind,
                    sharers: 0..0,
                });
            }
            if panel.dart > 0.0 {
                // The two sides of the mouth are one point of the body.
                mesh.source[5] = mesh.source[3];
            }
            let flat = FlatPiece {
                uv: corners,
                ..FlatPiece::default()
            };
            let mut printed = PatternPiece::new();
            outline(&mesh, &flat, &mut OutlineWorkspace::new(), &mut printed);
            assert_eq!(printed.edges.len(), count, "an outline");
            copies.push(!centre.contains(&Some(CentreKind::Fold)));
            meshes.push(mesh);
            outlines.push(printed);
            centres.push(centre);
            sides.push(side);
            gathers.push(gather);
        }
        let inputs: Vec<SeamInput<'_>> = (0..n)
            .map(|i| SeamInput {
                id: small(i),
                region: small(i),
                mesh: &meshes[i],
                outline: &outlines[i],
                base: &outlines[i],
                centre: &centres[i],
                fullness: &[],
            })
            .collect();
        let mut table = SeamTable::new();
        seams(&inputs, &mut table);
        let mut cut = Cut {
            table,
            outlines,
            centres,
            sides,
            gathers,
            copies,
            rings: Rings::new(),
        };
        let mut found = Rings::new();
        rings(&cut.table, &cut.pieces(), &mut found);
        cut.rings = found;
        cut
    }
}

impl Cut {
    pub fn pieces(&self) -> Vec<RingPiece<'_>> {
        (0..self.outlines.len())
            .map(|i| RingPiece {
                outline: &self.outlines[i],
                centre: &self.centres[i],
                gather: &self.gathers[i],
                copy: self.copies[i],
            })
            .collect()
    }

    pub fn sides(&self) -> Vec<&[Option<CentreSide>]> {
        self.sides.iter().map(Vec::as_slice).collect()
    }

    /// The ring that passes edge `edge` of the first panel.
    pub fn ring_of(&self, edge: u32) -> usize {
        (0..self.rings.rings.len())
            .find(|&r| {
                let edges = self.rings.edges_of(r);
                edges.iter().any(|e| e.piece == 0 && e.edge == edge)
            })
            .expect("a ring")
    }
}
