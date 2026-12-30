//! `sim/sew_abito` (M4-T02, budget 2 ms): the border counts and the sewing of the reference
//! dress of `tests/golden/abito` at size 44 (`mou_sim::sew::edge_counts`, `mou_sim::sew::sew`):
//! six pieces, twelve thousand vertices, fifteen seams, two of them along the centre, with
//! buffers that have already grown. What the garment scene runs after the pieces are meshed
//! (D63), a slice of `scene/drape_build_abito`. The meshes are made once, outside the
//! measure (`sim/mesh_piece_5k` is theirs).
//!
//! `sim/loops_abito` (M4-T06b, budget 2 ms): the closed loops of free border of the same
//! dress, sewn (`mou_sim::sew::loops`): neckline, two armholes and hem, through the seams and
//! the centres. The next slice of the same build; reading the classes from the pose
//! (`Loops::classify`) walks the loops once more and is not measured apart.

#[allow(dead_code)]
#[path = "../../crates/mou-sim/tests/sew_common/mod.rs"]
mod sew_common;

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use mou_core::pieces::Copies;
use mou_core::{Command, Engine, GestureId, Mode, PatternEdgeKind, PieceId};
use mou_pattern::outline::CentreKind;
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, STEP_MM, SimMesh, mesh_piece};
use mou_sim::sew::{EdgeCounts, Loops, SewPiece, Sewing, edge_counts, loops, sew};

const SIZE: u32 = 44;

/// The dress at its size, in the pattern mode, settled.
fn dress() -> Engine {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/golden/abito/project.json");
    let json = std::fs::read_to_string(&path).expect("the golden dress");
    let mut engine = Engine::new();
    engine.submit(Command::LoadDocument { json });
    engine.process();
    engine.submit(Command::ApplySize {
        size: SIZE,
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

fn sew_abito(c: &mut Criterion) {
    let engine = dress();
    let pattern = &engine.scene().pattern;
    let view = pattern.view();
    let ids: Vec<PieceId> = pattern.seam_pieces().collect();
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
    let pieces: Vec<SewPiece<'_>> = (0..ids.len())
        .map(|i| SewPiece {
            outline: pattern.opened(ids[i]).expect("an outline"),
            centre: &centres[i],
            gather: &[],
            copy: views[i].copies == Copies::MirroredPair,
        })
        .collect();
    let seams = &pattern.seams().seams;

    let mut counts = EdgeCounts::new();
    edge_counts(&pieces, seams, STEP_MM, &mut counts);
    let mut ws = MeshWorkspace::new();
    let meshes: Vec<SimMesh> = pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let mut mesh = SimMesh::new();
            let input = MeshInput {
                piece: piece.outline,
                counts: counts.of(i),
                centre: piece.centre,
                grain: GRAIN_UP,
                step_mm: STEP_MM,
                diagonals: Diagonals::Same,
            };
            mesh_piece(&input, &mut ws, &mut mesh).expect("a mesh");
            mesh
        })
        .collect();
    let mut sewing = Sewing::new();
    sew(&pieces, &meshes, seams, &mut sewing);

    // Guard: the garment of the name, checked once.
    let sewn = sew_common::check_sewing(&pieces, &meshes, seams, &sewing, "sim/sew_abito");
    assert!(
        (5_000..6_000).contains(&sewing.vertices),
        "sim/sew_abito: {} vertices",
        sewing.vertices
    );
    assert!(
        seams.len() == 15 && (280..360).contains(&sewn.pairs),
        "sim/sew_abito: {} seams, {sewn:?}",
        seams.len()
    );

    let mut group = c.benchmark_group("sim");
    group.bench_function("sew_abito", |b| {
        b.iter(|| {
            edge_counts(black_box(&pieces), black_box(seams), STEP_MM, &mut counts);
            sew(black_box(&pieces), black_box(&meshes), seams, &mut sewing);
            black_box((counts.of(0).len(), sewing.links.len()))
        });
    });

    // Guard: the four loops of the dress, nothing left open.
    let mut found = Loops::new();
    loops(&pieces, &meshes, &sewing, &mut found);
    assert!(
        found.bands.len() == 4 && found.open_chains == 0,
        "sim/loops_abito: {} loops, {} chains left open",
        found.bands.len(),
        found.open_chains
    );
    group.bench_function("loops_abito", |b| {
        b.iter(|| {
            loops(
                black_box(&pieces),
                black_box(&meshes),
                black_box(&sewing),
                &mut found,
            );
            black_box((found.bands.len(), found.vertices.len()))
        });
    });
    group.finish();
}

criterion_group!(benches, sew_abito);
criterion_main!(benches);
