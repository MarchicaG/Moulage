//! The initial pose (M4-T04, D60, D61) of the five mirrored reference garments of
//! `tests/golden/` at the sizes 38, 44 and 54: where each vertex of the simulation mesh
//! starts on the body and the metric each triangle starts with (`mou_sim::place`), from the
//! outlines, the flattenings and the pieces of the scene and the working surface of the
//! body; the meshes at the counts of the seams and the garment sewn as `mou_sim::sew` does.
//!
//! What is checked, and printed (`--nocapture`):
//!
//! - no position and no metric is NaN;
//! - every vertex starts on the working surface to within 0.5 mm (placed with no offset),
//!   and no further than the offset of 2 mm and that from it;
//! - the two vertices of every pair of a seam along a shared line, of the lips of a dart
//!   and of a centre closed start on each other to within 0.1 mm (the legs of a V start
//!   open: their distance is printed);
//! - a piece that is neither lengthened nor opened starts with the identity, to the bit;
//! - a piece that is starts with no triangle turned over, none without area, no vertex
//!   outside the piece on the body: the most squashed is printed and bounded;
//! - how many vertices start under the skin (the working surface is the form with its
//!   ease, which goes under the skin at the armpit: counted and bounded, not refused);
//! - the same bytes from a workspace that has placed every other piece.
//!
//! And the pose on a body whose skin is known (M4-T20a, D80: `place_piece_on` with the
//! field of the product), in `every_mirrored_garment_starts_outside_the_skin`:
//!
//! - the hems that were lengthened are hung from the body, none blocked by the skin, and
//!   no triangle starts squashed as it does carried back onto the piece;
//! - no vertex starts under the exact skin;
//! - the seams along shared lines still start closed, down the hung hems too;
//! - a piece that is not lengthened has the bytes of the pose without a skin, but for the
//!   vertices the body itself puts within half a millimetre of the skin.
//!
//! Printed, not yet checked (AC-T14): the pairs of triangles that cross in that pose
//! (`mou_sim::cross`), how many have a corner the skin pushed out, and how many cross in
//! the pose without the push. `the_armhole_crossings_by_offset` (`--ignored`) counts them on
//! `corpetto-manica` without the skin, the offset from 0 to 2 mm.

#[allow(dead_code)]
#[path = "common/sim_garment.rs"]
mod sim_garment;

use std::fmt::Write as _;

use glam::{Vec3, Vec3A};
use mou_mesh::Bvh;
use mou_pattern::piece::RimKind;
use mou_pattern::seams::SeamKind;
use mou_sim::cross::{CrossWork, crossings_each, weld_classes};
use mou_sim::mesh::{MeshWorkspace, SimMesh};
use mou_sim::place::{PlaceInput, PlaceWorkspace, Placed, place_piece, place_piece_on};
use mou_sim::sdf::SdfGrid;
use mou_sim::sew::{CORD, OPEN, Sewing, sew};
use sim_garment::{OnBody, Pieces, garment};

const SIZES: [u32; 3] = [38, 44, 54];

const GARMENTS: [(&str, &str); 5] = [
    (
        "gonna-piega",
        include_str!("../../../tests/golden/gonna-piega/project.json"),
    ),
    (
        "corpetto-piega",
        include_str!("../../../tests/golden/corpetto-piega/project.json"),
    ),
    (
        "gonna-ruota",
        include_str!("../../../tests/golden/gonna-ruota/project.json"),
    ),
    (
        "corpetto-manica",
        include_str!("../../../tests/golden/corpetto-manica/project.json"),
    ),
    (
        "abito",
        include_str!("../../../tests/golden/abito/project.json"),
    ),
];

