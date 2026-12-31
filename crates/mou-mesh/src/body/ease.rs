//! Ease: the working surface as a function of the form (D53; the candidate
//! "clamped" of the probe M3-T28, `docs/DECISIONS.md`).
//!
//! A garment is traced on `ease(form(skin))`: the same topology as the form,
//! every vertex moved **along the unit normal the form has there** (but for
//! a few vertices of step 4), by a *lift* in millimetres. The lift is the
//! ease, held back where the body leaves no room for it.
//!
//! # Why the lift is held back
//!
//! An offset by `e` of a surface is a surface without folds exactly where
//! `e` is less than the radius of the largest ball that touches the surface
//! at the point from outside and holds nothing of it (the distance to the
//! medial axis: half the gap of a cleft, the radius of a hollow; Blum, "A
//! transformation for extracting new descriptors of shape", 1967; the reach
//! of Federer, "Curvature measures", 1959). At the bottom of the armpit and
//! of the crotch two walls stand 30° to 60° apart: a surface at `e` from
//! both does not exist under `e / sin` of half that angle from the bottom,
//! and the plain offset turns its faces over there (4,200 mm² at 10 mm on
//! the worst size).
//!
//! So a vertex is lifted by the ease or by [`EASE_ROOM_SHARE`] of that
//! radius (its *room*), whichever is less: in a cleft narrower than twice
//! the ease the two walls stop short of meeting, the garment is nearer to
//! the body than the ease, and a girth that passes there gains less than
//! `2π · ease`.
//!
//! # The field
//!
//! The room depends on the form and not on the ease, so it is found once
//! per form ([`EaseField::rebuild`]) and [`apply_ease`] is one pass.
//!
//! 1. **Directions.** The area-weighted normals ([`vertex_normals`]), made
//!    mirror images to the bit where the form is (see *Mirror images*).
//! 2. **Room.** The largest `r` for which the ball of radius `r` centred at
//!    `p + r n` is empty, up to the room the largest ease needs
//!    (`reach / EASE_ROOM_SHARE`). The form is a mesh with edges of about
//!    20 mm, where a ball that touches at a vertex of a shallow hollow
//!    always holds a little of the faces around: the ball counts as empty
//!    if its centre is [`EASE_ROOM_CLEAR`] of `r` from the form, or more.
//!    One closest-point query tells that a vertex has all the room (nineteen
//!    in twenty have). For the others the ball shrinks (Ma, Bae, Choi, "3D
//!    medial axis point approximation using nearest neighbors and the
//!    normal field", 2012): the nearest point found in a ball rules out
//!    every radius down to the one that leaves that point on the edge of
//!    the ball, in closed form, and that radius is tried next: four balls
//!    on average.
//! 3. **No step.** Next to a held vertex a free one would be a step of a
//!    whole ease: the pieces would pull half as much again there, and
//!    still fold. So the lift changes along an edge by [`EASE_SLOPE`] of
//!    its length at most. The largest lift that obeys this under the caps
//!    `c_w = EASE_ROOM_SHARE · room_w` and under the ease `e` is
//!
//!    ```text
//!    lift_e(v) = min over w of ( min(e, c_w) + s · d(v, w) )
//!              = min( e, G(v) ),        G(v) = min over w of ( c_w + s · d(v, w) )
//!    ```
//!
//!    with `d` the length of the shortest path along the edges and `s` the
//!    slope (the term `w = v` gives `e`; no other term with `e` is under
//!    it). `G` does not depend on the ease: it is the distance transform of
//!    the caps on the graph of the edges, found by Dijkstra's algorithm
//!    (1959) from the held vertices, and it is all the field keeps.
//! 4. **No face turned over.** Steps 2 and 3 leave a few faces that an ease
//!    turns over (on the sizes: twelve at the most, 92 mm² at 10 mm and
//!    174 mm² at 20 mm): at the very bottom of the crotch and of the
//!    armpit, where three held vertices stop at different lifts, and on
//!    details finer than the ease that have all the room (the nipple, the
//!    crease of the elbow), where the normals of a small face part. With
//!    the lifts `min(e, G)` the normal of a face is a quadratic in `e`
//!    between two stops of its vertices, so the first ease that turns it
//!    over is known exactly, and the face is mended:
//!    - if a vertex of it is already held (a cleft), the three are held at
//!      [`EASE_FOLD_SHARE`] of that ease: the face stays as it was a little
//!      before folding;
//!    - if the three are moving (a fine detail), each takes the mean of its
//!      direction and those of its neighbours: the detail is lifted in one
//!      piece and keeps the whole ease. Holding it instead would dent the
//!      bust point: at 20 mm the bust girth of size 50 would gain 0.69 of
//!      `2π · ease` instead of 0.90. On the sizes 12 to 22 vertices are
//!      turned, by 23° at the most.
//!
//!    Then step 3 again, and the faces are looked at again, at most
//!    [`EASE_FOLD_ROUNDS`] times; from the round [`EASE_EVEN_ROUNDS`] on,
//!    every face that still folds is held.
//!
//! Consequences, by construction: at ease 0 the surface is the form to the
//! bit; the lift of every vertex grows with the ease and never exceeds it
//! (the surfaces are nested); a vertex with room is lifted by exactly the
//! ease; no wearable face is turned over at any ease the field holds, if
//! step 4 came to an end ([`EaseFieldStats::folds_left`]).
//!
//! # What is lifted
//!
//! Every vertex. Those of a wearable face (trunk, legs, arms) as above;
//! those of head, hands and feet alone by the ease, without holding back:
//! no piece is cut there, and the surface stays in one piece at the neck,
//! the wrists and the ankles.
//!
//! # Mirror images
//!
//! The ease of a form that is its own mirror image through `x = 0` is its
//! own mirror image **to the bit**, as the form is (see
//! [`form`](super::form)): a line mirrored onto the other half must be a
//! line of the same surface. Normals are sums over the faces in the order
//! of the faces, and a closest point is found on triangles whose corners
//! come in another order: two mirror vertices get normals and rooms that
//! differ in their last bits. So, where the positions of the two are mirror
//! images to the bit, the second takes the mirror image of the direction
//! of the first, both take the smaller cap, and a vertex of the plane gets
//! a direction in the plane; after step 2 and after every round of step 4.
//! The distance transform needs no such care: the value of a vertex is the
//! smallest, over the paths that reach it, of a sum taken in the order of
//! the path, and mirror paths have the same lengths to the bit.
//!
//! [`EaseField::rebuild`] and [`apply_ease`] are pure functions of what
//! they are given: fixed orders, no hash map, only `+ − × ÷ √` in `f32`
//! (in `f64` for the folds of step 4). Neither allocates once the field and
//! the workspace have been used with the body.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::{DVec3, Vec3A};

