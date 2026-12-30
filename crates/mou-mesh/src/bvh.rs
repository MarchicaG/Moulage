//! Bounding volume hierarchy over the faces of a [`Topology`]: picking and
//! closest-point queries on the body.
//!
//! **Layout.** A binary tree of 32-byte nodes in one array. The root is node 0
//! and the two children of an inner node are adjacent (`left_first` and
//! `left_first + 1`), always at a higher index than their parent. A leaf owns
//! `count` (1 to [`Bvh::MAX_LEAF_FACES`]) consecutive entries of a face-id
//! array; an inner node has `count == 0`. Every face is in exactly one leaf,
//! including faces that had non-finite positions at build time.
//!
//! **Build.** Top-down with the binned surface area heuristic (Wald, "On fast
//! Construction of SAH-based Bounding Volume Hierarchies", 2007): the face
//! centroids are dropped in [`SAH_BINS`] bins along each axis and the cheapest
//! of the `3 * (SAH_BINS - 1)` planes splits the node. The cost of a plane is
//! `area(left) * n_left + area(right) * n_right`.
//!
//! **Refit.** The connectivity of the tree is never rebuilt when the body
//! changes size: because children come after their parent, one backward pass
//! over the node array recomputes every box from its faces or its children.
//!
//! **Queries** walk the tree with a fixed-size stack and never allocate. Both
//! return the best candidate in the lexicographic order (distance, face id),
//! so the answer does not depend on the shape of the tree: a tree that was
//! refitted and one that was rebuilt give the same result, bit for bit, and
//! both give what an exhaustive loop over the faces would.
//!
//! **Bad data.** A face with a non-finite vertex, or one whose vertices are
//! not in the position slice, has an empty box and is never hit; it comes
//! back as soon as a refit sees finite positions. Zero-area faces behave as
//! segments or points for the closest point; for rays see [`ray_face`].
//! Nothing here panics on the positions it is given.

// Exact float comparisons break ties between faces at the same distance; the
// short names are the usual ones of the geometry (a, b, c, p, q, t, w); the
// loops over the three axes index several arrays at once.
#![allow(
    clippy::float_cmp,
    clippy::many_single_char_names,
    clippy::needless_range_loop
)]

use crate::ids::FaceId;
use crate::surface_point::SurfacePoint;
use crate::topology::Topology;
use glam::Vec3A;
use mou_math::{Aabb, Ray, closest_point_on_triangle, ray_triangle};

/// Number of bins per axis of the surface area heuristic.
pub const SAH_BINS: usize = 12;

/// Levels of the tree split with the surface area heuristic. Below this depth
/// a node is halved at the median of its centroids instead, which bounds the
/// height whatever the positions are (see [`Bvh::MAX_DEPTH`]).
const SAH_MAX_DEPTH: u32 = 32;

/// Margin, as a fraction of the size of the scene, added to every box during
/// a query.
///
/// The triangle tests of `mou-math` work in `f32`: a ray can be reported as
/// hitting a triangle while passing a few ulps outside its box, and a closest
/// point can be a few ulps outside it as well. A query that pruned boxes with
/// no margin would then, once in a while, miss the hit that an exhaustive
/// search finds. The margin is about 80 ulps of the largest coordinate
/// involved (0.02 mm for a body seen from two metres): it costs no measurable
/// time and makes the pruning conservative.
const BOX_PAD_REL: f32 = 1e-5;

/// Size of the traversal stack: one entry per level at most.
const STACK_SIZE: usize = Bvh::MAX_DEPTH as usize;

/// A node of the tree; see the [module docs](self) for the layout.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BvhNode {
    /// Lower corner of the box, mm. Greater than `max` when the box is empty.
    pub min: [f32; 3],
    /// Leaf: index of its first entry in [`Bvh::faces`]. Inner node: index of
    /// its left child; the right child is the next node.
    pub left_first: u32,
    /// Upper corner of the box, mm.
    pub max: [f32; 3],
    /// Number of faces of a leaf; 0 for an inner node.
    pub count: u32,
}

const _: () = assert!(size_of::<BvhNode>() == 32);

impl BvhNode {
    const EMPTY: Self = Self {
        min: [f32::INFINITY; 3],
        left_first: 0,
        max: [f32::NEG_INFINITY; 3],
        count: 0,
    };

