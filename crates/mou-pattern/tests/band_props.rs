//! The straight waistband (M8-T15) on skirts made by hand: the length, the
//! notches and the points of the garment they meet, the parts and the curve
//! are known in closed form, apart from the walk of the rings. The reference
//! garments are in `crates/mou-core/tests/band_golden.rs`.

#![allow(clippy::float_cmp)]

mod band_common;

use band_common::{Cut, DART_MM, Panel, Skirt, TALL_MM};
use glam::DVec2;
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, CutLine, cut_line};
use mou_pattern::band::{
    BAND_ALLOWANCE_MM, BAND_OVERLAP_MM, BAND_PART_A0_MM, BandCorner, BandError, BandInput,
    BandMark, BandOrigin, BandPiece, BandSpec, CUFF_OVERLAP_MM, PART_MAX_LEAST_MM, PART_MIN_MM,
    waistband,
};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::rings::{Place, Rings, rings};
use mou_pattern::sheet::{CentreSide, EDGE_PAD_MM, Paper};
use proptest::prelude::*;

/// Sums of a few dozen lengths, in f64, mm.
const SUM_TOL_MM: f64 = 1e-8;

/// Sums of arctangents, radians.
const ANGLE_TOL: f64 = 1e-9;

fn small(n: usize) -> u32 {
    u32::try_from(n).expect("a small number")
}

fn cut_band(cut: &Cut, ring: usize, spec: &BandSpec) -> Result<BandPiece, BandError> {
    let mut out = BandPiece::new();
    let (pieces, sides) = (cut.pieces(), cut.sides());
    let input = BandInput {
        table: &cut.table,
        pieces: &pieces,
        sides: &sides,
        unopened: &[],
        rings: &cut.rings,
        ring,
    };
    let done = waistband(&input, spec, &mut out);
    if done.is_err() {
        assert_eq!(out, BandPiece::new(), "a refusal leaves nothing");
    }
    done.map(|()| out)
}

/// The top of the seam between panels `seam - 1` and `seam`, on the traced
/// side: the last edge of `seam` ends at its hem and starts at the waist.
fn top_of(cut: &Cut, seam: usize) -> BandCorner {
    BandCorner {
        piece: small(seam),
        corner: small(cut.outlines[seam].edges.len() - 1),
        place: Place::default(),
    }
}

/// The waist as it is worn: panel and side of the body, from left to right
/// as seen from outside, from the centre back. From behind, what is on the
/// right is the right half of the body, the mirrored one.
fn worn(n: usize) -> Vec<(usize, bool)> {
    let mirrored = (0..n).rev().map(|p| (p, true));
    mirrored.chain((0..n).map(|p| (p, false))).collect()
}

fn sewn(p: &Panel) -> f64 {
    p.waist / p.gather
}

/// What each step of [`worn`] starts at, with where it is from the centre
/// back.
fn marks(skirt: &Skirt) -> Vec<(f64, BandMarkKind)> {
    let mut at = 0.0;
    let mut out = Vec::new();
    let n = skirt.panels.len();
    for (k, (panel, _)) in worn(n).into_iter().enumerate() {
        let centre = |kind, side| {
            if kind == CentreKind::Open {
                BandMarkKind::Opening
            } else {
                BandMarkKind::Centre(side)
            }
        };
        out.push((
            at,
            if k == 0 {
                centre(skirt.back, CentreSide::Back)
            } else if k == n {
                centre(skirt.front, CentreSide::Front)
            } else {
                BandMarkKind::Seam
            },
        ));
        at += sewn(&skirt.panels[panel]);
    }
    out
}

/// [`BandMark`] without the number of the seam.
#[derive(Debug, Clone, Copy, PartialEq)]
enum BandMarkKind {
    Opening,
    Centre(CentreSide),
    Seam,
    Joint,
}

fn kind(mark: BandMark) -> BandMarkKind {
    match mark {
        BandMark::Opening => BandMarkKind::Opening,
        BandMark::Centre(side) => BandMarkKind::Centre(side),
        BandMark::Seam(_) => BandMarkKind::Seam,
        BandMark::Joint => BandMarkKind::Joint,
    }
}

