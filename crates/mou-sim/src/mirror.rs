//! A garment that starts as its own mirror image falls as one.
//!
//! # Why
//!
//! Call `M` the map that puts every vertex where the image of its twin is: twins change
//! places and `x` changes sign. A garment that is its own mirror image, on a body that is, under
//! its weight, has `step(M s) = M step(s)`: the states with `M s = s` are kept by the step, and a
//! fall that starts as its own image ends as one. Not so the solver: Gauss–Seidel solves a
//! triangle before its image or after, never with it ([`crate::color`]), and a step leaves the
//! two halves some hundredths of a millimetre apart. Where the even fall is a ridge and not a
//! valley, that grows by itself: the hem of a skirt with a flounce stands in lobes, the back
//! ones slide to one side as soon as they are not exactly alike, and in denim at 44 the two
//! halves end 187 mm apart (`docs/plans/volant-onde-note.md`). No order of solving cures a
//! ridge: what grows must be taken out.
//!
//! `P = (1 + M)/2` is the projection on the states that are their own image: orthogonal, for
//! `M` is a reflection, so `P s` is the even state nearest to `s`. The pass of the mirror
//! ([`crate::cpu::mirror`], `mirror.wgsl`) applies it to places and speeds once at the end of a
//! step. The weight of twins is the same, so the momentum up and down and back and forth is
//! kept, the one across is 0, and the energy of the motion never grows (`|P v| ≤ |v|`). What it
//! takes away in a step is what the order of solving put in: hundredths of a millimetre.
//!
//! A hand that takes the cloth pulls one half only: the pass then stops, until the garment is
//! put on again (`gpu::state::ClothState::hold`).
//!
//! # The twins
//!
//! [`twins`] reads them from the pose the fall starts from, all or none: every vertex must
//! start within [`START_MM`] of the image of exactly one vertex of the piece its own piece
//! faces, the two must name each other, and the sides of their triangles must be as long on
//! the paper ([`PAPER_MM`]): a garment cut differently on the two sides hangs differently, and
//! must. A vertex on the fold is its own twin and is kept on the middle.
//!
//! A piece faces the piece most of its vertices have their image in: itself for one cut on the
//! fold, the other copy for one cut twice. Where two pieces start at the same place, in a seam,
//! a vertex has an image in more than one piece, and takes the one of the piece its own faces.

use glam::{Vec2, Vec3};

use crate::pack::RestVertex;

/// How far the image of a vertex may start from its twin, mm: the pose is made in `f64` and
/// kept in `f32`, which at 2 m is 0.000 24 mm; the vertices of a mesh are millimetres apart.
pub const START_MM: f32 = 0.01;

/// How much the sides of two triangles that are images of each other may differ on the paper,
/// mm.
pub const PAPER_MM: f32 = 0.01;

/// What [`RestVertex::twin`] holds for a vertex without a twin.
pub const ALONE: u32 = 0;

/// The image of a point: the middle of the body is the plane `x = 0`.
pub const FLIP: Vec3 = Vec3::new(-1.0, 1.0, 1.0);

/// A vertex and its image have the same height and the same depth: sorted by
/// `y + SLANT · z` the two are neighbours, and a level row of a skirt, all at one height, is
/// not one long run. Any number that is not a ratio of two small ones.
const SLANT: f32 = 0.618_034;

/// How far the keys of a vertex and of its twin may be: `(1 + SLANT) · START_MM` and the
/// rounding of two sums.
const REACH: f32 = 4.0 * START_MM;

/// The scratch of [`twins`]: kept from one garment to the next.
#[derive(Clone, Debug, Default)]
pub struct TwinWork {
    /// The vertices in the order of their keys.
    order: Vec<u32>,
    /// The key of `order[k]`.
    keys: Vec<f32>,
    /// Per piece, how many vertices of the piece at hand have an image in it.
    votes: Vec<u32>,
    /// Per piece, the piece it faces.
    facing: Vec<usize>,
    /// Per vertex, its twin.
    twin: Vec<u32>,
}