    #[inline]
    pub fn is_leaf(&self) -> bool {
        self.count > 0
    }

    /// The box of the node; empty ([`Aabb::is_empty`]) when none of its faces
    /// has finite positions.
    #[inline]
    pub fn aabb(&self) -> Aabb {
        Aabb {
            min: Vec3A::from_array(self.min),
            max: Vec3A::from_array(self.max),
        }
    }

    #[inline]
    fn set_aabb(&mut self, b: Aabb) {
        self.min = b.min.to_array();
        self.max = b.max.to_array();
    }
}

/// Result of [`Bvh::raycast`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RayHit {
    /// The hit, in canonical form. Its position can differ from `ray.at(t)` by
    /// the snapping of the canonical form (below `4 * BARY_SNAP` of an edge).
    pub point: SurfacePoint,
    /// Distance along the ray, mm (the direction of a [`Ray`] is a unit vector).
    pub t: f32,
    /// Whether the ray reaches the face from its outer side, the one from
    /// which the vertices run counter-clockwise (D15).
    pub front_facing: bool,
}

/// Result of [`Bvh::closest_point`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClosestHit {
    /// The closest point, in canonical form.
    pub point: SurfacePoint,
    /// The closest point in space, mm, before the snapping of the canonical
    /// form: `dist` is measured to this position.
    pub position: Vec3A,
    /// Distance from the query point, mm.
    pub dist: f32,
}

/// Bounding volume hierarchy of a mesh. See the [module docs](self).
///
/// The tree stores face ids and boxes only: every call takes the topology and
/// the positions it was built or last refitted with.
#[derive(Debug, Clone, PartialEq)]
pub struct Bvh {
    nodes: Vec<BvhNode>,
    /// Face ids, grouped by leaf.
    faces: Vec<u32>,
}

impl Bvh {
    /// Largest number of faces in a leaf.
    pub const MAX_LEAF_FACES: u32 = 4;

    /// Upper bound on the height of the tree (the root is at depth 0).
    ///
    /// The first [`SAH_MAX_DEPTH`] levels are split by the heuristic, which
    /// can peel off one face at a time on adversarial positions. From there on
    /// nodes are halved by count: a mesh has fewer than 2^31 faces, so 29
    /// halvings bring any node down to a leaf of four. 32 + 29 < 64.
    pub const MAX_DEPTH: u32 = 64;

    /// Builds the tree of the faces of `topo` at the positions `pos`.
    ///
    /// Allocates; meant to run once when a body is loaded. Deterministic.
    pub fn build(topo: &Topology, pos: &[Vec3A]) -> Self {
        let _span = tracing::debug_span!("bvh_build").entered();
        let tris = topo.triangles();
        let n = tris.len();

        let mut boxes = Vec::with_capacity(n);
        let mut centroids = Vec::with_capacity(n);
        for tri in tris {
            let b = face_box(*tri, pos);
            // Halved before the sum so that finite corners give a finite
            // centre. A face without a box sits at the origin: where it goes
            // only affects the quality of the tree.
            centroids.push(if b.is_empty() {
                Vec3A::ZERO
            } else {
                b.min * 0.5 + b.max * 0.5
            });
            boxes.push(b);
        }

        let mut builder = Builder {
            boxes: &boxes,
            centroids: &centroids,
            // A tree with leaves of at least one face has at most 2n - 1 nodes.
            nodes: Vec::with_capacity((2 * n).saturating_sub(1)),
            faces: (0..topo.face_count()).collect(),
        };
        if n > 0 {
            builder.nodes.push(BvhNode::EMPTY);
            builder.subdivide(0, 0, n, 0);
        }
        Self {
            nodes: builder.nodes,
            faces: builder.faces,
        }
    }

