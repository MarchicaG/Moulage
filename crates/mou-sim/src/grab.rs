//! The cloth taken with the mouse: which triangle a ray meets, which vertices go with the
//! point taken, and the constraint that makes them follow a target in every substep.
//!
//! This is the reference on the CPU of what `gpu::grab` does in compute shaders, and the
//! part that stays on the CPU there: [`select`], which reads the paper and not the
//! positions, and [`follow`], which keeps the target from running.
//!
//! # The constraint
//! A grabbed vertex `i` has an offset `oᵢ` from the point taken, measured when it was
//! taken ([`seize`]), and a weight `wᵢ` that fades with its distance on the paper
//! ([`weight`]). In every substep, after the prediction and before every other constraint,
//!
//! ```text
//! pᵢ ← pᵢ + clamp(k · wᵢ · (target + oᵢ − pᵢ), GRAB_STEP_MAX_MM)
//! ```
//!
//! with `k` = [`GRAB_STIFFNESS`]: a share of the gap, never the whole of it, so the cloth
//! gives (a soft constraint, as the compliance of XPBD, Macklin et al. 2016, with the
//! share fixed instead of a multiplier kept). The move is clamped in length, and the
//! target itself moves by [`GRAB_SPEED_MM_S`] at most: no pull tears the cloth. The strain,
//! the seams, the contact and the skin come after it in the substep and have the last
//! word. A pinned vertex is not moved.
//!
//! # The hand gives
//! With the contact of cloth on cloth the clamp is smaller, for every vertex held alike,
//! when the cloth within reach of the hand is pressed into another layer ([`felt`],
//! [`step_max`]): a hand that went on pulling there would throw the fold beside it through
//! that layer. The cloth still follows the finger wherever nothing is in its way.

use glam::{Vec2, Vec3, Vec4};

use crate::pack::Garment;
use crate::touch::{TOUCH_BACK, TOUCH_NONE, TOUCH_SLOTS};

/// Vertices that go with a point taken, at most: a disc of [`GRAB_RADIUS_MM`] on a mesh of
/// 15 mm holds some fifteen.
pub const GRAB_MAX: usize = 64;

/// How far on the paper from the point taken a vertex still follows, mm.
pub const GRAB_RADIUS_MM: f32 = 30.0;

/// The share of its gap to the target that a vertex of weight 1 closes in a substep.
pub const GRAB_STIFFNESS: f32 = 0.1;

/// The most the grab moves a vertex in a substep, mm: 450 mm/s at 30 substeps a step. It
/// is what the cloth is pulled with when the target is out of its reach: larger, the
/// edges round the point taken are stretched more (measured in `tests/gpu_grab.rs`).
pub const GRAB_STEP_MAX_MM: f32 = 0.25;

/// With the contact of cloth on cloth, the repair of the cloth within reach of the hand
/// ([`felt`], [`crate::touch::spare`]) from which the grab pulls less ([`step_max`]), mm a
/// substep: over what cloth at rest has.
pub const GRAB_YIELD_FROM_MM: f32 = 0.02;

/// How much more than [`GRAB_YIELD_FROM_MM`] stops the grab, mm a substep: well under
/// [`GRAB_STEP_MAX_MM`], so that the contact wins before the layers meet.
pub const GRAB_YIELD_MM: f32 = 0.1;

/// The most the target moves, mm/s ([`follow`]): under what the cloth can follow at 30
/// substeps, so that it is not left behind.
pub const GRAB_SPEED_MM_S: f32 = 400.0;

/// A determinant under this share of the product of the two sides is a ray along the
/// triangle: no hit.
pub const PICK_FLAT: f32 = 1e-7;

/// Hits whose distance along the ray is within this many units in the last place of the
/// nearest are the same hit: the triangle of lowest index is taken. Two triangles that
/// share the edge the ray meets give distances a rounding apart.
pub const PICK_TIE: u32 = 8;

