//! Opening an edge (M3-T21, D51).
//!
//! By hand: a rectangle opened along its hem is a sector of a ring (the
//! hinges on a circle of radius `H / (ratio − 1)`, the sides radii, the
//! inner arc as long as the waist was to a hundredth); a ratio of 1 is the
//! same piece; the part with the fold does not move, bit for bit, and the
//! others do; a dart is never hinged and never slit, and the hem under it
//! shares its opening with the rest; a hem divided by a dart is opened as
//! one; a sleeve closed under the arm opens head and hem, each hinged on
//! the other; a line that is in part a seam of the piece with itself is
//! opened nowhere, one divided by a junction on both its edges (M4 review
//! G1); the legs of a V are left alone; a lengthened hem still says
//! how far it was lengthened; three sides have nothing to hinge on; too
//! much crosses; what cannot be asked.
//!
//! The fan (D59): a rectangle opened to 90 and to 45 degrees is that
//! sector of a ring, to a hundredth of a degree; the base fan of a panel
//! is the angle between its sides; a fan the piece already has is the same
//! piece, bit for bit, at a ratio of 1; the ratio is whatever the fan
//! needs, more than six times too (a whole circle skirt, a metre long, on
//! a narrow waist); what stops a fan is a slit too short for its opening,
//! an outline that would cross itself, or sixty-four times, each said as
//! what it is, with the widest fan that can be asked for; and all that
//! `spread` refuses.
//!
//! Properties (proptest, 20 000 cases): on panels of any shape, with
//! darts on the waist and on the hem, on the fold or not, lengthened or
//! not, opened along the hem, the waist or a side, the invariants of the
//! plan (M3, 2.2): every other edge keeps its length, to the bit as it is
//! stored and to the rounding as it is measured; the opened edge measures
//! ratio × base; no hinge on a dart, a centre or a prolongation; the
//! slits do not depend on the ratio; the fold stays where it was; the
//! outline is closed, covered by the same edges, the same way round and
//! does not touch itself; a refusal leaves the piece as it was; the same
//! bytes from any workspace.
//!
//! Of the fan (proptest, 4 000 cases, same panels): the fan is base +
//! turn, it is the angle between the chords of the two sides as measured
//! on the opened outline, and it grows with the ratio; `spread_to_fan`
//! gives back the fan asked for within a hundredth of a degree, with the
//! bytes `spread` writes at the ratio it returns, in 24 measures at most;
//! what it refuses it leaves alone.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::float_cmp
)]

mod allowance_common;
mod spread_common;

use allowance_common::{SEAM, distance_to_line, inside, piece_of};
use glam::DVec2;
use mou_pattern::hem::{HemWorkspace, contact_of, drop_hem, prolonged_mm};
use mou_pattern::outline::{CentreKind, Contact, PatternPiece, fold_line};
use mou_pattern::piece::RimKind;
use mou_pattern::spread::{
    FAN_RATIO_MAX, FAN_STEPS_MAX, FAN_TOL_DEG, FEW_TURN_TAN, Rigid, SLIT_STEP_MM, SPREAD_MAX,
    Spread, SpreadError, SpreadWorkspace, base_fan, spread, spread_at, spread_edges, spread_to_fan,
};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Config, TestRunner};
use spread_common::{ROUNDING_MM, check, length};

/// Across a free edge of the pieces made here: a region that is no piece.
const NOBODY: RimKind = RimKind::Seam { region: 9 };

/// The lines of the pieces made here.
const LEFT: u32 = 10;
const HEM: u32 = 11;
const RIGHT: u32 = 12;
const WAIST: u32 = 13;
const WAIST_DART: u32 = 20;
const HEM_DART: u32 = 21;

/// Rim vertices between two points of the outlines made by hand.
const RIM_STEPS: u32 = 16;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A piece with the edges `edges` (segments, kind, line) from the first
/// point. The two lips of a dart, which follow each other with the same
/// line, are the two sides of one arc.
fn piece_with(points: &[DVec2], edges: &[(usize, RimKind, u32)]) -> PatternPiece {
    let plain: Vec<(usize, RimKind)> = edges.iter().map(|&(n, kind, _)| (n, kind)).collect();
    let mut piece = piece_of(points, &plain);
    for (edge, &(_, kind, curve)) in piece.edges.iter_mut().zip(edges) {
        edge.curve = curve;
        if kind == RimKind::Dart {
            edge.arc = 1000 + curve;
        }
    }
    // A segment of an outline spans several vertices of the rim.
    for rim in &mut piece.rim_at {
        *rim *= RIM_STEPS;
    }
    place_label(&mut piece);
    piece
}

/// Puts the label of `piece` on the point of a grid farthest from its
/// outline, with the room it has there.
fn place_label(piece: &mut PatternPiece) {
    let [low, high] = piece.bbox;
    let mut best = (0.0, 0.5 * (low + high));
    for i in 1..24 {
        for j in 1..24 {
            let p = low + (high - low) * v(f64::from(i) / 24.0, f64::from(j) / 24.0);
            let room = distance_to_line(&piece.points, p);
            if inside(&piece.points, p) && room > best.0 {
                best = (room, p);
            }
        }
    }
    piece.label_at = best.1;
    piece.label_room_mm = best.0;
    piece.grain = [best.1 + v(0.0, 0.5 * best.0), best.1 - v(0.0, 0.5 * best.0)];
}

/// `piece` opened along `curve` by `ratio`.
fn opened(
    piece: &PatternPiece,
    curve: u32,
    ratio: f64,
    rigid: Rigid<'_>,
) -> Result<(PatternPiece, Spread), SpreadError> {
    let mut out = piece.clone();
    let done = spread(&mut out, curve, ratio, rigid, &mut SpreadWorkspace::new())?;
    Ok((out, done))
}

fn none() -> Rigid<'static> {
    Rigid::default()
}

/// Left side, hem, right side, waist: a rectangle of `w` by `h`, every
/// side one segment.
fn rectangle(w: f64, h: f64) -> PatternPiece {
    piece_with(
        &[v(0.0, 0.0), v(0.0, h), v(w, h), v(w, 0.0)],
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, NOBODY, WAIST),
        ],
    )
}

/// Where the lines `a` and `b` (two points each) meet.
fn meet(a: [DVec2; 2], b: [DVec2; 2]) -> DVec2 {
    let (d, e) = (a[1] - a[0], b[1] - b[0]);
    a[0] + d * ((b[0] - a[0]).perp_dot(e) / d.perp_dot(e))
}

// ---------------------------------------------------------------------------
// By hand
// ---------------------------------------------------------------------------

#[test]
fn a_rectangle_opened_along_its_hem_is_a_sector_of_a_ring() {
    let mut worst_arc: f64 = 0.0;
    let mut worst_circle: f64 = 0.0;
    for (w, h, ratio) in [
        (300.0, 500.0, 1.6),
        (180.0, 600.0, 2.0),
        (350.0, 620.0, 1.3),
        (700.0, 500.0, 1.5),
        (175.0, 500.0, 2.0),
        (240.0, 300.0, 1.25),
    ] {
        let what = format!("{w} × {h} at {ratio}");
        let piece = rectangle(w, h);
        let (ring, done) = opened(&piece, HEM, ratio, none()).expect("a sector");
        check(&what, &piece, &ring, HEM, ratio, none(), done);
        let slits = (w / SLIT_STEP_MM).ceil() as u32;
        assert_eq!(done.slits, slits, "{what}");
        assert!(
            (done.added_mm - (ratio - 1.0) * w).abs() < ROUNDING_MM,
            "{what}"
        );
        // The sides: two straight radii of the length they had.
        let (left, right) = (ring.edge_points(0), ring.edge_points(2));
        assert_eq!((left.len(), right.len()), (2, 2), "{what}");
        assert!(
            (left[0].distance(left[1]) - h).abs() < ROUNDING_MM,
            "{what}"
        );
        assert!(
            (right[0].distance(right[1]) - h).abs() < ROUNDING_MM,
            "{what}"
        );
        let centre = meet([left[0], left[1]], [right[0], right[1]]);
        // The hinges are on a circle about the point where the sides meet,
        // of radius H / (ratio − 1) to a few hundredths of a millimetre:
        // the hem is a polygon, and so is the waist.
        let radius = h / (ratio - 1.0);
        let waist = ring.edge_points(3);
        assert_eq!(waist.len(), slits as usize + 2, "{what}: a hinge a slit");
        let inner = waist[1].distance(centre);
        assert!((inner - radius).abs() < 0.02, "{what}: {inner}");
        for hinge in &waist[1..waist.len() - 1] {
            worst_circle = worst_circle.max((hinge.distance(centre) - inner).abs());
        }
        // The waist is as long as it was, and it is the inner arc of the
        // sector: radius × angle, to a hundredth of a millimetre.
        assert_eq!(ring.edges[3].len_mm, w, "{what}");
        assert!((length(waist) - w).abs() < ROUNDING_MM, "{what}");
        let (a, b) = (left[1] - left[0], right[0] - right[1]);
        let angle = a.perp_dot(b).atan2(a.dot(b)).abs();
        assert!(
            (angle.to_degrees() - done.turn_deg).abs() < 1e-9,
            "{what}: {} and {}",
            angle.to_degrees(),
            done.turn_deg
        );
        worst_arc = worst_arc.max((radius * angle - w).abs());
        // The hem is redrawn through one point between every two slits,
        // and they are all on one circle with its two ends: the outer arc,
        // H beyond the middles of the chords of the waist.
        let hem = ring.edge_points(1);
        assert_eq!(hem.len(), slits as usize + 1, "{what}: a point a part");
        let outer = hem[0].distance(centre);
        let turn = 0.5 * angle / f64::from(slits);
        assert!((outer - (inner * turn.cos() + h)).abs() < 1e-8, "{what}");
        // Which is what says the radius of the inner one: a chord of the
        // hem is the ratio times one of the waist.
        assert!(
            (inner - h / (ratio - turn.cos())).abs() < 1e-8,
            "{what}: {inner}"
        );
        for point in hem {
            worst_circle = worst_circle.max((point.distance(centre) - outer).abs());
        }
        assert!((length(hem) - ratio * w).abs() < ROUNDING_MM, "{what}");
        // Evenly: every chord is the ratio times the step of the slits.
        let chord = ratio * w / f64::from(slits);
        for pair in hem.windows(2) {
            assert!(
                (pair[0].distance(pair[1]) - chord).abs() < ROUNDING_MM,
                "{what}"
            );
        }
    }
    println!(
        "sector of a ring: inner arc off by {worst_arc:.6} mm, circles by {worst_circle:.2e} mm"
    );
    assert!(worst_arc < 0.01, "the inner arc is off by {worst_arc} mm");
    assert!(worst_circle < 1e-8, "off the circles by {worst_circle} mm");
}

