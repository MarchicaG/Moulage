//! The exact count of the triangles of a garment that pass through each other (AC-T01,
//! AC-D9): the measure of the self-collision of the cloth, not a part of the solver.
//!
//! # What crosses
//!
//! Triangles `T` and `U` **cross** when an edge of one passes through the open interior of
//! the other: its two ends are strictly on the two sides of the plane of the other, and the
//! line through them meets the other triangle off its border. Every predicate is
//! `robust::orient3d` (Shewchuk 1997, adaptive exact arithmetic) on the `f32` positions,
//! which become `f64` exactly (IEEE 754, §5.3): the answer is the one of the real numbers
//! the `f32` stand for, the same on every machine and for every order of the triangles.
//!
//! - The side of `p` and `q` against the plane of `a b c` is the sign of
//!   `orient3d(a, b, c, p)` and `orient3d(a, b, c, q)`.
//! - The line `p q` meets the triangle `a b c` inside when the three volumes
//!   `orient3d(p, q, a, b)`, `orient3d(p, q, b, c)`, `orient3d(p, q, c, a)` have the same
//!   strict sign: they are the Plücker products of the line with the three directed edges
//!   (Möller and Trumbore 1997, the form without divisions of Segura and Feito 2001), and the
//!   line goes round all three edges the same way only through the interior.
//!
//! What is **not** a crossing: two triangles that only touch (a vertex, an edge or a whole
//! side lying on the other, the other staying on one side), two coplanar triangles, however
//! they overlap, and an edge that meets the other triangle exactly on its border. Where two
//! sheets really pass through each other the crossing is a curve, and along it some edge
//! passes through the interior of a triangle of the other sheet: that pair is counted. A
//! sheet that goes through a vertex of the other is counted by the ring of that vertex. A
//! degenerate (flat) triangle has no interior, but its edges can still pass through others.
//!
//! Declared limit: two sheets whose whole line of crossing runs along edges of both (no
//! edge ever strictly through an interior) are not counted. That asks for exact coplanar
//! coincidences of `f32` positions; it is not a garment that the solver makes.
//!
//! # What is left out (AC-D4)
//!
//! Two triangles that have a corner each in the same **welded class** are never compared:
//! two vertices are welded when a [`Link`] with a final rest of 0 joins them (seam pairs,
//! the lips and legs of darts, the twins of a fold), and the classes are the closure of
//! those links ([`weld_classes`]). Two triangles that share a vertex are in that case too.
//! Cords (a final rest above 0) do not weld.
//!
//! # Broad phase
//!
//! A uniform grid: every triangle goes into each cell its box overlaps, the cells are
//! sorted by key, and the triangles of a cell are compared two by two. A pair met in more
//! than one cell is counted only in the cell of the lowest corner of the intersection of
//! the two boxes; the cell of a coordinate is a monotone function of it, so that corner is
//! in a cell of both, and exactly one. The cell is twice the mean size of a triangle, and
//! no smaller than a 128th of the garment, so that a lone large triangle covers a bounded
//! number of cells. The work buffers live in [`CrossWork`]: with the same garment, nothing
//! is allocated after the first call.
//!
//! A sheet of cloth gives the broad phase far more to refuse than to count: in a cell a
//! triangle meets some twenty others, a third of them with a box over its own, and nearly
//! all of those are its neighbours, which share a vertex with it (the dress of the golden
//! garments: 460,000 pairs met, 115,000 with boxes that overlap in their own cell, 1,700
//! left for the exact predicates). So what a pair costs before the predicates is what the
//! count costs. The cell of the lowest corner of every box and the three classes of every
//! triangle are worked out once a triangle, not once a pair, and a cell and a triangle are
//! one `u64` to sort.

use robust::{Coord3D, orient3d};

use crate::cpu::Link;

/// The cell is this many times the mean size of a triangle (its longest side of box).
const CELL_PER_TRIANGLE: f64 = 2.0;