/// A vertex that goes with the point taken, 32 bytes: `GrabVertex` of `grab.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GrabVertex {
    /// Where the vertex was from the point taken when it was taken, mm ([`seize`]).
    pub offset: [f32; 3],
    /// 1 at the point taken, 0 at [`GRAB_RADIUS_MM`] ([`weight`]).
    pub weight: f32,
    pub index: u32,
    /// Zero here. On the GPU the first word is the shader's: what the entry feels in the
    /// substep ([`felt`]), left there for the others of the list.
    pad: [u32; 3],
}

impl GrabVertex {
    /// Vertex `index` with `weight`, not seized yet.
    #[must_use]
    pub fn new(index: u32, weight: f32) -> Self {
        Self {
            offset: [0.0; 3],
            weight,
            index,
            pad: [0; 3],
        }
    }
}

/// Where a ray meets the garment: the point is `origin + t · direction`, and
/// `a + u · (b − a) + v · (c − a)` on the corners of `triangle`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickHit {
    pub triangle: u32,
    pub t: f32,
    pub u: f32,
    pub v: f32,
}

/// A ray that passes a triangle by less than this share of it, beyond one of its sides,
/// meets it on that side ([`ray_triangle`]).
///
/// Each triangle decides by itself whether the ray is inside it, with the rounding of its
/// own corners. Through a vertex, or along an edge, every triangle round the point may
/// find the ray just outside: it then goes through a sheet that has no hole and meets
/// what is behind, the skin under a skirt (seen in the product: a press on the foremost
/// vertex of the skirt at rest, which is the pixel of that vertex to the bit, turned the
/// view). With the eye 2 to 4 m away and sides of 15 mm the two barycentric coordinates
/// are wrong by up to about 1e-4 in `f32`; ten times that is 15 µm of cloth more round a
/// border, and nothing for a pointer. The hit is put back on the triangle.
pub const PICK_EDGE: f32 = 1e-3;

