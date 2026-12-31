//! Lengthened hems (M2-T23, D37).
//!
//! By hand: a rectangle (the hem goes straight down, the sides are longer
//! by exactly the drop); a trapezoid (the sides go on with their slant, the
//! hem curves up towards them); a curved hem and a slanted one between
//! upright sides (parallel to what they were, and coming up to the side
//! that leans over them); a point that cannot reach the level; a dart that
//! opens on the hem, open and welded (both lips longer by the drop,
//! parallel); a dart at the end of the hem (a lone lip); sides that lean
//! towards each other and would cross; what is not a hem; what is not an
//! outline.
//!
//! Properties (proptest), on panels with any flare, a hem that sags and
//! perhaps a dart on it: the lengthened outline is closed, covered by the
//! same edges and does not touch itself; no drop is the same piece bit for
//! bit; the edges that arrive at the hem are longer by exactly the drop,
//! whatever their slant, so two pieces sewn along one stay matched; the
//! new hem is at the drop from the old one, but where it comes up to an
//! end that is short of that (M3-T30c), along its chords too, the hem
//! having the points that takes (M3-T30f); the
//! piece only grows, and between sides that do not lean towards each other
//! it grows more for a longer drop; a refusal leaves the piece as it was;
//! the same bytes from any workspace.

#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::float_cmp
)]

mod allowance_common;

use allowance_common::{SEAM, area, distance_to_line, inside, is_simple, piece_of};
use glam::{DQuat, DVec2, DVec3};
use mou_pattern::allowance::{AllowanceWorkspace, Allowances, CutLine, cut_line};
use mou_pattern::hem::{
    HEM_BLEND_MM, HEM_BLEND_RUN, HEM_CHORD_TOL_MM, HEM_DROP_MAX_MM, HEM_FACING_MIN, HEM_REACH_MAX,
    HEM_ROUND_MM, HEM_ROUND_SHARE, HEM_STEP_MIN_MM, HemDrop, HemError, HemWorkspace, contact_of,
    drop_hem, drop_hem_folded, facing, free_edges, hem_edges, is_hem, prolonged_mm,
};
use mou_pattern::outline::{Contact, PatternPiece};
use mou_pattern::piece::RimKind;
use mou_pattern::spread::{Rigid, SpreadWorkspace, spread_to_fan};
use proptest::prelude::*;

/// Across a free edge of the pieces made here: a region that is no piece.
const NOBODY: RimKind = RimKind::Seam { region: 9 };

/// The line of the hem of the pieces made here.
const HEM: u32 = 77;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// The edges of `piece` that have nothing sewn to them: region 0 is a
/// piece, region 9 is not.
fn free_of(piece: &PatternPiece) -> Vec<bool> {
    let mut free = Vec::new();
    free_edges(piece, &[0], &mut free);
    free
}

/// `piece` with its hems along [`HEM`] dropped by `mm`.
fn dropped(piece: &PatternPiece, mm: f64) -> Result<(PatternPiece, HemDrop), HemError> {
    let mut out = piece.clone();
    let done = drop_hem(&mut out, &free_of(piece), HEM, mm, &mut HemWorkspace::new())?;
    Ok((out, done))
}

/// The new hem against its level, mm: a hundred times
/// `HEM_LEVEL_TOL_MM`, the distances being worked out again here.
const LEVEL_MM: f64 = 1e-5;

/// Distance of `p` from the hems of `piece` along [`HEM`].
fn from_hem(piece: &PatternPiece, p: DVec2) -> f64 {
    (0..piece.edges.len())
        .filter(|&e| piece.edges[e].curve == HEM)
        .map(|e| distance_to_line(piece.edge_points(e), p))
        .fold(f64::INFINITY, f64::min)
}

/// A chord of the new hem against its level, mm, where it is asked here
/// (more places than `drop_hem` asks it at): three times
/// [`HEM_CHORD_TOL_MM`].
const CHORD_MM: f64 = 3.0 * HEM_CHORD_TOL_MM;

/// Where the points of hem `e` of `before` are in the same hem of `after`,
/// which is `before` lengthened by `mm`: the new hem has points between
/// them (M3-T30f), and the workspace of the drop says how many.
fn kept(before: &PatternPiece, after: &PatternPiece, mm: f64, e: usize) -> Vec<usize> {
    let mut ws = HemWorkspace::new();
    let mut again = before.clone();
    drop_hem(&mut again, &free_of(before), HEM, mm, &mut ws).expect("the same again");
    assert_eq!(&again, after, "the same drop, another piece");
    let ring = before.points.len() - 1;
    let line = before.edges[e].line.clone();
    let mut at = 0;
    let places: Vec<usize> = (line.start as usize..line.end as usize)
        .map(|q| {
            let here = at;
            at += 1 + ws.added_after(q % ring);
            here
        })
        .collect();
    assert_eq!(
        places[places.len() - 1] + 1,
        after.edge_points(e).len(),
        "the points of hem {e}"
    );
    places
}

/// The points of hem `e` of `after` that are those of `before`, moved.
fn moved(before: &PatternPiece, after: &PatternPiece, mm: f64, e: usize) -> Vec<DVec2> {
    let is = after.edge_points(e);
    kept(before, after, mm, e).iter().map(|&k| is[k]).collect()
}