/// The cell is no smaller than the largest side of the box of the garment over this: a
/// lone large triangle covers at most `(CELLS_ACROSS + 1)³` cells.
const CELLS_ACROSS: f64 = 128.0;

/// Bits of a cell index along one axis in the key of a cell: an index is at most
/// [`CELLS_ACROSS`] by the choice of the cell, and three of them leave the low half of a
/// `u64` to the triangle.
const AXIS_BITS: u32 = 10;

/// Where the key of the cell starts in an entry of the grid; the triangle is under it.
const KEY_SHIFT: u32 = 32;

/// The classes of vertices welded together (AC-D4): `out[v]` is the lowest vertex of the
/// class of `v`, for `v < vertex_count`. Two vertices are in the same class when a chain of
/// links with `rest1 == 0` joins them. `out` is cleared and refilled; with its capacity, no
/// allocation. Links with an end at or past `vertex_count` are ignored.
///
/// # Panics
///
/// If `vertex_count` does not fit in a `u32`.
pub fn weld_classes(vertex_count: usize, links: &[Link], out: &mut Vec<u32>) {
    out.clear();
    out.extend((0..vertex_count).map(|v| u32::try_from(v).expect("u32 vertex indices")));
    for link in links {
        // A final rest of exactly 0 is a weld; a cord ends longer than 0.
        #[allow(clippy::float_cmp)]
        let welds = link.rest1 == 0.0;
        let (a, b) = (link.a as usize, link.b as usize);
        if !welds || a >= vertex_count || b >= vertex_count {
            continue;
        }
        // Union by the lowest root: the root of a class is its lowest vertex.
        let (ra, rb) = (root(out, a), root(out, b));
        if ra < rb {
            out[rb as usize] = ra;
        } else if rb < ra {
            out[ra as usize] = rb;
        }
    }
    for v in 0..vertex_count {
        out[v] = root(out, v);
    }
}

/// The root of `v` in the forest `parent`, halving the path on the way.
fn root(parent: &mut [u32], v: usize) -> u32 {
    let mut v = v;
    while parent[v] as usize != v {
        let up = parent[v] as usize;
        parent[v] = parent[up];
        v = up;
    }
    u32::try_from(v).expect("u32 vertex indices")
}

/// The buffers of [`crossings`], reused from one call to the next.
#[derive(Debug, Default)]
pub struct CrossWork {
    /// Per triangle, the corners of its box; `lo[0] = NaN` marks a triangle left out
    /// (a corner not finite).
    lo: Vec<[f32; 3]>,
    hi: Vec<[f32; 3]>,
    /// Per triangle, the cell of the lowest corner of its box.
    cell: Vec<[u32; 3]>,
    /// Per triangle, the welded classes of its three corners.
    class: Vec<[u32; 3]>,
    /// The key of a cell above [`KEY_SHIFT`] and a triangle under it, one per cell a
    /// triangle's box overlaps: sorted, the triangles of a cell one after the other.
    entries: Vec<u64>,
    /// The triangles of the cell at hand.
    near: Vec<Near>,
    /// Of those, the ones to compare with the triangle at hand (places in `near`).
    hits: Vec<usize>,
}

/// A triangle in a cell: what a pair asks of it before the predicates.
#[derive(Debug, Clone, Copy)]
struct Near {
    lo: [f32; 3],
    hi: [f32; 3],
    cell: [u32; 3],
    class: [u32; 3],
    /// [`EVERY`] without groups.
    group: u32,
    triangle: usize,
}

