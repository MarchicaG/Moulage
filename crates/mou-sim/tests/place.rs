//! The initial pose of a piece (M4-T04, D60, D61): pieces made by hand on a plane and on a
//! cylinder, where the answer is known.

#[allow(dead_code)]
mod place_common;

use glam::{DVec2, DVec3, Vec3};
use mou_pattern::hem::{HemWorkspace, drop_hem_folded};
use mou_pattern::outline::PatternPiece;
use mou_pattern::piece::RimKind;
use mou_sim::cpu::Collider;
use mou_sim::cross::{CrossWork, crossings};
use mou_sim::mesh::SimMesh;
use mou_sim::place::{
    HANG_CLEAR_MM, MIDDLE_KEEP, OFFSET_MM, Parted, PlaceError, PlaceInput, PlaceStats,
    PlaceWorkspace, Placed, part_piece, place_piece, place_piece_on,
};
use place_common::{Panel, Slit, Surface, hem_with_a_dart, meshed, moved, panel};
use proptest::prelude::*;

/// The left side of a panel without a slit, among its stretches.
const LEFT: usize = 3;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// The metric `(1, 0, 1)`, to the bit.
fn is_identity(metric: &[f32; 3]) -> bool {
    metric.map(f32::to_bits) == [1.0_f32, 0.0, 1.0].map(f32::to_bits)
}

fn placed(input: &PlaceInput<'_>) -> (Placed, PlaceStats) {
    let mut out = Placed::new();
    let stats = place_piece(input, &mut PlaceWorkspace::new(), &mut out).expect("a pose");
    (out, stats)
}

fn start(out: &Placed, vertex: usize) -> DVec3 {
    glam::Vec3::from(out.positions[vertex]).as_dvec3()
}

/// The panel with its hem `drop` mm further down: the sides go straight on.
fn lengthened(panel: &Panel, drop: f64) -> PatternPiece {
    let hem = panel.size.y;
    moved(&panel.base, |p| {
        if p.y > hem - 1e-6 {
            v(p.x, p.y + drop)
        } else {
            p
        }
    })
}

/// Every vertex of the traced half is where `to` takes its place at rest, on the surface of
/// the panel and the offset outside it, to within `tol` mm.
fn check_places(
    panel: &Panel,
    mesh: &SimMesh,
    out: &Placed,
    to: impl Fn(DVec2) -> DVec2,
    tol: f64,
    what: &str,
) {
    for vertex in 0..mesh.mirrored_from as usize {
        let (on, normal) = panel.surface.at(panel.flat_of(to(mesh.rest[vertex])));
        let want = on + normal * OFFSET_MM;
        let off = start(out, vertex).distance(want);
        assert!(
            off <= tol,
            "{what}: vertex {vertex} starts {off} mm from its place"
        );
    }
}

#[test]
fn a_piece_as_it_was_on_the_body_starts_with_the_identity() {
    for (surface, tol) in [(Surface::Plane, 1e-4), (Surface::Cylinder(150.0), 0.2)] {
        let panel = panel(v(300.0, 200.0), (30, 20), surface, None, 0.3);
        let mesh = meshed(&panel.base, None);
        let (out, stats) = placed(&panel.input(&mesh, &panel.base));
        assert!(stats.identity, "{stats:?}");
        assert_eq!((stats.steps, stats.plane_steps, stats.outside), (0, 0, 0));
        assert_eq!(out.positions.len(), mesh.rest.len());
        assert_eq!(out.metric0.len(), mesh.triangles.len());
        assert!(out.metric0.iter().all(is_identity));
        // The cylinder is in chords of 10 to 13 mm: their sagitta is 0.08 to 0.14 mm.
        check_places(&panel, &mesh, &out, |p| p, tol, "as it was");
    }
}

#[test]
fn a_lengthened_hem_starts_squashed_evenly() {
    // 200 mm on the body, 600 on the table: a third along the warp, all over.
    let panel = panel(v(300.0, 200.0), (30, 20), Surface::Plane, None, 0.3);
    let outline = lengthened(&panel, 400.0);
    let mesh = meshed(&outline, None);
    let (out, stats) = placed(&panel.input(&mesh, &outline));
    assert!(!stats.identity);
    assert_eq!(
        (stats.flipped, stats.outside, stats.darts),
        (0, 0, 0),
        "{stats:?}"
    );
    for (t, g) in out.metric0.iter().enumerate() {
        let off = (f64::from(g[0]) - 1.0)
            .abs()
            .max(f64::from(g[1]).abs())
            .max((f64::from(g[2]) - 1.0 / 9.0).abs());
        assert!(off < 1e-5, "triangle {t} starts with {g:?}");
    }
    assert!((stats.side_min - 1.0 / 3.0).abs() < 1e-5, "{stats:?}");
    assert!((stats.area_min - 1.0 / 3.0).abs() < 1e-5, "{stats:?}");
    check_places(
        &panel,
        &mesh,
        &out,
        |p| v(p.x, p.y / 3.0),
        1e-4,
        "lengthened",
    );

    // On a cylinder, to the sagitta of its chords.
    let round = place_common::panel(
        v(300.0, 200.0),
        (30, 20),
        Surface::Cylinder(150.0),
        None,
        0.0,
    );
    let (out, stats) = placed(&round.input(&mesh, &outline));
    assert_eq!((stats.flipped, stats.outside), (0, 0));
    check_places(
        &round,
        &mesh,
        &out,
        |p| v(p.x, p.y / 3.0),
        0.1,
        "lengthened on a cylinder",
    );
    assert!((stats.side_min - 1.0 / 3.0).abs() < 1e-3, "{stats:?}");
}

