//! A piece on the fold (M3-T14, D49): the line it is folded along, its
//! other half, and its cutting line, on pieces made by hand.
//!
//! The test of every cutting line here is **folding**: the whole piece,
//! built from the half and its mirror image as an outline of its own with
//! no fold in it, gets its cutting line from the same code that has never
//! heard of folds; opened along the fold, the cutting line of the half must
//! be that one ([`opened`]). So the corners at the two ends of the fold are
//! what cutting the whole piece gives, and nothing is cut beyond the fold.

// a, b, h, p, q, w, x, y are the usual names of points and sizes; lengths
// made by hand are compared exactly.
#![allow(clippy::many_single_char_names, clippy::float_cmp)]

mod allowance_common;

use allowance_common::{
    GRID_TOL_MM, OPEN_CORNER_TOL_MM, OPEN_LINE_TOL_MM, SEAM, area, check, distance_to_line, inside,
    is_simple, open_tol, piece_of,
};
use glam::DVec2;
use mou_pattern::allowance::{AllowanceError, AllowanceWorkspace, Allowances, CutLine, cut_line};
use mou_pattern::hem::{HemWorkspace, drop_hem};
use mou_pattern::outline::{
    CentreKind, FOLD_STRAIGHT_TOL_MM, FoldError, FoldLine, PatternPiece, fold_line, unfolded,
};
use mou_pattern::piece::RimKind;
use proptest::prelude::*;

const FOLD: Option<CentreKind> = Some(CentreKind::Fold);

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A piece whose every segment is an edge of its own: the outline, open,
/// counter-clockwise as seen on the table.
fn polygon(points: &[DVec2]) -> PatternPiece {
    piece_of(points, &vec![(1, SEAM); points.len()])
}

/// `centre` for a piece of `edges` edges whose edges `folds` are on the
/// fold.
fn on_fold(edges: usize, folds: &[usize]) -> Vec<Option<CentreKind>> {
    (0..edges)
        .map(|e| folds.contains(&e).then_some(CentreKind::Fold))
        .collect()
}

/// Half a rectangle: the fold from the origin down, then the hem, the
/// side, the waist.
fn half_rectangle(w: f64, h: f64) -> PatternPiece {
    polygon(&[v(0.0, 0.0), v(0.0, h), v(w, h), v(w, 0.0)])
}

/// Half a skirt: the fold down its centre, a hem, a side that flares, a
/// waist.
fn half_trapezoid() -> PatternPiece {
    polygon(&[v(0.0, 0.0), v(0.0, 500.0), v(300.0, 500.0), v(200.0, 0.0)])
}

fn cut_of(
    piece: &PatternPiece,
    widths: &[f64],
    centre: &[Option<CentreKind>],
) -> Result<CutLine, AllowanceError> {
    let mut ws = AllowanceWorkspace::new();
    let mut cut = CutLine::new();
    let allowances = Allowances {
        widths,
        centre_x: f64::NAN,
        centre,
    };
    cut_line(piece, allowances, &mut ws, &mut cut).map(|()| cut)
}

/// The whole piece: `piece` from the end of its fold round to the start,
/// then its mirror image back, every segment an edge with the width of the
/// edge it is a segment of. For a piece whose fold is one stretch of its
/// outline, with no darts.
fn whole_of(
    piece: &PatternPiece,
    centre: &[Option<CentreKind>],
    widths: &[f64],
) -> (PatternPiece, Vec<f64>) {
    let fold = fold_line(piece, centre).expect("a fold").expect("a fold");
    let ring = piece.points.len() - 1;
    let edge_of = |q: usize| {
        piece
            .edges
            .iter()
            .position(|edge| (edge.line.start as usize..edge.line.end as usize - 1).contains(&q))
            .expect("a segment of an edge")
    };
    let (from, to) = (fold.at[1] as usize, fold.at[0] as usize);
    let steps = (to + ring - from) % ring;
    let mut points = Vec::new();
    let mut wide = Vec::new();
    for k in 0..steps {
        let q = (from + k) % ring;
        points.push(piece.points[q]);
        wide.push(widths[edge_of(q)]);
    }
    points.push(piece.points[to]);
    let mut other = Vec::new();
    assert_eq!(unfolded(piece, centre, &mut other), Ok(Some(fold)));
    points.extend_from_slice(&other[1..other.len() - 1]);
    wide.extend(wide.clone().into_iter().rev());
    (polygon(&points), wide)
}