impl Near {
    /// Whether the pair is to be compared in the cell of key `here`: the two boxes
    /// overlap, this is the cell of the lowest corner of the common box, and the two are
    /// not of one group. The cell of a coordinate is monotone in it, so the cell of the
    /// larger of two coordinates is the larger of their cells.
    // Not lazy: one answer from a dozen comparisons, with no branch among them.
    #[allow(clippy::needless_bitwise_bool)]
    fn meets(&self, other: &Self, here: u64) -> bool {
        let (a, b) = (self, other);
        let off = (a.lo[0] > b.hi[0])
            | (b.lo[0] > a.hi[0])
            | (a.lo[1] > b.hi[1])
            | (b.lo[1] > a.hi[1])
            | (a.lo[2] > b.hi[2])
            | (b.lo[2] > a.hi[2]);
        let own = key([0, 1, 2].map(|k| a.cell[k].max(b.cell[k]))) == here;
        let apart = (a.group != b.group) | (a.group == EVERY);
        !off & own & apart
    }
}

/// The key of the cell `i` of the grid.
fn key(i: [u32; 3]) -> u64 {
    u64::from(i[0]) | u64::from(i[1]) << AXIS_BITS | u64::from(i[2]) << (2 * AXIS_BITS)
}

impl CrossWork {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// How many pairs of triangles cross, and the first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Crossings {
    /// Pairs of triangles that cross, each counted once.
    pub pairs: u32,
    /// The lowest pair `[t, u]`, `t < u` (triangle indices: `indices[3t..3t + 3]`), in the
    /// order of `t` then `u`; `None` if none crosses.
    pub first: Option<[u32; 2]>,
}

/// The pairs of triangles of `indices` (three per triangle, into `positions`, whose `w` is
/// not read) that cross, not counting those with a corner each in the same class of
/// `weld` (from [`weld_classes`]; empty: every vertex is its own class). A triangle with a
/// corner that is not finite is left out. See the module for what crosses.
///
/// # Panics
///
/// If an index is past `positions`, or `weld` is not empty and an index is past it.
pub fn crossings(
    positions: &[[f32; 4]],
    indices: &[u32],
    weld: &[u32],
    work: &mut CrossWork,
) -> Crossings {
    let mut out = Crossings::default();
    crossings_each(positions, indices, weld, work, |t, u| {
        out.pairs += 1;
        if out.first.is_none_or(|f| [t, u] < f) {
            out.first = Some([t, u]);
        }
    });
    out
}

/// A group of [`crossings_apart`] whose triangles are compared with every other triangle,
/// those of the group too.
pub const EVERY: u32 = u32::MAX;

/// As [`crossings`], not comparing two triangles of the same group: `group[t]` is the group
/// of triangle `t`, and the triangles of the group [`EVERY`] are compared with all. For a
/// garment whose pieces are each known not to cross themselves: the count between the
/// pieces, which is then the whole count, at the cost of the cells where two pieces meet.
///
/// # Panics
///
/// As [`crossings`], and if `group` is shorter than the triangles.
pub fn crossings_apart(
    positions: &[[f32; 4]],
    indices: &[u32],
    weld: &[u32],
    group: &[u32],
    work: &mut CrossWork,
) -> Crossings {
    assert!(
        group.len() >= indices.len() / 3,
        "a group for every triangle"
    );
    let mut out = Crossings::default();
    sweep(positions, indices, weld, Some(group), work, |t, u| {
        out.pairs += 1;
        if out.first.is_none_or(|f| [t, u] < f) {
            out.first = Some([t, u]);
        }
    });
    out
}

/// As [`crossings`], calling `each(t, u)` (`t < u`) once for every pair that crosses, in no
/// set order.
///
/// # Panics
///
/// As [`crossings`].
pub fn crossings_each(
    positions: &[[f32; 4]],
    indices: &[u32],
    weld: &[u32],
    work: &mut CrossWork,
    each: impl FnMut(u32, u32),
) {
    sweep(positions, indices, weld, None, work, each);
}