#[test]
fn a_quarter_of_a_circle_is_a_quarter_turn() {
    // Half a front of a circle skirt: the waist a quarter of a circle of
    // 700 mm, the hem 500 mm further out.
    let (w, h) = (175.0, 500.0);
    let radius = w / std::f64::consts::FRAC_PI_2;
    let ratio = 1.0 + h / radius;
    let piece = rectangle(w, h);
    let (ring, done) = opened(&piece, HEM, ratio, none()).expect("a quarter");
    check("a quarter", &piece, &ring, HEM, ratio, none(), done);
    println!("a quarter of a circle: {} degrees", done.turn_deg);
    // Chords of 5 mm on a circle of 111 mm: the angle is that of the
    // polygon, a hundredth of a degree more than that of the arc.
    assert!((done.turn_deg - 90.0).abs() < 0.02, "{}", done.turn_deg);
}

// ---------------------------------------------------------------------------
// The fan (D59)
// ---------------------------------------------------------------------------

/// The fan of `piece` along `curve`, degrees between −180 and 180, read
/// off its outline with the trigonometry of the library: how far the chord
/// of the side after the edges along the line is turned from the chord of
/// the side before them, each from its far end to the line. A side is the
/// line that leaves the end, darts included.
fn fan_measured(piece: &PatternPiece, curve: u32) -> f64 {
    let edges = &piece.edges;
    let count = edges.len();
    let along = |e: usize| edges[e].curve == curve && edges[e].kind != RimKind::Dart;
    // The first edge along the line: the one after an edge that is not a
    // dart and is not along it.
    let first = (0..count)
        .find(|&e| {
            let mut back = (e + count - 1) % count;
            while edges[back].kind == RimKind::Dart {
                back = (back + count - 1) % count;
            }
            along(e) && !along(back)
        })
        .expect("an edge along the line");
    let step = |e: usize, forward: bool| (e + if forward { 1 } else { count - 1 }) % count;
    // The last edge of what starts at `e` and goes on along the line of
    // `e`, with nothing but darts in between.
    let reach = |mut e: usize, forward: bool| {
        while edges[e].kind == RimKind::Dart {
            e = step(e, forward);
        }
        let line = edges[e].curve;
        let mut last = e;
        let mut at = step(e, forward);
        while at != first && (edges[at].kind == RimKind::Dart || edges[at].curve == line) {
            if edges[at].kind != RimKind::Dart {
                last = at;
            }
            at = step(at, forward);
        }
        last
    };
    let last = reach(first, true);
    let start = |e: usize| piece.points[edges[e].line.start as usize];
    let end = |e: usize| piece.points[edges[e].line.end as usize - 1];
    let before = start(first) - start(reach(step(first, false), false));
    let after = end(last) - end(reach(step(last, true), true));
    after.perp_dot(before).atan2(before.dot(after)).to_degrees()
}

/// The difference of two angles, degrees, whatever turns they are in.
fn apart_deg(a: f64, b: f64) -> f64 {
    ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs()
}

/// `piece` opened along `curve` to the fan `fan`, the ratio, and how many
/// measures it took.
fn fanned(
    piece: &PatternPiece,
    curve: u32,
    fan: f64,
    rigid: Rigid<'_>,
) -> Result<(PatternPiece, Spread, f64, u32), SpreadError> {
    let mut out = piece.clone();
    let mut ws = SpreadWorkspace::new();
    let (done, ratio) = spread_to_fan(&mut out, curve, fan, rigid, &mut ws)?;
    Ok((out, done, ratio, ws.fan_steps()))
}

/// A panel with a level waist of `waist` mm centred over a level hem of
/// `hem` mm, `h` below it.
fn trapezoid(waist: f64, hem: f64, h: f64) -> PatternPiece {
    let left = 0.5 * (hem - waist);
    piece_with(
        &[v(left, 0.0), v(0.0, h), v(hem, h), v(left + waist, 0.0)],
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, NOBODY, WAIST),
        ],
    )
}

#[test]
fn a_rectangle_opened_to_a_fan_is_that_sector_of_a_ring() {
    let mut worst: f64 = 0.0;
    let mut worst_arc: f64 = 0.0;
    for (w, h, fan) in [
        (175.0, 500.0, 90.0),
        (175.0, 500.0, 45.0),
        (350.0, 620.0, 90.0),
        (350.0, 620.0, 45.0),
        (240.0, 300.0, 90.0),
        (240.0, 300.0, 45.0),
        (300.0, 200.0, 180.0),
        (300.0, 200.0, 270.0),
    ] {
        let what = format!("{w} × {h} to {fan}");
        let piece = rectangle(w, h);
        let (ring, done, ratio, steps) = fanned(&piece, HEM, fan, none()).expect("a sector");
        check(&what, &piece, &ring, HEM, ratio, none(), done);
        assert_eq!(done.fan_deg, done.turn_deg, "{what}: a base of none");
        assert!(
            (done.fan_deg - fan).abs() <= FAN_TOL_DEG,
            "{what}: {done:?}"
        );
        assert!(steps <= 5, "{what}: {steps} measures");
        // The sides are radii of the length they had, at the angle asked
        // for as the library measures it.
        let (left, right) = (ring.edge_points(0), ring.edge_points(2));
        assert_eq!((left.len(), right.len()), (2, 2), "{what}");
        let (a, b) = (left[1] - left[0], right[0] - right[1]);
        assert!((a.length() - h).abs() < ROUNDING_MM, "{what}");
        assert!((b.length() - h).abs() < ROUNDING_MM, "{what}");
        let angle = fan_measured(&ring, HEM);
        assert!(apart_deg(angle, done.fan_deg) < 1e-9, "{what}: {angle}");
        worst = worst.max(apart_deg(angle, fan));
        if fan < 180.0 {
            // The hinges on a circle of radius H / (ratio − 1) about the
            // point where the sides meet, the waist its arc.
            let centre = meet([left[0], left[1]], [right[0], right[1]]);
            let radius = h / (ratio - 1.0);
            let waist = ring.edge_points(3);
            let inner = waist[1].distance(centre);
            assert!((inner - radius).abs() < 0.02, "{what}: {inner}");
            for hinge in &waist[1..waist.len() - 1] {
                assert!((hinge.distance(centre) - inner).abs() < 1e-8, "{what}");
            }
            // The waist is a polygon of 5 mm chords in its arc, which is
            // longer by w x² / 6, x half the angle of a chord.
            let off = (radius * fan.to_radians() - w).abs();
            let half = 0.5 * SLIT_STEP_MM / radius;
            let polygon = w * half * half / 6.0;
            assert!(
                off < polygon + radius * FAN_TOL_DEG.to_radians(),
                "{what}: the inner arc is off by {off} mm"
            );
            worst_arc = worst_arc.max(off);
        }
        println!(
            "{what}: {} degrees at {ratio} in {steps} measures",
            done.fan_deg
        );
    }
    println!("sectors by their fan: off by {worst:.2e} degrees, inner arc by {worst_arc:.4} mm");
    assert!(worst <= FAN_TOL_DEG, "off by {worst} degrees");
}

#[test]
fn the_base_fan_is_the_angle_between_the_sides() {
    let mut ws = SpreadWorkspace::new();
    assert_eq!(
        base_fan(&rectangle(200.0, 300.0), HEM, none(), &mut ws),
        Ok(0.0)
    );
    for (waist, hem, h) in [
        (200.0, 300.0, 400.0),
        (200.0, 201.0, 800.0),
        (100.0, 900.0, 300.0),
        (50.0, 1650.0, 40.0),
        (300.0, 200.0, 400.0),
        (700.0, 100.0, 250.0),
    ] {
        let piece = trapezoid(waist, hem, h);
        let by_hand = 2.0 * (0.5 * (hem - waist) / h).atan().to_degrees();
        let what = format!("{waist} over {hem}, {h} tall");
        let base = base_fan(&piece, HEM, none(), &mut ws).expect("a fan");
        assert!((base - by_hand).abs() < 1e-12, "{what}: {base}, {by_hand}");
        assert!((fan_measured(&piece, HEM) - base).abs() < 1e-12, "{what}");
        // Seen from the waist the sides close as they open from the hem.
        let from_waist = base_fan(&piece, WAIST, none(), &mut ws).expect("a fan");
        assert!((from_waist + by_hand).abs() < 1e-12, "{what}: {from_waist}");
        // On the fold: from the centre to the side.
        let half = piece_with(
            &[v(0.0, 0.0), v(0.0, h), v(0.5 * hem, h), v(0.5 * waist, 0.0)],
            &[
                (1, SEAM, LEFT),
                (1, NOBODY, HEM),
                (1, SEAM, RIGHT),
                (1, NOBODY, WAIST),
            ],
        );
        let centre = [Some(CentreKind::Fold), None, None, None];
        let rigid = Rigid {
            centre: &centre,
            legs: &[],
            rise: &[],
        };
        let from_centre = base_fan(&half, HEM, rigid, &mut ws).expect("a fan");
        assert!((from_centre - 0.5 * by_hand).abs() < 1e-12, "{what}");
        // Opened, the fan is the base and the turn.
        if hem > waist {
            let (out, done) = opened(&piece, HEM, 1.2, none()).expect("opened");
            assert_eq!(done.fan_deg, base + done.turn_deg, "{what}");
            assert!(apart_deg(fan_measured(&out, HEM), done.fan_deg) < 1e-9);
        }
    }
    // What has no fan.
    let piece = rectangle(200.0, 300.0);
    assert_eq!(
        base_fan(&piece, 99, none(), &mut ws),
        Err(SpreadError::Edge)
    );
    let triangle = piece_with(
        &[v(100.0, 0.0), v(0.0, 300.0), v(200.0, 300.0)],
        &[(1, SEAM, LEFT), (1, NOBODY, HEM), (1, SEAM, RIGHT)],
    );
    assert_eq!(
        base_fan(&triangle, HEM, none(), &mut ws),
        Err(SpreadError::NoPivot)
    );
    let mut broken = piece.clone();
    broken.points[0].x += 1.0;
    assert_eq!(
        base_fan(&broken, HEM, none(), &mut ws),
        Err(SpreadError::Malformed)
    );
    assert_eq!(
        base_fan(&PatternPiece::new(), HEM, none(), &mut ws),
        Ok(0.0)
    );
}

