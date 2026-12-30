//! Symmetry of the body: the plane of the middle line and its reflection (D48).
//!
//! The body is its own mirror image through the plane `x = 0`: every vertex
//! has a twin at `(-x, y, z)`, bit for bit, and no face crosses the plane.
//! [`MirrorMap`] is that symmetry as a map of the mesh onto itself: vertex to
//! vertex, face to face, surface point to surface point. It is built once,
//! when the body is loaded, from the topology and the neutral positions; it
//! does not depend on the size, because the morph targets move a vertex and
//! its twin alike.
//!
//! Every morph target of `female-v1` is its own mirror image and moves no
//! vertex of the middle line sideways (`build_body` sees to it: the source
//! of `HipsCirc`/`Incr` did, by 0.1 mm). So on every body the skin and the
//! tailoring form are their own mirror images to the bit, and the middle
//! line is on the plane `x = 0` (`tests/body_mirror.rs`).
//!
//! **Sides.** `+X` is the body's left (decision D15): a face with `x > 0` is
//! [`Side::Left`]. With the mirror on, the left half is the one that is
//! drawn on and stored; a touch on a `Right` face is reflected first.
//!
//! **The middle line** is the ring of the edges that lie on the plane, in the
//! order a tailor reads it: from the pit of the throat down the centre front
//! to the crotch, up the centre back to the nape, then over the head and
//! back to the throat. Every vertex on it is its own twin.
//!
//! # Reflecting a point
//!
//! The mirror of the face `(a, b, c)` holds the twins of its vertices the
//! other way round (a reflection turns a face over), in one of three
//! rotations: the corners of a face and of its mirror correspond by a
//! *transposition*, and a point is reflected by exchanging two of its three
//! barycentric weights.
//!
//! In `f32` that exchange cannot be undone in general. A surface point
//! stores two weights, the third is `(1 - v) - u`: a weight of `1e-3` next
//! to the corner `v1` is stored with a step of `1e-10`, and after the
//! exchange of corners 0 and 1 it is the implicit weight, with the step of
//! the other two (`6e-8`). There are millions of canonical points on one
//! side for a few on the other: **no map between the canonical points of two
//! mirror faces is one to one**, whatever the rounding.
//!
//! So the reflection goes through a **lattice**: the weights as three
//! integers that sum to `2^24` ([`MIRROR_STEPS`]), each zero or at least
//! [`MIRROR_MIN_STEPS`] (the first multiple of the step that is not under
//! `BARY_SNAP`). On the lattice
//! - every point is canonical: with `u` and `v` multiples of `2^-24` in
//!   `[0, 1]`, `1 - v` and `(1 - v) - u` are exact, so the implicit weight is
//!   the third integer and a point of the side `v1`-`v2` has `u = fl(1 - v)`;
//! - exchanging two integers is exact, and the conditions above do not
//!   depend on the order of the corners.
//!
//! [`MirrorMap::point`] rounds the point to the lattice of its face (a move
//! of at most `2^-24` of the face in each weight: nanometres) and exchanges
//! the integers. Hence, for every point `p`:
//! - `point(p)` is canonical, on the same kind of element as `p` (vertex,
//!   edge or interior), on the mirror of that element;
//! - `point(point(p))` is `p` rounded to the lattice: `p` itself, to the bit,
//!   if `p` is on the lattice, as is every point `point` returns;
//! - so `point(point(point(p)))` is `point(p)`, to the bit, always;
//! - a point on the middle line (one of its vertices, or inside one of its
//!   edges) comes back as it is, in the same face, not rounded.

use glam::Vec3A;
use mou_math::tol::BARY_SNAP;

use super::asset::BodyAsset;
use super::refs::{BodyRefs, RefLineKey};
use crate::ids::{FaceId, HalfEdgeId, VertexId};
use crate::path::{PathPoint, SurfacePath};
use crate::surface_point::{Local, SurfacePoint};
use crate::topology::Topology;

/// Number of steps of the lattice of the reflection along a weight: `2^24`,
/// the largest for which every multiple of the step in `[0, 1]` is an `f32`.
pub const MIRROR_STEPS: u32 = 1 << 24;

