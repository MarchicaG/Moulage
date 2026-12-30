//! The fabric to buy and the order of the sewing on the reference garments (M5-T11): the
//! skirt, the dress, the bodice with sleeve and the half-circle skirt at 38, 44 and 54, from
//! the fixtures of `fabric_common`.
//!
//! - [`fabric_need`]: every copy inside the width, none on another, a piece on the fold on
//!   the fold, every piece as many times as it is cut, a length that is plausible (no less
//!   than the area of fabric over the width, no more than the pieces one under the other).
//!   The half-circle skirt at 44 against `docs/prova-tela.md`: "circa 1,3 m" as laid, 1,4 m
//!   with the margin for the washing.
//! - [`sewing_order`]: every seam once, darts first, the hem last, the same steps twice.
//!
//! The numbers are printed (`--nocapture`).

mod fabric_common;

use fabric_common::{GARMENTS, SIZES, check, load};
use mou_pattern::outline::PatternPiece;
use mou_pattern::seams::{SeamKind, SeamStep, StepKind, sewing_order};
use mou_pattern::sheet::{EDGE_PAD_MM, FABRIC_WIDTH_MM, FabricLayout, PIECE_GAP_MM, fabric_need};

/// Area of a closed ring, mm².
fn area(points: &[glam::DVec2]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| points[i].perp_dot(points[(i + 1) % n]))
        .sum::<f64>()
        .abs()
        / 2.0
}

#[test]
fn the_reference_garments_fit_on_the_fabric() {
    let outline = PatternPiece::new();
    let mut out = FabricLayout::new();
    for garment in GARMENTS {
        for size in SIZES {
            let g = load(garment, size);
            let what = format!("{garment} {size}");
            assert!(g.cuts.len() >= 2, "{what}: the pieces");
            let pieces = g.print_pieces(&outline);
            let need = fabric_need(&pieces, FABRIC_WIDTH_MM, &mut out).expect("it fits");
            check(&what, &g.cuts, FABRIC_WIDTH_MM, &need, &out);
            // Every piece as many times as it is cut: once on the fold or on two layers, as
            // the print says (the fixtures have no piece cut open).
            for (i, cut) in g.cuts.iter().enumerate() {
                let copies = out.placed.iter().filter(|p| p.piece as usize == i).count();
                assert_eq!(copies, 1, "{what}: piece {i}");
                let place = out
                    .placed
                    .iter()
                    .find(|p| p.piece as usize == i)
                    .expect("laid");
                assert_eq!(place.on_fold, cut.fold.is_some(), "{what}: piece {i}");
                assert!(place.folded, "{what}: piece {i} fits on half the width");
            }
            // Fabric used: twice the paper, every piece being cut twice or opened.
            let fabric: f64 = g.cuts.iter().map(|c| 2.0 * area(&c.points)).sum();
            assert!(
                need.length_mm >= fabric / FABRIC_WIDTH_MM,
                "{what}: {} mm for {fabric} mm²",
                need.length_mm
            );
            // No more than every piece under the other.
            let stacked: f64 = g
                .cuts
                .iter()
                .map(|c| c.size().y + PIECE_GAP_MM)
                .sum::<f64>()
                + 2.0 * EDGE_PAD_MM;
            assert!(
                need.length_mm - need.margin_mm <= stacked,
                "{what}: {}",
                need.length_mm
            );
            println!(
                "fabric {what}: {:.0} mm, margin {:.0} ({} pieces, {:.0}% of it used)",
                need.length_mm,
                need.margin_mm,
                g.cuts.len(),
                100.0 * fabric / (FABRIC_WIDTH_MM * need.length_mm)
            );
            // The same layout from a new buffer.
            let mut fresh = FabricLayout::new();
            assert_eq!(fabric_need(&pieces, FABRIC_WIDTH_MM, &mut fresh), Ok(need));
            assert_eq!(fresh.placed, out.placed, "{what}");
        }
    }
}

