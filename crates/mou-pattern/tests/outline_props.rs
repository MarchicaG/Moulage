//! The outline of a flattened piece and the table (M2-T16, D37).
//!
//! - The frame: y down, origin at the top left of the box, counter-clockwise
//!   as seen on the table.
//! - The simplification: no point farther than 0.2 mm, the ends of the
//!   stretches untouched, every stretch as long as before to a few
//!   hundredths, whatever its shape; straight sides become two points.
//! - Darts: the two lips keep the same points; a dart closed at the mouth,
//!   along a stretch, or all along is welded there and touches itself
//!   without crossing; lips on the wrong side of each other cross.
//! - Label and grain inside the piece, the label where there is most room.
//! - Bad input gives an empty outline, never a panic.
//! - The table: pieces in the order given, never overlapping, each moving
//!   no more than the pieces before it grow.
//! - Properties on random pieces; real flattenings of made-up pieces.
//!
//! The reference garments are in `crates/mou-core/tests/outline_golden.rs`.

// Exact comparisons are the point of the frame and determinism tests.
// The casts are of small counts.
#![allow(
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

mod flatten_common;
mod outline_common;

use std::f64::consts::{PI, TAU};

use flatten_common::{dome, plane, with_arcs};
use glam::{DVec2, DVec3};
use mou_pattern::flatten::{FlatPiece, FlattenJob};
use mou_pattern::outline::{Contact, OutlineWorkspace, PatternPiece, outline};
use mou_pattern::piece::{NO_ARC, NO_CURVE, PieceMesh, RimArc, RimKind};
use mou_pattern::sheet::{TABLE_ROW_MIN, table, table_columns};
use outline_common::{check, distance_to_outline, inside};
use proptest::prelude::*;

/// A piece that is only a rim: the polygon `uv` (y up, counter-clockwise),
/// divided into stretches that start at the rim indices `starts` (the first
/// is 0). `darts`: pairs of stretches that are the two lips of a dart, the
/// points of the first being those of the second in opposite order.
fn rim_piece(uv: &[DVec2], starts: &[u32], darts: &[[usize; 2]]) -> (PieceMesh, FlatPiece) {
    let count = u32::try_from(uv.len()).expect("a short rim");
    let mut mesh = PieceMesh::new();
    mesh.rim = (0..count).collect();
    mesh.source = (0..count).collect();
    let mut ends = starts.to_vec();
    ends.push(count);
    mesh.rim_arcs = ends
        .windows(2)
        .zip(0u32..)
        .map(|(w, i)| RimArc {
            arc: 100 + i,
            curve: i,
            reversed: false,
            rim: w[0]..w[1],
            kind: RimKind::Seam { region: 7 },
            sharers: 0..0,
        })
        .collect();
    for &[a, b] in darts {
        let (first, second) = (mesh.rim_arcs[a].rim.clone(), mesh.rim_arcs[b].rim.clone());
        assert_eq!(first.len(), second.len());
        for k in first.start..=first.end {
            let other = second.start + first.end - k;
            mesh.source[(other % count) as usize] = mesh.source[(k % count) as usize];
        }
        let id = mesh.rim_arcs[a].arc;
        for (lip, reversed) in [(a, false), (b, true)] {
            let lip = &mut mesh.rim_arcs[lip];
            lip.arc = id;
            lip.curve = 50;
            lip.reversed = reversed;
            lip.kind = RimKind::Dart;
        }
    }
    let flat = FlatPiece {
        uv: uv.to_vec(),
        ..FlatPiece::default()
    };
    (mesh, flat)
}

fn outline_of(mesh: &PieceMesh, flat: &FlatPiece) -> PatternPiece {
    let mut piece = PatternPiece::new();
    outline(mesh, flat, &mut OutlineWorkspace::new(), &mut piece);
    piece
}