/// The smallest weight of the lattice that is not zero, in steps: the first
/// multiple of `2^-24` that is at least `BARY_SNAP`, so that a point of the
/// lattice is canonical.
pub const MIRROR_MIN_STEPS: u32 = min_steps();

/// One step of the lattice, as a weight. A power of two: products with it
/// are exact.
const STEP: f32 = 1.0 / 16_777_216.0;

/// `MIRROR_STEPS` as a weight scale. Exact.
const SCALE: f32 = 16_777_216.0;

// The casts round a positive value under 2^24 towards zero: exact.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
const fn min_steps() -> u32 {
    // The product by a power of two is exact; the cast rounds it down.
    let steps = BARY_SNAP * SCALE;
    let floor = steps as u32;
    if (floor as f32) < steps {
        floor + 1
    } else {
        floor
    }
}

/// Which half of the body a face is on. `Left` is the body's left, `x > 0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
}

/// Which stretch of the middle line a segment of it belongs to. A segment
/// is an edge of the mesh: one the centre line covers only in part (the
/// nape is inside an edge) belongs to the centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CentrePart {
    /// The centre front, from the pit of the throat to the crotch.
    Front,
    /// The centre back, from the crotch to the nape.
    Back,
    /// Neck and head.
    Other,
}

/// Why a mesh has no mirror map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MirrorError {
    #[error("{positions} positions for {vertices} vertices")]
    Mismatch { positions: usize, vertices: usize },
    /// No vertex is at `(-x, y, z)`, bit for bit; or the position is not
    /// finite.
    #[error("vertex {vertex:?} has no mirror image")]
    UnpairedVertex { vertex: VertexId },
    /// Another vertex is at the same position, or at its mirror image twice:
    /// the positions do not say which is the twin of which.
    #[error("vertex {vertex:?} shares its position with another")]
    CoincidentVertices { vertex: VertexId },
    /// The face has vertices on both sides of the plane, or all three on it.
    #[error("face {face:?} is astride the plane of symmetry")]
    StraddlingFace { face: FaceId },
    /// The twins of the vertices of the face are not a face turned over.
    #[error("face {face:?} has no mirror image")]
    UnpairedFace { face: FaceId },
    /// The mesh does not touch the plane of symmetry.
    #[error("no vertex is on the plane of symmetry")]
    NoMidline,
    /// The vertex is on the plane and does not have exactly two neighbours
    /// on it.
    #[error("the middle line forks or ends at vertex {vertex:?}")]
    MidlineBranch { vertex: VertexId },
    /// The edges on the plane make more than one ring.
    #[error("the middle line is {on_ring} vertices of the {on_plane} on the plane: not one ring")]
    MidlineSplit { on_ring: usize, on_plane: usize },
    /// The line is not a chain of consecutive vertices of the middle line,
    /// or the two centres are not one after the other on it.
    #[error("reference line {line:?} does not run along the middle line")]
    CentreOffMidline { line: RefLineKey },
}

/// Bits of `MirrorMap::info`.
const CORNER_MASK: u8 = 0b11;
const RIGHT_BIT: u8 = 0b100;
const ON_PLANE_SHIFT: u8 = 3;

/// The symmetry of a body as a map of its mesh onto itself. See the
/// [module docs](self).
///
/// Every query is total and allocates nothing: an id that is not in the mesh
/// comes back as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MirrorMap {
    /// The twin of every vertex; itself, on the plane.
    vertex: Vec<u32>,
    /// The mirror of every face.
    face: Vec<u32>,
    /// Per face: in bits 0-1 the corner of the mirror face that holds the
    /// twin of corner 1 (which fixes the transposition, see `permute`), in
    /// bit 2 whether the face is on the right, in bits 3-5 which of its
    /// corners are on the plane.
    info: Vec<u8>,
    /// The ring of the vertices on the plane.
    midline: Vec<VertexId>,
    /// Segments `[first, end)` of the ring that are the centre front and the
    /// centre back; segment `i` joins `midline[i]` to the next vertex.
    front: [usize; 2],
    back: [usize; 2],
}

