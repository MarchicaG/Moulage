//! The least-squares conformal map of a piece (M2-T14, D35).
//!
//! - Shapes with a known answer. A piece of plane comes back as it is, up to
//!   a rigid motion and never mirrored. A cylinder and a cone made of flat
//!   strips between their rulings (a prism, a pyramid) can be unrolled
//!   without stretching, and the unrolling is conformal, so it is what the
//!   map must find: every edge keeps its length.
//! - Slivers as those of a real piece (points 10⁻⁴ and 10⁻⁷ from a vertex),
//!   triangles without area, triangles in one point: a finite map, nothing
//!   turned over where the input has an orientation to keep.
//! - A hemisphere, with and without a dart: it cannot be flattened, and the
//!   distortion the conformal map leaves is measured and pinned. It is what
//!   ARAP starts from (T15).
//! - Properties on random pieces: finite; isometric and not turned over on
//!   developable ones; the same map wherever the piece is in space; the
//!   same bytes for the same input, whatever the workspace did before.
//! - Bad input is an error, never a panic.

// Exact comparisons are the point of the determinism tests.
#![allow(clippy::float_cmp, clippy::cast_precision_loss)]

mod flatten_common;

use std::f64::consts::TAU;

use flatten_common::{
    Measure, Rng, Sample, bumpy, cone, developable, dome, measure, motion, plane, polar, tube,
    tube_patch, with_slivers,
};
use glam::{DVec2, DVec3};
use mou_pattern::flatten::{FlattenError, FlattenWorkspace, lscm};
use proptest::prelude::*;

/// Largest relative change of the length of an edge on a developable
/// piece. The plan asks for 10⁻⁶; what is measured is some 10⁻¹³.
const ISOMETRY_REL: f64 = 1e-9;

/// Largest distance between the map of a plane piece and the piece itself
/// moved rigidly, mm.
const PLANE_MM: f64 = 1e-9;

/// Largest distance between the maps of a piece in two places, over the
/// size of the map: the rounding of the positions, some 10⁻¹³ of them,
/// through a system that is as sensitive as the piece is long and narrow
/// (a strip 20 mm wide and 700 long, held at its two ends, gave 2 × 10⁻⁸).
const MOVED_REL: f64 = 1e-6;

/// The same with triangles thinner than `MIN_SHAPE` in the piece.
const MOVED_THIN_REL: f64 = 1e-4;

/// The same with slivers like those of a real piece in it (entries of 10⁵
/// in the matrix: see `MIN_SHAPE`).
const PLANE_SLIVER_MM: f64 = 1e-7;

/// The same with triangles thinner than `MIN_SHAPE` in the piece: entries
/// of 10⁶ in the matrix cost that much in rounding (see `MIN_SHAPE`).
const PLANE_THIN_MM: f64 = 1e-5;

/// Flattens `sample` with a new workspace.
fn flatten(sample: &Sample) -> Result<Vec<DVec2>, FlattenError> {
    let mut ws = FlattenWorkspace::new();
    let mut uv = Vec::new();
    lscm(&sample.mesh(), &sample.pos, &mut ws, &mut uv)?;
    Ok(uv)
}

/// Flattens and measures, checking what holds for every map: one point per
/// vertex, all finite, the area of the piece.
fn flat(sample: &Sample) -> (Vec<DVec2>, Measure) {
    let uv = flatten(sample).expect("a map");
    assert_eq!(uv.len(), sample.pos.len());
    assert!(uv.iter().all(|p| p.is_finite()));
    let m = measure(&sample.tris, &sample.pos, &uv);
    assert!(
        (m.area_2d - m.area_3d).abs() <= 1e-12 * m.area_3d,
        "area {} of {}",
        m.area_2d,
        m.area_3d
    );
    (uv, m)
}

fn bits(uv: &[DVec2]) -> Vec<[u64; 2]> {
    uv.iter().map(|p| [p.x.to_bits(), p.y.to_bits()]).collect()
}

/// Largest distance between `uv` and the plane points `flat` moved rigidly
/// (never mirrored) so that the two pins match, mm.
fn off_the_plane(uv: &[DVec2], flat: &[DVec2], pins: [u32; 2]) -> f64 {
    let [a, b] = pins.map(|v| flat[v as usize]);
    let x = (b - a).normalize();
    let y = x.perp();
    uv.iter()
        .zip(flat)
        .map(|(got, p)| got.distance(DVec2::new((*p - a).dot(x), (*p - a).dot(y))))
        .fold(0.0, f64::max)
}

