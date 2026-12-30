//! Seam allowances and the cutting line (M2-T22).
//!
//! By hand: a rectangle with a margin of its own on every side; a corner
//! of 20°; a slot narrower than the margin, and one that is not; a wide
//! margin against a narrow one at an obtuse corner and along a line; a
//! dart and its cap, folded back to see that it lands on the cutting line;
//! a dart closed at the mouth; a margin larger than the piece; no margin;
//! the notches; everything that has no cutting line; the corners of a
//! hem, turned up to see that the margin lands on the garment; a dart
//! drawn as a V, capped as the same dart cut into the piece.
//!
//! Properties (proptest): on any star-shaped polygon and on any wavy blob,
//! with any margins, the cutting line is a simple polygon that contains
//! the piece, at the right distance from its edges, the same from any
//! workspace, and never smaller for a wider margin; any dart gets a cap
//! that folds onto the cutting line next to it; the margin of any hem,
//! between sides that lean any way, turns up onto the cutting line of the
//! sides.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp
)]

mod allowance_common;

use std::f64::consts::TAU;

use allowance_common::{
    GRID_TOL_MM, SEAM, area, check, distance_to_line, inside, is_simple, piece_of,
};
use glam::DVec2;
use mou_pattern::allowance::{
    ALLOWANCE_MAX_MM, AllowanceError, AllowanceWorkspace, Allowances, CutLine, HEM_MIRROR_MIN_COS,
    MITER_LIMIT, NOTCH_LEN_MM, NotchMarkKind, Pressed, Sewing, Wide, cut_line, cut_line_wide,
    cut_line_with, notch_marks, notch_marks_wide,
};
use mou_pattern::outline::{Contact, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::seams::{NO_NOTCH, Notch, NotchKind};
use proptest::prelude::*;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// The cutting line of `piece` for `widths`, the centre of the body at
/// `x = 0`.
fn cut(piece: &PatternPiece, widths: &[f64]) -> Result<CutLine, AllowanceError> {
    let mut ws = AllowanceWorkspace::new();
    let mut out = CutLine::new();
    let allowances = Allowances {
        widths,
        centre_x: 0.0,
        centre: &[],
    };
    cut_line(piece, allowances, &mut ws, &mut out).map(|()| out)
}

/// The same, checked.
fn cut_ok(what: &str, piece: &PatternPiece, widths: &[f64]) -> CutLine {
    let line = cut(piece, widths).unwrap_or_else(|e| panic!("{what}: {e}"));
    check(what, piece, widths, &line);
    line
}

/// A rectangle from the origin, one edge a side: left, bottom, right, top.
fn rectangle(w: f64, h: f64) -> PatternPiece {
    piece_of(
        &[v(0.0, 0.0), v(0.0, h), v(w, h), v(w, 0.0)],
        &[(1, SEAM); 4],
    )
}

/// Whether the cutting line has a corner at `at`, to `tol` mm.
fn has_corner(line: &CutLine, at: DVec2, tol: f64) -> bool {
    line.points.iter().any(|p| p.distance(at) <= tol)
}

/// The corners of the cutting line, the closing one apart, sorted.
fn corners(line: &CutLine) -> Vec<(f64, f64)> {
    let mut corners: Vec<(f64, f64)> = line.points[1..].iter().map(|p| (p.x, p.y)).collect();
    corners.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
    corners
}

// ---------------------------------------------------------------------------
// By hand
// ---------------------------------------------------------------------------

#[test]
fn a_rectangle_with_one_margin_is_a_larger_rectangle_exactly() {
    let piece = rectangle(200.0, 100.0);
    let line = cut_ok("rectangle", &piece, &[10.0; 4]);
    assert_eq!(
        line.points,
        [
            v(-10.0, -10.0),
            v(-10.0, 110.0),
            v(210.0, 110.0),
            v(210.0, -10.0),
            v(-10.0, -10.0)
        ]
    );
    assert_eq!(line.bbox, [v(-10.0, -10.0), v(210.0, 110.0)]);
    assert_eq!(line.size(), v(220.0, 120.0));
    assert_eq!(line.signed_area(), -220.0 * 120.0);
    assert_eq!(line.darts.len(), 0);
}

#[test]
fn every_side_of_a_rectangle_has_its_own_margin() {
    // Seams of 10, a hem of 30, a neckline with none: the two margins of a
    // corner run on until they meet.
    let piece = rectangle(200.0, 100.0);
    let line = cut_ok("rectangle", &piece, &[10.0, 30.0, 15.0, 0.0]);
    assert_eq!(
        corners(&line),
        [(-10.0, 0.0), (-10.0, 130.0), (215.0, 0.0), (215.0, 130.0)]
    );
}

#[test]
fn no_margin_is_the_piece_itself() {
    let piece = rectangle(200.0, 100.0);
    let line = cut_ok("no margin", &piece, &[0.0; 4]);
    assert_eq!(line.points, piece.points);
    assert_eq!(line.bbox, piece.bbox);
    // A margin too thin to cut, or not a number, is none.
    let thin = cut_ok("thin", &piece, &[0.001, f64::NAN, -5.0, 0.0]);
    assert_eq!(thin.points, piece.points);
}

#[test]
fn a_margin_larger_than_the_piece_is_still_a_rectangle() {
    let piece = rectangle(30.0, 20.0);
    let line = cut_ok("small", &piece, &[100.0; 4]);
    assert_eq!(
        corners(&line),
        [
            (-100.0, -100.0),
            (-100.0, 120.0),
            (130.0, -100.0),
            (130.0, 120.0)
        ]
    );
    // And a margin beyond the widest is the widest.
    let wider = cut_ok("small", &piece, &[1e9; 4]);
    assert_eq!(
        wider.bbox,
        [
            v(-ALLOWANCE_MAX_MM, -ALLOWANCE_MAX_MM),
            v(30.0 + ALLOWANCE_MAX_MM, 20.0 + ALLOWANCE_MAX_MM)
        ]
    );
}

#[test]
fn a_sharp_corner_is_cut_a_margin_away_from_it() {
    // A corner of 20° at the top: the mitre of a margin of 10 would be
    // 57.6 mm long.
    let half = 100.0 * 10f64.to_radians().tan();
    let piece = piece_of(
        &[
            v(100.0, 0.0),
            v(100.0 - half, 100.0),
            v(100.0 + half, 100.0),
        ],
        &[(3, SEAM)],
    );
    let line = cut_ok("sharp", &piece, &[10.0]);
    // Square across the bisector, at the margin from the corner; as wide as
    // the two lines are apart there.
    assert!((line.bbox[0].y + 10.0).abs() < GRID_TOL_MM, "{line:?}");
    let across = (10.0 / 10f64.to_radians().sin() - 10.0) * 10f64.to_radians().tan();
    assert!(has_corner(&line, v(100.0 - across, -10.0), 1e-3));
    assert!(has_corner(&line, v(100.0 + across, -10.0), 1e-3));
    // The two corners of 80°: 10 tan 40° past the corner along each edge.
    let past = 10.0 * 40f64.to_radians().tan();
    for side in [-1.0, 1.0] {
        let end = v(100.0 + side * (half + past), 110.0);
        assert!(has_corner(&line, end, 1e-3), "{end}: {line:?}");
    }
    assert_eq!(line.points.len() - 1, 6);
}

/// A piece of a garment 100 tall with its straight top sewn to another: a
/// corner of `angle` degrees at the right end of the top, square at the
/// left.
fn shoulder(angle: f64) -> PatternPiece {
    let lean = 100.0 / angle.to_radians().tan();
    piece_of(
        &[
            v(0.0, 0.0),
            v(0.0, 100.0),
            v(400.0 - lean, 100.0),
            v(400.0, 0.0),
        ],
        &[(1, SEAM); 4],
    )
}

/// How far past the right end of the top of [`shoulder`] its cut edge goes,
/// mm, with the margin `width`: along the line `inside` mm inside of it.
fn overhang(line: &CutLine, width: f64, inside: f64) -> f64 {
    let y = inside - width;
    line.points
        .windows(2)
        .filter(|w| (w[0].y <= y) != (w[1].y <= y))
        .map(|w| w[0].lerp(w[1], (y - w[0].y) / (w[1].y - w[0].y)).x - 400.0)
        .fold(f64::NEG_INFINITY, f64::max)
}

#[test]
fn the_cut_edges_of_a_shoulder_end_together_on_the_front_and_on_the_back() {
    // The neckline runs on over the shoulder: 60° on the back, 120° on the
    // front. The mitres went 17.3 and 5.8 mm past the end of the seam.
    let [back, front] = [60.0, 120.0].map(|angle| {
        let line = cut_ok("shoulder", &shoulder(angle), &[10.0; 4]);
        overhang(&line, 10.0, 1e-3)
    });
    let trued = 10.0 * 30f64.to_radians().tan();
    assert!((back - trued).abs() < 1e-2, "{back} mm on the back");
    assert!((front - trued).abs() < 1e-2, "{front} mm on the front");
    // A seam of 10 that ends at a neckline of 15: still together.
    let [back, front] = [70.0, 110.0].map(|angle| {
        let line = cut_ok("wide", &shoulder(angle), &[10.0, 10.0, 15.0, 10.0]);
        overhang(&line, 10.0, 1e-3)
    });
    assert!((back - front).abs() < 1e-2, "{back} and {front} mm");
}

#[test]
fn a_seam_next_to_a_bound_neckline_ends_square_on_both_pieces() {
    // No margin on the neckline: the mitres left 5.8 mm too much on the
    // back and took 5.8 off the front, down to nothing at the seam line.
    for angle in [45.0, 60.0, 75.0, 85.0, 95.0, 105.0, 120.0, 135.0] {
        let line = cut_sewn(
            &shoulder(angle),
            &[10.0, 10.0, 0.0, 10.0],
            &[false, false, true, false],
        );
        assert!(
            has_corner(&line, v(400.0, -10.0), 1e-3),
            "{angle}: {line:?}"
        );
        assert!(inside(&line.points, v(399.99, -0.01)), "{angle}: {line:?}");
        // Nothing is left beyond the end of the seam, so nothing beyond the
        // neckline but the triangle to trim on the front.
        assert!(overhang(&line, 10.0, 5.0) < 1e-3, "{angle}: {line:?}");
    }
}

#[test]
fn a_short_edge_without_a_margin_cuts_its_neighbour_no_farther_than_it_is_long() {
    // An edge of 1.1 mm at 30° to one of 134 under 40: its line cut the
    // margin of 40 for 69 mm.
    let turn = DVec2::from_angle(-31f64.to_radians());
    let end = v(134.0, 100.0);
    let points = |short: f64| {
        let next = end + short * turn.rotate(v(1.0, 0.0));
        [v(0.0, 0.0), v(0.0, 100.0), end, next, v(next.x, 0.0)]
    };
    let widths = [10.0, 40.0, 0.0, 10.0, 10.0];
    for short in [1.1, 10.0] {
        // Upside down: the wide margin is not that of a hem.
        let points = points(short).map(|p| -p);
        let piece = piece_of(&points, &[(1, SEAM); 5]);
        let line = cut_ok("short", &piece, &widths);
        let at = |back: f64, up: f64| v(-(134.0 - back), -(100.0 + up));
        assert!(inside(&line.points, at(short + 0.1, 39.9)), "{line:?}");
        assert!(!inside(&line.points, at(short - 0.5, 39.9)), "{line:?}");
    }
}

/// A square of 100 with a slot from the top, `gap` wide and 50 deep.
fn slotted(gap: f64) -> PatternPiece {
    let (left, right) = (50.0 - 0.5 * gap, 50.0 + 0.5 * gap);
    piece_of(
        &[
            v(0.0, 0.0),
            v(0.0, 100.0),
            v(100.0, 100.0),
            v(100.0, 0.0),
            v(right, 0.0),
            v(right, 50.0),
            v(left, 50.0),
            v(left, 0.0),
        ],
        &[(8, SEAM)],
    )
}

#[test]
fn a_slot_narrower_than_the_margin_is_closed() {
    let line = cut_ok("slot", &slotted(6.0), &[10.0]);
    assert_eq!(
        corners(&line),
        [
            (-10.0, -10.0),
            (-10.0, 110.0),
            (110.0, -10.0),
            (110.0, 110.0)
        ]
    );
}

#[test]
fn a_slot_wider_than_the_margin_is_followed_without_loops() {
    let line = cut_ok("slot", &slotted(30.0), &[10.0]);
    assert_eq!(
        corners(&line),
        [
            (-10.0, -10.0),
            (-10.0, 110.0),
            (45.0, -10.0),
            (45.0, 40.0),
            (55.0, -10.0),
            (55.0, 40.0),
            (110.0, -10.0),
            (110.0, 110.0)
        ]
    );
}

#[test]
fn a_slot_exactly_as_wide_as_two_margins_has_a_line_or_says_why() {
    // The two walls meet to the last digit.
    let piece = slotted(20.0);
    match cut(&piece, &[10.0]) {
        Ok(line) => {
            check("slot", &piece, &[10.0], &line);
        }
        Err(error) => assert_eq!(error, AllowanceError::Pinched),
    }
}

/// A piece with a hem along the bottom, from `(0, 200)` to `(wide, 200)`,
/// and two sides of 150 mm that lean by `lean` degrees, left and right,
/// from square to the hem: positive away from the piece (it narrows
/// towards the hem), negative over it (it flares). The whole is then turned
/// by `tilt` degrees about the left end of the hem. Edges: left side, hem,
/// right side, top.
fn hemmed(wide: f64, lean: [f64; 2], tilt: f64) -> PatternPiece {
    let (low_left, low_right) = (v(0.0, 200.0), v(wide, 200.0));
    let up = |lean: f64, away: f64| {
        let (sin, cos) = lean.to_radians().sin_cos();
        150.0 * v(away * sin, -cos)
    };
    let turn = DVec2::from_angle(tilt.to_radians());
    let points = [
        low_left + up(lean[0], -1.0),
        low_left,
        low_right,
        low_right + up(lean[1], 1.0),
    ]
    .map(|p| low_left + turn.rotate(p - low_left));
    piece_of(
        &points,
        &[(1, SEAM), (1, RimKind::Free), (1, SEAM), (1, SEAM)],
    )
}

/// Turns up the margin of the hem of a piece made by [`hemmed`] cut along
/// `line`, at both its ends: every point of the cutting line beside the
/// corner and inside the depth of the margin of the hem, mirrored about
/// the hem, is on the line of the margin of the side, and on the cutting
/// line; and every point of the cutting line of the side within that
/// height of the hem, mirrored, is on the cutting line. Returns how many
/// points were turned.
fn hem_folds(what: &str, piece: &PatternPiece, widths: &[f64], line: &CutLine) -> usize {
    let hem = piece.edge_points(1);
    let (from, to) = (hem[0], hem[1]);
    let along = (to - from).normalize();
    // Away from the piece: down the table.
    let down = v(-along.y, along.x);
    let depth = widths[1];
    let mut turned = 0;
    for (corner, beyond, side, edge) in [
        (from, -along, piece.edge_points(0), 0),
        (to, along, piece.edge_points(2), 2),
    ] {
        // The side, as the outline runs along it, and its outward normal.
        let run = (side[1] - side[0]).normalize();
        let out = v(-run.y, run.x);
        assert!(
            out.dot(beyond) > 0.0,
            "{what}: the side faces away from the hem"
        );
        // As far beside the corner as the mirrored line can be.
        let reach = widths[edge] / out.dot(beyond) + depth + 1.0;
        for w in line.points.windows(2) {
            for k in 0..16 {
                let p = w[0].lerp(w[1], f64::from(k) / 16.0);
                let (below, beside) = ((p - corner).dot(down), (p - corner).dot(beyond));
                if beside.abs() > reach {
                    continue;
                }
                let above_side = (p - corner).dot(out) - widths[edge];
                let in_margin = below > 1e-3 && below < depth - 1e-3;
                let on_side = below < -1e-3 && below > 1e-3 - depth && above_side.abs() < 1e-6;
                if !(in_margin || on_side) {
                    continue;
                }
                let folded = p - 2.0 * below * down;
                assert!(
                    distance_to_line(&line.points, folded) < GRID_TOL_MM,
                    "{what}: {p}, turned up to {folded}, is {} mm from the cutting line",
                    distance_to_line(&line.points, folded)
                );
                if in_margin {
                    let height = (folded - corner).dot(out);
                    assert!(
                        (height - widths[edge]).abs() < GRID_TOL_MM,
                        "{what}: turned up, the hem is {height} mm from the side, margin {}",
                        widths[edge]
                    );
                }
                turned += 1;
            }
        }
    }
    turned
}

#[test]
fn the_margin_of_a_hem_mirrors_the_sides_of_a_skirt_that_flares() {
    // Sides at 14° over the hem, as the reference skirt has; a hem of 30.
    let lean = 30f64.atan2(120.0).to_degrees();
    let piece = hemmed(200.0, [-lean, -lean], 0.0);
    let widths = [10.0, 30.0, 10.0, 10.0];
    let line = cut_ok("flare", &piece, &widths);
    // The line of the side, 10 mm out, comes down to the line of the hem,
    // and turns there: below, it leans as much the other way.
    let (sin, cos) = lean.to_radians().sin_cos();
    let on_hem = 200.0 + 10.0 / cos;
    let low = on_hem - 30.0 * sin / cos;
    for (x, y) in [
        (on_hem, 200.0),
        (low, 230.0),
        (200.0 - on_hem, 200.0),
        (200.0 - low, 230.0),
    ] {
        assert!(
            has_corner(&line, v(x, y), 1e-3),
            "({x}, {y}): {:?}",
            line.points
        );
    }
    // Those four and the two mitres of the top.
    assert_eq!(line.points.len() - 1, 6);
    // Turned up, the margin is as wide as the skirt is 30 mm above the hem:
    // continued straight, the side would make it 15 mm wider at each end.
    let width_of_margin = 2.0 * low - 200.0;
    let width_of_skirt = 200.0 - 2.0 * 30.0 * sin / cos + 2.0 * 10.0 / cos;
    assert!((width_of_margin - width_of_skirt).abs() < 1e-9);
    let straight = on_hem + 30.0 * sin / cos;
    assert!((2.0 * (straight - low) - 30.0).abs() < 0.01);
    assert!(hem_folds("flare", &piece, &widths, &line) >= 30);
}

/// A slit: 35 mm along the lower 60 of a side of 10, over a hem of 40. The margin of the hem is
/// as wide as what it is turned onto, and above the slit the side is cut as without it.
#[test]
fn a_wide_stretch_steps_back_to_the_margin_of_its_edge() {
    let piece = hemmed(200.0, [0.0, 0.0], 0.0);
    let widths = [10.0, 40.0, 10.0, 10.0];
    let free = [false, true, false, true];
    let cut_wide = |wide: &[Wide]| {
        let mut out = CutLine::new();
        let allowances = Allowances {
            widths: &widths,
            centre_x: 0.0,
            centre: &[],
        };
        let sewing = Sewing {
            legs: &[],
            free: &free,
        };
        let mut ws = AllowanceWorkspace::new();
        cut_line_wide(&piece, allowances, sewing, wide, &mut ws, &mut out).expect("a line");
        out
    };
    let plain = cut_sewn(&piece, &widths, &free);
    assert_eq!(cut_wide(&[]), plain);
    // The side that ends on the hem, and the one that starts there.
    for (edge, end) in [(0_u32, true), (2, false)] {
        let line = piece.edge_points(edge as usize);
        let (first, last) = (line[0], line[line.len() - 1]);
        let len = first.distance(last);
        let span_mm = if end { [len - 60.0, len] } else { [0.0, 60.0] };
        let wide = |width| Wide {
            edge,
            span_mm,
            width,
            open_mm: [0.0; 2],
        };
        assert_eq!(cut_wide(&[wide(4.0)]).bbox, plain.bbox);
        assert!((cut_wide(&[wide(4.0)]).signed_area() - plain.signed_area()).abs() < 1e-6);
        let cut = cut_wide(&[wide(35.0)]);
        let (low, up) = if end { (last, first) } else { (first, last) };
        let up = (up - low).normalize();
        let out = if low.x > 100.0 {
            v(1.0, 0.0)
        } else {
            v(-1.0, 0.0)
        };
        for at in [
            low + 60.0 * up + 10.0 * out,
            low + 60.0 * up + 35.0 * out,
            low - 40.0 * up + 35.0 * out,
        ] {
            assert!(
                has_corner(&cut, at, 1e-3),
                "{edge}: {at} in {:?}",
                cut.points
            );
        }
        let more = cut.signed_area().abs() - plain.signed_area().abs();
        assert!((more - 25.0 * 100.0).abs() < 0.1, "{edge}: {more}");
    }
}

/// The cutting line of `piece`, of whose edges those that are `free` have no
/// other piece sewn to them.
fn cut_sewn(piece: &PatternPiece, widths: &[f64], free: &[bool]) -> CutLine {
    let mut out = CutLine::new();
    let allowances = Allowances {
        widths,
        centre_x: 0.0,
        centre: &[],
    };
    let sewing = Sewing { legs: &[], free };
    let mut ws = AllowanceWorkspace::new();
    cut_line_with(piece, allowances, sewing, &mut ws, &mut out).expect("a cutting line");
    out
}

#[test]
fn the_waist_of_a_bodice_sewn_to_a_skirt_has_the_corners_of_a_seam() {
    // A waist of 10 that faces down, its sides at 100° and at 80°.
    let piece = hemmed(200.0, [10.0, -10.0], 0.0);
    let widths = [10.0; 4];
    let hem = cut_ok("hem", &piece, &widths);
    let waist = cut_sewn(&piece, &widths, &[false; 4]);
    check("waist", &piece, &widths, &waist);
    // Past an angle `α` both margins end `10 tan(90° − α/2)` on, 80° the same as 100°.
    let past = 10.0 * 40f64.to_radians().tan();
    for x in [-past, 200.0 + past] {
        assert!(has_corner(&waist, v(x, 210.0), 1e-3), "{x}: {waist:?}");
    }
    // Turned up as a hem the margin of the corner of 100° is mirrored, and
    // ends `10 tan 50°` past it: 3.5 mm more than that of the skirt. At the
    // acute one the mirrored line is the rule of the seams.
    let mirrored = 10.0 * 50f64.to_radians().tan();
    assert!(has_corner(&hem, v(-mirrored, 210.0), 1e-3), "{hem:?}");
    // Not told, or told that the waist is free: a hem, to the bit. What is
    // sewn elsewhere does not matter.
    for free in [
        &[][..],
        &[true; 4],
        &[false, true],
        &[false, true, false, false],
    ] {
        assert_eq!(cut_sewn(&piece, &widths, free), hem, "{free:?}");
    }
}

#[test]
fn the_margin_of_a_hem_widens_where_the_piece_narrows() {
    // Sides that lean 20° away from the piece: the margin of the hem has
    // an ear at each end.
    let piece = hemmed(200.0, [20.0, 20.0], 0.0);
    let widths = [10.0, 40.0, 10.0, 10.0];
    let line = cut_ok("taper", &piece, &widths);
    let (sin, cos) = 20f64.to_radians().sin_cos();
    let on_hem = 200.0 + 10.0 / cos;
    let low = on_hem + 40.0 * sin / cos;
    assert!(
        has_corner(&line, v(on_hem, 200.0), 1e-3),
        "{:?}",
        line.points
    );
    assert!(has_corner(&line, v(low, 240.0), 1e-3), "{:?}", line.points);
    assert!(
        has_corner(&line, v(200.0 - low, 240.0), 1e-3),
        "{:?}",
        line.points
    );
    assert!(hem_folds("taper", &piece, &widths, &line) >= 30);
}

#[test]
fn the_margin_of_a_hem_is_cut_along_the_mirror_image_of_a_centre_on_the_fold() {
    // The left side is a centre with no margin, 9° over the hem, as the
    // centre back of the reference skirt: the margin of the hem starts
    // 30 tan 9° inside the corner at its lower edge.
    let piece = hemmed(200.0, [-9.0, 0.0], 0.0);
    let widths = [0.0, 30.0, 10.0, 10.0];
    let line = cut_ok("fold", &piece, &widths);
    let inset = 30.0 * 9f64.to_radians().tan();
    assert!(
        has_corner(&line, v(0.0, 200.0), GRID_TOL_MM),
        "{:?}",
        line.points
    );
    assert!(
        has_corner(&line, v(inset, 230.0), 1e-3),
        "{:?}",
        line.points
    );
    // The right side is square to the hem: its line runs straight down.
    assert!(
        has_corner(&line, v(210.0, 230.0), GRID_TOL_MM),
        "{:?}",
        line.points
    );
    assert!(hem_folds("fold", &piece, &widths, &line) > 20);
}

#[test]
fn of_two_edges_that_face_down_the_hem_is_the_one_that_does_by_far() {
    // A hem that slants by 12° and a side that leans 25° away from the
    // piece, as the front of a bodice on a large size: the chord of the
    // side faces down too, 53° from the grain, but the hem does by 41°
    // more, and its margin is turned up onto the side.
    for tilt in [12.0, -12.0] {
        let piece = hemmed(260.0, [25.0, 25.0], tilt);
        let widths = [10.0, 30.0, 10.0, 10.0];
        let line = cut_ok("slanted hem", &piece, &widths);
        assert!(hem_folds("slanted hem", &piece, &widths, &line) >= 30);
    }
    // A hem that comes to a point, its two edges 45° from the grain each
    // way: neither is turned onto the other, and the corner is the mitre
    // of two margins of 20 at a right angle.
    let piece = piece_of(
        &[
            v(0.0, 0.0),
            v(0.0, 100.0),
            v(100.0, 200.0),
            v(200.0, 100.0),
            v(200.0, 0.0),
        ],
        &[(1, SEAM), (1, RimKind::Free), (1, RimKind::Free), (2, SEAM)],
    );
    let line = cut_ok("pointed hem", &piece, &[10.0, 20.0, 20.0, 10.0]);
    assert!(
        has_corner(&line, v(100.0, 200.0 + 20.0 * 2f64.sqrt()), 1e-3),
        "{:?}",
        line.points
    );
}

#[test]
fn a_hem_without_a_margin_and_a_side_that_leans_too_far_are_corners_like_any_other() {
    // No margin on the hem: the margins of the sides stop at its line.
    let piece = hemmed(200.0, [-14.0, 10.0], 0.0);
    let line = cut_ok("bare hem", &piece, &[10.0, 0.0, 10.0, 10.0]);
    assert!((line.bbox[1].y - 200.0).abs() < GRID_TOL_MM);
    // A side that leans 50° over the hem, past the limit: the corner of
    // 40° is cut a margin away, as it is anywhere else.
    assert!(50f64.to_radians().cos() < HEM_MIRROR_MIN_COS);
    let piece = hemmed(300.0, [-50.0, 0.0], 0.0);
    let line = cut_ok("sharp hem", &piece, &[20.0, 20.0, 10.0, 10.0]);
    let (sin, cos) = 20f64.to_radians().sin_cos();
    let (out, square) = (v(-cos, sin), v(sin, cos));
    let limit = 20.0;
    let across = (20.0 / sin - limit) * sin / cos;
    for side in [-1.0, 1.0] {
        let at = v(0.0, 200.0) + limit * out + side * across * square;
        assert!(has_corner(&line, at, 1e-3), "{at}: {:?}", line.points);
    }
    // The corners that are not of the hem are what they are anywhere: the two
    // of the top of a skirt that flares are mitres, where the two lines meet.
    let piece = hemmed(200.0, [-14.0, -14.0], 0.0);
    let line = cut_ok("skirt", &piece, &[10.0, 30.0, 10.0, 10.0]);
    let top = piece.edge_points(3);
    for (corner, side) in [
        (top[0], piece.edge_points(2)),
        (top[1], piece.edge_points(0)),
    ] {
        let normal = |from: DVec2, to: DVec2| {
            let dir = (to - from).normalize();
            v(-dir.y, dir.x)
        };
        let (n1, n2) = (normal(top[0], top[1]), normal(side[0], side[1]));
        let tip = corner + 10.0 * (n1 + n2) / (1.0 + n1.dot(n2));
        assert!(has_corner(&line, tip, 1e-3), "{tip}: {:?}", line.points);
    }
}

#[test]
fn margins_of_two_edges_in_line_step_at_the_joint() {
    // A hem in two edges, 30 and 10: straight, then with a turn of 5°.
    for degrees in [0.0f64, 5.0] {
        let rise = 100.0 * degrees.to_radians().tan();
        let piece = piece_of(
            &[
                v(0.0, 0.0),
                v(0.0, 100.0),
                v(100.0, 100.0),
                v(200.0, 100.0 - rise),
                v(200.0, 0.0),
            ],
            &[(1, SEAM), (1, SEAM), (1, SEAM), (2, SEAM)],
        );
        let line = cut_ok("step", &piece, &[10.0, 30.0, 10.0, 10.0]);
        assert!(
            has_corner(&line, v(100.0, 130.0), 1e-3),
            "{:?}",
            line.points
        );
        let low = 10.0 / degrees.to_radians().cos();
        assert!(
            has_corner(&line, v(100.0, 100.0 + low), 1e-3),
            "{degrees}: {:?}",
            line.points
        );
    }
}

/// A piece with a dart from the top: apex at `(100, 100)`, the mouth 20
/// wide around `x = 100`; the two stretches of the top lean by `lean`
/// degrees from the square to the lips (positive: they rise towards the
/// dart). The edges: left, bottom and right; top right; the two lips; top
/// left.
fn darted(lean: f64) -> PatternPiece {
    let apex = v(100.0, 100.0);
    let (right, left) = (v(110.0, 0.0), v(90.0, 0.0));
    let lip = (right - apex).normalize();
    // Square to the right lip, then leaned.
    let along = DVec2::from_angle(lean.to_radians()).rotate(v(-lip.y, lip.x));
    let far_right = right + 80.0 * along;
    let far_left = v(200.0 - far_right.x, far_right.y);
    piece_of(
        &[
            far_left,
            v(far_left.x, 150.0),
            v(far_right.x, 150.0),
            far_right,
            right,
            apex,
            left,
        ],
        &[
            (3, SEAM),
            (1, RimKind::Free),
            (1, RimKind::Dart),
            (1, RimKind::Dart),
            (1, RimKind::Free),
        ],
    )
}

/// `p` mirrored about the line through `on` along `dir`.
fn mirrored(p: DVec2, on: DVec2, dir: DVec2) -> DVec2 {
    let dir = dir.normalize();
    on + 2.0 * (p - on).dot(dir) * dir - (p - on)
}

/// The cap of the only dart of `piece` folds onto the cutting line: the
/// half of the cap on the side the dart is pressed to, mirrored about the
/// stitching line, is the offset line of the edge next to the mouth; the
/// other half is its mirror image about the fold; and both are on the
/// cutting line. Where that would take the tip below half the height of
/// the foot of the cap, or make the cap steeper than 45°, the tip is
/// higher than that: the fold has fabric to spare. Returns the height of
/// the tip above the mouth.
fn folds_true(what: &str, piece: &PatternPiece, widths: &[f64], line: &CutLine) -> f64 {
    assert_eq!(line.darts.len(), 1, "{what}");
    let cap = line.darts[0];
    let side = usize::from(!cap.onto_first);
    let (mouth, foot) = (cap.mouth[side], cap.legs[side]);
    // The edge next to the mouth on that side, and its last segment there.
    let count = piece.edges.len();
    let next = if cap.onto_first {
        (cap.edges[0] as usize + count - 1) % count
    } else {
        (cap.edges[1] as usize + 1) % count
    };
    let points = piece.edge_points(next);
    let (from, to) = if cap.onto_first {
        (points[points.len() - 2], points[points.len() - 1])
    } else {
        (points[0], points[1])
    };
    let dir = (to - from).normalize();
    let out = v(-dir.y, dir.x);
    let (middle, tip) = (cap.fold[0], cap.fold[1]);
    let chord = (cap.mouth[1] - cap.mouth[0]).normalize();
    let up = v(-chord.y, chord.x);
    let height = (tip - middle).dot(up);
    assert!(
        (tip - middle).perp_dot(up).abs() < 1e-9,
        "{what}: the fold is not square"
    );
    assert!(height >= -1e-12, "{what}: the tip is in the dart");
    // Where the tip would be: the offset line, mirrored about the
    // stitching line, followed from the foot to the fold.
    let leg = if foot == mouth {
        // No margin: the stitching line is still that of the other leg,
        // mirrored.
        let other = cap.legs[1 - side] - cap.mouth[1 - side];
        other - 2.0 * other.dot(chord) * chord
    } else {
        foot - mouth
    };
    let true_height = (leg != DVec2::ZERO).then(|| {
        let leg = leg.normalize();
        let edge = dir - 2.0 * (dir - dir.dot(leg) * leg);
        let edge = if edge.dot(middle - foot) < 0.0 {
            -edge
        } else {
            edge
        };
        let run = (middle - foot).dot(chord);
        (foot - middle).dot(up) + run * edge.dot(up) / edge.dot(chord)
    });
    let foot_height = (foot - middle).dot(up);
    let run = (middle - foot).dot(chord).abs();
    let exact = true_height.is_some_and(|h| (h - height).abs() < 1e-6);
    if let (false, Some(h)) = (exact, true_height) {
        assert!(
            height > h,
            "{what}: the tip is at {height}, the fold asks for {h}"
        );
        let steep = (h - foot_height).abs() > run - 1e-9;
        let low = h < 0.5 * foot_height + 1e-9;
        assert!(
            steep || low,
            "{what}: the tip is at {height}, the fold asks for {h}"
        );
    }
    for k in 0..=8 {
        let on_cap = foot.lerp(tip, f64::from(k) / 8.0);
        if exact && foot != mouth {
            let folded = mirrored(on_cap, mouth, foot - mouth);
            let height = (folded - from).dot(out);
            assert!(
                (height - widths[next]).abs() < 1e-6,
                "{what}: folded, the cap is {height} mm from the seam, margin {}",
                widths[next]
            );
        }
        let other = middle + (on_cap - middle) - 2.0 * (on_cap - middle).dot(chord) * chord;
        for p in [on_cap, other] {
            assert!(
                distance_to_line(&line.points, p) < GRID_TOL_MM,
                "{what}: {p} of the cap is not on the cutting line"
            );
        }
    }
    height
}

#[test]
fn a_dart_gets_a_cap_that_folds_onto_the_cutting_line() {
    // The top square to the lips: sewn, the top is straight through the
    // dart, and the cap is a point.
    let piece = darted(0.0);
    let widths = [10.0; 5];
    let line = cut_ok("dart", &piece, &widths);
    let cap = line.darts[0];
    assert_eq!(cap.edges, [2, 3]);
    assert_eq!(cap.mouth, [v(110.0, 0.0), v(90.0, 0.0)]);
    assert_eq!(cap.pressed, Pressed::Centre);
    // The centre of the body is at x = 0: towards the left lip, the last.
    assert!(!cap.onto_first);
    // The legs: 10 mm on along the lips. The tip: where the line square
    // to a lip through its end meets the fold.
    let reach = 100f64.hypot(10.0);
    let leg = v(10.0, -100.0) / reach;
    assert!(cap.legs[0].distance(v(110.0, 0.0) + 10.0 * leg) < 1e-9);
    assert!(cap.legs[1].distance(v(90.0, 0.0) + 10.0 * v(-leg.x, leg.y)) < 1e-9);
    let tip = 100.0 - (reach + 10.0) * reach / 100.0;
    assert!(cap.fold[0].distance(v(100.0, 0.0)) < 1e-9);
    assert!(cap.fold[1].distance(v(100.0, tip)) < 1e-9, "{:?}", cap.fold);
    // A straight line across the mouth would be a millimetre short.
    assert!(tip < -11.0 && tip > -11.1, "{tip}");
    // Sewn, the top is straight through the dart: so is the cutting
    // line, up to the tip.
    for at in [cap.legs[0], cap.legs[1]] {
        assert!(distance_to_line(&line.points, at) < GRID_TOL_MM, "{at}");
        assert!(!has_corner(&line, at, 1.0), "{at}: {:?}", line.points);
    }
    assert!(
        has_corner(&line, cap.fold[1], GRID_TOL_MM),
        "{:?}",
        line.points
    );
    assert!((folds_true("dart", &piece, &widths, &line) + tip).abs() < 1e-9);
    // The cutting line does not enter the dart.
    let eye = [v(110.0, 0.0), v(100.0, 100.0), v(90.0, 0.0), v(110.0, 0.0)];
    for w in line.points.windows(2) {
        for t in [0.0, 0.5] {
            assert!(!inside(&eye, w[0].lerp(w[1], t)));
        }
    }
}

#[test]
fn the_cap_follows_the_side_the_dart_is_pressed_to() {
    // The top leans: sewn, it has a corner at the dart, and the cap is not
    // the same pressed one way or the other.
    for lean in [-15.0, -5.0, 5.0, 15.0] {
        let piece = darted(lean);
        let widths = [10.0, 10.0, 0.0, 0.0, 10.0];
        let mut ws = AllowanceWorkspace::new();
        let mut heights = [0.0; 2];
        for (k, centre_x) in [0.0, 200.0].into_iter().enumerate() {
            let mut line = CutLine::new();
            let allowances = Allowances {
                widths: &widths,
                centre_x,
                centre: &[],
            };
            cut_line(&piece, allowances, &mut ws, &mut line).expect("a cutting line");
            check("leaning dart", &piece, &widths, &line);
            assert_eq!(line.darts[0].onto_first, k == 1, "{lean}");
            heights[k] = folds_true("leaning dart", &piece, &widths, &line);
        }
        // The piece is its own mirror image, and so are the two caps.
        assert!(
            (heights[0] - heights[1]).abs() < 1e-9,
            "{lean}: {heights:?}"
        );
        // Leaning towards the dart the cap dips, away from it it rises.
        let square = folds_true(
            "dart",
            &darted(0.0),
            &[10.0; 5],
            &cut_ok("dart", &darted(0.0), &[10.0; 5]),
        );
        assert_eq!(heights[0] < square, lean > 0.0, "{lean}: {heights:?}");
    }
}

#[test]
fn a_dart_across_the_piece_is_pressed_down() {
    // The piece of `darted` turned a quarter: the dart opens to the left.
    let upright = darted(5.0);
    let turned: Vec<DVec2> = upright.points[..upright.points.len() - 1]
        .iter()
        .map(|p| v(p.y, 200.0 - p.x))
        .collect();
    let kinds: Vec<(usize, RimKind)> = upright
        .edges
        .iter()
        .map(|e| ((e.line.end - e.line.start - 1) as usize, e.kind))
        .collect();
    let piece = piece_of(&turned, &kinds);
    assert!(piece.signed_area() < 0.0);
    let widths = [10.0; 5];
    let line = cut_ok("bust dart", &piece, &widths);
    let cap = line.darts[0];
    assert_eq!(cap.pressed, Pressed::Down);
    // Onto the lower lip: the one with the larger y.
    let lower = usize::from(cap.mouth[1].y > cap.mouth[0].y);
    assert_eq!(cap.onto_first, lower == 0);
    folds_true("bust dart", &piece, &widths, &line);
}

#[test]
fn a_dart_with_no_margin_at_its_mouth_is_still_trued() {
    // A bound edge: the cutting line is the seam line, and across the
    // mouth it is the seam line folded.
    let piece = darted(0.0);
    let widths = [10.0, 0.0, 0.0, 0.0, 0.0];
    let line = cut_ok("bound", &piece, &widths);
    let cap = line.darts[0];
    assert_eq!(cap.legs, cap.mouth);
    let height = folds_true("bound", &piece, &widths, &line);
    assert!(height > 0.9 && height < 1.1, "{height}");
}

#[test]
fn a_dart_closed_at_the_mouth_has_no_cap() {
    // The two lips on each other from the mouth to the apex, as `outline`
    // leaves a dart the flattening kept closed.
    let mut piece = darted(0.0);
    let mouth = v(100.0, 0.0);
    piece.points[4] = mouth;
    piece.points[6] = mouth;
    piece.contact = Contact::Welded;
    piece.welds = vec![[4, 6]];
    let widths = [10.0; 5];
    let line = cut_ok("welded", &piece, &widths);
    assert_eq!(line.darts.len(), 0);
    // The same line as the piece without the dart.
    let mut plain: Vec<DVec2> = piece.points[..5].to_vec();
    plain.truncate(5);
    let plain = piece_of(&plain, &[(3, SEAM), (1, RimKind::Free), (1, RimKind::Free)]);
    assert_eq!(line.points, cut_ok("plain", &plain, &[10.0; 3]).points);
}

#[test]
fn what_cannot_be_cut_says_why() {
    let piece = rectangle(200.0, 100.0);
    let widths = [10.0; 4];
    let mut ws = AllowanceWorkspace::new();
    let mut line = CutLine::new();
    let mut ask = |piece: &PatternPiece, widths: &[f64]| {
        let allowances = Allowances {
            widths,
            centre_x: f64::NAN,
            centre: &[],
        };
        let result = cut_line(piece, allowances, &mut ws, &mut line);
        assert_eq!(result.is_err(), line.is_empty());
        result
    };
    assert_eq!(ask(&piece, &widths), Ok(()));
    assert_eq!(ask(&PatternPiece::new(), &[]), Err(AllowanceError::Empty));
    assert_eq!(
        ask(&piece, &widths[..3]),
        Err(AllowanceError::Widths {
            edges: 4,
            widths: 3
        })
    );
    // An outline that says it crosses itself, and one that does.
    let mut crossing = piece.clone();
    crossing.contact = Contact::Crossing;
    assert_eq!(ask(&crossing, &widths), Err(AllowanceError::Crossing));
    let bow = piece_of(
        &[v(0.0, 0.0), v(0.0, 100.0), v(200.0, 0.0), v(200.0, 100.0)],
        &[(1, SEAM); 4],
    );
    assert_eq!(ask(&bow, &widths), Err(AllowanceError::Crossing));
    // The wrong way round, not finite, too far, edges that do not cover
    // the points, nothing but lips.
    let mut mirrored = piece.clone();
    mirrored.points.reverse();
    assert_eq!(ask(&mirrored, &widths), Err(AllowanceError::Malformed));
    let mut broken = piece.clone();
    broken.points[1].y = f64::NAN;
    assert_eq!(ask(&broken, &widths), Err(AllowanceError::Malformed));
    let mut far = piece.clone();
    far.points[2].x = 1e7;
    assert_eq!(ask(&far, &widths), Err(AllowanceError::Malformed));
    let mut gap = piece.clone();
    gap.edges[2].line = 3..4;
    assert_eq!(ask(&gap, &widths), Err(AllowanceError::Malformed));
    let mut open = piece.clone();
    open.points.pop();
    assert_eq!(ask(&open, &widths), Err(AllowanceError::Malformed));
    let mut lips = piece.clone();
    for edge in &mut lips.edges {
        edge.kind = RimKind::Dart;
    }
    assert_eq!(ask(&lips, &widths), Err(AllowanceError::Malformed));
    // And the workspace is none the worse for it.
    assert_eq!(ask(&piece, &widths), Ok(()));
    assert_eq!(line.bbox, [v(-10.0, -10.0), v(210.0, 110.0)]);
}

fn notch(edge: u32, at: DVec2, dir: DVec2) -> Notch {
    Notch {
        seam: 0,
        piece: 0,
        edge,
        s_mm: 0.0,
        from_start_mm: 0.0,
        at,
        dir,
        kind: NotchKind::Along,
        mate: NO_NOTCH,
    }
}

#[test]
fn notches_are_cut_into_the_allowance_square_to_the_edge() {
    let piece = rectangle(200.0, 100.0);
    // Left 10, bottom 3, right none, top 1.
    let widths = [10.0, 3.0, 0.0, 1.0];
    let line = cut_ok("notches", &piece, &widths);
    let notches = [
        notch(0, v(0.0, 40.0), v(-1.0, 0.0)),
        notch(1, v(120.0, 100.0), v(0.0, 1.0)),
        notch(2, v(200.0, 60.0), v(1.0, 0.0)),
        notch(3, v(80.0, 0.0), v(0.0, -1.0)),
        // Not of this piece, not a point: no mark.
        notch(9, v(0.0, 0.0), v(1.0, 0.0)),
        notch(0, v(f64::NAN, 0.0), v(1.0, 0.0)),
    ];
    let mut marks = Vec::new();
    notch_marks(&piece, &widths, &line, &notches, &mut marks);
    let seen: Vec<(u32, DVec2, DVec2, NotchMarkKind)> = marks
        .iter()
        .map(|m| (m.notch, m.from, m.to, m.kind))
        .collect();
    assert_eq!(
        seen,
        [
            // From the cutting line, 4 mm in.
            (0, v(-10.0, 40.0), v(-6.0, 40.0), NotchMarkKind::Snip),
            // Half of a margin of 3.
            (1, v(120.0, 103.0), v(120.0, 101.5), NotchMarkKind::Snip),
            // Nothing to cut into: a mark from the seam line inwards.
            (2, v(200.0, 60.0), v(196.0, 60.0), NotchMarkKind::Mark),
            (3, v(80.0, 0.0), v(80.0, 4.0), NotchMarkKind::Mark),
        ]
    );
    // A notch on the lip of a dart is a mark across it.
    let piece = darted(0.0);
    let line = cut_ok("dart", &piece, &[10.0; 5]);
    let on_lip = [notch(2, v(105.0, 50.0), v(-1.0, 0.0))];
    notch_marks(&piece, &[10.0; 5], &line, &on_lip, &mut marks);
    assert_eq!(marks.len(), 1);
    assert_eq!(marks[0].kind, NotchMarkKind::Mark);
    assert_eq!(
        [marks[0].from, marks[0].to],
        [
            v(105.0 - 0.5 * NOTCH_LEN_MM, 50.0),
            v(105.0 + 0.5 * NOTCH_LEN_MM, 50.0)
        ]
    );
    // No cutting line: marks.
    notch_marks(&piece, &[10.0; 5], &CutLine::new(), &on_lip, &mut marks);
    assert_eq!(marks.len(), 1);
}

/// Along a slit, 60 mm open at the bottom of the left side and a margin of 35 up to 80: no
/// notch where it is open, a snip into the wide margin above, the ones past it as they were.
#[test]
fn notches_of_a_slit() {
    let piece = rectangle(200.0, 100.0);
    let widths = [10.0; 4];
    let wide = [Wide {
        edge: 0,
        span_mm: [0.0, 80.0],
        width: 35.0,
        open_mm: [0.0, 60.0],
    }];
    let mut ws = AllowanceWorkspace::new();
    let mut line = CutLine::new();
    let allowances = Allowances {
        widths: &widths,
        centre_x: 0.0,
        centre: &[],
    };
    let sewing = Sewing {
        legs: &[],
        free: &[false, true, true, true],
    };
    cut_line_wide(&piece, allowances, sewing, &wide, &mut ws, &mut line).expect("a line");
    let points = piece.edge_points(0);
    let dir = (points[points.len() - 1] - points[0]).normalize();
    let notches = [0.0, 30.0, 60.2, 70.0, 90.0].map(|s_mm| Notch {
        s_mm,
        ..notch(0, points[0] + s_mm * dir, v(-1.0, 0.0))
    });
    let mut marks = Vec::new();
    notch_marks_wide(&piece, &widths, &wide, &line, &notches, &mut marks);
    let seen: Vec<_> = marks.iter().map(|m| (m.notch, m.from.x, m.kind)).collect();
    let snip = NotchMarkKind::Snip;
    assert_eq!(seen, [(3, -35.0, snip), (4, -10.0, snip)]);
}

/// `piece` with the edges `legs` towards a region that is not a piece
/// instead of lips: the first and the last edge of a dart drawn as a V.
fn as_a_v(piece: &PatternPiece, legs: [usize; 2]) -> PatternPiece {
    let mut drawn = piece.clone();
    for leg in legs {
        assert_eq!(drawn.edges[leg].kind, RimKind::Dart);
        drawn.edges[leg].kind = RimKind::Seam { region: 77 };
    }
    drawn
}

/// The cutting line of `piece`, whose darts drawn as a V are `legs`.
fn cut_with(
    piece: &PatternPiece,
    widths: &[f64],
    legs: &[[u32; 2]],
    centre_x: f64,
) -> Result<CutLine, AllowanceError> {
    let mut out = CutLine::new();
    let allowances = Allowances {
        widths,
        centre_x,
        centre: &[],
    };
    cut_line_with(
        piece,
        allowances,
        Sewing { legs, free: &[] },
        &mut AllowanceWorkspace::new(),
        &mut out,
    )
    .map(|()| out)
}

#[test]
fn a_dart_drawn_as_a_v_is_capped_as_the_dart_it_is() {
    for lean in [0.0, 8.0, -6.0] {
        let dart = darted(lean);
        let drawn = as_a_v(&dart, [2, 3]);
        let widths = [10.0, 12.0, 0.0, 0.0, 8.0];
        let line = cut_ok("dart", &dart, &widths);
        // Told of the legs: the same line, to the bit, whatever margins
        // the legs are given.
        let asked = [10.0, 12.0, 25.0, 3.0, 8.0];
        let capped = cut_with(&drawn, &asked, &[[2, 3]], 0.0).expect("a cutting line");
        assert_eq!(capped, line, "lean {lean}");
        assert_eq!(capped.darts.len(), 1);
        folds_true("V", &dart, &widths, &capped);
        // Not told: the legs are free edges with their margins, and the
        // cutting line goes into the wedge, or closes it.
        let plain = cut(&drawn, &asked).expect("a cutting line");
        assert_eq!(plain.darts.len(), 0);
        assert_ne!(plain.points, line.points);
        // Pairs that are not the legs of this outline are passed over.
        for wrong in [[2, 2], [3, 2], [9, 3], [2, 9], [1, 3], [0, 4]] {
            let line = cut_with(&drawn, &asked, &[wrong], 0.0).expect("a cutting line");
            assert_eq!(line, plain, "{wrong:?}");
        }
        // The same pair twice counts once.
        let twice = cut_with(&drawn, &asked, &[[2, 3], [2, 3]], 0.0).expect("a cutting line");
        assert_eq!(twice, capped);
        // A notch on a leg is a mark across it, as on a lip.
        let on_leg = [notch(2, v(105.0, 50.0), v(-1.0, 0.0))];
        let mut marks = Vec::new();
        notch_marks(&drawn, &asked, &capped, &on_leg, &mut marks);
        assert_eq!(marks.len(), 1);
        assert_eq!(marks[0].kind, NotchMarkKind::Mark);
        assert_eq!(marks[0].from.distance(marks[0].to), NOTCH_LEN_MM);
        assert!((0.5 * (marks[0].from + marks[0].to)).distance(v(105.0, 50.0)) < 1e-12);
    }
}

#[test]
fn a_v_with_a_stem_is_capped_from_its_first_leg_to_its_last() {
    // The dart of `darted`, each lip in two edges: from the mouth to where
    // the legs part, and the stem from there to the apex.
    let whole = darted(0.0);
    let parting = [v(104.0, 60.0), v(96.0, 60.0)];
    let mut points: Vec<DVec2> = whole.points[..whole.points.len() - 1].to_vec();
    points.insert(5, parting[0]);
    points.insert(7, parting[1]);
    let lips = [(1, RimKind::Dart); 4];
    let dart = piece_of(
        &points,
        &[
            (3, SEAM),
            (1, RimKind::Free),
            lips[0],
            lips[1],
            lips[2],
            lips[3],
            (1, RimKind::Free),
        ],
    );
    let drawn = as_a_v(&dart, [2, 5]);
    let widths = [10.0, 10.0, 0.0, 0.0, 0.0, 0.0, 10.0];
    let line = cut(&dart, &widths).expect("a cutting line");
    let capped = cut_with(&drawn, &widths, &[[2, 5]], 0.0).expect("a cutting line");
    assert_eq!(capped, line);
    assert_eq!(capped.darts.len(), 1);
    assert_eq!(capped.darts[0].edges, [2, 5]);
    // Something that is not a lip between the two: not a dart.
    let mut odd = drawn.clone();
    odd.edges[3].kind = RimKind::Seam { region: 77 };
    assert_eq!(cut_with(&odd, &widths, &[[2, 5]], 0.0), cut(&odd, &widths));
}

#[test]
fn a_piece_sewn_to_itself_has_margins_on_the_two_edges_of_its_seam() {
    // A skirt in one piece, laid flat: a rectangle whose two upright sides
    // are the two edges of the line that opens it, the same arc of the cut
    // seen from its two sides. They are not the lips of a dart: they do
    // not meet along the outline.
    let mut tube = rectangle(300.0, 200.0);
    for side in [0, 2] {
        tube.edges[side].kind = RimKind::Dart;
        tube.edges[side].arc = 7;
    }
    let plain = rectangle(300.0, 200.0);
    for widths in [[10.0; 4], [15.0, 30.0, 15.0, 0.0], [0.0, 10.0, 0.0, 10.0]] {
        // The same line as a rectangle between other pieces, to the bit:
        // the margins asked for on the seam, and no cap.
        let line = cut(&tube, &widths).expect("a cutting line");
        assert_eq!(line, cut_ok("rectangle", &plain, &widths), "{widths:?}");
        assert_eq!(line.darts.len(), 0);
    }
    // A notch of that seam is cut into its margin, as on any edge.
    let widths = [10.0; 4];
    let line = cut(&tube, &widths).expect("a cutting line");
    let mut marks = Vec::new();
    let on_seam = [notch(0, v(0.0, 80.0), v(-1.0, 0.0))];
    notch_marks(&tube, &widths, &line, &on_seam, &mut marks);
    assert_eq!(marks.len(), 1);
    assert_eq!(
        (marks[0].kind, marks[0].from, marks[0].to),
        (NotchMarkKind::Snip, v(-10.0, 80.0), v(-6.0, 80.0))
    );
    // Two lips that do meet, on the same arc, are a dart as before: the
    // one of `darted` has a cap.
    assert_eq!(cut_ok("dart", &darted(0.0), &[10.0; 5]).darts.len(), 1);
}

#[test]
fn a_piece_moved_on_the_table_moves_its_cutting_line() {
    let piece = darted(7.0);
    let widths = [10.0, 15.0, 0.0, 0.0, 5.0];
    let line = cut_ok("still", &piece, &widths);
    let by = v(1234.0, -567.0);
    let mut moved = piece.clone();
    for p in &mut moved.points {
        *p += by;
    }
    let mut ws = AllowanceWorkspace::new();
    let mut there = CutLine::new();
    let allowances = Allowances {
        widths: &widths,
        centre_x: by.x,
        centre: &[],
    };
    cut_line(&moved, allowances, &mut ws, &mut there).expect("a cutting line");
    assert_eq!(there.points.len(), line.points.len());
    for (p, q) in there.points.iter().zip(&line.points) {
        assert!(p.distance(*q + by) < GRID_TOL_MM, "{p} {q}");
    }
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// A margin: none one time in five, else up to 60 mm.
fn margin() -> impl Strategy<Value = f64> {
    prop_oneof![1 => Just(0.0), 4 => 0.5..60.0f64]
}

/// A polygon and its edges: `count` points around the origin, each at its
/// own distance (star-shaped, so simple), cut into edges at `cuts`.
fn polygon(count: usize, radii: &[f64], turns: &[f64], cuts: &[f64]) -> (PatternPiece, Vec<usize>) {
    // Clockwise in the numbers: counter-clockwise on the table.
    let points: Vec<DVec2> = (0..count)
        .map(|k| {
            let angle = -TAU * (k as f64 + 0.45 * (turns[k] - 0.5)) / count as f64;
            radii[k] * DVec2::from_angle(angle)
        })
        .collect();
    let mut starts: Vec<usize> = cuts
        .iter()
        .map(|c| ((c * count as f64) as usize).min(count - 1))
        .collect();
    starts.push(0);
    starts.sort_unstable();
    starts.dedup();
    let edges: Vec<(usize, RimKind)> = starts
        .iter()
        .enumerate()
        .map(|(k, &start)| {
            let end = starts.get(k + 1).copied().unwrap_or(count);
            (end - start, SEAM)
        })
        .collect();
    (piece_of(&points, &edges), starts)
}

/// Spiky polygons: every joint is a corner.
fn star() -> impl Strategy<Value = PatternPiece> {
    (3usize..40)
        .prop_flat_map(|count| {
            (
                Just(count),
                prop::collection::vec(20.0..300.0f64, count),
                prop::collection::vec(0.0..1.0f64, count),
                prop::collection::vec(0.0..1.0f64, 0..8),
            )
        })
        .prop_map(|(count, radii, turns, cuts)| polygon(count, &radii, &turns, &cuts).0)
}

/// Smooth blobs, as the outline of a piece is: a circle whose radius
/// changes with the angle.
fn blob() -> impl Strategy<Value = PatternPiece> {
    (
        24usize..200,
        60.0..400.0f64,
        prop::collection::vec((0.0..0.15f64, 0.0..TAU), 1..5),
        prop::collection::vec(0.0..1.0f64, 0..6),
    )
        .prop_map(|(count, radius, waves, cuts)| {
            let radii: Vec<f64> = (0..count)
                .map(|k| {
                    let angle = TAU * k as f64 / count as f64;
                    let mut r = 1.0;
                    for (n, (amplitude, phase)) in waves.iter().enumerate() {
                        r += amplitude * ((n + 1) as f64 * angle + phase).sin();
                    }
                    radius * r
                })
                .collect();
            polygon(count, &radii, &vec![0.5; count], &cuts).0
        })
}

/// Polygons of one edge a side, some of their corners cut by an edge of 0.2 to
/// 8 mm that leaves the next side by up to 27°.
fn stubby() -> impl Strategy<Value = PatternPiece> {
    (3usize..9)
        .prop_flat_map(|count| {
            (
                prop::collection::vec(60.0..350.0f64, count),
                prop::collection::vec(0.0..1.0f64, count),
                prop::collection::vec(prop::option::of((0.2..8.0f64, -0.5..0.5f64)), count),
            )
        })
        .prop_map(|(radii, turns, stubs)| {
            let big = polygon(radii.len(), &radii, &turns, &[]).0.points;
            let mut points = Vec::new();
            for (w, stub) in big.windows(2).zip(stubs) {
                points.push(w[0]);
                if let Some((length, lean)) = stub {
                    let dir = (w[1] - w[0]).normalize();
                    points.push(w[0] + length * (dir + lean * v(-dir.y, dir.x)));
                }
            }
            piece_of(&points, &vec![(1, SEAM); points.len()])
        })
        .prop_filter("simple", |piece| {
            is_simple(&piece.points) && piece.signed_area() < 0.0
        })
}

/// One margin for each edge of `piece`, from `pool`.
fn widths_of(piece: &PatternPiece, pool: &[f64]) -> Vec<f64> {
    (0..piece.edges.len())
        .map(|k| pool[k % pool.len()])
        .collect()
}

fn allowances(widths: &[f64]) -> Allowances<'_> {
    Allowances {
        widths,
        centre_x: 0.0,
        centre: &[],
    }
}

/// Everything `check` checks; the same bytes from a workspace that has
/// seen another piece; and wider margins never give a smaller pattern.
fn holds(
    what: &str,
    piece: &PatternPiece,
    other: &PatternPiece,
    pool: &[f64],
    more: &[f64],
) -> Result<(), TestCaseError> {
    let widths = widths_of(piece, pool);
    let mut ws = AllowanceWorkspace::new();
    let mut line = CutLine::new();
    let made = cut_line(piece, allowances(&widths), &mut ws, &mut line);
    if made == Err(AllowanceError::Pinched) {
        // Two allowances that touch in a point: a matter of the last digit.
        return Ok(());
    }
    prop_assert_eq!(made, Ok(()));
    check(what, piece, &widths, &line);
    prop_assert!(is_simple(&line.points));

    let mut used = AllowanceWorkspace::new();
    let mut again = CutLine::new();
    let _ = cut_line(
        other,
        allowances(&widths_of(other, more)),
        &mut used,
        &mut again,
    );
    prop_assert_eq!(
        cut_line(piece, allowances(&widths), &mut used, &mut again),
        Ok(())
    );
    prop_assert_eq!(&again, &line);

    let wider: Vec<f64> = widths
        .iter()
        .enumerate()
        .map(|(k, w)| w + more[k % more.len()])
        .collect();
    if cut_line(piece, allowances(&wider), &mut ws, &mut again).is_ok() {
        // To the grid, along the whole line.
        let slack = 1e-4 * (1.0 + line.points.len() as f64);
        prop_assert!(
            area(&again.points) >= area(&line.points) - slack,
            "{} mm² with {:?}, {} mm² with {:?}",
            area(&line.points),
            widths,
            area(&again.points),
            wider
        );
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn any_polygon_has_a_true_cutting_line(
        piece in star(),
        other in star(),
        pool in prop::collection::vec(margin(), 1..6),
        more in prop::collection::vec(margin(), 1..6),
    ) {
        holds("star", &piece, &other, &pool, &more)?;
    }

    #[test]
    fn any_blob_has_a_true_cutting_line(
        piece in blob(),
        other in star(),
        pool in prop::collection::vec(margin(), 1..6),
        more in prop::collection::vec(margin(), 1..6),
    ) {
        holds("blob", &piece, &other, &pool, &more)?;
    }

    /// One margin all round a blob: the cutting line is at that distance
    /// from the outline everywhere, corners and hollows included, to what
    /// the mitres of a polyline add (the ear of the corner of a hem stays
    /// within them).
    #[test]
    fn one_margin_all_round_is_an_offset(piece in blob(), width in 1.0..40.0f64) {
        let widths = vec![width; piece.edges.len()];
        let Ok(line) = cut(&piece, &widths) else { return Ok(()); };
        check("offset", &piece, &widths, &line);
        for p in &line.points {
            let distance = distance_to_line(&piece.points, *p);
            prop_assert!(distance >= width - GRID_TOL_MM, "{distance} of {width}");
            prop_assert!(distance <= MITER_LIMIT * width + GRID_TOL_MM, "{distance} of {width}");
        }
    }

    /// Two pieces sewn along their tops, the line across the end of the
    /// seam running on from one to the other at any angle from 60°, its
    /// margin any from none to twice that of the seam, sewn or not: their
    /// cut edges end together, and the margin of the seam is whole up to its
    /// end on both.
    #[test]
    fn the_cut_edges_of_a_seam_end_together(
        angle in 60.0..90.0f64,
        seam in 2.0..30.0f64,
        share in prop_oneof![1 => Just(0.0), 4 => 0.0..1.9f64],
        free in any::<bool>(),
    ) {
        let across = share * seam;
        // The reading is 1e-4 mm inside the cut edge: below this margin the
        // step under it, `2 across cos α`, may be thinner than that.
        prop_assume!(free || across == 0.0 || across * angle.to_radians().cos() > 1e-3);
        let (sin, cos) = angle.to_radians().sin_cos();
        let past = ((across - seam * cos) / sin).max(0.0);
        let mut ends = [0.0; 2];
        for (k, angle) in [angle, 180.0 - angle].into_iter().enumerate() {
            let piece = shoulder(angle);
            let line = cut_sewn(&piece, &[10.0, 10.0, across, seam], &[false, false, free, false]);
            prop_assert!(is_simple(&line.points));
            ends[k] = overhang(&line, seam, 1e-4);
            for t in [0.5, 0.9, 1.0 - 1e-5] {
                let edge = v(400.0 * t, -seam + 1e-3);
                prop_assert!(inside(&line.points, edge), "{edge} is cut away at {angle}°");
            }
        }
        prop_assert!((ends[0] - past).abs() < 1e-2, "{ends:?}, not {past}");
        prop_assert!((ends[0] - ends[1]).abs() < 1e-2, "{ends:?}");
    }

    /// Any corner under any two margins keeps both whole up to its end, and
    /// the narrower of the two all round it.
    #[test]
    fn no_corner_cuts_into_a_margin(
        angle in 15.0..150.0f64,
        seam in 1.0..30.0f64,
        across in 1.0..30.0f64,
        turn in 0.0..TAU,
    ) {
        // Turned on the table so that neither edge faces down: no hem.
        let turned = DVec2::from_angle(-46f64.to_radians());
        let points: Vec<DVec2> = shoulder(angle).points[..4]
            .iter()
            .map(|p| turned.rotate(*p))
            .collect();
        let piece = piece_of(&points, &[(1, SEAM); 4]);
        let line = cut(&piece, &[10.0, 10.0, across, seam]).expect("a cutting line");
        prop_assert!(is_simple(&line.points));
        let corner = turned.rotate(v(400.0, 0.0));
        let round = corner + 0.999 * seam.min(across) * DVec2::from_angle(turn);
        prop_assert!(inside(&line.points, round), "{round} is cut away");
        if angle <= 90.0 {
            let (sin, cos) = angle.to_radians().sin_cos();
            for foot in [v(0.0, -seam), across * v(sin, cos)] {
                let foot = corner + 0.999 * turned.rotate(foot);
                prop_assert!(inside(&line.points, foot), "{foot} is cut away");
            }
        }
    }

    /// A hem of any margin between two sides that lean any way within
    /// what a garment has, with any margins, the piece turned any way on
    /// the table within what leaves the hem a hem: the margin of the hem
    /// turns up onto the cutting line of the sides, the rest is what
    /// `check` asks for, and a wider hem never gives a smaller pattern.
    #[test]
    fn any_hem_turns_up_onto_the_sides(
        wide in 240.0..400.0f64,
        lean in (-38.0..30.0f64, -38.0..30.0f64),
        tilt in -15.0..15.0f64,
        sides in (margin(), margin()),
        deep in 0.5..50.0f64,
        more in 0.0..20.0f64,
    ) {
        let piece = hemmed(wide, [lean.0, lean.1], tilt);
        let widths = [sides.0.min(30.0), deep, sides.1.min(30.0), 10.0];
        let line = cut(&piece, &widths);
        prop_assert!(line.is_ok(), "{:?}", line);
        let line = line.expect("a cutting line");
        check("hem", &piece, &widths, &line);
        prop_assert!(hem_folds("hem", &piece, &widths, &line) >= 2);
        let wider = [widths[0], deep + more, widths[2], 10.0];
        let again = cut(&piece, &wider).expect("a cutting line");
        prop_assert!(area(&again.points) >= area(&line.points) - 1e-3);
    }

    /// Any polygon, with short edges next to its corners, under margins
    /// from none to 40, its edges sewn or not: a simple cutting line around
    /// the piece, the margin of every seam whole from end to end, and that
    /// of any edge whole but for the length of its neighbours, where they
    /// are not all the way to the corner; wider margins, a larger pattern.
    #[test]
    fn short_edges_leave_the_margins_of_their_neighbours(
        piece in stubby(),
        pool in prop::collection::vec(prop_oneof![1 => Just(0.0), 3 => 0.5..40.0f64], 1..7),
        more in prop::collection::vec(0.0..20.0f64, 1..5),
        free in prop::collection::vec(any::<bool>(), 24),
    ) {
        let count = piece.edges.len();
        let widths = widths_of(&piece, &pool);
        let mut ws = AllowanceWorkspace::new();
        let sewing = Sewing { legs: &[], free: &free[..count] };
        let mut line = CutLine::new();
        let made = cut_line_with(&piece, allowances(&widths), sewing, &mut ws, &mut line);
        if made == Err(AllowanceError::Pinched) { return Ok(()); }
        prop_assert_eq!(made, Ok(()));
        prop_assert!(is_simple(&line.points));
        let point = |k: usize| piece.points[k % count];
        for k in 0..count {
            let (from, to) = (point(k), point(k + 1));
            prop_assert!(inside(&line.points, from) || distance_to_line(&line.points, from) <= GRID_TOL_MM);
            let length = from.distance(to);
            let dir = (to - from) / length;
            let out = v(-dir.y, dir.x);
            // The reach of the neighbours: none over a seam; and the hems
            // are folded in their own tests.
            let (before, after) = if free[k] {
                (point(k + count - 1).distance(from), to.distance(point(k + 2)))
            } else {
                (0.0, 0.0)
            };
            if widths[k] < 0.1 || before + after + 0.2 >= length { continue; }
            for s in [before + 0.1, length - after - 0.1] {
                let p = from + s * dir + (widths[k] - 0.01) * out;
                prop_assert!(inside(&line.points, p), "edge {k} at {s} of {length}: {:?}", line.points);
            }
        }
        let wider: Vec<f64> = widths.iter().enumerate().map(|(k, w)| w + more[k % more.len()]).collect();
        let mut again = CutLine::new();
        if cut_line_with(&piece, allowances(&wider), sewing, &mut ws, &mut again).is_ok() {
            let slack = 1e-4 * (1.0 + line.points.len() as f64);
            prop_assert!(area(&again.points) >= area(&line.points) - slack, "{widths:?} {wider:?}");
        }
    }

    /// The hem is the only corner that depends on where the feet are. With
    /// every edge sewn there is none: a piece turned upside down has its
    /// cutting line turned upside down.
    #[test]
    fn a_piece_sewn_all_round_has_no_up_and_down(
        wide in 240.0..400.0f64,
        lean in (-60.0..60.0f64, -60.0..60.0f64),
        tilt in 0.0..360.0f64,
        pool in prop::collection::vec(margin(), 4),
    ) {
        let [piece, turned] = [tilt, tilt + 180.0].map(|t| hemmed(wide, [lean.0, lean.1], t));
        prop_assume!(is_simple(&piece.points));
        let [line, other] = [&piece, &turned].map(|p| cut_sewn(p, &pool, &[false; 4]));
        // `hemmed` turns about the left end of the hem.
        let back = |p: DVec2| 2.0 * v(0.0, 200.0) - p;
        for (from, to) in [(&line, &other), (&other, &line)] {
            for p in &from.points {
                let off = distance_to_line(&to.points, back(*p));
                prop_assert!(off <= 2.0 * GRID_TOL_MM, "{p} is {off} mm off");
            }
        }
    }

    /// A dart of any opening, in a top that leans any way on its two
    /// sides, under any margins: the cap folds onto the cutting line, and
    /// the cutting line stays out of the dart.
    #[test]
    fn any_dart_has_a_cap_that_folds_true(
        half_mouth in 2.0..25.0f64,
        depth in 60.0..180.0f64,
        lean in -20.0..20.0f64,
        other_lean in -20.0..20.0f64,
        margins in (0.0..30.0f64, 0.0..30.0f64),
        centre_x in prop_oneof![Just(0.0), Just(200.0)],
    ) {
        let apex = v(100.0, depth);
        let (right, left) = (v(100.0 + half_mouth, 0.0), v(100.0 - half_mouth, 0.0));
        let top = |end: DVec2, lean: f64, turn: f64| {
            let lip = (end - apex).normalize();
            let square = turn * v(-lip.y, lip.x);
            end + 70.0 * DVec2::from_angle((turn * lean).to_radians()).rotate(square)
        };
        let (far_right, far_left) = (top(right, lean, 1.0), top(left, other_lean, -1.0));
        let piece = piece_of(
            &[
                far_left,
                v(far_left.x, 250.0),
                v(far_right.x, 250.0),
                far_right,
                right,
                apex,
                left,
            ],
            &[
                (3, SEAM),
                (1, RimKind::Free),
                (1, RimKind::Dart),
                (1, RimKind::Dart),
                (1, RimKind::Free),
            ],
        );
        let widths = [10.0, margins.0, 0.0, 0.0, margins.1];
        let mut ws = AllowanceWorkspace::new();
        let mut line = CutLine::new();
        let allowances = Allowances { widths: &widths, centre_x, centre: &[] };
        prop_assert_eq!(cut_line(&piece, allowances, &mut ws, &mut line), Ok(()));
        check("dart", &piece, &widths, &line);
        folds_true("dart", &piece, &widths, &line);
        // The same dart drawn as a V: the same line.
        let drawn = as_a_v(&piece, [2, 3]);
        let capped = cut_with(&drawn, &widths, &[[2, 3]], centre_x);
        prop_assert_eq!(capped.as_ref(), Ok(&line));
        let eye = [right, apex, left, right];
        for w in line.points.windows(2) {
            for t in [0.0, 0.5] {
                let p = w[0].lerp(w[1], t);
                prop_assert!(
                    !inside(&eye, p) || distance_to_line(&eye, p) < GRID_TOL_MM,
                    "{} is in the dart", p
                );
            }
        }
    }
}