#[test]
fn a_dart_is_sewn_before_the_piece_is_carried_back() {
    // A waist dart 120 mm deep, 12 mm wide at the mouth, on a panel lengthened to three
    // times its length: held to its line, the lips would stand still while the piece is
    // squashed around them.
    let slit = Slit {
        column: 15,
        rows: 12,
        half_mouth: 6.0,
    };
    let panel = panel(v(300.0, 200.0), (30, 20), Surface::Plane, Some(slit), 0.0);
    let outline = lengthened(&panel, 400.0);
    let mesh = meshed(&outline, None);
    let (out, stats) = placed(&panel.input(&mesh, &outline));
    assert_eq!(stats.darts, 1, "{stats:?}");
    assert_eq!(
        (stats.flipped, stats.outside, stats.plane_flipped),
        (0, 0, 0),
        "{stats:?}"
    );
    // Squashed to a third, a little more or less beside the dart.
    assert!(stats.side_min > 0.27 && stats.side_max < 1.2, "{stats:?}");
    // The two lips start on each other, vertex by vertex, and on the line of the dart: the
    // lips of 120 mm are 40 long where they start.
    let (right, left) = (mesh.edge(3), mesh.edge(4));
    assert_eq!(right.len(), left.len());
    let mut lowest = f64::INFINITY;
    for (&a, &b) in right.iter().zip(left.iter().rev()) {
        let (p, q) = (start(&out, a as usize), start(&out, b as usize));
        assert!(
            p.distance(q) < 1e-9,
            "the lips start {} mm apart",
            p.distance(q)
        );
        assert!((p.x - 150.0).abs() < 2.0, "the dart starts at {p:?}");
        lowest = lowest.min(p.y);
    }
    assert!(
        (lowest - (200.0 - 40.0)).abs() < 4.0,
        "the apex starts at {lowest}"
    );

    // Not lengthened, the same piece is where it was: the lips on their line of the body.
    let mesh = meshed(&panel.base, None);
    let (out, stats) = placed(&panel.input(&mesh, &panel.base));
    assert!(stats.identity && stats.darts == 0);
    for (&a, &b) in mesh.edge(3).iter().zip(mesh.edge(4).iter().rev()) {
        let (p, q) = (start(&out, a as usize), start(&out, b as usize));
        assert!(
            p.distance(q) < 1e-6 && (p.x - 150.0).abs() < 1e-6,
            "{p:?} {q:?}"
        );
    }
}

#[test]
fn a_round_piece_goes_round_the_circle() {
    // Two stretches that run into each other at both ends: no corner, no polygon. The
    // final piece is the disc twice as large.
    let round = place_common::disc(120.0, 12, 96);
    assert_eq!(round.base.edges.len(), 2);
    let centre = DVec2::splat(120.0);
    let outline = moved(&round.base, |p| centre + (p - centre) * 2.0);
    let mesh = meshed(&outline, None);
    let (out, stats) = placed(&round.input(&mesh, &outline));
    assert!(!stats.identity);
    assert_eq!((stats.flipped, stats.outside), (0, 0), "{stats:?}");
    // Half the size, all over: the two maps are the same map at two sizes.
    for (t, g) in out.metric0.iter().enumerate() {
        assert!(
            (g[0] - 0.25).abs() < 0.03 && g[1].abs() < 0.03 && (g[2] - 0.25).abs() < 0.03,
            "triangle {t} starts with {g:?}"
        );
    }
    check_places(
        &round,
        &mesh,
        &out,
        |p| centre + (p - centre) * 0.5,
        1.0,
        "round",
    );
}

#[test]
fn a_piece_on_the_fold_starts_on_both_sides_of_the_body() {
    // The left side of the panel is on the middle plane of the body, x = 0.
    let panel = panel(v(150.0, 200.0), (15, 20), Surface::Plane, None, 0.2);
    for drop in [0.0, 400.0] {
        let outline = lengthened(&panel, drop);
        let mesh = meshed(&outline, Some(LEFT));
        assert!(mesh.is_unfolded());
        let (out, stats) = placed(&panel.input(&mesh, &outline));
        assert_eq!(stats.identity, drop == 0.0);
        assert!(stats.fold_off_mm < 1e-9, "{stats:?}");
        assert_eq!(out.positions.len(), mesh.rest.len());
        assert_eq!(out.metric0.len(), mesh.triangles.len());
        for vertex in 0..mesh.rest.len() {
            let image = mesh.mirror[vertex] as usize;
            let (p, q) = (out.positions[vertex], out.positions[image]);
            assert_eq!(q, [-p[0], p[1], p[2]], "vertex {vertex} and its image");
            assert_eq!(image == vertex, p[0] == 0.0, "vertex {vertex} on the fold");
        }
        let half = mesh.first_half as usize;
        for t in 0..half {
            let (g, image) = (out.metric0[t], out.metric0[half + t]);
            assert_eq!(image, [g[0], -g[1], g[2]], "triangle {t} and its image");
            assert!(
                drop > 0.0 || (is_identity(&g) && is_identity(&image)),
                "triangle {t}"
            );
        }
        // The traced half is on the side of the body it was traced on.
        assert!((0..mesh.mirrored_from as usize).all(|vertex| out.positions[vertex][0] >= 0.0));
    }
}

#[test]
fn the_mirrored_copy_starts_on_the_other_side() {
    let panel = panel(
        v(300.0, 200.0),
        (30, 20),
        Surface::Cylinder(150.0),
        None,
        0.0,
    );
    let outline = lengthened(&panel, 150.0);
    let mesh = meshed(&outline, None);
    let (out, _) = placed(&panel.input(&mesh, &outline));
    let mut copy = Placed::new();
    out.write_mirrored(&mut copy);
    for (c, p) in copy.positions.iter().zip(&out.positions) {
        assert_eq!(*c, [-p[0], p[1], p[2]]);
    }
    for (c, g) in copy.metric0.iter().zip(&out.metric0) {
        assert_eq!(*c, [g[0], -g[1], g[2]]);
    }
    let mut back = Placed::new();
    copy.write_mirrored(&mut back);
    assert_eq!(back, out);
}