use super::asset::BodyAsset;
use super::mirror::pair_vertices;
use super::refs::RefLineKey;
use crate::bvh::Bvh;
use crate::ids::VertexId;
use crate::normals::vertex_normals;
use crate::topology::Topology;

/// The largest ease a field built by [`EaseField::rebuild`] holds, mm: the
/// end of the slider (plan M3-d, section 2).
pub const EASE_MAX_MM: f32 = 20.0;

/// The share of its room (the radius of the largest empty ball that touches
/// the form there) that the lift of a vertex may take.
pub const EASE_ROOM_SHARE: f32 = 0.8;

/// A ball of radius `r` is empty if its centre is this share of `r` from
/// the form, or more.
pub const EASE_ROOM_CLEAR: f32 = 0.9;

/// The lift changes along an edge by this share of its length at most.
pub const EASE_SLOPE: f32 = 0.25;

/// How many balls are tried for the room of a vertex at the most; a vertex
/// whose room is not found by then has none. On a crease every ball holds a
/// wall, whatever its radius, and the radii go down by a constant ratio
/// (0.8 to 0.94 on the sizes) until [`EASE_ROOM_LEAST_MM`] or this count
/// ends the search: some thirty vertices of a size. The others take four
/// balls on average.
pub const EASE_ROOM_STEPS: u32 = 24;

/// A ball is tried this share of its radius under the radius at which the
/// point found in the last one would be on its edge: clear of the rounding
/// of the distance.
pub const EASE_ROOM_SLACK: f32 = 1e-3;

/// A room under this, mm, is none: the bottom of a crease.
pub const EASE_ROOM_LEAST_MM: f32 = 0.1;

/// The vertices of a face that an ease `e` would turn over in a cleft are
/// held at this share of `e`: the face stays as it is a little before it
/// folds.
pub const EASE_FOLD_SHARE: f32 = 0.8;

/// How many times the faces that would fold are mended: mending one changes
/// the faces around. Measured: two rounds at the most on the sizes, three
/// at the ends of the sliders, five on 200 bodies anywhere inside the
/// limits of the fit.
pub const EASE_FOLD_ROUNDS: u32 = 8;

/// In how many of those rounds a face whose vertices are all moving has its
/// directions evened; after that it is held as the others. Evening comes to
/// rest on the mean of the directions around, which on a body with deep
/// folds of its own (waist 1050 mm, bust 1250 mm) can still turn a face
/// over: holding always ends.
pub const EASE_EVEN_ROUNDS: u32 = 2;

/// What [`apply_ease`] did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EaseStats {
    /// The largest lift of a vertex, mm: the ease asked for, or the reach
    /// of the field if that is less.
    pub max_mm: f32,
    /// Area, on the surface with ease, of the wearable faces the ease has
    /// turned over, mm²: those whose normal is more than a right angle away
    /// from the one they have on the form.
    pub folded_mm2: f32,
    /// How many vertices are lifted by less than `max_mm`: those in a
    /// cleft, and their neighbours.
    pub held: u32,
}

/// What [`EaseField::rebuild`] found on a form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EaseFieldStats {
    /// Vertices without all the room the reach of the field needs: those
    /// the room was searched for.
    pub searched: u32,
    /// Vertices the largest ease of the field does not lift in full: the
    /// searched ones and those the slope ties to them.
    pub held: u32,
    /// Closest-point queries made.
    pub queries: u32,
    /// Faces mended because an ease within the reach would turn them over,
    /// summed over the rounds (a face mended twice counts twice), and the
    /// rounds it took.
    pub mended: u32,
    pub fold_rounds: u32,
    /// Faces that an ease within the reach still turns over after
    /// [`EASE_FOLD_ROUNDS`] rounds: zero on the bodies of the sizes.
    pub folds_left: u32,
}