/// A vertex against the working surface, mm (the plan): placed on it, and placed outside
/// it by the offset.
const SURFACE_MM: f32 = 0.5;
/// The two vertices of a pair along a shared line as they start, mm (the plan).
const SHARED_MM: f32 = 0.1;
/// The triangle that starts most squashed, in area and along a side. Measured
/// (2026-11-22): ×0.014 and ×0.046 on the skirts opened to half a circle, whose 540 mm
/// start on a band of 40 (×0.074 on the mean, less towards the hem); ×0.18 and ×0.28 on
/// the skirt lengthened to three times its length.
const AREA_MIN: f64 = 0.008;
const SIDE_MIN: f64 = 0.03;
/// The side that starts most stretched: a triangle may start longer one way than it is at
/// rest, where the piece is sheared beside a stretch that keeps its length. Measured: ×1.35
/// (the back of the lengthened skirt at 54, beside its dart), ×1.32 on the sleeve.
const SIDE_MAX: f64 = 1.6;
/// Vertices that start under the skin, and how deep, mm. Measured: 4 at the most
/// (`corpetto-manica` at 54), 0.76 mm, where the form is inside the skin at the armpit.
const UNDER_SKIN_MAX: usize = 12;
const UNDER_SKIN_MM: f32 = 1.5;

/// What one garment at one size measures.
#[derive(Debug)]
struct Measured {
    vertices: usize,
    /// Pieces that start with the identity, and pieces in all.
    identity: usize,
    pieces: usize,
    /// How far a vertex placed with no offset is from the working surface, at most, mm;
    /// and with the offset, the nearest and the farthest.
    on_surface: f32,
    nearest: f32,
    farthest: f32,
    /// The pairs along shared lines: how many, and the widest, mm; the widest of the legs
    /// of a V.
    pairs: usize,
    shared_mm: f32,
    v_mm: f32,
    /// The triangle that starts most squashed, in area and along a side; the most
    /// stretched side.
    area_min: f64,
    side_min: f64,
    side_max: f64,
    /// Darts sewn for the map, and steps of the solver: the most on a piece.
    darts: u32,
    steps: u32,
    /// Vertices under the skin and the deepest, mm.
    under_skin: usize,
    deepest: f32,
    fold_off: f64,
}

/// How far `at` is from the surface with the vertices `positions`, and whether it is inside.
fn against(bvh: &Bvh, engine: &mou_core::Engine, positions: &[Vec3A], at: [f32; 3]) -> (f32, bool) {
    let topo = engine.scene().body.topology();
    let at = Vec3A::from(at);
    let hit = bvh
        .closest_point(topo, positions, at, f32::INFINITY, |_| true)
        .expect("a surface");
    let [a, b, c] = topo
        .face_positions(hit.point.face, positions)
        .expect("a face");
    let out = (b - a).cross(c - a);
    (hit.dist, (at - hit.position).dot(out) < 0.0)
}

