//! What the whole flattening of a piece allocates (M2-T15; CONTRIBUTING.md: no allocation in the
//! frame loop; plan M2, deviation 8: `faer` may allocate in the frames in which a piece
//! changes). On the two pieces of the reference bodice, with a job that has already seen
//! both:
//!
//! - the same triangles again, on the same positions or on others, from the conformal map
//!   or from the flattening it had (a warm start), all at once or a unit of work per call,
//!   and the copy of the result into a piece that has held one: nothing, neither in our
//!   buffers nor inside `faer`;
//! - a piece with other triangles: only what `faer` allocates to analyse the structure of
//!   its matrices: the conformal one and the rigid one at the start, the one of the
//!   settling (M3-T13b) at its first unit. The blocks are counted and pinned from above;
//! - the same triangles with the centre kept straight (the fold, M3-T13): nothing. The rod
//!   of the rim goes through the same vertices with the fold and without (M3-T30a), so
//!   the matrices have the same entries. Then again with the line, from what the job has:
//!   nothing.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#[path = "../../../tests/alloc/alone.rs"]
mod alone;
#[allow(dead_code)]
#[path = "../examples/make_golden.rs"]
mod make_golden;

use glam::{DVec2, DVec3};
use make_golden::{Garment, golden_dir, replay};
use mou_core::{Document, Engine};
use mou_pattern::flatten::{FlatPiece, FlatShape, FlattenJob};
use mou_pattern::piece::{PieceMesh, PieceWorkspace, extract};

fn heap() -> (u64, u64) {
    let stats = dhat::HeapStats::get();
    (stats.total_blocks, stats.total_bytes)
}

/// Most blocks allocated to analyse one piece. Measured: 14 for each of the two pieces,
/// 7 per matrix (the ordering, the elimination tree and the structure of the factor inside
/// `faer`, and the scratch memory of the factorisation, which is ours to keep).
const ANALYSIS_BLOCKS: u64 = 24;

/// Most blocks allocated by the first unit of the settling of a piece with new triangles,
/// which analyses the matrix of its Newton steps (M3-T13b). Measured: 7, as for the other
/// two.
const SETTLING_BLOCKS: u64 = 12;

/// A piece of the reference bodice: its mesh, where its vertices are on the body and on a
/// body that is not the same, and its rim arc along the centre of the body.
struct Piece {
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    other: Vec<DVec3>,
    centre: [u32; 1],
}