/// How far from the centre back, to the right, a point of the garment is.
fn from_back(skirt: &Skirt, origin: &BandOrigin) -> f64 {
    let panel = &skirt.panels[origin.piece as usize];
    let across = origin.place.across();
    let mut at = 0.0;
    for (p, side) in worn(skirt.panels.len()) {
        if (p, side) == (origin.piece as usize, across) {
            break;
        }
        at += sewn(&skirt.panels[p]);
    }
    // The waist runs from the right end of the panel to the left; two halves
    // if it has a dart.
    let half = if panel.dart > 0.0 { 0.5 } else { 1.0 } * panel.waist;
    let before = match (panel.dart > 0.0, origin.edge) {
        (_, 2) => 0.0,
        (true, 5) => half,
        other => panic!("{other:?} is not a waist"),
    };
    assert!((-1e-9..=half + 1e-9).contains(&origin.along_mm));
    let from_right = (before + origin.along_mm) / panel.gather;
    at + if across {
        from_right
    } else {
        sewn(panel) - from_right
    }
}

/// Everything that holds for a band, against the closed form. `start` is
/// how far from the centre back it starts, `lap` the lap of the centre there.
fn check(skirt: &Skirt, band: &BandPiece, start: f64, open: bool, lap: f64, max_mm: f64) {
    let ring: f64 = 2.0 * skirt.panels.iter().map(sewn).sum::<f64>();
    let lap = if open { lap } else { 0.0 };
    // What is beyond the garment at the right end.
    let overlap = match open {
        true if lap > 0.0 => lap,
        true => BAND_OVERLAP_MM,
        false => 0.0,
    };
    assert!((band.ring_mm - ring).abs() < SUM_TOL_MM);
    assert_eq!(band.overlap_mm, lap + overlap);
    assert_eq!(band.lap_mm, lap);
    // Round the ring, `a` and `b` from the centre back are one point.
    let same = |a: f64, b: f64| {
        let d = (a - b).rem_euclid(ring);
        d.min(ring - d) < SUM_TOL_MM
    };

    let want = marks(skirt);
    let mut at = 0.0;
    let mut met = 0;
    for (k, part) in band.parts.iter().enumerate() {
        assert!(
            (part.from_mm - at).abs() < SUM_TOL_MM,
            "one after the other"
        );
        at += part.len_mm;
        assert!(part.len_mm + 2.0 * BAND_ALLOWANCE_MM <= max_mm + SUM_TOL_MM);
        assert!(part.len_mm >= PART_MIN_MM - SUM_TOL_MM);
        let last = k + 1 == band.parts.len();
        let notches = band.notches_of(k);
        assert!(notches.len() >= 2);
        assert!(notches.windows(2).all(|w| w[0].at_mm <= w[1].at_mm));
        assert_eq!(notches[0].at_mm, if k == 0 { lap } else { 0.0 });
        let end = part.len_mm - if last { overlap } else { 0.0 };
        assert!((notches[notches.len() - 1].at_mm - end).abs() < SUM_TOL_MM);
        for (i, notch) in notches.iter().enumerate() {
            let is_last = i + 1 == notches.len();
            let corner = i == 0 && !(k == 0 && lap > 0.0) || is_last && !(last && open);
            assert_eq!(notch.corner, corner);
            // The point of the garment and that of the band are one.
            let here = start - lap + part.from_mm + notch.at_mm;
            for origin in &notch.origins {
                assert!(same(from_back(skirt, origin), here), "{notch:?} at {here}");
            }
            let mark = want.iter().find(|m| same(m.0, here)).map(|m| m.1);
            let inside = i > 0 && !is_last;
            met += usize::from(inside);
            match mark {
                // The seam a zip is in is the opening.
                Some(BandMarkKind::Seam) if open && same(here, start) => {
                    assert_eq!(kind(notch.mark), BandMarkKind::Opening);
                }
                Some(mark) => assert_eq!(kind(notch.mark), mark),
                None => {
                    assert!(!inside, "a notch at nothing");
                    assert_eq!(notch.mark, BandMark::Joint);
                }
            }
        }
    }
    assert!((at - band.len_mm()).abs() < SUM_TOL_MM);
    // Every centre and seam has its notch: inside a part, where two parts
    // meet, or at the start.
    let joints = band.parts[1..]
        .iter()
        .filter(|part| want.iter().any(|m| same(m.0, start - lap + part.from_mm)))
        .count();
    assert_eq!(met + joints + 1, want.len());
}

fn panel() -> impl Strategy<Value = Panel> {
    (
        60.0..400.0_f64,
        0.0..200.0_f64,
        prop_oneof![Just(0.0), 5.0..40.0_f64],
        prop_oneof![3 => Just(1.0), 1 => 1.05..3.0_f64],
    )
        .prop_map(|(waist, flare, dart, gather)| Panel {
            waist,
            flare,
            dart,
            gather,
        })
}