#[test]
fn a_fan_the_piece_has_is_the_same_piece() {
    let piece = trapezoid(200.0, 300.0, 400.0);
    let mut ws = SpreadWorkspace::new();
    let base = base_fan(&piece, HEM, none(), &mut ws).expect("a fan");
    assert!(base > 14.0 && base < 15.0, "{base}");
    let closed = Spread {
        fan_deg: base,
        ..Spread::default()
    };
    for fan in [
        base,
        base + FAN_TOL_DEG,
        base - 1e-9,
        10.0,
        0.0,
        -45.0,
        -400.0,
    ] {
        let mut same = piece.clone();
        assert_eq!(
            spread_to_fan(&mut same, HEM, fan, none(), &mut ws),
            Ok((closed, 1.0)),
            "{fan}"
        );
        assert_eq!(same, piece, "{fan}");
        assert_eq!(ws.fan_steps(), 0, "{fan}");
    }
    // A little more is an opening.
    let (out, done, ratio, _) = fanned(&piece, HEM, base + 0.5, none()).expect("opened");
    assert!(ratio > 1.0 && !done.is_none() && out != piece, "{done:?}");
    assert!((done.fan_deg - base - 0.5).abs() <= FAN_TOL_DEG, "{done:?}");
    // An outline that is not there yet.
    let mut empty = PatternPiece::new();
    assert_eq!(
        spread_to_fan(&mut empty, HEM, 90.0, none(), &mut ws),
        Ok((Spread::default(), 1.0))
    );
    assert!(empty.is_empty());
}

#[test]
fn a_fan_takes_the_ratio_it_needs_up_to_sixty_four_times() {
    let mut ws = SpreadWorkspace::new();
    // Six times is the most a ratio of the document opens by, not a fan:
    // a hem of 100 mm, 800 mm from the waist, is at 36 degrees then.
    let tall = rectangle(100.0, 800.0);
    let (_, six) = opened(&tall, HEM, SPREAD_MAX, none()).expect("six times");
    assert!(six.fan_deg > 35.0 && six.fan_deg < 37.0, "{six:?}");
    for fan in [six.fan_deg, six.fan_deg + 0.02, 45.0, 90.0, 180.0] {
        let (out, done, ratio, steps) = fanned(&tall, HEM, fan, none()).expect("a fan");
        check(
            &format!("tall to {fan}"),
            &tall,
            &out,
            HEM,
            ratio,
            none(),
            done,
        );
        assert!((done.fan_deg - fan).abs() <= FAN_TOL_DEG, "{fan}: {done:?}");
        assert!(steps <= 5, "{fan}: {steps} measures");
        // The ratio opens the same outline again, as a ratio found for a
        // fan; as one of the document only up to six times.
        let mut again = tall.clone();
        assert_eq!(spread_at(&mut again, HEM, ratio, none(), &mut ws), Ok(done));
        assert_eq!(again, out, "{fan}");
        if ratio > SPREAD_MAX {
            let mut same = tall.clone();
            assert_eq!(
                spread(&mut same, HEM, ratio, none(), &mut ws),
                Err(SpreadError::Ratio)
            );
            assert_eq!(same, tall, "{fan}");
        }
        assert_eq!(fan > six.fan_deg + FAN_TOL_DEG, ratio > SPREAD_MAX, "{fan}");
    }
    // Sixty-four times is the most there is: a gore of 20 mm, 1.5 m long,
    // is at 48 degrees then, and says so.
    let gore = rectangle(20.0, 1500.0);
    let mut out = gore.clone();
    let most = spread_at(&mut out, HEM, FAN_RATIO_MAX, none(), &mut ws).expect("64 times");
    assert!(most.fan_deg > 47.0 && most.fan_deg < 49.0, "{most:?}");
    for fan in [most.fan_deg + 0.02, 90.0, 360.0, 1e9] {
        let mut same = gore.clone();
        assert_eq!(
            spread_to_fan(&mut same, HEM, fan, none(), &mut ws),
            Err(SpreadError::Ratio),
            "{fan}"
        );
        assert_eq!(same, gore, "{fan}");
        assert_eq!(ws.fan_most(), Some(most.fan_deg), "{fan}");
        assert!(ws.fan_steps() <= 3, "{fan}: {} measures", ws.fan_steps());
    }
    let mut same = gore.clone();
    assert_eq!(
        spread_at(&mut same, HEM, FAN_RATIO_MAX + 0.001, none(), &mut ws),
        Err(SpreadError::Ratio)
    );
    // The widest fan can be asked for.
    let mut widest = gore.clone();
    let (done, ratio) =
        spread_to_fan(&mut widest, HEM, most.fan_deg, none(), &mut ws).expect("the widest");
    assert!(ratio > 63.9 && ratio <= FAN_RATIO_MAX, "{ratio}");
    assert!((done.fan_deg - most.fan_deg).abs() <= FAN_TOL_DEG);
    assert_eq!(ws.fan_most(), None);
}

#[test]
fn a_fan_that_cannot_be_had_is_refused_and_the_piece_is_as_it_was() {
    let mut ws = SpreadWorkspace::new();
    let mut refuse = |piece: &PatternPiece, curve: u32, fan: f64, rigid: Rigid<'_>| {
        let mut same = piece.clone();
        let error = spread_to_fan(&mut same, curve, fan, rigid, &mut ws).expect_err("a refusal");
        assert_eq!(&same, piece, "{error}");
        assert!(ws.fan_steps() <= FAN_STEPS_MAX);
        (error, ws.fan_most())
    };
    // Not a number.
    let piece = rectangle(200.0, 300.0);
    for fan in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert_eq!(refuse(&piece, HEM, fan, none()), (SpreadError::Ratio, None));
    }
    // As `spread`, whatever the fan: also one the piece has.
    for fan in [-10.0, 30.0] {
        assert_eq!(refuse(&piece, 99, fan, none()), (SpreadError::Edge, None));
        let centre = [Some(CentreKind::Fold), None, None, None];
        let rigid = Rigid {
            centre: &centre,
            legs: &[],
            rise: &[],
        };
        assert_eq!(refuse(&piece, LEFT, fan, rigid), (SpreadError::Edge, None));
        let rigid = Rigid {
            centre: &[None; 3],
            legs: &[],
            rise: &[],
        };
        assert_eq!(
            refuse(&piece, HEM, fan, rigid),
            (SpreadError::Malformed, None)
        );
        let triangle = piece_with(
            &[v(100.0, 0.0), v(0.0, 300.0), v(200.0, 300.0)],
            &[(1, SEAM, LEFT), (1, NOBODY, HEM), (1, SEAM, RIGHT)],
        );
        assert_eq!(
            refuse(&triangle, HEM, fan, none()),
            (SpreadError::NoPivot, None)
        );
    }
    // Across there is only a centre: no slit, found when one is looked
    // for.
    let centre = [None, None, None, Some(CentreKind::Seam)];
    let rigid = Rigid {
        centre: &centre,
        legs: &[],
        rise: &[],
    };
    assert_eq!(
        refuse(&piece, HEM, 30.0, rigid),
        (SpreadError::NoPivot, None)
    );
    // A band opened all the way round and more would lie on itself: it
    // is the outline, and there is no saying how far it goes.
    let band = rectangle(600.0, 60.0);
    for fan in [361.0, 400.0, 720.0] {
        assert_eq!(
            refuse(&band, HEM, fan, none()),
            (SpreadError::Crossing, None),
            "{fan}"
        );
    }
    let (out, done, ratio, _) = fanned(&band, HEM, 300.0, none()).expect("most of a ring");
    check("most of a ring", &band, &out, HEM, ratio, none(), done);
    assert!((done.fan_deg - 300.0).abs() <= FAN_TOL_DEG, "{done:?}");
    // Slits too short for their opening. The hem is redrawn through the
    // middles of what is between the slits, 2.5 mm either side of a hinge
    // that is 1.5 mm away: they are furthest apart in line with it, when
    // the slit has opened by 2 atan(1.5 / 2.5), and there are 120 slits.
    let strip = rectangle(600.0, 1.5);
    let (error, most) = refuse(&strip, HEM, 1e5, none());
    assert_eq!(error, SpreadError::Turn, "slits too short");
    let most = most.expect("the widest fan");
    let each = 2.0 * (1.5_f64 / 2.5).atan().to_degrees();
    // Just short of it: so near to in line the opening grows as the square
    // root of what the ratio lacks.
    assert!(most < 120.0 * each && most > 120.0 * each - 0.5, "{most}");
    // That fan is not refused for its slits: the outline lies on itself.
    assert_eq!(
        refuse(&strip, HEM, most, none()),
        (SpreadError::Crossing, None)
    );
    // Four hems of one line, each hinged on the next: several runs, and
    // the limit is not looked for.
    let frame = piece_with(
        &[v(0.0, 0.0), v(0.0, 300.0), v(200.0, 300.0), v(200.0, 0.0)],
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, NOBODY, HEM),
        ],
    );
    let (error, most) = refuse(&frame, HEM, 1e5, none());
    assert!(
        matches!(error, SpreadError::Crossing | SpreadError::Turn),
        "{error}"
    );
    assert_eq!(most, None);
}

/// A front like that of the reference circle skirt at its smallest size:
/// on the fold, the hem line 40 mm under a waist of 151 mm and hardly
/// longer than it, lengthened by `drop` mm. Six times its hem is about 86
/// degrees at 600 mm and 60 at a metre, as there (review M3-c-1, M1).
fn skirt_front(drop: f64) -> Panel {
    Panel {
        waist: 151.0,
        hem: 153.0,
        height: 40.0,
        shift: 0.0,
        dip: 3.0,
        sag: 2.0,
        segments: [6, 8, 1],
        waist_dart: None,
        hem_dart: None,
        fold: true,
        stride: 16,
        drop: Some(drop),
    }
}