#[test]
fn a_piece_of_plane_comes_back_as_it_is() {
    let sample = plane(7, 14, 9);
    let flat_points: Vec<DVec2> = sample.pos.iter().map(|p| p.truncate()).collect();
    let moved = sample.moved(DVec3::new(0.4, -1.3, 2.2), DVec3::new(120.0, -40.0, 900.0));
    let mesh = moved.mesh();
    let mut ws = FlattenWorkspace::new();
    let mut uv = Vec::new();
    assert_eq!(lscm(&mesh, &moved.pos, &mut ws, &mut uv), Ok(()));
    let stats = *ws.lscm_stats();
    let m = measure(&moved.tris, &moved.pos, &uv);
    println!("plane: {m:?}\n{stats:?}");
    // The pins: at the origin and on the positive x axis, as far apart as
    // in space.
    let [a, b] = stats.pins;
    assert_eq!(uv[a as usize], DVec2::ZERO);
    assert_eq!(uv[b as usize].y, 0.0);
    let apart = moved.pos[a as usize].distance(moved.pos[b as usize]);
    assert!((uv[b as usize].x - apart).abs() < PLANE_MM);
    assert!((stats.scale - 1.0).abs() < 1e-12);
    assert_eq!((stats.thin, stats.collapsed), (0, 0));
    // The piece itself, not its mirror image.
    let off = off_the_plane(&uv, &flat_points, stats.pins);
    assert!(off < PLANE_MM, "{off} mm off");
    assert_eq!(m.flipped, 0);
    assert!(m.edge_rel < ISOMETRY_REL);

    // Seen from the other side it is the mirror image.
    let back = sample.turned_over();
    let uv = flatten(&back).expect("a map");
    let mirrored: Vec<DVec2> = flat_points.iter().map(|p| DVec2::new(p.x, -p.y)).collect();
    let mut ws = FlattenWorkspace::new();
    let mut again = Vec::new();
    assert_eq!(lscm(&back.mesh(), &back.pos, &mut ws, &mut again), Ok(()));
    let off = off_the_plane(&uv, &mirrored, ws.lscm_stats().pins);
    assert!(off < PLANE_MM, "{off} mm off the mirror image");
    assert_eq!(measure(&back.tris, &back.pos, &uv).flipped, 0);
}

#[test]
fn a_tube_and_a_cone_unroll_without_stretching() {
    let shapes = [
        ("tube", tube(11, 12, 40, 80.0)),
        ("tube patch", tube_patch(12, 20, 12, 60.0, 0.11)),
        ("narrow cone", cone(13, 10, 36, 0.3, 40.0)),
        ("wide cone", cone(14, 10, 36, 1.2, 25.0)),
    ];
    for (name, sample) in shapes {
        let sample = sample.moved(DVec3::new(-0.7, 0.2, 1.9), DVec3::new(5.0, 300.0, -70.0));
        let (_, m) = flat(&sample);
        println!("{name}: {} triangles, {m:?}", sample.tris.len());
        assert_eq!(m.flipped, 0, "{name}");
        assert!(m.edge_rel < ISOMETRY_REL, "{name}: {}", m.edge_rel);
        assert!(
            (m.sigma[0] - 1.0).abs() < ISOMETRY_REL && (m.sigma[1] - 1.0).abs() < ISOMETRY_REL,
            "{name}: {:?}",
            m.sigma
        );
    }
    // The tube unrolled is as wide as the prism is around and as tall as
    // the tube.
    let even = polar(6, 24, false, 7, |r, s| {
        let a = TAU * (s % 24.0) / 24.0;
        DVec3::new(50.0 * a.cos(), 50.0 * a.sin(), -10.0 * r)
    });
    let (uv, _) = flat(&even);
    let around = 24.0 * 2.0 * 50.0 * (TAU / 48.0).sin();
    let diagonal = around.hypot(60.0);
    let widest = uv
        .iter()
        .flat_map(|a| uv.iter().map(move |b| a.distance(*b)))
        .fold(0.0, f64::max);
    assert!((widest - diagonal).abs() < 1e-9, "{widest} and {diagonal}");
}