/// What holds for the hems of a lengthened piece whose hems each end at a
/// neighbour or at a dart (M3-T30c): the two ends of each went by the drop;
/// no point is beyond the level, the drop from the hems as they were; the
/// points farther from an end than its blend are on the level, the others
/// short of it by no more than the end is; but for a point that went
/// [`HEM_REACH_MAX`] times the drop and did not find it. The points added
/// between them (M3-T30f) are on the level as they are, and so are the
/// chords of the new hem, within [`CHORD_MM`], but those shorter than
/// [`HEM_STEP_MIN_MM`]. Returns the most an end is short, mm.
fn check_level(what: &str, before: &PatternPiece, after: &PatternPiece, mm: f64) -> f64 {
    let mut worst: f64 = 0.0;
    for e in (0..before.edges.len()).filter(|&e| before.edges[e].curve == HEM) {
        let (was, all) = (before.edge_points(e), after.edge_points(e));
        let places = kept(before, after, mm, e);
        let is: Vec<DVec2> = places.iter().map(|&k| all[k]).collect();
        let last = was.len() - 1;
        let total: f64 = was.windows(2).map(|w| w[0].distance(w[1])).sum();
        let short = [0, last].map(|k| {
            let by = is[k].distance(was[k]);
            assert!((by - mm).abs() < 1e-9, "{what}: an end of hem {e} by {by}");
            mm - from_hem(before, is[k])
        });
        assert!(short[0] > -LEVEL_MM && short[1] > -LEVEL_MM, "{what}");
        worst = worst.max(short[0]).max(short[1]);
        let blend = short.map(|short| HEM_BLEND_MM.max(HEM_BLEND_RUN * short));
        // Where the level is hollow the hem is rounded, beyond the level by
        // this at the most (M3 review D, M1).
        let round = HEM_ROUND_MM.min(HEM_ROUND_SHARE * mm) + LEVEL_MM;
        let mut along = 0.0;
        let mut stops = false;
        for k in 1..last {
            along += was[k - 1].distance(was[k]);
            let by = is[k].distance(was[k]);
            let level = from_hem(before, is[k]);
            assert!(by <= HEM_REACH_MAX * mm + round, "{what}: hem {e} by {by}");
            assert!(level <= mm + round, "{what}: hem {e} at {level}");
            let mut may_lack: f64 = 0.0;
            if along < blend[0] {
                may_lack = may_lack.max(short[0]);
            }
            if total - along < blend[1] {
                may_lack = may_lack.max(short[1]);
            }
            let stopped = by >= HEM_REACH_MAX * mm - 1e-9 && level < mm;
            stops |= stopped;
            assert!(
                stopped || level >= mm - may_lack - CHORD_MM,
                "{what}: hem {e}, {along} mm along, is {level} from the old one"
            );
        }
        // The points between, and the chords. A point between two of the
        // old hem is between them along it.
        let mut along = 0.0;
        for k in 0..last {
            let step = was[k].distance(was[k + 1]);
            let mut may_lack: f64 = 0.0;
            if along < blend[0] {
                may_lack = may_lack.max(short[0]);
            }
            if total - along - step < blend[1] {
                may_lack = may_lack.max(short[1]);
            }
            along += step;
            for p in &all[places[k] + 1..places[k + 1]] {
                let level = from_hem(before, *p);
                assert!(level <= mm + round, "{what}: hem {e} at {level}");
                assert!(
                    stops || level >= mm - may_lack - CHORD_MM,
                    "{what}: hem {e}, a point added before {along} mm along, is {level} from \
                     the old one"
                );
            }
            // A segment that is a single step of the rim at an end of its
            // edge has no rim vertex for a point more, and gets none: its
            // chord is what it was (the pieces made here have a rim vertex
            // for each point; an outline has one every few millimetres).
            let vertex = &before.rim_at[before.edges[e].line.start as usize..];
            let room = u32::from(k == 0) + u32::from(k + 1 == last) <= vertex[k + 1] - vertex[k];
            if stops || may_lack > 0.0 || !room {
                continue;
            }
            for w in all[places[k]..=places[k + 1]].windows(2) {
                if w[0].distance(w[1]) < HEM_STEP_MIN_MM {
                    continue;
                }
                for j in 1..16 {
                    let level = from_hem(before, w[0].lerp(w[1], f64::from(j) / 16.0));
                    assert!(
                        level >= mm - CHORD_MM && level <= mm + round + CHORD_MM,
                        "{what}: +{mm} hem {e}, a chord of {} mm before {along} mm along is {level} \
                         from the old one",
                        w[0].distance(w[1])
                    );
                }
            }
        }
    }
    worst
}

/// What holds for the hems of a piece lengthened between sides that do not lean towards
/// each other (those squeeze the hem to nothing where they meet): no segment is next to
/// nothing, and none turns back on the one before it (M3 review, m1). What comes after
/// triangulates this outline.
fn check_forward(what: &str, after: &PatternPiece) {
    for e in (0..after.edges.len()).filter(|&e| after.edges[e].curve == HEM) {
        let hem = after.edge_points(e);
        for w in hem.windows(2) {
            let step = w[0].distance(w[1]);
            assert!(step >= 0.01, "{what}: a segment of {step} mm in hem {e}");
        }
        for w in hem.windows(3) {
            let (a, b) = (w[1] - w[0], w[2] - w[1]);
            assert!(a.dot(b) > 0.0, "{what}: hem {e} turns back at {}", w[1]);
        }
    }
}

/// What holds for every lengthened piece, against the piece it was.
fn check(what: &str, before: &PatternPiece, after: &PatternPiece, mm: f64) {
    let points = &after.points;
    assert_eq!(points.first(), points.last(), "{what}: not closed");
    assert_eq!(after.rim_at.len(), points.len(), "{what}");
    assert!(after.rim_at.windows(2).all(|w| w[0] <= w[1]), "{what}");
    assert_eq!(after.edges.len(), before.edges.len(), "{what}: edges");
    let mut at = 0;
    for (e, (edge, was)) in after.edges.iter().zip(&before.edges).enumerate() {
        assert_eq!(
            (edge.arc, edge.curve, edge.kind),
            (was.arc, was.curve, was.kind)
        );
        assert_eq!(edge.line.start, at, "{what}: edge {e} does not follow");
        assert!(edge.line.end >= edge.line.start + 2, "{what}: edge {e}");
        at = edge.line.end - 1;
        let length: f64 = after
            .edge_points(e)
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum();
        assert!(
            (length - edge.len_mm).abs() < 1e-9,
            "{what}: edge {e} says {} and is {length}",
            edge.len_mm
        );
        // A prolongation is the drop, to the last digit but one.
        for end in prolonged_mm(after, e) {
            assert!(end == 0.0 || (end - mm).abs() < 1e-9, "{what}: {end}");
        }
    }
    assert_eq!(at as usize, points.len() - 1, "{what}: edges do not cover");
    let low = points.iter().copied().reduce(DVec2::min).expect("points");
    let high = points.iter().copied().reduce(DVec2::max).expect("points");
    assert_eq!(after.bbox, [low, high], "{what}: box");
    assert!(after.signed_area() < 0.0, "{what}: the wrong way round");
    // It does not touch itself, but at its welds.
    assert_eq!(
        contact_of(after, &mut HemWorkspace::new()),
        after.contact,
        "{what}"
    );
    assert_ne!(after.contact, Contact::Crossing, "{what}");
    for weld in &after.welds {
        assert!(weld[0] < weld[1], "{what}");
        assert_eq!(points[weld[0] as usize], points[weld[1] as usize], "{what}");
    }
    assert!(after.welds.windows(2).all(|w| w[0] < w[1]), "{what}");
    if after.welds.is_empty() {
        assert!(is_simple(points), "{what}: not simple");
    }
    // The piece only grows: what it was is inside what it is.
    for &p in &before.points {
        assert!(
            inside(points, p) || distance_to_line(points, p) < 1e-6,
            "{what}: {p} is no longer in the piece"
        );
    }
    assert!(area(points) >= area(&before.points) - 1e-6, "{what}");
    assert_eq!(
        (after.grain, after.label_at, after.label_room_mm),
        (before.grain, before.label_at, before.label_room_mm)
    );
}

/// A piece with the edges `edges` (segments, kind, line) from the first
/// point.
fn piece_with(points: &[DVec2], edges: &[(usize, RimKind, u32)]) -> PatternPiece {
    let plain: Vec<(usize, RimKind)> = edges.iter().map(|&(n, kind, _)| (n, kind)).collect();
    let mut piece = piece_of(points, &plain);
    for (edge, &(_, _, curve)) in piece.edges.iter_mut().zip(edges) {
        edge.curve = curve;
    }
    piece
}

