//! The reference garments as fixtures (M5-T11), and the checks of a layout on the fabric.
//!
//! `tests/data/fabric/<garment>-<size>.txt` holds, for the golden garments of
//! `tests/golden/` (gonna, abito, corpetto con manica, gonna a ruota) at 38, 44 and 54,
//! what the engine has once the pattern is settled: the cutting line of every piece (with
//! its fold), whether it is a mirrored pair, the seam table (seams and runs) and whether a
//! hem is there. `mou-pattern` cannot open a document (the engine is in `mou-core`, above
//! it), so the numbers were written once by a throwaway test of `mou-core` that loads the
//! garment as `tests/golden.rs` does. They are geometry, not expectations: a golden that
//! changes leaves these as a plausible garment all the same.
//!
//! The format, one record per line, numbers as Rust prints `f64` (they read back to the
//! same bits):
//!
//! - `hem <0|1>`
//! - `piece <name> <pair 0|1> <n> <fold: x0 y0 x1 y1 | ->`, then `n` lines `x y`;
//! - `seam <label> <D|J> <piece edge reversed twin> × 2 <len0> <len1> <full0> <full1> <run>`;
//! - `run <curve> <first> <end>`.

#![allow(dead_code)]

use std::path::Path;

use glam::DVec2;
use mou_pattern::allowance::CutLine;
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::{Seam, SeamKind, SeamRun, SeamSide, SeamTable};
use mou_pattern::sheet::{
    EDGE_PAD_MM, FABRIC_MARGIN_MIN_MM, FABRIC_MARGIN_SHARE, FABRIC_SELVEDGE_MM,
    FOLD_UPRIGHT_TOL_MM, FabricLayout, FabricNeed, PIECE_GAP_MM, PrintPiece,
};

pub const GARMENTS: [&str; 4] = ["gonna", "abito", "corpetto-manica", "gonna-ruota"];
pub const SIZES: [u32; 3] = [38, 44, 54];

pub struct Garment {
    pub names: Vec<String>,
    pub pairs: Vec<bool>,
    pub cuts: Vec<CutLine>,
    pub table: SeamTable,
    pub hem: bool,
}

impl Garment {
    pub fn print_pieces<'a>(&'a self, outline: &'a PatternPiece) -> Vec<PrintPiece<'a>> {
        self.cuts
            .iter()
            .zip(&self.names)
            .zip(&self.pairs)
            .map(|((cut_line, name), &mirrored_pair)| PrintPiece {
                piece: outline,
                cut_line,
                notches: &[],
                name,
                mirrored_pair,
                centre: &[],
                gather: &[],
            })
            .collect()
    }
}

fn num(word: Option<&str>) -> f64 {
    word.expect("a number").parse().expect("a number")
}

fn int(word: Option<&str>) -> u32 {
    word.expect("an integer").parse().expect("an integer")
}

fn flag(word: Option<&str>) -> bool {
    int(word) == 1
}

/// The cutting line of `points`, with its box.
pub fn cut_of(points: Vec<DVec2>, fold: Option<[DVec2; 2]>) -> CutLine {
    let mut cut = CutLine::new();
    if let Some(&first) = points.first() {
        cut.bbox = points
            .iter()
            .fold([first, first], |b, &p| [b[0].min(p), b[1].max(p)]);
    }
    cut.points = points;
    cut.fold = fold;
    cut
}