/// Height of a triangle over its longest edge, mm.
fn height(p: [DVec3; 3]) -> f64 {
    let longest = (0..3)
        .map(|k| p[k].distance(p[(k + 1) % 3]))
        .fold(0.0, f64::max);
    (p[1] - p[0]).cross(p[2] - p[0]).length() / longest
}

#[test]
fn slivers_on_a_plane_change_nothing() {
    // The points of the plan (10⁻⁴ from a vertex), then some a thousand
    // times closer, down to triangles a hundredth of a nanometre tall, far
    // thinner than `MIN_SHAPE`.
    for (near, thinnest, tolerance) in [(1e-4, 0.5, PLANE_SLIVER_MM), (1e-7, 1e-3, PLANE_THIN_MM)] {
        let sample = with_slivers(plane(21, 10, 10), 5, 60, near, thinnest);
        let moved = sample.moved(DVec3::new(1.0, 1.0, -0.5), DVec3::new(-300.0, 20.0, 1500.0));
        let mesh = moved.mesh();
        let mut ws = FlattenWorkspace::new();
        let mut uv = Vec::new();
        assert_eq!(lscm(&mesh, &moved.pos, &mut ws, &mut uv), Ok(()));
        let m = measure(&moved.tris, &moved.pos, &uv);
        println!("slivers at {near} on a plane: {m:?}\n{:?}", ws.lscm_stats());
        assert!(uv.iter().all(|p| p.is_finite()));
        assert_eq!(m.triangles, moved.tris.len());
        assert_eq!(m.flipped, 0);
        assert_eq!(ws.lscm_stats().thin > 0, near < 1e-5);
        assert!(m.edge_abs < tolerance, "{} mm", m.edge_abs);
        let flat_points: Vec<DVec2> = sample.pos.iter().map(|p| p.truncate()).collect();
        let off = off_the_plane(&uv, &flat_points, ws.lscm_stats().pins);
        assert!(off < tolerance, "{off} mm off");
    }
}

#[test]
fn slivers_on_a_dome_are_not_turned_over() {
    let smooth = dome(12, 32, 0, 150.0);
    let (smooth_uv, before) = flat(&smooth);

    // Slivers like those of a real piece (shape above 10⁻⁵, a thousandth
    // of a degree): none is turned over, though the map is far from a
    // similarity on the triangles they are in, and nothing else moves.
    let sample = with_slivers(smooth.clone(), 9, 80, 1e-4, 0.5);
    let mesh = sample.mesh();
    let mut ws = FlattenWorkspace::new();
    let mut uv = Vec::new();
    assert_eq!(lscm(&mesh, &sample.pos, &mut ws, &mut uv), Ok(()));
    let m = measure(&sample.tris, &sample.pos, &uv);
    println!("dome with slivers: {m:?}\n{:?}", ws.lscm_stats());
    assert_eq!(ws.lscm_stats().thin, 0);
    assert_eq!(m.triangles, sample.tris.len());
    assert_eq!(m.flipped, 0);
    // A point inside a flat triangle goes where the triangle takes it: the
    // other vertices do not move.
    let moved = smooth_uv
        .iter()
        .zip(&uv)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0, f64::max);
    assert!(moved < 1e-6, "{moved} mm");
    assert!((m.sigma[0] - before.sigma[0]).abs() < 1e-6, "{:?}", m.sigma);

    // Thinner than `MIN_SHAPE`: their weight is bounded, so their apex is
    // no longer exactly where its triangle goes and some are turned over.
    // They are at most a hundredth of a micron tall (`MIN_SHAPE` times
    // their longest edge); everything with fabric in it is where
    // it was, the right way up.
    let sample = with_slivers(smooth, 9, 80, 1e-7, 1e-3);
    let (uv, m) = flat(&sample);
    let turned: Vec<f64> = sample
        .tris
        .iter()
        .filter(|t| {
            let p = t.map(|v| sample.pos[v as usize]);
            let q = t.map(|v| uv[v as usize]);
            mou_pattern::flatten::distortion::stretch(p, q).is_none_or(|s| s.flipped)
        })
        .map(|t| height(t.map(|v| sample.pos[v as usize])))
        .collect();
    let tallest = turned.iter().copied().fold(0.0, f64::max);
    println!(
        "dome with thinner slivers: {} of {} turned over, the tallest {tallest:e} mm",
        turned.len(),
        m.triangles
    );
    assert!(tallest < 2e-5, "{tallest} mm");
    let moved = smooth_uv
        .iter()
        .zip(&uv)
        .map(|(a, b)| a.distance(*b))
        .fold(0.0, f64::max);
    assert!(moved < 1e-4, "{moved} mm");
}