/// The working memory of [`EaseField::rebuild`], and what it knows of the
/// body: one per body asset. Sized on the first call and reused, without
/// allocating, by the following ones.
#[derive(Debug, Clone, Default)]
pub struct EaseWorkspace {
    /// Which body the lists below are of: id, topology hash, vertices,
    /// faces.
    fitted: Option<(u32, u64, usize, usize)>,
    /// Per vertex: whether a wearable face has it.
    wearable: Vec<bool>,
    /// Per wearable vertex `v`, its wearable neighbours:
    /// `ring[ring_start[v]..ring_start[v + 1]]`.
    ring_start: Vec<u32>,
    ring: Vec<u32>,
    /// The mirror twin of every vertex on the neutral body; empty if the
    /// neutral body is not its own mirror image.
    twin: Vec<u32>,
    /// The tree of the form: built on the first form, refitted afterwards.
    bvh: Option<Bvh>,
    /// A round of folds: the caps it leaves, the vertices whose direction
    /// it evens (each once: `marked`) and their new directions.
    cap: Vec<f32>,
    marked: Vec<bool>,
    evened: Vec<u32>,
    direction: Vec<Vec3A>,
    /// The vertices whose lift is not settled yet, nearest first: the bits
    /// of the lift (not negative: in order as integers) and the vertex.
    queue: BinaryHeap<Reverse<(u32, u32)>>,
}

impl EaseWorkspace {
    /// The lists of the body of `asset`. Allocates only when the body
    /// changes: on the first call.
    fn fit(&mut self, asset: &BodyAsset) {
        let topo = &asset.topology;
        let n = topo.vertex_count() as usize;
        let key = Self::key(asset);
        if self.fitted == Some(key) {
            return;
        }
        self.wearable.clear();
        self.wearable.resize(n, false);
        for (tri, zone) in topo.triangles().iter().zip(&asset.zones) {
            if zone.is_wearable() {
                for &v in tri {
                    self.wearable[v as usize] = true;
                }
            }
        }
        self.ring.clear();
        self.ring_start.clear();
        self.ring_start.push(0);
        for v in 0..topo.vertex_count() {
            if self.wearable[v as usize] {
                let wearable = &self.wearable;
                let around = topo.neighbors(VertexId(v)).map(|w| w.0);
                self.ring.extend(around.filter(|&w| wearable[w as usize]));
            }
            self.ring_start.push(index_u32(self.ring.len()));
        }
        self.twin = pair_vertices(topo, &asset.neutral).unwrap_or_default();
        self.bvh = None;
        self.cap.clear();
        self.cap.reserve(n);
        self.marked.clear();
        self.marked.resize(n, false);
        self.evened.clear();
        self.evened.reserve(n);
        self.direction.clear();
        self.direction.reserve(n);
        // Every vertex enters the queue once as a source at most, and once
        // more for each edge that lowers it.
        self.queue.clear();
        self.queue.reserve(n + self.ring.len());
        self.fitted = Some(key);
    }

    /// Makes ready, ahead of the first [`EaseField::rebuild`] with `asset`,
    /// what it would otherwise do itself: the lists of the body, and a copy
    /// of `tree`, which the rebuild then refits instead of building one. For
    /// whoever splits the work of a field over two slices of a frame (the
    /// service engines of `mou-core`, D112) and has a tree of the body
    /// already: building one is about half of a first field. `true` if it
    /// did anything; nothing, and no allocation, once the workspace is
    /// fitted to `asset` and has a tree.
    ///
    /// `tree` can be of any shape of the body: the field depends only on
    /// the surface it is rebuilt on, not on the one the tree was built on. A tree is a partition of the faces; a
    /// refit gives every node the exact box of its faces on the new surface,
    /// and [`Bvh::closest_point`] returns the closest point whatever the
    /// partition (among faces at the same distance, the lowest id).
    ///
    /// # Panics
    /// If `tree` does not have the faces of `asset`.
    pub fn prepare(&mut self, asset: &BodyAsset, tree: &Bvh) -> bool {
        assert_eq!(
            tree.faces().len(),
            asset.topology.triangles().len(),
            "a tree of the body"
        );
        if self.is_prepared(asset) {
            return false;
        }
        self.fit(asset);
        if self.bvh.is_none() {
            self.bvh = Some(tree.clone());
        }
        true
    }

    /// Whether the workspace is fitted to `asset` and has a tree: the next
    /// [`EaseField::rebuild`] with `asset` refits it, without building.
    pub fn is_prepared(&self, asset: &BodyAsset) -> bool {
        self.bvh.is_some() && self.fitted == Some(Self::key(asset))
    }

    fn key(asset: &BodyAsset) -> (u32, u64, usize, usize) {
        let topo = &asset.topology;
        (
            asset.meta.body_id,
            asset.meta.topology_hash,
            topo.vertex_count() as usize,
            topo.triangles().len(),
        )
    }