pub fn load(garment: &str, size: u32) -> Garment {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/fabric")
        .join(format!("{garment}-{size}.txt"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut out = Garment {
        names: Vec::new(),
        pairs: Vec::new(),
        cuts: Vec::new(),
        table: SeamTable::new(),
        hem: false,
    };
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let mut w = line.split_whitespace();
        match w.next() {
            Some("hem") => out.hem = flag(w.next()),
            Some("piece") => {
                out.names.push(w.next().expect("a name").to_owned());
                out.pairs.push(flag(w.next()));
                let n = int(w.next()) as usize;
                let fold = match w.next() {
                    Some("-") | None => None,
                    Some(x0) => Some([
                        DVec2::new(num(Some(x0)), num(w.next())),
                        DVec2::new(num(w.next()), num(w.next())),
                    ]),
                };
                let points = (0..n)
                    .map(|_| {
                        let mut p = lines.next().expect("a point").split_whitespace();
                        DVec2::new(num(p.next()), num(p.next()))
                    })
                    .collect();
                out.cuts.push(cut_of(points, fold));
            }
            Some("seam") => {
                let label = int(w.next());
                let kind = match w.next() {
                    Some("D") => SeamKind::Dart,
                    _ => SeamKind::Join,
                };
                let mut read_side = || SeamSide {
                    piece: int(w.next()),
                    edge: int(w.next()),
                    reversed: flag(w.next()),
                    twin: flag(w.next()),
                };
                let sides = [read_side(), read_side()];
                let len_mm = [num(w.next()), num(w.next())];
                let fullness = [num(w.next()), num(w.next())];
                let run = int(w.next());
                out.table.seams.push(Seam {
                    arc: label,
                    curve: 0,
                    kind,
                    sides,
                    label,
                    len_mm,
                    fullness,
                    run,
                });
            }
            Some("run") => {
                let curve = int(w.next());
                let seams = int(w.next())..int(w.next());
                out.table.runs.push(SeamRun {
                    curve,
                    seams,
                    len_mm: [0.0; 2],
                    sewn_mm: [0.0; 2],
                });
            }
            _ => {}
        }
    }
    out
}

/// The invariants of a layout on fabric `width_mm` wide, for pieces whose cutting lines are
/// `cuts`: every copy inside the width and the length, every point of every cutting line in
/// the box of its copy, the boxes [`PIECE_GAP_MM`] apart across or below one another, the
/// folded stretch on half the width, a piece on the fold with its fold at `x = 0`.
pub fn check(what: &str, cuts: &[CutLine], width_mm: f64, need: &FabricNeed, out: &FabricLayout) {
    let half = width_mm / 2.0;
    assert_eq!(out.placed.len(), out.boxes.len(), "{what}");
    assert!(need.folded_mm <= need.length_mm, "{what}");
    // The margin: a share of what is laid, at least the least one.
    if need.length_mm > 0.0 {
        let laid = need.length_mm - need.margin_mm;
        let margin = (FABRIC_MARGIN_SHARE * laid).max(FABRIC_MARGIN_MIN_MM);
        assert!((need.margin_mm - margin).abs() <= 1e-9, "{what}: {need:?}");
    }
    for (k, (place, b)) in out.placed.iter().zip(&out.boxes).enumerate() {
        let across = if place.folded { half } else { width_mm };
        let (top, bottom) = if place.folded {
            (0.0, need.folded_mm)
        } else {
            (need.folded_mm, need.length_mm)
        };
        // From the fold an edge pad (nothing on the fold), from a selvedge more.
        let pad = match (place.folded, place.on_fold) {
            (true, true) => 0.0,
            (true, false) => EDGE_PAD_MM,
            (false, _) => FABRIC_SELVEDGE_MM,
        };
        assert!(
            b[0].x >= pad - 1e-9 && b[1].x <= across - FABRIC_SELVEDGE_MM + 1e-9,
            "{what}: copy {k} across the width: {b:?}"
        );
        assert!(
            b[0].y >= top + EDGE_PAD_MM - 1e-9 && b[1].y <= bottom - EDGE_PAD_MM + 1e-9,
            "{what}: copy {k} beyond its stretch: {b:?}"
        );
        let cut = &cuts[place.piece as usize];
        let inside = |p: DVec2| p.cmpge(b[0] - 1e-9).all() && p.cmple(b[1] + 1e-9).all();
        for &p in &cut.points {
            assert!(
                inside(place.apply(p)),
                "{what}: copy {k}, a point out of its box"
            );
        }
        if place.on_fold {
            let fold = cut.fold.expect("a fold");
            if place.folded {
                for end in fold {
                    assert!(
                        place.apply(end).x.abs() <= FOLD_UPRIGHT_TOL_MM + 1e-9,
                        "{what}: copy {k}, the fold is not on the fold of the fabric"
                    );
                }
            } else {
                // Opened: the other half is in the box too.
                let (a, d) = (fold[0], fold[1] - fold[0]);
                for &p in &cut.points {
                    let v = p - a;
                    let q = a + 2.0 * d * (v.dot(d) / d.length_squared()) - v;
                    assert!(inside(place.apply(q)), "{what}: copy {k}, the opened half");
                }
            }
        }
        for (j, c) in out.boxes[..k].iter().enumerate() {
            let apart = b[0].x >= c[1].x + PIECE_GAP_MM - 1e-9
                || c[0].x >= b[1].x + PIECE_GAP_MM - 1e-9
                || b[0].y >= c[1].y + PIECE_GAP_MM - 1e-9
                || c[0].y >= b[1].y + PIECE_GAP_MM - 1e-9
                || out.placed[j].folded != place.folded;
            assert!(apart, "{what}: copies {j} and {k} overlap: {c:?} {b:?}");
        }
    }
}