/// Writes in [`RestVertex::twin`] the twin of every vertex plus one, if the garment starts as
/// its own mirror image (see the module), and [`ALONE`] in all of them if not. Returns whether
/// it does.
///
/// `positions` are the places the fall starts from, piece `p` has the vertices
/// `vertex_base[p]..vertex_base[p + 1]`, `indices` three per triangle. Sorts the vertices once
/// and looks, per vertex, at those of its height and depth: `O(n log n)`.
pub fn twins(
    positions: &[[f32; 4]],
    vertex_base: &[u32],
    indices: &[u32],
    rest: &mut [RestVertex],
    work: &mut TwinWork,
) -> bool {
    for vertex in rest.iter_mut() {
        vertex.twin = ALONE;
    }
    let n = positions.len();
    let whole = vertex_base.first() == Some(&0)
        && vertex_base.last().is_some_and(|&end| end as usize == n)
        && vertex_base.is_sorted()
        && rest.len() == n
        && indices.iter().all(|&v| (v as usize) < n);
    if n == 0 || !whole || !work.find(positions, vertex_base) {
        return false;
    }
    if !same_paper(indices, rest, &work.twin) {
        return false;
    }
    for (vertex, &twin) in rest.iter_mut().zip(&work.twin) {
        vertex.twin = twin + 1;
    }
    true
}

/// The vertices that start at the image of `v`.
fn images<'a>(
    order: &'a [u32],
    keys: &'a [f32],
    positions: &'a [[f32; 4]],
    v: u32,
) -> impl Iterator<Item = u32> + 'a {
    let at = |v: u32| Vec3::from_slice(&positions[v as usize][..3]);
    let image = at(v) * FLIP;
    let key = key(positions[v as usize]);
    let first = keys.partition_point(|&k| k < key - REACH);
    order[first..]
        .iter()
        .zip(&keys[first..])
        .take_while(move |&(_, &k)| k <= key + REACH)
        .map(|(&w, _)| w)
        .filter(move |&w| at(w).distance_squared(image) <= START_MM * START_MM)
}

fn key(place: [f32; 4]) -> f32 {
    place[1] + SLANT * place[2]
}

impl TwinWork {
    /// The twin of every vertex in `self.twin`; `false` if one has none, or more than one.
    fn find(&mut self, positions: &[[f32; 4]], vertex_base: &[u32]) -> bool {
        let pieces = vertex_base.len() - 1;
        let piece_of = |v: u32| vertex_base.partition_point(|&base| base <= v) - 1;
        self.order.clear();
        self.order.extend(vertex_base[0]..vertex_base[pieces]);
        self.order.sort_unstable_by(|&a, &b| {
            key(positions[a as usize]).total_cmp(&key(positions[b as usize]))
        });
        self.keys.clear();
        self.keys
            .extend(self.order.iter().map(|&v| key(positions[v as usize])));
        let (order, keys) = (&self.order, &self.keys);

        self.facing.clear();
        for (p, ends) in vertex_base.windows(2).enumerate() {
            self.votes.clear();
            self.votes.resize(pieces, 0);
            for v in ends[0]..ends[1] {
                for w in images(order, keys, positions, v) {
                    self.votes[piece_of(w)] += 1;
                }
            }
            // The first of the most voted, and the piece itself before any other: a piece on
            // the fold that lies on another faces itself.
            let most = self.votes.iter().copied().max().unwrap_or(0);
            let face = if self.votes[p] == most {
                p
            } else {
                self.votes.iter().position(|&v| v == most).unwrap_or(p)
            };
            self.facing.push(face);
        }

        self.twin.clear();
        for (ends, &face) in vertex_base.windows(2).zip(&self.facing) {
            for v in ends[0]..ends[1] {
                let mut there = images(order, keys, positions, v).filter(|&w| piece_of(w) == face);
                let (Some(w), None) = (there.next(), there.next()) else {
                    return false;
                };
                self.twin.push(w);
            }
        }
        let twin = &self.twin;
        (0..twin.len()).all(|v| twin[twin[v] as usize] as usize == v)
    }
}

/// Whether every side of every triangle is as long on the paper as the side between the twins
/// of its ends.
fn same_paper(indices: &[u32], rest: &[RestVertex], twin: &[u32]) -> bool {
    let long =
        |a: u32, b: u32| Vec2::from(rest[a as usize].uv).distance(Vec2::from(rest[b as usize].uv));
    let (triangles, _) = indices.as_chunks::<3>();
    triangles.iter().all(|t| {
        (0..3).all(|k| {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let image = long(twin[a as usize], twin[b as usize]);
            (long(a, b) - image).abs() <= PAPER_MM
        })
    })
}