#[allow(clippy::too_many_lines)]
fn measure(
    name: &str,
    size: u32,
    json: &str,
    ws: &mut (MeshWorkspace, PlaceWorkspace),
) -> Measured {
    let engine = garment(json, size);
    let scene = engine.scene();
    let (pattern, body) = (&scene.pattern, &scene.body);
    let pieces = Pieces::of(&engine);
    let meshes = pieces.meshes(&engine, &mut ws.0);
    let on_body = OnBody::of(&engine, &pieces);
    let sew_pieces = pieces.sewn(&engine);
    let seams = &pattern.seams().seams;
    let mut sewing = Sewing::new();
    sew(&sew_pieces, &meshes, seams, &mut sewing);
    assert!(sewing.unsewn.is_empty(), "{name} {size}: seams not sewn");

    let mut m = Measured {
        vertices: sewing.vertices as usize,
        identity: 0,
        pieces: pieces.ids.len(),
        on_surface: 0.0,
        nearest: f32::INFINITY,
        farthest: 0.0,
        pairs: 0,
        shared_mm: 0.0,
        v_mm: 0.0,
        area_min: 1.0,
        side_min: 1.0,
        side_max: 1.0,
        darts: 0,
        steps: 0,
        under_skin: 0,
        deepest: 0.0,
        fold_off: 0.0,
    };
    let skin = Bvh::build(body.topology(), body.skin_positions());
    let mut start = vec![[f32::NAN; 3]; sewing.vertices as usize];
    let (mut placed, mut unset, mut again, mut copy) =
        (Placed::new(), Placed::new(), Placed::new(), Placed::new());
    for i in 0..pieces.ids.len() {
        let what = format!("{name} {size} {:?}", pieces.ids[i]);
        let input = on_body.input(&engine, &pieces, &meshes, i);
        let mesh = &meshes[i];
        let stats =
            place_piece(&input, &mut ws.1, &mut placed).unwrap_or_else(|e| panic!("{what}: {e}"));

        // The same bytes from a new workspace.
        let same = place_piece(&input, &mut PlaceWorkspace::new(), &mut again);
        assert_eq!(
            same,
            Ok(stats),
            "{what}: the workspace shows in the measures"
        );
        assert!(again == placed, "{what}: the workspace shows");

        assert_eq!(placed.positions.len(), mesh.rest.len(), "{what}: positions");
        assert_eq!(
            placed.metric0.len(),
            mesh.triangles.len(),
            "{what}: metrics"
        );
        assert!(
            placed.positions.iter().flatten().all(|x| x.is_finite())
                && placed.metric0.iter().flatten().all(|x| x.is_finite()),
            "{what}: not a number"
        );
        // A piece that is what its base is starts with the identity, to the bit.
        let (outline, base) = (input.outline, input.base);
        let unchanged =
            (0..outline.edges.len()).all(|e| outline.edge_points(e) == base.edge_points(e));
        assert_eq!(stats.identity, unchanged, "{what}: identity");
        if unchanged {
            let one = [1.0_f32, 0.0, 1.0].map(f32::to_bits);
            assert!(
                placed.metric0.iter().all(|g| g.map(f32::to_bits) == one),
                "{what}: a metric that is not the identity"
            );
            assert_eq!((stats.steps, stats.plane_steps), (0, 0), "{what}: solved");
        } else {
            // The stretches that are not what they were: on the table and on the base, mm.
            let changed: Vec<String> = (0..outline.edges.len())
                .filter(|&e| outline.edge_points(e) != base.edge_points(e))
                .map(|e| format!("{:.0}/{:.0}", outline.edges[e].len_mm, base.edges[e].len_mm))
                .collect();
            println!(
                "    {what}: {} darts sewn, {}+{} steps, area ×{:.3}, sides ×{:.3} to ×{:.3}; \
                 stretches {}",
                stats.darts,
                stats.plane_steps,
                stats.steps,
                stats.area_min,
                stats.side_min,
                stats.side_max,
                changed.join(" ")
            );
        }
        assert_eq!(stats.flipped, 0, "{what}: triangles turned over");
        assert_eq!(stats.outside, 0, "{what}: vertices outside the piece");
        assert!(
            stats.area_min >= AREA_MIN && stats.side_min >= SIDE_MIN,
            "{what}: a triangle squashed to ×{:.4} of its area, ×{:.4} along a side",
            stats.area_min,
            stats.side_min
        );
        assert!(
            stats.side_max <= SIDE_MAX,
            "{what}: a triangle stretched to ×{:.3} along a side",
            stats.side_max
        );

        // Placed with no offset, every vertex is on the working surface.
        let on = PlaceInput {
            offset_mm: 0.0,
            ..input
        };
        place_piece(&on, &mut ws.1, &mut unset).expect("a pose");
        assert_eq!(
            unset.metric0, placed.metric0,
            "{what}: the offset shows in the metric"
        );
        for (v, &at) in unset.positions.iter().enumerate() {
            let (dist, _) = against(body.bvh(), &engine, body.positions(), at);
            m.on_surface = m.on_surface.max(dist);
            assert!(
                dist <= SURFACE_MM,
                "{what}: vertex {v} is {dist} mm off the surface"
            );
        }

        // The garment: the piece, then its mirrored copy.
        let first = sewing.piece_first[i] as usize;
        start[first..first + placed.positions.len()].copy_from_slice(&placed.positions);
        if pieces.copies[i] {
            placed.write_mirrored(&mut copy);
            let first = sewing.copy_first[i] as usize;
            start[first..first + copy.positions.len()].copy_from_slice(&copy.positions);
            for (c, p) in copy.positions.iter().zip(&placed.positions) {
                assert_eq!(*c, [-p[0], p[1], p[2]], "{what}: the copy");
            }
        }
        m.identity += usize::from(stats.identity);
        m.area_min = m.area_min.min(stats.area_min);
        m.side_min = m.side_min.min(stats.side_min);
        m.side_max = m.side_max.max(stats.side_max);
        m.darts += stats.darts;
        m.steps = m.steps.max(stats.steps + stats.plane_steps);
        m.fold_off = m.fold_off.max(stats.fold_off_mm);
    }
    assert!(
        start.iter().flatten().all(|x| x.is_finite()),
        "{name} {size}: a vertex not placed"
    );

    // With the offset: outside the working surface, by no more than the offset; the skin.
    for (v, &at) in start.iter().enumerate() {
        let (dist, _) = against(body.bvh(), &engine, body.positions(), at);
        m.nearest = m.nearest.min(dist);
        m.farthest = m.farthest.max(dist);
        #[allow(clippy::cast_possible_truncation)]
        let offset = mou_sim::place::OFFSET_MM as f32;
        assert!(
            dist <= offset + SURFACE_MM,
            "{name} {size}: vertex {v} is {dist} mm from the surface"
        );
        let (depth, inside) = against(&skin, &engine, body.skin_positions(), at);
        if inside {
            m.under_skin += 1;
            m.deepest = m.deepest.max(depth);
        }
    }
    assert!(
        m.under_skin <= UNDER_SKIN_MAX && m.deepest <= UNDER_SKIN_MM,
        "{name} {size}: {} vertices under the skin, {} mm",
        m.under_skin,
        m.deepest
    );

    // The pairs: closed where the two are one line of the body.
    for (k, link) in sewing.pair_links().iter().enumerate() {
        let apart = Vec3::from(start[link.a as usize]).distance(Vec3::from(start[link.b as usize]));
        let source = sewing.source[k];
        assert_ne!(source, CORD, "{name} {size}: a cord among the pairs");
        let shared = source == OPEN || {
            let seam = &seams[source as usize];
            // A seam between pieces is along a line they share; of two edges of one
            // piece, only the two lips of a cut are (the legs of a V are two lines).
            let kind = |k: usize| {
                let of = seam.sides[k];
                sew_pieces[of.piece as usize].outline.edges[of.edge as usize].kind
            };
            seam.kind == SeamKind::Join || (kind(0) == RimKind::Dart && kind(1) == RimKind::Dart)
        };
        if shared {
            m.pairs += 1;
            m.shared_mm = m.shared_mm.max(apart);
            assert!(
                apart <= SHARED_MM,
                "{name} {size}: the pair {k} (seam {source}) starts {apart} mm open"
            );
        } else {
            m.v_mm = m.v_mm.max(apart);
        }
    }
    m
}