#[test]
fn a_whole_wheel_is_cut_whatever_the_length_of_the_skirt() {
    // A quarter of a circle for half a front: the hem is as many times its
    // line as the skirt is long, and six times is no limit to it.
    let mut ws = SpreadWorkspace::new();
    for (drop, fan) in [
        (300.0, 90.0),
        (500.0, 90.0),
        (600.0, 90.0),
        (700.0, 90.0),
        (1000.0, 90.0),
        (1500.0, 90.0),
        (1000.0, 67.5),
        (1000.0, 45.0),
    ] {
        let what = format!("a skirt of {drop} mm to {fan}");
        let panel = skirt_front(drop);
        let piece = panel.piece().expect("a skirt");
        let centre = panel.centre(&piece);
        let rigid = Rigid {
            centre: &centre,
            legs: &[],
            rise: &[],
        };
        let base = base_fan(&piece, HEM, rigid, &mut ws).expect("a fan");
        let mut at_six = piece.clone();
        // What six times comes to: on a short skirt, past the fold.
        let six = spread(&mut at_six, HEM, SPREAD_MAX, rigid, &mut ws)
            .map_or(f64::INFINITY, |six| six.fan_deg);
        let (out, done, ratio, steps) = fanned(&piece, HEM, fan, rigid).expect("a wheel");
        println!(
            "{what}: from {base:.2}, {six:.1} at six times; {:.4} at {ratio:.4} in {steps} measures",
            done.fan_deg
        );
        check(&what, &piece, &out, HEM, ratio, rigid, done);
        assert!(
            (done.fan_deg - fan).abs() <= FAN_TOL_DEG,
            "{what}: {done:?}"
        );
        assert!(
            apart_deg(fan_measured(&out, HEM), fan) <= FAN_TOL_DEG + 1e-6,
            "{what}"
        );
        assert!(steps <= 5, "{what}: {steps} measures");
        assert_eq!(six < fan - FAN_TOL_DEG, ratio > SPREAD_MAX, "{what}");
        let mut again = piece.clone();
        assert_eq!(spread_at(&mut again, HEM, ratio, rigid, &mut ws), Ok(done));
        assert_eq!(again, out, "{what}");
        // The longer the skirt, the larger the ratio.
        if fan > 80.0 {
            assert_eq!(drop >= 600.0, ratio > SPREAD_MAX, "{what}: {ratio}");
        }
    }
}

#[test]
fn a_ratio_of_one_is_the_same_piece_and_so_is_nothing_to_speak_of() {
    let piece = rectangle(200.0, 300.0);
    let mut ws = SpreadWorkspace::new();
    for ratio in [1.0, 1.0 + 1e-9, 1.00004] {
        let mut same = piece.clone();
        assert_eq!(
            spread(&mut same, HEM, ratio, none(), &mut ws),
            Ok(Spread::default())
        );
        assert_eq!(same, piece, "{ratio}");
    }
    // Also along a line the piece does not have.
    let mut same = piece.clone();
    assert_eq!(
        spread(&mut same, 99, 1.0, none(), &mut ws),
        Ok(Spread::default())
    );
    // An outline that is not there yet.
    let mut empty = PatternPiece::new();
    assert_eq!(
        spread(&mut empty, HEM, 2.0, none(), &mut ws),
        Ok(Spread::default())
    );
    assert!(empty.is_empty());
}

#[test]
fn what_cannot_be_asked_is_refused_and_the_piece_is_as_it_was() {
    let piece = rectangle(200.0, 300.0);
    let mut ws = SpreadWorkspace::new();
    let mut refuse = |piece: &PatternPiece, curve: u32, ratio: f64, rigid: Rigid<'_>| {
        let mut same = piece.clone();
        let error = spread(&mut same, curve, ratio, rigid, &mut ws).expect_err("a refusal");
        assert_eq!(&same, piece, "{error}");
        error
    };
    for ratio in [0.5, 0.999, 6.0001, -2.0, f64::NAN, f64::INFINITY] {
        assert_eq!(refuse(&piece, HEM, ratio, none()), SpreadError::Ratio);
    }
    assert_eq!(refuse(&piece, 99, 2.0, none()), SpreadError::Edge);
    // Along a centre, of any kind.
    for kind in [CentreKind::Fold, CentreKind::Seam, CentreKind::Open] {
        let centre = [Some(kind), None, None, None];
        let rigid = Rigid {
            centre: &centre,
            legs: &[],
            rise: &[],
        };
        assert_eq!(refuse(&piece, LEFT, 2.0, rigid), SpreadError::Edge);
    }
    // Kinds for another outline.
    let rigid = Rigid {
        centre: &[None; 3],
        legs: &[],
        rise: &[],
    };
    assert_eq!(refuse(&piece, HEM, 2.0, rigid), SpreadError::Malformed);
    // An outline that is not closed.
    let mut broken = piece.clone();
    broken.points[0].x += 1.0;
    assert_eq!(refuse(&broken, HEM, 2.0, none()), SpreadError::Malformed);
    // Three sides: the two sides of the hem meet, nothing is across.
    let triangle = piece_with(
        &[v(100.0, 0.0), v(0.0, 300.0), v(200.0, 300.0)],
        &[(1, SEAM, LEFT), (1, NOBODY, HEM), (1, SEAM, RIGHT)],
    );
    assert_eq!(refuse(&triangle, HEM, 2.0, none()), SpreadError::NoPivot);
    // A hem between two stretches of one line: nothing across either.
    let lens = piece_with(
        &[v(0.0, 0.0), v(0.0, 300.0), v(200.0, 300.0), v(200.0, 0.0)],
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, SEAM, LEFT),
            (1, SEAM, LEFT),
        ],
    );
    assert_eq!(refuse(&lens, HEM, 2.0, none()), SpreadError::NoPivot);
    // Across there is only a centre: nothing that may bend.
    let centre = [None, None, None, Some(CentreKind::Seam)];
    let rigid = Rigid {
        centre: &centre,
        legs: &[],
        rise: &[],
    };
    assert_eq!(refuse(&piece, HEM, 2.0, rigid), SpreadError::NoPivot);
    // A band opened all the way round and more: it would lie on itself.
    let band = rectangle(600.0, 60.0);
    assert_eq!(refuse(&band, HEM, 2.0, none()), SpreadError::Crossing);
    // Slits too short for their opening.
    let strip = rectangle(600.0, 1.5);
    assert_eq!(refuse(&strip, HEM, 6.0, none()), SpreadError::Turn);
    // The largest ratio is fine where there is room.
    let tall = rectangle(100.0, 800.0);
    let (ring, done) = opened(&tall, HEM, SPREAD_MAX, none()).expect("six times");
    check("six times", &tall, &ring, HEM, SPREAD_MAX, none(), done);
}

#[test]
fn the_part_on_the_fold_does_not_move() {
    let piece = rectangle(180.0, 600.0);
    let centre = [Some(CentreKind::Fold), None, None, None];
    let rigid = Rigid {
        centre: &centre,
        legs: &[],
        rise: &[],
    };
    let (flared, done) = opened(&piece, HEM, 1.8, rigid).expect("a flare");
    check("on the fold", &piece, &flared, HEM, 1.8, rigid, done);
    // The fold, and the first half step of the waist beside it, square to
    // it as it was: to the bit. The hem leaves the fold as a polygon in
    // an arc that is square to it does: by half the turn of a slit.
    assert_eq!(flared.edge_points(0), piece.edge_points(0));
    let hem = flared.edge_points(1);
    assert_eq!(hem[0], v(0.0, 600.0));
    let first = hem[1] - hem[0];
    assert!((first.length() - 1.8 * SLIT_STEP_MM).abs() < ROUNDING_MM);
    let slits = f64::from(done.slits);
    let lean = (first.y / first.x).atan().to_degrees();
    assert!((lean + 0.5 * done.turn_deg / slits).abs() < 1e-9, "{lean}");
    let waist = flared.edge_points(3);
    assert_eq!(waist[waist.len() - 1], v(0.0, 0.0));
    assert_eq!(waist[waist.len() - 2], v(0.5 * SLIT_STEP_MM, 0.0));
    // Everything else is beside the fold, never across it.
    assert!(flared.points.iter().all(|p| p.x >= 0.0));
    // Without a centre the middle stays, and the piece opens evenly: the
    // two sides lean by the same angle.
    let (even, done) = opened(&piece, HEM, 1.8, none()).expect("a flare");
    check("no centre", &piece, &even, HEM, 1.8, none(), done);
    let lean = |side: &[DVec2]| {
        let d = side[1] - side[0];
        (d.x / d.y).abs()
    };
    let (left, right) = (lean(even.edge_points(0)), lean(even.edge_points(2)));
    assert!((left - right).abs() < 1e-9, "{left} and {right}");
    // A centre that is sewn stays too, as the fold does.
    let centre = [None, None, Some(CentreKind::Seam), None];
    let rigid = Rigid {
        centre: &centre,
        legs: &[],
        rise: &[],
    };
    let (back, done) = opened(&piece, HEM, 1.8, rigid).expect("a flare");
    check("centre sewn", &piece, &back, HEM, 1.8, rigid, done);
    assert_eq!(back.edge_points(2), piece.edge_points(2));
    // Too far, and the piece would reach across its fold.
    let centre = [Some(CentreKind::Fold), None, None, None];
    let rigid = Rigid {
        centre: &centre,
        legs: &[],
        rise: &[],
    };
    let wide = rectangle(400.0, 100.0);
    assert_eq!(
        opened(&wide, HEM, 2.0, rigid).map(|_| ()),
        Err(SpreadError::Crossing)
    );
}

/// A panel of 300 by 500 with a dart of 20 by 150 in the middle of its
/// waist, leaning to the right: left, hem, right, waist, lip, lip, waist.
fn darted() -> PatternPiece {
    piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 500.0),
            v(300.0, 500.0),
            v(300.0, 0.0),
            v(160.0, 0.0),
            v(175.0, 75.0),
            v(190.0, 150.0),
            v(165.0, 75.0),
            v(140.0, 0.0),
        ],
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, NOBODY, WAIST),
            (2, RimKind::Dart, WAIST_DART),
            (2, RimKind::Dart, WAIST_DART),
            (1, NOBODY, WAIST),
        ],
    )
}

#[test]
fn a_dart_is_not_slit_and_not_hinged() {
    let piece = darted();
    let (flared, done) = opened(&piece, HEM, 1.5, none()).expect("a flare");
    check(
        "a dart on the waist",
        &piece,
        &flared,
        HEM,
        1.5,
        none(),
        done,
    );
    // The lips have the points they had; the two stretches of waist have
    // the hinges.
    assert_eq!(flared.edge_points(4).len(), 3);
    assert_eq!(flared.edge_points(5).len(), 3);
    let hinges = flared.edge_points(3).len() + flared.edge_points(6).len() - 4;
    assert_eq!(hinges as u32, done.slits);
    // Sixty slits fit the hem; those that would run into the dart are not
    // made, and the others open a little more.
    assert!(done.slits < 60 && done.slits > 45, "{done:?}");
    assert!((flared.edges[1].len_mm - 450.0).abs() < ROUNDING_MM);
    // The same slits whatever the ratio.
    let (more, further) = opened(&piece, HEM, 2.5, none()).expect("a flare");
    assert_eq!(further.slits, done.slits);
    assert_eq!(more.rim_at, flared.rim_at);
    // The waist opened: hinged on the hem, and the dart goes with its part.
    let (gathered, done) = opened(&piece, WAIST, 1.4, none()).expect("a gathered waist");
    check("the waist", &piece, &gathered, WAIST, 1.4, none(), done);
    assert!((gathered.edges[3].len_mm - 1.4 * 140.0).abs() < ROUNDING_MM);
    assert!((gathered.edges[6].len_mm - 1.4 * 140.0).abs() < ROUNDING_MM);
    // The line of a dart cannot be opened.
    assert_eq!(
        opened(&piece, WAIST_DART, 1.5, none()).map(|_| ()),
        Err(SpreadError::Edge)
    );
}