#[test]
fn a_hemisphere_is_stretched_as_measured() {
    // Radius 150 mm: about a bust cup, far more curved than any piece.
    let whole = dome(16, 48, 0, 150.0);
    let (_, m) = flat(&whole);
    println!("hemisphere: {} triangles, {m:?}", whole.tris.len());
    assert_eq!(m.flipped, 0);
    // Conformal: triangles keep their shape, and pay for it in area.
    assert!(m.aspect < 1.2, "{}", m.aspect);
    assert!(m.area[0] > 0.3 && m.area[0] < 0.6, "{:?}", m.area);
    assert!(m.area[1] > 1.6 && m.area[1] < 2.5, "{:?}", m.area);
    assert!(m.area_error > 0.2 && m.area_error < 0.5, "{}", m.area_error);

    // A dart from the equator to 3/8 of the way from the pole.
    let darted = dome(16, 48, 10, 150.0);
    let mesh = darted.mesh();
    let (uv, d) = flat(&darted);
    println!("hemisphere with a dart: {d:?}");
    assert_eq!(d.flipped, 0);
    assert!(d.aspect < 1.25, "{}", d.aspect);
    // The dart opens: its two lips, the same points in space, are apart at
    // the mouth, on the side that leaves fabric out and not overlapping.
    let lips: Vec<(usize, usize)> = (0..darted.pos.len())
        .flat_map(|a| ((a + 1)..darted.pos.len()).map(move |b| (a, b)))
        .filter(|&(a, b)| darted.pos[a] == darted.pos[b])
        .collect();
    assert_eq!(lips.len(), 10);
    let mouth = lips
        .iter()
        .map(|&(a, b)| uv[a].distance(uv[b]))
        .fold(0.0, f64::max);
    println!("mouth of the dart: {mouth:.3} mm");
    assert!(mouth > 30.0, "{mouth} mm");
    assert_eq!(mesh.rim.len(), 48 + 2 * 10);
    // With the dart the area is spread more evenly.
    assert!(
        d.area_error < 0.9 * m.area_error,
        "{} and {}",
        d.area_error,
        m.area_error
    );
    assert!(d.area[1] / d.area[0] < m.area[1] / m.area[0]);
}

#[test]
fn triangles_without_area_do_not_break_the_system() {
    // A vertex exactly on an edge of its face, one exactly on a vertex (two
    // triangles in a line, one in a point), and a triangle with its three
    // corners in one place.
    let mut sample = plane(31, 6, 6);
    sample.split(10, [0.5, 0.5, 0.0]);
    sample.split(20, [1.0, 0.0, 0.0]);
    // Three new vertices in one place, the three corners of one triangle:
    // the second inside the first triangle of the first, the third inside
    // the triangle the first two share.
    sample.split(30, [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0]);
    let centre = *sample.pos.last().expect("a vertex");
    sample.split(30, [0.2, 0.3, 0.5]);
    let shared = sample.tris.len() - 2;
    sample.split(shared, [0.2, 0.3, 0.5]);
    let n = sample.pos.len();
    sample.pos[n - 2] = centre;
    sample.pos[n - 1] = centre;
    let (first, last) = (
        u32::try_from(n - 3).expect("few"),
        u32::try_from(n - 1).expect("few"),
    );
    assert!(
        sample
            .tris
            .iter()
            .any(|t| t.iter().all(|v| (first..=last).contains(v)))
    );
    let mesh = sample.mesh();
    let mut ws = FlattenWorkspace::new();
    let mut uv = Vec::new();
    assert_eq!(lscm(&mesh, &sample.pos, &mut ws, &mut uv), Ok(()));
    let stats = *ws.lscm_stats();
    println!("{stats:?}");
    assert!(stats.thin >= 2, "{stats:?}");
    assert!(stats.collapsed >= 1, "{stats:?}");
    assert!(uv.iter().all(|p| p.is_finite()));
    // Still the plane, and vertices in the same place stay together.
    let flat_points: Vec<DVec2> = sample.pos.iter().map(|p| p.truncate()).collect();
    let off = off_the_plane(&uv, &flat_points, stats.pins);
    assert!(off < PLANE_THIN_MM, "{off} mm off");
    let m = measure(&sample.tris, &sample.pos, &uv);
    assert_eq!(m.flipped, 0);
}