    /// Recomputes every box for new positions of the same topology, keeping
    /// the tree. One backward pass over the nodes; no allocation.
    ///
    /// The tree stays correct for any positions. It stays good as long as the
    /// shape is a deformation of the one it was built on, which is the case of
    /// the sizes of a body.
    pub fn refit(&mut self, topo: &Topology, pos: &[Vec3A]) {
        let _span = tracing::trace_span!("bvh_refit").entered();
        let tris = topo.triangles();
        for i in (0..self.nodes.len()).rev() {
            let node = self.nodes[i];
            let first = node.left_first as usize;
            let b = if node.is_leaf() {
                self.faces[first..first + node.count as usize]
                    .iter()
                    .fold(Aabb::EMPTY, |b, &f| {
                        // A face that is not in `topo` (wrong topology) has no box.
                        tris.get(f as usize)
                            .map_or(b, |tri| b.union(face_box(*tri, pos)))
                    })
            } else {
                // Children have a higher index: already refitted.
                self.nodes[first].aabb().union(self.nodes[first + 1].aabb())
            };
            self.nodes[i].set_aabb(b);
        }
    }

    /// First face hit by `ray` within the distance `t_max` (`t <= t_max`;
    /// `f32::INFINITY` for no limit).
    ///
    /// Both sides of a face are hit: [`RayHit::front_facing`] tells which. A
    /// ray through an edge or a vertex hits (the triangle test is watertight);
    /// among hits at the same distance the face with the lowest id wins. The
    /// test of one face is [`ray_face`].
    /// `None` also for a degenerate ray (zero or non-finite). Never allocates.
    pub fn raycast(&self, topo: &Topology, pos: &[Vec3A], ray: &Ray, t_max: f32) -> Option<RayHit> {
        let root = self.nodes.first()?;
        let usable = ray.origin.is_finite() && ray.dir.is_finite() && ray.dir != Vec3A::ZERO;
        if !usable || t_max.is_nan() || t_max < 0.0 || root.aabb().is_empty() {
            return None;
        }
        let tris = topo.triangles();
        let slabs = Slabs::new(ray, pad_for(root, ray.origin));

        let mut best_t = t_max;
        let mut best_face = u32::MAX;
        let mut best_w = [0.0_f32; 3];

        slabs.enter(root, best_t)?;
        let mut stack = [(0_u32, 0.0_f32); STACK_SIZE];
        let mut sp = 0;
        let mut current = 0_u32;
        loop {
            let node = &self.nodes[current as usize];
            let first = node.left_first as usize;
            if node.is_leaf() {
                for &f in &self.faces[first..first + node.count as usize] {
                    let Some([a, b, c]) = finite_triangle(tris, pos, f) else {
                        continue;
                    };
                    if let Some((t, w)) = ray_triangle(ray, a, b, c)
                        && (t < best_t || (t == best_t && f < best_face))
                        && slabs.hit_is_consistent([a, b, c], t)
                    {
                        best_t = t;
                        best_face = f;
                        best_w = w;
                    }
                }
            } else {
                // Nearer child first: its hits shrink `best_t` and prune the other.
                let left = slabs.enter(&self.nodes[first], best_t);
                let right = slabs.enter(&self.nodes[first + 1], best_t);
                let next = match (left, right) {
                    (Some(tl), Some(tr)) => {
                        let (near, far, t_far) = if tl <= tr {
                            (first, first + 1, tr)
                        } else {
                            (first + 1, first, tl)
                        };
                        stack[sp] = (index_u32(far), t_far);
                        sp += 1;
                        Some(near)
                    }
                    (Some(_), None) => Some(first),
                    (None, Some(_)) => Some(first + 1),
                    (None, None) => None,
                };
                if let Some(next) = next {
                    current = index_u32(next);
                    continue;
                }
            }
            // Pop the next subtree that can still hold a hit. Not `<`: a hit
            // at the same distance on a face with a lower id must be seen.
            loop {
                if sp == 0 {
                    return (best_face != u32::MAX)
                        .then(|| ray_hit(tris, pos, ray, best_face, best_t, best_w));
                }
                sp -= 1;
                let (n, t_enter) = stack[sp];
                if t_enter <= best_t {
                    current = n;
                    break;
                }
            }
        }
    }