/// The front of a shirt: 280 by 330 with a bust dart from its side to 90 mm
/// from its centre, 190 mm above the hem. No slit from the hem beyond the
/// tip of the dart can be made.
fn darted_across() -> PatternPiece {
    piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 330.0),
            v(140.0, 336.0),
            v(280.0, 330.0),
            v(280.0, 150.0),
            v(90.0, 140.0),
            v(280.0, 120.0),
            v(280.0, 0.0),
        ],
        &[
            (1, SEAM, LEFT),
            (2, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, RimKind::Dart, WAIST_DART),
            (1, RimKind::Dart, WAIST_DART),
            (1, SEAM, RIGHT),
            (1, NOBODY, WAIST),
        ],
    )
}

/// A few degrees of fan are had from the slits there are, each a little
/// open, and what has none is the hem it was; many degrees are too many, and
/// the piece says how many it can have. Gathered it is not: not evenly.
#[test]
fn a_front_with_a_dart_across_it_opens_to_a_small_fan() {
    let piece = darted_across();
    assert_eq!(
        opened(&piece, HEM, 1.1, none()).map(|_| ()),
        Err(SpreadError::NoPivot)
    );
    let mut ws = SpreadWorkspace::new();
    for fan in [0.5, 3.0, 8.0] {
        let mut out = piece.clone();
        let (done, ratio) =
            spread_to_fan(&mut out, HEM, fan, none(), &mut ws).expect("a small fan");
        check("a dart across", &piece, &out, HEM, ratio, none(), done);
        assert!((done.fan_deg - fan).abs() <= FAN_TOL_DEG, "{done:?}");
        assert!(done.slits > 5 && done.slits < 28, "{done:?}");
        // The hem turns by no more than a slit opens, and by its corner.
        let hem = out.edge_points(1);
        let each = 2.0 * FEW_TURN_TAN.atan().to_degrees();
        let corner = 2.0 * (6.0_f64 / 140.0).atan().to_degrees();
        for turn in turns(hem) {
            assert!(turn.abs() < corner.max(each) + 0.1, "{turn} at {fan}");
        }
        // Beyond the last slit it is the hem it was.
        let (last, was) = (hem[hem.len() - 2..].to_vec(), &piece.edge_points(1)[1..]);
        assert!((last[0].distance(last[1]) - was[0].distance(was[1])).abs() < ROUNDING_MM);
    }
    let mut same = piece.clone();
    let wide = spread_to_fan(&mut same, HEM, 90.0, none(), &mut ws);
    assert_eq!((wide.map(|_| ()), &same), (Err(SpreadError::Turn), &piece));
    let most = ws.fan_most().expect("the widest");
    assert!(most > 8.0 && most < 90.0, "{most}");
}

#[test]
fn a_welded_dart_stays_welded() {
    // The dart closed at its mouth and half way down: two welds.
    let mut piece = piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 500.0),
            v(300.0, 500.0),
            v(300.0, 0.0),
            v(150.0, 0.0),
            v(150.0, 75.0),
            v(150.0, 150.0),
            v(150.0, 75.0),
            v(150.0, 0.0),
        ],
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, NOBODY, WAIST),
            (2, RimKind::Dart, WAIST_DART),
            (2, RimKind::Dart, WAIST_DART),
            (1, NOBODY, WAIST),
        ],
    );
    piece.welds = vec![[4, 8], [5, 7]];
    piece.contact = contact_of(&piece, &mut HemWorkspace::new());
    assert_eq!(piece.contact, Contact::Welded);
    place_label(&mut piece);
    let (flared, done) = opened(&piece, HEM, 1.5, none()).expect("a flare");
    check("a welded dart", &piece, &flared, HEM, 1.5, none(), done);
    assert_eq!(flared.contact, Contact::Welded);
    assert_eq!(flared.welds.len(), 2);
}

#[test]
fn a_hem_divided_by_a_dart_opens_as_one() {
    // Left, hem, lip, lip, hem, right, waist: a dart of 10 by 100 on the
    // hem, at 120 of 300.
    let piece = piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 500.0),
            v(115.0, 500.0),
            v(120.0, 400.0),
            v(125.0, 500.0),
            v(300.0, 500.0),
            v(300.0, 0.0),
        ],
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, RimKind::Dart, HEM_DART),
            (1, RimKind::Dart, HEM_DART),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, NOBODY, WAIST),
        ],
    );
    let (flared, done) = opened(&piece, HEM, 1.6, none()).expect("a flare");
    check("a dart on the hem", &piece, &flared, HEM, 1.6, none(), done);
    // Each of the two edges by the ratio, on its own.
    assert!((flared.edges[1].len_mm - 1.6 * 115.0).abs() < ROUNDING_MM);
    assert!((flared.edges[4].len_mm - 1.6 * 175.0).abs() < ROUNDING_MM);
    // One fan: the sides are the sides, the hinges are all on the waist,
    // in one row, and the two sides are straight.
    assert_eq!(flared.edge_points(0).len(), 2);
    assert_eq!(flared.edge_points(5).len(), 2);
    assert_eq!(flared.edge_points(6).len() as u32, done.slits + 2);
    let mut open = Vec::new();
    spread_edges(&piece, HEM, none(), &mut open);
    assert_eq!(open, [false, true, false, false, true, false, false]);
}

/// The turns of a polyline from each of its segments to the next, degrees.
fn turns(points: &[DVec2]) -> Vec<f64> {
    points
        .windows(3)
        .map(|w| {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            a.perp_dot(b).atan2(a.dot(b)).to_degrees()
        })
        .collect()
}

/// Half the largest difference between two turns that follow each other,
/// degrees: what the teeth of a saw are.
fn alternating_deg(points: &[DVec2]) -> f64 {
    turns(points)
        .windows(2)
        .map(|w| 0.5 * (w[0] - w[1]).abs())
        .fold(0.0, f64::max)
}

/// The slits are hinged where the normal of the edge arrives (M3-T30e):
/// under a waist that is shorter than the hem they are square to both,
/// and the hem that reaches beyond the waist, beside a side that leans
/// away, is a fan about its corner. So the hem is as far from the waist as
/// it was: with the slits to the same fraction of the waist it was lifted
/// by 5.5 mm at a fan of 45 degrees.
#[test]
fn a_hem_that_reaches_beyond_its_waist_fans_about_the_corner() {
    let (waist, hem, h) = (170.0, 350.0, 540.0);
    let piece = piece_with(
        &[v(0.0, 0.0), v(0.0, h), v(hem, h), v(waist, 0.0)],
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, NOBODY, WAIST),
        ],
    );
    let (flared, done) = opened(&piece, HEM, 1.5, none()).expect("a flare");
    check("a fan", &piece, &flared, HEM, 1.5, none(), done);
    assert_eq!(done.slits, 70);
    // What each slit has of the waist if they share it: the hinge of the
    // fan is half of that from the corner.
    let room = waist / 70.0;
    let line = flared.edge_points(3);
    // How far along the waist each of its points is, from the square side.
    let mut along = vec![0.0];
    for pair in line.windows(2).rev() {
        along.push(along[along.len() - 1] + pair[0].distance(pair[1]));
    }
    // 34 slits under the waist, each hinged above itself, and one hinge
    // for the 36 beyond.
    assert_eq!(line.len(), 34 + 1 + 2, "{along:?}");
    for j in 0..34 {
        let above = SLIT_STEP_MM * (f64::from(j) + 0.5);
        assert!((along[j as usize + 1] - above).abs() < ROUNDING_MM, "{j}");
    }
    assert!((along[35] - (waist - 0.5 * room)).abs() < ROUNDING_MM);
    assert!((along[36] - waist).abs() < ROUNDING_MM);
    let fan = line[1];
    let was = v(waist - 0.5 * room, 0.0);
    let edge = flared.edge_points(1);
    assert_eq!(edge.len(), 71);
    for (k, point) in edge.iter().enumerate() {
        let before = v(SLIT_STEP_MM * k as f64, h);
        if k < 34 {
            // Under the waist: as far from it as it was.
            let level = distance_to_line(line, *point);
            assert!((level - h).abs() < ROUNDING_MM, "{k}: {level}");
        } else {
            // Beyond: as far from the hinge of the fan.
            let (now, then) = (point.distance(fan), before.distance(was));
            assert!((now - then).abs() < ROUNDING_MM, "{k}: {now} for {then}");
        }
    }
    // And smooth: every chord the ratio times a step, the turns alike.
    for pair in edge.windows(2) {
        assert!((pair[0].distance(pair[1]) - 1.5 * SLIT_STEP_MM).abs() < ROUNDING_MM);
    }
    let rough = alternating_deg(edge);
    println!("a fan about the corner: turns alternating by ±{rough:.3}°");
    // The most where the fan starts: the hinges stop following the slits.
    assert!(rough < 0.1, "{rough}");
}

/// A sleeve head opened and gathered has no teeth (M3-T30e). The head is
/// a bell 100 mm high over 360, as steep as 41 degrees half way down:
/// its normals cross long before the hem, so the slits go to the same
/// fraction of the hem, upright, and are far from square to the head.
/// With the edge left as the stiff parts carry it the outline ran square
/// to each slit between its two lips, a tooth of 41 degrees; redrawn
/// through one point of every part it is the bell drawn out.
#[test]
fn an_opened_edge_is_redrawn_smooth() {
    let mut points = vec![v(0.0, 100.0), v(0.0, 300.0), v(360.0, 300.0)];
    let steps = 120;
    for k in 0..steps {
        let x = 360.0 * (1.0 - f64::from(k) / f64::from(steps));
        let rise = (std::f64::consts::PI * x / 360.0).sin();
        points.push(v(x, 100.0 - 100.0 * rise * rise));
    }
    let piece = piece_with(
        &points,
        &[
            (1, SEAM, LEFT),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (steps as usize, NOBODY, WAIST),
        ],
    );
    let was = alternating_deg(piece.edge_points(3));
    for ratio in [1.1, 1.4, 2.0] {
        let what = format!("a head at {ratio}");
        let (puff, done) = opened(&piece, WAIST, ratio, none()).expect("a puff");
        check(&what, &piece, &puff, WAIST, ratio, none(), done);
        let head = puff.edge_points(3);
        assert_eq!(
            head.len(),
            done.slits as usize + 1,
            "{what}: a point a part"
        );
        // Gathered evenly: every chord is the ratio times what the edge
        // measured between the two points.
        let step = piece.edges[3].len_mm / f64::from(done.slits);
        for pair in head.windows(2) {
            assert!(
                (pair[0].distance(pair[1]) - ratio * step).abs() < ROUNDING_MM,
                "{what}"
            );
        }
        let rough = alternating_deg(head);
        println!("{what}: turns alternating by ±{rough:.3}° (±{was:.3}° as it was)");
        assert!(rough < 0.5, "{what}: {rough}");
        // The hem is hinged all along, not in one place: the hinges are
        // no closer than if the slits shared it evenly.
        let hem = puff.edge_points(1);
        assert_eq!(hem.len(), done.slits as usize + 2, "{what}: a hinge a slit");
        let room = 360.0 / f64::from(done.slits);
        for pair in hem[1..hem.len() - 1].windows(2) {
            assert!(pair[0].distance(pair[1]) > room - ROUNDING_MM, "{what}");
        }
    }
}

