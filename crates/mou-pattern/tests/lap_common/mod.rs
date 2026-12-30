//! A front made by hand for the tests of the lap: edge 0 is its centre,
//! straight, and the neckline and the hem reach it as those of a garment do.

#![allow(dead_code)]

use glam::DVec2;
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, CutLine, Sewing, cut_line_with};
use mou_pattern::outline::{PatternEdge, PatternPiece};
use mou_pattern::piece::{NO_ARC, RimKind};

/// How the neckline is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neck {
    /// A quarter of an ellipse: it reaches the centre square.
    Round,
    /// A straight line from the shoulder to the centre.
    Vee,
    /// Down from the shoulder, then across to the centre.
    Square,
}

/// A front: the centre on the left, walked down the table before the piece
/// is turned.
#[derive(Debug, Clone, Copy)]
pub struct Front {
    /// From the centre to the side, mm.
    pub width: f64,
    /// From the shoulder line to the hem at the centre, mm.
    pub height: f64,
    /// Width and depth of the neckline, mm.
    pub neck: [f64; 2],
    /// Its shape.
    pub shape: Neck,
    /// How much lower the hem is at the side than at the centre, mm.
    pub drop: f64,
    /// How much the piece is turned on the table, radians.
    pub turn: f64,
}

impl Front {
    /// The edges: centre, hem, side, shoulder, neckline.
    pub fn piece(&self) -> PatternPiece {
        let [neck_w, neck_d] = self.neck;
        let (w, h) = (self.width, self.height);
        let mut lines: Vec<Vec<DVec2>> = vec![
            vec![
                DVec2::new(0.0, neck_d),
                DVec2::new(0.0, 0.4 * neck_d + 0.6 * h),
                DVec2::new(0.0, h),
            ],
            vec![
                DVec2::new(0.0, h),
                DVec2::new(0.5 * w, h + 0.35 * self.drop),
                DVec2::new(w, h + self.drop),
            ],
            vec![DVec2::new(w, h + self.drop), DVec2::new(w, 80.0)],
            vec![DVec2::new(w, 80.0), DVec2::new(neck_w, 0.0)],
        ];
        let mut neck = vec![DVec2::new(neck_w, 0.0)];
        match self.shape {
            Neck::Round => {
                for k in 1..12 {
                    let (sin, cos) = (f64::from(k) * std::f64::consts::FRAC_PI_2 / 12.0).sin_cos();
                    neck.push(DVec2::new(neck_w * cos, neck_d * sin));
                }
            }
            Neck::Vee => {}
            Neck::Square => neck.push(DVec2::new(neck_w, neck_d)),
        }
        neck.push(DVec2::new(0.0, neck_d));
        lines.push(neck);

        let (sin, cos) = self.turn.sin_cos();
        let turned = |p: DVec2| DVec2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos);
        let mut piece = PatternPiece::new();
        piece.points.push(turned(lines[0][0]));
        for line in &lines {
            let from = piece.points.len() - 1;
            piece.points.extend(line[1..].iter().map(|p| turned(*p)));
            let to = piece.points.len() - 1;
            piece.edges.push(PatternEdge {
                arc: NO_ARC,
                curve: u32::MAX,
                kind: RimKind::Free,
                line: small(from)..small(to + 1),
                len_mm: piece.points[from..=to]
                    .windows(2)
                    .map(|w| w[0].distance(w[1]))
                    .sum(),
            });
        }
        let last = piece.points.len() - 1;
        piece.points[last] = piece.points[0];
        piece.rim_at = (0..=small(last)).collect();
        let (mut min, mut max) = (piece.points[0], piece.points[0]);
        for p in &piece.points {
            min = min.min(*p);
            max = max.max(*p);
        }
        piece.bbox = [min, max];
        piece
    }

    /// A point of the front before it is turned, on the table.
    fn turned(&self, p: DVec2) -> DVec2 {
        let (sin, cos) = self.turn.sin_cos();
        DVec2::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos)
    }

    /// A piece of four edges from its four lines, each starting where the
    /// one before ends, the last ending where the first starts.
    fn part(&self, lines: &[Vec<DVec2>]) -> PatternPiece {
        let mut piece = PatternPiece::new();
        piece.points.push(self.turned(lines[0][0]));
        for line in lines {
            let from = piece.points.len() - 1;
            piece
                .points
                .extend(line[1..].iter().map(|p| self.turned(*p)));
            let to = piece.points.len() - 1;
            piece.edges.push(PatternEdge {
                arc: NO_ARC,
                curve: u32::MAX,
                kind: RimKind::Free,
                line: small(from)..small(to + 1),
                len_mm: piece.points[from..=to]
                    .windows(2)
                    .map(|w| w[0].distance(w[1]))
                    .sum(),
            });
        }
        let last = piece.points.len() - 1;
        piece.points[last] = piece.points[0];
        piece.rim_at = (0..=small(last)).collect();
        piece
    }

    /// The facing of a square neckline, `wide` mm, as [`mou_pattern::facing`]
    /// gives its parts, in the frame of the piece: edge 0 sewn along the
    /// neckline as the outline runs, from the shoulder to the centre; 1 its
    /// end at the centre; 2 its inner edge; 3 its end on the shoulder.
    pub fn neck_facing(&self, wide: f64) -> PatternPiece {
        let [neck_w, neck_d] = self.neck;
        let on_shoulder = 80.0 * wide / (self.width - neck_w);
        self.part(&[
            vec![
                DVec2::new(neck_w, 0.0),
                DVec2::new(neck_w, neck_d),
                DVec2::new(0.0, neck_d),
            ],
            vec![DVec2::new(0.0, neck_d), DVec2::new(0.0, neck_d + wide)],
            vec![
                DVec2::new(0.0, neck_d + wide),
                DVec2::new(neck_w + wide, neck_d + wide),
                DVec2::new(neck_w + wide, on_shoulder),
            ],
            vec![
                DVec2::new(neck_w + wide, on_shoulder),
                DVec2::new(neck_w, 0.0),
            ],
        ])
    }

    /// The facing of a level hem, `wide` mm: edge 0 sewn along the hem from
    /// the centre to the side; 1 its end at the side; 2 its inner edge; 3
    /// its end at the centre.
    pub fn hem_facing(&self, wide: f64) -> PatternPiece {
        let (w, h) = (self.width, self.height);
        self.part(&[
            vec![DVec2::new(0.0, h), DVec2::new(0.5 * w, h), DVec2::new(w, h)],
            vec![DVec2::new(w, h), DVec2::new(w, h - wide)],
            vec![DVec2::new(w, h - wide), DVec2::new(0.0, h - wide)],
            vec![DVec2::new(0.0, h - wide), DVec2::new(0.0, h)],
        ])
    }

    /// The cutting line of `piece`: no margin on the centre, `hem` on the
    /// hem, 10 mm elsewhere.
    pub fn cut(piece: &PatternPiece, hem: f64) -> CutLine {
        let mut cut = CutLine::new();
        let allowances = Allowances {
            widths: &[0.0, hem, 10.0, 10.0, 10.0],
            centre_x: f64::NAN,
            centre: &[],
        };
        let sewing = Sewing {
            legs: &[],
            free: &[false; 5],
        };
        let mut ws = AllowanceWorkspace::new();
        cut_line_with(piece, allowances, sewing, &mut ws, &mut cut).expect("a cutting line");
        cut
    }
}

fn small(n: usize) -> u32 {
    u32::try_from(n).expect("a few points")
}
