//! The simulation mesh (M4-T01, D62) of every piece of the seven reference garments of
//! `tests/golden/` at the sizes 38, 44 and 54, from the outlines of the scene: the sewing
//! line after hem and opening (`PatternScene::opened`), the edges on the fold from the view,
//! the two sides of every seam of the table with the same count (`mou_sim::sew::edge_counts`,
//! M4-T02). Then the garment is sewn (`mou_sim::sew::sew`, D63): every vertex of a sewn edge
//! has its mate, at the same fraction of the two sides (`sew_common::check_sewing`).
//!
//! `mou-sim` cannot reach the scene; this test can. What is checked on each piece is what
//! `crates/mou-sim/tests/mesh.rs` checks on outlines made by hand (`mesh_common::check`):
//! no triangle flipped, the area of the border, the counts of the stretches, the border of
//! the mesh; then the angles, how far the resampled border is from the outline, and the same
//! bytes from a workspace that has seen every other piece. The numbers of each garment are
//! printed (`--nocapture`) and bounded.

#[allow(dead_code)]
#[path = "../../mou-sim/tests/mesh_common/mod.rs"]
mod mesh_common;
#[allow(dead_code)]
#[path = "../../mou-sim/tests/sew_common/mod.rs"]
mod sew_common;

use std::fmt::Write as _;

use mesh_common::{Quality, bytes, check, check_copy, check_places, quality};
use mou_core::pieces::Copies;
use mou_core::{Command, Engine, GestureId, Mode, PatternEdgeKind, PieceId};
use mou_pattern::outline::CentreKind;
use mou_pattern::piece::RimKind;
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece};
use mou_sim::sew::{EdgeCounts, SewPiece, Sewing, edge_counts, sew};
use sew_common::{Sewn, check_sewing};

const SIZES: [u32; 3] = [38, 44, 54];

const GARMENTS: [(&str, &str); 7] = [
    (
        "gonna",
        include_str!("../../../tests/golden/gonna/project.json"),
    ),
    (
        "corpetto",
        include_str!("../../../tests/golden/corpetto/project.json"),
    ),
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

/// The share of the angles of a garment under 20 degrees: the criterion of the plan.
const UNDER_20_MAX: f64 = 0.01;
/// The smallest angle of a garment, degrees, and its shortest side, mm: what the reference
/// garments measure, with a margin. 30.0 and 6.0 where no seam is gathered; 25.0 on
/// `corpetto-manica`, whose gathered sides have the vertices of the short ones (M4-T02:
/// segments of 14 mm on the border, which the refinement never splits, against a lattice of
/// 10): 0.02% of its angles are under 30 degrees, none under 20.
const MIN_DEG: f64 = 24.0;
const SHORT_MM: f64 = 5.0;
/// The border of the mesh is the outline resampled, not the outline: how far a point of the
/// outline may be from it, mm (measured: 0.93 at most, where the armhole turns), and by how
/// much the area of the mesh may differ from that inside the outline (measured: 6e-4).
/// Both were measured on a lattice of 10 mm. The gap is the sagitta of a chord, which goes
/// as the square of its length, so the limits scale with the square of the product's step
/// (`STEP_MM`, 15 mm since D77): no new number by hand. Measured at 15 mm: 1.73 mm, on a
/// tight turn of the armhole of `corpetto-piega` 38, and 1.5e-3.
const OFF_MM: f64 = 1.5 * STEP_SCALE;
const AREA_OFF: f64 = 1e-3 * STEP_SCALE;
/// (`STEP_MM` / 10 mm)², the factor of the two limits above.
const STEP_SCALE: f64 = (STEP_MM / 10.0) * (STEP_MM / 10.0);

fn garment(json: &str, size: u32) -> Engine {
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument {
        json: json.to_owned(),
    });
    engine.process();
    engine.submit(Command::ApplySize {
        size,
        gesture: GestureId(9000),
    });
    engine.process();
    while engine.curves_pending() > 0 {
        engine.update_graph();
    }
    engine.submit(Command::SetMode {
        mode: Mode::Pattern,
    });
    assert!(
        engine.settle() < mou_core::SETTLE_MAX_UPDATES,
        "the pattern never settles"
    );
    engine
}

