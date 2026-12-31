//! What a flounce allocates with buffers that have held one (M8; CONTRIBUTING.md: reused buffers): its
//! pairs, the directions it leaves its line in and its pose, nothing.
//!
//! A test binary of its own with a single test: dhat's global allocator counts every block
//! allocated by the process, so nothing else may run concurrently.

#![allow(clippy::cast_precision_loss)]

#[path = "../../../tests/alloc/alone.rs"]
mod alone;

use glam::{DVec2, DVec3};
use mou_pattern::flounce::{FlounceInput, FlouncePiece, flounce};
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::Place;
use mou_sim::cpu::NoCollider;
use mou_sim::flounce::{
    Beside, FlounceInput3, FlouncePose, FlounceWorkspace, leave, place_flounce,
};
use mou_sim::mesh::{Diagonals, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece, segments};
use mou_sim::place::Placed;
use mou_sim::sew::{Attach, SewPiece, Sewing, sew_attached};

const STEP_MM: f64 = 15.0;

fn main() {
    alone::run(a_flounce_made_again_allocates_nothing);
}

fn a_flounce_made_again_allocates_nothing() {
    let _profiler = dhat::Profiler::builder().testing().build();
    let mut piece = FlouncePiece::new();
    let input = FlounceInput {
        stretches_mm: &[600.0],
        closed: false,
        tapered: [false; 2],
        depth_mm: 80.0,
        fullness: 2.0,
        sheet_mm: DVec2::new(811.0, 1159.0),
    };
    flounce(&input, &mut piece).expect("a flounce");
    let part = piece.parts()[0].clone();
    let mut outline = PatternPiece::new();
    piece.outline(0, &mut outline);
    let n = segments(part.len_mm, STEP_MM);
    let outer = segments(part.angle * (piece.radius_mm + piece.depth_mm), STEP_MM);
    let mut mesh = SimMesh::new();
    let input = MeshInput {
        piece: &outline,
        counts: &[n, 5, outer, 5],
        centre: &[],
        grain: GRAIN_UP,
        step_mm: STEP_MM,
        diagonals: Diagonals::Alternate,
    };
    mesh_piece(&input, &mut MeshWorkspace::new(), &mut mesh).expect("a mesh");
    let line: Vec<DVec3> = (0..=n)
        .map(|k| DVec3::new(15.0 * f64::from(k), 6.0 * f64::from(k % 7), 0.0))
        .collect();
    let beside: Vec<Beside> = (line.windows(2))
        .map(|w| Beside::of(w[0], w[1], w[0] + DVec3::Y * 40.0).expect("a triangle"))
        .collect();

    // The ring sewn to another like it, by the inner edges.
    let sewn = SewPiece {
        outline: &outline,
        centre: &[],
        gather: &[],
        copy: true,
    };
    let on = [Attach {
        piece: 1,
        edge: 0,
        to_piece: 0,
        to_edge: 0,
        to_place: Place::default(),
        first: 0,
        reversed: false,
    }];
    let (pieces, meshes) = ([sewn, sewn], [&mesh, &mesh]);
    let mut sewing = Sewing::new();
    let (mut work, mut leaves) = (Vec::new(), Vec::new());
    let (mut ws, mut placed) = (FlounceWorkspace::new(), Placed::default());
    let mut all = || {
        sew_attached(&pieces, &meshes, &[], &on, &mut sewing);
        assert_eq!(sewing.pairs, 2 * (n + 1));
        for pose in [FlouncePose::Beyond, FlouncePose::Fin { lean_deg: 30.0 }] {
            leave(pose, &line, &beside, (false, 80.0), &mut work, &mut leaves);
            let input = FlounceInput3 {
                mesh: &mesh,
                centre: piece.at(0, 0.0, -piece.radius_mm),
                radius_mm: piece.radius_mm,
                line: &line,
                leaves: &leaves,
            };
            let stats = place_flounce(&input, &NoCollider, &mut ws, &mut placed).expect("a pose");
            assert_eq!(stats.crossed, 0);
        }
    };
    all();
    let grown = dhat::HeapStats::get().total_blocks;
    all();
    assert_eq!(dhat::HeapStats::get().total_blocks, grown);
}