    /// The pairs of mirror vertices `(i, k)`, `i < k`, whose positions in
    /// `surface` are mirror images to the bit, and the vertices of the plane
    /// `x = 0` as `(i, i)`.
    fn mirror_pairs<'a>(
        &'a self,
        surface: &'a [Vec3A],
    ) -> impl Iterator<Item = (usize, usize)> + 'a {
        self.twin.iter().enumerate().filter_map(|(i, &k)| {
            let k = k as usize;
            let (p, q) = (surface[i], surface[k]);
            // Exact comparisons: the point. False for NaN.
            #[allow(clippy::float_cmp)]
            let mirrored = p.x == -q.x && p.y == q.y && p.z == q.z;
            (k >= i && mirrored).then_some((i, k))
        })
    }
}

/// Where in `[from, to]` the quadratic `q0 + q1 e + q2 e²` becomes
/// negative: `from` if it is so there already, else the root it goes down
/// through, if that is in the interval.
///
/// A quadratic with two roots goes down through
/// `(−q1 − √Δ) / 2 q2`, whatever the sign of `q2` (the slope there is
/// `−√Δ`). For `q1 < 0` the numerator cancels, and the same root is taken
/// from the product of the two, `q0 / q2`: `2 q0 / (−q1 + √Δ)`.
fn goes_negative(q0: f64, q1: f64, q2: f64, from: f64, to: f64) -> Option<f64> {
    if q0 + from * (q1 + from * q2) < 0.0 {
        return Some(from);
    }
    let disc = q1 * q1 - 4.0 * q2 * q0;
    if disc <= 0.0 && q2 != 0.0 {
        return None;
    }
    let root = if q1 < 0.0 {
        2.0 * q0 / (disc.sqrt() - q1)
    } else if q2 != 0.0 {
        (-q1 - disc.sqrt()) / (2.0 * q2)
    } else {
        // A line that does not go down.
        return None;
    };
    (root >= from && root <= to).then_some(root)
}

#[allow(clippy::cast_possible_truncation)]
fn index_u32(i: usize) -> u32 {
    debug_assert!(u32::try_from(i).is_ok());
    i as u32
}

/// What the ease needs to know of a form: see the [module docs](self).
///
/// One per body; [`EaseField::rebuild`] when the form changes (another
/// size, another amount of form), not when the ease does.
#[derive(Debug, Clone, PartialEq)]
pub struct EaseField {
    /// The unit normal of the form at every vertex.
    normals: Vec<Vec3A>,
    /// The most every vertex is lifted, mm: `G` of the module docs;
    /// infinite where nothing holds the vertex.
    most: Vec<f32>,
    /// The wearable faces.
    faces: Vec<[u32; 3]>,
    /// The largest ease the field holds, mm.
    reach_mm: f32,
}

impl Default for EaseField {
    fn default() -> Self {
        Self::new()
    }
}

impl EaseField {
    /// A field of no body: [`apply_ease`] accepts it for a surface without
    /// vertices only.
    pub const fn new() -> Self {
        Self {
            normals: Vec::new(),
            most: Vec::new(),
            faces: Vec::new(),
            reach_mm: 0.0,
        }
    }

    /// The field of the form `surface` of the body of `asset`, for eases up
    /// to [`EASE_MAX_MM`].
    ///
    /// The result depends only on `asset` and `surface`. Allocates nothing
    /// once the field and `ws` have been used with `asset`.
    ///
    /// # Panics
    /// If `surface` does not have one position per vertex of `asset`.
    pub fn rebuild(
        &mut self,
        asset: &BodyAsset,
        surface: &[Vec3A],
        ws: &mut EaseWorkspace,
    ) -> EaseFieldStats {
        self.rebuild_up_to(asset, surface, EASE_MAX_MM, ws)
    }

    /// [`EaseField::rebuild`] for eases up to `reach_mm` (zero for one that
    /// is negative or not a number): for measuring what a longer slider
    /// would give. A field of another reach is another field also at the
    /// eases both hold: a face that folds between the two reaches is mended
    /// in the larger one, and a mend holds at every ease (on the sizes the
    /// bust girth at 20 mm gains up to 0.02 of `2π · ease` less in a field
    /// that reaches 35 mm).
    ///
    /// # Panics
    /// As [`EaseField::rebuild`].
    pub fn rebuild_up_to(
        &mut self,
        asset: &BodyAsset,
        surface: &[Vec3A],
        reach_mm: f32,
        ws: &mut EaseWorkspace,
    ) -> EaseFieldStats {
        let _span = tracing::trace_span!("ease_field").entered();
        let topo = &asset.topology;
        let n = topo.vertex_count() as usize;
        assert_eq!(surface.len(), n, "one position per vertex");
        ws.fit(asset);

        self.reach_mm = if reach_mm.is_finite() {
            reach_mm.max(0.0)
        } else {
            0.0
        };
        self.faces.clear();
        let faces = topo.triangles().iter().zip(&asset.zones);
        self.faces.extend(
            faces
                .filter(|(_, zone)| zone.is_wearable())
                .map(|(tri, _)| *tri),
        );
        self.normals.resize(n, Vec3A::ZERO);
        vertex_normals(topo, surface, &mut self.normals);
        self.most.clear();
        self.most.resize(n, f32::INFINITY);
        self.even_pairs(surface, ws);

        match &mut ws.bvh {
            Some(bvh) => bvh.refit(topo, surface),
            None => ws.bvh = Some(Bvh::build(topo, surface)),
        }
        let mut stats = EaseFieldStats::default();
        self.rooms(topo, surface, ws, &mut stats);
        self.even_pairs(surface, ws);
        self.limit_slope(surface, ws);
        for round in 0..=EASE_FOLD_ROUNDS {
            let mend = round < EASE_FOLD_ROUNDS;
            stats.folds_left = self.folds(surface, ws, mend, round < EASE_EVEN_ROUNDS);
            if stats.folds_left == 0 || !mend {
                break;
            }
            stats.mended += stats.folds_left;
            stats.fold_rounds += 1;
            self.even_pairs(surface, ws);
            self.limit_slope(surface, ws);
        }
        stats.held = index_u32(self.most.iter().filter(|&&m| m < self.reach_mm).count());
        stats
    }