/// Left side, hem, right side, waist: a rectangle of 200 by 300.
fn rectangle() -> PatternPiece {
    piece_with(
        &[v(0.0, 0.0), v(0.0, 300.0), v(200.0, 300.0), v(200.0, 0.0)],
        &[(1, SEAM, 1), (1, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
    )
}

// ---------------------------------------------------------------------------
// By hand
// ---------------------------------------------------------------------------

#[test]
fn a_rectangle_goes_straight_down() {
    let piece = rectangle();
    let (long, done) = dropped(&piece, 400.0).expect("a longer rectangle");
    check("rectangle", &piece, &long, 400.0);
    assert_eq!(
        done,
        HemDrop {
            hems: 1,
            prolonged: 2,
            darts: 0,
            lone_lips: 0
        }
    );
    assert_eq!(
        long.points,
        [
            v(0.0, 0.0),
            v(0.0, 300.0),
            v(0.0, 700.0),
            v(200.0, 700.0),
            v(200.0, 300.0),
            v(200.0, 0.0),
            v(0.0, 0.0)
        ]
    );
    assert_eq!(long.rim_at, [0, 1, 1, 2, 2, 3, 4]);
    let lines: Vec<_> = long.edges.iter().map(|e| e.line.clone()).collect();
    assert_eq!(lines, [0..3, 2..4, 3..6, 5..7]);
    let lengths: Vec<f64> = long.edges.iter().map(|e| e.len_mm).collect();
    assert_eq!(lengths, [700.0, 200.0, 700.0, 200.0]);
    assert_eq!(long.bbox, [v(0.0, 0.0), v(200.0, 700.0)]);
    assert_eq!(prolonged_mm(&long, 0), [0.0, 400.0]);
    assert_eq!(prolonged_mm(&long, 1), [0.0, 0.0]);
    assert_eq!(prolonged_mm(&long, 2), [400.0, 0.0]);
    assert_eq!(long.contact, Contact::None);
}

#[test]
fn no_drop_and_no_hem_leave_the_piece_as_it_is() {
    let piece = rectangle();
    let free = free_of(&piece);
    let mut ws = HemWorkspace::new();
    for mm in [0.0, -5.0, f64::NAN, 0.009, f64::NEG_INFINITY] {
        let mut same = piece.clone();
        assert_eq!(
            drop_hem(&mut same, &free, HEM, mm, &mut ws),
            Ok(HemDrop::default())
        );
        assert_eq!(same, piece, "{mm}");
    }
    // A side (sewn), the waist (free, but the piece is below it), a line
    // the piece is not on.
    for curve in [1, 2, 3, 12345] {
        let mut same = piece.clone();
        let done = drop_hem(&mut same, &free, curve, 400.0, &mut ws).expect("nothing to do");
        assert!(done.is_none(), "{curve}");
        assert_eq!(same, piece, "{curve}");
    }
    // The hem, if something is sewn to it.
    let mut same = piece.clone();
    let sewn = [false; 4];
    assert_eq!(
        drop_hem(&mut same, &sewn, HEM, 400.0, &mut ws),
        Ok(HemDrop::default())
    );
    assert_eq!(same, piece);
    // An empty piece.
    let mut empty = PatternPiece::new();
    assert_eq!(
        drop_hem(&mut empty, &[], HEM, 400.0, &mut ws),
        Ok(HemDrop::default())
    );
    assert_eq!(empty, PatternPiece::new());
}

#[test]
fn a_drop_beyond_the_longest_is_the_longest() {
    let piece = rectangle();
    let (long, _) = dropped(&piece, 1e9).expect("a longer rectangle");
    assert_eq!(long.bbox[1].y, 300.0 + HEM_DROP_MAX_MM);
    let (same, _) = dropped(&piece, HEM_DROP_MAX_MM).expect("a longer rectangle");
    assert_eq!(long, same);
}

#[test]
fn which_edges_are_free_and_which_are_hems() {
    let piece = rectangle();
    let mut free = Vec::new();
    free_edges(&piece, &[0], &mut free);
    assert_eq!(free, [false, true, false, true]);
    free_edges(&piece, &[9, 0], &mut free);
    assert_eq!(free, [false; 4]);
    free_edges(&piece, &[], &mut free);
    assert_eq!(free, [true; 4]);
    // Free all round: only the lower edge is a hem. The sides run up and
    // down, the waist has the piece below it.
    let mut hems = Vec::new();
    hem_edges(&piece, &free, &mut hems);
    assert_eq!(hems, [false, true, false, false]);
    hem_edges(&piece, &[false, true], &mut hems);
    assert_eq!(hems, [false, true, false, false]);
    hem_edges(&piece, &[], &mut hems);
    assert_eq!(hems, [false; 4]);
    // A hem that slants by 45° is one; by 70° it is not.
    for (rise, is_hem) in [(200.0, true), (550.0, false)] {
        let slanted = piece_with(
            &[
                v(0.0, 0.0),
                v(0.0, 300.0),
                v(200.0, 300.0 + rise),
                v(200.0, 0.0),
            ],
            &[(1, SEAM, 1), (1, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
        );
        hem_edges(&slanted, &free_of(&slanted), &mut hems);
        assert_eq!(hems, [false, is_hem, false, false], "{rise}");
    }
    // The lips of a dart are never free.
    let dart = with_dart(10.0);
    assert_eq!(
        free_of(&dart),
        [false, true, false, false, true, false, true]
    );
}

/// The edge of a rectangle 200 wide whose hem slants by `deg` from level.
fn slanted_by(deg: f64) -> PatternPiece {
    let rise = 200.0 * deg.to_radians().tan();
    piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 300.0),
            v(200.0, 300.0 + rise),
            v(200.0, 0.0),
        ],
        &[(1, SEAM, 1), (1, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// One rule of the hem for the table and the body (M4-1 review m3, M5-T12): the edge of
    /// the table is a hem exactly when [`is_hem`] says it of [`facing`], and [`facing`] reads
    /// the same normal the same in any frame the body may give it (a turned, scaled normal
    /// and a turned grain), so the frangia on the body and the drop on the table agree on
    /// slanted hems from 40° to 80°, across the 60° of the rule.
    #[test]
    fn the_body_and_the_table_read_one_rule_of_the_hem(
        deg in 40.0..80.0_f64,
        axis in (-1.0..1.0_f64, -1.0..1.0_f64, -1.0..1.0_f64),
        turn in -3.0..3.0_f64,
        scale in 0.01..100.0_f64,
    ) {
        let piece = slanted_by(deg);
        let mut hems = Vec::new();
        hem_edges(&piece, &free_of(&piece), &mut hems);
        let normal = DVec3::new(-deg.to_radians().sin(), deg.to_radians().cos(), 0.0);
        let on_table = facing(normal, DVec3::Y);
        prop_assert_eq!(hems[1], is_hem(on_table), "{}°", deg);
        if (deg - 60.0).abs() > 1e-9 {
            prop_assert_eq!(is_hem(on_table), deg < 60.0, "{}°", deg);
        }
        let axis = DVec3::new(axis.0, axis.1, axis.2);
        let rotation = axis
            .try_normalize()
            .map_or(DQuat::IDENTITY, |a| DQuat::from_axis_angle(a, turn));
        let on_body = facing(rotation * normal * scale, rotation * DVec3::Y);
        prop_assert!((on_body - on_table).abs() < 1e-12, "{} {}", on_body, on_table);
    }
}

#[test]
fn the_rule_of_the_hem_is_60_degrees() {
    assert!(is_hem(HEM_FACING_MIN));
    assert!(!is_hem(HEM_FACING_MIN - 1e-12));
    for deg in [0.0, 30.0, 59.9] {
        let piece = slanted_by(deg);
        let mut hems = Vec::new();
        hem_edges(&piece, &free_of(&piece), &mut hems);
        assert!(hems[1], "{deg}°");
    }
    for deg in [60.1, 75.0] {
        let piece = slanted_by(deg);
        let mut hems = Vec::new();
        hem_edges(&piece, &free_of(&piece), &mut hems);
        assert!(!hems[1], "{deg}°");
    }
    assert_eq!(facing(DVec3::ZERO, DVec3::Y), -1.0);
    assert_eq!(facing(DVec3::NAN, DVec3::Y), -1.0);
}

#[test]
fn slanted_sides_go_on_with_their_slant() {
    // Narrow at the waist, wide at the hem: 50 mm of flare on 300 on each
    // side; the hem has a point in the middle.
    let piece = piece_with(
        &[
            v(50.0, 0.0),
            v(0.0, 300.0),
            v(150.0, 300.0),
            v(300.0, 300.0),
            v(250.0, 0.0),
        ],
        &[(1, SEAM, 1), (2, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
    );
    let (long, done) = dropped(&piece, 300.0).expect("a longer trapezoid");
    check("trapezoid", &piece, &long, 300.0);
    assert_eq!(done.prolonged, 2);
    let side = 50.0_f64.hypot(300.0);
    // Left side: waist, old corner, new corner, in line.
    let [a, b, c] = [long.points[0], long.points[1], long.points[2]];
    assert_eq!(b, v(0.0, 300.0));
    assert!(((c - b).normalize() - (b - a).normalize()).length() < 1e-12);
    assert!((b.distance(c) - 300.0).abs() < 1e-12);
    assert!((long.edges[0].len_mm - (side + 300.0)).abs() < 1e-9);
    assert!((long.edges[2].len_mm - (side + 300.0)).abs() < 1e-9);
    // The new corners are where the sides, continued, are 300 farther.
    let down = 300.0 * 300.0 / side;
    let out = 300.0 * 50.0 / side;
    let hem = moved(&piece, &long, 300.0, 1);
    assert!(hem[0].distance(v(-out, 300.0 + down)) < 1e-9);
    assert!(hem[2].distance(v(300.0 + out, 300.0 + down)) < 1e-9);
    // The middle of the hem goes straight down by the whole drop: the hem
    // curves up towards the sides, as that of a flared skirt does.
    assert!(hem[1].distance(v(150.0, 600.0)) < 1e-9);
    // And it is a curve: it has the points that takes (M3-T30f).
    assert!(long.edge_points(1).len() > 12);
    check_level("trapezoid", &piece, &long, 300.0);
    assert!(long.bbox[0].x < 0.0, "the flare is outside the old box");
    // The hem is as much wider as the flare gives.
    assert!(long.edges[1].len_mm > 300.0 + 1.9 * out);
}

/// A hem that sags by 30 mm on 240 between two upright sides.
fn sagging() -> PatternPiece {
    let mut points = vec![v(0.0, 0.0), v(0.0, 300.0)];
    for k in 1..10 {
        let t = f64::from(k) / 10.0;
        points.push(v(
            240.0 * t,
            300.0 + 30.0 * (std::f64::consts::PI * t).sin(),
        ));
    }
    points.extend([v(240.0, 300.0), v(240.0, 0.0)]);
    piece_with(
        &points,
        &[
            (1, SEAM, 1),
            (10, NOBODY, HEM),
            (1, SEAM, 2),
            (1, NOBODY, 3),
        ],
    )
}

#[test]
fn a_curved_hem_between_upright_sides_stays_parallel_to_itself() {
    let piece = sagging();
    let (long, _) = dropped(&piece, 125.0).expect("a longer piece");
    check("curved hem", &piece, &long, 125.0);
    assert_eq!(long.edges[0].len_mm, 425.0);
    assert_eq!(long.edges[2].len_mm, 425.0);
    let (was, is) = (piece.edge_points(1), moved(&piece, &long, 125.0, 1));
    // The ends go straight down by the drop, with the sides. So does every
    // point, as far as its level: both neighbours are upright.
    assert_eq!(is[0], was[0] + v(0.0, 125.0));
    assert_eq!(is[10], was[10] + v(0.0, 125.0));
    for (was, is) in was.iter().zip(&is) {
        assert_eq!(is.x, was.x);
        assert!(is.y >= was.y + 125.0);
    }
    // The hem leaves each side 21° out of square, and the side leans over
    // it: the ends are short of the level, by a little less than a straight
    // hem at that slant would leave them (125 × (1 − cos 21°) = 8.4), and
    // the hem comes up to them over four times that, 31 mm: the first point,
    // 25.7 mm along, is nearly there.
    let short = check_level("curved hem", &piece, &long, 125.0);
    assert!((short - 7.818).abs() < 1e-3, "{short}");
    assert!((from_hem(&piece, is[1]) - 124.350).abs() < 1e-3);
    for is in &is[2..9] {
        assert!((from_hem(&piece, *is) - 125.0).abs() < LEVEL_MM);
    }
    // Where the hem is level, in the middle, the point goes down by the
    // drop; where it slants, by more: the new hem is parallel to the old
    // one, not a copy of it.
    assert!((is[5] - was[5] - v(0.0, 125.0)).length() < LEVEL_MM);
    assert!((is[2].y - was[2].y - 129.311).abs() < 1e-3, "{}", is[2].y);
    // As the piece is, about its middle.
    for k in 0..=10 {
        let mirrored = v(240.0 - is[10 - k].x, is[10 - k].y);
        assert!(is[k].distance(mirrored) < 1e-9, "{k}");
    }
}

#[test]
fn a_slanted_hem_between_upright_sides_stays_parallel_to_itself() {
    // The hem goes down by 20° from the left side to the right one.
    let slope = 20.0_f64.to_radians();
    let mut points = vec![v(0.0, 0.0)];
    points.extend((0..=6).map(|k| {
        let x = 40.0 * f64::from(k);
        v(x, 300.0 + x * slope.tan())
    }));
    points.push(v(240.0, 0.0));
    let piece = piece_with(
        &points,
        &[(1, SEAM, 1), (6, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
    );
    let (long, _) = dropped(&piece, 200.0).expect("a longer piece");
    check("slanted hem", &piece, &long, 200.0);
    assert_eq!(long.edges[0].len_mm, 500.0);
    let (was, is) = (piece.edge_points(1), moved(&piece, &long, 200.0, 1));
    for (was, is) in was.iter().zip(&is) {
        assert_eq!(is.x, was.x);
    }
    // The left side leans over the hem: its end, 200 down, is 200 × cos 20°
    // from the hem, and the hem comes up to it over four times what it is
    // short, 48 mm: the first point, 42.6 mm along, is on the way.
    let short = check_level("slanted hem", &piece, &long, 200.0);
    assert!(
        (short - 200.0 * (1.0 - slope.cos())).abs() < 1e-9,
        "{short}"
    );
    assert!(HEM_BLEND_RUN * short > 40.0 / slope.cos());
    let first = from_hem(&piece, is[1]);
    assert!(first > 200.0 - short && first < 200.0 - 1e-3, "{first}");
    // Then the hem is parallel to the old one, 200 away across it.
    for k in 2..=4 {
        assert!((is[k].y - was[k].y - 200.0 / slope.cos()).abs() < LEVEL_MM);
    }
    // The right side leans away from the hem: its end is 200 from the
    // corner, and the hem turns about the corner to it, level all the way.
    assert_eq!(is[6], was[6] + v(0.0, 200.0));
    assert!((is[5].distance(was[6]) - 200.0).abs() < LEVEL_MM);
}

#[test]
fn a_point_that_cannot_reach_the_level_stops_at_twice_the_drop() {
    // A hem with a step in it, 70° steep, between upright sides: going
    // straight down from the top of the step, the step stays close.
    let step = v(40.0, 40.0 * 70.0_f64.to_radians().tan());
    let top = v(200.0, 300.0);
    let piece = piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 300.0),
            top,
            top + step,
            v(440.0, 300.0 + step.y),
            v(440.0, 0.0),
        ],
        &[(1, SEAM, 1), (3, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
    );
    let (long, _) = dropped(&piece, 100.0).expect("a longer piece");
    check("step", &piece, &long, 100.0);
    check_level("step", &piece, &long, 100.0);
    let is = moved(&piece, &long, 100.0, 1);
    assert_eq!(is[1], top + v(0.0, HEM_REACH_MAX * 100.0));
    assert!(from_hem(&piece, is[1]) < 99.0);
    assert!((is[2] - (top + step + v(0.0, 100.0))).length() < LEVEL_MM);
}

/// A hem that is hollow towards the new one, an arch 12 mm high over 240,
/// which turns in 486 mm of room at its top: 700 mm from it the level
/// comes to a point (M3 review D, M1). The new hem is rounded there: it
/// turns by no more than 3° from a chord to the next, and is beyond the
/// level by no more than [`HEM_ROUND_MM`].
#[test]
fn a_hollow_hem_comes_to_no_point() {
    let mut points = vec![v(0.0, 0.0)];
    points.extend((0..=12).map(|k| {
        let x = 20.0 * f64::from(k);
        v(x, 300.0 - 12.0 * (std::f64::consts::PI * x / 240.0).sin())
    }));
    points.push(v(240.0, 0.0));
    let piece = piece_with(
        &points,
        &[
            (1, SEAM, 1),
            (12, NOBODY, HEM),
            (1, SEAM, 2),
            (1, NOBODY, 3),
        ],
    );
    let mm = 700.0;
    let (long, _) = dropped(&piece, mm).expect("a longer piece");
    check("arch", &piece, &long, mm);
    check_level("arch", &piece, &long, mm);
    check_forward("arch", &long);
    let is = long.edge_points(1);
    let turn = |w: &[DVec2]| {
        let (a, b) = (w[1] - w[0], w[2] - w[1]);
        a.perp_dot(b).atan2(a.dot(b)).to_degrees()
    };
    // Away from the sides, which lean over the hem and are come up to.
    let middle = |w: &&[DVec2]| w[1].x > 60.0 && w[1].x < 180.0;
    let most = (is.windows(3).filter(middle))
        .map(|w| turn(w).abs())
        .fold(0.0, f64::max);
    assert!(most <= 3.0, "the hem turns by {most}° at a point");
    // It is rounded: beyond the level somewhere, and by no more than may be.
    let beyond = (is.iter().filter(|p| p.x > 60.0 && p.x < 180.0))
        .map(|p| from_hem(&piece, *p) - mm)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(
        beyond > 0.01 && beyond <= HEM_ROUND_MM + LEVEL_MM,
        "{beyond}"
    );
}

/// Half a piece on the fold (its left side, upright), its hem going down
/// away from the fold by 2.9° and curving up again: opened, the two halves
/// of the hem meet at a point on the fold, hollow towards the new hem.
/// Lengthened as a piece on the fold, the hem meets the fold square
/// whatever the drop (M3 review, M1): the level is that of the hem and of
/// the hem turned over, and the hollow across the fold is closed. The end
/// stays on the fold, to the bit.
#[test]
fn a_hem_meets_the_fold_square() {
    let mut points = vec![v(0.0, 0.0)];
    points.extend((0..=12).map(|k| {
        let x = 20.0 * f64::from(k);
        v(x, 300.0 + 0.05 * x - 0.000_1 * x * x)
    }));
    points.push(v(240.0, 0.0));
    let piece = piece_with(
        &points,
        &[
            (1, NOBODY, 1),
            (12, NOBODY, HEM),
            (1, SEAM, 2),
            (1, NOBODY, 3),
        ],
    );
    let free = free_of(&piece);
    let fold = [true, false, false, false];
    // The angle between the fold and the hem over its first 10 mm, less a
    // right angle, degrees.
    let out_of_square = |long: &PatternPiece| {
        let hem = long.edge_points(1);
        let at = hem
            .iter()
            .find(|p| p.distance(hem[0]) >= 10.0)
            .expect("a hem");
        let along = *at - hem[0];
        along.y.atan2(along.x).to_degrees().abs()
    };
    let mut ws = HemWorkspace::new();
    // From 200 mm: for a shorter drop the disc is no larger than the drop,
    // and the point the old hem has at the fold is closed over less.
    for mm in [200.0, 400.0, 900.0, 1500.0] {
        let what = format!("on the fold, by {mm}");
        let mut long = piece.clone();
        drop_hem_folded(&mut long, &free, &fold, HEM, mm, &mut ws).expect("a longer piece");
        assert_eq!(contact_of(&long, &mut ws), Contact::None, "{what}");
        // The fold goes on straight, by the drop and what the hem turned
        // over asks more.
        let grew = long.edges[0].len_mm - piece.edges[0].len_mm;
        assert!(
            grew >= mm - 1e-9 && grew <= 1.01 * mm + 1.0,
            "{what}: {grew}"
        );
        assert!(
            long.edge_points(0).iter().all(|p| p.x == 0.0),
            "{what}: the fold is no longer on its line"
        );
        let is = out_of_square(&long);
        assert!(
            is <= 2.0,
            "{what}: the hem leaves the fold {is}° out of square"
        );
        // No nearer to the old hem than the drop, nor to the old hem
        // turned over; beyond it only where the hollow is closed.
        let round = HEM_ROUND_MM.min(HEM_ROUND_SHARE * mm) + LEVEL_MM;
        for p in long.edge_points(1) {
            let level = from_hem(&piece, *p).min(from_hem(&piece, v(-p.x, p.y)));
            assert!(
                level >= mm - CHORD_MM && level <= mm + round,
                "{what}: {p} is {level} from the hem"
            );
        }
        // As a piece that is not on the fold the hem leaves it as the old
        // one did, 2.9° out of square, or more.
        let (plain, _) = dropped(&piece, mm).expect("a longer piece");
        let was = out_of_square(&plain);
        eprintln!("{what}: {is:.2}° out of square, {was:.2}° not on the fold");
        assert!(
            was > 2.5,
            "{what}: {was}° as a piece that is not on the fold"
        );
    }
    // A hem square to the fold is lengthened as it was, to the bit.
    let square = rectangle();
    let mut on_fold = square.clone();
    let flags = vec![true; square.edges.len()];
    drop_hem_folded(&mut on_fold, &free_of(&square), &flags, HEM, 400.0, &mut ws)
        .expect("a longer rectangle");
    assert_eq!(on_fold, dropped(&square, 400.0).expect("a rectangle").0);
}

/// The hem of the review of M3 (m1): 400 mm with two waves of 10 mm, between sides that
/// flare by 0.25, lengthened by 25 mm. Rounded, it had three points in a row 4.6 µm apart
/// that turned by −173.7° and +174.3°: an end of a hollow added beside a point the hem had.
#[test]
fn a_wavy_hem_has_no_segment_next_to_nothing() {
    let h = 300.0;
    let out = h * 0.25_f64.tan();
    for (steps, mm) in [(40_u32, 25.0), (40, 60.0), (64, 25.0), (25, 150.0)] {
        let mut points = vec![v(0.0, 0.0)];
        points.extend((0..=steps).map(|k| {
            let t = f64::from(k) / f64::from(steps);
            let wave = 10.0 * (4.0 * std::f64::consts::PI * t).sin();
            v(-out + (400.0 + 2.0 * out) * t, h + wave)
        }));
        points.push(v(400.0, 0.0));
        let piece = piece_with(
            &points,
            &[
                (1, SEAM, 1),
                (steps as usize, NOBODY, HEM),
                (1, SEAM, 2),
                (1, NOBODY, 3),
            ],
        );
        let (long, _) = dropped(&piece, mm).expect("a longer piece");
        let what = format!("waves in {steps} steps, by {mm}");
        check(&what, &piece, &long, mm);
        check_forward(&what, &long);
    }
}

/// A piece with a dart on its hem, its mouth `mouth` mm wide (welded if
/// that is zero): left side, hem, lip, lip, hem, right side, waist.
fn with_dart(mouth: f64) -> PatternPiece {
    let mut piece = piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 300.0),
            v(100.0 - 0.5 * mouth, 300.0),
            v(100.0, 150.0),
            v(100.0 + 0.5 * mouth, 300.0),
            v(200.0, 300.0),
            v(200.0, 0.0),
        ],
        &[
            (1, SEAM, 1),
            (1, NOBODY, HEM),
            (1, RimKind::Dart, 5),
            (1, RimKind::Dart, 5),
            (1, NOBODY, HEM),
            (1, SEAM, 2),
            (1, NOBODY, 3),
        ],
    );
    if mouth == 0.0 {
        piece.welds.push([2, 4]);
        piece.contact = Contact::Welded;
    }
    piece
}

#[test]
fn a_dart_on_the_hem_goes_down_with_it() {
    let piece = with_dart(20.0);
    let (long, done) = dropped(&piece, 50.0).expect("a longer piece");
    check("dart", &piece, &long, 50.0);
    assert_eq!(
        done,
        HemDrop {
            hems: 2,
            prolonged: 4,
            darts: 1,
            lone_lips: 0
        }
    );
    // Both lips are 50 longer, straight down: the dart keeps its width.
    let lip = 10.0_f64.hypot(150.0);
    assert!((long.edges[2].len_mm - (lip + 50.0)).abs() < 1e-12);
    assert!((long.edges[3].len_mm - (lip + 50.0)).abs() < 1e-12);
    assert_eq!(long.edge_points(2)[..2], [v(90.0, 350.0), v(90.0, 300.0)]);
    assert_eq!(long.edge_points(3)[1..], [v(110.0, 300.0), v(110.0, 350.0)]);
    assert_eq!(prolonged_mm(&long, 2), [50.0, 0.0]);
    assert_eq!(prolonged_mm(&long, 3), [0.0, 50.0]);
    assert_eq!(long.contact, Contact::None);
    // It still has a cutting line, with the cap of the dart on the new hem.
    let widths = [10.0, 30.0, 0.0, 0.0, 30.0, 10.0, 10.0];
    let mut line = CutLine::new();
    let allowances = Allowances {
        widths: &widths,
        centre_x: 0.0,
        centre: &[],
    };
    cut_line(&long, allowances, &mut AllowanceWorkspace::new(), &mut line).expect("a cutting line");
    assert_eq!(line.darts.len(), 1);
    assert_eq!(line.darts[0].mouth, [v(90.0, 350.0), v(110.0, 350.0)]);
}

#[test]
fn a_welded_dart_on_the_hem_stays_welded() {
    let piece = with_dart(0.0);
    assert_eq!(
        contact_of(&piece, &mut HemWorkspace::new()),
        Contact::Welded
    );
    let (long, done) = dropped(&piece, 50.0).expect("a longer piece");
    check("welded dart", &piece, &long, 50.0);
    assert_eq!(done.darts, 1);
    assert_eq!(long.contact, Contact::Welded);
    // The old mouth and the new one: two welds.
    assert_eq!(long.welds, [[3, 7], [4, 6]]);
    assert_eq!(long.points[3], v(100.0, 350.0));
    assert_eq!(long.points[4], v(100.0, 300.0));
    let widths = [10.0, 30.0, 0.0, 0.0, 30.0, 10.0, 10.0];
    let mut line = CutLine::new();
    let allowances = Allowances {
        widths: &widths,
        centre_x: 0.0,
        centre: &[],
    };
    cut_line(&long, allowances, &mut AllowanceWorkspace::new(), &mut line).expect("a cutting line");
    assert_eq!(line.darts.len(), 0, "a welded mouth has no cap");
}

#[test]
fn a_dart_at_the_end_of_the_hem_is_told() {
    // Hem, dart, then a stretch that is sewn: only the first lip is at the
    // hem.
    let piece = piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 300.0),
            v(150.0, 300.0),
            v(160.0, 150.0),
            v(170.0, 300.0),
            v(200.0, 300.0),
            v(200.0, 0.0),
        ],
        &[
            (1, SEAM, 1),
            (1, NOBODY, HEM),
            (1, RimKind::Dart, 5),
            (1, RimKind::Dart, 5),
            (1, SEAM, 4),
            (1, SEAM, 2),
            (1, NOBODY, 3),
        ],
    );
    let (long, done) = dropped(&piece, 40.0).expect("a longer piece");
    assert_eq!(
        done,
        HemDrop {
            hems: 1,
            prolonged: 2,
            darts: 0,
            lone_lips: 1
        }
    );
    assert_eq!(prolonged_mm(&long, 2), [40.0, 0.0]);
    assert_eq!(prolonged_mm(&long, 3), [0.0, 0.0]);
    assert!((long.edges[2].len_mm - long.edges[3].len_mm - 40.0).abs() < 1e-12);
    assert_ne!(long.contact, Contact::Crossing);
}

#[test]
fn sides_that_would_cross_are_refused() {
    // Wide at the waist, narrow at the hem: the sides meet 150 mm below
    // the hem, 158 along themselves.
    let piece = piece_with(
        &[v(0.0, 0.0), v(100.0, 300.0), v(200.0, 300.0), v(300.0, 0.0)],
        &[(1, SEAM, 1), (1, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
    );
    let free = free_of(&piece);
    let mut ws = HemWorkspace::new();
    for mm in [50.0, 100.0, 158.0] {
        let (long, _) = dropped(&piece, mm).unwrap_or_else(|e| panic!("{mm}: {e}"));
        check("narrowing", &piece, &long, mm);
        assert!(long.edges[1].len_mm < piece.edges[1].len_mm);
    }
    for mm in [158.2, 400.0, 1500.0] {
        let mut same = piece.clone();
        assert_eq!(
            drop_hem(&mut same, &free, HEM, mm, &mut ws),
            Err(HemError::Crossing),
            "{mm}"
        );
        assert_eq!(same, piece, "{mm}");
    }
    // The workspace that refused serves the next piece.
    let mut next = rectangle();
    drop_hem(&mut next, &free, HEM, 400.0, &mut ws).expect("a longer rectangle");
    assert_eq!(next, dropped(&rectangle(), 400.0).expect("a rectangle").0);
}

#[test]
fn an_edge_that_arrives_level_is_continued_down_the_grain() {
    // The hem ends at a step: the edge after it runs level, away from it.
    let piece = piece_with(
        &[
            v(0.0, 0.0),
            v(0.0, 300.0),
            v(200.0, 300.0),
            v(260.0, 290.0),
            v(260.0, 0.0),
        ],
        &[
            (1, SEAM, 1),
            (1, NOBODY, HEM),
            (1, SEAM, 4),
            (1, SEAM, 2),
            (1, NOBODY, 3),
        ],
    );
    let (long, _) = dropped(&piece, 80.0).expect("a longer piece");
    check("step", &piece, &long, 80.0);
    assert_eq!(long.edge_points(1), [v(0.0, 380.0), v(200.0, 380.0)]);
    assert_eq!(long.edge_points(2)[..2], [v(200.0, 380.0), v(200.0, 300.0)]);
}

#[test]
fn what_is_not_an_outline_is_refused() {
    let piece = rectangle();
    let mut ws = HemWorkspace::new();
    let mut same = piece.clone();
    assert_eq!(
        drop_hem(&mut same, &[true; 3], HEM, 100.0, &mut ws),
        Err(HemError::Edges { edges: 4, free: 3 })
    );
    let free = free_of(&piece);
    let broken: [fn(&mut PatternPiece); 5] = [
        |p| p.points[2].x = f64::NAN,
        |p| {
            p.points.pop();
        },
        |p| p.edges[1].line = 1..2,
        |p| p.edges[3].line.end = 4,
        |p| p.welds.push([1, 9]),
    ];
    for (k, damage) in broken.into_iter().enumerate() {
        let mut bad = piece.clone();
        damage(&mut bad);
        let was = bad.clone();
        assert_eq!(
            drop_hem(&mut bad, &free, HEM, 100.0, &mut ws),
            Err(HemError::Malformed),
            "{k}"
        );
        // NaN is not equal to itself: compare what is printed.
        assert_eq!(format!("{bad:?}"), format!("{was:?}"), "{k}");
    }
    assert_eq!(same, piece);
}

/// A band of 170 by 40 mm under a waist, its hem lengthened by 500 and
/// opened to a fan: the side at the right `slant` degrees out of square
/// with the hem, leaning away from the piece. Returns how far the hem is
/// from the waist, least and most, lengthened and then opened.
fn band_opened(slant: f64, fan: f64) -> [[f64; 2]; 2] {
    let top = 170.0 - 40.0 * slant.to_radians().tan();
    let mut points = vec![v(0.0, 0.0)];
    points.extend((0..=8).map(|k| v(21.25 * f64::from(k), 40.0)));
    points.push(v(top, 0.0));
    let piece = piece_with(
        &points,
        &[(1, SEAM, 1), (8, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
    );
    let (long, _) = dropped(&piece, 500.0).expect("a longer band");
    check_level("band", &piece, &long, 500.0);
    let mut open = long.clone();
    let rigid = Rigid {
        centre: &[],
        legs: &[],
        rise: &[],
    };
    spread_to_fan(&mut open, HEM, fan, rigid, &mut SpreadWorkspace::new()).expect("a fan");
    // Along the chords of the hem too, eight places on each.
    let span = |piece: &PatternPiece| {
        let waist = piece.edge_points(3);
        let places = piece.edge_points(1).windows(2).flat_map(|w| {
            (0..=8).map(move |k| distance_to_line(waist, w[0].lerp(w[1], f64::from(k) / 8.0)))
        });
        places.fold([f64::INFINITY, f64::NEG_INFINITY], |m, d| {
            [m[0].min(d), m[1].max(d)]
        })
    };
    [span(&long), span(&open)]
}

/// An opened hem is as far from the waist as it was, along its chords too,
/// within this, mm: the chords of the opened edge are inside its arc.
const OPENED_MM: f64 = 0.25;

/// Between two sides square to it a level hem is level when it is opened.
#[test]
fn a_level_hem_between_square_sides_is_level_when_it_is_opened() {
    for fan in [20.0, 45.0, 90.0] {
        let [long, open] = band_opened(0.0, fan);
        assert!((long[0] - 540.0).abs() < 1e-9 && (long[1] - 540.0).abs() < 1e-9);
        // The chords of the opened edge are inside the arc: 0.21 at most,
        // where a quarter of a circle draws the 5 mm between two slits out
        // to 27.
        assert!(
            open[0] > 539.75 && open[1] < 540.0 + 1e-9,
            "{fan}: {open:?}"
        );
    }
}

/// **And beside a side that is not square** (M3-T30e; until then the
/// opening lifted the hem, the part of review M3-c m3 that is not in
/// `drop_hem`). Lengthened, the hem of the band is 539.9 to 542.1 mm from
/// the waist (it turns about the corner of the line of the hem, 40 mm
/// under that of the waist, to the end of the side); opened, least and
/// most, with the slits from a fraction of the length of the hem to the
/// same fraction of the waist, as they were:
///
/// | side out of square | fan 20° | fan 45° | fan 90° |
/// | --- | --- | --- | --- |
/// | 5° | 540.0..540.6 | 540.0..540.9 | 539.9..541.1 |
/// | 9.6° (the circle skirt at 44) | 540.0..541.2 | 540.0..542.5 | 540.0..543.2 |
/// | 13.6° | 540.0..541.6 | 540.0..543.9 | 540.0..545.0 |
/// | 18.3° (the circle skirt at 54) | 540.0..542.1 | 540.0..545.5 | 540.0..547.6 |
///
/// The hem has more of its length towards the side that leans away, so
/// those slits were not square to the waist, and what is between two of
/// them turned about a hinge that is not above it. With every slit hinged
/// at the foot of the normal of the hem, and the part of the hem beyond
/// the waist a fan about its corner (`mou_pattern::spread`, "The rule"),
/// the hem is where the lengthening left it within [`OPENED_MM`]: at
/// 18.3° and a quarter of a circle 539.95..542.17 from 539.99..542.13.
#[test]
fn a_level_hem_is_level_when_it_is_opened() {
    for slant in [5.0, 9.6, 13.6, 18.3] {
        for fan in [20.0, 45.0, 90.0] {
            let [long, open] = band_opened(slant, fan);
            println!("{slant}° out of square, fan {fan}°: {long:.2?} -> {open:.2?}");
            assert!(
                open[0] > long[0] - OPENED_MM && open[1] < long[1] + OPENED_MM,
                "{slant}° out of square, fan {fan}°: {long:?} lengthened, {open:?} opened"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

/// A panel: waist, two sides each with its flare, a hem that sags, perhaps
/// a dart on the hem.
#[derive(Debug, Clone)]
struct Panel {
    waist: f64,
    height: f64,
    /// Flare of the left and of the right side, radians: positive away
    /// from the piece going down.
    flare: [f64; 2],
    /// Points of the hem between its corners.
    inner: usize,
    sag: f64,
    /// The dart: the point of the hem it is at, half its mouth, its depth.
    dart: Option<(usize, f64, f64)>,
}

fn panels() -> impl Strategy<Value = Panel> {
    (
        150.0..400.0,
        150.0..500.0,
        [-0.5..0.7, -0.5..0.7],
        1..6_usize,
        -8.0..15.0,
        prop::option::of((0..6_usize, prop_oneof![Just(0.0), 0.5..8.0], 0.2..0.6)),
    )
        .prop_map(|(waist, height, flare, inner, sag, dart)| Panel {
            waist,
            height,
            flare,
            inner,
            sag,
            dart: dart.map(|(at, half, depth)| (at % inner, half, depth * height)),
        })
}

impl Panel {
    /// The piece, or `None` if its hem is too narrow to be one or its
    /// dart does not fit.
    fn piece(&self) -> Option<PatternPiece> {
        let left = -self.height * self.flare[0].tan();
        let right = self.waist + self.height * self.flare[1].tan();
        if right - left < 120.0 {
            return None;
        }
        let frame = [
            v(0.0, 0.0),
            v(left, self.height),
            v(right, self.height),
            v(self.waist, 0.0),
            v(0.0, 0.0),
        ];
        let mut points = vec![v(0.0, 0.0), v(left, self.height)];
        let mut edges = vec![(1, SEAM, 1)];
        let mut segments = 0;
        for k in 1..=self.inner {
            let t = k as f64 / (self.inner + 1) as f64;
            let at = v(
                left + (right - left) * t,
                self.height + self.sag * (std::f64::consts::PI * t).sin(),
            );
            segments += 1;
            match self.dart {
                Some((dart, half, depth)) if dart + 1 == k => {
                    let apex = at - v(0.0, depth);
                    if !inside(&frame, apex) || distance_to_line(&frame, apex) < 20.0 {
                        return None;
                    }
                    points.extend([at - v(half, 0.0), at - v(0.0, depth), at + v(half, 0.0)]);
                    edges.extend([
                        (segments, NOBODY, HEM),
                        (1, RimKind::Dart, 5),
                        (1, RimKind::Dart, 5),
                    ]);
                    segments = 0;
                }
                _ => points.push(at),
            }
        }
        points.extend([v(right, self.height), v(self.waist, 0.0)]);
        edges.extend([(segments + 1, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)]);
        let mut piece = piece_with(&points, &edges);
        if let Some((dart, half, _)) = self.dart
            && half == 0.0
        {
            let mouth = 2 + dart as u32;
            piece.welds.push([mouth, mouth + 2]);
            piece.contact = Contact::Welded;
        }
        Some(piece)
    }
}

/// The edges of a panel that arrive at its hem: the sides and the lips.
fn arriving(piece: &PatternPiece) -> impl Iterator<Item = usize> + '_ {
    let last = piece.edges.len() - 1;
    (0..last).filter(|&e| piece.edges[e].curve != HEM)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    #[test]
    fn a_lengthened_panel_is_a_panel(panel in panels(), mm in 0.5..1500.0_f64, less in 0.0..1.0_f64) {
        let Some(piece) = panel.piece() else {
            return Ok(());
        };
        let mut ws = HemWorkspace::new();
        prop_assert_eq!(contact_of(&piece, &mut ws), piece.contact);
        let free = free_of(&piece);

        // Nothing: the same piece.
        let mut same = piece.clone();
        prop_assert_eq!(drop_hem(&mut same, &free, HEM, 0.0, &mut ws), Ok(HemDrop::default()));
        prop_assert_eq!(&same, &piece);

        let mut long = piece.clone();
        match drop_hem(&mut long, &free, HEM, mm, &mut ws) {
            Err(error) => {
                // Only sides that lean towards each other are refused.
                prop_assert_eq!(error, HemError::Crossing);
                prop_assert_eq!(&long, &piece);
                prop_assert!(panel.flare[0] + panel.flare[1] < 0.0, "{:?}", panel);
            }
            Ok(done) => {
                check("panel", &piece, &long, mm);
                check_level("panel", &piece, &long, mm);
                if panel.flare[0] >= 0.0 && panel.flare[1] >= 0.0 {
                    check_forward("panel", &long);
                }
                let lips = if panel.dart.is_some() { 2 } else { 0 };
                prop_assert_eq!(done.prolonged, 2 + lips);
                prop_assert_eq!(done.lone_lips, 0);
                // Every edge that arrives at the hem is longer by the drop,
                // whatever its slant: two pieces sewn along one stay matched.
                for e in arriving(&piece) {
                    let grew = long.edges[e].len_mm - piece.edges[e].len_mm;
                    prop_assert!((grew - mm).abs() < 1e-9, "edge {}: {}", e, grew);
                }
                // The same bytes from a new workspace.
                let (again, _) = dropped(&piece, mm).expect("the same again");
                prop_assert_eq!(&again, &long);

                // A shorter drop: the edges that arrive at the hem are shorter.
                let short_mm = mm * less;
                let (short, _) = dropped(&piece, short_mm).expect("a shorter drop");
                for e in arriving(&piece) {
                    prop_assert!(short.edges[e].len_mm <= long.edges[e].len_mm);
                }
                // Between sides that do not lean towards each other no two points of the
                // hem come nearer as they go down: the shorter piece is smaller, and inside
                // the longer. (Sides that do squeeze the hem to nothing where they meet,
                // and just before that the piece no longer grows.)
                if panel.flare[0] + panel.flare[1] >= 0.0 {
                    prop_assert!(area(&short.points) <= area(&long.points) + 1e-6);
                    prop_assert!(short.bbox[1].y <= long.bbox[1].y + 1e-9);
                    for &p in &short.points {
                        prop_assert!(
                            inside(&long.points, p) || distance_to_line(&long.points, p) < 1e-6,
                            "{} of the shorter piece is outside the longer",
                            p
                        );
                    }
                }
            }
        }
    }

    /// A hem that wobbles, as a line of the body does when it is flattened,
    /// between sides that do not lean towards each other: it is lengthened
    /// whatever the drop, the sides by exactly the drop, and the new hem is
    /// at the drop from the old one but where it comes up to an end.
    #[test]
    fn a_hem_that_wobbles_is_lengthened_to_its_level(
        (waist, height) in (150.0..400.0_f64, 40.0..400.0_f64),
        flare in [0.0..0.45_f64, 0.0..0.45_f64],
        wobble in prop::collection::vec(-1.0..1.0_f64, 3..24),
        (amplitude, sag) in (0.0..6.0_f64, -8.0..15.0_f64),
        mm in 0.5..1500.0_f64,
    ) {
        let left = -height * flare[0].tan();
        let right = waist + height * flare[1].tan();
        let mut points = vec![v(0.0, 0.0), v(left, height)];
        let steps = wobble.len() + 1;
        // The hem never turns back: it wobbles by a third of a step at
        // most, 31° from one point to the next.
        let amplitude = amplitude.min(0.3 * (right - left) / steps as f64);
        for (k, by) in wobble.iter().enumerate() {
            let t = (k + 1) as f64 / steps as f64;
            let y = height + sag * (std::f64::consts::PI * t).sin() + amplitude * by;
            points.push(v(left + (right - left) * t, y));
        }
        points.extend([v(right, height), v(waist, 0.0)]);
        let piece = piece_with(
            &points,
            &[(1, SEAM, 1), (steps, NOBODY, HEM), (1, SEAM, 2), (1, NOBODY, 3)],
        );
        prop_assume!(contact_of(&piece, &mut HemWorkspace::new()) == Contact::None);
        let (long, done) = dropped(&piece, mm).expect("sides that do not meet");
        check("wobble", &piece, &long, mm);
        check_level("wobble", &piece, &long, mm);
        check_forward("wobble", &long);
        prop_assert_eq!(done, HemDrop { hems: 1, prolonged: 2, darts: 0, lone_lips: 0 });
        for e in [0, 2] {
            let grew = long.edges[e].len_mm - piece.edges[e].len_mm;
            prop_assert!((grew - mm).abs() < 1e-9, "edge {}: {}", e, grew);
        }
    }

    /// Two pieces sewn along a side, each with its own slant there: the
    /// seam grows by the same on both.
    #[test]
    fn both_sides_of_a_seam_grow_alike(front in panels(), back in panels(), mm in 0.5..1500.0_f64) {
        let (Some(front), Some(back)) = (front.piece(), back.piece()) else {
            return Ok(());
        };
        let (Ok((long_front, _)), Ok((long_back, _))) = (dropped(&front, mm), dropped(&back, mm)) else {
            return Ok(());
        };
        // The right side of the front goes with the left side of the back.
        let (f, b) = (front.edges.len() - 2, 0);
        let was = front.edges[f].len_mm - back.edges[b].len_mm;
        let is = long_front.edges[f].len_mm - long_back.edges[b].len_mm;
        prop_assert!((is - was).abs() < 1e-9, "{} -> {}", was, is);
        let ends = [prolonged_mm(&long_front, f)[0], prolonged_mm(&long_back, b)[1]];
        prop_assert!((ends[0] - ends[1]).abs() < 1e-9 && (ends[0] - mm).abs() < 1e-9);
    }
}
