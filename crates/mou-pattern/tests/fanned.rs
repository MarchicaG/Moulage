//! A hem lengthened on a piece that is opened to a fan (M7,
//! `mou_pattern::fanned`): the crossing is judged on the piece as it is cut.
//!
//! By hand: the panel of a long skirt whose sides meet 360 mm below its hem
//! is refused by `drop_hem` at 800 and is, opened to 22.5 degrees, the
//! sector of a ring its waist and its length say; on the fold too, the fold
//! where it was; a fan that leaves the sides coming together too fast is
//! still refused; without a fan, and where the hem does not cross, the
//! bytes are those of `drop_hem`; the lengthened outline does not depend on
//! the fan once the sides are parallel.
//!
//! Properties (proptest, 4 000 cases) on panels of any width, with sides
//! that lean and bend, on the fold or not, for any drop and any fan: what
//! is accepted has no two segments that touch, by a check that shares
//! nothing with the one of the crate; its sides are as long as they were
//! and the drop; it opens to the fan asked for; what is refused is as it
//! was, and its sides, turned by hand to the fan asked for, still come
//! together; the same bytes from any workspace.

#![allow(clippy::cast_precision_loss, clippy::float_cmp)]

mod allowance_common;

use allowance_common::{SEAM, is_simple, piece_of};
use glam::DVec2;
use mou_pattern::fanned::{FannedDrop, HEM_NARROW_SHARE, drop_hem_fanned};
use mou_pattern::hem::{HemError, HemWorkspace, drop_hem_folded, prolonged_mm};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::spread::{
    FAN_TOL_DEG, Rigid, Spread, SpreadError, SpreadWorkspace, base_fan, spread_to_fan,
};
use proptest::prelude::*;