    /// Step 4 of the [module docs](self), one round: how many wearable
    /// faces an ease within the reach turns over; with `mend`, each is
    /// mended: held, or, with `even`, its directions evened if its vertices
    /// are all moving. The faces are judged on the field as it is on entry
    /// and the field is changed after, so that their order does not count.
    fn folds(&mut self, surface: &[Vec3A], ws: &mut EaseWorkspace, mend: bool, even: bool) -> u32 {
        ws.cap.clear();
        ws.cap.extend_from_slice(&self.most);
        ws.evened.clear();
        let mut folds = 0;
        for tri in &self.faces {
            let Some((ease, moving)) = self.first_fold(surface, *tri) else {
                continue;
            };
            folds += 1;
            if !mend {
                continue;
            }
            if moving && even {
                // Room on every side: it is the directions that part.
                for &v in tri {
                    if !ws.marked[v as usize] {
                        ws.marked[v as usize] = true;
                        ws.evened.push(v);
                    }
                }
            } else {
                let hold = EASE_FOLD_SHARE * ease;
                for &v in tri {
                    ws.cap[v as usize] = ws.cap[v as usize].min(hold);
                }
            }
        }
        if folds == 0 || !mend {
            return folds;
        }
        self.most.copy_from_slice(&ws.cap);
        // The new directions from the old ones, all at once.
        ws.direction.clear();
        for &v in &ws.evened {
            let v = v as usize;
            let (from, to) = (ws.ring_start[v] as usize, ws.ring_start[v + 1] as usize);
            let around = ws.ring[from..to].iter().map(|&w| self.normals[w as usize]);
            let sum = around.fold(self.normals[v], |sum, normal| sum + normal);
            ws.direction.push(sum.normalize_or_zero());
        }
        for (&v, &direction) in ws.evened.iter().zip(&ws.direction) {
            ws.marked[v as usize] = false;
            self.normals[v as usize] = direction;
        }
        folds
    }

    /// The first ease within the reach at which the face `tri` is turned
    /// over: its normal more than a right angle away from the one it has
    /// on the form.
    ///
    /// Between two of the eases at which a vertex of the face stops (its
    /// `most`), every vertex is `a + e b`: either still (`b = 0`) or moving
    /// along its normal. The normal of the face is then
    /// `(u0 + e u1) × (v0 + e v1)`, and its product with the normal on the
    /// form a quadratic in `e`: the face turns over where that goes
    /// through zero downwards.
    ///
    /// Returns that ease, and whether the three vertices are all moving
    /// when it comes: none of them held.
    fn first_fold(&self, surface: &[Vec3A], tri: [u32; 3]) -> Option<(f32, bool)> {
        let reach = f64::from(self.reach_mm);
        let p = tri.map(|v| surface[v as usize].as_dvec3());
        let normal = tri.map(|v| self.normals[v as usize].as_dvec3());
        let stop = tri.map(|v| f64::from(self.most[v as usize]).min(reach));
        let on_form = (p[1] - p[0]).cross(p[2] - p[0]);
        let mut ends = [stop[0], stop[1], stop[2], reach];
        ends.sort_unstable_by(f64::total_cmp);
        let mut from = 0.0;
        for to in ends {
            if to <= from {
                continue;
            }
            // A vertex that stops at `to` or later moves all the way there.
            let at = |i: usize| {
                if stop[i] >= to {
                    (p[i], normal[i])
                } else {
                    (p[i] + stop[i] * normal[i], DVec3::ZERO)
                }
            };
            let ((a0, a1), (b0, b1), (c0, c1)) = (at(0), at(1), at(2));
            let (u0, u1, v0, v1) = (b0 - a0, b1 - a1, c0 - a0, c1 - a1);
            let q0 = u0.cross(v0).dot(on_form);
            let q1 = (u0.cross(v1) + u1.cross(v0)).dot(on_form);
            let q2 = u1.cross(v1).dot(on_form);
            if let Some(ease) = goes_negative(q0, q1, q2, from, to) {
                let moving = stop.iter().all(|&stop| stop >= to);
                #[allow(clippy::cast_possible_truncation)]
                return Some((ease as f32, moving));
            }
            from = to;
        }
        None
    }