/// Checks that nothing of the cutting line `cut` of `piece` is beyond its
/// fold (exactly, for an upright fold), and that [`CutLine::fold`] is the
/// stretch of it on the fold: all of the fold of the seam line, to the
/// grid, and whatever the margins at its ends add.
fn on_one_side(what: &str, piece: &PatternPiece, centre: &[Option<CentreKind>], cut: &CutLine) {
    let fold = fold_line(piece, centre).expect("a fold").expect("a fold");
    let upright = fold.ends[0].x == fold.ends[1].x;
    let slack = if upright { 0.0 } else { 1e-9 };
    for &p in &cut.points {
        assert!(
            fold.beyond(p) <= slack,
            "{what}: {p} of the cutting line is beyond the fold by {}",
            fold.beyond(p)
        );
    }
    let [first, last] = cut.fold.expect("the stretch on the fold");
    let dir = fold.dir();
    let along = |p: DVec2| (p - fold.ends[0]).dot(dir);
    assert!(fold.beyond(first).abs() <= slack && fold.beyond(last).abs() <= slack);
    assert!(
        along(first) <= GRID_TOL_MM && along(last) >= along(fold.ends[1]) - GRID_TOL_MM,
        "{what}: {first} to {last} on the fold {:?}",
        fold.ends
    );
    assert!(cut.points.contains(&first) && cut.points.contains(&last));
    for &p in &cut.points {
        if fold.beyond(p).abs() <= slack {
            assert!(
                along(p) >= along(first) && along(p) <= along(last),
                "{what}"
            );
        }
    }
}

/// Checks the cutting line `cut` of `piece` on the fold by opening it: see
/// the top of the file. For an upright fold: what is a hem is told by
/// where down is, and only then is the other half the image of this one.
fn opened(
    what: &str,
    piece: &PatternPiece,
    centre: &[Option<CentreKind>],
    widths: &[f64],
    cut: &CutLine,
) {
    on_one_side(what, piece, centre, cut);
    let fold = fold_line(piece, centre).expect("a fold").expect("a fold");

    let (whole, wide) = whole_of(piece, centre, widths);
    let whole_cut = cut_of(&whole, &wide, &[]).unwrap_or_else(|e| panic!("{what}: whole: {e}"));
    check(&format!("{what}, whole"), &whole, &wide, &whole_cut);
    let other: Vec<DVec2> = cut.points.iter().map(|&p| fold.mirror(p)).collect();
    // The half and its image are on the cutting line of the whole, apart
    // from the fold, which is inside it.
    for (line, name) in [(&cut.points, "half"), (&other, "image")] {
        for (k, w) in line.windows(2).enumerate() {
            let on_the_fold = fold.beyond(w[0]).abs() <= 1e-9 && fold.beyond(w[1]).abs() <= 1e-9;
            if on_the_fold {
                continue;
            }
            for t in [0.0, 0.5, 1.0] {
                let p = w[0].lerp(w[1], t);
                let off = distance_to_line(&whole_cut.points, p);
                let tol = open_tol(line, k, t);
                assert!(
                    off <= tol,
                    "{what}: {p} of the {name} is {off} mm from the cutting line of the whole, \
                     more than {tol}"
                );
            }
        }
    }
    // And they hold as much: so the cutting line of the whole is the half
    // and its image, and nothing else that has an area. (Not compared
    // point by point: where a margin is cut along the line of another,
    // the sliver that seals its end may stick out of what is left of it, a
    // hair two microns wide, as it did before there were folds; and the
    // slivers of the half are not where those of the whole are.)
    let (half, both) = (area(&cut.points), area(&whole_cut.points));
    assert!(
        (2.0 * half - both).abs() <= 0.5 + 1e-6 * both,
        "{what}: {half} mm² a half, {both} mm² the whole"
    );
}

/// The cutting line of `piece` on the fold, checked by itself and opened.
fn folded(
    what: &str,
    piece: &PatternPiece,
    centre: &[Option<CentreKind>],
    widths: &[f64],
) -> CutLine {
    let cut = cut_of(piece, widths, centre).unwrap_or_else(|e| panic!("{what}: {e}"));
    assert_eq!(cut.points.first(), cut.points.last(), "{what}: closed");
    assert!(is_simple(&cut.points), "{what}: not simple");
    assert!(cut.signed_area() < 0.0, "{what}: wound the wrong way");
    opened(what, piece, centre, widths, &cut);
    cut
}

