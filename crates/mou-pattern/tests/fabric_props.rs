//! The fabric to buy (M5-T11) on random sets of rectangles: some cut once, some as a
//! mirrored pair, some on the fold (fold on their left or right edge, or not along the
//! grain), from narrow to wider than the fabric.
//!
//! The invariants: the layout of `fabric_common::check` (inside the width, no copy on
//! another, the fold on the fold); every piece as many times as it is cut; a length never
//! below the area of fabric over the width; a piece wider than the fabric is an error that
//! names it, not a panic; the same layout from a new buffer.

mod fabric_common;

use fabric_common::{check, cut_of};
use glam::DVec2;
use mou_pattern::allowance::CutLine;
use mou_pattern::outline::PatternPiece;
use mou_pattern::sheet::{
    EDGE_PAD_MM, FABRIC_SELVEDGE_MM, FABRIC_WIDTH_MM, FabricError, FabricLayout, PrintPiece, Turn,
    fabric_need, fabric_need_either_way, fabric_steps, fits_across,
};
use proptest::prelude::*;

/// How a rectangle is cut.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cut {
    Once,
    Pair,
    /// On the fold along its left edge, or its right one.
    FoldLeft,
    FoldRight,
    /// On the fold along its top edge: across the grain, laid opened.
    FoldTop,
}

fn rect(origin: DVec2, size: DVec2, how: Cut) -> CutLine {
    let [a, c] = [origin, origin + size];
    let (b, d) = (DVec2::new(c.x, a.y), DVec2::new(a.x, c.y));
    // Counter-clockwise on the table (y down), closed.
    let ring = vec![a, d, c, b, a];
    let fold = match how {
        Cut::FoldLeft => Some([a, d]),
        Cut::FoldRight => Some([c, b]),
        Cut::FoldTop => Some([b, a]),
        Cut::Once | Cut::Pair => None,
    };
    cut_of(ring, fold)
}

fn how() -> impl Strategy<Value = Cut> {
    prop_oneof![
        Just(Cut::Once),
        Just(Cut::Pair),
        Just(Cut::FoldLeft),
        Just(Cut::FoldRight),
        Just(Cut::FoldTop),
    ]
}