#[test]
fn every_mirrored_garment_starts_on_the_body() {
    let mut ws = (MeshWorkspace::new(), PlaceWorkspace::new());
    let mut table = String::new();
    for (name, json) in GARMENTS {
        for size in SIZES {
            let m = measure(name, size, json, &mut ws);
            writeln!(
                table,
                "{name:16} {size}: {} vertices, {}/{} pieces the identity, on the surface \
                 within {:.4} mm, with the offset {:.2} to {:.2} mm from it, {} pairs within \
                 {:.5} mm, V {:.1} mm, most squashed area ×{:.3} side ×{:.3} (stretched \
                 ×{:.3}), {} darts sewn, {} steps, under the skin {} (deepest {:.2} mm), fold \
                 off {:.0e} mm",
                m.vertices,
                m.identity,
                m.pieces,
                m.on_surface,
                m.nearest,
                m.farthest,
                m.pairs,
                m.shared_mm,
                m.v_mm,
                m.area_min,
                m.side_min,
                m.side_max,
                m.darts,
                m.steps,
                m.under_skin,
                m.deepest,
                m.fold_off,
            )
            .expect("a string");
        }
    }
    println!("{table}");
}

/// Hung: the triangle that starts most squashed, in area and along a side, and the side
/// most stretched. Measured (2026-11-28): ×0.268 and ×0.353 at the hem of the skirts opened
/// to half a circle (the fan is not hung, it grows: at the hem the paper is 3.3 times the
/// body), ×0.487 and ×0.593 on the skirt lengthened by 400 mm, whose sides flare; ×1.474
/// beside the side seam of the wheel skirt at 54.
const HUNG_AREA_MIN: f64 = 0.2;
const HUNG_SIDE_MIN: f64 = 0.3;
const HUNG_SIDE_MAX: f64 = 1.6;
/// A pair along a shared line down a hung hem, as it starts, mm: the two pieces walk the
/// same ruling down from the same corner. Measured: 0.0000.
const HUNG_SHARED_MM: f32 = 0.01;
/// A vertex the body puts under the skin is moved out by no more than this, mm. Measured:
/// 2.15 (the armpit of `abito` at 54, where the form is 0.78 mm under the skin).
const MOVED_OUT_MM: f32 = 2.5;

