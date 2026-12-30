//! The strips that finish the borders, laid on what the pieces leave of the fabric
//! (`mou_pattern::strips`): the layout is real whatever the pieces. Every strip has its length and
//! its width, joins included, lies straight or at 45 degrees, is on the fabric that is bought
//! without the margin, and touches neither a piece nor another strip. The check samples points of
//! the outlines themselves, and shares nothing with the search.

#[path = "fabric_common/mod.rs"]
mod fabric_common;

use fabric_common::GARMENTS;
use glam::DVec2;
use mou_pattern::allowance::CutLine;
use mou_pattern::outline::PatternPiece;
use mou_pattern::sheet::{
    FABRIC_SELVEDGE_MM, FABRIC_STEP_MM, FABRIC_WIDTH_MM, FabricLayout, FabricNeed, PrintPiece,
    fabric_need, fabric_need_either_way, fabric_steps,
};
use mou_pattern::strips::{JOIN_MM, MAX_PARTS, Strip};
use proptest::prelude::*;

/// Even-odd, for a ring closed or not.
fn inside(ring: &[DVec2], p: DVec2) -> bool {
    let mut odd = false;
    for (k, &a) in ring.iter().enumerate() {
        let b = ring[(k + 1) % ring.len()];
        if (a.y <= p.y) != (b.y <= p.y) {
            odd ^= p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
        }
    }
    odd
}

/// Points of the parallelogram `corners`, pulled in by a hair.
#[allow(clippy::many_single_char_names)]
fn samples(corners: &[DVec2; 4]) -> Vec<DVec2> {
    let [a, b, _, d] = *corners;
    let (u, v) = (b - a, d - a);
    let (n, m) = (u.length() / 8.0, v.length() / 8.0);
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let (n, m) = (n.ceil() as u32, m.ceil() as u32);
    let at = |k: u32, n: u32| 1e-4 + (1.0 - 2e-4) * f64::from(k) / f64::from(n);
    (0..=n)
        .flat_map(|i| (0..=m).map(move |j| (i, j)))
        .map(|(i, j)| a + u * at(i, n) + v * at(j, m))
        .collect()
}

/// The cutting lines of `out` on the fabric opened out.
fn opened(cuts: &[&CutLine], out: &FabricLayout, width_mm: f64) -> Vec<Vec<DVec2>> {
    let half = DVec2::new(width_mm / 2.0, 0.0);
    let mut rings = Vec::new();
    for place in &out.placed {
        let cut = cuts[place.piece as usize];
        let ring: Vec<DVec2> = cut.points.iter().map(|&p| place.apply(p)).collect();
        if place.folded {
            rings.push(ring.iter().map(|&p| half + p).collect());
            rings.push(ring.iter().map(|&p| half + DVec2::new(-p.x, p.y)).collect());
        } else {
            if let Some([a, b]) = cut.fold {
                let d = (b - a).normalize();
                let other = |p: DVec2| place.apply(a + 2.0 * d * (p - a).dot(d) - (p - a));
                rings.push(cut.points.iter().map(|&p| other(p)).collect());
            }
            rings.push(ring);
        }
    }
    rings
}

fn check(cuts: &[&CutLine], strips: &[Strip], width: f64, need: &FabricNeed, out: &FabricLayout) {
    let bought = need.length_mm - need.margin_mm;
    let rings = opened(cuts, out, width);
    for (k, strip) in (0..).zip(strips) {
        let parts: Vec<_> = out.strips.iter().filter(|s| s.strip == k).collect();
        let long: f64 = parts
            .iter()
            .map(|p| p.corners[0].distance(p.corners[1]))
            .sum();
        let short: f64 = parts
            .iter()
            .map(|p| p.corners[0].distance(p.corners[3]))
            .sum();
        #[allow(clippy::cast_precision_loss)]
        let n = parts.len() as f64;
        assert!(!parts.is_empty(), "strip {k} is not laid");
        // Along the fabric or on the other bias, the corners go round from the other side.
        let sides = [long, short].map(|mm| mm - (n - 1.0) * JOIN_MM);
        let (long_mm, wide) = (strip.long_mm, n * strip.wide_mm);
        let whole = (sides[0] - long_mm).abs() < 1e-6 && (short - wide).abs() < 1e-6
            || (sides[1] - long_mm).abs() < 1e-6 && (long - wide).abs() < 1e-6;
        assert!(whole, "strip {k}: {sides:?} for {strip:?}");
        assert!(strip.bias || parts.len() == 1);
        for p in parts {
            let side = p.corners[1] - p.corners[0];
            let slant = (side.x.abs() - side.y.abs()).abs() < 1e-6;
            let straight = side.x.abs() < 1e-6 || side.y.abs() < 1e-6;
            assert!(if strip.bias { slant } else { straight }, "{p:?}");
        }
    }
    for (k, s) in out.strips.iter().enumerate() {
        for p in s.corners {
            let across =
                p.x >= FABRIC_SELVEDGE_MM - 1e-3 && p.x <= width - FABRIC_SELVEDGE_MM + 1e-3;
            assert!(across && p.y >= 0.0 && p.y <= bought, "{p} off {bought}");
        }
        for p in samples(&s.corners) {
            assert!(
                !rings.iter().any(|r| inside(r, p)),
                "strip {k} on a piece at {p}"
            );
            let mut others = out.strips[..k].iter();
            assert!(!others.any(|o| inside(&o.corners, p)), "two strips at {p}");
        }
        for ring in &rings {
            assert!(
                !ring.iter().any(|&p| inside(&s.corners, p)),
                "a piece in strip {k}"
            );
        }
    }
}