impl MirrorMap {
    /// The mirror map of a body, with the centre front and the centre back
    /// of its reference lines named on the middle line. On a body without
    /// those two lines the ring is that of [`MirrorMap::of_mesh`] and every
    /// segment is [`CentrePart::Other`].
    ///
    /// Run once, when the body is loaded: `O(n log n)` in the vertices.
    ///
    /// # Errors
    /// See [`MirrorError`]; nothing panics, whatever the asset holds.
    pub fn new(asset: &BodyAsset) -> Result<Self, MirrorError> {
        let mut map = Self::of_mesh(&asset.topology, &asset.neutral)?;
        map.name_centres(&asset.topology, &asset.refs)?;
        Ok(map)
    }

    /// The mirror map of any mesh that is its own mirror image through
    /// `x = 0`, vertex by vertex and bit for bit. The ring starts at its
    /// highest vertex and goes towards `+z` first; no segment is named.
    ///
    /// # Errors
    /// See [`MirrorError`].
    pub fn of_mesh(topo: &Topology, pos: &[Vec3A]) -> Result<Self, MirrorError> {
        let vertex = pair_vertices(topo, pos)?;
        let (face, info) = pair_faces(topo, pos, &vertex)?;
        let midline = ring(topo, pos, &vertex)?;
        Ok(Self {
            vertex,
            face,
            info,
            midline,
            front: [0, 0],
            back: [0, 0],
        })
    }

    /// The twin of `v`; `v` itself if it is on the middle line.
    #[inline]
    pub fn vertex(&self, v: VertexId) -> VertexId {
        self.vertex.get(v.index()).map_or(v, |&twin| VertexId(twin))
    }

    /// The mirror of `f`: never `f` itself.
    #[inline]
    pub fn face(&self, f: FaceId) -> FaceId {
        self.face.get(f.index()).map_or(f, |&image| FaceId(image))
    }

    /// The half of the body `f` is on. `Left` for a face not in the mesh.
    #[inline]
    pub fn side(&self, f: FaceId) -> Side {
        match self.info.get(f.index()) {
            Some(info) if info & RIGHT_BIT != 0 => Side::Right,
            _ => Side::Left,
        }
    }

    /// The mirror image of `p`: see the [module docs](self) for what holds
    /// to the bit. The result is canonical, as [`SurfacePoint::new`] gives
    /// it. A point on the middle line is returned as it is (in canonical
    /// form), and so is a point whose face is not in the mesh.
    #[inline]
    pub fn point(&self, p: SurfacePoint) -> SurfacePoint {
        let (Some(&image), Some(&info)) =
            (self.face.get(p.face.index()), self.info.get(p.face.index()))
        else {
            return p;
        };
        let p = p.canonical();
        let steps = lattice(p);
        // On the plane: every corner the point has a weight on is.
        let on_plane = info >> ON_PLANE_SHIFT;
        if (0..3).all(|corner| steps[corner] == 0 || on_plane & (1 << corner) != 0) {
            return p;
        }
        from_lattice(FaceId(image), permute(info, steps))
    }

    /// `p` rounded to the lattice of the reflection: `point(point(p))`. It
    /// is the form in which a point and its mirror image are each the image
    /// of the other to the bit; a point `point` returned is already in it.
    #[inline]
    pub fn settled(&self, p: SurfacePoint) -> SurfacePoint {
        self.point(self.point(p))
    }