/// A sleeve closed under the arm, flat: the head, the seam under the arm
/// (an edge of the piece itself: the other side of the same cut), the
/// hem, the seam again.
fn sleeve() -> PatternPiece {
    let mut piece = piece_with(
        &[
            v(0.0, 60.0),
            v(40.0, 250.0),
            v(320.0, 250.0),
            v(360.0, 60.0),
            v(270.0, 15.0),
            v(180.0, 0.0),
            v(90.0, 15.0),
        ],
        &[
            (1, RimKind::Dart, LEFT),
            (1, NOBODY, HEM),
            (1, RimKind::Dart, LEFT),
            (4, SEAM, WAIST),
        ],
    );
    // The same arc of the cut on both sides, and not one after the other:
    // not a dart.
    piece.edges[0].arc = 7;
    piece.edges[2].arc = 7;
    piece
}

#[test]
fn a_sleeve_opens_head_and_hem_each_hinged_on_the_other() {
    let piece = sleeve();
    let mut ws = SpreadWorkspace::new();
    let mut puff = piece.clone();
    let head = spread(&mut puff, WAIST, 1.4, none(), &mut ws).expect("the head");
    check("the head", &piece, &puff, WAIST, 1.4, none(), head);
    let then = puff.clone();
    let hem = spread(&mut puff, HEM, 1.6, none(), &mut ws).expect("the hem");
    check("the hem", &then, &puff, HEM, 1.6, none(), hem);
    assert!((puff.edges[3].len_mm - 1.4 * piece.edges[3].len_mm).abs() < 1e-8);
    assert!((puff.edges[1].len_mm - 1.6 * 280.0).abs() < 1e-8);
    // The seam under the arm is as it was on both sides: two straight
    // segments of the same length.
    for e in [0, 2] {
        assert_eq!(puff.edge_points(e).len(), 2);
        assert_eq!(puff.edges[e].len_mm, piece.edges[e].len_mm);
    }
    // It cannot be opened itself: it is sewn to itself, and says so
    // (M5-T12).
    assert_eq!(
        opened(&piece, LEFT, 1.5, none()).map(|_| ()),
        Err(SpreadError::SelfSeam)
    );
    // The same line twice multiplies.
    let mut twice = piece.clone();
    spread(&mut twice, HEM, 1.5, none(), &mut ws).expect("once");
    spread(&mut twice, HEM, 1.2, none(), &mut ws).expect("twice");
    assert!((twice.edges[1].len_mm - 1.8 * 280.0).abs() < 1e-8);
}

/// A skirt in one piece whose side line is sewn to itself from the waist
/// down and then leaves the piece, bounding it against a region that is no
/// piece (M4 review G1, the outline of the seed of `tool_edit.rs` by hand):
/// seam, free stretch of the same line, hem, seam again, waist.
fn tube_with_a_free_side() -> PatternPiece {
    let mut piece = piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 150.0),
            v(30.0, 250.0),
            v(300.0, 250.0),
            v(300.0, 100.0),
        ],
        &[
            (1, RimKind::Dart, LEFT),
            (1, NOBODY, LEFT),
            (1, NOBODY, HEM),
            (1, RimKind::Dart, LEFT),
            (1, NOBODY, WAIST),
        ],
    );
    // The two sides of one arc of the cut, not one after the other: a seam
    // of the piece with itself.
    piece.edges[0].arc = 7;
    piece.edges[3].arc = 7;
    piece
}

#[test]
fn a_line_sewn_to_itself_in_part_is_opened_nowhere() {
    // All the edges of the piece along the line or none: the seam cannot
    // be opened, so neither is the free stretch of the same line, and the
    // refusal says why.
    let piece = tube_with_a_free_side();
    let mut ws = SpreadWorkspace::new();
    for ratio in [1.01, 1.2, SPREAD_MAX] {
        let mut same = piece.clone();
        assert_eq!(
            spread(&mut same, LEFT, ratio, none(), &mut ws),
            Err(SpreadError::SelfSeam),
            "×{ratio}"
        );
        assert_eq!(same, piece, "×{ratio}");
    }
    let mut same = piece.clone();
    assert_eq!(
        spread_at(&mut same, LEFT, 20.0, none(), &mut ws),
        Err(SpreadError::SelfSeam)
    );
    assert_eq!(
        spread_to_fan(&mut same, LEFT, 30.0, none(), &mut ws).map(|_| ()),
        Err(SpreadError::SelfSeam)
    );
    assert_eq!(
        base_fan(&same, LEFT, none(), &mut ws),
        Err(SpreadError::SelfSeam)
    );
    assert_eq!(same, piece);
    // A fan the piece already has opens nothing, so it is not a refusal
    // either (M4-2 review m3): closed, bit for bit, with its base fan.
    let (closed, ratio) =
        spread_to_fan(&mut same, LEFT, -180.0, none(), &mut ws).expect("a fan it has");
    assert_eq!((closed.slits, ratio), (0, 1.0));
    assert!(closed.fan_deg.is_finite() && closed.fan_deg > -180.0);
    assert_eq!(same, piece);
    let base = closed.fan_deg;
    for fan in [base, base + 0.5 * FAN_TOL_DEG] {
        assert_eq!(
            spread_to_fan(&mut same, LEFT, fan, none(), &mut ws),
            Ok((closed, 1.0)),
            "{fan}°"
        );
        assert_eq!(same, piece, "{fan}°");
    }
    assert_eq!(
        spread_to_fan(&mut same, LEFT, base + 1.0, none(), &mut ws).map(|_| ()),
        Err(SpreadError::SelfSeam)
    );
    assert_eq!(same, piece);
    // Exactly 1, or nothing to speak of, is no opening at all, as on any
    // piece.
    for ratio in [1.0, 1.000_001] {
        assert_eq!(
            spread(&mut same, LEFT, ratio, none(), &mut ws),
            Ok(Spread::default()),
            "×{ratio}"
        );
    }
    // Which edges would open is still said, for who tells the refusal.
    let mut open = Vec::new();
    spread_edges(&piece, LEFT, none(), &mut open);
    assert_eq!(open, [false, true, false, false, false]);
    // The other lines of the piece open as on any other, the seam with
    // itself as it was on both sides.
    let (flared, done) = opened(&piece, HEM, 1.5, none()).expect("the hem");
    check(
        "the hem of the tube",
        &piece,
        &flared,
        HEM,
        1.5,
        none(),
        done,
    );
    for e in [0, 3] {
        assert_eq!(flared.edges[e].len_mm, piece.edges[e].len_mm);
    }
    // A line that is only a seam of the piece with itself opens nothing
    // either, and says why (M3-T23, M5-T12): the view offers it as a seam.
    // A ratio that adds nothing is no opening, as on any line.
    let mut sewn = piece.clone();
    sewn.edges[1].curve = RIGHT;
    let mut same = sewn.clone();
    for ratio in [1.01, 1.2, SPREAD_MAX] {
        assert_eq!(
            spread(&mut same, LEFT, ratio, none(), &mut ws),
            Err(SpreadError::SelfSeam),
            "only sewn, ×{ratio}"
        );
    }
    assert_eq!(
        spread_at(&mut same, LEFT, 20.0, none(), &mut ws),
        Err(SpreadError::SelfSeam)
    );
    assert_eq!(
        spread_to_fan(&mut same, LEFT, 30.0, none(), &mut ws).map(|_| ()),
        Err(SpreadError::SelfSeam)
    );
    for ratio in [1.0, 1.000_001] {
        assert_eq!(
            spread(&mut same, LEFT, ratio, none(), &mut ws),
            Ok(Spread::default()),
            "only sewn, ×{ratio}"
        );
    }
    assert_eq!(same, sewn);
    spread_edges(&sewn, LEFT, none(), &mut open);
    assert!(!open.contains(&true));
    // A line with no edge on the piece is still a setting left behind.
    assert_eq!(
        opened(&sewn, 99, 1.2, none()).map(|_| ()),
        Err(SpreadError::Edge)
    );
    // And a dart on the line is not a seam: its lips are left alone and
    // the rest of the line opens (`a_hem_divided_by_a_dart_opens_as_one`).
}

#[test]
fn a_line_divided_by_a_junction_opens_on_both_edges() {
    // The reading of the review (M4 G1): a node brought onto the hem
    // divides it in two edges of the same line, here a seam with a piece
    // and a free stretch. One run: both open, each by the ratio.
    let piece = piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 400.0),
            v(120.0, 400.0),
            v(300.0, 400.0),
            v(300.0, 0.0),
        ],
        &[
            (1, SEAM, LEFT),
            (1, SEAM, HEM),
            (1, NOBODY, HEM),
            (1, SEAM, RIGHT),
            (1, NOBODY, WAIST),
        ],
    );
    let (flared, done) = opened(&piece, HEM, 1.3, none()).expect("a flare");
    check(
        "a junction on the hem",
        &piece,
        &flared,
        HEM,
        1.3,
        none(),
        done,
    );
    assert!((flared.edges[1].len_mm - 1.3 * 120.0).abs() < ROUNDING_MM);
    assert!((flared.edges[2].len_mm - 1.3 * 180.0).abs() < ROUNDING_MM);
    let mut open = Vec::new();
    spread_edges(&piece, HEM, none(), &mut open);
    assert_eq!(open, [false, true, true, false, false]);
}