/// What one garment at one size measures.
#[derive(Debug, Default)]
struct Measured {
    /// Vertices and triangles of the garment as worn: a mirrored pair counted twice.
    vertices: usize,
    triangles: usize,
    pieces: usize,
    /// Angles under 20 and under 30 degrees, and all of them.
    under_20: f64,
    under_30: f64,
    angles: f64,
    min_deg: f64,
    short_mm: f64,
    /// Lips sampled together, and stretches shorter than 5 mm.
    lips: usize,
    short_edges: usize,
    shortest_edge_mm: f64,
    /// How far a point of the outline is from the border of the mesh, at most, mm; and by
    /// how much the area of the mesh differs from that inside the outline, relative.
    off_mm: f64,
    area_off: f64,
    /// Welds of the outlines on the lips, pairs of vertices of two lips at one point, and
    /// the widest a dart is between two vertices sewn together, mm.
    welds: usize,
    welded: usize,
    lips_apart_mm: f64,
    /// The seams of the table, and what the sewing of the garment measures: pairs, cords,
    /// corners, the longest segment of a sewn side.
    seams: usize,
    sewn: Sewn,
    /// Seams along the centre (a piece with its mirrored copy), and pairs of the legs of
    /// darts drawn as a V.
    twins: usize,
}

#[allow(clippy::too_many_lines)]
fn measure(name: &str, size: u32, json: &str, ws: &mut MeshWorkspace) -> Measured {
    let engine = garment(json, size);
    let pattern = &engine.scene().pattern;
    let view = pattern.view();
    assert!(!view.pieces.is_empty(), "{name} {size}: no piece");

    // The pieces in the order of the seam table, as the sewing reads them.
    let ids: Vec<PieceId> = pattern.seam_pieces().collect();
    assert_eq!(ids.len(), view.pieces.len(), "{name} {size}: pieces");
    let views: Vec<_> = ids
        .iter()
        .map(|id| {
            view.pieces
                .iter()
                .find(|piece| piece.id == *id)
                .expect("a piece of the view")
        })
        .collect();
    let centres: Vec<Vec<Option<CentreKind>>> = views
        .iter()
        .map(|piece| {
            piece
                .edges
                .iter()
                .map(|e| match e.kind {
                    PatternEdgeKind::Fold => Some(CentreKind::Fold),
                    PatternEdgeKind::CentreSeam => Some(CentreKind::Seam),
                    PatternEdgeKind::CentreOpen => Some(CentreKind::Open),
                    _ => None,
                })
                .collect()
        })
        .collect();
    // A free edge with "Arriccia" on: from its printed length to what it is gathered to.
    let gathers: Vec<Vec<f64>> = views
        .iter()
        .map(|piece| {
            piece
                .edges
                .iter()
                .map(|e| match (e.kind, e.gather) {
                    (PatternEdgeKind::Free, Some(g)) => g.from_mm / g.to_mm,
                    _ => 1.0,
                })
                .collect()
        })
        .collect();
    let sew_pieces: Vec<SewPiece<'_>> = (0..ids.len())
        .map(|i| {
            let outline = pattern.opened(ids[i]).expect("an outline");
            assert!(
                !outline.is_empty(),
                "{name} {size} {:?}: no outline",
                ids[i]
            );
            SewPiece {
                outline,
                centre: &centres[i],
                gather: &gathers[i],
                copy: views[i].copies == Copies::MirroredPair,
            }
        })
        .collect();
    let seams = &pattern.seams().seams;

    // The counts: the two sides of every seam alike, the count of the shorter (M4-T02).
    let mut counts = EdgeCounts::new();
    edge_counts(&sew_pieces, seams, STEP_MM, &mut counts);
    let mut meshes: Vec<SimMesh> = Vec::new();

    let mut m = Measured {
        min_deg: 180.0,
        short_mm: f64::INFINITY,
        shortest_edge_mm: f64::INFINITY,
        ..Measured::default()
    };
    let (mut mesh, mut again, mut copy) = (SimMesh::new(), SimMesh::new(), SimMesh::new());
    for (i, piece) in views.iter().enumerate() {
        let what = format!("{name} {size} {:?}", piece.id);
        let outline = sew_pieces[i].outline;
        assert_eq!(
            outline.edges.len(),
            piece.edges.len(),
            "{what}: edges of the view"
        );
        let input = MeshInput {
            piece: outline,
            counts: counts.of(i),
            centre: &centres[i],
            grain: GRAIN_UP,
            step_mm: STEP_MM,
            diagonals: Diagonals::Same,
        };
        mesh_piece(&input, ws, &mut mesh).unwrap_or_else(|e| panic!("{what}: {e}"));
        check(&mesh, &input, &what);

        // The second lip of a dart takes the points of the first: not its own fractions.
        let second: Vec<usize> = (0..outline.edges.len())
            .filter(|&e| {
                let edge = &outline.edges[e];
                edge.kind == RimKind::Dart
                    && outline.edges[..e]
                        .iter()
                        .any(|o| o.kind == RimKind::Dart && o.arc == edge.arc)
            })
            .collect();
        check_places(&mesh, &input, &second, &what);
        m.lips += second.len();
        // Where the outline welds the two lips of a dart at their mouth, their first
        // vertices are two at one point (the back dart of the skirt at 54).
        for &e in &second {
            let edge = &outline.edges[e];
            let mate = (0..e)
                .find(|&o| {
                    outline.edges[o].kind == RimKind::Dart && outline.edges[o].arc == edge.arc
                })
                .expect("the first lip");
            let on = |o: usize, q: u32| outline.edges[o].line.contains(&q);
            let welds = outline
                .welds
                .iter()
                .filter(|w| (on(mate, w[0]) && on(e, w[1])) || (on(e, w[0]) && on(mate, w[1])))
                .count();
            let mut welded = 0;
            for (&a, &b) in mesh.edge(mate).iter().zip(mesh.edge(e).iter().rev()) {
                let apart = mesh.rest[a as usize].distance(mesh.rest[b as usize]);
                m.lips_apart_mm = m.lips_apart_mm.max(apart);
                welded += usize::from(a != b && apart == 0.0);
            }
            assert!(
                welds == 0 || welded >= 1,
                "{what}: {welds} welds on the lips {mate} and {e}, no two vertices at one point"
            );
            m.welds += welds;
            m.welded += welded;
        }

        // The same bytes from a new workspace as from the one that has seen the others.
        mesh_piece(&input, &mut MeshWorkspace::new(), &mut again).expect("a mesh");
        assert_eq!(bytes(&mesh), bytes(&again), "{what}: the workspace shows");

        let q: Quality = quality(&mesh);
        let twice = if piece.copies == Copies::MirroredPair {
            2
        } else {
            1
        };
        if twice == 2 {
            mesh.write_mirrored(&mut copy);
            check_copy(&mesh, &copy, &what);
        }
        m.pieces += twice;
        m.vertices += twice * q.vertices;
        m.triangles += twice * q.triangles;
        let angles = f64::from(u32::try_from(3 * twice * q.triangles).expect("few triangles"));
        m.under_20 += q.under_20 * angles;
        m.under_30 += q.under_30 * angles;
        m.angles += angles;
        m.min_deg = m.min_deg.min(q.min_deg);
        m.short_mm = m.short_mm.min(q.short_mm);
        for (e, edge) in outline.edges.iter().enumerate() {
            m.shortest_edge_mm = m.shortest_edge_mm.min(edge.len_mm);
            m.short_edges += usize::from(edge.len_mm < 5.0);
            // Each point of the stretch against the chords of the stretch.
            let chords: Vec<glam::DVec2> = mesh
                .edge(e)
                .iter()
                .map(|&v| mesh.rest[v as usize])
                .collect();
            for &q in outline.edge_points(e) {
                let off = chords
                    .windows(2)
                    .map(|w| {
                        let along = (w[1] - w[0]).normalize_or_zero();
                        let t = (q - w[0]).dot(along).clamp(0.0, w[0].distance(w[1]));
                        q.distance(w[0] + along * t)
                    })
                    .fold(f64::INFINITY, f64::min);
                m.off_mm = m.off_mm.max(off);
            }
        }
        let inside = -outline.signed_area() * if mesh.is_unfolded() { 2.0 } else { 1.0 };
        m.area_off = m.area_off.max(((mesh.area() - inside) / inside).abs());
        meshes.push(mesh.clone());
    }

    // The garment sewn: every vertex of a sewn edge has its mate, at the same fraction.
    let mut sewing = Sewing::new();
    sew(&sew_pieces, &meshes, seams, &mut sewing);
    let what = format!("{name} {size}");
    m.sewn = check_sewing(&sew_pieces, &meshes, seams, &sewing, &what);
    m.seams = seams.len();
    m.twins = seams.iter().filter(|s| s.sides[1].twin).count();
    assert_eq!(sewing.vertices as usize, m.vertices, "{what}: vertices");
    // The same bytes from buffers that held the garment.
    let mut again = sewing.clone();
    sew(&sew_pieces, &meshes, seams, &mut again);
    assert_eq!(
        sew_common::bytes(&again),
        sew_common::bytes(&sewing),
        "{what}: the buffers show"
    );
    m.under_20 /= m.angles;
    m.under_30 /= m.angles;
    m
}