    /// Point of the surface closest to `p`, among the faces for which `accept`
    /// returns true, within the distance `max_dist` (`f32::INFINITY` for no
    /// limit).
    ///
    /// The distance is compared squared: a face counts when
    /// `dist² <= max_dist²`. Among faces at the same distance (a point above
    /// an edge or a vertex) the accepted one with the lowest id wins. `accept`
    /// is only called for faces that would improve the current best, in an
    /// unspecified order. `None` also when `p` is not finite or `max_dist` is
    /// negative or NaN. Never allocates.
    ///
    /// The cost grows with the distance of `p` from the surface: it is a few
    /// leaves for a point near the body and the whole tree for a point
    /// equidistant from everything, such as the centre of a sphere.
    pub fn closest_point(
        &self,
        topo: &Topology,
        pos: &[Vec3A],
        p: Vec3A,
        max_dist: f32,
        mut accept: impl FnMut(FaceId) -> bool,
    ) -> Option<ClosestHit> {
        let root = self.nodes.first()?;
        if !p.is_finite() || max_dist.is_nan() || max_dist < 0.0 || root.aabb().is_empty() {
            return None;
        }
        let tris = topo.triangles();
        let pad = pad_for(root, p);
        let p_arr = p.to_array();
        let box_d2 = |n: &BvhNode| box_distance_squared(n, p_arr, pad);

        let mut best_d2 = max_dist * max_dist;
        let mut best_face = u32::MAX;
        let mut best_q = Vec3A::ZERO;
        let mut best_w = [0.0_f32; 3];

        if box_d2(root) > best_d2 {
            return None;
        }
        let mut stack = [(0_u32, 0.0_f32); STACK_SIZE];
        let mut sp = 0;
        let mut current = 0_u32;
        loop {
            let node = &self.nodes[current as usize];
            let first = node.left_first as usize;
            if node.is_leaf() {
                for &f in &self.faces[first..first + node.count as usize] {
                    let Some([a, b, c]) = finite_triangle(tris, pos, f) else {
                        continue;
                    };
                    let (q, w) = closest_point_on_triangle(p, a, b, c);
                    let d2 = (p - q).length_squared();
                    if (d2 < best_d2 || (d2 == best_d2 && f < best_face)) && accept(FaceId(f)) {
                        best_d2 = d2;
                        best_face = f;
                        best_q = q;
                        best_w = w;
                    }
                }
            } else {
                let dl = box_d2(&self.nodes[first]);
                let dr = box_d2(&self.nodes[first + 1]);
                let (near, d_near, far, d_far) = if dl <= dr {
                    (first, dl, first + 1, dr)
                } else {
                    (first + 1, dr, first, dl)
                };
                // `>` and not `>=`, as in `raycast`: ties go to the lowest id.
                if d_far <= best_d2 {
                    stack[sp] = (index_u32(far), d_far);
                    sp += 1;
                }
                if d_near <= best_d2 {
                    current = index_u32(near);
                    continue;
                }
            }
            loop {
                if sp == 0 {
                    return (best_face != u32::MAX).then(|| ClosestHit {
                        point: surface_point(best_face, best_w),
                        position: best_q,
                        dist: best_d2.sqrt(),
                    });
                }
                sp -= 1;
                let (n, d2) = stack[sp];
                if d2 <= best_d2 {
                    current = n;
                    break;
                }
            }
        }
    }

    /// The nodes; node 0 is the root. Empty for a mesh without faces.
    #[inline]
    pub fn nodes(&self) -> &[BvhNode] {
        &self.nodes
    }

    /// The face ids in leaf order: a leaf owns
    /// `faces()[left_first..left_first + count]`.
    #[inline]
    pub fn faces(&self) -> &[u32] {
        &self.faces
    }

    /// Box of the whole mesh at the positions of the last build or refit;
    /// empty when no face has finite positions.
    pub fn bounds(&self) -> Aabb {
        self.nodes.first().map_or(Aabb::EMPTY, BvhNode::aabb)
    }

    /// Height of the tree: 0 for a single leaf or an empty tree. At most
    /// [`Bvh::MAX_DEPTH`]. A diagnostic: it allocates.
    pub fn depth(&self) -> u32 {
        let mut depth = vec![0_u32; self.nodes.len()];
        let mut deepest = 0;
        // Parents come before their children.
        for (i, node) in self.nodes.iter().enumerate() {
            deepest = deepest.max(depth[i]);
            if !node.is_leaf() && !self.faces.is_empty() {
                let left = node.left_first as usize;
                depth[left] = depth[i] + 1;
                depth[left + 1] = depth[i] + 1;
            }
        }
        deepest
    }
}