    /// One direction and one cap for the two vertices of a pair whose
    /// positions are mirror images to the bit (module docs, "Mirror
    /// images"): the second takes the mirror image of the direction of the
    /// first, both the smaller cap; a vertex of the plane gets a direction
    /// in the plane.
    fn even_pairs(&mut self, surface: &[Vec3A], ws: &EaseWorkspace) {
        for (i, k) in ws.mirror_pairs(surface) {
            let normal = self.normals[i];
            if i == k {
                self.normals[i] = (normal * Vec3A::new(0.0, 1.0, 1.0)).normalize_or_zero();
            } else {
                self.normals[k] = normal * Vec3A::new(-1.0, 1.0, 1.0);
                let cap = self.most[i].min(self.most[k]);
                (self.most[i], self.most[k]) = (cap, cap);
            }
        }
    }

    /// Step 2 of the [module docs](self): into `most`, the cap of every
    /// vertex: [`EASE_ROOM_SHARE`] of its room, infinite where it has all
    /// the room the reach needs or is not wearable.
    fn rooms(
        &mut self,
        topo: &Topology,
        surface: &[Vec3A],
        ws: &EaseWorkspace,
        stats: &mut EaseFieldStats,
    ) {
        let Some(bvh) = &ws.bvh else { return };
        let full = self.reach_mm / EASE_ROOM_SHARE;
        if full <= 0.0 {
            return;
        }
        let mut queries = 0_u32;
        for (v, most) in self.most.iter_mut().enumerate() {
            if !ws.wearable[v] {
                continue;
            }
            let (p, normal) = (surface[v], self.normals[v]);
            // The point of the form nearest to the centre of the ball of
            // radius `r` that touches the form at the vertex, if the ball
            // holds it. Nothing farther from the centre than `clear` is
            // looked for: an empty ball costs a few boxes.
            let mut held_by = |r: f32| {
                queries += 1;
                let clear = EASE_ROOM_CLEAR * r;
                bvh.closest_point(topo, surface, p + r * normal, clear, |_| true)
                    .filter(|hit| hit.dist < clear)
                    .map(|hit| hit.position - p)
            };
            let mut r = full;
            let mut room = 0.0;
            for step in 0..EASE_ROOM_STEPS {
                let Some(q) = held_by(r) else {
                    room = r;
                    break;
                };
                stats.searched += u32::from(step == 0);
                // The balls that hold `q`: `|r n − q|² < (clear r)²`, that
                // is `(1 − clear²) r² − 2 (n·q) r + |q|² < 0`: those between
                // the two roots. This one is, so every radius down to the
                // smaller root (`edge`) holds something; that is tried next.
                let (along, far) = (normal.dot(q), q.length_squared());
                let disc = along * along - (1.0 - EASE_ROOM_CLEAR * EASE_ROOM_CLEAR) * far;
                let edge = far / (along + disc.max(0.0).sqrt());
                // A root that is not a number (a vertex without a normal:
                // the point found is the vertex) ends the search as one
                // under the least does: no room.
                r = edge.min(r) * (1.0 - EASE_ROOM_SLACK);
                if edge.is_nan() || r < EASE_ROOM_LEAST_MM {
                    break;
                }
            }
            if room < full {
                *most = EASE_ROOM_SHARE * room;
            }
        }
        stats.queries = queries;
    }

    /// Step 3 of the [module docs](self): `most` from the caps to the
    /// largest lifts under them that change by [`EASE_SLOPE`] of an edge at
    /// most along it. Values at the reach of the field or beyond are left
    /// infinite: no ease the field holds reads them.
    fn limit_slope(&mut self, surface: &[Vec3A], ws: &mut EaseWorkspace) {
        ws.queue.clear();
        for (v, cap) in self.most.iter_mut().enumerate() {
            if *cap < self.reach_mm {
                ws.queue.push(Reverse((cap.to_bits(), index_u32(v))));
            } else {
                *cap = f32::INFINITY;
            }
        }
        while let Some(Reverse((bits, v))) = ws.queue.pop() {
            let v = v as usize;
            let lift = f32::from_bits(bits);
            if lift > self.most[v] {
                // Lowered since it was queued.
                continue;
            }
            let (from, to) = (ws.ring_start[v] as usize, ws.ring_start[v + 1] as usize);
            for &w in &ws.ring[from..to] {
                let next = lift + EASE_SLOPE * surface[v].distance(surface[w as usize]);
                if next < self.most[w as usize] && next < self.reach_mm {
                    self.most[w as usize] = next;
                    ws.queue.push(Reverse((next.to_bits(), w)));
                }
            }
        }
    }

    /// The largest ease the field holds, mm: [`apply_ease`] takes a larger
    /// one for this.
    pub fn reach_mm(&self) -> f32 {
        self.reach_mm
    }

    /// How many vertices the body of the field has.
    pub fn vertex_count(&self) -> usize {
        self.normals.len()
    }