    /// The mirror image of a point of a path. An edge point is its own
    /// image on an edge of the middle line; elsewhere its parameter `t`
    /// becomes `t` or `1 - t`, according to the half-edges that name the two
    /// edges, so the image of the image is `t` rounded to a multiple of
    /// `2^-53` (and `t` itself from `0.5` up).
    ///
    /// `topo` is the topology the map was built on. A point that names
    /// something not in it is returned as it is.
    pub fn path_point(&self, topo: &Topology, p: PathPoint) -> PathPoint {
        match p {
            PathPoint::Vertex(v) => PathPoint::Vertex(self.vertex(v)),
            PathPoint::Face(point) => PathPoint::Face(self.point(point)),
            PathPoint::Edge { edge, t } => {
                let h = edge.halfedge();
                let (Some(&image), Some(&info)) = (
                    self.face.get(h.face().index()),
                    self.info.get(h.face().index()),
                ) else {
                    return p;
                };
                if image >= topo.face_count() {
                    return p;
                }
                // `h` goes from corner `c` to the next; its image goes the
                // other way, so it leaves the corner that holds the twin of
                // the destination of `h`.
                let from = corner_image(info, (h.corner() + 1) % 3);
                let reversed = topo.halfedge(FaceId(image), from);
                let edge = topo.edge(reversed);
                let t = if edge.halfedge() == reversed {
                    // `1 - t` rounds to 1 for `t` under 2^-54: stay inside.
                    (1.0 - t).min(1.0 - f64::EPSILON / 2.0)
                } else {
                    t
                };
                PathPoint::Edge { edge, t }
            }
        }
    }

    /// The mirror image of `path` into `out` (cleared first), point by
    /// point and in the same order. Allocates nothing once `out` has the
    /// capacity.
    ///
    /// The image of a valid path is valid, unless two consecutive points
    /// are closer than a step of the lattice (`2^-24` of a face, `2^-53` of
    /// an edge) and so have the same image: `out` then repeats a point.
    pub fn path(&self, topo: &Topology, path: &SurfacePath, out: &mut SurfacePath) {
        out.points.clear();
        out.closed = path.closed;
        out.points
            .extend(path.points.iter().map(|&p| self.path_point(topo, p)));
    }

    /// The middle line: the ring of the vertices on the plane of symmetry,
    /// each joined to the next by an edge and the last to the first. On a
    /// body it starts at the pit of the throat and goes down the front.
    #[inline]
    pub fn midline(&self) -> &[VertexId] {
        &self.midline
    }

    /// The part of segment `i` of the middle line, the one from
    /// `midline()[i]` to the next vertex of the ring. `Other` out of range.
    #[inline]
    pub fn midline_part(&self, i: usize) -> CentrePart {
        if (self.front[0]..self.front[1]).contains(&i) {
            CentrePart::Front
        } else if (self.back[0]..self.back[1]).contains(&i) {
            CentrePart::Back
        } else {
            CentrePart::Other
        }
    }

    /// The vertices of the centre front, from the pit of the throat to the
    /// crotch: the ends of its segments. Empty if the body has no such line.
    ///
    /// A reference line may end inside an edge of the middle line (the
    /// centre back does, at the nape): the whole edge is then part of the
    /// centre, so the chain reaches a little past the end of the line.
    #[inline]
    pub fn centre_front(&self) -> &[VertexId] {
        self.chain(self.front)
    }

    /// The vertices of the centre back in the order of the ring: from the
    /// crotch **up** to the nape. Empty if the body has no such line.
    #[inline]
    pub fn centre_back(&self) -> &[VertexId] {
        self.chain(self.back)
    }

    /// The vertices at the ends of the segments `[first, end)`. A chain
    /// never wraps: the ring starts where the front does.
    fn chain(&self, [first, end]: [usize; 2]) -> &[VertexId] {
        if first == end {
            return &[];
        }
        self.midline.get(first..=end).unwrap_or(&[])
    }