/// The triangles of the garment sewn, in its numbering: each piece, then its mirrored copy.
fn garment_triangles(meshes: &[SimMesh], copies: &[bool], sewing: &Sewing) -> Vec<u32> {
    let mut indices = Vec::new();
    for (i, mesh) in meshes.iter().enumerate() {
        let first = sewing.piece_first[i];
        indices.extend(mesh.triangles.iter().flatten().map(|&v| first + v));
        if copies[i] {
            let first = sewing.copy_first[i];
            // The copy is wound the other way; which way does not matter to a crossing.
            indices.extend(mesh.triangles.iter().flatten().map(|&v| first + v));
        }
    }
    indices
}

/// The pairs of triangles of the pose that cross (`mou_sim::cross`, the vertices welded by
/// the seams in one class), each as its two triangles.
fn crossed(start: &[[f32; 3]], indices: &[u32], sewing: &Sewing) -> Vec<[u32; 2]> {
    let positions: Vec<[f32; 4]> = start.iter().map(|&[x, y, z]| [x, y, z, 0.0]).collect();
    let mut weld = Vec::new();
    weld_classes(start.len(), sewing.pair_links(), &mut weld);
    let mut pairs = Vec::new();
    crossings_each(&positions, indices, &weld, &mut CrossWork::new(), |t, u| {
        pairs.push([t, u]);
    });
    pairs.sort_unstable();
    pairs
}

/// The lengthened hems of each garment: its skirts, front and back.
fn hems_of(name: &str) -> u32 {
    match name {
        "gonna-piega" | "gonna-ruota" | "abito" => 2,
        _ => 0,
    }
}