/// The inside of a thigh: the panel of [`panel`] on the plane turned to face the middle of
/// the body. The point `(u, v)` of the flattening is `near + slope · u` mm from the plane
/// `x = 0`, on the side `side` (±1), and the normal points at the middle, leaning by
/// `lean` radians to the front.
fn thigh(cells: (usize, usize), side: f64, near: f64, slope: f64, lean: f64) -> Panel {
    let mut inner = panel(v(300.0, 200.0), cells, Surface::Plane, None, 0.0);
    let (sin, cos) = lean.sin_cos();
    for (at, normal) in inner.positions.iter_mut().zip(&mut inner.normals) {
        let (u, up) = (at.x, at.y);
        *at = DVec3::new(side * (near + slope * u), up, u);
        *normal = DVec3::new(-side * cos, 0.0, sin);
    }
    inner
}

/// Where the surface of [`thigh`] is under the vertex `vertex` of the mesh of its base.
fn thigh_x(inner: &Panel, mesh: &SimMesh, vertex: usize, near: f64, slope: f64) -> f64 {
    near + slope * inner.flat_of(mesh.rest[vertex]).x
}

/// The pairs of triangles that cross between a pose and its mirrored copy.
fn crossed_with_the_copy(mesh: &SimMesh, out: &Placed) -> u32 {
    let mut copy = Placed::new();
    out.write_mirrored(&mut copy);
    let count = u32::try_from(out.positions.len()).expect("a small piece");
    let positions: Vec<[f32; 4]> = out
        .positions
        .iter()
        .chain(&copy.positions)
        .map(|p| [p[0], p[1], p[2], 0.0])
        .collect();
    let indices: Vec<u32> = mesh
        .triangles
        .iter()
        .flatten()
        .copied()
        .chain(mesh.triangles.iter().flatten().map(|&i| i + count))
        .collect();
    crossings(&positions, &indices, &[], &mut CrossWork::new()).pairs
}

/// The reference trousers at size 48 under the crotch: the surface of each leg 1.5 mm from
/// the middle of the body, the normal at the other leg. With the whole offset each leg
/// would start 0.5 mm into the other; it starts half way to the middle instead.
#[test]
fn a_leg_does_not_start_across_the_middle_of_the_body() {
    for side in [1.0, -1.0] {
        let inner = thigh((30, 20), side, 1.5, 0.0, 0.0);
        let mesh = meshed(&inner.base, None);
        let (out, stats) = placed(&inner.input(&mesh, &inner.base));
        assert!(stats.identity, "{stats:?}");
        assert_eq!(stats.middle_held as usize, mesh.rest.len(), "{stats:?}");
        for vertex in 0..mesh.rest.len() {
            let x = start(&out, vertex).x;
            assert!(
                (x - side * 1.5 * MIDDLE_KEEP).abs() < 1e-6,
                "vertex {vertex} starts at x = {x}"
            );
        }
        assert_eq!(crossed_with_the_copy(&mesh, &out), 0);
    }
}

/// The rule of the middle changes no byte of a vertex it does not hold: one far from the
/// middle, one whose normal points away from it, one on it.
#[test]
fn the_middle_of_the_body_holds_only_what_would_cross_it() {
    // Far: 5 mm from the middle the whole offset leaves 3, more than the half kept.
    // Away: the outside of a leg, however near the middle its surface is.
    for (near, turned, what) in [(5.0, 0.0, "far"), (0.3, std::f64::consts::PI, "away")] {
        let inner = thigh((12, 8), 1.0, near, 0.0, turned);
        let mesh = meshed(&inner.base, None);
        let (out, stats) = placed(&inner.input(&mesh, &inner.base));
        assert_eq!(stats.middle_held, 0, "{what}: {stats:?}");
        let (_, cos) = turned.sin_cos();
        for vertex in 0..mesh.rest.len() {
            let (x, want) = (start(&out, vertex).x, near - cos * OFFSET_MM);
            assert!(
                (x - want).abs() < 1e-5,
                "{what}: vertex {vertex} starts at x = {x}, not {want}"
            );
        }
    }
    // On it: a panel across the front of the body, the normal straight out.
    let front = panel(v(300.0, 200.0), (12, 8), Surface::Plane, None, 0.0);
    let mesh = meshed(&front.base, None);
    let (out, stats) = placed(&front.input(&mesh, &front.base));
    assert_eq!(stats.middle_held, 0, "{stats:?}");
    check_places(&front, &mesh, &out, |p| p, 1e-4, "across the front");
}

/// Where the fold of [`folded_in`] is, mm from the middle of the body.
const FOLD_X: f64 = 200.0;

/// A fold of the surface tighter than the offset: the panel on the plane bent along the
/// column `u = at` into a V that is `open` radians wide, seen from inside it. Each wall has
/// its normal, the fold their bisector.
fn folded_in(cells: (usize, usize), at: f64, open: f64, shake: f64) -> Panel {
    let mut fold = panel(v(300.0, 200.0), cells, Surface::Plane, None, shake);
    let (sin, cos) = (open / 2.0).sin_cos();
    for (place, normal) in fold.positions.iter_mut().zip(&mut fold.normals) {
        let (along, up) = (place.x - at, place.y);
        // The fold is the line x = FOLD_X, z = 0, far from the middle of the body; the
        // walls go up from it, either side of +z.
        let side = if along < 0.0 { -1.0 } else { 1.0 };
        *place = DVec3::new(FOLD_X + along * sin, up, along.abs() * cos);
        *normal = if along.abs() < 1e-9 {
            DVec3::Z
        } else {
            DVec3::new(-side * cos, 0.0, sin)
        };
    }
    fold
}

/// The pairs of triangles of a pose that cross.
fn crossed_in(mesh: &SimMesh, out: &Placed) -> u32 {
    let positions: Vec<[f32; 4]> = out
        .positions
        .iter()
        .map(|p| [p[0], p[1], p[2], 0.0])
        .collect();
    let indices: Vec<u32> = mesh.triangles.iter().flatten().copied().collect();
    crossings(&positions, &indices, &[], &mut CrossWork::new()).pairs
}