#[test]
fn the_legs_of_a_dart_drawn_as_a_v_are_left_alone() {
    // The dart of `darted`, drawn as two lines: its legs are seams with a
    // wedge that is no piece.
    let mut piece = darted();
    let wedge = RimKind::Seam { region: 5 };
    for (e, curve) in [(4, 30), (5, 31)] {
        piece.edges[e].kind = wedge;
        piece.edges[e].curve = curve;
        piece.edges[e].arc = 40 + curve;
    }
    let legs = [[4, 5]];
    let rigid = Rigid {
        centre: &[],
        legs: &legs,
        rise: &[],
    };
    let (flared, done) = opened(&piece, HEM, 1.5, rigid).expect("a flare");
    check("legs", &piece, &flared, HEM, 1.5, rigid, done);
    assert_eq!(flared.edge_points(4).len(), 3);
    assert_eq!(flared.edge_points(5).len(), 3);
    // The same as with the dart cut: the legs are passed over across.
    let (cut, _) = opened(&darted(), HEM, 1.5, none()).expect("a flare");
    assert_eq!(flared.points, cut.points);
    // A leg cannot be opened.
    assert_eq!(
        opened(&piece, 30, 1.5, rigid).map(|_| ()),
        Err(SpreadError::Edge)
    );
    // Not told, the legs are edges like the others: sides of the waist
    // beside them, and the rest of the waist is all there is across.
    let (plain, _) = opened(&piece, HEM, 1.5, none()).expect("a flare");
    assert_ne!(plain.points, flared.points);
}