const NOBODY: RimKind = RimKind::Seam { region: 9 };
const HEM: u32 = 11;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn length(points: &[DVec2]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// A piece with a left side, a hem, a right side and a waist, `n` segments
/// each, its first point the left end of the waist.
fn piece_with(points: &[DVec2], n: [usize; 4]) -> PatternPiece {
    let kinds = [(SEAM, 10), (NOBODY, HEM), (SEAM, 12), (NOBODY, 13)];
    let plain: Vec<(usize, RimKind)> = n.iter().zip(kinds).map(|(&n, k)| (n, k.0)).collect();
    let mut piece = piece_of(points, &plain);
    for (edge, (_, curve)) in piece.edges.iter_mut().zip(kinds) {
        edge.curve = curve;
    }
    for rim in &mut piece.rim_at {
        *rim *= 16;
    }
    piece.label_at = 0.5 * (piece.bbox[0] + piece.bbox[1]);
    piece.label_room_mm = 1.0;
    piece
}

/// A panel on the band of a skirt: a waist of `waist` over a hem of `hem`,
/// `h` below it, level and in the middle.
fn band(waist: f64, hem: f64, h: f64) -> PatternPiece {
    let left = 0.5 * (waist - hem);
    piece_with(
        &[v(0.0, 0.0), v(left, h), v(left + hem, h), v(waist, 0.0)],
        [1; 4],
    )
}

const FREE: [bool; 4] = [false, true, false, true];

/// `piece` lengthened by `mm` for a hem of `fan` degrees.
fn dropped(
    piece: &PatternPiece,
    mm: f64,
    fan: Option<f64>,
    centre: &[Option<CentreKind>],
) -> (PatternPiece, FannedDrop) {
    let mut out = piece.clone();
    let fold: Vec<bool> = centre
        .iter()
        .map(|c| *c == Some(CentreKind::Fold))
        .collect();
    let rigid = Rigid {
        centre,
        legs: &[],
        rise: &[],
    };
    let (mut hem, mut opening) = (HemWorkspace::new(), SpreadWorkspace::new());
    let done = drop_hem_fanned(
        &mut out,
        &FREE,
        &fold,
        HEM,
        mm,
        fan,
        rigid,
        &mut hem,
        &mut opening,
    );
    (out, done)
}

/// `piece` lengthened as it is.
fn plain(
    piece: &PatternPiece,
    mm: f64,
    centre: &[Option<CentreKind>],
) -> Result<PatternPiece, HemError> {
    let mut out = piece.clone();
    let fold: Vec<bool> = centre
        .iter()
        .map(|c| *c == Some(CentreKind::Fold))
        .collect();
    drop_hem_folded(&mut out, &FREE, &fold, HEM, mm, &mut HemWorkspace::new())?;
    Ok(out)
}

fn opened(
    piece: &PatternPiece,
    fan: f64,
    centre: &[Option<CentreKind>],
) -> Result<(PatternPiece, Spread), SpreadError> {
    let mut out = piece.clone();
    let rigid = Rigid {
        centre,
        legs: &[],
        rise: &[],
    };
    let (done, _) = spread_to_fan(&mut out, HEM, fan, rigid, &mut SpreadWorkspace::new())?;
    Ok((out, done))
}

// ---------------------------------------------------------------------------
// By hand
// ---------------------------------------------------------------------------

/// The fan of a panel of a half circle in eight, degrees.
const PANEL: f64 = 22.5;

#[test]
fn a_panel_of_a_long_skirt_is_judged_opened() {
    // The sides lean by 7.1 degrees each: they meet 360 mm below the hem.
    let piece = band(100.0, 90.0, 40.0);
    assert_eq!(plain(&piece, 800.0, &[]), Err(HemError::Crossing));
    // Closed there is nothing else to say of it.
    let (same, done) = dropped(&piece, 800.0, None, &[]);
    assert_eq!((done.done, done.narrow), (Err(HemError::Crossing), true));
    assert_eq!(same, piece);

    let (long, done) = dropped(&piece, 800.0, Some(PANEL), &[]);
    assert_eq!(done.done.map(|d| d.prolonged), Ok(2), "{done:?}");
    // Brought to parallel, no further.
    let lean = 2.0 * (5.0_f64 / 40.0).atan().to_degrees();
    assert!((done.opened_deg - lean).abs() <= FAN_TOL_DEG, "{done:?}");
    assert!(is_simple(&long.points));
    let [start, end] = prolonged_mm(&long, 0);
    assert!(start == 0.0 && (end - 800.0).abs() < 1e-9, "{end}");

    // The sector of a ring: the waist inside, the sides radii.
    let (cut, spread) = opened(&long, PANEL, &[]).expect("a panel");
    assert!(is_simple(&cut.points));
    assert!((spread.fan_deg - PANEL).abs() <= FAN_TOL_DEG);
    let side = 800.0 + v(5.0, 40.0).length();
    for e in [0, 2] {
        assert!((length(cut.edge_points(e)) - side).abs() < 1e-9);
    }
    assert!((length(cut.edge_points(3)) - 100.0).abs() < 1e-9);
    // hem = waist + angle × length, the waist an arc.
    let arc = 100.0 + PANEL.to_radians() * side;
    let hem = length(cut.edge_points(1));
    println!("a panel of {arc:.2} mm at the hem is {hem:.2}");
    assert!((hem - arc).abs() < 1.0, "{hem} and {arc}");
}

#[test]
fn half_a_panel_on_the_fold_opens_from_the_fold() {
    // The fold upright on the left, the right side leaning over the hem.
    let piece = piece_with(
        &[v(0.0, 0.0), v(0.0, 40.0), v(70.0, 40.0), v(80.0, 0.0)],
        [1; 4],
    );
    let centre = [Some(CentreKind::Fold), None, None, None];
    assert_eq!(plain(&piece, 800.0, &centre), Err(HemError::Crossing));
    let (long, done) = dropped(&piece, 800.0, Some(30.0), &centre);
    assert!(done.done.is_ok(), "{done:?}");
    let (cut, spread) = opened(&long, 30.0, &centre).expect("half a panel");
    assert!((spread.fan_deg - 30.0).abs() <= FAN_TOL_DEG);
    assert!(is_simple(&cut.points));
    assert!(cut.edge_points(0).iter().all(|p| p.x == 0.0), "the fold");
}

#[test]
fn a_fan_that_does_not_part_the_sides_is_refused() {
    let piece = band(100.0, 90.0, 40.0);
    // The sides are 100 mm apart at the waist and 846 long: they meet
    // where they still lean by more than 6.8 degrees in all.
    for (fan, crosses) in [
        (-20.0, true),
        (-14.0, true),
        (-7.5, true),
        (-6.0, false),
        (-3.0, false),
        (0.0, false),
        (5.0, false),
    ] {
        let (long, done) = dropped(&piece, 800.0, Some(fan), &[]);
        assert!(done.narrow);
        if crosses {
            assert_eq!(done.done, Err(HemError::Crossing), "{fan}");
            assert_eq!(long, piece, "{fan}");
        } else {
            assert!(done.done.is_ok(), "{fan}: {done:?}");
            let (cut, spread) = opened(&long, fan, &[]).expect("a panel");
            assert!((spread.fan_deg - fan).abs() <= FAN_TOL_DEG, "{fan}");
            assert!(is_simple(&cut.points), "{fan}");
        }
    }
}

#[test]
fn a_hem_that_does_not_cross_is_lengthened_as_it_was() {
    let mut unread = 0;
    for piece in [
        band(100.0, 100.0, 40.0),
        band(100.0, 130.0, 40.0),
        band(200.0, 190.0, 40.0),
        band(100.0, 90.0, 40.0),
    ] {
        for mm in [50.0, 150.0, 230.0, 500.0] {
            let Ok(long) = plain(&piece, mm, &[]) else {
                continue;
            };
            let share = long.edges[1].len_mm / piece.edges[1].len_mm;
            for fan in [None, Some(5.0), Some(PANEL), Some(90.0)] {
                let (same, done) = dropped(&piece, mm, fan, &[]);
                assert_eq!(done.narrow, share < HEM_NARROW_SHARE, "{mm}: {share}");
                if !done.narrow || fan.is_none() {
                    assert_eq!(same, long, "{mm} at {fan:?}");
                    assert_eq!(done.opened_deg, 0.0);
                    unread += 1;
                }
            }
        }
    }
    assert!(unread > 30, "{unread}");
}

#[test]
fn once_the_sides_are_parallel_the_lengthened_outline_is_one() {
    let piece = band(100.0, 90.0, 40.0);
    let (at, _) = dropped(&piece, 800.0, Some(1.0), &[]);
    for fan in [2.0, 10.0, PANEL, 45.0, 170.0] {
        assert_eq!(dropped(&piece, 800.0, Some(fan), &[]).0, at, "{fan}");
    }
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// A panel: sides that bend half way down, as over the hips.
#[derive(Debug, Clone)]
struct Panel {
    waist: f64,
    height: f64,
    /// How far each side leans outwards above its bend and below it, radians.
    left: [f64; 2],
    right: [f64; 2],
    /// How far the hem sags in the middle, mm, and its segments.
    sag: f64,
    segments: usize,
    fold: bool,
}

fn panels() -> impl Strategy<Value = Panel> {
    let side = || [-0.05..0.25_f64, -0.35..0.1_f64];
    (
        60.0..320.0_f64,
        25.0..260.0_f64,
        side(),
        side(),
        -4.0..10.0_f64,
        1..9_usize,
        prop::bool::weighted(0.3),
    )
        .prop_map(|(waist, height, left, right, sag, segments, fold)| Panel {
            waist,
            height,
            left: if fold { [0.0; 2] } else { left },
            right,
            sag,
            segments,
            fold,
        })
}

impl Panel {
    fn piece(&self) -> Option<PatternPiece> {
        let half = 0.5 * self.height;
        let out = |lean: [f64; 2]| [half * lean[0].tan(), half * (lean[0].tan() + lean[1].tan())];
        let (l, r) = (out(self.left), out(self.right));
        let (from, to) = (v(-l[1], self.height), v(self.waist + r[1], self.height));
        if to.x - from.x < 40.0 {
            return None;
        }
        let mut points = vec![v(0.0, 0.0), v(-l[0], half)];
        points.extend((0..self.segments).map(|k| {
            let t = k as f64 / self.segments as f64;
            from.lerp(to, t) + v(0.0, 4.0 * t * (1.0 - t) * self.sag)
        }));
        points.extend([to, v(self.waist + r[0], half), v(self.waist, 0.0)]);
        Some(piece_with(&points, [2, self.segments, 2, 1]))
    }

    fn centre(&self) -> Vec<Option<CentreKind>> {
        let fold = self.fold.then_some(CentreKind::Fold);
        vec![fold, None, None, None]
    }
}

/// The two sides continued by `mm` and turned until the angle between
/// their chords is `fan`, by trigonometry: the angle between them where
/// they arrive at the hem, degrees, above 0 where they part.
fn parts_at(piece: &PatternPiece, mm: f64, fan: f64) -> f64 {
    let left = piece.edge_points(0);
    let right = piece.edge_points(2);
    // Down each side, and how it arrives (the last 30 mm of it).
    let read = |line: [DVec2; 3]| {
        let mut left = 30.0_f64;
        let below = line[2].distance(line[1]);
        let back = if below >= left {
            line[2].lerp(line[1], left / below)
        } else {
            left -= below;
            line[1].lerp(line[0], (left / line[1].distance(line[0])).min(1.0))
        };
        let dir = (line[2] - back).normalize();
        (line[2] + mm * dir - line[0], dir)
    };
    let (l, r) = (
        read([left[0], left[1], left[2]]),
        read([right[2], right[1], right[0]]),
    );
    // Degrees from straight down, outwards on the right.
    let deg = |d: DVec2| d.x.atan2(d.y).to_degrees();
    let base = deg(r.0) - deg(l.0);
    deg(r.1) - deg(l.1) + (fan - base).max(0.0)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn a_panel_is_judged_as_it_is_cut(
        panel in panels(),
        mm in 20.0..1500.0_f64,
        fan in prop_oneof![1 => Just(None), 9 => (-10.0..100.0_f64).prop_map(Some)],
    ) {
        let Some(piece) = panel.piece() else {
            return Ok(());
        };
        let centre = panel.centre();
        let rigid = Rigid { centre: &centre, legs: &[], rise: &[] };
        let as_it_is = plain(&piece, mm, &centre);
        let (long, done) = dropped(&piece, mm, fan, &centre);

        // The same from workspaces that held other pieces.
        let (mut hem, mut opening) = (HemWorkspace::new(), SpreadWorkspace::new());
        let fold: Vec<bool> = centre.iter().map(Option::is_some).collect();
        let mut again = band(100.0, 90.0, 40.0);
        for from in [None, Some(&piece)] {
            if let Some(from) = from {
                again = from.clone();
            }
            let twice = drop_hem_fanned(
                &mut again, &FREE, &fold, HEM, mm, fan, rigid, &mut hem, &mut opening,
            );
            prop_assert!(from.is_none() || twice == done);
        }
        prop_assert_eq!(&again, &long);

        if done.opened_deg == 0.0 {
            match &as_it_is {
                Ok(plain) => prop_assert_eq!(&long, plain),
                Err(error) => {
                    prop_assert_eq!(done.done, Err(*error));
                    prop_assert_eq!(&long, &piece);
                }
            }
        }
        if done.done.is_err() {
            prop_assert_eq!(&long, &piece);
            // Refused: closed it crosses, and as cut its sides still come
            // together.
            if let Some(fan) = fan {
                let parts = parts_at(&piece, mm, fan);
                prop_assert!(parts < 0.1, "refused, its sides {} degrees apart", parts);
            }
            return Ok(());
        }
        prop_assert!(is_simple(&long.points), "the lengthened outline touches itself");
        for e in [0, 2] {
            let grew = length(long.edge_points(e)) - length(piece.edge_points(e));
            // A fold goes as far as the level: `mm` or more.
            if e == 2 || !panel.fold {
                prop_assert!((grew - mm).abs() < 1e-7, "side {}: {}", e, grew);
            }
            prop_assert!((long.edges[e].len_mm - length(long.edge_points(e))).abs() < 1e-7);
        }
        let waist = length(long.edge_points(3));
        prop_assert!((waist - panel.waist).abs() < 1e-7, "a waist of {}", waist);

        let Some(fan) = fan else {
            return Ok(());
        };
        let base = base_fan(&long, HEM, rigid, &mut opening).expect("a fan");
        if done.opened_deg > 0.0 {
            prop_assert!(done.narrow);
            prop_assert!(base <= fan + 2.0 * FAN_TOL_DEG, "{} for {}", base, fan);
        }
        match opened(&long, fan, &centre) {
            Ok((cut, spread)) => {
                prop_assert!(is_simple(&cut.points), "the piece as cut touches itself");
                let off = (spread.fan_deg - fan.max(base)).abs();
                prop_assert!(off <= 2.0 * FAN_TOL_DEG, "{} for {}", spread.fan_deg, fan);
            }
            // Refused by the opening, with its own reasons.
            Err(error) => prop_assert!(
                matches!(error, SpreadError::Turn | SpreadError::Ratio | SpreadError::Crossing
                    | SpreadError::NoPivot),
                "{}", error
            ),
        }
    }
}

/// The property is not empty: most of the panels that cross closed are cut
/// open, and hardly any of those is then refused by its opening.
#[test]
fn most_panels_that_cross_closed_are_cut_open() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::deterministic();
    let [mut crossed, mut cut, mut stuck] = [0_u32; 3];
    for _ in 0..2_000 {
        let panel = panels().new_tree(&mut runner).expect("a panel").current();
        let Some(piece) = panel.piece() else {
            continue;
        };
        let centre = panel.centre();
        if plain(&piece, 800.0, &centre).is_ok() {
            continue;
        }
        crossed += 1;
        let (long, done) = dropped(&piece, 800.0, Some(PANEL), &centre);
        if done.done.is_ok() {
            match opened(&long, PANEL, &centre) {
                Ok(_) => cut += 1,
                Err(_) => stuck += 1,
            }
        }
    }
    println!("{crossed} cross closed, {cut} are cut open, {stuck} are not opened");
    assert!(
        crossed > 300 && 10 * cut > 9 * crossed,
        "{cut} of {crossed}"
    );
}