/// The pose of a piece, then taken out of itself, from one workspace.
fn placed_and_parted(input: &PlaceInput<'_>, ws: &mut PlaceWorkspace) -> (Placed, Parted) {
    let mut out = Placed::new();
    place_piece(input, ws, &mut out).expect("a pose");
    let parted = part_piece(input, None, ws, &mut out);
    (out, parted)
}

/// The groin of the reference trousers from size 50 up: the two walls of a fold 12° wide,
/// each set off by 2 mm along its normal, start through each other. The piece is taken
/// out of itself, and only where it crossed.
#[test]
fn a_piece_in_a_tight_fold_does_not_start_across_itself() {
    let fold = folded_in((30, 20), 143.0, 0.2, 0.3);
    let mesh = meshed(&fold.base, None);
    let input = fold.input(&mesh, &fold.base);
    let (whole, _) = placed(&input);
    assert!(crossed_in(&mesh, &whole) > 0, "the fold is not tight");
    let mut ws = PlaceWorkspace::new();
    let (out, parted) = placed_and_parted(&input, &mut ws);
    assert_eq!(parted.before, crossed_in(&mesh, &whole));
    assert_eq!(parted.left, 0, "{parted:?}");
    assert!(parted.moved > 0, "{parted:?}");
    assert_eq!(crossed_in(&mesh, &out), 0);
    assert_eq!(out.metric0, whole.metric0);
    // Only vertices of triangles that crossed moved, and towards their surface.
    let moved = (0..mesh.rest.len())
        .filter(|&v| out.positions[v].map(f32::to_bits) != whole.positions[v].map(f32::to_bits))
        .count();
    assert_eq!(moved, parted.moved as usize);
    // Far from the fold nothing moved: the whole offset from its wall. (Along the wall a
    // vertex of the border is where its share of the line on the body is, D60.)
    let (sin, cos) = 0.1_f64.sin_cos();
    let mut far = 0;
    for vertex in 0..mesh.rest.len() {
        let along = fold.flat_of(mesh.rest[vertex]).x - 143.0;
        if along.abs() < 60.0 {
            continue;
        }
        let normal = DVec3::new(-along.signum() * cos, 0.0, sin);
        let off = (start(&out, vertex) - DVec3::X * FOLD_X).dot(normal);
        assert!(
            (off - OFFSET_MM).abs() < 1e-3,
            "vertex {vertex} starts {off} mm from its wall"
        );
        assert_eq!(out.positions[vertex], whole.positions[vertex]);
        far += 1;
    }
    assert!(far > mesh.rest.len() / 3);
    // The same bytes again, from a workspace that placed and parted another piece.
    let plain = panel(v(120.0, 90.0), (6, 5), Surface::Plane, None, 0.0);
    let small = meshed(&plain.base, None);
    placed_and_parted(&plain.input(&small, &plain.base), &mut ws);
    assert_eq!(placed_and_parted(&input, &mut ws), (out.clone(), parted));
    // A pose that is not the one just placed is left alone: parted twice, and after
    // another piece.
    let mut again = out.clone();
    assert_eq!(
        part_piece(&input, None, &mut ws, &mut again),
        Parted::default()
    );
    let mut other = whole.clone();
    place_piece(&plain.input(&small, &plain.base), &mut ws, &mut again).expect("a pose");
    assert_eq!(
        part_piece(&input, None, &mut ws, &mut other),
        Parted::default()
    );
    assert_eq!(other, whole);
}

/// A wide fold, and a piece that does not cross itself: counted once, nothing moved.
#[test]
fn a_piece_that_does_not_cross_itself_is_set_off_whole() {
    for (surface, open) in [
        (None, 2.0),
        (None, 3.0),
        (Some(Surface::Cylinder(150.0)), 0.0),
    ] {
        let fold = match surface {
            Some(surface) => panel(v(300.0, 200.0), (30, 20), surface, None, 0.3),
            None => folded_in((30, 20), 143.0, open, 0.3),
        };
        let mesh = meshed(&fold.base, None);
        let input = fold.input(&mesh, &fold.base);
        let (whole, _) = placed(&input);
        let (out, parted) = placed_and_parted(&input, &mut PlaceWorkspace::new());
        // Counted, and nothing met: the garment may count between its pieces only.
        let clear = Parted {
            clear: true,
            ..Parted::default()
        };
        assert_eq!(parted, clear);
        assert_eq!(out, whole);
    }
}