    /// Turns the ring so that it starts with the centre front, and finds
    /// the centre back on it.
    fn name_centres(&mut self, topo: &Topology, refs: &BodyRefs) -> Result<(), MirrorError> {
        let (Some(front), Some(back)) = (
            refs.line(RefLineKey::CenterFront),
            refs.line(RefLineKey::CenterBack),
        ) else {
            return Ok(());
        };
        let off = |line| MirrorError::CentreOffMidline { line };
        let n = self.midline.len();

        // The front: the ring starts at its first vertex and follows it.
        let line = RefLineKey::CenterFront;
        let chain = chain_of(topo, front).ok_or(off(line))?;
        let start = self.midline.iter().position(|&v| v == chain[0]);
        self.midline.rotate_left(start.ok_or(off(line))?);
        if self.midline.get(1) != Some(&chain[1]) {
            self.midline[1..].reverse();
        }
        let segments = chain.len() - 1;
        if segments >= n || self.midline[..=segments] != chain[..] {
            return Err(off(line));
        }
        self.front = [0, segments];

        // The back runs from the nape down: on the ring, backwards, and
        // after the front.
        let line = RefLineKey::CenterBack;
        let mut chain = chain_of(topo, back).ok_or(off(line))?;
        chain.reverse();
        let segments = chain.len() - 1;
        let first = self.midline.iter().position(|&v| v == chain[0]);
        let first = first.ok_or(off(line))?;
        let end = first + segments;
        if first < self.front[1] || end >= n || self.midline[first..=end] != chain[..] {
            return Err(off(line));
        }
        self.back = [first, end];
        Ok(())
    }
}

/// The vertices of the edges a centre line runs along, in its order: at
/// least two. The line is made of vertices; its first and its last point
/// may be inside an edge (the nape of the body is), and the chain then
/// reaches the far end of that edge. `None` for any other line.
fn chain_of(topo: &Topology, line: &SurfacePath) -> Option<Vec<VertexId>> {
    let vertex_of = |p: &PathPoint| match *p {
        PathPoint::Vertex(v) => Some(v),
        _ => None,
    };
    // The end of the edge of `p` that is not `near`, the next point inwards.
    let far_end = |p: &PathPoint, near: Option<&PathPoint>| match *p {
        PathPoint::Vertex(v) => Some(v),
        PathPoint::Edge { edge, .. } if edge.0 < topo.halfedge_count() => {
            let near = near.and_then(vertex_of)?;
            match topo.edge_vertices(edge) {
                [a, b] if a == near => Some(b),
                [a, b] if b == near => Some(a),
                _ => None,
            }
        }
        _ => None,
    };
    let [first, inner @ .., last] = line.points.as_slice() else {
        return None;
    };
    let mut chain = Vec::with_capacity(line.points.len());
    chain.push(far_end(first, inner.first().or(Some(last)))?);
    for p in inner {
        chain.push(vertex_of(p)?);
    }
    chain.push(far_end(last, inner.last().or(Some(first)))?);
    Some(chain)
}

/// The corner of the mirror face that holds the twin of `corner`.
///
/// The mirror of `(a, b, c)` holds `a', c', b'` in some rotation. If `b'` is
/// at corner `k`, the half-edge `b' -> a'` puts `a'` at `k + 1` and `c'` at
/// `k + 2`: the correspondence exchanges two corners and keeps the third.
#[inline]
fn corner_image(info: u8, corner: u8) -> u8 {
    let k = info & CORNER_MASK;
    match corner {
        0 => (k + 1) % 3,
        1 => k,
        _ => (k + 2) % 3,
    }
}

/// The weights of a point of the lattice, moved to the corners of the
/// mirror face.
#[inline]
fn permute(info: u8, steps: [u32; 3]) -> [u32; 3] {
    let mut image = [0; 3];
    for corner in 0..3_u8 {
        image[usize::from(corner_image(info, corner))] = steps[usize::from(corner)];
    }
    image
}

/// A weight in steps of the lattice, to the nearest.
#[inline]
// A weight is in [0, 1]: the product is exact and at most 2^24.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn to_steps(weight: f32) -> u32 {
    (weight * SCALE).round_ties_even() as u32
}

