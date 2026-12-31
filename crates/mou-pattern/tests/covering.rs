//! A hem lengthened over a body that grows under it (`mou_pattern::fanned::drop_hem_covering`): at
//! every height the piece is as wide as it is asked to be, every side goes on by the drop, and where
//! nothing is asked, or the piece is wide enough, the bytes are those of `drop_hem_fanned`.

mod allowance_common;

use allowance_common::{SEAM, is_simple, piece_of};
use glam::DVec2;
use mou_pattern::fanned::{FannedDrop, HEM_COVER_TOL_MM, drop_hem_covering, drop_hem_fanned};
use mou_pattern::hem::{Cover, HemError, HemWorkspace, prolonged_mm};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::spread::{Rigid, SpreadWorkspace, spread_to_fan};
use proptest::prelude::*;

const NOBODY: RimKind = RimKind::Seam { region: 9 };
const HEM: u32 = 11;
const FREE: [bool; 4] = [false, true, false, true];
const SIDES: [bool; 4] = [true, false, true, false];
/// The hem is an arc drawn with chords: what it may lack of the width asked, mm.
const WIDTH_TOL_MM: f64 = 0.5;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn length(points: &[DVec2]) -> f64 {
    points.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// A bodice from the bust to the waist, `h` mm: level at both, its sides leaning in by the two angles,
/// degrees, over a hem of `hem` mm.
fn bodice(hem: f64, h: f64, lean: [f64; 2]) -> PatternPiece {
    let over = lean.map(|deg| h * deg.to_radians().tan());
    let points = [
        v(0.0, 0.0),
        v(over[0], h),
        v(over[0] + hem, h),
        v(over[0] + hem + over[1], 0.0),
    ];
    let mut piece = piece_of(&points, &[(1, SEAM), (1, NOBODY), (1, SEAM), (1, NOBODY)]);
    for (edge, curve) in piece.edges.iter_mut().zip([10, HEM, 12, 13]) {
        edge.curve = curve;
    }
    for rim in &mut piece.rim_at {
        *rim *= 16;
    }
    piece.label_at = 0.5 * (piece.bbox[0] + piece.bbox[1]);
    piece.label_room_mm = 1.0;
    piece
}

fn covering(
    piece: &PatternPiece,
    mm: f64,
    fan: Option<f64>,
    cover: Option<Cover<'_>>,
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
    let done = drop_hem_covering(
        &mut out,
        &FREE,
        &fold,
        HEM,
        mm,
        fan,
        cover,
        rigid,
        &mut hem,
        &mut opening,
    );
    (out, done)
}

fn plain(piece: &PatternPiece, mm: f64, fan: Option<f64>) -> (PatternPiece, FannedDrop) {
    let mut out = piece.clone();
    let (mut hem, mut opening) = (HemWorkspace::new(), SpreadWorkspace::new());
    let rigid = Rigid::default();
    let done = drop_hem_fanned(
        &mut out,
        &FREE,
        &[],
        HEM,
        mm,
        fan,
        rigid,
        &mut hem,
        &mut opening,
    );
    (out, done)
}

const fn sides(rate: f64) -> Cover<'static> {
    Cover {
        rate,
        moves: &SIDES,
    }
}

#[test]
fn a_waist_let_down_over_the_hips() {
    // Half the front of a blouse at size 38: 162 mm at the waist, the side leaning in by 25
    // degrees, the hips half as wide again 200 mm lower.
    let piece = bodice(162.0, 160.0, [0.0, 25.0]);
    let centre = [Some(CentreKind::Fold), None, None, None];
    let moves = [false, false, true, false];
    let rate = 0.5 / 200.0;
    let cover = Some(Cover {
        rate,
        moves: &moves,
    });
    let (was, _) = plain(&piece, 250.0, None);
    assert!(length(was.edge_points(1)) < 80.0, "the fault");
    let (long, done) = covering(&piece, 250.0, None, cover, &centre);
    assert!(done.done.is_ok() && done.covered && done.narrow, "{done:?}");
    let hem = length(long.edge_points(1));
    assert!((hem - 162.0 * 1.625).abs() < WIDTH_TOL_MM, "{hem}");
    // The fold goes on upright, the side as long as that of the piece it is sewn to.
    assert!(long.edge_points(0).iter().all(|p| p.x == 0.0));
    let [start, end] = prolonged_mm(&long, 2);
    assert!((start - 250.0).abs() < 1e-9 && end == 0.0, "{start}");
}