#[test]
fn what_does_not_belong_together_is_refused() {
    let panel = panel(v(300.0, 200.0), (30, 20), Surface::Plane, None, 0.0);
    let outline = lengthened(&panel, 100.0);
    let mesh = meshed(&outline, None);
    let good = panel.input(&mesh, &outline);
    let mut ws = PlaceWorkspace::new();
    let mut out = Placed::new();
    let mut refused = |input: &PlaceInput<'_>, why: PlaceError, what: &str| {
        assert_eq!(place_piece(input, &mut ws, &mut out), Err(why), "{what}");
        assert!(out.positions.is_empty() && out.metric0.is_empty(), "{what}");
    };
    refused(
        &PlaceInput {
            positions: &panel.positions[1..],
            ..good
        },
        PlaceError::Mismatch,
        "a position missing",
    );
    refused(
        &PlaceInput {
            normals: &panel.normals[1..],
            ..good
        },
        PlaceError::Mismatch,
        "a normal missing",
    );
    let other = place_common::panel(v(300.0, 200.0), (10, 10), Surface::Plane, None, 0.0);
    refused(
        &PlaceInput {
            flat: &other.flat,
            ..good
        },
        PlaceError::Mismatch,
        "the flattening of another piece",
    );
    let mut fewer = outline.clone();
    fewer.edges.pop();
    refused(
        &PlaceInput {
            outline: &fewer,
            ..good
        },
        PlaceError::Mismatch,
        "a stretch missing",
    );
    let mut broken = panel.normals.clone();
    broken[7] = DVec3::NAN;
    refused(
        &PlaceInput {
            normals: &broken,
            ..good
        },
        PlaceError::NotFinite,
        "a normal that is no number",
    );
    broken[7] = DVec3::ZERO;
    let all_none: Vec<DVec3> = vec![DVec3::ZERO; broken.len()];
    refused(
        &PlaceInput {
            normals: &all_none,
            ..good
        },
        PlaceError::NotFinite,
        "normals with no length",
    );

    // A piece as it was is read through its flattening: one that is not that of the
    // outline (here stretched by a hundredth) is refused.
    let mesh = meshed(&panel.base, None);
    let same = panel.input(&mesh, &panel.base);
    let mut stretched = mou_pattern::flatten::FlatPiece {
        uv: panel.flat.uv.iter().map(|&q| q * 1.01).collect(),
        ..Default::default()
    };
    refused(
        &PlaceInput {
            flat: &stretched,
            ..same
        },
        PlaceError::Frame,
        "a flattening stretched",
    );
    // Moved and turned, it is the same flattening.
    let turn = DVec2::from_angle(0.7);
    stretched.uv = panel
        .flat
        .uv
        .iter()
        .map(|&q| turn.rotate(q) + v(31.0, -8.0))
        .collect();
    let (moved, stats) = placed(&PlaceInput {
        flat: &stretched,
        ..same
    });
    let (still, _) = placed(&same);
    assert!(stats.identity);
    for (a, b) in moved.positions.iter().zip(&still.positions) {
        let off = glam::Vec3::from(*a).distance(glam::Vec3::from(*b));
        assert!(off < 1e-3, "{off}");
    }
}

#[test]
fn the_same_bytes_whatever_the_buffers_held() {
    let slit = Slit {
        column: 12,
        rows: 10,
        half_mouth: 4.0,
    };
    let panels = [
        panel(
            v(300.0, 200.0),
            (30, 20),
            Surface::Cylinder(150.0),
            None,
            0.3,
        ),
        panel(v(260.0, 180.0), (26, 18), Surface::Plane, Some(slit), 0.0),
    ];
    let outlines = [
        panels[0].base.clone(),
        lengthened(&panels[0], 250.0),
        lengthened(&panels[1], 300.0),
    ];
    let of = [0, 0, 1];
    let meshes: Vec<SimMesh> = outlines.iter().map(|o| meshed(o, None)).collect();
    let inputs: Vec<PlaceInput<'_>> = (0..3)
        .map(|k| panels[of[k]].input(&meshes[k], &outlines[k]))
        .collect();
    let fresh: Vec<(Placed, PlaceStats)> = inputs.iter().map(placed).collect();
    let mut ws = PlaceWorkspace::new();
    let mut out = Placed::new();
    for round in 0..3 {
        for k in [2, 0, 1, 1, 2, 0] {
            let stats = place_piece(&inputs[k], &mut ws, &mut out).expect("a pose");
            assert_eq!(stats, fresh[k].1, "piece {k}, round {round}");
            assert!(out == fresh[k].0, "piece {k}, round {round}");
        }
    }
}

// ---------------------------------------------------------------------------
// Lengthened hems hung from the body (M4-T20a, D80)
// ---------------------------------------------------------------------------

/// A body to hang a hem on: an upright cylinder about the vertical through the origin, and
/// under the panel, if `bulge` is given, a ball that sticks out of it (hips under a waist):
/// its centre and its radius. The exact signed distance of the union, from outside.
struct Trunk {
    radius: f32,
    bulge: Option<(Vec3, f32)>,
}

impl Collider for Trunk {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let level = Vec3::new(p.x, 0.0, p.z);
        let far = level.length();
        let mut nearest = (far - self.radius, level.normalize_or(Vec3::X));
        if let Some((centre, radius)) = self.bulge {
            let from = p - centre;
            if from.length() - radius < nearest.0 {
                nearest = (from.length() - radius, from.normalize_or(Vec3::Y));
            }
        }
        nearest
    }
}

/// A skin that says "inside" wherever it is asked, and one that does not answer.
struct Everywhere(f32);

impl Collider for Everywhere {
    fn sample(&self, _: Vec3) -> (f32, Vec3) {
        (self.0, Vec3::Y)
    }
}

/// The panel with its hem (stretch 0) lengthened by `drop` mm as `mou_pattern` does it: the
/// sides prolonged by a point that has the rim vertex of their end.
fn dropped(panel: &Panel, drop: f64, fold: Option<usize>) -> PatternPiece {
    let mut outline = panel.base.clone();
    let edges = outline.edges.len();
    let free: Vec<bool> = (0..edges).map(|e| e == 0).collect();
    let folds: Vec<bool> = (0..edges).map(|e| Some(e) == fold).collect();
    let done = drop_hem_folded(
        &mut outline,
        &free,
        &folds,
        panel.piece.rim_arcs[0].curve,
        drop,
        &mut HemWorkspace::new(),
    )
    .expect("a hem that goes down");
    assert!(!done.is_none(), "the hem went down");
    outline
}

fn placed_on(input: &PlaceInput<'_>, skin: &dyn Collider) -> (Placed, PlaceStats) {
    let mut out = Placed::new();
    let stats = place_piece_on(input, skin, &mut PlaceWorkspace::new(), &mut out).expect("a pose");
    (out, stats)
}