/// The canonical point `p` on the lattice: three weights in steps that sum
/// to [`MIRROR_STEPS`], each zero where the weight of `p` is zero and at
/// least [`MIRROR_MIN_STEPS`] elsewhere. A point of the lattice is given
/// back as it is.
#[inline]
fn lattice(p: SurfacePoint) -> [u32; 3] {
    let mut steps = [0; 3];
    match p.local() {
        Local::Corner(corner) => steps[usize::from(corner)] = MIRROR_STEPS,
        Local::Side { corner, s } => {
            let along = to_steps(s).clamp(MIRROR_MIN_STEPS, MIRROR_STEPS - MIRROR_MIN_STEPS);
            steps[usize::from(corner)] = MIRROR_STEPS - along;
            steps[usize::from((corner + 1) % 3)] = along;
        }
        Local::Interior => {
            let [_, w1, w2] = p.barycentric();
            let mut n1 = to_steps(w1).max(MIRROR_MIN_STEPS);
            let mut n2 = to_steps(w2).max(MIRROR_MIN_STEPS);
            // What is left for corner 0. Rounding can leave a step or two
            // less than the least weight: the larger of the other two pays
            // (it is far above the least: the three sum to 2^24).
            let most = MIRROR_STEPS - MIRROR_MIN_STEPS;
            let excess = (n1 + n2).saturating_sub(most);
            if n1 >= n2 {
                n1 -= excess;
            } else {
                n2 -= excess;
            }
            steps = [MIRROR_STEPS - n1 - n2, n1, n2];
        }
    }
    steps
}

/// The point of `face` with these weights of the lattice. Canonical: see
/// the [module docs](self).
#[inline]
// A count of steps is at most 2^24: exact in `f32`, and so is the product.
#[allow(clippy::cast_precision_loss)]
fn from_lattice(face: FaceId, steps: [u32; 3]) -> SurfacePoint {
    SurfacePoint {
        face,
        uv: [steps[1] as f32 * STEP, steps[2] as f32 * STEP],
    }
}

/// The twin of every vertex: the one at `(-x, y, z)`, bit for bit.
///
/// The vertices are sorted by `(y, z, |x|)`; the twins are then next to
/// each other, and anything else with the same key is an error.
pub(super) fn pair_vertices(topo: &Topology, pos: &[Vec3A]) -> Result<Vec<u32>, MirrorError> {
    let n = topo.vertex_count() as usize;
    if pos.len() != n {
        return Err(MirrorError::Mismatch {
            positions: pos.len(),
            vertices: n,
        });
    }
    // Adding zero turns -0.0 into +0.0, which has other bits.
    let key = |v: u32| {
        let p = pos[v as usize];
        [
            (p.y + 0.0).to_bits(),
            (p.z + 0.0).to_bits(),
            p.x.abs().to_bits(),
        ]
    };
    let mut order: Vec<u32> = (0..topo.vertex_count()).collect();
    if let Some(&vertex) = order.iter().find(|&&v| !pos[v as usize].is_finite()) {
        return Err(MirrorError::UnpairedVertex {
            vertex: VertexId(vertex),
        });
    }
    order.sort_unstable_by_key(|&v| (key(v), v));

    let mut twin = vec![0; n];
    let mut rest = order.as_slice();
    while let Some(&first) = rest.first() {
        let same = rest.iter().take_while(|&&v| key(v) == key(first)).count();
        let x = |v: u32| pos[v as usize].x;
        match rest[..same] {
            [v] if x(v) == 0.0 => twin[v as usize] = v,
            [v] => {
                return Err(MirrorError::UnpairedVertex {
                    vertex: VertexId(v),
                });
            }
            // Same `|x|`: twins if the signs differ.
            [a, b] if x(a) != 0.0 && (x(a) > 0.0) != (x(b) > 0.0) => {
                twin[a as usize] = b;
                twin[b as usize] = a;
            }
            _ => {
                return Err(MirrorError::CoincidentVertices {
                    vertex: VertexId(first),
                });
            }
        }
        rest = &rest[same..];
    }
    Ok(twin)
}