/// Where the ray meets the triangle `a`, `b`, `c`, from either side: `(t, u, v)` (Möller
/// and Trumbore 1997, "Fast, minimum storage ray-triangle intersection"), a ray that
/// passes it within [`PICK_EDGE`] included, with `u` and `v` on the triangle.
#[must_use]
#[allow(clippy::many_single_char_names)] // the names of the article
pub fn ray_triangle(origin: Vec3, direction: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<[f32; 3]> {
    let e1 = b - a;
    let e2 = c - a;
    let p = direction.cross(e2);
    let det = e1.dot(p);
    let scale = e1.length() * e2.length() * direction.length();
    // Written so that what is not a number is no hit.
    let sound = det.abs() > PICK_FLAT * scale;
    if !sound {
        return None;
    }
    let s = origin - a;
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = direction.dot(q) / det;
    let t = e2.dot(q) / det;
    let met = u >= -PICK_EDGE && v >= -PICK_EDGE && u + v <= 1.0 + PICK_EDGE && t > 0.0;
    // Back on the triangle: a hit inside it keeps its bits (`max` with 0, over 1).
    let (u, v) = (u.max(0.0), v.max(0.0));
    let over = (u + v).max(1.0);
    met.then_some([t, u / over, v / over])
}

/// The first triangle of `indices` that the ray from `origin` along `direction` meets:
/// the nearest, and among those within [`PICK_TIE`] of it the one of lowest index.
#[must_use]
pub fn pick(
    positions: &[[f32; 4]],
    indices: &[u32],
    origin: Vec3,
    direction: Vec3,
) -> Option<PickHit> {
    let corner = |i: u32| Vec3::from_slice(&positions[i as usize][..3]);
    let hit = |tri: &[u32; 3]| {
        ray_triangle(
            origin,
            direction,
            corner(tri[0]),
            corner(tri[1]),
            corner(tri[2]),
        )
    };
    let triangles = indices.as_chunks::<3>().0;
    let nearest = triangles
        .iter()
        .filter_map(|tri| hit(tri).map(|h| h[0].to_bits()))
        .min()?;
    (0..).zip(triangles).find_map(|(triangle, tri)| {
        let [t, u, v] = hit(tri)?;
        (t.to_bits() <= nearest.saturating_add(PICK_TIE)).then_some(PickHit { triangle, t, u, v })
    })
}

/// The weight of a vertex `distance` mm on the paper from the point taken: 1 there, 0 at
/// [`GRAB_RADIUS_MM`], smooth at both (`(1 − d²/R²)²`).
#[must_use]
pub fn weight(distance: f32) -> f32 {
    let x = 1.0 - (distance / GRAB_RADIUS_MM).powi(2);
    if x > 0.0 { x * x } else { 0.0 }
}

/// What [`select`] reuses from one grab to the next.
#[derive(Debug, Default)]
pub struct GrabWork {
    queue: Vec<u32>,
    seen: Vec<bool>,
}

/// The vertices that go with the point `hit` of `garment`, into `out` (emptied first):
/// those within [`GRAB_RADIUS_MM`] of it on the paper that are joined to its triangle by
/// triangles within that radius, the nearest first as the flood finds them,
/// [`GRAB_MAX`] at most, with their weights and no offset yet. It reads the paper and the
/// triangles, never the positions; a mirrored copy of the piece, which lies on the same
/// paper, is not reached. Allocates only the first time, for the marks.
///
/// # Panics
///
/// If `hit.triangle` is not a triangle of `garment`.
pub fn select(garment: &Garment, hit: &PickHit, work: &mut GrabWork, out: &mut Vec<GrabVertex>) {
    out.clear();
    let paper = |i: u32| Vec2::from_array(garment.rest[i as usize].uv);
    let corners = |t: u32| -> [u32; 3] {
        let k = 3 * t as usize;
        [
            garment.indices[k],
            garment.indices[k + 1],
            garment.indices[k + 2],
        ]
    };
    let [a, b, c] = corners(hit.triangle);
    let taken = paper(a) + hit.u * (paper(b) - paper(a)) + hit.v * (paper(c) - paper(a));
    work.seen.clear();
    work.seen.resize(garment.rest.len(), false);
    work.queue.clear();
    for corner in [a, b, c] {
        if !std::mem::replace(&mut work.seen[corner as usize], true) {
            work.queue.push(corner);
        }
    }
    let mut next = 0;
    while let Some(&vertex) = work.queue.get(next) {
        next += 1;
        let distance = paper(vertex).distance(taken);
        // The corners of the triangle taken always follow, however large it is.
        let follows = weight(distance).max(if next <= 3 { 0.25 } else { 0.0 });
        if follows <= 0.0 {
            continue;
        }
        if out.len() == GRAB_MAX {
            break;
        }
        out.push(GrabVertex::new(vertex, follows));
        let i = vertex as usize;
        let around = garment.vert_tri_offsets[i] as usize..garment.vert_tri_offsets[i + 1] as usize;
        // The entries are corners, `3 · triangle + corner`.
        for &entry in &garment.vert_tri_entries[around] {
            for corner in corners(entry / 3) {
                if !std::mem::replace(&mut work.seen[corner as usize], true) {
                    work.queue.push(corner);
                }
            }
        }
    }
}

/// Measures the offset of every vertex of `list` from `anchor`, the point taken, where
/// the garment is now.
pub fn seize(pos: &[Vec4], anchor: Vec3, list: &mut [GrabVertex]) {
    for entry in list {
        if let Some(p) = pos.get(entry.index as usize) {
            entry.offset = (p.truncate() - anchor).to_array();
        }
    }
}

/// The most the grab moves a vertex in a substep, mm, when the hand feels `spare` mm of
/// repair that stopped no approach ([`felt`]): [`GRAB_STEP_MAX_MM`] up to
/// [`GRAB_YIELD_FROM_MM`], then less in a straight line, down to nothing [`GRAB_YIELD_MM`]
/// later.
///
/// That repair is there where the hand presses one layer into another that does not give:
/// pulled on, the two would be held through each other by the hand and knotted when it
/// lets go. A hand gives there too. Cloth that slides, folds or hangs from the hand is
/// under the threshold and is pulled as before.
#[inline]
#[must_use]
pub fn step_max(spare: f32) -> f32 {
    GRAB_STEP_MAX_MM * (1.0 - ((spare - GRAB_YIELD_FROM_MM) / GRAB_YIELD_MM).clamp(0.0, 1.0))
}

/// What the hand reads of the contact of cloth on cloth ([`felt`]).
#[derive(Clone, Copy, Debug)]
pub struct Pressing<'a> {
    /// What the contact of the substep before repaired of every vertex that stopped no
    /// approach, mm ([`crate::touch::settle`] leaves it in `delta`).
    pub spares: &'a [Vec4],
    /// The rows of the contact, [`TOUCH_SLOTS`] triangles a vertex ([`crate::touch::Near`]),
    /// as the last look at the garment left them.
    pub near: &'a [u32],
    /// The triangles of the garment.
    pub indices: &'a [u32],
}