/// An egg `w` by `h`, on the fold along its flat left side if asked.
fn egg(w: f64, h: f64, fold: bool) -> CutLine {
    let mut points: Vec<DVec2> = (0..48)
        .map(|k| {
            let a = std::f64::consts::PI * f64::from(k) / 47.0;
            DVec2::new(
                w * a.sin() * (0.7 + 0.3 * a.cos()),
                h * 0.5 * (1.0 - a.cos()),
            )
        })
        .collect();
    if !fold {
        points.extend((1..12).map(|k| {
            let a = std::f64::consts::PI * f64::from(k) / 12.0;
            DVec2::new(-0.2 * w * a.sin(), h * 0.5 * (1.0 + a.cos()))
        }));
    }
    points.push(points[0]);
    let mut cut = CutLine::new();
    let start = [points[0]; 2];
    cut.bbox = points
        .iter()
        .fold(start, |b, &p| [b[0].min(p), b[1].max(p)]);
    cut.fold = fold.then(|| [DVec2::ZERO, DVec2::new(0.0, h)]);
    cut.points = points;
    cut
}

fn of<'a>(cut_line: &'a CutLine, piece: &'a PatternPiece, pair: bool) -> PrintPiece<'a> {
    PrintPiece {
        piece,
        cut_line,
        notches: &[],
        name: "egg",
        mirrored_pair: pair,
        centre: &[],
        gather: &[],
    }
}

fn strip((long_mm, bias): (f64, bool)) -> Strip {
    let wide_mm = if bias { 40.0 } else { 100.0 };
    Strip {
        long_mm,
        wide_mm,
        bias,
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(192))]

    #[test]
    fn the_strips_lie_on_what_the_pieces_leave(
        eggs in prop::collection::vec((60.0..620.0_f64, 80.0..900.0_f64, 0..3_u8), 1..7),
        strips in prop::collection::vec((200.0..1600.0_f64, any::<bool>()), 1..5),
        width in 1100.0..1600.0_f64,
    ) {
        let outline = PatternPiece::new();
        let cuts: Vec<CutLine> = eggs.iter().map(|&(w, h, how)| egg(0.8 * w, h, how == 0)).collect();
        let pieces: Vec<_> = (cuts.iter().zip(&eggs))
            .map(|(cut, &(_, _, how))| of(cut, &outline, how == 1))
            .collect();
        let strips: Vec<Strip> = strips.into_iter().map(strip).collect();
        let mut out = FabricLayout::new();
        let plain = fabric_need(&pieces, width, &mut out).expect("it fits");
        let need = fabric_need_either_way(&pieces, 0, &strips, width, &mut out).expect("it fits");
        let cuts: Vec<&CutLine> = cuts.iter().collect();
        check(&cuts, &strips, width, &need, &out);
        prop_assert!(need.length_mm >= plain.length_mm);
        if need.strips_mm == 0.0 {
            prop_assert!((need.length_mm - plain.length_mm).abs() < 1e-9);
        }
        // The same again, whatever the buffers held.
        let strips_laid = out.strips.clone();
        let again = fabric_need_either_way(&pieces, 0, &strips, width, &mut FabricLayout::new());
        prop_assert_eq!(again, Ok(need));
        fabric_need_either_way(&pieces, 0, &strips, width, &mut out).expect("it fits");
        prop_assert_eq!(strips_laid, out.strips);
    }
}

/// The reference garments with a neckline and two armholes on the bias, or a waist: never more than
/// a step of 10 cm over what the pieces alone take, and in no more than three parts.
#[test]
fn a_garment_takes_at_most_a_step_more_for_its_strips() {
    let outline = PatternPiece::new();
    let mut out = FabricLayout::new();
    let borders = [
        [(450.0, true), (450.0, true), (450.0, true)]
            .map(strip)
            .to_vec(),
        vec![strip((780.0, false))],
    ];
    for name in GARMENTS {
        let garment = fabric_common::load(name, 44);
        let pieces = garment.print_pieces(&outline);
        let cuts: Vec<&CutLine> = pieces.iter().map(|p| p.cut_line).collect();
        let plain = fabric_need(&pieces, FABRIC_WIDTH_MM, &mut out).expect("it fits");
        for strips in &borders {
            let need = fabric_need_either_way(&pieces, 0, strips, FABRIC_WIDTH_MM, &mut out);
            let need = need.expect("it fits");
            check(&cuts, strips, FABRIC_WIDTH_MM, &need, &out);
            let steps = fabric_steps(need.length_mm) - fabric_steps(plain.length_mm);
            println!(
                "{name}: {:.0} mm, {steps} steps, {} strips",
                need.length_mm,
                out.strips.len()
            );
            assert!(steps <= 1.0, "{name}: {steps} steps of {FABRIC_STEP_MM} mm");
            assert!(out.strips.len() <= strips.len() * MAX_PARTS as usize);
        }
    }
}

/// A strip that no fabric is wide enough for in one length is cut in parts; one that is not a
/// number is refused.
#[test]
fn a_strip_too_long_for_the_fabric_is_joined() {
    let (outline, cut) = (PatternPiece::new(), egg(200.0, 300.0, true));
    let pieces = [of(&cut, &outline, false)];
    let mut out = FabricLayout::new();
    let strips = [strip((2500.0, true))];
    let need = fabric_need_either_way(&pieces, 0, &strips, 1400.0, &mut out).expect("it fits");
    check(&[&cut], &strips, 1400.0, &need, &out);
    assert!(out.strips.len() > 1);
    let strips = [strip((f64::NAN, true))];
    assert!(fabric_need_either_way(&pieces, 0, &strips, 1400.0, &mut out).is_err());
}