    /// The unit normals of the form the lifts go along, one per vertex.
    pub fn normals(&self) -> &[Vec3A] {
        &self.normals
    }

    /// How far the ease `mm` lifts `vertex`, mm: `mm` (the reach of the
    /// field if that is less) where there is room, less in a cleft. Zero for
    /// an ease that is negative or not a number, and for a vertex the body
    /// does not have.
    pub fn lift(&self, vertex: VertexId, mm: f32) -> f32 {
        let most = self.most.get(vertex.index()).copied().unwrap_or(0.0);
        self.ease(mm).min(most)
    }

    /// The ease `mm` as the field takes it: within zero and its reach.
    fn ease(&self, mm: f32) -> f32 {
        if mm.is_nan() {
            0.0
        } else {
            mm.clamp(0.0, self.reach_mm)
        }
    }
}

/// The ease of a garment that hangs from the waist (M8): held at the waist,
/// where the garment must stay up, and full at the hips.
///
/// By the height `y` of the vertex on the form, with `w` the lowest point of
/// the waist line (or of the top of a garment that starts under it), `h` the
/// highest of the hip line and `m = min(ease, most)`:
///
/// ```text
/// y >= w        m
/// h < y < w     m + (ease − m) · S(t),   t = (w − y) / (w − h)
/// y <= h        ease
/// ```
///
/// with `S(t) = t² (3 − 2 t)`, flat at both ends: the pieces have no corner
/// at the two lines. The lift of a vertex is this or `G` (module docs, step
/// 3), whichever is less. The steepest `S` is 1.5, so along an edge the lift
/// changes by `1.5 · (ease − m) / (w − h)` of its length at most, or by
/// [`EASE_SLOPE`]. The height is that of the form and not of the lifted
/// point: mirror vertices have the same height, and so the same lift, to the
/// bit.
///
/// A garment that starts low leaves no room for the change between its top
/// and the hips: `h` is then as much under `w` as [`HOLD_ROOM_MM`], where the
/// change is no steeper than [`EASE_SLOPE`] at any ease.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WaistHold {
    waist_y: f32,
    hips_y: f32,
    most_mm: f32,
}

/// The least height between where the ease is held and where it is full, mm:
/// `1.5 · EASE_MAX_MM / EASE_SLOPE`.
pub const HOLD_ROOM_MM: f32 = 1.5 * EASE_MAX_MM / EASE_SLOPE;

/// Where a garment hangs from, and how far under it starts: the `drop` of
/// [`WaistHold::new`] and of [`WaistHold::bust`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HoldAt {
    Waist(f32),
    Bust(f32),
}

/// The lowest and the highest height of the line `key` on `surface`; `None`
/// if the body does not have it.
fn heights(asset: &BodyAsset, surface: &[Vec3A], key: RefLineKey) -> Option<(f32, f32)> {
    let points = &asset.refs.line(key)?.points;
    let ys = points
        .iter()
        .map(|p| p.position(&asset.topology, surface).y);
    Some(
        ys.fold((f32::INFINITY, f32::NEG_INFINITY), |(low, high), y| {
            (low.min(y), high.max(y))
        }),
    )
}

/// `(high, low)` if they are numbers and in that order. False for NaN.
fn in_order(high: f32, low: f32) -> Option<(f32, f32)> {
    (high.is_finite() && low.is_finite() && high > low).then_some((high, low))
}

/// The heights of the lowest points of the bust line and of the waist line on
/// the form `surface` of the body of `asset`; `None` if the first is not above
/// the second. Allocates nothing.
pub fn bust_and_waist(asset: &BodyAsset, surface: &[Vec3A]) -> Option<(f32, f32)> {
    let low = |key| Some(heights(asset, surface, key)?.0);
    in_order(low(RefLineKey::Bust)?, low(RefLineKey::Waist)?)
}

/// The heights of the lowest point of the waist line and of the highest of
/// the hip line on the form `surface` of the body of `asset`; `None` if the
/// first is not above the second. Allocates nothing.
pub fn waist_and_hips(asset: &BodyAsset, surface: &[Vec3A]) -> Option<(f32, f32)> {
    let waist = heights(asset, surface, RefLineKey::Waist)?.0;
    let hips = heights(asset, surface, RefLineKey::Hips)?.1;
    in_order(waist, hips)
}

impl WaistHold {
    /// The hold on the form `surface` of the body of `asset` that lets the
    /// ease add `girth_mm` round the waist at most: a lift of
    /// `girth_mm / 2π` (Steiner's formula: an offset by `l` lengthens a
    /// convex curve by `2π l`). Zero for one that is negative or not a
    /// number. `drop` is how far under the waist the garment starts, as a
    /// share of the way from the waist to the hips ([`waist_and_hips`]): the
    /// same on every form; 0 for one that starts at the waist or above.
    /// `None` if the body has no waist line above a hip line. Allocates
    /// nothing.
    pub fn new(asset: &BodyAsset, surface: &[Vec3A], girth_mm: f32, drop: f32) -> Option<Self> {
        let (waist, hips) = waist_and_hips(asset, surface)?;
        let room = waist - hips;
        let waist_y = waist - drop.max(0.0) * room;
        Some(Self {
            waist_y,
            hips_y: hips.min(waist_y - room.min(HOLD_ROOM_MM)),
            most_mm: girth_mm.max(0.0) / std::f32::consts::TAU,
        })
    }