#[test]
fn every_piece_of_the_reference_garments_has_its_mesh() {
    let mut ws = MeshWorkspace::new();
    let mut table = String::new();
    for (name, json) in GARMENTS {
        for size in SIZES {
            let m = measure(name, size, json, &mut ws);
            writeln!(
                table,
                "{name:16} {size}: {} pieces, {:6} vertices, {:6} triangles, smallest angle \
                 {:5.1}, under 20: {:.3}%, under 30: {:.3}%, shortest side {:.2} mm, lips {}, \
                 stretches under 5 mm {} (shortest {:.2}), outline off the border {:.2} mm, \
                 area off {:.1e}, welds {} ({} pairs of vertices), darts up to {:.1} mm wide; \
                 {} seams ({} on the centre), {} pairs ({} of open centres), {} cords, {} \
                 corners (a vertex in {} pairs at most), sewn segments {:.1}-{:.1} mm",
                m.pieces,
                m.vertices,
                m.triangles,
                m.min_deg,
                100.0 * m.under_20,
                100.0 * m.under_30,
                m.short_mm,
                m.lips,
                m.short_edges,
                m.shortest_edge_mm,
                m.off_mm,
                m.area_off,
                m.welds,
                m.welded,
                m.lips_apart_mm,
                m.seams,
                m.twins,
                m.sewn.pairs,
                m.sewn.open,
                m.sewn.cords,
                m.sewn.corners,
                m.sewn.most,
                m.sewn.shortest_mm,
                m.sewn.longest_mm,
            )
            .expect("a string");
            assert!(
                m.seams == 0 || m.sewn.pairs > 0,
                "{name} {size}: {} seams and no pair",
                m.seams
            );
            assert!(
                m.under_20 <= UNDER_20_MAX,
                "{name} {size}: {:.2}% of the angles under 20 degrees",
                100.0 * m.under_20
            );
            // What was measured (2026-11-22): no angle under 30 degrees on a garment without
            // gathers, none under 25 on the others; no side under 6 mm (the clearance of the
            // lattice).
            assert!(
                m.min_deg >= MIN_DEG,
                "{name} {size}: an angle of {:.1}",
                m.min_deg
            );
            assert!(
                m.short_mm >= SHORT_MM,
                "{name} {size}: a side of {:.2} mm",
                m.short_mm
            );
            assert!(
                m.off_mm <= OFF_MM,
                "{name} {size}: the outline is {:.2} mm off",
                m.off_mm
            );
            assert!(
                m.area_off <= AREA_OFF,
                "{name} {size}: area off by {:.1e}",
                m.area_off
            );
            if name == "abito" && size == 44 {
                // The plan reckoned 12 thousand vertices for the dress at 10 mm (measured:
                // 11,894); at 15 mm (D77) the count goes as 1/step² (measured: 5,401).
                assert!(
                    (5_000..6_000).contains(&m.vertices),
                    "abito 44: {} vertices",
                    m.vertices
                );
            }
        }
    }
    println!("{table}");
}