/// The broad phase and the predicates: [`crossings_each`], and with `group` the pairs of
/// [`crossings_apart`].
fn sweep(
    positions: &[[f32; 4]],
    indices: &[u32],
    weld: &[u32],
    group: Option<&[u32]>,
    work: &mut CrossWork,
    mut each: impl FnMut(u32, u32),
) {
    let triangles = indices.len() / 3;
    let corners = |t: usize| -> [[f32; 3]; 3] {
        [0, 1, 2].map(|k| {
            let p = positions[indices[3 * t + k] as usize];
            [p[0], p[1], p[2]]
        })
    };
    let class = |v: u32| if weld.is_empty() { v } else { weld[v as usize] };
    let Some(grid) = boxes(triangles, corners, work) else {
        return;
    };
    let index = |x: f32, k: usize| grid.index(x, k);

    work.entries.clear();
    work.cell.clear();
    work.class.clear();
    for t in 0..triangles {
        let (lo, hi) = (work.lo[t], work.hi[t]);
        work.class
            .push([0, 1, 2].map(|k| class(indices[3 * t + k])));
        if lo[0].is_nan() {
            work.cell.push([0; 3]);
            continue;
        }
        let a = [0, 1, 2].map(|k| index(lo[k], k));
        let b = [0, 1, 2].map(|k| index(hi[k], k));
        work.cell.push(a);
        let t = u64::from(u32::try_from(t).expect("u32 triangle indices"));
        for z in a[2]..=b[2] {
            for y in a[1]..=b[1] {
                for x in a[0]..=b[0] {
                    work.entries.push(key([x, y, z]) << KEY_SHIFT | t);
                }
            }
        }
    }
    // In place: no allocation (pattern-defeating quicksort). By cell, then by triangle.
    work.entries.sort_unstable();

    let (entries, lo, hi) = (&work.entries, &work.lo, &work.hi);
    let (cell, class) = (&work.cell, &work.class);
    let (near, hits) = (&mut work.near, &mut work.hits);
    // The triangle of an entry: its low half.
    #[allow(clippy::cast_possible_truncation)]
    let triangle = |entry: u64| (entry & u64::from(u32::MAX)) as usize;
    let mut start = 0;
    while start < entries.len() {
        let here = entries[start] >> KEY_SHIFT;
        let mut end = start + 1;
        while end < entries.len() && entries[end] >> KEY_SHIFT == here {
            end += 1;
        }
        if let Some(group) = group {
            // A cell with one group only, as most are, has no pair to compare.
            let first = group[triangle(entries[start])];
            let one = entries[start + 1..end]
                .iter()
                .all(|&e| group[triangle(e)] == first);
            if one && first != EVERY {
                start = end;
                continue;
            }
        }
        // The triangles of the cell side by side: the pairs read what is at hand.
        near.clear();
        near.extend(entries[start..end].iter().map(|&e| {
            let t = triangle(e);
            Near {
                lo: lo[t],
                hi: hi[t],
                cell: cell[t],
                class: class[t],
                group: group.map_or(EVERY, |g| g[t]),
                triangle: t,
            }
        }));
        hits.clear();
        hits.resize(near.len(), 0);
        for (i, a) in near.iter().enumerate() {
            // Which of the rest are to be compared with this one: written down without
            // a branch, two thirds of the pairs of a sheet are not and no one can tell
            // which.
            let mut found = 0;
            for (j, b) in near.iter().enumerate().skip(i + 1) {
                hits[found] = j;
                found += usize::from(a.meets(b, here));
            }
            for &j in &hits[..found] {
                let b = &near[j];
                let (t, u) = (a.triangle, b.triangle);
                if a.class.iter().any(|c| b.class.contains(c))
                    || !triangles_cross(corners(t), corners(u))
                {
                    continue;
                }
                let (t, u) = (t.min(u), t.max(u));
                each(
                    u32::try_from(t).expect("u32 triangle indices"),
                    u32::try_from(u).expect("u32 triangle indices"),
                );
            }
        }
        start = end;
    }
}

