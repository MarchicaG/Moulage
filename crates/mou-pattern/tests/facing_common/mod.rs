//! A garment made by hand round half a body, for the tests of the facing:
//! panels from the centre front to the centre back, sewn side to side, each
//! with a curved top edge that darts may open. The top is the border that
//! gets the facing; the bottom is another free border, so a side is a
//! shoulder between two of them.

#![allow(dead_code)]

use glam::DVec2;
use mou_pattern::flatten::FlatPiece;
use mou_pattern::outline::{CentreKind, OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{PieceMesh, RimArc, RimKind};
use mou_pattern::rings::{RingPiece, Rings, rings};
use mou_pattern::seams::{SeamInput, SeamTable, seams};

/// The step the top edge is drawn at, mm.
const STEP_MM: f64 = 8.0;

/// A dart in the top edge.
#[derive(Debug, Clone, Copy)]
pub struct Dart {
    /// Where its middle is, from the middle of the panel, over half the
    /// width of the panel: between -1 and 1.
    pub at: f64,
    /// Width of its mouth, mm.
    pub mouth: f64,
    /// From the mouth to the tip, mm.
    pub depth: f64,
}

/// A panel, seen from outside.
#[derive(Debug, Clone)]
pub struct Panel {
    /// Half the width of the top, mm.
    pub half: f64,
    /// Height of the sides, mm.
    pub tall: f64,
    /// How much higher the middle of the top is than its ends, mm: negative
    /// for a top that is scooped out, as a neckline.
    pub bump: f64,
    /// The darts, from right to left as seen from outside, apart.
    pub darts: Vec<Dart>,
    /// What the top is gathered by.
    pub gather: f64,
}

impl Panel {
    pub fn plain(half: f64, tall: f64, bump: f64) -> Self {
        Self {
            half,
            tall,
            bump,
            darts: Vec::new(),
            gather: 1.0,
        }
    }

    fn top(&self, x: f64) -> DVec2 {
        let t = x / self.half;
        DVec2::new(x, self.tall + self.bump * (1.0 - t * t))
    }

    /// The rim, anticlockwise with y up, and per edge the rim vertex it
    /// starts at and whether it is a leg of a dart.
    fn rim(&self) -> (Vec<DVec2>, Vec<(usize, bool)>) {
        let mut points = vec![DVec2::new(-self.half, 0.0), DVec2::new(self.half, 0.0)];
        let mut edges = vec![(0, false), (1, false)];
        let mut from = self.half;
        let run = |points: &mut Vec<DVec2>, from: f64, to: f64| {
            let steps = ((from - to) / STEP_MM).ceil().max(1.0);
            let mut k = 0.0;
            while k < steps {
                points.push(self.top(from + (to - from) * k / steps));
                k += 1.0;
            }
        };
        for dart in &self.darts {
            let (right, left) = (
                dart.at * self.half + 0.5 * dart.mouth,
                dart.at * self.half - 0.5 * dart.mouth,
            );
            edges.push((points.len(), false));
            run(&mut points, from, right);
            // The tip on the bisector of the mouth: two legs of one length.
            let (r, l) = (self.top(right), self.top(left));
            let along = (l - r).normalize();
            let down = DVec2::new(along.y, -along.x);
            edges.push((points.len(), true));
            points.push(r);
            edges.push((points.len(), true));
            points.push(r.midpoint(l) + dart.depth * down);
            from = left;
        }
        edges.push((points.len(), false));
        run(&mut points, from, -self.half);
        edges.push((points.len(), false));
        points.push(self.top(-self.half));
        (points, edges)
    }
}

/// The panels, from the front to the back, and what the centres are.
#[derive(Debug, Clone)]
pub struct Garment {
    pub panels: Vec<Panel>,
    pub front: CentreKind,
    pub back: CentreKind,
    /// Whether the pieces that are not on the fold are cut twice.
    pub copies: bool,
}

/// The garment as the facing reads it.
pub struct Cut {
    pub table: SeamTable,
    pub outlines: Vec<PatternPiece>,
    pub centres: Vec<Vec<Option<CentreKind>>>,
    pub gathers: Vec<Vec<f64>>,
    pub copies: Vec<bool>,
    /// Per panel, the edges of its top, from right to left.
    pub tops: Vec<Vec<u32>>,
    pub rings: Rings,
}

fn small(n: usize) -> u32 {
    u32::try_from(n).expect("a small number")
}

impl Garment {
    pub fn cut(&self) -> Cut {
        let n = self.panels.len();
        let (mut meshes, mut outlines) = (Vec::new(), Vec::new());
        let (mut centres, mut gathers) = (Vec::new(), Vec::new());
        let (mut copies, mut tops) = (Vec::new(), Vec::new());
        for (i, panel) in self.panels.iter().enumerate() {
            let (points, edges) = panel.rim();
            let (count, sides) = (points.len(), edges.len());
            let last = sides - 1;
            let mut mesh = PieceMesh::new();
            mesh.rim = (0..small(count)).collect();
            mesh.source = (0..small(count)).collect();
            let mut centre = vec![None; sides];
            let mut gather = vec![1.0; sides];
            let mut top = Vec::new();
            if i == 0 {
                centre[last] = Some(self.front);
            }
            if i + 1 == n {
                centre[1] = Some(self.back);
            }
            let mut darts = 0;
            for e in 0..sides {
                let (start, leg) = edges[e];
                let end = edges.get(e + 1).map_or(count, |next| next.0);
                let second = leg && edges[e - 1].1 && darts % 2 == 1;
                let (arc, reversed, kind) = if e == last && i > 0 {
                    let region = small(i - 1);
                    (small(i), true, RimKind::Seam { region })
                } else if e == 1 && i + 1 < n {
                    let region = small(i + 1);
                    (small(i + 1), false, RimKind::Seam { region })
                } else if leg {
                    (small(500 + 10 * i + darts / 2), second, RimKind::Dart)
                } else {
                    let region = 99;
                    (small(1000 + 100 * i + e), false, RimKind::Seam { region })
                };
                if leg {
                    darts += 1;
                    if second {
                        // The two sides of the mouth are one point of the body.
                        mesh.source[end % count] = mesh.source[edges[e - 1].0];
                    }
                } else if e >= 2 && e != last {
                    gather[e] = panel.gather;
                    top.push(small(e));
                }
                mesh.rim_arcs.push(RimArc {
                    arc,
                    curve: arc,
                    reversed,
                    rim: small(start)..small(end),
                    kind,
                    sharers: 0..0,
                });
            }
            let flat = FlatPiece {
                uv: points,
                ..FlatPiece::default()
            };
            let mut printed = PatternPiece::new();
            outline(&mesh, &flat, &mut OutlineWorkspace::new(), &mut printed);
            assert_eq!(printed.edges.len(), sides, "an outline");
            copies.push(self.copies && !centre.contains(&Some(CentreKind::Fold)));
            meshes.push(mesh);
            outlines.push(printed);
            centres.push(centre);
            gathers.push(gather);
            tops.push(top);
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
            gathers,
            copies,
            tops,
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

    /// The ring, or the open chain, that passes the top of the first panel.
    pub fn top_ring(&self) -> usize {
        let edge = self.tops[0][0];
        (0..self.rings.rings.len())
            .find(|&r| {
                let edges = self.rings.edges_of(r);
                edges.iter().any(|e| e.piece == 0 && e.edge == edge)
            })
            .expect("a ring")
    }
}
