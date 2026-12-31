//! The neighbours on the lattice the renderer draws the garment with (`scene::smooth`, D204):
//! on sheets made by hand, whatever their size and cut, and on nothing.
#![cfg(not(target_arch = "wasm32"))]

use mou_core::scene::smooth::{AROUND_NONE, Around, AroundWork};
use mou_sim::pack::{Garment, RestVertex};
use proptest::prelude::*;

const STEP: f32 = 15.0;
/// Where the eight are, in steps, in the order of [`Around`].
const PLACES: [[f32; 2]; 8] = [
    [1.0, 0.0],
    [-1.0, 0.0],
    [0.0, 1.0],
    [0.0, -1.0],
    [1.0, 1.0],
    [1.0, -1.0],
    [-1.0, 1.0],
    [-1.0, -1.0],
];

/// What `write` reads of a garment, for the vertices `uv` and the triangles `indices`.
fn garment(uv: &[[f32; 2]], indices: &[u32]) -> Garment {
    let mut out = Garment::default();
    out.rest.extend(uv.iter().map(|&uv| RestVertex {
        uv,
        piece: 0,
        twin: 0,
    }));
    out.indices.extend_from_slice(indices);
    out.vert_tri_offsets.push(0);
    for v in 0..uv.len() {
        let corners = (0..indices.len()).filter(|&c| indices[c] as usize == v);
        out.vert_tri_entries
            .extend(corners.map(|c| u32::try_from(c).expect("few corners")));
        let end = u32::try_from(out.vert_tri_entries.len()).expect("few corners");
        out.vert_tri_offsets.push(end);
    }
    out
}

/// A sheet of `nx × ny` squares of the lattice from `at`, cut like a chessboard or all one way.
#[allow(clippy::cast_precision_loss)]
fn sheet(nx: u32, ny: u32, at: [f32; 2], chessboard: bool) -> (Vec<[f32; 2]>, Vec<u32>) {
    let mut uv = Vec::new();
    for j in 0..=ny {
        uv.extend((0..=nx).map(|i| [at[0] + i as f32 * STEP, at[1] + j as f32 * STEP]));
    }
    let mut indices = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            let a = j * (nx + 1) + i;
            let [b, c, d] = [a + 1, a + nx + 2, a + nx + 1];
            indices.extend(if chessboard && (i + j) % 2 == 1 {
                [a, b, d, b, c, d]
            } else {
                [a, b, c, a, c, d]
            });
        }
    }
    (uv, indices)
}

fn around(garment: &Garment) -> Vec<Around> {
    let mut out = vec![[7; 8]; 3];
    AroundWork::default().write(garment, STEP, &mut out);
    out
}

proptest! {
    /// Every node inside a sheet has its eight neighbours, each in its place; every other
    /// vertex is on the border and says so. The second garment of the same buffers is as the
    /// first.
    #[test]
    fn a_node_inside_has_its_eight_neighbours(
        nx in 1_u32..9,
        ny in 1_u32..9,
        x in -900.0_f32..900.0,
        y in -900.0_f32..900.0,
        chessboard: bool,
    ) {
        let (uv, indices) = sheet(nx, ny, [x, y], chessboard);
        let garment = garment(&uv, &indices);
        let found = around(&garment);
        prop_assert_eq!(found.len(), uv.len());
        for (v, around) in found.iter().enumerate() {
            let v32 = u32::try_from(v).expect("few vertices");
            let (i, j) = (v32 % (nx + 1), v32 / (nx + 1));
            if i == 0 || j == 0 || i == nx || j == ny {
                prop_assert_eq!(*around, [AROUND_NONE, 1, 0, 0, 0, 0, 0, 0]);
                continue;
            }
            for (&w, place) in around.iter().zip(PLACES) {
                for k in 0..2 {
                    let off = uv[w as usize][k] - uv[v][k] - place[k] * STEP;
                    prop_assert!(off.abs() < 0.01, "vertex {} to {}: {}", v, w, off);
                }
            }
        }
        let mut again = found.clone();
        let mut work = AroundWork::default();
        work.write(&garment, STEP, &mut again);
        work.write(&garment, STEP, &mut again);
        prop_assert_eq!(again, found);
    }
}

/// A node with a neighbour off its place (the band that joins the lattice to a curved border)
/// is inside but not on the lattice; so are the nodes that have it for a neighbour.
#[test]
fn a_node_off_the_lattice_has_no_neighbours() {
    let (mut uv, indices) = sheet(6, 6, [0.0, 0.0], true);
    let moved = 3 * 7 + 3;
    uv[moved][0] += 1.0;
    let found = around(&garment(&uv, &indices));
    for (i, j) in (1..6).flat_map(|i| (1..6).map(move |j| (i, j))) {
        let near = usize::abs_diff(i, 3) <= 1 && usize::abs_diff(j, 3) <= 1;
        let row = found[j * 7 + i];
        if near {
            assert_eq!(row, [AROUND_NONE, 0, 0, 0, 0, 0, 0, 0], "{i}, {j}");
        } else {
            assert_ne!(row[0], AROUND_NONE, "{i}, {j}");
        }
    }
}

/// No garment, a vertex in no triangle, one triangle: nothing to be found, nothing breaks.
#[test]
fn nothing_has_no_neighbours() {
    assert_eq!(around(&garment(&[], &[])), Vec::<Around>::new());
    let uv = [[0.0, 0.0], [STEP, 0.0], [0.0, STEP], [90.0, 90.0]];
    let found = around(&garment(&uv, &[0, 1, 2]));
    assert!(found.iter().all(|row| row[0] == AROUND_NONE));
    assert_eq!(found[..3], [[AROUND_NONE, 1, 0, 0, 0, 0, 0, 0]; 3]);
}