#[test]
fn a_lengthened_hem_hangs_from_the_body() {
    // A panel round a quarter of a trunk, its hem at y = 0, lengthened by 300 mm. The body
    // goes on under it as it is: the paper hangs straight down, already laid out.
    let radius = 150.0;
    let panel = panel(
        v(240.0, 180.0),
        (24, 18),
        Surface::Cylinder(radius),
        None,
        0.2,
    );
    let outline = dropped(&panel, 300.0, None);
    let mesh = meshed(&outline, None);
    let input = panel.input(&mesh, &outline);
    let trunk = Trunk {
        radius: 150.0,
        bulge: None,
    };
    let (out, stats) = placed_on(&input, &trunk);
    assert_eq!(
        (stats.hems, stats.blocked, stats.flipped, stats.outside),
        (1, 0, 0, 0),
        "{stats:?}"
    );
    assert!(!stats.identity);
    // No triangle starts squashed: without the skin the 480 mm start on 180.
    assert!(
        stats.area_min > 0.95 && stats.side_min > 0.95 && stats.side_max < 1.05,
        "{stats:?}"
    );
    let (_, squashed) = placed(&input);
    assert_eq!(squashed.hems, 0);
    assert!(squashed.area_min < 0.4, "{squashed:?}");

    let mut lowest = f64::MAX;
    for vertex in 0..mesh.rest.len() {
        let at = start(&out, vertex);
        lowest = lowest.min(at.y);
        // On the body the offset outside it; under it, the clearance of a hung hem more.
        let off = at.x.hypot(at.z) - radius;
        // (The triangles of the piece are chords of the trunk, up to 0.15 mm inside it.)
        let most = OFFSET_MM + HANG_CLEAR_MM + 0.05;
        assert!(
            off > OFFSET_MM - 0.2 && off < most,
            "vertex {vertex} starts {off} mm from the trunk"
        );
        // Where it is on the paper is how far down it starts: the warp hangs upright.
        let down = 180.0 - mesh.rest[vertex].y;
        assert!(
            (at.y - down).abs() < 1.5,
            "vertex {vertex}: {} mm up the paper, {} mm up the body",
            down,
            at.y
        );
    }
    assert!((lowest + 300.0).abs() < 1.0, "the hem starts at {lowest}");
    // A piece that is not lengthened is not touched by the skin it stands clear of.
    let plain = meshed(&panel.base, None);
    let base = panel.input(&plain, &panel.base);
    assert_eq!(placed_on(&base, &trunk), placed(&base));
}

#[test]
fn a_hem_that_a_dart_divides_hangs_in_two_parts_that_meet() {
    // A waist dart that opens on the hem, 90 mm deep and 12 wide at the mouth, let down by
    // 250 mm on a trunk that goes on as it is, and on one with hips under it.
    let slit = Slit {
        column: 11,
        rows: 9,
        half_mouth: 6.0,
    };
    let panel = hem_with_a_dart(v(240.0, 180.0), (24, 18), 150.0, slit);
    let mut outline = panel.base.clone();
    let free = [2, 5].map(|hem| panel.base.edges[hem].kind == RimKind::Free);
    assert_eq!(free, [true; 2]);
    let free: Vec<bool> = (0..outline.edges.len())
        .map(|e| [2, 5].contains(&e))
        .collect();
    let ws = &mut HemWorkspace::new();
    drop_hem_folded(&mut outline, &free, &[], 2, 250.0, ws).expect("a hem that goes down");
    let mesh = meshed(&outline, None);
    let input = panel.input(&mesh, &outline);
    let hips = (Vec3::new(0.0, -150.0, 0.0), 190.0);
    for bulge in [None, Some(hips)] {
        let trunk = Trunk {
            radius: 150.0,
            bulge,
        };
        let (out, stats) = placed_on(&input, &trunk);
        assert_eq!(
            (stats.hems, stats.darts, stats.flipped, stats.outside),
            (2, 1, 0, 0),
            "{stats:?}"
        );
        // Laid out, not squashed: without the skin the 430 mm start on 180.
        assert!(stats.area_min > 0.8, "{stats:?}");
        assert!(placed(&input).1.area_min < 0.5);
        // The two lips start on each other, from the apex to the new hem.
        let (one, other) = (mesh.edge(3), mesh.edge(4));
        assert_eq!(one.len(), other.len());
        let mut lowest = f64::MAX;
        for (&a, &b) in one.iter().zip(other.iter().rev()) {
            let (p, q) = (start(&out, a as usize), start(&out, b as usize));
            assert!(p.distance(q) < 1e-6, "the lips start apart: {p:?} {q:?}");
            lowest = lowest.min(p.y);
        }
        assert!(lowest < -180.0, "the dart goes down to {lowest}");
        assert!(bulge.is_some() || (lowest + 250.0).abs() < 1.0);
    }
}

#[test]
fn a_hung_hem_goes_round_what_sticks_out_and_hangs_from_it() {
    // Under the hem line the body widens: a ball of 190 mm about a point 150 mm down, 40 mm
    // out of the trunk at its widest. Hung straight down the hem would start inside it.
    let panel = panel(
        v(240.0, 180.0),
        (24, 18),
        Surface::Cylinder(150.0),
        None,
        0.2,
    );
    let outline = dropped(&panel, 400.0, None);
    let mesh = meshed(&outline, None);
    let input = panel.input(&mesh, &outline);
    let hips = Trunk {
        radius: 150.0,
        bulge: Some((Vec3::new(0.0, -150.0, 0.0), 190.0)),
    };
    let (out, stats) = placed_on(&input, &hips);
    assert_eq!(
        (stats.hems, stats.blocked, stats.flipped, stats.outside),
        (1, 0, 0, 0),
        "{stats:?}"
    );
    let mut lowest = f64::MAX;
    for vertex in 0..mesh.rest.len() {
        let at = start(&out, vertex);
        lowest = lowest.min(at.y);
        let (far, _) = hips.sample(at.as_vec3());
        assert!(
            f64::from(far) > HANG_CLEAR_MM - 0.05,
            "vertex {vertex} starts {far} mm from the skin"
        );
        // Under the widest of the ball the cloth does not come back in: it hangs from it.
        if at.y < -150.0 {
            let off = at.x.hypot(at.z);
            assert!(off > 190.0, "vertex {vertex} hangs {off} mm from the axis");
        }
    }
    // The way round is longer than the way down: the hem starts higher than 400 mm down.
    assert!(
        lowest > -399.0 && lowest < -370.0,
        "the hem starts at {lowest}"
    );
    // Not squashed: the paper is as long as the way round, and wider only where the ball
    // is (a quarter of a turn at 192 mm against 152).
    assert!(stats.side_min > 0.7 && stats.area_min > 0.7, "{stats:?}");
    assert!(stats.side_max < 1.4, "{stats:?}");
}

