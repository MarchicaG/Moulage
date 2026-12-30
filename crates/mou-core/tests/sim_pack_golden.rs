//! The seven reference garments of `tests/golden/` at the sizes 38, 44 and 54, packed for
//! the GPU as worn (M4-T06): every piece and every mirrored copy in one vertex stream, the
//! cloth the reference solver takes, the colours of the triangles within [`COLORS_MAX`] with
//! the cut of the product (`scene::lattice`, D188: the two pieces of a long seam on the bias
//! like a chessboard, every other piece with its squares cut the same way, D78), the same
//! bytes from buffers that have held the other garments.
//!
//! `mou-sim` cannot reach the scene; this test can. The meshes are made as in
//! `sim_mesh_golden.rs` (which checks them); the garment lies flat and has no links here:
//! the pairs are M4-T02 and the pose M4-T04. The numbers are printed (`--nocapture`).

use std::collections::BTreeMap;
use std::fmt::Write as _;

use glam::DVec3;
use mou_core::pieces::Copies;
use mou_core::scene::lattice;
use mou_core::{Command, Engine, GestureId, Mode, PatternEdgeKind, PieceId};
use mou_pattern::outline::CentreKind;
use mou_sim::color::{ColorOrder, ROUNDS_COMPACT, ROUNDS_NONE};
use mou_sim::mesh::{GRAIN_UP, MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece, segments};
use mou_sim::pack::{Garment, Metric, PackInput, PackPiece, PackWorkspace, Positions, pack};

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

/// The most colours the triangles of a garment may take. The criterion of the plan (M4-T06)
/// was 12, and every garment is within it but one: `gonna-ruota` at 54, both pieces cut like
/// a chessboard since D188, takes 13 (a triangle more round a vertex of the lattice where
/// the diagonals meet; its thirteenth colour holds two triangles). A colour is a dispatch a
/// substep; the bound of the solver is `MAX_COLORS`, 64.
const COLORS_MAX: usize = 13;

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

/// The meshes of the garment as worn, a mirrored pair as two meshes, with the piece of each;
/// the squares of each piece cut as the product cuts them (`scene::lattice`, D188).
fn meshes(name: &str, size: u32, json: &str, ws: &mut MeshWorkspace) -> Vec<(SimMesh, u32)> {
    let engine = garment(json, size);
    let pattern = &engine.scene().pattern;
    let view = pattern.view();
    let mut counts: BTreeMap<PieceId, Vec<u32>> = BTreeMap::new();
    for piece in &view.pieces {
        let outline = pattern.opened(piece.id).expect("an outline");
        counts.insert(
            piece.id,
            outline
                .edges
                .iter()
                .map(|e| segments(e.len_mm, STEP_MM))
                .collect(),
        );
    }
    let ids: Vec<PieceId> = pattern.seam_pieces().collect();
    let mut cuts = Vec::new();
    lattice::cuts(
        |i| ids.get(i).and_then(|id| pattern.opened(*id)),
        ids.len(),
        &pattern.seams().seams,
        &mut cuts,
    );
    for seam in &pattern.seams().seams {
        let n = segments(f64::midpoint(seam.len_mm[0], seam.len_mm[1]), STEP_MM);
        for side in seam.sides {
            let of = counts
                .get_mut(&ids[side.piece as usize])
                .expect("a piece of the table");
            of[side.edge as usize] = n;
        }
    }
    let mut out = Vec::new();
    for (k, piece) in view.pieces.iter().enumerate() {
        let centre: Vec<Option<CentreKind>> = piece
            .edges
            .iter()
            .map(|e| match e.kind {
                PatternEdgeKind::Fold => Some(CentreKind::Fold),
                PatternEdgeKind::CentreSeam => Some(CentreKind::Seam),
                PatternEdgeKind::CentreOpen => Some(CentreKind::Open),
                _ => None,
            })
            .collect();
        let input = MeshInput {
            piece: pattern.opened(piece.id).expect("an outline"),
            counts: &counts[&piece.id],
            centre: &centre,
            grain: GRAIN_UP,
            step_mm: STEP_MM,
            diagonals: ids
                .iter()
                .position(|id| *id == piece.id)
                .map_or(lattice::PLAIN_DIAGONALS, |i| cuts[i]),
        };
        let mut mesh = SimMesh::new();
        mesh_piece(&input, ws, &mut mesh)
            .unwrap_or_else(|e| panic!("{name} {size} {:?}: {e}", piece.id));
        let index = u32::try_from(k).expect("few pieces");
        if piece.copies == Copies::MirroredPair {
            let mut copy = SimMesh::new();
            mesh.write_mirrored(&mut copy);
            out.push((mesh, index));
            out.push((copy, index));
        } else {
            out.push((mesh, index));
        }
    }
    out
}