    /// The hold for a garment that hangs from the bust, without straps or over one shoulder: held
    /// from the lowest point of the bust line up, and full [`HOLD_ROOM_MM`]
    /// under it, which is about at the waist: a rim that is not longer than
    /// the body over the bust does not pass it. `drop` is how far under the
    /// bust line the garment starts, as a share of the way to the waist
    /// ([`bust_and_waist`]); 0 for one that starts there or above. The rest
    /// as [`WaistHold::new`].
    pub fn bust(asset: &BodyAsset, surface: &[Vec3A], girth_mm: f32, drop: f32) -> Option<Self> {
        let (bust, waist) = bust_and_waist(asset, surface)?;
        let held_y = bust - drop.max(0.0) * (bust - waist);
        Some(Self {
            waist_y: held_y,
            hips_y: held_y - HOLD_ROOM_MM,
            most_mm: girth_mm.max(0.0) / std::f32::consts::TAU,
        })
    }

    /// The hold `at` a place of the body: [`WaistHold::new`] or
    /// [`WaistHold::bust`].
    pub fn at(asset: &BodyAsset, surface: &[Vec3A], girth_mm: f32, at: HoldAt) -> Option<Self> {
        match at {
            HoldAt::Waist(drop) => Self::new(asset, surface, girth_mm, drop),
            HoldAt::Bust(drop) => Self::bust(asset, surface, girth_mm, drop),
        }
    }

    /// The ease at the height `y` of the form, for the ease `mm` at the hips.
    pub fn ease_at(&self, y: f32, mm: f32) -> f32 {
        if y <= self.hips_y {
            return mm;
        }
        let held = mm.min(self.most_mm);
        let t = ((self.waist_y - y) / (self.waist_y - self.hips_y)).clamp(0.0, 1.0);
        // The rounding of the sum never lifts above the ease.
        (held + (mm - held) * (t * t * (3.0 - 2.0 * t))).min(mm)
    }
}

/// Writes into `out` the surface at the ease `mm` from the form `surface`:
/// every vertex moved along the normal of the form by `mm`, or by less
/// where the body leaves no room. See the [module docs](self).
///
/// - `surface` is the form `field` was last rebuilt on.
/// - With `mm == 0.0` (or less, or NaN) `out` is `surface`, bit for bit; an
///   ease above the reach of the field counts as the reach.
/// - The lift of every vertex grows with `mm` and is `mm` at most.
/// - Allocates nothing.
///
/// # Panics
/// If `surface` or `out` do not have one entry per vertex of the body of
/// the field.
pub fn apply_ease(field: &EaseField, surface: &[Vec3A], mm: f32, out: &mut [Vec3A]) -> EaseStats {
    lift_all(field, surface, mm, out, |_, ease| ease)
}

/// [`apply_ease`] with the ease held at the waist by `hold`: no vertex is
/// lifted by more than without, and those at the hips and under them are
/// where they are without, bit for bit. `EaseStats::max_mm` stays the ease
/// at the hips; `held` also counts the vertices held by the waist.
///
/// # Panics
/// As [`apply_ease`].
pub fn apply_ease_held(
    field: &EaseField,
    surface: &[Vec3A],
    mm: f32,
    hold: &WaistHold,
    out: &mut [Vec3A],
) -> EaseStats {
    lift_all(field, surface, mm, out, |p, ease| hold.ease_at(p.y, ease))
}

/// The one pass of [`apply_ease`]: `ease_at` gives the ease a point of the
/// form asks for, from the ease of the garment.
fn lift_all(
    field: &EaseField,
    surface: &[Vec3A],
    mm: f32,
    out: &mut [Vec3A],
    ease_at: impl Fn(Vec3A, f32) -> f32,
) -> EaseStats {
    let n = field.normals.len();
    assert_eq!(surface.len(), n, "one position per vertex");
    assert_eq!(out.len(), n, "one position per vertex");
    let ease = field.ease(mm);
    // Exact: the point. A lift of zero would give the same positions but
    // for the sign of a zero.
    #[allow(clippy::float_cmp)]
    if ease == 0.0 {
        out.copy_from_slice(surface);
        return EaseStats::default();
    }
    let mut held = 0;
    let lifts = field.normals.iter().zip(&field.most);
    for ((out, &p), (&normal, &most)) in out.iter_mut().zip(surface).zip(lifts) {
        let lift = ease_at(p, ease).min(most);
        held += u32::from(lift < ease);
        *out = p + lift * normal;
    }
    let mut folded = 0.0_f32;
    for tri in &field.faces {
        let [a, b, c] = tri.map(|v| out[v as usize]);
        let now = (b - a).cross(c - a);
        let [a, b, c] = tri.map(|v| surface[v as usize]);
        if now.dot((b - a).cross(c - a)) < 0.0 {
            folded += 0.5 * now.length();
        }
    }
    EaseStats {
        max_mm: ease,
        folded_mm2: folded,
        held,
    }
}
