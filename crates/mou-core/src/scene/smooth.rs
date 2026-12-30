//! Which vertices of the garment are around each on the lattice of its piece, so that the
//! renderer can draw the cloth rounder than its triangles (D204). For the renderer alone: the
//! solver never sees any of this and the garment falls as it did.
//!
//! # Why
//!
//! The profile of a skirt at rest showed a ripple of about half a millimetre, 3 to 5 cm long,
//! on the side where a fold crosses the columns of the lattice; where the lattice runs along
//! the fold (beside the side seam, on the full bias) it was straight. Measured on the wheel
//! skirt and the dress at 44 it is two things, both of the lattice of 15 mm and neither of the
//! cloth:
//!
//! - **the chords.** The outline of a fold is a chain of sides of triangles, which goes along a
//!   column and then crosses to the next: at the crossings it stands on the crest, between them
//!   up to `h²/8R` off it (0.6 mm for a fold of 50 mm of radius);
//! - **the chessboard.** Cut like a chessboard (D188) the nodes with eight neighbours stand off
//!   the cloth on the outside of a bend and those with four on the inside, by about a twentieth
//!   of `h²` times the curvature (0.2 to 0.45 mm in the mean): of the hinges of the bending the
//!   ones along the threads all read the curvature at the nodes with four.
//!
//! And a third, in the shade: a tight fold on the bias, beside the side seams under the hips, had
//! a row of ripples down it, one per node, that are not in the nodes (`tests/bias_fold.rs`).
//!
//! `cloth_smooth.wgsl` says what is done with the neighbours.
//!
//! # What the renderer gets
//!
//! One [`Around`] per vertex: the eight neighbours of a node that has them all, one step away
//! on the paper along the threads and across. A vertex without (near the border, or on it) says
//! only which of the two it is: a side of a triangle with both ends on the border is drawn
//! straight, so that the two sides of a seam still meet.
//!
//! # Cost
//!
//! Two walks over the triangles round each vertex, when the garment is packed. Nothing is
//! allocated once the buffers have grown.

use mou_sim::pack::Garment;

/// The neighbours of a vertex: one step more and one less along the weft, one more and one
/// less along the warp, then more-more, more-less, less-more, less-less (weft first). Without
/// all eight: [`AROUND_NONE`], then 1 on the border of the piece and 0 inside, then zeros. The
/// bytes of `mou_render::ClothAround`.
pub type Around = [u32; 8];
/// See [`Around`].
pub const AROUND_NONE: u32 = u32::MAX;

/// How far from its place on the paper a neighbour may be, as a share of the step: the nodes are
/// exact in `f64` and the paper of the garment is `f32`.
const OFF_PLACE: f32 = 1e-3;

/// The buffers of [`AroundWork::write`].
#[derive(Debug, Default)]
pub struct AroundWork {
    /// Per vertex the neighbours along the threads, in the order of [`Around`]; [`AROUND_NONE`]
    /// where there is none.
    along: Vec<[u32; 4]>,
    /// The other ends of the sides of the triangles round one vertex.
    ring: Vec<u32>,
}

impl AroundWork {
    /// Writes in `out` one element per vertex of `garment`, whose lattice has the step
    /// `step_mm`.
    pub fn write(&mut self, garment: &Garment, step_mm: f32, out: &mut Vec<Around>) {
        self.along.clear();
        out.clear();
        for (v, rest) in garment.rest.iter().enumerate() {
            let triangles = self.ring_of(garment, v);
            // Inside the piece the triangles go all the way round: as many as the neighbours.
            let border = self.ring.len() != triangles;
            out.push([AROUND_NONE, u32::from(border), 0, 0, 0, 0, 0, 0]);
            let at = |[weft, warp]: [f32; 2]| {
                let near = |&&w: &&u32| {
                    let uv = garment.rest[w as usize].uv;
                    (uv[0] - rest.uv[0] - weft * step_mm).abs() <= OFF_PLACE * step_mm
                        && (uv[1] - rest.uv[1] - warp * step_mm).abs() <= OFF_PLACE * step_mm
                };
                self.ring.iter().find(near).copied().unwrap_or(AROUND_NONE)
            };
            let along = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]].map(at);
            self.along.push(along);
        }
        for (v, out) in out.iter_mut().enumerate() {
            let [more, less, up, down] = self.along[v];
            // Across: the neighbour along the warp of the neighbour along the weft. In a
            // lattice cut like a chessboard half of the nodes have no side that way.
            let warp_of = |w: u32| {
                self.along
                    .get(w as usize)
                    .map_or([AROUND_NONE; 2], |a| [a[2], a[3]])
            };
            let ([a, b], [c, d]) = (warp_of(more), warp_of(less));
            let around = [more, less, up, down, a, b, c, d];
            if !around.contains(&AROUND_NONE) {
                *out = around;
            }
        }
    }

    /// Writes in `ring` the vertices with a side to `v`, each once; how many triangles `v` has.
    fn ring_of(&mut self, garment: &Garment, v: usize) -> usize {
        let row = garment.vert_tri_offsets[v] as usize..garment.vert_tri_offsets[v + 1] as usize;
        let triangles = row.len();
        self.ring.clear();
        for &corner in &garment.vert_tri_entries[row] {
            let (t, c) = (corner as usize / 3, corner as usize % 3);
            self.ring
                .extend([1, 2].map(|k| garment.indices[3 * t + (c + k) % 3]));
        }
        self.ring.sort_unstable();
        self.ring.dedup();
        triangles
    }
}