fn centre() -> impl Strategy<Value = CentreKind> {
    prop_oneof![
        Just(CentreKind::Fold),
        Just(CentreKind::Seam),
        Just(CentreKind::Open)
    ]
}

fn skirt() -> impl Strategy<Value = Skirt> {
    (prop::collection::vec(panel(), 1..5), centre(), centre())
        // One panel on two folds is not a piece that can be opened.
        .prop_filter("two folds", |(panels, front, back)| {
            panels.len() > 1 || *front != CentreKind::Fold || *back != CentreKind::Fold
        })
        .prop_map(|(panels, front, back)| Skirt {
            panels,
            front,
            back,
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    /// Length, notches, points of the garment and parts, wherever the band
    /// starts and however short the parts must be.
    #[test]
    fn the_band_is_the_waist(
        skirt in skirt(),
        height in 20.0..=80.0_f64,
        max_mm in PART_MAX_LEAST_MM..1500.0,
        zip in prop::option::of(0..8_usize),
        lap_mm in prop_oneof![Just(0.0), 15.0..=BAND_OVERLAP_MM],
    ) {
        let cut = skirt.cut();
        let n = skirt.panels.len();
        let half: f64 = skirt.panels.iter().map(sewn).sum();
        prop_assume!(half >= PART_MIN_MM);
        // The zip is in a side seam of the traced side, if there is one.
        let zip = zip.filter(|_| n > 1).map(|k| 1 + k % (n - 1));
        let spec = BandSpec {
            height_mm: height,
            opening: zip.map(|k| top_of(&cut, k)),
            around: None,
            max_mm,
            lap_mm,
            ..BandSpec::default()
        };
        let band = cut_band(&cut, cut.ring_of(2), &spec).expect("a band");
        prop_assert_eq!(band.height_mm, height);
        let (start, open) = if let Some(k) = zip {
            (half + skirt.panels[..k].iter().map(sewn).sum::<f64>(), true)
        } else if skirt.back == CentreKind::Open {
            (0.0, true)
        } else if skirt.front == CentreKind::Open {
            (half, true)
        } else {
            (0.0, false)
        };
        check(&skirt, &band, start, open, lap_mm, max_mm);

        // Too long for one part, it is cut at the centre back if it can be.
        let whole = band.len_mm();
        let back = (2.0 * half - start) % (2.0 * half);
        if whole + 2.0 * BAND_ALLOWANCE_MM > max_mm + SUM_TOL_MM
            && back >= PART_MIN_MM + SUM_TOL_MM
            && back <= band.ring_mm - PART_MIN_MM - SUM_TOL_MM
        {
            prop_assert!(band.parts.iter().any(|p| (p.from_mm - band.lap_mm - back).abs() < SUM_TOL_MM));
        }
        if whole + 2.0 * BAND_ALLOWANCE_MM <= max_mm {
            prop_assert_eq!(band.parts.len(), 1);
        }
    }

    /// The turning of the waist: at every side the two leans, at a dart the
    /// two sides of its mouth, all narrowing the garment upwards.
    #[test]
    fn the_curve_is_the_sum_of_the_angles(mut skirt in skirt()) {
        for p in &mut skirt.panels {
            p.gather = 1.0;
        }
        let cut = skirt.cut();
        let want: f64 = skirt.panels.iter().map(|p| {
            let lean = (0.5 * p.flare / TALL_MM).atan();
            let lip = (0.5 * p.dart / DART_MM).atan();
            -4.0 * (lip + lean)
        }).sum();
        let band = cut_band(&cut, cut.ring_of(2), &BandSpec::default()).expect("a band");
        prop_assert!((band.curve.turning - want).abs() < ANGLE_TOL);
        prop_assert!((band.stand_off() + want * 40.0 / band.ring_mm).abs() < ANGLE_TOL);
        // The hem has the same leans, the other way, and no darts.
        let hem = cut_band(&cut, cut.ring_of(0), &BandSpec::default()).expect("a band");
        let leans: f64 = skirt.panels.iter().map(|p| (0.5 * p.flare / TALL_MM).atan()).sum();
        prop_assert!((hem.curve.turning - 4.0 * leans).abs() < ANGLE_TOL);
    }

    /// The same bytes whatever the buffers held.
    #[test]
    fn the_buffers_leave_no_trace(a in skirt(), b in skirt()) {
        let (a, b) = (a.cut(), b.cut());
        let fresh = cut_band(&b, b.ring_of(2), &BandSpec::default());
        let mut out = cut_band(&a, a.ring_of(2), &BandSpec::default()).unwrap_or_default();
        let (pieces, sides) = (b.pieces(), b.sides());
        let input = BandInput {
            table: &b.table, pieces: &pieces, sides: &sides, unopened: &[],
            rings: &b.rings, ring: b.ring_of(2),
        };
        let done = waistband(&input, &BandSpec::default(), &mut out);
        prop_assert_eq!(done.map(|()| out), fresh);
    }
}

fn plain(widths: &[f64], front: CentreKind, back: CentreKind) -> Skirt {
    let panels = widths
        .iter()
        .map(|&waist| Panel {
            waist,
            flare: 60.0,
            dart: 0.0,
            gather: 1.0,
        })
        .collect();
    Skirt {
        panels,
        front,
        back,
    }
}

/// The piece a part is printed as: a rectangle the right way round, standing,
/// with the grain along it, whose cutting line is 10 mm all round and fits on
/// a sheet of A0.
#[test]
fn a_part_is_a_rectangle_with_its_margins() {
    let cut = plain(&[180.0, 200.0], CentreKind::Fold, CentreKind::Open).cut();
    let band = cut_band(&cut, cut.ring_of(2), &BandSpec::default()).expect("a band");
    assert_eq!(band.parts.len(), 1);
    let len = band.parts[0].len_mm;
    assert!((len - 790.0).abs() < SUM_TOL_MM);
    let mut piece = PatternPiece::new();
    band.outline(0, &mut piece);
    assert!(
        (piece.signed_area() + 80.0 * len).abs() < 1e-6,
        "the right way"
    );
    assert_eq!(piece.size(), DVec2::new(80.0, len));
    // The edge sewn to the garment, from its left end, up on the right.
    assert_eq!(
        piece.edge_points(0),
        [band.at(len, 0.0, 0.0), band.at(len, len, 0.0)]
    );
    assert_eq!(piece.edge_points(0)[0], DVec2::new(80.0, len));
    assert_eq!(
        band.fold(len),
        [DVec2::new(40.0, len), DVec2::new(40.0, 0.0)]
    );
    let [low, high] = piece.grain;
    assert!(low.x == high.x && low.y > high.y, "upright");

    let mut line = CutLine::default();
    let margins = Allowances {
        widths: &[BAND_ALLOWANCE_MM; 4],
        centre_x: f64::NAN,
        centre: &[],
    };
    cut_line(
        &piece,
        margins,
        &mut AllowanceWorkspace::default(),
        &mut line,
    )
    .expect("a line");
    let size = line.bbox[1] - line.bbox[0];
    assert!((size - DVec2::new(100.0, len + 20.0)).abs().max_element() < 1e-3);
    // The longest part is as long as a sheet has room for.
    let room = Paper::A0.printable_mm().y - 2.0 * EDGE_PAD_MM;
    assert_eq!(BAND_PART_A0_MM, room);

    band.outline(1, &mut piece);
    assert!(piece.is_empty(), "there is no second part");
}

/// The start and the cuts of a long band, by hand.
#[test]
fn a_long_band_is_cut_at_the_centre_back_then_at_the_sides() {
    // 1280 mm round; the sides at 340 and 940 from the centre back.
    let skirt = plain(&[300.0, 340.0], CentreKind::Fold, CentreKind::Seam);
    let cut = skirt.cut();
    let ring = cut.ring_of(2);
    let at =
        |band: &BandPiece| -> Vec<f64> { band.parts.iter().map(|p| p.from_mm.round()).collect() };
    let closed = cut_band(&cut, ring, &BandSpec::default()).expect("a band");
    assert_eq!(at(&closed), [0.0, 340.0], "it starts at the back already");
    let zip = BandSpec {
        opening: Some(top_of(&cut, 1)),
        ..BandSpec::default()
    };
    let zipped = cut_band(&cut, ring, &zip).expect("a band");
    assert_eq!(at(&zipped), [0.0, 340.0], "from the left side to the back");
    let marks: Vec<_> = zipped.notches_of(0).iter().map(|n| kind(n.mark)).collect();
    let back = BandMarkKind::Centre(CentreSide::Back);
    assert_eq!(marks, [BandMarkKind::Opening, back]);
    // An opening that does not reach this border does not open it.
    let hem = cut_band(&cut, cut.ring_of(0), &zip).expect("a band");
    assert_eq!(hem.overlap_mm, 0.0);
}

/// Over a fly the band goes past the garment at its left end alone, by as much as it is told: the
/// notch of the opening is there, and the right end is that of the garment.
#[test]
fn an_overlap_at_the_left_end() {
    let skirt = plain(&[180.0, 200.0], CentreKind::Fold, CentreKind::Seam);
    let cut = skirt.cut();
    let ring = cut.ring_of(2);
    let zip = BandSpec {
        opening: Some(top_of(&cut, 1)),
        ..BandSpec::default()
    };
    let plain = cut_band(&cut, ring, &zip).expect("a band");
    let fly = BandSpec {
        overlap_mm: 45.0,
        overlap_left: true,
        ..zip
    };
    let band = cut_band(&cut, ring, &fly).expect("a band");
    assert_eq!((band.lap_mm, band.overlap_mm), (45.0, 45.0));
    assert!(!band.past_both() && !plain.past_both());
    assert!((band.len_mm() - plain.len_mm() - 15.0).abs() < SUM_TOL_MM);
    assert_eq!(band.parts.len(), 1);
    let (own, other) = (band.notches_of(0), plain.notches_of(0));
    assert_eq!(own.len(), other.len());
    for (a, b) in own.iter().zip(other) {
        assert!((a.at_mm - b.at_mm - 45.0).abs() < SUM_TOL_MM);
        assert_eq!((a.mark, a.origins), (b.mark, b.origins));
    }
    let ends = |n: &[mou_pattern::band::BandNotch]| [n[0].corner, n[n.len() - 1].corner];
    assert_eq!((ends(own), ends(other)), ([false, true], [true, false]));
    for overlap_mm in [29.9, 60.1, f64::NAN] {
        let spec = BandSpec { overlap_mm, ..fly };
        assert_eq!(
            cut_band(&cut, ring, &spec).map(|_| ()),
            Err(BandError::Spec)
        );
    }
}

/// The cuff is the rectangle of the band: closed, as long as the sleeve; open,
/// 20 mm longer at the end that goes under, the left one on the traced side and
/// the right one on the mirrored one. From 30 to 100 mm high; a waistband keeps
/// its own limits.
#[test]
fn a_cuff_is_a_band_with_its_own_limits() {
    let cut = plain(&[90.0, 90.0], CentreKind::Fold, CentreKind::Seam).cut();
    let ring = cut.ring_of(2);
    for height_mm in [30.0, 60.0, 100.0] {
        let band = cut_band(&cut, ring, &BandSpec::cuff(height_mm, None)).expect("a cuff");
        assert_eq!((band.height_mm, band.overlap_mm), (height_mm, 0.0));
        let mut piece = PatternPiece::new();
        band.outline(0, &mut piece);
        assert!((piece.size() - DVec2::new(2.0 * height_mm, 360.0)).length() < SUM_TOL_MM);
    }
    for copy in [false, true] {
        let corner = BandCorner {
            place: Place { copy, half: false },
            ..top_of(&cut, 1)
        };
        let band = cut_band(&cut, ring, &BandSpec::cuff(60.0, Some(corner))).expect("a cuff");
        assert!((band.len_mm() - 360.0 - CUFF_OVERLAP_MM).abs() < SUM_TOL_MM);
        let left = if copy { 0.0 } else { CUFF_OVERLAP_MM };
        assert_eq!((band.lap_mm, band.notches_of(0)[0].at_mm), (left, left));
    }
    let refused = |spec: &BandSpec| assert_eq!(cut_band(&cut, ring, spec), Err(BandError::Spec));
    for height_mm in [29.9, 100.1, f64::NAN] {
        refused(&BandSpec::cuff(height_mm, None));
    }
    refused(&BandSpec {
        height_mm: 100.0,
        ..BandSpec::default()
    });
    refused(&BandSpec {
        overlap_mm: CUFF_OVERLAP_MM,
        ..BandSpec::default()
    });
}

/// A gathered edge is read on its outline before the opening, if given.
#[test]
fn a_gathered_waist_is_as_curved_as_before_it_was_opened() {
    let mut skirt = plain(&[180.0, 200.0], CentreKind::Fold, CentreKind::Seam);
    let before = skirt.cut();
    let want = cut_band(&before, before.ring_of(2), &BandSpec::default()).expect("a band");
    for p in &mut skirt.panels {
        p.waist *= 2.0;
        p.gather = 2.0;
        p.flare = 300.0;
    }
    let after = skirt.cut();
    let ring = after.ring_of(2);
    let alone = cut_band(&after, ring, &BandSpec::default()).expect("a band");
    assert_eq!(alone.curve.turning, 0.0, "nothing to read");
    let (pieces, sides) = (after.pieces(), after.sides());
    let unopened: Vec<&PatternPiece> = before.outlines.iter().collect();
    let input = BandInput {
        table: &after.table,
        pieces: &pieces,
        sides: &sides,
        unopened: &unopened,
        rings: &after.rings,
        ring,
    };
    let mut band = BandPiece::new();
    waistband(&input, &BandSpec::default(), &mut band).expect("a band");
    assert!((band.ring_mm - want.ring_mm).abs() < SUM_TOL_MM);
    assert!((band.curve.turning - want.curve.turning).abs() < ANGLE_TOL);
    assert!((band.curve.sharpest - want.curve.sharpest).abs() < ANGLE_TOL);
}

#[test]
fn a_waist_that_narrows_a_lot_is_better_shaped() {
    let mut skirt = plain(&[180.0, 200.0], CentreKind::Fold, CentreKind::Seam);
    let advice = |skirt: &Skirt| {
        let cut = skirt.cut();
        let band = cut_band(&cut, cut.ring_of(2), &BandSpec::default()).expect("a band");
        band.better_shaped()
    };
    assert!(!advice(&skirt), "a skirt");
    for p in &mut skirt.panels {
        p.flare = 600.0;
    }
    assert!(advice(&skirt), "a cone");
}

#[test]
fn what_gets_no_band_says_why() {
    let skirt = plain(&[180.0, 200.0], CentreKind::Fold, CentreKind::Seam);
    let cut = skirt.cut();
    let ring = cut.ring_of(2);
    let with = |spec: BandSpec| cut_band(&cut, ring, &spec).map(|_| ());
    let spec = BandSpec::default();
    assert_eq!(with(spec), Ok(()));
    for height_mm in [19.9, 80.1, f64::NAN, -40.0] {
        assert_eq!(with(BandSpec { height_mm, ..spec }), Err(BandError::Spec));
    }
    for lap_mm in [-1.0, BAND_OVERLAP_MM + 0.1, f64::NAN] {
        assert_eq!(with(BandSpec { lap_mm, ..spec }), Err(BandError::Spec));
    }
    for max_mm in [100.0, f64::NAN] {
        assert_eq!(with(BandSpec { max_mm, ..spec }), Err(BandError::Spec));
    }
    let around = Some(false);
    assert_eq!(with(BandSpec { around, ..spec }), Err(BandError::NotAround));
    assert_eq!(cut_band(&cut, 99, &spec), Err(BandError::NoRing));

    // A side with nothing sewn to it: the border is an open chain.
    let mut torn = skirt.cut();
    torn.centres[1][1] = None;
    torn.copies[1] = false;
    let mut found = Rings::new();
    rings(&torn.table, &torn.pieces(), &mut found);
    torn.rings = found;
    let open = (0..torn.rings.rings.len()).find(|&r| !torn.rings.rings[r].closed);
    let open = open.expect("an open chain");
    assert_eq!(cut_band(&torn, open, &spec), Err(BandError::NotClosed));

    // Half a garment, mirror off: closed down its middle.
    let mut half = skirt.cut();
    for i in 0..2 {
        half.centres[i].fill(None);
        half.sides[i].fill(None);
        half.copies[i] = false;
    }
    // The seam at the back is not there either.
    half.table = plain(&[180.0, 200.0], CentreKind::Fold, CentreKind::Fold)
        .cut()
        .table;
    let mut found = Rings::new();
    rings(&half.table, &half.pieces(), &mut found);
    half.rings = found;
    assert_eq!(half.rings.closed().count(), 1);
    assert_eq!(cut_band(&half, 0, &spec), Err(BandError::NotAround));

    // A piece not flattened yet.
    let mut waiting = skirt.cut();
    waiting.outlines[1].clear();
    let mut found = Rings::new();
    rings(&waiting.table, &waiting.pieces(), &mut found);
    waiting.rings = found;
    assert_eq!(cut_band(&waiting, 0, &spec), Err(BandError::Unfinished));
}