/// A square of side `side` from the origin, `per_side` points to a side.
fn square(side: f64, per_side: u32) -> Vec<DVec2> {
    let corners = [
        DVec2::ZERO,
        DVec2::new(side, 0.0),
        DVec2::new(side, side),
        DVec2::new(0.0, side),
    ];
    (0..4)
        .flat_map(|c| {
            (0..per_side).map(move |k| {
                corners[c].lerp(corners[(c + 1) % 4], f64::from(k) / f64::from(per_side))
            })
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Frame
// ---------------------------------------------------------------------------

#[test]
fn the_outline_is_y_down_from_the_top_left_of_its_box() {
    // A right triangle, y up: the right angle at the bottom left.
    let uv = [
        DVec2::new(-10.0, -5.0),
        DVec2::new(30.0, -5.0),
        DVec2::new(-10.0, 15.0),
    ];
    let (mesh, flat) = rim_piece(&uv, &[0, 1, 2], &[]);
    let piece = outline_of(&mesh, &flat);
    check("triangle", &mesh, &flat, &piece);
    assert_eq!(
        piece.points,
        [
            DVec2::new(0.0, 20.0),
            DVec2::new(40.0, 20.0),
            DVec2::new(0.0, 0.0),
            DVec2::new(0.0, 20.0)
        ]
    );
    assert_eq!(piece.bbox, [DVec2::ZERO, DVec2::new(40.0, 20.0)]);
    assert_eq!(piece.size(), DVec2::new(40.0, 20.0));
    assert_eq!(piece.signed_area(), -400.0);
    assert_eq!(piece.contact, Contact::None);
    let lengths: Vec<f64> = piece.edges.iter().map(|e| e.len_mm).collect();
    assert_eq!(lengths, [40.0, 2000f64.sqrt(), 20.0]);
    let lines: Vec<_> = piece.edges.iter().map(|e| e.line.clone()).collect();
    assert_eq!(lines, [0..2, 1..3, 2..4]);
    assert_eq!(piece.edges[1].arc, 101);
    assert_eq!(piece.edges[1].curve, 1);
    assert_eq!(piece.edges[1].kind, RimKind::Seam { region: 7 });
    // The grain points to the top of the table.
    assert!(piece.grain[0].y > piece.grain[1].y);
}

// ---------------------------------------------------------------------------
// Simplification
// ---------------------------------------------------------------------------

#[test]
fn straight_sides_become_two_points_and_ends_of_stretches_stay() {
    let uv = square(100.0, 50);
    // Stretches: the four sides, the third divided in the middle of nowhere.
    let (mesh, flat) = rim_piece(&uv, &[0, 50, 100, 117, 150], &[]);
    let piece = outline_of(&mesh, &flat);
    let stats = check("square", &mesh, &flat, &piece);
    assert_eq!(piece.rim_at, [0, 50, 100, 117, 150, 200]);
    assert!(stats.moved_mm < 1e-9);
    for (edge, length) in piece.edges.iter().zip([100.0, 100.0, 34.0, 66.0, 100.0]) {
        assert!((edge.len_mm - length).abs() < 1e-9, "{}", edge.len_mm);
    }
    assert!((piece.signed_area() + 10_000.0).abs() < 1e-9);
    // The middle, with 50 mm of room all around.
    assert!(piece.label_at.distance(DVec2::splat(50.0)) < 1.0);
    assert!(piece.label_room_mm > 49.0);
}

#[test]
fn a_fine_circle_keeps_its_length_with_a_tenth_of_its_points() {
    let radius = 150.0;
    let count = 3000u32;
    let uv: Vec<DVec2> = (0..count)
        .map(|k| radius * DVec2::from_angle(TAU * f64::from(k) / f64::from(count)))
        .collect();
    let (mesh, flat) = rim_piece(&uv, &[0, 700, 1500], &[]);
    let piece = outline_of(&mesh, &flat);
    let stats = check("circle", &mesh, &flat, &piece);
    println!("circle: {stats:?}");
    assert!(stats.points < 300, "{}", stats.points);
    assert!(stats.points > 60, "{}", stats.points);
    // Where the length is what binds, the deviation is far below its bound.
    assert!(stats.moved_mm < 0.1, "{}", stats.moved_mm);
    assert!(piece.label_at.distance(DVec2::splat(radius)) < 0.02 * radius);
    assert!(piece.label_room_mm > 0.98 * radius);
}

#[test]
fn a_wavy_line_is_not_shortened_by_cutting_its_waves() {
    // A side with waves 0.15 mm tall every 4 mm: inside the 0.2 mm of the
    // deviation, each of them, but a straight chord would be 0.1 mm short
    // on 300 mm.
    let mut uv: Vec<DVec2> = (0..600)
        .map(|k| {
            let x = 0.5 * f64::from(k);
            DVec2::new(x, 0.15 * (TAU * x / 4.0).sin())
        })
        .collect();
    uv.extend([
        DVec2::new(300.0, 0.0),
        DVec2::new(300.0, 80.0),
        DVec2::new(0.0, 80.0),
    ]);
    let (mesh, flat) = rim_piece(&uv, &[0, 600, 601, 602], &[]);
    let wavy = mesh.arc_length_2d(0, &flat.uv);
    assert!(wavy - 300.0 > 0.1, "{wavy}");
    let piece = outline_of(&mesh, &flat);
    let stats = check("waves", &mesh, &flat, &piece);
    println!("waves: {stats:?}, {wavy} -> {}", piece.edges[0].len_mm);
    assert!(wavy - piece.edges[0].len_mm <= 0.04);
}

// ---------------------------------------------------------------------------
// Darts
// ---------------------------------------------------------------------------

/// A piece 100 × 100 with a dart from the middle of its top side down to
/// `(50, 40)`, each lip of `steps` edges. `open(t)`: how far each lip is
/// from the middle line at the fraction `t` of the way from the mouth to
/// the apex, mm (negative: on the wrong side). Stretches: bottom and right
/// sides, top right, first lip, second lip, top left and left side.
fn darted(steps: u32, open: impl Fn(f64) -> f64) -> (PieceMesh, FlatPiece) {
    let lip = |side: f64, k: u32| {
        let t = f64::from(k) / f64::from(steps);
        // A lip that is not straight, so that there is something to drop.
        let bow = 0.05 * (3.0 * PI * t).sin();
        DVec2::new(50.0 + side * open(t) + bow, 100.0 - 60.0 * t)
    };
    let mut uv = vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(100.0, 0.0),
        DVec2::new(100.0, 100.0),
    ];
    // Down the right lip to the apex, up the left one.
    uv.extend((0..steps).map(|k| lip(1.0, k)));
    uv.push(DVec2::new(50.0, 40.0));
    uv.extend((0..steps).rev().map(|k| lip(-1.0, k)));
    uv.push(DVec2::new(0.0, 100.0));
    rim_piece(&uv, &[0, 2, 3, 3 + steps, 3 + 2 * steps], &[[2, 3]])
}

#[test]
fn the_lips_of_an_open_dart_keep_the_same_points() {
    let (mesh, flat) = darted(40, |t| 8.0 * (1.0 - t));
    let piece = outline_of(&mesh, &flat);
    let stats = check("open dart", &mesh, &flat, &piece);
    assert_eq!(piece.contact, Contact::None);
    assert_eq!(piece.welds.len(), 0);
    // Something was dropped, on both lips alike (`check` compares them).
    assert!(piece.edges[2].line.len() < 20, "{:?}", piece.edges[2].line);
    assert_eq!(piece.edges[2].line.len(), piece.edges[3].line.len());
    assert_eq!(piece.edges[2].kind, RimKind::Dart);
    assert!(stats.lips_after_mm < 0.01);
    // The notch is not part of the piece: the label is beside it or below.
    assert!(!inside(&piece.points, DVec2::new(50.0, 10.0)));
}

#[test]
fn a_dart_closed_at_the_mouth_is_welded_there() {
    // The mouth crossed by a micron, as the flattening leaves it; an eye
    // 3 mm wide below.
    let (mesh, flat) = darted(30, |t| {
        if t == 0.0 {
            -0.0005
        } else {
            3.0 * (PI * t).sin()
        }
    });
    let piece = outline_of(&mesh, &flat);
    check("eye", &mesh, &flat, &piece);
    assert_eq!(piece.contact, Contact::Welded);
    assert_eq!(piece.welds.len(), 1);
    let [a, b] = piece.welds[0];
    // The start of the first lip and the end of the second: the mouth.
    assert_eq!(a, piece.edges[2].line.start);
    assert_eq!(b, piece.edges[3].line.end - 1);
    assert_eq!(piece.points[a as usize], DVec2::new(50.0, 0.0));
}

#[test]
fn a_dart_closed_all_along_is_two_lips_on_each_other() {
    let (mesh, flat) = darted(30, |t| 0.0004 * (7.0 * t).cos());
    let piece = outline_of(&mesh, &flat);
    check("closed dart", &mesh, &flat, &piece);
    assert_eq!(piece.contact, Contact::Welded);
    assert_eq!(piece.welds.len(), 30);
    assert!((piece.edges[2].len_mm - piece.edges[3].len_mm).abs() < 1e-9);
}

#[test]
fn a_dart_closed_for_a_stretch_touches_without_crossing() {
    // Open at the mouth, closed from a third to two thirds, open again.
    let shape = |t: f64| {
        if t < 0.3 {
            5.0 * (0.3 - t)
        } else if t < 0.7 {
            0.0003
        } else {
            4.0 * (PI * (t - 0.7) / 0.3).sin()
        }
    };
    let (mesh, flat) = darted(40, shape);
    let piece = outline_of(&mesh, &flat);
    check("pinched dart", &mesh, &flat, &piece);
    assert_eq!(piece.contact, Contact::Welded);
    assert!(piece.welds.len() >= 15, "{}", piece.welds.len());
}

#[test]
fn lips_on_the_wrong_side_of_each_other_cross() {
    // Welded at the mouth, then each lip 2 mm into the other: an eye that
    // is fabric twice.
    let (mesh, flat) = darted(30, |t| if t == 0.0 { 0.0 } else { -2.0 * (PI * t).sin() });
    let piece = outline_of(&mesh, &flat);
    assert_eq!(piece.contact, Contact::Crossing);
    // Closed for a stretch, and coming out of it on the other side.
    let (mesh, flat) = darted(40, |t| {
        if t < 0.3 {
            5.0 * (0.3 - t)
        } else if t < 0.7 {
            0.0003
        } else {
            -4.0 * (PI * (t - 0.7) / 0.3).sin()
        }
    });
    let piece = outline_of(&mesh, &flat);
    assert_eq!(piece.contact, Contact::Crossing);
    check("crossed dart", &mesh, &flat, &piece);
}

#[test]
fn an_outline_that_crosses_itself_says_so() {
    let uv = [
        DVec2::new(0.0, 0.0),
        DVec2::new(100.0, 0.0),
        DVec2::new(100.0, 100.0),
        DVec2::new(40.0, 100.0),
        DVec2::new(40.0, -20.0),
        DVec2::new(0.0, -20.0),
    ];
    let (mesh, flat) = rim_piece(&uv, &[0, 3], &[]);
    let piece = outline_of(&mesh, &flat);
    assert_eq!(piece.contact, Contact::Crossing);
    assert_eq!(piece.points.len(), 7);
    // A side that only touches another is not a simple polygon either.
    let uv = [
        DVec2::new(0.0, 0.0),
        DVec2::new(100.0, 0.0),
        DVec2::new(100.0, 100.0),
        DVec2::new(40.0, 100.0),
        DVec2::new(40.0, 0.0),
        DVec2::new(0.0, 50.0),
    ];
    let (mesh, flat) = rim_piece(&uv, &[0, 3], &[]);
    assert_eq!(outline_of(&mesh, &flat).contact, Contact::Crossing);
}

/// A piece some 200 × 100 whose bottom side sags by 0.15 mm in the middle, and,
/// with `notch`, a thin notch from the top side down to 0.05 mm below the
/// straight line between the ends of the bottom side: above the sagging
/// side, below its chord.
fn sagging(notch: bool) -> (PieceMesh, FlatPiece) {
    let mut uv: Vec<DVec2> = (0..40)
        .map(|k| {
            let x = 5.0 * f64::from(k);
            DVec2::new(x, -0.15 * (PI * x / 200.0).sin())
        })
        .collect();
    uv.extend([DVec2::new(200.0, 0.0), DVec2::new(200.0, 100.0)]);
    if notch {
        uv.extend([
            DVec2::new(101.0, 100.0),
            DVec2::new(100.0, -0.05),
            DVec2::new(99.0, 100.0),
        ]);
    }
    // A corner lower than the side, so that the side is not what touches
    // the box of the piece (a point that does is always kept).
    uv.extend([DVec2::new(-10.0, 100.0), DVec2::new(-10.0, -10.0)]);
    rim_piece(&uv, &[0, 40], &[])
}

#[test]
fn a_simplification_that_would_touch_gives_the_points_back() {
    // Alone, the sagging side becomes its chord.
    let (mesh, flat) = sagging(false);
    let piece = outline_of(&mesh, &flat);
    check("sagging", &mesh, &flat, &piece);
    assert_eq!(piece.edges[0].line, 0..2);
    // With the notch the chord would cut its tip off: the rim is simple,
    // and so is the outline, with every point of the side.
    let (mesh, flat) = sagging(true);
    let piece = outline_of(&mesh, &flat);
    check("sagging, notched", &mesh, &flat, &piece);
    assert_eq!(piece.contact, Contact::None);
    assert_eq!(piece.edges[0].line, 0..41);
}

// ---------------------------------------------------------------------------
// Label and grain
// ---------------------------------------------------------------------------

#[test]
fn the_label_goes_where_there_is_most_room() {
    // An L: 100 × 100 without its top right 60 × 60. The largest circle
    // touches the two outer sides and the inner corner: radius 40√2/(1+√2).
    let uv = [
        DVec2::new(0.0, 0.0),
        DVec2::new(100.0, 0.0),
        DVec2::new(100.0, 40.0),
        DVec2::new(40.0, 40.0),
        DVec2::new(40.0, 100.0),
        DVec2::new(0.0, 100.0),
    ];
    let (mesh, flat) = rim_piece(&uv, &[0], &[]);
    let piece = outline_of(&mesh, &flat);
    check("L", &mesh, &flat, &piece);
    let best = 40.0 * 2f64.sqrt() / (1.0 + 2f64.sqrt());
    assert!(piece.label_room_mm > 0.97 * best, "{}", piece.label_room_mm);
    assert!(piece.label_room_mm <= best + 1e-9);
    // In the corner of the L, which on the table is at the bottom left.
    assert!(piece.label_at.distance(DVec2::new(best, 100.0 - best)) < 3.0);
    // The grain: a vertical chord of the left arm, 10 mm short at each end.
    let [tail, head] = piece.grain;
    assert!(tail.x < 40.0);
    assert!((tail.y - 90.0).abs() < 1e-9 && (head.y - 10.0).abs() < 1e-9);
}

// ---------------------------------------------------------------------------
// Bad input
// ---------------------------------------------------------------------------

#[test]
fn bad_input_gives_an_empty_outline() {
    let uv = square(10.0, 3);
    let (mesh, flat) = rim_piece(&uv, &[0, 6], &[]);
    let mut ws = OutlineWorkspace::new();
    let mut piece = PatternPiece::new();
    outline(&mesh, &flat, &mut ws, &mut piece);
    assert!(!piece.is_empty());

    // No flattening; a flattening of something else; a point that is not
    // a number.
    let cases = [
        FlatPiece::default(),
        FlatPiece {
            uv: uv[..5].to_vec(),
            ..FlatPiece::default()
        },
        FlatPiece {
            uv: uv
                .iter()
                .map(|p| if p.x > 5.0 { DVec2::NAN } else { *p })
                .collect(),
            ..FlatPiece::default()
        },
    ];
    for bad in &cases {
        outline(&mesh, bad, &mut ws, &mut piece);
        assert!(piece.is_empty());
        assert_eq!(piece, PatternPiece::new());
    }
    // A mesh with no rim, with stretches that do not cover the rim, or
    // that are not in order.
    let mut broken = mesh.clone();
    broken.rim.clear();
    outline(&broken, &flat, &mut ws, &mut piece);
    assert!(piece.is_empty());
    // Lists of stretches, one of which has a single stretch.
    #[allow(clippy::single_range_in_vec_init)]
    let wrong: [&[std::ops::Range<u32>]; 4] = [&[0..6], &[0..6, 7..12], &[0..6, 6..6, 6..12], &[]];
    for arcs in wrong {
        let mut broken = mesh.clone();
        let template = mesh.rim_arcs[0].clone();
        broken.rim_arcs = arcs
            .iter()
            .map(|rim| RimArc {
                rim: rim.clone(),
                ..template.clone()
            })
            .collect();
        outline(&broken, &flat, &mut ws, &mut piece);
        assert!(piece.is_empty());
    }
    // And after all that, the piece again, the same.
    outline(&mesh, &flat, &mut ws, &mut piece);
    assert_eq!(piece, outline_of(&mesh, &flat));
}

#[test]
fn a_piece_with_no_area_does_not_panic() {
    // Every point on a line; every point the same.
    let line: Vec<DVec2> = (0..12).map(|k| DVec2::new(f64::from(k % 7), 0.0)).collect();
    let (mesh, flat) = rim_piece(&line, &[0, 5], &[]);
    let piece = outline_of(&mesh, &flat);
    assert_eq!(piece.contact, Contact::Crossing);
    assert!(piece.label_at.is_finite() && piece.grain[0].is_finite());
    let point = vec![DVec2::splat(3.0); 9];
    let (mesh, flat) = rim_piece(&point, &[0, 5], &[]);
    let piece = outline_of(&mesh, &flat);
    assert_eq!(piece.contact, Contact::Crossing);
    assert_eq!(piece.bbox, [DVec2::ZERO; 2]);
    assert!(piece.label_at.is_finite() && piece.grain[1].is_finite());
    // A dart whose lips are not the same points: two stretches like any.
    let (mut mesh, flat) = darted(10, |t| 5.0 * (1.0 - t));
    mesh.source = (0..u32::try_from(mesh.rim.len()).unwrap()).collect();
    let piece = outline_of(&mesh, &flat);
    assert_eq!(piece.contact, Contact::None);
    // Free stretches of an open surface.
    let (mut mesh, flat) = rim_piece(&square(50.0, 10), &[0, 20], &[]);
    for arc in &mut mesh.rim_arcs {
        arc.kind = RimKind::Free;
        arc.arc = NO_ARC;
        arc.curve = NO_CURVE;
    }
    let piece = outline_of(&mesh, &flat);
    check("free", &mesh, &flat, &piece);
    assert_eq!(piece.edges[0].kind, RimKind::Free);
}

// ---------------------------------------------------------------------------
// Real flattenings
// ---------------------------------------------------------------------------

#[test]
fn flattened_pieces_have_true_outlines() {
    let mut job = FlattenJob::new();
    let mut ws = OutlineWorkspace::new();
    let mut piece = PatternPiece::new();
    // A piece of plane with four sides.
    let sample = plane(3, 12, 9);
    let low = sample.pos.iter().fold(DVec3::INFINITY, |m, p| m.min(*p));
    let high = sample
        .pos
        .iter()
        .fold(DVec3::NEG_INFINITY, |m, p| m.max(*p));
    let corners: Vec<DVec3> = sample
        .pos
        .iter()
        .copied()
        .filter(|p| (p.x == low.x || p.x == high.x) && (p.y == low.y || p.y == high.y))
        .collect();
    let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    assert!(job.advance(u32::MAX));
    outline(&mesh, job.flat(), &mut ws, &mut piece);
    let stats = check("plane", &mesh, job.flat(), &piece);
    println!("plane: {stats:?}, {} arcs", mesh.rim_arcs.len());
    assert_eq!(piece.contact, Contact::None);

    // Half a sphere with a dart: it opens. And the preview of its
    // flattening, before any step, has an outline too.
    let sample = dome(12, 48, 8, 200.0);
    let mouth: Vec<DVec3> = sample
        .pos
        .iter()
        .copied()
        .filter(|p| p.z.abs() < 1e-9 && p.y.abs() < 1e-9 && p.x > 0.0)
        .collect();
    let apex = sample.pos[sample
        .mesh()
        .rim
        .iter()
        .copied()
        .find(|&v| {
            let p = sample.pos[v as usize];
            p.z > 1.0
                && sample
                    .mesh()
                    .rim
                    .iter()
                    .filter(|&&w| sample.pos[w as usize] == p)
                    .count()
                    == 1
        })
        .expect("the apex of the dart") as usize];
    let mut corners = mouth;
    corners.push(apex);
    let mesh = with_arcs(sample.mesh(), &sample.pos, &corners);
    let lips = mesh
        .rim_arcs
        .iter()
        .filter(|a| a.kind == RimKind::Dart)
        .count();
    assert_eq!(lips, 2, "{:?}", mesh.rim_arcs);
    assert_eq!(job.start(&mesh, &sample.pos, None), Ok(()));
    outline(&mesh, job.flat(), &mut ws, &mut piece);
    assert!(!piece.is_empty());
    assert!(job.advance(u32::MAX));
    outline(&mesh, job.flat(), &mut ws, &mut piece);
    let stats = check("dome", &mesh, job.flat(), &piece);
    println!("dome: {stats:?}, {:?}", piece.contact);
    assert_eq!(piece.contact, Contact::None);
    assert!(stats.points < stats.rim);
}

// ---------------------------------------------------------------------------
// The table
// ---------------------------------------------------------------------------

/// An outline that is only a box.
fn boxed(size: DVec2) -> PatternPiece {
    let mut piece = PatternPiece::new();
    piece.points = vec![
        DVec2::ZERO,
        DVec2::new(0.0, size.y),
        size,
        DVec2::new(size.x, 0.0),
        DVec2::ZERO,
    ];
    piece.bbox = [DVec2::ZERO, size];
    piece
}

fn boxes_on_table(pieces: &[PatternPiece], gap: f64) -> (Vec<[DVec2; 2]>, DVec2) {
    let refs: Vec<&PatternPiece> = pieces.iter().collect();
    let mut at = vec![DVec2::splat(-1.0); 3];
    let size = table(&refs, gap, &mut at);
    assert_eq!(at.len(), pieces.len());
    let boxes = pieces
        .iter()
        .zip(&at)
        .map(|(piece, at)| [*at + piece.bbox[0], *at + piece.bbox[1]])
        .collect();
    (boxes, size)
}

#[test]
fn the_table_is_a_grid_in_the_order_given() {
    assert_eq!(TABLE_ROW_MIN, 4);
    let columns: Vec<usize> = [0, 1, 4, 8, 9, 12, 13, 20, 50]
        .into_iter()
        .map(table_columns)
        .collect();
    assert_eq!(columns, [4, 4, 4, 4, 5, 5, 6, 7, 10]);

    let sizes = [
        (200.0, 300.0),
        (150.0, 400.0),
        (250.0, 100.0),
        (50.0, 50.0),
        (80.0, 90.0),
    ];
    let pieces: Vec<PatternPiece> = sizes
        .iter()
        .map(|&(x, y)| boxed(DVec2::new(x, y)))
        .collect();
    let (boxes, size) = boxes_on_table(&pieces, 15.0);
    let corners: Vec<DVec2> = boxes.iter().map(|b| b[0]).collect();
    assert_eq!(
        corners,
        [
            DVec2::new(0.0, 0.0),
            DVec2::new(215.0, 0.0),
            DVec2::new(380.0, 0.0),
            DVec2::new(645.0, 0.0),
            DVec2::new(0.0, 415.0),
        ]
    );
    assert_eq!(size, DVec2::new(695.0, 505.0));

    // The origin of the frame of a piece need not be the corner of its
    // box (a hem let down, M2-T23): the box is what is laid out.
    let mut moved = pieces.clone();
    moved[1].bbox = [DVec2::new(-5.0, 20.0), DVec2::new(145.0, 420.0)];
    let (again, again_size) = boxes_on_table(&moved, 15.0);
    assert_eq!((again, again_size), (boxes, size));

    // Nothing on the table; a piece that has no outline yet takes no room.
    assert_eq!(boxes_on_table(&[], 15.0), (vec![], DVec2::ZERO));
    let with_empty = [
        boxed(DVec2::new(10.0, 20.0)),
        PatternPiece::new(),
        boxed(DVec2::new(30.0, 5.0)),
    ];
    let (boxes, size) = boxes_on_table(&with_empty, 15.0);
    assert_eq!(boxes[2][0], DVec2::new(25.0, 0.0));
    assert_eq!(size, DVec2::new(55.0, 20.0));
    // A gap that makes no sense is no gap.
    for gap in [f64::NAN, -3.0] {
        let (boxes, _) = boxes_on_table(&with_empty, gap);
        assert_eq!(boxes[2][0], DVec2::new(10.0, 0.0));
    }
}

fn sizes() -> impl Strategy<Value = Vec<(f64, f64)>> {
    prop::collection::vec((1.0..900.0f64, 1.0..1500.0f64), 0..40)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// No two pieces overlap, each is at least the gap from every other,
    /// all are on the table, and a piece that grows moves the others by no
    /// more than it grew: nothing jumps.
    #[test]
    fn pieces_on_the_table_keep_apart_and_do_not_jump(
        sizes in sizes(),
        gap in 0.0..40.0f64,
        which in 0usize..40,
        grow in (0.0..30.0f64, 0.0..30.0f64),
    ) {
        let mut pieces: Vec<PatternPiece> =
            sizes.iter().map(|&(x, y)| boxed(DVec2::new(x, y))).collect();
        let (boxes, size) = boxes_on_table(&pieces, gap);
        for (i, a) in boxes.iter().enumerate() {
            prop_assert!(a[0].min_element() >= 0.0 && a[1].cmple(size).all());
            for b in &boxes[i + 1..] {
                let apart = (b[0] - a[1]).max(a[0] - b[1]).max_element();
                prop_assert!(apart >= gap - 1e-9, "{apart}");
            }
        }
        // Row after row, left to right.
        let columns = table_columns(pieces.len());
        for (i, w) in boxes.windows(2).enumerate() {
            if (i + 1) % columns == 0 {
                prop_assert!(w[1][0].y > w[0][0].y && w[1][0].x == 0.0);
            } else {
                prop_assert!(w[1][0].x > w[0][0].x && w[1][0].y == w[0][0].y);
            }
        }
        if !pieces.is_empty() {
            let which = which % pieces.len();
            let grow = DVec2::new(grow.0, grow.1);
            pieces[which] = boxed(pieces[which].size() + grow);
            let (after, _) = boxes_on_table(&pieces, gap);
            for (i, (a, b)) in boxes.iter().zip(&after).enumerate() {
                let moved = b[0] - a[0];
                prop_assert!(moved.cmpge(DVec2::ZERO).all());
                prop_assert!(moved.x <= grow.x + 1e-9 && moved.y <= grow.y + 1e-9);
                // Only the columns to its right and the rows below.
                if i % columns <= which % columns {
                    prop_assert_eq!(moved.x, 0.0);
                }
                if i / columns <= which / columns {
                    prop_assert_eq!(moved.y, 0.0);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Properties of the outline
// ---------------------------------------------------------------------------

/// A blob around the origin: a circle whose radius changes with the angle,
/// with a little noise on every point, as the rim of a flattening has.
fn blob() -> impl Strategy<Value = (Vec<DVec2>, Vec<u32>)> {
    (
        12u32..500,
        40.0..400.0f64,
        prop::collection::vec((0.0..0.12f64, 0.0..TAU), 1..5),
        any::<u64>(),
        0.0..0.05f64,
        prop::collection::vec(0.0..1.0f64, 0..6),
    )
        .prop_map(|(count, radius, waves, seed, noise, cuts)| {
            let mut rng = flatten_common::Rng(seed | 1);
            let uv: Vec<DVec2> = (0..count)
                .map(|k| {
                    let angle = TAU * f64::from(k) / f64::from(count);
                    let mut r = 1.0;
                    for (n, (amplitude, phase)) in waves.iter().enumerate() {
                        r += amplitude * ((n + 1) as f64 * angle + phase).sin();
                    }
                    radius * r * DVec2::from_angle(angle) + noise * rng.range(-1.0, 1.0)
                })
                .collect();
            let mut starts: Vec<u32> = cuts
                .iter()
                .map(|c| ((c * f64::from(count)) as u32).min(count - 1))
                .collect();
            starts.push(0);
            starts.sort_unstable();
            starts.dedup();
            (uv, starts)
        })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// Everything `check` checks, on any blob; the same bytes from a
    /// workspace that has seen another piece; a simple rim gives a simple
    /// outline.
    #[test]
    fn any_blob_has_a_true_outline((uv, starts) in blob(), (other, other_starts) in blob()) {
        let (mesh, flat) = rim_piece(&uv, &starts, &[]);
        let piece = outline_of(&mesh, &flat);
        check("blob", &mesh, &flat, &piece);
        let rim = outline_common::rim_on_table(&mesh, &flat);
        let mut closed = rim.clone();
        closed.push(rim[0]);
        if outline_common::meetings(&closed).is_empty() {
            prop_assert_eq!(piece.contact, Contact::None);
        }
        prop_assert!(distance_to_outline(&piece.points, piece.label_at) > 0.0);

        let (other_mesh, other_flat) = rim_piece(&other, &other_starts, &[]);
        let mut ws = OutlineWorkspace::new();
        let mut again = PatternPiece::new();
        outline(&other_mesh, &other_flat, &mut ws, &mut again);
        outline(&mesh, &flat, &mut ws, &mut again);
        prop_assert_eq!(again, piece);
    }

    /// A dart of any opening, closed wherever: never worse than welded, the
    /// lips always alike.
    #[test]
    fn any_dart_that_does_not_cross_is_at_most_welded(
        steps in 2u32..40,
        width in 0.0..12.0f64,
        closed in prop::collection::vec(any::<bool>(), 60),
        jitter in 0.0..0.0002f64,
    ) {
        let shape = |t: f64| {
            let k = (t * f64::from(steps)).round() as usize;
            if closed[k] { jitter * (k as f64).sin().abs() } else { 0.05 + width * (1.0 - t) }
        };
        let (mesh, flat) = darted(steps, shape);
        let piece = outline_of(&mesh, &flat);
        check("dart", &mesh, &flat, &piece);
        prop_assert_ne!(piece.contact, Contact::Crossing);
        prop_assert_eq!(piece.contact == Contact::Welded, !piece.welds.is_empty());
    }
}