/// The two pieces of the reference bodice.
fn bodice_pieces() -> Vec<Piece> {
    let path = golden_dir()
        .join(Garment::Bodice.dir())
        .join("project.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let doc: Document = serde_json::from_str(&text).expect("a document");
    let mut engine = Engine::new();
    replay(&mut engine, &doc);
    engine.process();
    while engine.curves_pending() > 0 {
        engine.process();
    }
    engine.process();
    let scene = engine.scene();
    let cut = scene.pieces.mesh().expect("the cut of the current lines");
    let body = &scene.body;

    let mut pieces = Vec::new();
    let mut piece_ws = PieceWorkspace::new();
    for p in doc.pieces.iter() {
        let seed = body.surface_point(p.seed).expect("a seed on the body");
        let region = cut.region_at(seed).expect("a region under the seed");
        let mut mesh = PieceMesh::new();
        assert_eq!(extract(cut, region, &mut piece_ws, &mut mesh), Ok(()));
        let mut pos = Vec::new();
        mesh.positions(body.topology(), body.positions(), &mut pos);
        // The same piece on a body that is not the same: wider, taller.
        let other = pos
            .iter()
            .map(|p| DVec3::new(1.04 * p.x, 1.02 * p.y, 1.05 * p.z))
            .collect();
        // The centre front, or the centre back: the arc on the plane of symmetry.
        let centre = (0..mesh.rim_arcs.len())
            .find(|&arc| {
                mesh.arc_vertices(arc)
                    .all(|v| pos[v as usize].x.abs() < 1.0)
            })
            .expect("a half garment has a centre");
        let centre = [u32::try_from(centre).expect("few arcs")];
        pieces.push(Piece {
            mesh,
            pos,
            other,
            centre,
        });
    }
    assert_eq!(pieces.len(), 2);
    pieces
}

// One story, told in order: the counts of each part read against those of the part before.
fn main() {
    alone::run(the_flattening_allocates_only_to_analyse_a_new_piece);
}

#[allow(clippy::too_many_lines)]
fn the_flattening_allocates_only_to_analyse_a_new_piece() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let pieces = bodice_pieces();

    let mut job = FlattenJob::new();
    // The flattening each piece had, to start the next one from.
    let mut had: Vec<Vec<DVec2>> = Vec::new();
    // Warm-up: the buffers grow to the larger of the two.
    for Piece {
        mesh,
        pos,
        other,
        centre,
    } in &pieces
    {
        let before = heap();
        let shape = FlatShape { straight: centre };
        assert_eq!(job.start_shaped(mesh, pos, None, shape), Ok(()));
        assert!(job.advance(u32::MAX));
        for positions in [pos, other] {
            assert_eq!(job.start(mesh, positions, None), Ok(()));
            assert!(job.advance(u32::MAX));
        }
        let after = heap();
        println!(
            "first flattening of {} triangles: {} blocks, {} bytes (ours and of faer)",
            mesh.topo.face_count(),
            after.0 - before.0,
            after.1 - before.1
        );
        had.push(job.flat().uv.clone());
    }

    // A copy of the result, as the engine keeps one per piece: grown to the larger piece.
    let mut copy = FlatPiece::default();
    for Piece { mesh, pos, .. } in &pieces {
        assert_eq!(job.start(mesh, pos, None), Ok(()));
        assert!(job.advance(u32::MAX));
        copy.clone_from(job.flat());
        // The job keeps a copy of its own to start again from.
        assert_eq!(job.restart(mesh, pos), Ok(()));
    }

    let mut total = 0.0;
    let mut steps = 0;
    for round in 0..10 {
        for (piece, had) in pieces.iter().zip(&had) {
            let Piece {
                mesh,
                pos,
                other,
                centre,
            } = piece;
            // Another piece than the last one: the two structures are analysed.
            let before = heap();
            assert_eq!(job.start(mesh, pos, None), Ok(()));
            let analysed = heap();
            assert!(!job.stats().reused_structure);
            let blocks = analysed.0 - before.0;
            if round == 0 {
                println!(
                    "new piece of {} triangles, buffers grown: {blocks} blocks, {} bytes inside \
                     faer",
                    mesh.topo.face_count(),
                    analysed.1 - before.1
                );
            }
            assert!(
                (1..=ANALYSIS_BLOCKS).contains(&blocks),
                "round {round}: {blocks} blocks to analyse a piece"
            );
            // To the preview, a unit at a time: nothing. Then to where the piece settles:
            // the first unit of the settling of a new piece analyses the third matrix,
            // the one of the Newton steps (only a piece that gets that far pays for it).
            let before = heap();
            while !job.preview(1) {}
            assert_eq!(
                heap().0 - before.0,
                0,
                "round {round}: blocks to the preview"
            );
            while !job.advance(1) {}
            assert!(job.stats().settled && job.stats().settle_units > 0);
            let settling = heap().0 - before.0;
            assert!(
                (1..=SETTLING_BLOCKS).contains(&settling),
                "round {round}: {settling} blocks to analyse the settling of a piece"
            );
            steps += job.stats().iterations;
            // Then the same piece on other positions, from the conformal map and from
            // the flattening it had, all the way to where it settles: nothing.
            let before = heap();
            for (positions, warm) in [(other, None), (pos, Some(had)), (other, Some(had))] {
                assert_eq!(job.start(mesh, positions, warm.map(Vec::as_slice)), Ok(()));
                assert!(job.stats().reused_structure);
                assert_eq!(job.stats().warm, warm.is_some());
                while !job.advance(3) {}
                steps += job.stats().iterations;
                total += job.flat().uv[0].length() + f64::from(job.flat().tight);
            }
            // And from the flattening the job itself has, copied out when done.
            assert_eq!(job.restart(mesh, pos), Ok(()));
            assert!(job.stats().warm && job.stats().reused_structure);
            while !job.advance(5) {}
            copy.clone_from(job.flat());
            assert_eq!(
                heap().0 - before.0,
                0,
                "round {round}: blocks allocated by the flattening of the same triangles"
            );
            // With the centre kept straight, the fold: the rim is held beyond its two ends,
            // which is on the diagonal of the matrix, and its rod goes through the vertices
            // it went through without the fold: the same structure, and nothing allocated.
            let before = heap();
            let shape = FlatShape { straight: centre };
            assert_eq!(job.start_shaped(mesh, other, None, shape), Ok(()));
            assert!(job.stats().straight > 0 && job.stats().fold_ends == 2);
            assert!(job.stats().reused_structure, "round {round}");
            while !job.advance(2) {}
            assert_eq!(
                heap().0 - before.0,
                0,
                "round {round}: blocks allocated by the flattening of the piece on the fold"
            );
            // And again from what the job has, which keeps the line: nothing.
            let before = heap();
            assert_eq!(job.restart(mesh, pos), Ok(()));
            assert!(job.stats().warm && job.stats().straight > 0);
            assert!(job.stats().reused_structure && job.stats().fold_ends == 2);
            while !job.advance(4) {}
            steps += job.stats().iterations;
            copy.clone_from(job.flat());
            assert_eq!(
                heap().0 - before.0,
                0,
                "round {round}: blocks allocated by the flattening of the same piece on the fold"
            );
        }
    }
    assert!(total > 0.0 && steps > 1000, "{steps} steps");
}