// ---------------------------------------------------------------------------
// Faces
// ---------------------------------------------------------------------------

/// Node and face indices fit in `u32`: a topology has fewer than 2^32 / 3
/// faces, and a tree fewer than twice as many nodes.
#[inline]
#[allow(clippy::cast_possible_truncation)]
fn index_u32(i: usize) -> u32 {
    debug_assert!(u32::try_from(i).is_ok());
    i as u32
}

/// The three positions of a face, if they exist and are finite.
#[inline]
fn finite_positions(tri: [u32; 3], pos: &[Vec3A]) -> Option<[Vec3A; 3]> {
    let a = *pos.get(tri[0] as usize)?;
    let b = *pos.get(tri[1] as usize)?;
    let c = *pos.get(tri[2] as usize)?;
    (a.is_finite() && b.is_finite() && c.is_finite()).then_some([a, b, c])
}

#[inline]
fn finite_triangle(tris: &[[u32; 3]], pos: &[Vec3A], f: u32) -> Option<[Vec3A; 3]> {
    finite_positions(*tris.get(f as usize)?, pos)
}

/// Box of a face; empty when [`finite_positions`] has nothing to give. The
/// operands of `min` and `max` are never NaN, so the result does not depend on
/// how the platform orders NaN.
#[inline]
fn face_box(tri: [u32; 3], pos: &[Vec3A]) -> Aabb {
    finite_positions(tri, pos).map_or(Aabb::EMPTY, |[a, b, c]| Aabb {
        min: a.min(b).min(c),
        max: a.max(b).max(c),
    })
}

/// Barycentric coordinates `[wa, wb, wc]` of `mou-math` as a surface point.
/// `canonical` rather than `SurfacePoint::new`: it gives the same point for
/// coordinates inside the triangle and is total for the rest.
#[inline]
fn surface_point(face: u32, w: [f32; 3]) -> SurfacePoint {
    SurfacePoint {
        face: FaceId(face),
        uv: [w[1], w[2]],
    }
    .canonical()
}

fn ray_hit(tris: &[[u32; 3]], pos: &[Vec3A], ray: &Ray, face: u32, t: f32, w: [f32; 3]) -> RayHit {
    // The face was just hit, so its positions are there.
    let front_facing = finite_triangle(tris, pos, face)
        .is_some_and(|[a, b, c]| (b - a).cross(c - a).dot(ray.dir) < 0.0);
    RayHit {
        point: surface_point(face, w),
        t,
        front_facing,
    }
}

// ---------------------------------------------------------------------------
// Boxes in the queries
// ---------------------------------------------------------------------------

/// Margin of the boxes for a query from `from`: [`BOX_PAD_REL`] of the largest
/// coordinate of the query point and of the (non-empty) root box.
#[inline]
fn pad_for(root: &BvhNode, from: Vec3A) -> f32 {
    let scale = from
        .abs()
        .max(Vec3A::from_array(root.min).abs())
        .max(Vec3A::from_array(root.max).abs())
        .max_element();
    BOX_PAD_REL * scale
}

/// Squared distance from `p` to the box of `n` grown by `pad`; infinite for an
/// empty box.
#[inline]
fn box_distance_squared(n: &BvhNode, p: [f32; 3], pad: f32) -> f32 {
    let mut d2 = 0.0;
    for k in 0..3 {
        // None of the operands is NaN: `p` and `pad` are finite and the
        // corners are finite or infinite of one sign.
        let d = (n.min[k] - pad - p[k]).max(p[k] - n.max[k] - pad).max(0.0);
        d2 += d * d;
    }
    d2
}

/// Ray against boxes, by slabs (Kay and Kajiya 1986).
struct Slabs {
    origin: [f32; 3],
    /// `1 / dir`; infinite on the axes the ray is parallel to.
    inv: [f32; 3],
    pad: f32,
}

impl Slabs {
    fn new(ray: &Ray, pad: f32) -> Self {
        Self {
            origin: ray.origin.to_array(),
            inv: ray.dir.recip().to_array(),
            pad,
        }
    }