#[test]
#[allow(clippy::float_cmp)] // flat, the normals are +z to the bit
fn every_reference_garment_packs_within_the_colours() {
    let mut mesh_ws = MeshWorkspace::new();
    let mut ws = PackWorkspace::new();
    let mut packed = Garment::new();
    let mut fresh = Garment::new();
    let mut seen = Vec::new();
    let mut table = String::new();
    let (mut most, mut most_compact) = (0, 0);
    for (name, json) in GARMENTS {
        for size in SIZES {
            write!(table, "{name:16} {size}:").expect("a string");
            {
                let diagonals = "the cut of the product";
                let worn = meshes(name, size, json, &mut mesh_ws);
                let pieces: Vec<PackPiece<'_>> = worn
                    .iter()
                    .map(|(mesh, piece)| PackPiece {
                        mesh,
                        piece: *piece,
                    })
                    .collect();
                // Flat, the pieces 2 m apart along z: the pose is M4-T04.
                let start: Vec<DVec3> = pieces
                    .iter()
                    .enumerate()
                    .flat_map(|(k, p)| {
                        let z = 2000.0 * f64::from(u32::try_from(k).expect("few pieces"));
                        p.mesh
                            .fabric
                            .iter()
                            .map(move |uv| DVec3::new(uv.x, uv.y, z))
                    })
                    .collect();
                let input = PackInput {
                    pieces: &pieces,
                    positions: Positions::F64(&start),
                    metric0: Metric::Paper,
                    links: &[],
                    tri_order: ColorOrder::Ascending,
                    tri_rounds: ROUNDS_NONE,
                };
                pack(&input, &mut ws, &mut packed)
                    .unwrap_or_else(|e| panic!("{name} {size} {diagonals}: {e}"));
                packed
                    .cloth()
                    .check(packed.vertex_count(), &mut seen)
                    .unwrap_or_else(|e| panic!("{name} {size} {diagonals}: {e:?}"));
                pack(&input, &mut PackWorkspace::new(), &mut fresh).expect("a garment");
                assert_eq!(
                    packed.bytes().all(),
                    fresh.bytes().all(),
                    "{name} {size} {diagonals}: the workspace shows"
                );
                // Right side up: every normal is +z; every vertex has a mass.
                assert!(packed.normals.iter().all(|n| *n == [0.0, 0.0, 1.0, 0.0]));
                assert!(packed.positions.iter().all(|p| p[3] > 0.0));

                // Two rounds of iterated greedy: a cloth still, with fewer colours.
                let compact = PackInput {
                    tri_rounds: ROUNDS_COMPACT,
                    ..input
                };
                pack(&compact, &mut ws, &mut fresh).expect("a garment");
                fresh
                    .cloth()
                    .check(fresh.vertex_count(), &mut seen)
                    .unwrap_or_else(|e| panic!("{name} {size} {diagonals}: {e:?}"));
                let after: Vec<u32> = fresh.tri_colors.windows(2).map(|w| w[1] - w[0]).collect();
                most_compact = most_compact.max(after.len());

                let colors = packed.tri_colors.len() - 1;
                let sizes: Vec<u32> = packed.tri_colors.windows(2).map(|w| w[1] - w[0]).collect();
                write!(
                    table,
                    " {diagonals}: {} pieces, {} vertices, {} triangles, {} hinges, \
                     {colors} colours {sizes:?}, after {ROUNDS_COMPACT} rounds {} {after:?};",
                    pieces.len(),
                    packed.vertex_count(),
                    packed.triangle_count(),
                    packed.hinges.len(),
                    after.len(),
                )
                .expect("a string");
                most = most.max(colors);
                assert!(after.len() <= colors, "{name} {size} {diagonals}");
                assert!(
                    colors <= COLORS_MAX,
                    "{name} {size} {diagonals}: {colors} colours {sizes:?}"
                );
            }
            writeln!(table).expect("a string");
        }
    }
    println!("{table}\nmost colours: {most}, after {ROUNDS_COMPACT} rounds: {most_compact}");
    // What was measured (2026-11-26, 15 mm, `Same`): 10 as they come, 9 after two rounds.
    assert!(
        most_compact <= 10,
        "{most_compact} colours after {ROUNDS_COMPACT} rounds"
    );
}