#[test]
fn a_hung_hem_on_the_fold_stays_on_the_middle_of_the_body() {
    // The left side of the panel is on the plane x = 0: on the cylinder, where u is 0.
    let panel = panel(
        v(200.0, 160.0),
        (20, 16),
        Surface::Cylinder(140.0),
        None,
        0.0,
    );
    let outline = dropped(&panel, 250.0, Some(LEFT));
    let mesh = meshed(&outline, Some(LEFT));
    assert!(mesh.is_unfolded());
    let hips = Trunk {
        radius: 140.0,
        bulge: Some((Vec3::new(0.0, -120.0, 0.0), 170.0)),
    };
    let (out, stats) = placed_on(&panel.input(&mesh, &outline), &hips);
    assert_eq!((stats.hems, stats.flipped, stats.outside), (1, 0, 0));
    assert!(stats.fold_off_mm < 1e-6, "{stats:?}");
    let mut on_fold_below = 0;
    for vertex in 0..mesh.rest.len() {
        let image = mesh.mirror[vertex] as usize;
        let (p, q) = (out.positions[vertex], out.positions[image]);
        assert_eq!(q, [-p[0], p[1], p[2]], "vertex {vertex} and its image");
        assert_eq!(image == vertex, p[0] == 0.0, "vertex {vertex} on the fold");
        on_fold_below += usize::from(image == vertex && p[1] < -10.0);
        assert!(hips.sample(Vec3::from(p)).0 > 0.0, "vertex {vertex}");
    }
    assert!(on_fold_below > 5, "the fold goes on down the hung hem");
    assert!((0..mesh.mirrored_from as usize).all(|vertex| out.positions[vertex][0] >= 0.0));
}

#[test]
fn a_hem_that_cannot_hang_starts_as_without_a_skin_or_straight_down() {
    let panel = panel(
        v(240.0, 180.0),
        (24, 18),
        Surface::Cylinder(150.0),
        None,
        0.0,
    );
    let outline = dropped(&panel, 300.0, None);
    let mesh = meshed(&outline, None);
    let input = panel.input(&mesh, &outline);
    let far = Everywhere(1000.0);
    // No level direction to lean out along (a hem on top of a table): the piece is placed
    // as without a skin.
    let upright = vec![DVec3::Y; panel.normals.len()];
    let table = PlaceInput {
        normals: &upright,
        ..input
    };
    let (out, stats) = placed_on(&table, &far);
    assert_eq!(stats.hems, 0);
    assert_eq!((out, stats), placed(&table));
    // A skin that says "inside" everywhere, and one that says nothing: every step is
    // blocked and goes straight down. Counted, finite, not turned over.
    for skin in [Everywhere(-5.0), Everywhere(f32::NAN)] {
        let (out, stats) = placed_on(&input, &skin);
        assert_eq!((stats.hems, stats.flipped, stats.outside), (1, 0, 0));
        assert!(stats.blocked > 0, "{stats:?}");
        assert!(out.positions.iter().flatten().all(|x| x.is_finite()));
        assert!(out.metric0.iter().flatten().all(|x| x.is_finite()));
    }
    // A skin far from everything: straight down, nothing blocked.
    let (out, stats) = placed_on(&input, &far);
    assert_eq!((stats.hems, stats.blocked), (1, 0));
    let lowest = (0..mesh.rest.len())
        .map(|vertex| start(&out, vertex).y)
        .fold(f64::MAX, f64::min);
    assert!((lowest + 300.0).abs() < 0.5, "the hem starts at {lowest}");
    // An outline moved by hand has no prolonged stretch: nothing says its hem went down.
    let by_hand = lengthened(&panel, 300.0);
    let mesh = meshed(&by_hand, None);
    let input = panel.input(&mesh, &by_hand);
    assert_eq!(placed_on(&input, &far), placed(&input));
}