/// The origin and the side of the cells of the grid, mm.
struct Grid {
    origin: [f64; 3],
    cell: f64,
}

impl Grid {
    /// The cell of coordinate `x` along axis `k`. Monotone in `x`: a coordinate between two
    /// others has a cell between theirs.
    fn index(&self, x: f32, k: usize) -> u32 {
        let i = ((f64::from(x) - self.origin[k]) / self.cell).floor();
        // In 0..=CELLS_ACROSS + 1 by the choice of the cell; the clamp only guards it.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let i = i.clamp(0.0, f64::from((1_u32 << AXIS_BITS) - 1)) as u32;
        i
    }
}

/// Fills the boxes of `work` and chooses the grid: `None` if fewer than two triangles are
/// finite.
fn boxes(
    triangles: usize,
    corners: impl Fn(usize) -> [[f32; 3]; 3],
    work: &mut CrossWork,
) -> Option<Grid> {
    work.lo.clear();
    work.hi.clear();
    let (mut all_lo, mut all_hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let (mut size, mut kept) = (0.0_f64, 0_u32);
    for t in 0..triangles {
        let c = corners(t);
        let mut lo = c[0];
        let mut hi = c[0];
        for p in &c[1..] {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if c.iter().flatten().all(|x| x.is_finite()) {
            let mut longest = 0.0_f64;
            for k in 0..3 {
                all_lo[k] = all_lo[k].min(f64::from(lo[k]));
                all_hi[k] = all_hi[k].max(f64::from(hi[k]));
                longest = longest.max(f64::from(hi[k]) - f64::from(lo[k]));
            }
            size += longest;
            kept += 1;
        } else {
            lo[0] = f32::NAN;
        }
        work.lo.push(lo);
        work.hi.push(hi);
    }
    if kept < 2 {
        return None;
    }
    let across = (0..3)
        .map(|k| all_hi[k] - all_lo[k])
        .fold(0.0_f64, f64::max);
    let mut cell = (CELL_PER_TRIANGLE * size / f64::from(kept)).max(across / CELLS_ACROSS);
    if cell.is_nan() || cell <= 0.0 {
        // Every triangle is one same point: one cell.
        cell = 1.0;
    }
    Some(Grid {
        origin: all_lo,
        cell,
    })
}

/// Whether triangles `t` and `u` cross: an edge of one passes through the open interior of
/// the other (the module says what that leaves out). Symmetric, exact.
#[must_use]
pub fn triangles_cross(t: [[f32; 3]; 3], u: [[f32; 3]; 3]) -> bool {
    (0..3).any(|k| pierces(t[k], t[(k + 1) % 3], u))
        || (0..3).any(|k| pierces(u[k], u[(k + 1) % 3], t))
}

/// Whether segment `p q` passes through the open interior of triangle `a b c`.
// The names of the method: segment `p q`, triangle `a b c`.
#[allow(clippy::many_single_char_names)]
fn pierces(from: [f32; 3], to: [f32; 3], tri: [[f32; 3]; 3]) -> bool {
    let coord = |v: [f32; 3]| Coord3D {
        x: v[0],
        y: v[1],
        z: v[2],
    };
    let (p, q) = (coord(from), coord(to));
    let [a, b, c] = tri.map(coord);
    // Strictly on the two sides of the plane of the triangle (a degenerate triangle has no
    // plane: every volume is 0, nothing passes through it).
    let (sp, sq) = (orient3d(a, b, c, p), orient3d(a, b, c, q));
    if !((sp > 0.0 && sq < 0.0) || (sp < 0.0 && sq > 0.0)) {
        return false;
    }
    // The line round the three edges, the same strict way: through the interior.
    let s = [
        orient3d(p, q, a, b),
        orient3d(p, q, b, c),
        orient3d(p, q, c, a),
    ];
    s.iter().all(|&v| v > 0.0) || s.iter().all(|&v| v < 0.0)
}
