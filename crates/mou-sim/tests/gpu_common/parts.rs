//! A garment of several pieces from the triangulation (M4-T01) for the tests of the GPU
//! passes: shared by `tests/gpu_normals.rs` (M4-T10) and `tests/gpu_solver.rs` (M4-T13).
//! Needs `mesh_common` in the crate that includes it.

use glam::DVec2;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_sim::cpu::Link;
use mou_sim::mesh::{self, GRAIN_UP, MeshInput, MeshWorkspace, SimMesh, mesh_piece};
use mou_sim::pack::{PackPiece, vertex_bases};

use crate::mesh_common;

/// The lattice these tests were written for, mm: they test the mesher on shapes of
/// their own, not the step of the product (`mou_sim::mesh::STEP_MM`, 15 mm since D77).
pub const STEP_MM: f64 = 10.0;

pub fn p(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

pub fn meshed(piece: &PatternPiece, fold: bool, ws: &mut MeshWorkspace) -> SimMesh {
    let counts: Vec<u32> = piece
        .edges
        .iter()
        .map(|e| mesh::segments(e.len_mm, STEP_MM))
        .collect();
    let centre = [Some(CentreKind::Fold), None, None, None];
    let mut mesh = SimMesh::new();
    mesh_piece(
        &MeshInput {
            piece,
            counts: &counts,
            centre: if fold { &centre } else { &[] },
            grain: GRAIN_UP,
            step_mm: STEP_MM,
            diagonals: mesh::Diagonals::Alternate,
        },
        ws,
        &mut mesh,
    )
    .expect("a mesh");
    mesh
}

/// The garment of `tests/pack.rs`: a waving blob, its mirrored copy, a rectangle on the
/// fold and a plain one, from the triangulation of the pieces (M4-T01), sewn along two
/// sides and with a cord.
pub fn garment_parts() -> (Vec<SimMesh>, Vec<Link>) {
    let mut ws = MeshWorkspace::new();
    let n = 800_u32;
    let point = |k: u32| {
        let a = std::f64::consts::TAU * f64::from(k) / f64::from(n);
        let r = 200.0 * (1.0 + 0.1 * (5.0 * a).sin());
        p(r * a.cos() + 400.0, -r * a.sin() + 400.0)
    };
    let stretches: Vec<Vec<DVec2>> = (0..4)
        .map(|q| (q * n / 4..(q + 1) * n / 4).map(point).collect())
        .collect();
    let blob = meshed(&mesh_common::outline(&stretches), false, &mut ws);
    let mut copy = SimMesh::new();
    blob.write_mirrored(&mut copy);
    let rectangle = mesh_common::outline(&[
        vec![p(0.0, 0.0)],
        vec![p(0.0, 200.0)],
        vec![p(300.0, 200.0)],
        vec![p(300.0, 0.0)],
    ]);
    let folded = meshed(&rectangle, true, &mut ws);
    let plain = meshed(&rectangle, false, &mut ws);
    let meshes = vec![blob, copy, folded, plain];
    let pieces: Vec<PackPiece<'_>> = meshes
        .iter()
        .map(|mesh| PackPiece { mesh, piece: 0 })
        .collect();
    let mut base = Vec::new();
    vertex_bases(&pieces, &mut base).expect("few vertices");
    let mut links = Vec::new();
    for (&a, &b) in meshes[0].edge(0).iter().zip(meshes[1].edge(0)) {
        links.push(Link {
            a: base[0] + a,
            b: base[1] + b,
            rest0: 30.0,
            rest1: 0.0,
        });
    }
    for (&a, &b) in meshes[3].edge(2).iter().zip(meshes[2].edge(2).iter().rev()) {
        links.push(Link {
            a: base[3] + a,
            b: base[2] + b,
            rest0: 30.0,
            rest1: 0.0,
        });
    }
    for pair in meshes[3].edge(1).windows(2) {
        links.push(Link {
            a: base[3] + pair[0],
            b: base[3] + pair[1],
            rest0: 10.0,
            rest1: 5.0,
        });
    }
    (meshes, links)
}