/// The width the piece takes on fabric opened in one layer.
fn open_width(cut: &CutLine, how: Cut) -> f64 {
    let s = cut.size();
    match how {
        Cut::FoldLeft | Cut::FoldRight => 2.0 * s.x,
        _ => s.x,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn a_layout_on_fabric_is_real(
        rects in prop::collection::vec(
            (-300.0..300.0_f64, -300.0..300.0_f64, 10.0..1500.0_f64, 10.0..1200.0_f64, how()),
            0..24,
        ),
        width in 300.0..2000.0_f64,
    ) {
        let cuts: Vec<CutLine> = rects
            .iter()
            .map(|&(x, y, w, h, how)| rect(DVec2::new(x, y), DVec2::new(w, h), how))
            .collect();
        let outline = PatternPiece::new();
        let pieces: Vec<PrintPiece<'_>> = cuts
            .iter()
            .zip(&rects)
            .map(|(cut_line, r)| PrintPiece {
                piece: &outline,
                cut_line,
                notches: &[],
                name: "r",
                mirrored_pair: r.4 == Cut::Pair,
                centre: &[],
                gather: &[],
            })
            .collect();
        let mut out = FabricLayout::new();
        let result = fabric_need(&pieces, width, &mut out);
        // The first piece wider than the fabric even opened, if any.
        let too_wide = rects
            .iter()
            .zip(&cuts)
            .position(|(r, c)| open_width(c, r.4) + 2.0 * FABRIC_SELVEDGE_MM > width);
        let need = match (result, too_wide) {
            (Err(FabricError::TooWide(i)), Some(_)) => {
                let r = rects[i as usize];
                prop_assert!(open_width(&cuts[i as usize], r.4) + 2.0 * FABRIC_SELVEDGE_MM > width);
                return Ok(());
            }
            (Ok(need), None) => need,
            (other, _) => {
                prop_assert!(false, "{other:?}, too wide: {too_wide:?}");
                unreachable!()
            }
        };
        check("random", &cuts, width, &need, &out);
        let half = width / 2.0;
        let mut fabric = 0.0;
        for (i, (r, cut)) in rects.iter().zip(&cuts).enumerate() {
            let s = cut.size();
            let laid: Vec<_> = out.placed.iter().filter(|p| p.piece as usize == i).collect();
            let fits_folded = match r.4 {
                Cut::FoldLeft | Cut::FoldRight => s.x + FABRIC_SELVEDGE_MM <= half,
                // Folded fabric would give two of a piece cut once.
                Cut::FoldTop | Cut::Once => false,
                Cut::Pair => s.x + EDGE_PAD_MM + FABRIC_SELVEDGE_MM <= half,
            };
            let copies = match (r.4, fits_folded) {
                (Cut::Pair, false) => 2,
                _ => 1,
            };
            prop_assert_eq!(laid.len(), copies, "piece {}", i);
            prop_assert!(laid.iter().all(|p| p.folded == fits_folded));
            prop_assert!(laid.iter().all(|p| p.on_fold == (cut.fold.is_some())));
            // Fabric cut: twice the paper for a pair and a piece on the fold; once for the
            // rest, which is the least a layout must hold.
            let paper = s.x * s.y;
            fabric += match r.4 {
                Cut::Once => paper,
                _ => 2.0 * paper,
            };
        }
        prop_assert!(
            need.length_mm >= fabric / width - 1e-6,
            "{} mm for {} mm² on {} mm", need.length_mm, fabric, width
        );
        let mut fresh = FabricLayout::new();
        prop_assert_eq!(fabric_need(&pieces, width, &mut fresh), Ok(need));
        prop_assert_eq!(&fresh.placed, &out.placed);
    }
}

#[test]
fn no_pieces_take_no_fabric() {
    let mut out = FabricLayout::new();
    let need = fabric_need(&[], FABRIC_WIDTH_MM, &mut out).expect("nothing to lay");
    assert_eq!(need.length_mm, 0.0);
    assert_eq!(out.placed.len(), 0);
}

#[test]
fn a_width_that_is_not_one_is_refused() {
    let cut = rect(DVec2::ZERO, DVec2::splat(100.0), Cut::Once);
    let outline = PatternPiece::new();
    let piece = PrintPiece {
        piece: &outline,
        cut_line: &cut,
        notches: &[],
        name: "r",
        mirrored_pair: false,
        centre: &[],
        gather: &[],
    };
    let mut out = FabricLayout::new();
    for width in [f64::NAN, f64::INFINITY, -1.0, 0.0, 4.0 * FABRIC_SELVEDGE_MM] {
        assert_eq!(
            fabric_need(&[piece], width, &mut out),
            Err(FabricError::BadWidth),
            "{width}"
        );
    }
    let mut bad = cut.clone();
    bad.points[2].x = f64::NAN;
    let piece = PrintPiece {
        cut_line: &bad,
        ..piece
    };
    assert_eq!(
        fabric_need(&[piece], FABRIC_WIDTH_MM, &mut out),
        Err(FabricError::NotFinite(0))
    );
}

/// A piece on the fold whose fold is on its right is laid face down, its fold on the fold
/// of the fabric; two of them start a shelf each, and a small piece goes beside the first.
#[test]
fn pieces_on_the_fold_lie_on_the_fold() {
    let cuts = [
        rect(
            DVec2::new(-400.0, 0.0),
            DVec2::new(400.0, 600.0),
            Cut::FoldRight,
        ),
        rect(DVec2::ZERO, DVec2::new(300.0, 500.0), Cut::FoldLeft),
        rect(DVec2::ZERO, DVec2::new(200.0, 300.0), Cut::Pair),
    ];
    let outline = PatternPiece::new();
    let pieces: Vec<PrintPiece<'_>> = cuts
        .iter()
        .enumerate()
        .map(|(i, cut_line)| PrintPiece {
            piece: &outline,
            cut_line,
            notches: &[],
            name: "r",
            mirrored_pair: i == 2,
            centre: &[],
            gather: &[],
        })
        .collect();
    let mut out = FabricLayout::new();
    let need = fabric_need(&pieces, FABRIC_WIDTH_MM, &mut out).expect("it fits");
    check("fold", &cuts, FABRIC_WIDTH_MM, &need, &out);
    assert!(out.placed[0].flipped && !out.placed[1].flipped);
    // 5 + 600 + 15 + 500 + 5: the pair beside the first piece; then the margin, 5 % of it
    // (56.25 mm) is less than the least, 100 mm.
    assert_eq!(need.margin_mm, 100.0);
    assert_eq!(need.length_mm, 1225.0);
    assert_eq!(need.folded_mm, need.length_mm);
}

/// Pieces as [`PrintPiece`]s, cut once.
fn once<'a>(cuts: &'a [CutLine], outline: &'a PatternPiece) -> Vec<PrintPiece<'a>> {
    cuts.iter()
        .map(|cut_line| PrintPiece {
            piece: outline,
            cut_line,
            notches: &[],
            name: "r",
            mirrored_pair: false,
            centre: &[],
            gather: &[],
        })
        .collect()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Bands (long, along the grain) after some pieces: the layout is real, never more to buy
    /// than with the bands along, across only if that is less; without bands the same.
    #[test]
    fn a_band_lies_the_way_that_takes_less(
        panels in prop::collection::vec((50.0..650.0_f64, 100.0..1200.0_f64), 0..6),
        bands in prop::collection::vec((60.0..200.0_f64, 300.0..1500.0_f64), 0..3),
        width in 1350.0..1600.0_f64,
    ) {
        let cuts: Vec<CutLine> = panels
            .iter()
            .chain(&bands)
            .map(|&(w, h)| rect(DVec2::new(-20.0, 30.0), DVec2::new(w, h), Cut::Once))
            .collect();
        let outline = PatternPiece::new();
        let pieces = once(&cuts, &outline);
        let (mut out, mut along) = (FabricLayout::new(), FabricLayout::new());
        let need = fabric_need_either_way(&pieces, bands.len(), &[], width, &mut out).expect("it fits");
        let plain = fabric_need(&pieces, width, &mut along).expect("it fits");
        check("bands", &cuts, width, &need, &out);
        prop_assert_eq!(out.placed.len(), cuts.len());
        prop_assert_eq!(need.across, out.placed.iter().any(|p| p.turn == Turn::Quarter));
        if need.across {
            prop_assert!(fabric_steps(need.length_mm) < fabric_steps(plain.length_mm));
            for p in out.placed.iter().filter(|p| p.turn == Turn::Quarter) {
                prop_assert!(p.piece as usize >= panels.len());
                prop_assert!(fits_across(&cuts[p.piece as usize], width));
            }
        } else {
            prop_assert_eq!(need, plain);
            prop_assert_eq!(&out.placed, &along.placed);
        }
        if bands.is_empty() {
            prop_assert!(!need.across);
        }
    }
}

/// Two panels as long as the band and as wide as half the fabric: along, the band takes a
/// shelf of its own; across, its height. Longer than the fabric is wide, only along.
#[test]
fn a_band_goes_across_unless_the_fabric_is_too_narrow() {
    let outline = PatternPiece::new();
    let of = |long: f64| {
        [
            rect(DVec2::ZERO, DVec2::new(650.0, 800.0), Cut::Once),
            rect(DVec2::ZERO, DVec2::new(100.0, long), Cut::Once),
        ]
    };
    let mut out = FabricLayout::new();
    let mut need = |long: f64, width: f64| {
        let cuts = of(long);
        let mut pieces = once(&cuts, &outline);
        pieces[0].mirrored_pair = true;
        fabric_need_either_way(&pieces, 1, &[], width, &mut out).expect("it fits")
    };
    let across = need(770.0, 1400.0);
    assert!(across.across && across.open_only_across, "{across:?}");
    assert!(across.length_mm < 1100.0, "{across:?}");
    let least = 2.0 * FABRIC_SELVEDGE_MM;
    assert!(need(1400.0 - least, 1400.0).across);
    let long = need(1400.0 - least + 0.1, 1400.0);
    assert!(!long.across && !long.open_only_across, "{long:?}");
    assert!(long.length_mm > 2200.0, "{long:?}");
}

/// A piece cut once lies on the open stretch, even where the folded fabric has room for it.
#[test]
fn a_piece_cut_once_is_not_cut_on_folded_fabric() {
    let outline = PatternPiece::new();
    let cuts = [
        rect(DVec2::ZERO, DVec2::new(300.0, 500.0), Cut::Pair),
        rect(DVec2::ZERO, DVec2::new(200.0, 300.0), Cut::Once),
    ];
    let mut pieces = once(&cuts, &outline);
    pieces[0].mirrored_pair = true;
    let mut out = FabricLayout::new();
    let need = fabric_need(&pieces, FABRIC_WIDTH_MM, &mut out).expect("it fits");
    check("once", &cuts, FABRIC_WIDTH_MM, &need, &out);
    let folded: Vec<bool> = out.placed.iter().map(|p| p.folded).collect();
    assert_eq!(folded, [true, false]);
    // 510 folded, 310 open, 100 of margin.
    assert_eq!([need.folded_mm, need.length_mm], [510.0, 920.0]);
    // Alone: nothing is folded.
    let need = fabric_need(&pieces[1..], FABRIC_WIDTH_MM, &mut out).expect("it fits");
    assert_eq!(need.folded_mm, 0.0);
}