    /// Parameter at which the ray enters the box of `n` grown by the margin,
    /// if it does so in `[0, t_limit]`.
    ///
    /// The near and far planes are chosen by the sign of the direction and not
    /// by sorting the two parameters: an empty box (`min = +inf`,
    /// `max = -inf`) then enters at `+inf` and is missed without a special
    /// case. On an axis the ray is parallel to, `0 * inf` would be NaN:
    /// the slab is tested by containment instead.
    #[inline]
    fn enter(&self, n: &BvhNode, t_limit: f32) -> Option<f32> {
        self.enter_box(n.min, n.max, self.pad, t_limit)
    }

    #[inline]
    fn enter_box(&self, min: [f32; 3], max: [f32; 3], pad: f32, t_limit: f32) -> Option<f32> {
        let mut t0 = 0.0_f32;
        let mut t1 = t_limit;
        for k in 0..3 {
            let lo = min[k] - pad;
            let hi = max[k] + pad;
            let o = self.origin[k];
            let inv = self.inv[k];
            if inv.is_finite() {
                let (near, far) = if inv >= 0.0 { (lo, hi) } else { (hi, lo) };
                t0 = t0.max((near - o) * inv);
                t1 = t1.min((far - o) * inv);
            } else if !(lo <= o && o <= hi) {
                return None;
            }
        }
        (t0 <= t1).then_some(t0)
    }

    /// Whether a hit of the (finite) triangle `tri` at parameter `t` lies in
    /// the stretch of the ray that crosses the box of the triangle. See
    /// [`ray_face`].
    ///
    /// The margin is computed from the triangle and the origin alone, so it
    /// is at most the one of the query; rounding is monotone, so a hit that
    /// passes here also passes [`Slabs::enter`] with any limit `>= t` on the
    /// box of every node above the face. That is what makes the pruning of
    /// [`Bvh::raycast`] exact rather than almost always right.
    #[inline]
    fn hit_is_consistent(&self, [a, b, c]: [Vec3A; 3], t: f32) -> bool {
        let scale = Vec3A::from_array(self.origin)
            .abs()
            .max(a.abs())
            .max(b.abs())
            .max(c.abs())
            .max_element();
        let (min, max) = (a.min(b).min(c), a.max(b).max(c));
        self.enter_box(min.to_array(), max.to_array(), BOX_PAD_REL * scale, t)
            .is_some()
    }
}

/// The test [`Bvh::raycast`] applies to one face: [`ray_triangle`], plus a
/// check that the hit is where the ray crosses the bounding box of the
/// triangle (grown by [`BOX_PAD_REL`] of the largest coordinate involved).
///
/// The check only ever rejects hits of triangles that are degenerate to
/// within rounding. On such a triangle the watertight test decides by the
/// sign of rounding noise, and when it says "hit" the barycentric
/// coordinates, and so the distance, are arbitrary: a point of the sliver that
/// can be far from the ray. Those hits are dropped; a triangle with a
/// measurable area is not affected. `a`, `b`, `c` must be finite.
pub fn ray_face(ray: &Ray, a: Vec3A, b: Vec3A, c: Vec3A) -> Option<(f32, [f32; 3])> {
    let (t, w) = ray_triangle(ray, a, b, c)?;
    Slabs::new(ray, 0.0)
        .hit_is_consistent([a, b, c], t)
        .then_some((t, w))
}

// ---------------------------------------------------------------------------
// Build
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Bin {
    bounds: Aabb,
    count: u32,
}

/// Half the area of a box, up to a constant factor: only ratios matter.
#[inline]
fn half_area(b: &Aabb) -> f32 {
    let e = b.max - b.min;
    e.x * e.y + e.y * e.z + e.z * e.x
}

/// Bin of a centroid coordinate. The cast saturates and sends NaN to 0, so
/// the result is a valid bin for any input.
#[inline]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn bin_of(c: f32, lo: f32, scale: f32) -> usize {
    (((c - lo) * scale) as usize).min(SAH_BINS - 1)
}

struct Builder<'a> {
    boxes: &'a [Aabb],
    centroids: &'a [Vec3A],
    nodes: Vec<BvhNode>,
    faces: Vec<u32>,
}