#[test]
fn bad_input_is_an_error() {
    let sample = plane(41, 4, 3);
    let mesh = sample.mesh();
    let mut ws = FlattenWorkspace::new();
    let mut uv = vec![DVec2::ONE];
    let empty = mou_pattern::piece::PieceMesh::new();
    assert_eq!(
        lscm(&empty, &[], &mut ws, &mut uv),
        Err(FlattenError::Empty)
    );
    assert_eq!(uv.len(), 0);
    assert_eq!(
        lscm(&mesh, &sample.pos[1..], &mut ws, &mut uv),
        Err(FlattenError::Mismatch)
    );
    let mut no_rim = mesh.clone();
    no_rim.rim.clear();
    assert_eq!(
        lscm(&no_rim, &sample.pos, &mut ws, &mut uv),
        Err(FlattenError::Empty)
    );
    let mut wrong_rim = mesh.clone();
    wrong_rim.rim[0] = 1000;
    assert_eq!(
        lscm(&wrong_rim, &sample.pos, &mut ws, &mut uv),
        Err(FlattenError::Mismatch)
    );
    for bad in [f64::NAN, f64::INFINITY] {
        let mut pos = sample.pos.clone();
        pos[7].y = bad;
        assert_eq!(
            lscm(&mesh, &pos, &mut ws, &mut uv),
            Err(FlattenError::NonFinite)
        );
    }
    // All in one point; all on one line.
    let point = vec![DVec3::splat(3.0); sample.pos.len()];
    assert_eq!(
        lscm(&mesh, &point, &mut ws, &mut uv),
        Err(FlattenError::Degenerate)
    );
    let line: Vec<DVec3> = sample
        .pos
        .iter()
        .map(|p| DVec3::new(p.x, 0.0, 0.0))
        .collect();
    assert_eq!(
        lscm(&mesh, &line, &mut ws, &mut uv),
        Err(FlattenError::Degenerate)
    );
    // Numbers whose squares overflow.
    let huge: Vec<DVec3> = sample.pos.iter().map(|p| *p * 1e200).collect();
    let result = lscm(&mesh, &huge, &mut ws, &mut uv);
    assert!(result.is_err(), "{result:?}");
    assert_eq!(uv.len(), 0);
    // After all that, the workspace still works.
    assert_eq!(lscm(&mesh, &sample.pos, &mut ws, &mut uv), Ok(()));
    assert_eq!(bits(&uv), bits(&flatten(&sample).expect("a map")));
}

#[test]
fn the_same_piece_gives_the_same_bytes_and_reuses_the_structure() {
    let sample = with_slivers(dome(10, 24, 6, 120.0), 3, 20, 1e-4, 0.5);
    let mesh = sample.mesh();
    let fresh = flatten(&sample).expect("a map");

    let mut ws = FlattenWorkspace::new();
    let mut uv = Vec::new();
    // A workspace that has seen another piece, larger and then smaller.
    for other in [plane(1, 30, 30), plane(2, 3, 3)] {
        assert_eq!(lscm(&other.mesh(), &other.pos, &mut ws, &mut uv), Ok(()));
        assert!(!ws.lscm_stats().reused_structure);
    }
    assert_eq!(lscm(&mesh, &sample.pos, &mut ws, &mut uv), Ok(()));
    assert!(!ws.lscm_stats().reused_structure);
    assert_eq!(bits(&uv), bits(&fresh));

    // The same triangles on other positions (another size of the body):
    // the structure is reused, and the result is that of a new workspace.
    let bigger = Sample {
        tris: sample.tris.clone(),
        pos: sample
            .pos
            .iter()
            .map(|p| DVec3::new(1.1 * p.x, 0.9 * p.y, 1.3 * p.z + 0.001 * p.x * p.y))
            .collect(),
    };
    assert_eq!(lscm(&mesh, &bigger.pos, &mut ws, &mut uv), Ok(()));
    assert!(ws.lscm_stats().reused_structure);
    assert_eq!(bits(&uv), bits(&flatten(&bigger).expect("a map")));
    assert_eq!(lscm(&mesh, &sample.pos, &mut ws, &mut uv), Ok(()));
    assert!(ws.lscm_stats().reused_structure);
    assert_eq!(bits(&uv), bits(&fresh));
    // Forgotten on request.
    ws.forget();
    assert_eq!(lscm(&mesh, &sample.pos, &mut ws, &mut uv), Ok(()));
    assert!(!ws.lscm_stats().reused_structure);
    assert_eq!(bits(&uv), bits(&fresh));
}