/// The mirror of every face and its `info` byte.
fn pair_faces(
    topo: &Topology,
    pos: &[Vec3A],
    twin: &[u32],
) -> Result<(Vec<u32>, Vec<u8>), MirrorError> {
    let faces = topo.face_count();
    let mut image = Vec::with_capacity(faces as usize);
    let mut info = Vec::with_capacity(faces as usize);
    for f in (0..faces).map(FaceId) {
        let [a, b, c] = topo.face_vertices(f);
        let twin_of = |v: VertexId| VertexId(twin[v.index()]);

        // The side, read from the corners that are not on the plane.
        let mut byte = 0;
        let (mut left, mut right) = (false, false);
        for (corner, v) in (0..3_u8).zip([a, b, c]) {
            let x = pos[v.index()].x;
            left |= x > 0.0;
            right |= x < 0.0;
            if twin_of(v) == v {
                byte |= 1 << (ON_PLANE_SHIFT + corner);
            }
        }
        if left == right {
            return Err(MirrorError::StraddlingFace { face: f });
        }
        if right {
            byte |= RIGHT_BIT;
        }

        // The mirror face is the one of the half-edge `b' -> a'`, with `c'`
        // at its third corner.
        let reversed: Option<HalfEdgeId> = topo
            .outgoing(twin_of(b))
            .find(|&h| topo.dest(h) == twin_of(a));
        let reversed = reversed
            .filter(|&h| topo.origin(h.prev()) == twin_of(c) && h.face() != f)
            .ok_or(MirrorError::UnpairedFace { face: f })?;
        image.push(reversed.face().0);
        info.push(byte | reversed.corner());
    }
    Ok((image, info))
}

/// The ring of the vertices on the plane, from the highest towards `+z`.
fn ring(topo: &Topology, pos: &[Vec3A], twin: &[u32]) -> Result<Vec<VertexId>, MirrorError> {
    let on_plane = |v: VertexId| twin[v.index()] == v.0;
    let count = (0..topo.vertex_count())
        .filter(|&v| on_plane(VertexId(v)))
        .count();
    // The two neighbours of a vertex along the plane.
    let beside = |v: VertexId| {
        let mut near = topo.neighbors(v).filter(|&w| on_plane(w));
        match (near.next(), near.next(), near.next()) {
            (Some(a), Some(b), None) => Ok([a, b]),
            _ => Err(MirrorError::MidlineBranch { vertex: v }),
        }
    };
    let height = |v: &VertexId| pos[v.index()].y;
    let top = (0..topo.vertex_count())
        .map(VertexId)
        .filter(|&v| on_plane(v))
        .reduce(|best, v| if height(&v) > height(&best) { v } else { best })
        .ok_or(MirrorError::NoMidline)?;

    let [a, b] = beside(top)?;
    let mut next = if pos[b.index()].z > pos[a.index()].z {
        b
    } else {
        a
    };
    let mut line = Vec::with_capacity(count);
    line.push(top);
    let mut previous = top;
    while next != top && line.len() < count {
        line.push(next);
        let [a, b] = beside(next)?;
        (previous, next) = (next, if a == previous { b } else { a });
    }
    if next != top || line.len() != count {
        return Err(MirrorError::MidlineSplit {
            on_ring: line.len(),
            on_plane: count,
        });
    }
    Ok(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_weight_of_the_lattice_is_the_first_not_under_the_snap() {
        #[allow(clippy::cast_precision_loss)]
        let weight = |steps: u32| steps as f32 * STEP;
        assert!(weight(MIRROR_MIN_STEPS) >= BARY_SNAP);
        assert!(weight(MIRROR_MIN_STEPS - 1) < BARY_SNAP);
        assert_eq!(MIRROR_MIN_STEPS, 1678);
    }

    /// Every point of the lattice near the corners and the sides, where the
    /// least weight decides: canonical, and read back as it was written.
    #[test]
    fn a_point_of_the_lattice_is_canonical_and_stays() {
        let near = [
            0,
            MIRROR_MIN_STEPS,
            MIRROR_MIN_STEPS + 1,
            5_000_001,
            1 << 23,
            (1 << 23) + 1,
        ];
        let mut seen = 0;
        for n1 in near {
            for n2 in near {
                let Some(n0) = MIRROR_STEPS.checked_sub(n1 + n2) else {
                    continue;
                };
                if n0 != 0 && n0 < MIRROR_MIN_STEPS {
                    continue;
                }
                for steps in [[n0, n1, n2], [n1, n2, n0], [n2, n0, n1]] {
                    let p = from_lattice(FaceId(0), steps);
                    assert!(p.is_canonical(), "{steps:?}");
                    assert_eq!(lattice(p), steps);
                    seen += 1;
                }
            }
        }
        assert!(seen > 60);
    }
}