#[test]
#[allow(clippy::too_many_lines)]
fn every_mirrored_garment_starts_outside_the_skin() {
    let mut ws = (MeshWorkspace::new(), PlaceWorkspace::new());
    let mut table = String::new();
    for (name, json) in GARMENTS {
        for size in SIZES {
            let engine = garment(json, size);
            let scene = engine.scene();
            let (pattern, body) = (&scene.pattern, &scene.body);
            let pieces = Pieces::of(&engine);
            let meshes = pieces.meshes(&engine, &mut ws.0);
            let on_body = OnBody::of(&engine, &pieces);
            let sew_pieces = pieces.sewn(&engine);
            let seams = &pattern.seams().seams;
            let mut sewing = Sewing::new();
            sew(&sew_pieces, &meshes, seams, &mut sewing);
            // The skin as the product has it, and the exact one to measure against.
            let field = SdfGrid::build(body.skin_positions(), body.topology().triangles());
            let skin = Bvh::build(body.topology(), body.skin_positions());

            let mut start = vec![[f32::NAN; 3]; sewing.vertices as usize];
            // The pose without the skin's push, where a piece has no hung hem; and the
            // vertices the push moved.
            let mut unpushed = vec![[f32::NAN; 3]; sewing.vertices as usize];
            let mut pushed = vec![false; sewing.vertices as usize];
            let (mut placed, mut again, mut bare, mut copy) =
                (Placed::new(), Placed::new(), Placed::new(), Placed::new());
            let (mut hems, mut moved, mut furthest) = (0, 0_usize, 0.0_f32);
            let (mut area_min, mut side_min, mut side_max) = (1.0_f64, 1.0_f64, 1.0_f64);
            for i in 0..pieces.ids.len() {
                let what = format!("{name} {size} {:?}", pieces.ids[i]);
                let input = on_body.input(&engine, &pieces, &meshes, i);
                let stats = place_piece_on(&input, &field, &mut ws.1, &mut placed)
                    .unwrap_or_else(|e| panic!("{what}: {e}"));
                let same = place_piece_on(&input, &field, &mut PlaceWorkspace::new(), &mut again);
                assert_eq!(
                    same,
                    Ok(stats),
                    "{what}: the workspace shows in the measures"
                );
                assert!(again == placed, "{what}: the workspace shows");
                assert!(
                    placed.positions.iter().flatten().all(|x| x.is_finite())
                        && placed.metric0.iter().flatten().all(|x| x.is_finite()),
                    "{what}: not a number"
                );
                assert_eq!(
                    (stats.flipped, stats.outside, stats.blocked),
                    (0, 0, 0),
                    "{what}: turned over, outside the piece or blocked by the skin"
                );
                // Without a skin: the same piece, but for its hung hem and for the vertices
                // the body puts too near the skin.
                let old = place_piece(&input, &mut ws.1, &mut bare).expect("a pose");
                if stats.hems == 0 {
                    assert_eq!(placed.metric0, bare.metric0, "{what}: the metric");
                    for (v, (new, old)) in placed.positions.iter().zip(&bare.positions).enumerate()
                    {
                        let off = Vec3::from(*new).distance(Vec3::from(*old));
                        moved += usize::from(off > 0.0);
                        furthest = furthest.max(off);
                        assert!(off <= MOVED_OUT_MM, "{what}: vertex {v} moved by {off} mm");
                    }
                } else {
                    assert!(
                        stats.area_min > 2.0 * old.area_min,
                        "{what}: hung ×{}, squashed ×{}",
                        stats.area_min,
                        old.area_min
                    );
                }
                hems += stats.hems;
                area_min = area_min.min(stats.area_min);
                side_min = side_min.min(stats.side_min);
                side_max = side_max.max(stats.side_max);

                let first = sewing.piece_first[i] as usize;
                let n = placed.positions.len();
                start[first..first + n].copy_from_slice(&placed.positions);
                let unmoved = if stats.hems == 0 { &bare } else { &placed };
                unpushed[first..first + n].copy_from_slice(&unmoved.positions);
                for v in 0..n {
                    pushed[first + v] = placed.positions[v].map(f32::to_bits)
                        != unmoved.positions[v].map(f32::to_bits);
                }
                if pieces.copies[i] {
                    placed.write_mirrored(&mut copy);
                    let first = sewing.copy_first[i] as usize;
                    start[first..first + n].copy_from_slice(&copy.positions);
                    unmoved.write_mirrored(&mut again);
                    unpushed[first..first + n].copy_from_slice(&again.positions);
                    for v in 0..n {
                        pushed[first + v] = copy.positions[v].map(f32::to_bits)
                            != again.positions[v].map(f32::to_bits);
                    }
                }
            }
            assert_eq!(hems, hems_of(name), "{name} {size}: hems hung");

            // AC-T14: the pairs of triangles that cross in the pose; how many of their
            // corners the skin pushed; and the pose without that push.
            let indices = garment_triangles(&meshes, &pieces.copies, &sewing);
            let cross = crossed(&start, &indices, &sewing);
            let mut corners: Vec<u32> = cross
                .iter()
                .flatten()
                .flat_map(|&t| indices[3 * t as usize..3 * t as usize + 3].iter().copied())
                .collect();
            corners.sort_unstable();
            corners.dedup();
            let corners_pushed = corners.iter().filter(|&&v| pushed[v as usize]).count();
            let pairs_pushed = cross
                .iter()
                .filter(|pair| {
                    pair.iter().any(|&t| {
                        indices[3 * t as usize..3 * t as usize + 3]
                            .iter()
                            .any(|&v| pushed[v as usize])
                    })
                })
                .count();
            let cross_unpushed = crossed(&unpushed, &indices, &sewing).len();
            assert!(
                area_min >= HUNG_AREA_MIN && side_min >= HUNG_SIDE_MIN && side_max <= HUNG_SIDE_MAX,
                "{name} {size}: area ×{area_min:.3}, sides ×{side_min:.3} to ×{side_max:.3}"
            );

            // No vertex under the exact skin.
            let (mut under, mut nearest) = (0, f32::INFINITY);
            for &at in &start {
                let (depth, inside) = against(&skin, &engine, body.skin_positions(), at);
                under += usize::from(inside);
                nearest = nearest.min(if inside { -depth } else { depth });
            }
            assert_eq!(
                under, 0,
                "{name} {size}: vertices under the skin, {nearest} mm"
            );

            // The seams along shared lines start closed, down the hung hems too.
            let (mut pairs, mut widest) = (0, 0.0_f32);
            for (k, link) in sewing.pair_links().iter().enumerate() {
                let source = sewing.source[k];
                let shared = source == OPEN || {
                    let seam = &seams[source as usize];
                    let kind = |k: usize| {
                        let of = seam.sides[k];
                        sew_pieces[of.piece as usize].outline.edges[of.edge as usize].kind
                    };
                    seam.kind == SeamKind::Join
                        || (kind(0) == RimKind::Dart && kind(1) == RimKind::Dart)
                };
                if shared {
                    let apart = Vec3::from(start[link.a as usize])
                        .distance(Vec3::from(start[link.b as usize]));
                    pairs += 1;
                    widest = widest.max(apart);
                    assert!(
                        apart <= HUNG_SHARED_MM,
                        "{name} {size}: the pair {k} (seam {source}) starts {apart} mm open"
                    );
                }
            }
            writeln!(
                table,
                "{name:16} {size}: {hems} hems hung, most squashed area ×{area_min:.3} side \
                 ×{side_min:.3} (stretched ×{side_max:.3}), under the skin 0 (nearest \
                 {nearest:.2} mm), {pairs} pairs within {widest:.5} mm, {moved} vertices of \
                 pieces without a hem moved out of the skin (at most {furthest:.2} mm); \
                 crossed {} pairs ({pairs_pushed} with a corner pushed; corners {} of which \
                 {corners_pushed} pushed), without the push {cross_unpushed}",
                cross.len(),
                corners.len(),
            )
            .expect("a string");
        }
    }
    println!("{table}");
}