#[test]
fn a_lengthened_hem_still_says_how_far() {
    let piece = rectangle(200.0, 300.0);
    let mut long = piece.clone();
    let free = [false, true, false, true];
    drop_hem(&mut long, &free, HEM, 400.0, &mut HemWorkspace::new()).expect("a longer piece");
    place_label(&mut long);
    assert_eq!(prolonged_mm(&long, 0), [0.0, 400.0]);
    let (flared, done) = opened(&long, HEM, 1.5, none()).expect("a flare");
    check("lengthened", &long, &flared, HEM, 1.5, none(), done);
    // The slits run from the new hem to the waist; the sides are as they
    // were, prolongation and all.
    for e in [0, 2] {
        assert_eq!(flared.edge_points(e).len(), 3);
        let said = prolonged_mm(&flared, e);
        assert!((said[0] + said[1] - 400.0).abs() < ROUNDING_MM, "{said:?}");
    }
    assert_eq!(prolonged_mm(&flared, 1), [0.0, 0.0]);
    assert_eq!(prolonged_mm(&flared, 3), [0.0, 0.0]);
    // A side opened: its prolongation is not slit and does not bend, and
    // no hinge falls on that of the other side.
    let (odd, done) = opened(&long, RIGHT, 1.2, none()).expect("a side");
    check("a side", &long, &odd, RIGHT, 1.2, none(), done);
    let said = prolonged_mm(&odd, 2);
    assert!((said[0] - 400.0).abs() < ROUNDING_MM, "{said:?}");
    let said = prolonged_mm(&odd, 0);
    assert!((said[1] - 400.0).abs() < ROUNDING_MM, "{said:?}");
    assert_eq!(done.slits, 60);
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// A panel: a waist and a hem that curve, two sides that lean, perhaps a
/// dart on the waist and one on the hem, perhaps its left side on the
/// fold, perhaps lengthened.
#[derive(Debug, Clone)]
struct Panel {
    waist: f64,
    hem: f64,
    height: f64,
    /// How far the waist is to the right of the hem, as a share of the
    /// room there is.
    shift: f64,
    /// How far the waist dips and the hem sags in the middle, mm.
    dip: f64,
    sag: f64,
    /// Segments of the waist, of the hem and of each side.
    segments: [usize; 3],
    /// A dart on the waist and one on the hem: where along it, half its
    /// width, its depth as a share of the height.
    waist_dart: Option<(f64, f64, f64)>,
    hem_dart: Option<(f64, f64, f64)>,
    fold: bool,
    /// Rim vertices between two points of the outline.
    stride: u32,
    /// The hem lengthened by this, mm.
    drop: Option<f64>,
}

fn panels() -> impl Strategy<Value = Panel> {
    let dart = || prop::option::weighted(0.4, (0.15..0.85_f64, 1.0..12.0_f64, 0.1..0.45_f64));
    (
        (40.0..420.0_f64, 60.0..650.0_f64, 50.0..900.0_f64),
        (0.0..1.0_f64, -6.0..25.0_f64, -10.0..30.0_f64),
        (1..9_usize, 1..12_usize, 1..5_usize),
        dart(),
        dart(),
        prop::bool::weighted(0.3),
        prop_oneof![Just(1_u32), Just(2), Just(5), Just(16)],
        prop::option::weighted(0.25, 20.0..600.0_f64),
    )
        .prop_map(
            |(size, shape, segments, waist_dart, hem_dart, fold, stride, drop)| Panel {
                waist: size.0,
                hem: size.1,
                height: size.2,
                shift: shape.0,
                dip: shape.1,
                sag: shape.2,
                segments: [segments.0, segments.1, segments.2],
                waist_dart,
                hem_dart,
                fold,
                stride,
                drop,
            },
        )
}

impl Panel {
    /// The kinds of the centre: the left side on the fold, if it is.
    fn centre(&self, piece: &PatternPiece) -> Vec<Option<CentreKind>> {
        let mut centre = vec![None; piece.edges.len()];
        if self.fold {
            centre[0] = Some(CentreKind::Fold);
        }
        centre
    }

    /// The outline: left side, hem, right side, waist, the darts where
    /// they open. `None` if it touches itself or cannot be lengthened.
    fn piece(&self) -> Option<PatternPiece> {
        let h = self.height;
        // The fold is upright: the waist starts above the hem.
        let left = if self.fold {
            0.0
        } else {
            self.shift * (self.hem - self.waist)
        };
        let corner = [
            v(left, 0.0),
            v(0.0, h),
            v(self.hem, h),
            v(left + self.waist, 0.0),
        ];
        let mut points = Vec::new();
        let mut edges = Vec::new();
        // One side of the piece: `n` segments from `from` to `to`, bowed
        // by `bow` mm, with a dart if there is one.
        let mut stretch = |from: DVec2,
                           to: DVec2,
                           n: usize,
                           bow: DVec2,
                           dart: Option<(f64, f64, f64)>,
                           (kind, line, dart_line): (RimKind, u32, u32)| {
            let at = |t: f64| from.lerp(to, t) + 4.0 * t * (1.0 - t) * bow;
            let Some((where_, half, depth)) = dart else {
                points.extend((0..n).map(|k| at(k as f64 / n as f64)));
                edges.push((n, kind, line));
                return;
            };
            let along = (to - from).length();
            let half = (half / along).min(0.1);
            let (a, b) = (where_ - half, where_ + half);
            let inward = DVec2::new(-(to - from).y, (to - from).x).normalize() * -1.0;
            let apex = at(where_) + depth * h * inward;
            let first = n.div_ceil(2);
            points.extend((0..first).map(|k| at(a * k as f64 / first as f64)));
            edges.push((first, kind, line));
            points.push(at(a));
            points.push(at(a).lerp(apex, 0.5));
            edges.push((2, RimKind::Dart, dart_line));
            points.push(apex);
            points.push(apex.lerp(at(b), 0.5));
            edges.push((2, RimKind::Dart, dart_line));
            points.extend((0..first).map(|k| at(b + (1.0 - b) * k as f64 / first as f64)));
            edges.push((first, kind, line));
        };
        let [waist, hem, side] = self.segments;
        let side = if self.fold { 1 } else { side };
        stretch(
            corner[0],
            corner[1],
            side,
            DVec2::ZERO,
            None,
            (SEAM, LEFT, 0),
        );
        stretch(
            corner[1],
            corner[2],
            hem,
            v(0.0, self.sag),
            self.hem_dart,
            (NOBODY, HEM, HEM_DART),
        );
        stretch(
            corner[2],
            corner[3],
            self.segments[2],
            DVec2::ZERO,
            None,
            (SEAM, RIGHT, 0),
        );
        stretch(
            corner[3],
            corner[0],
            waist,
            v(0.0, self.dip),
            self.waist_dart,
            (NOBODY, WAIST, WAIST_DART),
        );
        let mut piece = piece_with(&points, &edges);
        for (k, rim) in piece.rim_at.iter_mut().enumerate() {
            *rim = k as u32 * self.stride;
        }
        let mut ws = HemWorkspace::new();
        if contact_of(&piece, &mut ws) != Contact::None || piece.signed_area() >= 0.0 {
            return None;
        }
        if let Some(mm) = self.drop {
            let free: Vec<bool> = piece.edges.iter().map(|e| e.kind == NOBODY).collect();
            drop_hem(&mut piece, &free, HEM, mm, &mut ws).ok()?;
            place_label(&mut piece);
        }
        if self.fold && !matches!(fold_line(&piece, &self.centre(&piece)), Ok(Some(_))) {
            return None;
        }
        (piece.label_room_mm > 1.0).then_some(piece)
    }
}

/// What a panel is asked: the line, the ratio, and another ratio.
fn asks() -> impl Strategy<Value = (u32, f64, f64)> {
    (
        prop_oneof![4 => Just(HEM), 2 => Just(WAIST), 1 => Just(RIGHT)],
        prop_oneof![8 => 1.0..SPREAD_MAX, 1 => 1.0..1.2_f64, 1 => Just(SPREAD_MAX)],
        1.0..SPREAD_MAX,
    )
}

/// Opens `panel` as `ask` says and checks everything that holds whatever
/// comes of it. Says what came of it.
fn open_and_check(panel: &Panel, ask: (u32, f64, f64), ws: &mut SpreadWorkspace) -> Option<bool> {
    let piece = panel.piece()?;
    let centre = panel.centre(&piece);
    let rigid = Rigid {
        centre: &centre,
        legs: &[],
        rise: &[],
    };
    let (curve, ratio, other) = ask;
    let what = format!("{panel:?} along {curve} at {ratio}");

    // Nothing: the same piece.
    let mut same = piece.clone();
    assert_eq!(
        spread(&mut same, curve, 1.0, rigid, ws),
        Ok(Spread::default())
    );
    assert_eq!(same, piece, "{what}: a ratio of 1");

    let mut out = piece.clone();
    let result = spread(&mut out, curve, ratio, rigid, ws);
    // The same bytes from a new workspace.
    let mut again = piece.clone();
    assert_eq!(
        spread(&mut again, curve, ratio, rigid, &mut SpreadWorkspace::new()),
        result,
        "{what}"
    );
    assert_eq!(again, out, "{what}: not the same twice");
    // The slits are those of the piece, not of the ratio.
    let mut far = piece.clone();
    let further = spread(&mut far, curve, other, rigid, ws);
    match (result, further) {
        (Ok(done), Ok(more)) if !done.is_none() && !more.is_none() => {
            assert_eq!(done.slits, more.slits, "{what} and at {other}");
            assert_eq!(out.rim_at, far.rim_at, "{what} and at {other}");
            assert_eq!(out.welds, far.welds, "{what} and at {other}");
            let lines =
                |p: &PatternPiece| p.edges.iter().map(|e| e.line.clone()).collect::<Vec<_>>();
            assert_eq!(lines(&out), lines(&far), "{what} and at {other}");
            // Further open, wider.
            if other > ratio {
                assert!(more.turn_deg > done.turn_deg, "{what} and at {other}");
            }
        }
        (Err(SpreadError::NoPivot), other) | (other, Err(SpreadError::NoPivot)) => {
            assert!(
                matches!(other, Err(SpreadError::NoPivot)) || other.is_ok_and(|d| d.is_none()),
                "{what}: nothing to hinge on at one ratio only: {other:?}"
            );
        }
        _ => {}
    }
    match result {
        Ok(done) if done.is_none() => {
            assert_eq!(out, piece, "{what}: nothing done");
            Some(false)
        }
        Ok(done) => {
            check(&what, &piece, &out, curve, ratio, rigid, done);
            Some(true)
        }
        Err(error) => {
            assert!(
                matches!(
                    error,
                    SpreadError::NoPivot | SpreadError::Crossing | SpreadError::Turn
                ),
                "{what}: {error}"
            );
            assert_eq!(out, piece, "{what}: refused and touched");
            Some(false)
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    fn an_opened_panel_is_a_panel(panel in panels(), ask in asks()) {
        open_and_check(&panel, ask, &mut SpreadWorkspace::new());
    }
}

/// Opens `panel` along `curve` by two ratios and to the fan `share` of the
/// way from none to the one it has at the larger, and checks all that
/// holds of the fan. Says how many measures `spread_to_fan` took, if it
/// opened the panel.
#[allow(clippy::too_many_lines)]
fn fan_and_check(
    panel: &Panel,
    ask: (u32, f64, f64),
    share: f64,
    ws: &mut SpreadWorkspace,
) -> Option<u32> {
    let piece = panel.piece()?;
    let centre = panel.centre(&piece);
    let rigid = Rigid {
        centre: &centre,
        legs: &[],
        rise: &[],
    };
    let (curve, a, b) = ask;
    let (near, far) = (a.min(b), a.max(b));
    let what = format!("{panel:?} along {curve} at {near} and {far}");
    let Ok(base) = base_fan(&piece, curve, rigid, ws) else {
        // What has no fan is not opened to one.
        let error = base_fan(&piece, curve, rigid, ws).expect_err("no fan");
        let mut same = piece.clone();
        assert_eq!(
            spread_to_fan(&mut same, curve, 45.0, rigid, ws),
            Err(error),
            "{what}"
        );
        assert_eq!(same, piece, "{what}");
        return None;
    };
    assert!(
        (fan_measured(&piece, curve) - base).abs() < 1e-9,
        "{what}: a base of {base}, measured {}",
        fan_measured(&piece, curve)
    );
    // The fan of an opened piece: base and turn, the angle between its
    // sides, more the further it is opened.
    let open = |ratio: f64, ws: &mut SpreadWorkspace| {
        let mut out = piece.clone();
        let done = spread(&mut out, curve, ratio, rigid, ws).ok()?;
        (!done.is_none()).then_some((out, done))
    };
    let first = open(near, ws);
    let second = open(far, ws);
    for (out, done) in first.iter().chain(&second) {
        assert_eq!(done.fan_deg, base + done.turn_deg, "{what}");
        let measured = fan_measured(out, curve);
        assert!(
            apart_deg(measured, done.fan_deg) < 1e-6,
            "{what}: a fan of {}, measured {measured}",
            done.fan_deg
        );
    }
    if let (Some((_, less)), Some((_, more))) = (&first, &second)
        && far > near
    {
        assert!(more.fan_deg > less.fan_deg, "{what}: {less:?}, {more:?}");
    }
    // To a fan: one the piece can have, if it opens at all.
    let reach = second
        .as_ref()
        .map_or(base + 90.0, |(_, done)| done.fan_deg);
    let fan = base + share * (reach - base);
    let what = format!("{what} to {fan} from {base}");
    let mut out = piece.clone();
    let result = spread_to_fan(&mut out, curve, fan, rigid, ws);
    let steps = ws.fan_steps();
    assert!(steps <= FAN_STEPS_MAX, "{what}: {steps} measures");
    // The same from a new workspace.
    let mut again = piece.clone();
    assert_eq!(
        spread_to_fan(&mut again, curve, fan, rigid, &mut SpreadWorkspace::new()),
        result,
        "{what}"
    );
    assert_eq!(again, out, "{what}: not the same twice");
    match result {
        Ok((done, ratio)) if done.is_none() => {
            assert_eq!(out, piece, "{what}: nothing done");
            assert_eq!((ratio, done.fan_deg), (1.0, base), "{what}");
            // Nothing to open, or nothing to speak of.
            let small = far.min(1.0 + 2.0 * share * (far - 1.0));
            assert!(
                fan - base <= FAN_TOL_DEG || open(small, ws).is_none_or(|(_, d)| d.fan_deg > fan),
                "{what}: not opened"
            );
            None
        }
        Ok((done, ratio)) => {
            assert!(
                (done.fan_deg - fan).abs() <= FAN_TOL_DEG,
                "{what}: {done:?}"
            );
            assert!(
                apart_deg(fan_measured(&out, curve), fan) <= FAN_TOL_DEG + 1e-6,
                "{what}: measured {}",
                fan_measured(&out, curve)
            );
            assert!(ratio > 1.0 && ratio <= FAN_RATIO_MAX, "{what}: {ratio}");
            // What `spread_at` writes at that ratio, and `spread` up to
            // six times, but for an edge with few slits, which only a fan
            // opens, by little at each.
            let mut same = piece.clone();
            let as_asked = spread_at(&mut same, curve, ratio, rigid, ws);
            assert_eq!((same == out, as_asked), (true, Ok(done)), "{what}");
            let mut same = piece.clone();
            let by_ratio = spread(&mut same, curve, ratio, rigid, ws);
            if by_ratio == Err(SpreadError::NoPivot) {
                assert_eq!(same, piece, "{what}");
                let each = done.turn_deg / f64::from(done.slits);
                let most = 2.0 * FEW_TURN_TAN.atan().to_degrees();
                assert!(each <= most + 1e-9, "{what}: {each} degrees a slit");
            } else if ratio <= SPREAD_MAX {
                assert_eq!((same == out, by_ratio), (true, Ok(done)), "{what}");
            } else {
                assert_eq!(by_ratio, Err(SpreadError::Ratio), "{what}");
            }
            check(&what, &piece, &out, curve, ratio, rigid, done);
            Some(steps)
        }
        Err(error) => {
            assert_eq!(out, piece, "{what}: refused and touched");
            let most = ws.fan_most();
            // A fan the piece has at a ratio is not refused. It may cross
            // on the way there only where it crosses beyond: the ratio
            // found is not the one that was tried.
            let beyond = second.is_none() || share > 0.99;
            assert!(
                match error {
                    SpreadError::NoPivot => first.is_none() && second.is_none(),
                    SpreadError::Crossing => beyond && most.is_none(),
                    // The panels have one run: the widest fan is known.
                    SpreadError::Turn | SpreadError::Ratio =>
                        beyond && most.is_some_and(|most| most < fan),
                    // The panels have no seam with themselves.
                    SpreadError::Edge | SpreadError::SelfSeam | SpreadError::Malformed => false,
                },
                "{what}: {error}, at most {most:?}"
            );
            // The widest fan is not refused as too wide.
            if let Some(most) = most {
                let mut widest = piece.clone();
                match spread_to_fan(&mut widest, curve, most, rigid, ws) {
                    Ok((done, _)) => assert!(
                        done.is_none() || (done.fan_deg - most).abs() <= FAN_TOL_DEG,
                        "{what}: {done:?} for {most}"
                    ),
                    Err(error) => {
                        assert_eq!(error, SpreadError::Crossing, "{what}: at {most}");
                        assert_eq!(widest, piece, "{what}: at {most}");
                    }
                }
            }
            None
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(4_000))]

    #[test]
    fn a_panel_opens_to_the_fan_asked_for(
        panel in panels(),
        ask in asks(),
        share in prop_oneof![
            6 => 0.0..1.0_f64,
            1 => Just(1.0),
            1 => -0.2..0.0_f64,
            3 => 1.0..6.0_f64,
        ],
    ) {
        fan_and_check(&panel, ask, share, &mut SpreadWorkspace::new());
    }
}

/// How many measures a fan takes on the panels of the property.
#[test]
fn a_fan_is_found_in_a_few_measures() {
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        proptest::test_runner::TestRng::deterministic_rng(
            proptest::test_runner::RngAlgorithm::ChaCha,
        ),
    );
    let strategy = (panels(), asks(), 0.05..1.0_f64);
    let mut ws = SpreadWorkspace::new();
    let (mut found, mut total, mut most) = (0_u32, 0_u32, 0_u32);
    for _ in 0..2000 {
        let (panel, ask, share) = strategy.new_tree(&mut runner).expect("a panel").current();
        if let Some(steps) = fan_and_check(&panel, ask, share, &mut ws) {
            found += 1;
            total += steps;
            most = most.max(steps);
        }
    }
    let mean = f64::from(total) / f64::from(found);
    println!("fans: {found} of 2000 found, {mean:.2} measures each, {most} at most");
    assert!(found > 500, "{found} fans of 2000");
    assert!(mean < 5.0 && most <= 12, "{mean} measures, {most} at most");
}

/// How often the panels of the property are opened: most of the time, or
/// the property says little.
#[test]
fn most_panels_open() {
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        proptest::test_runner::TestRng::deterministic_rng(
            proptest::test_runner::RngAlgorithm::ChaCha,
        ),
    );
    let strategy = (panels(), asks());
    let mut ws = SpreadWorkspace::new();
    let (mut pieces, mut opened) = (0, 0);
    for _ in 0..2000 {
        let (panel, ask) = strategy.new_tree(&mut runner).expect("a panel").current();
        if let Some(done) = open_and_check(&panel, ask, &mut ws) {
            pieces += 1;
            opened += u32::from(done);
        }
    }
    println!("panels: {pieces} of 2000 are outlines, {opened} opened");
    assert!(pieces > 1200, "{pieces} outlines of 2000");
    assert!(2 * opened > pieces, "{opened} of {pieces} opened");
}