proptest! {
    #[test]
    fn developable_pieces_keep_their_lengths(recipe in developable(), (turn, shift) in motion()) {
        let sample = recipe.build().moved(turn, shift);
        let uv = flatten(&sample);
        prop_assert!(uv.is_ok(), "{uv:?}");
        let uv = uv.expect("a map");
        prop_assert!(uv.iter().all(|p| p.is_finite()));
        let m = measure(&sample.tris, &sample.pos, &uv);
        prop_assert_eq!(m.flipped, 0);
        prop_assert!(m.edge_rel < ISOMETRY_REL, "{}", m.edge_rel);
    }

    #[test]
    fn the_map_does_not_depend_on_where_the_piece_is(
        recipe in prop_oneof![bumpy(), developable()],
        (turn, shift) in motion(),
        slivers in 0..6usize,
        thin in any::<bool>(),
    ) {
        // Slivers of a real piece, or thinner than `MIN_SHAPE`.
        let (near, thinnest, tolerance) = if thin {
            (1e-7, 1e-3, MOVED_THIN_REL)
        } else {
            (1e-4, 0.5, MOVED_REL)
        };
        let sample = with_slivers(recipe.build(), 77, slivers, near, thinnest);
        let here = flatten(&sample);
        let there = flatten(&sample.moved(turn, shift));
        prop_assert!(here.is_ok() && there.is_ok(), "{here:?} {there:?}");
        let (here, there) = (here.expect("a map"), there.expect("a map"));
        prop_assert!(here.iter().all(|p| p.is_finite()));
        let size = here.iter().map(|p| p.length()).fold(0.0, f64::max);
        let apart = here.iter().zip(&there).map(|(a, b)| a.distance(*b)).fold(0.0, f64::max);
        prop_assert!(apart < tolerance * size, "{apart} mm apart on {size} mm");
        // And the area is that of the piece.
        let m = measure(&sample.tris, &sample.pos, &here);
        prop_assert!((m.area_2d - m.area_3d).abs() <= 1e-12 * m.area_3d);
    }

    #[test]
    fn any_positions_give_a_finite_map_or_an_error(
        recipe in prop_oneof![bumpy(), developable()],
        seed in any::<u64>(),
        spoiled in 0..40usize,
    ) {
        // Vertices thrown onto other vertices, onto the origin, far away,
        // or made tiny: triangles without area, in one point, turned over.
        let mut sample = with_slivers(recipe.build(), seed, 4, 1e-6, 1e-3);
        let mut rng = Rng(seed);
        let n = sample.pos.len();
        for _ in 0..spoiled {
            let v = rng.below(n);
            sample.pos[v] = match rng.below(6) {
                0 => sample.pos[rng.below(n)],
                1 => DVec3::ZERO,
                2 => sample.pos[v] * 1e150,
                3 => sample.pos[v] * 1e-150,
                4 => sample.pos[v] * 1e8,
                _ => sample.pos[v] + DVec3::splat(1e-9),
            };
        }
        let mesh = sample.mesh();
        let mut ws = FlattenWorkspace::new();
        let mut uv = Vec::new();
        match lscm(&mesh, &sample.pos, &mut ws, &mut uv) {
            Ok(()) => {
                prop_assert_eq!(uv.len(), n);
                prop_assert!(uv.iter().all(|p| p.is_finite()));
                let twice: f64 = sample.tris.iter().map(|t| {
                    let [a, b, c] = t.map(|v| uv[v as usize]);
                    (b - a).perp_dot(c - a)
                }).sum();
                prop_assert!(twice > 0.0);
            }
            Err(_) => prop_assert!(uv.is_empty()),
        }
        // The same again, to the bit.
        let first = bits(&uv);
        let again = lscm(&mesh, &sample.pos, &mut ws, &mut uv);
        prop_assert_eq!(again.is_ok(), !first.is_empty());
        prop_assert_eq!(bits(&uv), first);
    }
}