/// AC-T14, the measure: `corpetto-manica` at 54 without the skin, the offset from 0 to 2 mm.
/// Per offset, the pairs of triangles that cross in the pose, and for each pair its two
/// pieces (index of the table, `'` for the mirrored copy), its height and how far its
/// corners are from the working surface placed with no offset.
#[test]
#[ignore = "a probe: prints a table"]
fn the_armhole_crossings_by_offset() {
    let mut ws = (MeshWorkspace::new(), PlaceWorkspace::new());
    let (name, json) = GARMENTS[3];
    for size in SIZES {
        let engine = garment(json, size);
        let scene = engine.scene();
        let pieces = Pieces::of(&engine);
        let meshes = pieces.meshes(&engine, &mut ws.0);
        let on_body = OnBody::of(&engine, &pieces);
        let sew_pieces = pieces.sewn(&engine);
        let mut sewing = Sewing::new();
        sew(
            &sew_pieces,
            &meshes,
            &scene.pattern.seams().seams,
            &mut sewing,
        );
        let indices = garment_triangles(&meshes, &pieces.copies, &sewing);
        let piece_of = |t: u32| {
            let v = indices[3 * t as usize];
            (0..meshes.len())
                .find_map(|i| {
                    let n = u32::try_from(meshes[i].rest.len()).expect("u32 vertices");
                    let p = sewing.piece_first[i];
                    let c = sewing.copy_first[i];
                    if (p..p + n).contains(&v) {
                        Some(format!("{i}"))
                    } else if pieces.copies[i] && (c..c + n).contains(&v) {
                        Some(format!("{i}'"))
                    } else {
                        None
                    }
                })
                .expect("a piece")
        };
        for offset in [0.0, 0.5, 1.0, 1.5, 2.0] {
            let mut start = vec![[f32::NAN; 3]; sewing.vertices as usize];
            let (mut placed, mut copy) = (Placed::new(), Placed::new());
            for i in 0..meshes.len() {
                let input = PlaceInput {
                    offset_mm: offset,
                    ..on_body.input(&engine, &pieces, &meshes, i)
                };
                place_piece(&input, &mut ws.1, &mut placed).expect("a pose");
                let first = sewing.piece_first[i] as usize;
                let n = placed.positions.len();
                start[first..first + n].copy_from_slice(&placed.positions);
                if pieces.copies[i] {
                    placed.write_mirrored(&mut copy);
                    let first = sewing.copy_first[i] as usize;
                    start[first..first + n].copy_from_slice(&copy.positions);
                }
            }
            let cross = crossed(&start, &indices, &sewing);
            // The nearest two vertices of the bodice (1) and the sleeve (2) not sewn
            // together, and where.
            let mut weld = Vec::new();
            weld_classes(start.len(), sewing.pair_links(), &mut weld);
            let range = |i: usize| {
                let first = sewing.piece_first[i] as usize;
                first..first + meshes[i].rest.len()
            };
            let mut near = (f32::INFINITY, [0.0_f32; 3]);
            for a in range(1) {
                for b in range(2) {
                    if weld[a] == weld[b] {
                        continue;
                    }
                    let d = Vec3::from(start[a]).distance(Vec3::from(start[b]));
                    if d < near.0 {
                        near = (d, start[a]);
                    }
                }
            }
            let mut said = format!(
                "{name} {size} offset {offset}: {} pairs; bodice to sleeve {:.2} mm at \
                 ({:.0}, {:.0}, {:.0})",
                cross.len(),
                near.0,
                near.1[0],
                near.1[1],
                near.1[2]
            );
            for &[t, u] in cross.iter().take(8) {
                let y = start[indices[3 * t as usize] as usize][1];
                let x = start[indices[3 * t as usize] as usize][0];
                write!(
                    said,
                    "; {}×{} at x {x:.0} y {y:.0}",
                    piece_of(t),
                    piece_of(u)
                )
                .expect("a string");
            }
            println!("{said}");
        }
    }
}