/// How pressed the cloth within reach of the hand is, mm: the largest repair that stopped
/// no approach among the vertices of `list` and the corners of every triangle in their rows
/// of the contact, which are the triangles within the reach of the contact of the cloth
/// held, of whatever fold or piece.
///
/// The hand gives by this one number ([`step_max`]), and not vertex by vertex by the repair
/// of each. Where a hard pull pushes cloth through cloth, what goes through is a vertex
/// beside the hand, 2 to 5 mm from one it holds, thrown to and fro by a repair of about
/// 1 mm a substep while the vertices held are repaired by a tenth of that: read one by one
/// some of them gave and the others went on pulling the fold in
/// (`docs/plans/autocollisione-note.md`, "The hand"). Over the garment at rest, and on one
/// that hangs from the hand, there is no such repair and the hand pulls whole.
///
/// What is not there (a vertex, a row, a triangle, a corner past the slices) says nothing.
#[must_use]
pub fn felt(pressing: &Pressing<'_>, list: &[GrabVertex]) -> f32 {
    let spare = |vertex: u32| {
        pressing
            .spares
            .get(vertex as usize)
            .map_or(0.0, |s| s.truncate().length())
    };
    let mut most = 0.0_f32;
    for entry in list {
        if entry.index as usize >= pressing.spares.len() {
            continue;
        }
        most = most.max(spare(entry.index));
        let row = TOUCH_SLOTS * entry.index as usize;
        let Some(row) = pressing.near.get(row..row + TOUCH_SLOTS) else {
            continue;
        };
        // A row is full from its first slot to its first empty one.
        for &slot in row.iter().take_while(|&&slot| slot != TOUCH_NONE) {
            let first = 3 * (slot & !TOUCH_BACK) as usize;
            let Some(corners) = pressing.indices.get(first..first + 3) else {
                continue;
            };
            for &corner in corners {
                most = most.max(spare(corner));
            }
        }
    }
    most
}

/// The constraint of the grab on `pos` and on the displacements of the substep, `disp`
/// (see the [module docs](self)). `pressing` is what the contact of cloth on cloth says of
/// the cloth within reach of the hand ([`felt`], [`step_max`]); `None` without the contact.
pub fn grab(
    pos: &mut [Vec4],
    disp: &mut [Vec4],
    pressing: Option<&Pressing<'_>>,
    list: &[GrabVertex],
    target: Vec3,
) {
    let most = pressing.map_or(GRAB_STEP_MAX_MM, |pressing| step_max(felt(pressing, list)));
    for entry in list {
        let i = entry.index as usize;
        let Some(p) = pos.get(i).copied() else {
            continue;
        };
        if p.w <= 0.0 {
            continue;
        }
        let gap = target + Vec3::from_array(entry.offset) - p.truncate();
        let mut step = gap * (GRAB_STIFFNESS * entry.weight);
        let length = step.length();
        if !length.is_finite() {
            continue;
        }
        if length > most {
            step *= most / length;
        }
        pos[i] = (p.truncate() + step).extend(p.w);
        disp[i] = (disp[i].truncate() + step).extend(disp[i].w);
    }
}

/// Where the target goes in a step of `dt` seconds when the mouse wants it at `wanted`:
/// there, or [`GRAB_SPEED_MM_S`] · `dt` towards it.
#[must_use]
pub fn follow(held: Vec3, wanted: Vec3, dt: f32) -> Vec3 {
    let gap = wanted - held;
    let most = GRAB_SPEED_MM_S * dt;
    let length = gap.length();
    // Neither what is not a number nor what is infinitely far is followed.
    if !length.is_finite() {
        return held;
    }
    if length <= most {
        return wanted;
    }
    held + gap * (most / length)
}