impl Builder<'_> {
    /// Makes `node` the root of the tree of `faces[first..first + count]`.
    /// The recursion is at most [`Bvh::MAX_DEPTH`] deep.
    fn subdivide(&mut self, node: usize, first: usize, count: usize, depth: u32) {
        let range = &self.faces[first..first + count];
        let mut bounds = Aabb::EMPTY;
        let mut centroid_bounds = Aabb::EMPTY;
        for &f in range {
            bounds = bounds.union(self.boxes[f as usize]);
            centroid_bounds.grow(self.centroids[f as usize]);
        }
        self.nodes[node].set_aabb(bounds);

        if count <= Bvh::MAX_LEAF_FACES as usize {
            self.nodes[node].left_first = index_u32(first);
            self.nodes[node].count = index_u32(count);
            return;
        }

        let sah = if depth < SAH_MAX_DEPTH {
            self.sah_split(first, count, &centroid_bounds)
        } else {
            None
        };
        let mid = sah.unwrap_or_else(|| self.median_split(first, count, &centroid_bounds));
        debug_assert!(0 < mid && mid < count);

        let left = self.nodes.len();
        self.nodes.push(BvhNode::EMPTY);
        self.nodes.push(BvhNode::EMPTY);
        self.nodes[node].left_first = index_u32(left);
        self.nodes[node].count = 0;
        self.subdivide(left, first, mid, depth + 1);
        self.subdivide(left + 1, first + mid, count - mid, depth + 1);
    }

    /// Partitions the range at the cheapest binned plane and returns the size
    /// of the left part; `None` if no plane separates the centroids (they
    /// coincide, or the numbers overflow).
    fn sah_split(&mut self, first: usize, count: usize, centroid_bounds: &Aabb) -> Option<usize> {
        let lo = centroid_bounds.min.to_array();
        let extent = centroid_bounds.size().to_array();
        // Bins per mm. An axis is usable when this is a positive finite number.
        #[allow(clippy::cast_precision_loss)]
        let scale = extent.map(|e| SAH_BINS as f32 / e);
        let usable = |k: usize| extent[k] > 0.0 && scale[k].is_finite();

        let empty = Bin {
            bounds: Aabb::EMPTY,
            count: 0,
        };
        let mut bins = [[empty; SAH_BINS]; 3];
        for &f in &self.faces[first..first + count] {
            let c = self.centroids[f as usize].to_array();
            let b = self.boxes[f as usize];
            for k in 0..3 {
                if usable(k) {
                    let bin = &mut bins[k][bin_of(c[k], lo[k], scale[k])];
                    bin.bounds = bin.bounds.union(b);
                    bin.count += 1;
                }
            }
        }

        // Plane `i` separates bins `0..=i` from the rest.
        let mut best: Option<(usize, usize, u32)> = None;
        let mut best_cost = f32::INFINITY;
        for (k, axis_bins) in bins.iter().enumerate() {
            if !usable(k) {
                continue;
            }
            // Cost of the right side of each plane, from the last bin back.
            let mut right_cost = [0.0_f32; SAH_BINS - 1];
            let mut right = empty;
            for i in (0..SAH_BINS - 1).rev() {
                right.bounds = right.bounds.union(axis_bins[i + 1].bounds);
                right.count += axis_bins[i + 1].count;
                #[allow(clippy::cast_precision_loss)]
                {
                    right_cost[i] = if right.count == 0 {
                        f32::INFINITY
                    } else {
                        half_area(&right.bounds) * right.count as f32
                    };
                }
            }
            let mut left = empty;
            for i in 0..SAH_BINS - 1 {
                left.bounds = left.bounds.union(axis_bins[i].bounds);
                left.count += axis_bins[i].count;
                if left.count == 0 {
                    continue;
                }
                #[allow(clippy::cast_precision_loss)]
                let cost = half_area(&left.bounds) * left.count as f32 + right_cost[i];
                // False for an infinite or NaN cost: such a plane is never chosen.
                if cost < best_cost {
                    best_cost = cost;
                    best = Some((k, i, left.count));
                }
            }
        }
        let (axis, plane, left_count) = best?;

        // Same function as the binning, so the partition agrees with the counts.
        let centroids = self.centroids;
        let on_left = |f: u32| bin_of(centroids[f as usize][axis], lo[axis], scale[axis]) <= plane;
        let range = &mut self.faces[first..first + count];
        let mut i = 0;
        let mut j = count;
        while i < j {
            if on_left(range[i]) {
                i += 1;
            } else {
                j -= 1;
                range.swap(i, j);
            }
        }
        debug_assert_eq!(i, left_count as usize);
        // Both sides are non-empty by the choice of the plane; the check keeps
        // the recursion finite whatever happened above.
        (0 < i && i < count).then_some(i)
    }

    /// Halves the range at the median centroid along the widest axis.
    fn median_split(&mut self, first: usize, count: usize, centroid_bounds: &Aabb) -> usize {
        let extent = centroid_bounds.size().to_array();
        let mut axis = 0;
        for k in 1..3 {
            if extent[k] > extent[axis] {
                axis = k;
            }
        }
        let mid = count / 2;
        let centroids = self.centroids;
        self.faces[first..first + count].select_nth_unstable_by(mid, |&a, &b| {
            centroids[a as usize][axis]
                .total_cmp(&centroids[b as usize][axis])
                // Coincident centroids: any order would do, this one is fixed.
                .then(a.cmp(&b))
        });
        mid
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shapes;

    #[test]
    fn empty_box_is_missed_by_every_ray_and_is_infinitely_far() {
        let n = BvhNode::EMPTY;
        for dir in [Vec3A::X, Vec3A::NEG_Y, Vec3A::new(1.0, -2.0, 3.0)] {
            let slabs = Slabs::new(&Ray::new(Vec3A::ZERO, dir), 1.0);
            assert_eq!(slabs.enter(&n, f32::INFINITY), None);
        }
        assert_eq!(box_distance_squared(&n, [0.0; 3], 1.0), f32::INFINITY);
    }

    #[test]
    fn ray_parallel_to_a_slab_is_tested_by_containment() {
        let n = BvhNode {
            min: [0.0; 3],
            max: [10.0; 3],
            ..BvhNode::EMPTY
        };
        // On the face x = 0 of the box, along +z from outside.
        let on_face = Ray::new(Vec3A::new(0.0, 5.0, -20.0), Vec3A::Z);
        assert_eq!(
            Slabs::new(&on_face, 0.0).enter(&n, f32::INFINITY),
            Some(20.0)
        );
        let beside = Ray::new(Vec3A::new(-0.5, 5.0, -20.0), Vec3A::Z);
        assert_eq!(Slabs::new(&beside, 0.0).enter(&n, f32::INFINITY), None);
        // The margin widens the box.
        assert_eq!(
            Slabs::new(&beside, 1.0).enter(&n, f32::INFINITY),
            Some(19.0)
        );
        // Behind the origin, or beyond the limit.
        let away = Ray::new(Vec3A::new(5.0, 5.0, 20.0), Vec3A::Z);
        assert_eq!(Slabs::new(&away, 0.0).enter(&n, f32::INFINITY), None);
        assert_eq!(Slabs::new(&on_face, 0.0).enter(&n, 19.0), None);
    }

    /// Positions growing geometrically make the heuristic peel off one face at
    /// a time: the median fallback must take over and bound the height.
    #[test]
    fn height_is_bounded_on_adversarial_positions() {
        // Columns at 16^-31 .. 16^31 mm: each plane separates the last column
        // from all the others, which share the first bin. The strip is made
        // thin so that the areas do not overflow.
        let mut shape = shapes::grid(62, 1);
        for p in &mut shape.positions {
            #[allow(clippy::cast_possible_truncation)]
            let i = (p.x / shapes::GRID_CELL_MM).round() as i32;
            p.x = 16.0_f32.powi(i - 31);
            p.y *= 1e-3;
        }
        let bvh = Bvh::build(&shape.topology, &shape.positions);
        let depth = bvh.depth();
        assert!(
            depth > SAH_MAX_DEPTH,
            "the case is not adversarial: {depth}"
        );
        assert!(depth <= Bvh::MAX_DEPTH, "{depth}");
    }

    #[test]
    fn coincident_centroids_fall_back_to_the_median() {
        let mut shape = shapes::icosphere(4);
        shape.positions.fill(Vec3A::splat(3.0));
        let bvh = Bvh::build(&shape.topology, &shape.positions);
        // 320 faces halved down to leaves of at most four: 7 levels.
        assert_eq!(bvh.depth(), 7);
    }
}