/// `docs/prova-tela.md`, the half-circle skirt at 44: "circa 1,3 m" of fabric 140–150 cm
/// wide, folded in two, the back under the front. The front, on the fold, is about
/// 57 x 60 cm, the back 57 x 63: side by side they need 114 cm and half the width is 70.
#[test]
fn the_half_circle_skirt_takes_about_a_metre_thirty() {
    let g = load("gonna-ruota", 44);
    let outline = PatternPiece::new();
    let pieces = g.print_pieces(&outline);
    let mut out = FabricLayout::new();
    for width in [FABRIC_WIDTH_MM, 1500.0] {
        let need = fabric_need(&pieces, width, &mut out).expect("it fits");
        // Rounded up to the 10 cm, as the view shows it.
        let shown = (need.length_mm / 100.0).ceil() / 10.0;
        println!(
            "half-circle skirt 44 on {width} mm: {:.0} mm, shown {shown} m",
            need.length_mm
        );
        // As laid, the 1,3 m of the toile; with the margin for the washing (M3 of the review
        // of M5), 1,4 m.
        let laid = ((need.length_mm - need.margin_mm) / 100.0).ceil() / 10.0;
        assert!((laid - 1.3).abs() < 1e-9, "{width}: {}", need.length_mm);
        assert!((shown - 1.4).abs() < 1e-9, "{width}: {}", need.length_mm);
        assert_eq!(need.folded_mm, need.length_mm);
    }
}

fn steps_of(garment: &str, size: u32, steps: &mut Vec<SeamStep>) -> bool {
    let g = load(garment, size);
    sewing_order(&g.table, g.hem, steps);
    let what = format!("{garment} {size}");
    // Every seam once.
    let mut seen = vec![0_u32; g.table.seams.len()];
    for step in steps.iter() {
        for s in step.seams.clone() {
            seen[s as usize] += 1;
        }
    }
    assert!(seen.iter().all(|&n| n == 1), "{what}: {seen:?}");
    // The kinds in their order, what goes into a tube after the other seams of the half; darts are
    // darts; the hem last, and only it is empty.
    let place = |s: &SeamStep| {
        let half = matches!(s.kind, StepKind::Seam | StepKind::Gathered);
        assert!(half || !s.round, "{what}: {s:?}");
        (if s.round { StepKind::Gathered } else { s.kind }, s.round)
    };
    assert!(
        steps.windows(2).all(|w| place(&w[0]) <= place(&w[1])),
        "{what}"
    );
    for step in steps.iter().filter(|s| s.kind != StepKind::Hem) {
        let darts = step
            .seams
            .clone()
            .all(|s| g.table.seams[s as usize].kind == SeamKind::Dart);
        assert_eq!(darts, step.kind == StepKind::Dart, "{what}: {step:?}");
        assert!(!step.seams.is_empty(), "{what}");
    }
    assert_eq!(
        steps.last().map(|s| s.kind == StepKind::Hem),
        Some(g.hem),
        "{what}"
    );
    let line: Vec<String> = steps
        .iter()
        .map(|s| {
            let letters: Vec<String> = s.letters().map(|l| l.to_string()).collect();
            format!("{:?} {}", s.kind, letters.join("+"))
        })
        .collect();
    println!("sewing {what}: {}", line.join(", "));
    let again = steps.clone();
    sewing_order(&g.table, g.hem, steps);
    assert_eq!(*steps, again, "{what}");
    g.hem
}

#[test]
fn the_reference_garments_are_sewn_darts_first_and_hem_last() {
    let mut steps = Vec::new();
    for garment in GARMENTS {
        for size in SIZES {
            assert!(
                steps_of(garment, size, &mut steps),
                "{garment} {size}: a hem"
            );
        }
    }
}

/// The bodice with sleeve at 44: the darts, the shoulder and the side, the sleeve closed
/// under the arm, then the cap eased into the armhole (its two seams, opened by 1.4).
#[test]
fn the_sleeve_goes_in_after_the_seams_around_the_armhole() {
    let mut steps = Vec::new();
    steps_of("corpetto-manica", 44, &mut steps);
    let kinds: Vec<StepKind> = steps.iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        [
            StepKind::Dart,
            StepKind::Dart,
            StepKind::Dart,
            StepKind::Dart,
            StepKind::Seam,
            StepKind::Seam,
            StepKind::Seam,
            StepKind::Gathered,
            StepKind::Gathered,
            StepKind::Hem,
        ]
    );
}