#[test]
fn a_side_that_may_not_move_stays() {
    let piece = bodice(200.0, 150.0, [10.0, 10.0]);
    let cover = Some(Cover {
        rate: 0.003,
        moves: &[],
    });
    let (long, done) = covering(&piece, 100.0, None, cover, &[]);
    assert!(!done.covered || done.done.is_ok());
    let (was, _) = plain(&piece, 100.0, None);
    assert_eq!(long.points, was.points, "as it was, for the verdict to say");

    // Sides that meet, and nothing that may move: refused as before, the piece untouched.
    let piece = bodice(60.0, 100.0, [20.0, 20.0]);
    let (same, done) = covering(&piece, 400.0, None, cover, &[]);
    assert_eq!(done.done, Err(HemError::Crossing));
    assert_eq!(same, piece);
    // With sides that may, they do not meet any more.
    let (long, done) = covering(&piece, 400.0, None, Some(sides(0.001)), &[]);
    assert!(done.done.is_ok() && is_simple(&long.points), "{done:?}");
}

#[test]
fn a_fan_that_is_enough_is_left_alone() {
    let piece = bodice(200.0, 150.0, [8.0, 8.0]);
    let ask = Some(sides(0.002));
    // The body asks for 280 mm at the hem.
    let (closed, done) = covering(&piece, 200.0, None, ask, &[]);
    assert!(done.covered);
    assert!(length(closed.edge_points(1)) >= 280.0 - HEM_COVER_TOL_MM);
    for (fan, enough) in [(60.0, true), (-14.0, false)] {
        let (cut, done) = covering(&piece, 200.0, Some(fan), ask, &[]);
        assert!(done.narrow, "the fan is read");
        assert_eq!(done.covered, !enough, "{fan}");
        if enough {
            assert_eq!(cut, plain(&piece, 200.0, Some(fan)).0);
        }
        // Opened to its fan it is long enough either way.
        let mut open = cut;
        let rigid = Rigid::default();
        spread_to_fan(&mut open, HEM, fan, rigid, &mut SpreadWorkspace::new()).expect("a fan");
        let hem = length(open.edge_points(1));
        assert!(hem >= 280.0 - WIDTH_TOL_MM, "{fan}: {hem}");
    }
}

proptest! {
    /// Whatever the sides, the piece is as wide as asked at the new hem and half way to it, each side
    /// goes on by the drop, what was traced does not move, and the outline does not cross itself.
    #[test]
    fn as_wide_as_the_body_at_every_height(
        hem in 80.0_f64..500.0,
        h in 60.0_f64..300.0,
        left in -25.0_f64..30.0,
        right in -25.0_f64..30.0,
        rate in -0.001_f64..0.003,
        mm in 5.0_f64..500.0,
    ) {
        // A bodice with something left of it at the top.
        prop_assume!(hem + h * (left.to_radians().tan() + right.to_radians().tan()) > 40.0);
        let piece = bodice(hem, h, [left, right]);
        let (long, done) = covering(&piece, mm, None, Some(sides(rate)), &[]);
        prop_assert!(done.done.is_ok(), "{done:?}");
        prop_assert!(is_simple(&long.points));
        let width = length(long.edge_points(1));
        let want = hem * (1.0 + rate * mm);
        prop_assert!(width >= want - WIDTH_TOL_MM, "{width} for {want}");
        let ends = [prolonged_mm(&long, 0)[1], prolonged_mm(&long, 2)[0]];
        prop_assert!(ends.iter().all(|end| (end - mm).abs() < 1e-9), "{ends:?}");
        for p in &piece.points {
            prop_assert!(long.points.contains(p) || (p.y - h).abs() < 1e-9, "{p}");
        }
        if done.covered {
            // Not much wider than it is asked to be (between a side that leans in and one that leans out
            // the last turn is not exact); let down by half as much it is wide enough there.
            prop_assert!(width <= 1.1 * want + WIDTH_TOL_MM, "{width} for {want}");
            let (half, _) = covering(&piece, 0.5 * mm, None, Some(sides(rate)), &[]);
            let there = length(half.edge_points(1));
            prop_assert!(there >= hem * (1.0 + 0.5 * rate * mm) - WIDTH_TOL_MM);
        } else {
            prop_assert_eq!(&long, &plain(&piece, mm, None).0);
        }
    }

    /// Nothing asked: `drop_hem_fanned`, to the bit.
    #[test]
    fn nothing_asked_nothing_changed(
        hem in 80.0_f64..500.0,
        left in -25.0_f64..30.0,
        right in -25.0_f64..30.0,
        mm in 0.0_f64..600.0,
        fan in prop::option::of(-10.0_f64..90.0),
    ) {
        let piece = bodice(hem, 150.0, [left, right]);
        let was = plain(&piece, mm, fan);
        prop_assert_eq!(&covering(&piece, mm, fan, None, &[]), &was);
        prop_assert_eq!(&covering(&piece, mm, fan, Some(sides(f64::NAN)), &[]), &was);
    }
}