#[test]
fn a_hung_hem_is_the_same_bytes_whatever_the_buffers_held() {
    let hips = Trunk {
        radius: 150.0,
        bulge: Some((Vec3::new(0.0, -150.0, 0.0), 190.0)),
    };
    let a = panel(
        v(240.0, 180.0),
        (24, 18),
        Surface::Cylinder(150.0),
        None,
        0.2,
    );
    let b = panel(v(150.0, 90.0), (10, 6), Surface::Cylinder(150.0), None, 0.0);
    let outlines = [dropped(&a, 400.0, None), dropped(&b, 120.0, Some(LEFT))];
    let meshes = [meshed(&outlines[0], None), meshed(&outlines[1], Some(LEFT))];
    let inputs = [
        a.input(&meshes[0], &outlines[0]),
        b.input(&meshes[1], &outlines[1]),
    ];
    let fresh: Vec<(Placed, PlaceStats)> = inputs.iter().map(|i| placed_on(i, &hips)).collect();
    let mut ws = PlaceWorkspace::new();
    let mut out = Placed::new();
    for _ in 0..2 {
        for k in [1, 0, 0, 1] {
            let stats = place_piece_on(&inputs[k], &hips, &mut ws, &mut out).expect("a pose");
            assert_eq!(stats, fresh[k].1, "piece {k}");
            assert!(out == fresh[k].0, "piece {k}");
            // And between two of them, one without a skin.
            place_piece(&inputs[1 - k], &mut ws, &mut out).expect("a pose");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// A hem lengthened on a trunk with or without hips under it: hung, no triangle turned
    /// over, no vertex outside its piece, none under the skin, nothing that is not a
    /// number, and no triangle squashed as it would be without the skin.
    #[test]
    fn a_hung_hem_starts_outside_the_skin_and_not_turned_over(
        width in 90.0..380.0_f64,
        height in 45.0..220.0_f64,
        cells in (5..26_usize, 3..16_usize),
        drop in 20.0..700.0_f64,
        trunk in 110.0..260.0_f32,
        hips in prop_oneof![Just(None), (20.0..260.0_f32, 5.0..70.0_f32).prop_map(Some)],
        fold in any::<bool>(),
        shake in 0.0..0.3_f64,
    ) {
        // Less than half a turn: the piece is one side of the body.
        let radius = f64::from(trunk);
        let width = width.min(radius * 2.6);
        let panel = panel(v(width, height), cells, Surface::Cylinder(radius), None, shake);
        let fold = fold.then_some(LEFT);
        let outline = dropped(&panel, drop, fold);
        let mesh = meshed(&outline, fold);
        let skin = Trunk {
            radius: trunk,
            // A ball `down` mm under the hem line that sticks `out` mm out of the trunk.
            bulge: hips.map(|(down, out)| {
                let reach = trunk + out;
                (Vec3::new(0.0, -down - reach * 0.5, 0.0), reach)
            }),
        };
        let input = panel.input(&mesh, &outline);
        let (out, stats) = placed_on(&input, &skin);
        prop_assert_eq!((stats.hems, stats.flipped, stats.outside), (1, 0, 0), "{:?}", stats);
        prop_assert!(out.positions.iter().flatten().all(|x| x.is_finite()));
        prop_assert!(out.metric0.iter().flatten().all(|x| x.is_finite()));
        for (vertex, at) in out.positions.iter().enumerate() {
            let far = skin.sample(Vec3::from(*at)).0;
            prop_assert!(far > 0.0, "vertex {} starts {} mm under the skin", vertex, -far);
        }
        let (_, squashed) = placed(&input);
        prop_assert!(
            stats.area_min > squashed.area_min.min(0.5),
            "hung ×{}, squashed ×{}", stats.area_min, squashed.area_min
        );
        prop_assert_eq!(placed_on(&input, &skin), (out, stats));
    }

    /// The inside of a leg, as near the middle of the body as one likes and leaning as it
    /// likes: no vertex starts across the middle nor nearer to it than the share kept of
    /// where its surface is, none farther from its surface than the offset, one that is
    /// not held has the whole offset, and the piece does not cross its mirrored copy.
    #[test]
    fn a_leg_and_its_mirror_image_start_apart(
        near in 0.001..6.0_f64,
        slope in 0.0..0.05_f64,
        lean in -1.4..1.4_f64,
        cells in (4..20_usize, 4..14_usize),
        side in prop_oneof![Just(1.0), Just(-1.0_f64)],
    ) {
        let inner = thigh(cells, side, near, slope, lean);
        let mesh = meshed(&inner.base, None);
        let (out, stats) = placed(&inner.input(&mesh, &inner.base));
        let towards = lean.cos();
        let mut held = 0;
        for vertex in 0..mesh.rest.len() {
            let on = thigh_x(&inner, &mesh, vertex, near, slope);
            let x = side * start(&out, vertex).x;
            let whole = on - towards * OFFSET_MM;
            prop_assert!(x > 0.0, "vertex {} starts across the middle, at {}", vertex, x);
            prop_assert!(
                x >= MIDDLE_KEEP * on - 1e-5,
                "vertex {} starts at {} for a surface at {}", vertex, x, on
            );
            prop_assert!(x >= whole - 1e-5 && x <= on + 1e-5, "vertex {} at {}", vertex, x);
            if whole >= MIDDLE_KEEP * on + 1e-5 {
                prop_assert!((x - whole).abs() < 1e-5, "vertex {} at {}, not {}", vertex, x, whole);
            } else if whole < MIDDLE_KEEP * on - 1e-5 {
                held += 1;
            }
        }
        prop_assert!(stats.middle_held >= held, "{:?} for {} held", stats, held);
        prop_assert_eq!(crossed_with_the_copy(&mesh, &out), 0);
    }

    /// A panel whose final outline is the base stretched along weft and warp: every
    /// triangle starts with the metric of that stretch undone, every vertex where the
    /// stretch undone takes it, whatever the triangles of the piece on the body.
    #[test]
    fn a_stretched_panel_starts_as_it_was(
        width in 80.0..400.0_f64,
        height in 60.0..300.0_f64,
        cells in (4..24_usize, 4..24_usize),
        along in prop_oneof![Just(1.0), 0.6..2.5_f64],
        down in 1.02..5.0_f64,
        shake in 0.0..0.35_f64,
    ) {
        let panel = panel(v(width, height), cells, Surface::Plane, None, shake);
        let outline = moved(&panel.base, |p| v(p.x * along, p.y * down));
        let mesh = meshed(&outline, None);
        let (out, stats) = placed(&panel.input(&mesh, &outline));
        prop_assert!(!stats.identity);
        prop_assert_eq!((stats.flipped, stats.outside), (0, 0));
        let want = [1.0 / (along * along), 0.0, 1.0 / (down * down)];
        for (t, g) in out.metric0.iter().enumerate() {
            for k in 0..3 {
                prop_assert!(
                    (f64::from(g[k]) - want[k]).abs() < 1e-4,
                    "triangle {} starts with {:?}, not {:?}", t, g, want
                );
            }
        }
        for vertex in 0..mesh.rest.len() {
            let rest = mesh.rest[vertex];
            let (on, normal) = panel.surface.at(panel.flat_of(v(rest.x / along, rest.y / down)));
            let off = start(&out, vertex).distance(on + normal * OFFSET_MM);
            prop_assert!(off < 1e-3, "vertex {} starts {} mm from its place", vertex, off);
        }
    }
}