/// The corners of a closed polyline as a set, to the tolerance of the grid.
fn has_corners(what: &str, line: &[DVec2], corners: &[DVec2]) {
    assert_eq!(line.len() - 1, corners.len(), "{what}: {line:?}");
    for &corner in corners {
        assert!(
            line.iter().any(|p| p.distance(corner) <= GRID_TOL_MM),
            "{what}: no corner at {corner} in {line:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// The line of the fold and the other half
// ---------------------------------------------------------------------------

#[test]
fn half_a_rectangle_unfolds_into_the_rectangle() {
    let piece = half_rectangle(200.0, 400.0);
    let centre = on_fold(4, &[0]);
    let fold = fold_line(&piece, &centre)
        .expect("straight")
        .expect("a fold");
    assert_eq!(fold.edges, [0, 0]);
    assert_eq!(fold.ends, [v(0.0, 0.0), v(0.0, 400.0)]);
    assert_eq!(fold.at, [0, 1]);
    assert_eq!(fold.dir(), v(0.0, 1.0));
    assert_eq!(fold.beyond(v(-3.0, 77.0)), 3.0);
    assert_eq!(fold.mirror(v(12.5, 77.0)), v(-12.5, 77.0));
    assert_eq!(fold.mirror(v(0.0, 77.0)), v(0.0, 77.0));

    // Into a buffer that held something else: the same.
    let mut other = vec![v(9.0, 9.0); 7];
    assert_eq!(unfolded(&piece, &centre, &mut other), Ok(Some(fold)));
    assert_eq!(
        other,
        [v(0.0, 0.0), v(-200.0, 0.0), v(-200.0, 400.0), v(0.0, 400.0)]
    );
    let room = other.capacity();
    assert_eq!(unfolded(&piece, &centre, &mut other), Ok(Some(fold)));
    assert_eq!(other.capacity(), room);
}

#[test]
fn only_a_fold_is_a_fold() {
    let piece = half_rectangle(200.0, 400.0);
    let mut other = vec![v(1.0, 1.0)];
    for centre in [
        vec![],
        vec![None; 4],
        vec![Some(CentreKind::Seam), None, None, None],
        vec![Some(CentreKind::Open), None, Some(CentreKind::Seam), None],
    ] {
        assert_eq!(fold_line(&piece, &centre), Ok(None));
        assert_eq!(unfolded(&piece, &centre, &mut other), Ok(None));
        assert_eq!(other.len(), 0);
        // And the cutting line is that of a piece with no centre, to the bit.
        let widths = [10.0, 30.0, 10.0, 15.0];
        let cut = cut_of(&piece, &widths, &centre).expect("a cutting line");
        assert_eq!(cut, cut_of(&piece, &widths, &[]).expect("a cutting line"));
        assert_eq!(cut.fold, None);
    }
}

#[test]
fn a_piece_that_cannot_be_folded_says_why() {
    let refused =
        |what: &str, piece: &PatternPiece, centre: &[Option<CentreKind>], why: FoldError| {
            assert_eq!(fold_line(piece, centre), Err(why), "{what}");
            let mut other = vec![v(1.0, 1.0)];
            assert_eq!(unfolded(piece, centre, &mut other), Err(why), "{what}");
            assert_eq!(other.len(), 0, "{what}");
            if piece.points.iter().any(|p| p.is_nan()) {
                // The cutting line has its own word for that.
                return;
            }
            let widths = vec![10.0; piece.edges.len()];
            let mut ws = AllowanceWorkspace::new();
            let mut cut = cut_of(&half_rectangle(50.0, 50.0), &[10.0; 4], &[]).expect("a line");
            let allowances = Allowances {
                widths: &widths,
                centre_x: 0.0,
                centre,
            };
            assert_eq!(
                cut_line(piece, allowances, &mut ws, &mut cut),
                Err(AllowanceError::Fold(why)),
                "{what}"
            );
            assert!(cut.is_empty() && cut.fold.is_none(), "{what}");
        };
    let rectangle = half_rectangle(200.0, 400.0);
    // Not one kind for each edge.
    let kinds = FoldError::Kinds { edges: 4, kinds: 3 };
    refused("three kinds", &rectangle, &[FOLD, None, None], kinds);
    // A centre that bows by a hundredth of a millimetre.
    let bowed = polygon(&[
        v(0.0, 0.0),
        v(0.01, 200.0),
        v(0.0, 400.0),
        v(200.0, 400.0),
        v(200.0, 0.0),
    ]);
    refused("bowed", &bowed, &on_fold(5, &[0, 1]), FoldError::Bent);
    // The centre front and the centre back of one piece: two folds.
    refused(
        "two folds",
        &rectangle,
        &on_fold(4, &[0, 2]),
        FoldError::Bent,
    );
    // Two stretches in one line, the second walked back.
    let back = polygon(&[
        v(0.0, 0.0),
        v(0.0, 100.0),
        v(50.0, 150.0),
        v(0.0, 200.0),
        v(0.0, 120.0),
        v(-80.0, 300.0),
        v(200.0, 300.0),
        v(200.0, 0.0),
    ]);
    refused("back", &back, &on_fold(8, &[0, 3]), FoldError::Bent);
    // A hem that swings past the line of the fold.
    let across = polygon(&[
        v(0.0, 0.0),
        v(0.0, 300.0),
        v(-50.0, 400.0),
        v(200.0, 400.0),
        v(200.0, 0.0),
    ]);
    refused("across", &across, &on_fold(5, &[0]), FoldError::Across);
    // The lip of a dart is not on the centre.
    let lips = piece_of(
        &[v(0.0, 0.0), v(0.0, 400.0), v(200.0, 400.0), v(200.0, 0.0)],
        &[(1, RimKind::Dart), (1, SEAM), (1, SEAM), (1, SEAM)],
    );
    refused("a lip", &lips, &on_fold(4, &[0]), FoldError::Malformed);
    // Not a number.
    let mut broken = half_rectangle(200.0, 400.0);
    broken.points[2].x = f64::NAN;
    refused("nan", &broken, &on_fold(4, &[0]), FoldError::Malformed);
    // A fold of no length.
    let mut point = half_rectangle(200.0, 400.0);
    point.points[1] = point.points[0];
    assert_eq!(
        fold_line(&point, &on_fold(4, &[0])),
        Err(FoldError::Malformed)
    );
    // No outline at all.
    let empty = PatternPiece::new();
    assert_eq!(fold_line(&empty, &[]), Ok(None));
    assert_eq!(
        fold_line(&empty, &[FOLD]),
        Err(FoldError::Kinds { edges: 0, kinds: 1 })
    );
}

// ---------------------------------------------------------------------------
// The cutting line
// ---------------------------------------------------------------------------

#[test]
fn half_a_rectangle_is_cut_along_the_fold() {
    let piece = half_rectangle(200.0, 400.0);
    let centre = on_fold(4, &[0]);
    // The width of the fold is not read.
    let widths = [25.0, 30.0, 10.0, 15.0];
    let cut = folded("rectangle", &piece, &centre, &widths);
    has_corners(
        "rectangle",
        &cut.points,
        &[
            v(0.0, -15.0),
            v(0.0, 430.0),
            v(210.0, 430.0),
            v(210.0, -15.0),
        ],
    );
    check("rectangle", &piece, &[0.0, 30.0, 10.0, 15.0], &cut);
    let [first, last] = cut.fold.expect("on the fold");
    assert_eq!((first.x, last.x), (0.0, 0.0));
    assert!((first.y + 15.0).abs() <= GRID_TOL_MM && (last.y - 430.0).abs() <= GRID_TOL_MM);
    for other in [0.0, f64::NAN, 80.0] {
        let same = cut_of(&piece, &[other, 30.0, 10.0, 15.0], &centre).expect("a line");
        assert_eq!(same, cut);
    }
    // No margins at all: the seam line itself, and its fold.
    let bare = cut_of(&piece, &[0.0; 4], &centre).expect("a line");
    assert_eq!(bare.points, piece.points);
    assert_eq!(bare.fold, Some([v(0.0, 0.0), v(0.0, 400.0)]));
}

#[test]
fn the_same_wherever_the_piece_is_and_however_it_is_turned() {
    let centre = on_fold(4, &[0]);
    let widths = [0.0, 30.0, 10.0, 10.0];
    let upright = folded("upright", &half_trapezoid(), &centre, &widths);
    for (turn, shift) in [
        (0.0_f64, v(137.25, -40.5)),
        (0.05, v(0.0, 0.0)),
        (-0.11, v(55.0, 80.0)),
        (-1.1, v(55.0, 80.0)),
        (std::f64::consts::FRAC_PI_2, v(10.0, 10.0)),
        (3.0, v(-300.0, 20.0)),
    ] {
        let turned: Vec<DVec2> = half_trapezoid().points[..4]
            .iter()
            .map(|&p| DVec2::from_angle(turn).rotate(p) + shift)
            .collect();
        let piece = polygon(&turned);
        let what = format!("turned by {turn}");
        let cut = cut_of(&piece, &widths, &centre).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(is_simple(&cut.points), "{what}");
        on_one_side(&what, &piece, &centre, &cut);
        // A hem is told by where down is: a piece that is not turned much
        // has the same hem, and its cutting line is the same one, turned.
        if turn.abs() < 0.2 {
            for &p in &cut.points {
                let back = DVec2::from_angle(-turn).rotate(p - shift);
                let off = distance_to_line(&upright.points, back);
                assert!(off <= GRID_TOL_MM, "{what}: {back} is {off} mm off");
            }
            assert!(
                (area(&cut.points) - area(&upright.points)).abs() <= 0.1,
                "{what}"
            );
        }
    }
}

#[test]
fn half_a_skirt_with_a_hem_is_cut_as_the_whole_skirt() {
    let piece = half_trapezoid();
    let centre = on_fold(4, &[0]);
    let widths = [0.0, 30.0, 10.0, 10.0];
    let cut = folded("trapezoid", &piece, &centre, &widths);
    // The margin of the hem runs square to the fold, to the fold; that of
    // the waist too.
    assert!(
        cut.points
            .iter()
            .any(|p| p.distance(v(0.0, 530.0)) <= GRID_TOL_MM)
    );
    assert!(
        cut.points
            .iter()
            .any(|p| p.distance(v(0.0, -10.0)) <= GRID_TOL_MM)
    );
    // At the side the hem is turned up as it was: the same line as with a
    // centre that is only an edge without a margin, away from the fold.
    let plain = cut_of(&piece, &widths, &[]).expect("a line");
    for &p in &plain.points {
        if p.x > 50.0 {
            assert!(distance_to_line(&cut.points, p) <= GRID_TOL_MM, "{p}");
        }
    }
    // A hem that is not square to the fold: a point down, a point up.
    for (rise, name) in [(60.0, "point down"), (-60.0, "point up")] {
        let piece = polygon(&[
            v(0.0, 0.0),
            v(0.0, 500.0),
            v(300.0, 500.0 - rise),
            v(200.0, 0.0),
        ]);
        let cut = folded(name, &piece, &centre, &widths);
        // All the margin of the hem is there at the fold: the line of the
        // margin meets the fold `30 / cos` below the corner.
        let slope = (rise / 300.0_f64).atan();
        let low = v(0.0, 500.0 + 30.0 / slope.cos());
        assert!(
            cut.points.iter().any(|p| p.distance(low) <= GRID_TOL_MM),
            "{name}: {low} in {:?}",
            cut.points
        );
    }
}

#[test]
fn the_edges_next_to_the_fold_reach_it_or_stop_at_it() {
    let widths5 = [0.0, 10.0, 10.0, 10.0, 10.0];
    // A neckline that leaves the fold at 45°: an obtuse corner.
    let neck = polygon(&[
        v(0.0, 100.0),
        v(0.0, 400.0),
        v(200.0, 400.0),
        v(200.0, 0.0),
        v(100.0, 0.0),
    ]);
    let cut = folded("V neck", &neck, &on_fold(5, &[0]), &widths5);
    // The line of its margin comes down to the fold `10 √2` above the
    // corner, and stops there.
    let meet = v(0.0, 100.0 - 10.0 * std::f64::consts::SQRT_2);
    assert!(cut.points.iter().any(|p| p.distance(meet) <= GRID_TOL_MM));
    // A yoke that comes to the fold at a point of 60°.
    let yoke = polygon(&[
        v(0.0, 0.0),
        v(0.0, 300.0),
        v(200.0, 300.0 - 200.0 / 3.0_f64.sqrt()),
        v(200.0, 0.0),
    ]);
    let cut = folded("yoke", &yoke, &on_fold(4, &[0]), &[0.0, 10.0, 10.0, 10.0]);
    // The tip of the mitre of the whole piece: on the fold, `10 / sin 60°`
    // below the corner.
    let tip = v(0.0, 300.0 + 10.0 / (60.0_f64).to_radians().sin());
    assert!(cut.points.iter().any(|p| p.distance(tip) <= GRID_TOL_MM));
    // A sharp point, 23° on the whole piece: cut square across the fold, a
    // margin from the corner.
    let sharp = polygon(&[v(0.0, 0.0), v(0.0, 300.0), v(60.0, 0.0)]);
    let cut = folded("sharp", &sharp, &on_fold(3, &[0]), &[0.0, 10.0, 10.0]);
    let [_, last] = cut.fold.expect("on the fold");
    assert!((last.y - 310.0).abs() <= GRID_TOL_MM, "{last}");
    // An edge that goes on almost along the fold, leaning into the piece.
    let lean = polygon(&[
        v(0.0, 100.0),
        v(0.0, 400.0),
        v(200.0, 400.0),
        v(200.0, 0.0),
        v(15.0, 0.0),
    ]);
    folded("lean", &lean, &on_fold(5, &[0]), &widths5);
    // Margins of every size next to the fold, none on the others.
    for wide in [0.5, 3.0, 40.0, 100.0] {
        let what = format!("{wide} mm");
        folded(
            &what,
            &half_trapezoid(),
            &on_fold(4, &[0]),
            &[0.0, wide, 0.0, wide],
        );
        folded(
            &what,
            &neck,
            &on_fold(5, &[0]),
            &[0.0, wide, wide, 0.0, wide],
        );
    }
}

#[test]
fn a_margin_far_from_the_fold_does_not_cross_it() {
    // A hook: the piece comes back towards the line of the fold below its
    // end, 5 mm from it, with a margin of 20 on that edge.
    let piece = polygon(&[
        v(0.0, 0.0),
        v(0.0, 200.0),
        v(100.0, 200.0),
        v(100.0, 300.0),
        v(5.0, 300.0),
        v(5.0, 400.0),
        v(250.0, 400.0),
        v(250.0, 0.0),
    ]);
    let centre = on_fold(8, &[0]);
    let widths = [0.0, 10.0, 10.0, 10.0, 20.0, 10.0, 10.0, 10.0];
    let cut = cut_of(&piece, &widths, &centre).expect("a line");
    assert!(is_simple(&cut.points));
    assert!(cut.points.iter().all(|p| p.x >= 0.0), "{:?}", cut.points);
    // The margin is there up to the fold, and the seam line is inside.
    assert!(inside(&cut.points, v(2.0, 350.0)));
    assert!(cut.points.iter().any(|p| p.x == 0.0 && p.y > 300.0));
    let [first, last] = cut.fold.expect("on the fold");
    assert!((first.y + 10.0).abs() <= GRID_TOL_MM, "{first}");
    assert!((last.y - 410.0).abs() <= GRID_TOL_MM, "{last}");
}

#[test]
fn a_dart_that_opens_on_the_fold_is_not_capped() {
    // The centre in two stretches, and between them a dart across it.
    let piece = piece_of(
        &[
            v(0.0, 0.0),
            v(0.0, 190.0),
            v(80.0, 200.0),
            v(0.0, 210.0),
            v(0.0, 400.0),
            v(200.0, 400.0),
            v(200.0, 0.0),
        ],
        &[
            (1, SEAM),
            (1, RimKind::Dart),
            (1, RimKind::Dart),
            (1, SEAM),
            (1, SEAM),
            (1, SEAM),
            (1, SEAM),
        ],
    );
    let centre = on_fold(7, &[0, 3]);
    let fold = fold_line(&piece, &centre)
        .expect("straight")
        .expect("a fold");
    assert_eq!(fold.edges, [0, 3]);
    assert_eq!(fold.ends, [v(0.0, 0.0), v(0.0, 400.0)]);
    // The other half is the outside of the piece: the dart is inside the
    // whole.
    let mut other = Vec::new();
    assert_eq!(unfolded(&piece, &centre, &mut other), Ok(Some(fold)));
    assert_eq!(
        other,
        [v(0.0, 0.0), v(-200.0, 0.0), v(-200.0, 400.0), v(0.0, 400.0)]
    );
    let widths = [0.0, 0.0, 0.0, 0.0, 10.0, 10.0, 10.0];
    let cut = cut_of(&piece, &widths, &centre).expect("a line");
    assert_eq!(cut.darts.len(), 0);
    has_corners(
        "dart on the fold",
        &cut.points,
        &[
            v(0.0, -10.0),
            v(0.0, 410.0),
            v(210.0, 410.0),
            v(210.0, -10.0),
        ],
    );
    // One stretch only on the fold, and the dart next to an edge with a
    // margin: capped as any dart, and cut along the fold.
    let centre = on_fold(7, &[0]);
    let widths = [0.0, 0.0, 0.0, 10.0, 10.0, 10.0, 10.0];
    let cut = cut_of(&piece, &widths, &centre).expect("a line");
    assert!(is_simple(&cut.points));
    assert!(cut.points.iter().all(|p| p.x >= 0.0));
    assert_eq!(cut.darts.len(), 1);
}

// ---------------------------------------------------------------------------
// A lengthened hem
// ---------------------------------------------------------------------------

#[test]
fn a_hem_lengthened_next_to_the_fold_keeps_the_fold_straight() {
    let centre = on_fold(4, &[0]);
    let widths = [0.0, 30.0, 10.0, 10.0];
    // The fold is free (nothing is sewn to it), the hem too; the side and
    // the waist are sewn.
    let free = [true, true, false, false];
    // Anywhere on the table, also where a coordinate is not a round number,
    // and the other way up (a piece whose outline comes up the fold from
    // the hem): the fold stays upright to the bit. The direction an edge
    // arrives with is found by weighing two of its points, which rounds a
    // coordinate that the two share: `bites` counts the cases where it
    // does.
    let mut bites = 0;
    let x = 209.445_495_869_975_76;
    for h in [334.327_702_820_963_7, 211.3, 97.7, 500.0, 123.456, 271.828] {
        for up in [false, true] {
            let mut points = vec![v(0.0, 0.0), v(0.0, h), v(300.0, h), v(200.0, 0.0)];
            if up {
                // Mirrored left to right and walked the other way: the
                // fold on the right, from the hem up.
                points = points.iter().rev().map(|p| v(-p.x, p.y)).collect();
            }
            let placed: Vec<DVec2> = points
                .iter()
                .map(|&p| p + v(x, 48.758_398_778_898_88))
                .collect();
            let mut piece = polygon(&placed);
            let fold_edge = if up { 2 } else { 0 };
            let was = piece.edge_points(fold_edge).to_vec();
            assert_eq!(was[0].x, was[1].x);
            let share = 30.0 / h;
            bites += usize::from(x * (1.0 - share) + x * share != x);
            let mut ws = HemWorkspace::new();
            let done = drop_hem(&mut piece, &[true; 4], 1, 50.0, &mut ws).expect("lengthened");
            assert!(done.hems == 1 && done.prolonged == 2, "{done:?}");
            let line = piece.edge_points(fold_edge);
            assert_eq!(line.len(), 3);
            assert!(
                line.iter().all(|p| p.x.to_bits() == was[0].x.to_bits()),
                "{h}: {line:?}"
            );
            assert!((piece.edges[fold_edge].len_mm - h - 50.0).abs() <= 1e-9);
        }
    }
    assert!(bites > 0, "no case where the weighing rounds");
    for mm in [0.5, 50.0, 400.0, 1500.0] {
        let mut piece = half_trapezoid();
        let mut ws = HemWorkspace::new();
        let done = drop_hem(&mut piece, &free, 1, mm, &mut ws).expect("lengthened");
        assert_eq!((done.hems, done.prolonged), (1, 2), "{mm}");
        // The fold goes on straight down, by exactly that much.
        assert_eq!(
            piece.edge_points(0),
            [v(0.0, 0.0), v(0.0, 500.0), v(0.0, 500.0 + mm)]
        );
        assert_eq!(piece.edges[0].len_mm, 500.0 + mm);
        let fold = fold_line(&piece, &centre)
            .expect("straight")
            .expect("a fold");
        assert_eq!(fold.ends, [v(0.0, 0.0), v(0.0, 500.0 + mm)]);
        // The side goes on as it slants, by as much.
        let side = (v(300.0, 500.0) - v(200.0, 0.0)).normalize();
        let low = piece.edge_points(2)[0];
        assert!(
            low.distance(v(300.0, 500.0) + mm * side) <= 1e-9,
            "{mm}: {low}"
        );
        let what = format!("lengthened by {mm}");
        let cut = folded(&what, &piece, &centre, &widths);
        let [_, last] = cut.fold.expect("on the fold");
        assert!(
            last.x == 0.0 && last.y >= 500.0 + mm + 30.0 - GRID_TOL_MM,
            "{what}"
        );
    }
    // Turned on the table: the fold is no longer upright to the bit, and
    // is still a line.
    for turn in [0.2_f64, -0.35] {
        let turned: Vec<DVec2> = half_trapezoid().points[..4]
            .iter()
            .map(|&p| DVec2::from_angle(turn).rotate(p))
            .collect();
        let mut piece = polygon(&turned);
        let mut ws = HemWorkspace::new();
        drop_hem(&mut piece, &free, 1, 400.0, &mut ws).expect("lengthened");
        let fold = fold_line(&piece, &centre)
            .expect("straight")
            .expect("a fold");
        assert!((fold.ends[0].distance(fold.ends[1]) - 900.0).abs() <= 1e-9);
        let cut = cut_of(&piece, &widths, &centre).expect("a line");
        assert!(is_simple(&cut.points));
        on_one_side("turned and lengthened", &piece, &centre, &cut);
    }
}

// ---------------------------------------------------------------------------
// Any half
// ---------------------------------------------------------------------------

/// Half a piece: the fold from the origin down by `h`, and `spokes` round
/// the middle of it, each an angle from straight down and a distance.
fn half_of(h: f64, spokes: &[(f64, f64)]) -> Vec<DVec2> {
    let middle = v(0.0, 0.5 * h);
    let mut points = vec![v(0.0, 0.0), v(0.0, h)];
    points.extend(
        spokes
            .iter()
            .map(|&(angle, reach)| middle + reach * v(angle.sin(), angle.cos())),
    );
    points
}

fn halves() -> impl Strategy<Value = (Vec<DVec2>, Vec<f64>)> {
    (3usize..9, 80.0..600.0_f64)
        .prop_flat_map(|(count, h)| {
            (
                Just(h),
                proptest::collection::vec((0.05..0.95_f64, 60.0..400.0_f64), count),
                proptest::collection::vec(
                    prop_oneof![Just(0.0), 1.0..45.0_f64, Just(10.0)],
                    count + 2,
                ),
            )
        })
        .prop_map(|(h, spokes, widths)| {
            // Angles that grow from the foot of the fold round to its head,
            // each in its own share of the half turn.
            let count = spokes.len();
            #[allow(clippy::cast_precision_loss)]
            let spokes: Vec<(f64, f64)> = spokes
                .iter()
                .enumerate()
                .map(|(k, &(share, reach))| {
                    let angle = std::f64::consts::PI * (k as f64 + share) / count as f64;
                    (angle.clamp(0.02, std::f64::consts::PI - 0.02), reach)
                })
                .collect();
            (half_of(h, &spokes), widths)
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    /// The other half and the piece make one simple polygon, the same on
    /// both sides of the fold.
    #[test]
    fn the_two_halves_make_a_simple_symmetric_whole(
        (points, _) in halves(),
        turn in prop_oneof![Just(0.0), -3.1..3.1_f64],
        shift in (-500.0..500.0_f64, -500.0..500.0_f64),
    ) {
        let placed: Vec<DVec2> = points
            .iter()
            .map(|&p| DVec2::from_angle(turn).rotate(p) + DVec2::from(shift))
            .collect();
        let piece = polygon(&placed);
        let centre = on_fold(piece.edges.len(), &[0]);
        let mut other = vec![v(3.0, 3.0)];
        let fold = unfolded(&piece, &centre, &mut other)
            .expect("straight")
            .expect("a fold");
        prop_assert_eq!(fold.ends, [placed[0], placed[1]]);
        prop_assert_eq!((other[0], other[other.len() - 1]), (placed[0], placed[1]));
        prop_assert_eq!(other.len(), placed.len());
        // The whole: from the end of the fold round to its start, and back
        // along the other half.
        let mut whole: Vec<DVec2> = placed[1..].to_vec();
        whole.extend_from_slice(&other[..other.len() - 1]);
        whole.push(placed[1]);
        prop_assert!(is_simple(&whole), "{:?}", whole);
        let shoelace: f64 = whole.windows(2).map(|w| w[0].perp_dot(w[1])).sum();
        prop_assert!(shoelace < 0.0, "wound as the outline");
        prop_assert!((area(&whole) - 2.0 * area(&piece.points)).abs() <= 1e-6 * area(&whole));
        // Every point has its image, and no point is nearer to the fold
        // than its image is: mirrored twice it is itself.
        for (k, &p) in placed.iter().enumerate().skip(2) {
            let image = other[placed.len() - k];
            prop_assert!(fold.mirror(p).distance(image) <= 1e-9);
            prop_assert!(fold.mirror(image).distance(p) <= 1e-9);
            prop_assert!((fold.beyond(p) + fold.beyond(image)).abs() <= 1e-9);
            prop_assert!(fold.beyond(p) <= FOLD_STRAIGHT_TOL_MM);
            if turn == 0.0 {
                // Upright: only x changes.
                prop_assert_eq!(image.y.to_bits(), p.y.to_bits());
            }
        }
    }

    /// Opened along the fold, the cutting line of any half is the cutting
    /// line of the whole piece, and nothing of it is beyond the fold.
    #[test]
    fn any_half_is_cut_as_its_whole(
        (points, widths) in halves(),
        shift in (-300.0..300.0_f64, -300.0..300.0_f64),
    ) {
        let placed: Vec<DVec2> = points.iter().map(|&p| p + DVec2::from(shift)).collect();
        let piece = polygon(&placed);
        let centre = on_fold(piece.edges.len(), &[0]);
        match cut_of(&piece, &widths, &centre) {
            Ok(cut) => {
                prop_assert!(is_simple(&cut.points));
                // The whole may be refused where the half is not: two of
                // its margins meet in a point across the fold.
                let (whole, wide) = whole_of(&piece, &centre, &widths);
                if cut_of(&whole, &wide, &[]).is_ok() {
                    opened("any half", &piece, &centre, &widths, &cut);
                }
                // The same again, from a workspace that has cut something
                // else.
                let mut ws = AllowanceWorkspace::new();
                let mut again = cut_of(&half_trapezoid(), &[0.0, 30.0, 10.0, 10.0], &[])
                    .expect("a line");
                let other = half_trapezoid();
                let allowances = |widths, centre| Allowances { widths, centre_x: f64::NAN, centre };
                let first = allowances(&[5.0; 4], &[]);
                cut_line(&other, first, &mut ws, &mut again).expect("a line");
                let same = allowances(&widths, &centre);
                cut_line(&piece, same, &mut ws, &mut again).expect("a line");
                prop_assert_eq!(again, cut);
            }
            Err(error) => prop_assert_eq!(error, AllowanceError::Pinched),
        }
    }
}

/// The case that `any_half_is_cut_as_its_whole` found against a tolerance
/// of 3 microns for every point. The edge that comes to the head of the
/// fold leans over it by 15° with a margin of 44 mm, and the edge before it
/// has none: on the whole piece the margin of its image reaches into this
/// half and leaves the piece across that edge, at 15° to it, under the
/// sliver that seals the end of its strip; on the half there is no sliver.
/// The corner where it leaves is 3.1 microns along the edge from where the
/// whole has it: `SEAL_MM cos 30° / sin 15°`.
#[test]
fn a_margin_that_leaves_the_piece_at_a_grazing_angle_opens_as_the_whole() {
    let shift = v(-287.297_241_088_031_2, 146.296_405_914_789_43);
    let points: Vec<DVec2> = [
        v(0.0, 0.0),
        v(0.0, 169.321_929_826_760_74),
        v(1.199_920_001_599_985, 144.648_965_313_375_04),
        v(24.044_929_986_188_457, 139.632_242_340_408_54),
        v(43.251_215_802_175_125, 126.246_206_666_118_52),
        v(55.872_896_085_528_21, 106.529_194_906_129_36),
        v(59.988_434_428_923_89, 83.482_943_365_742_68),
        v(54.971_277_427_028_156, 60.616_034_927_191_92),
        v(77.746_300_636_983_76, -10.012_751_019_108_407),
        v(2.924_644_890_494_715_5, -10.687_272_069_213_762),
    ]
    .iter()
    .map(|&p| p + shift)
    .collect();
    let mut widths = [0.0; 10];
    widths[9] = 43.627_887_125_784_57;
    let piece = polygon(&points);
    let centre = on_fold(10, &[0]);
    let cut = folded("grazing", &piece, &centre, &widths);
    // The corner is where it was found, and farther from the whole than
    // any line of the half is from its own.
    let (whole, wide) = whole_of(&piece, &centre, &widths);
    let whole_cut = cut_of(&whole, &wide, &[]).expect("a line");
    let off = cut
        .points
        .iter()
        .map(|&p| distance_to_line(&whole_cut.points, p))
        .fold(0.0, f64::max);
    assert!(
        off > 2.0 * OPEN_LINE_TOL_MM && off < OPEN_CORNER_TOL_MM / 15.0_f64.to_radians().sin(),
        "{off}"
    );
}

/// The line of a fold, by hand: for the tests that need one without a
/// piece.
#[test]
fn a_point_on_the_fold_is_its_own_image() {
    let fold = FoldLine {
        edges: [0, 0],
        ends: [v(31.4, -7.0), v(31.4, 512.0)],
        at: [0, 1],
    };
    for y in [-100.0, 0.1, 77.7, 1e3] {
        assert_eq!(fold.mirror(v(31.4, y)), v(31.4, y));
        assert_eq!(fold.beyond(v(31.4, y)), 0.0);
    }
    assert!(fold.beyond(v(31.0, 5.0)) > 0.0);
    assert!(fold.beyond(v(32.0, 5.0)) < 0.0);
}
