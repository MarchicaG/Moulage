//! Where a flounce starts on the garment, and the metric it starts with (M8,
//! `docs/plans/M8-volant.md`, T6).
//!
//! A ring of a flounce ([`mou_pattern::flounce`]) has no place on the body: its inner edge is as long
//! as the line it is sewn to and its outer one two or three times as long. It starts **closed** and
//! grows, as a wheel skirt does (D61): every row of it, from the inner edge to the outer one, starts
//! as long as the line, and the metric of each triangle is the one it has there. In 1.5 s the rows
//! take their length and the waves open. The other way, the ring at its true shape beside the
//! garment and pulled to it by its seam, was tried and does not come to rest: a layer of it stays on
//! the wrong side of another, the seam pulls and the contact holds (probe T2).
//!
//! # The pose
//!
//! The vertex `d` from the inner edge, at the share of the ring where point `p` of the line is,
//! starts at `p + d · u`, with `u` the direction the flounce leaves the line in there
//! ([`leave`]):
//!
//! - [`FlouncePose::Beyond`], on a border: the flounce goes on where the cloth ends, in the plane of
//!   the triangle on that side of the border and square to it;
//! - [`FlouncePose::Fin`], in a seam: the flounce stands out of the garment, on the normal of the
//!   cloth, and leans over the piece it is **not** sewn to, so that all of it falls on that side. On a
//!   border a negative lean lays it back over the cloth it is sewn to.
//!
//! Both are read on the cloth of the garment as posed and not on the skin: a hem half a metre under
//! the hips is out of the reach of the field. Then the vertex is moved out of the skin, if it is
//! under it.
//!
//! # The directions are smoothed
//!
//! Read on one triangle after another `u` jumps where a seam turns the border, and the rows next to
//! each other cross. So `u` is averaged over [`SMOOTH_POINTS`] points, once and then until no two
//! rows next to each other meet: between two points of the line `t` apart with directions `u` and
//! `v`, the far ends of two rows `w` deep are `t + w (v − u)` apart, and the part of that along `t`
//! has to keep [`FAN_KEEP`] of `t`. Averaging makes neighbours alike, so that ends for a line that
//! goes straight or turns outwards. Where the line closes on itself and the flounce goes inwards (a
//! flounce that stands up from a tight neckline) no average can do it, and after [`SMOOTH_PASSES`] it
//! is left as it is: [`FlounceStats::crossed`] says if it crosses.
//!
//! # Two free ends
//!
//! Where the garment opens (a zip up the back) the line is open and the flounce has two free ends, which
//! hang side by side from one point. Posed in one plane on one line, neither is on a side of the
//! other: as the ring grew the two cuts went over each other, one on top above and below further down,
//! and stayed crossed by 1 to 3 mm. That one pair of triangles took the flounce off most of the
//! necklines and waists it was lost on, and which of them was up to the last bit.
//!
//! So the ends start **lapped**, as the two sides of an opening are: the first is turned out of the
//! cloth and each past the other, by [`LAP_DEG`], less and less over [`LAP_MM`] of the line. Both turns
//! are needed: the contact remembers a side only while a vertex is over a triangle
//! ([`crate::touch`], "The side"), and ends that are one over the other without an overlap change
//! places all the same further down.
//!
//! The same input gives the same bytes; nothing is allocated once the buffers have grown.

use std::f64::consts::TAU;

use glam::{DVec2, DVec3};

use crate::cpu::Collider;
use crate::cross::{CrossWork, crossings};
use crate::mesh::SimMesh;
use crate::place::{OFFSET_MM, PlaceError, Placed};

/// The points of the line a direction is averaged over: two on each side.
pub const SMOOTH_POINTS: usize = 5;

/// How many times the directions are averaged at most.
pub const SMOOTH_PASSES: u32 = 16;

/// The least share of the distance of two points of the line that the far ends of their rows keep.
pub const FAN_KEEP: f64 = 0.25;

/// The two ends of an open line are the two sides of an opening that is shut if they are this near,
/// mm: farther than the thickness of the cloth, nearer than any step of a mesh.
pub const ENDS_MEET_MM: f64 = 4.0;

/// How far the first end is turned out of the cloth, over the last, and each of the two past the other,
/// degrees. A row of the mesh from the line, 13 mm, the first is 3 mm over the last, one thickness of
/// the cloth and a half, and they overlap by 6.
pub const LAP_DEG: f64 = 13.0;

/// How far along the line from the end the turn fades, mm.
pub const LAP_MM: f64 = 60.0;

/// How many times a vertex under the skin is moved up its slope: as many as the probe.
const CLEAR_STEPS: u32 = 4;

/// A vertex of a ring nearer to the inner edge than this is on it, mm.
const ON_LINE_MM: f64 = 1e-6;

/// Which way the flounce leaves the line it is sewn to. See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FlouncePose {
    /// On beyond the border.
    Beyond,
    /// Out of a seam, leaning by so many degrees from the normal over the other piece.
    Fin { lean_deg: f64 },
}

/// The cloth of the garment beside a segment of the line, as posed. Unit vectors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beside {
    /// Out of the piece the flounce is sewn to, in the plane of its triangle and square to the
    /// segment.
    pub away: DVec3,
    /// Out of the right side of the cloth.
    pub normal: DVec3,
}

impl Beside {
    /// The cloth of the triangle with the segment from `a` to `b` on the border, wound as the
    /// garment is (counter-clockwise from the right side), and its third corner at `c`. `None` if
    /// the triangle has no area.
    pub fn of(a: DVec3, b: DVec3, c: DVec3) -> Option<Self> {
        let along = (b - a).try_normalize()?;
        let into = c - a;
        let away = -(into - along * into.dot(along)).try_normalize()?;
        let normal = (b - a).cross(into).try_normalize()?;
        Some(Self { away, normal })
    }
}

/// Writes into `out` the direction the flounce leaves each point of `line` in: unit vectors. `beside`
/// is the cloth at each segment, from a point to the next, the last back to the first if the line is
/// `closed`; `depth_mm` how deep the flounce is. See the [module docs](self).
///
/// Never panics: a point with no segment beside it gets the direction of none, zero.
pub fn leave(
    pose: FlouncePose,
    line: &[DVec3],
    beside: &[Beside],
    (closed, depth_mm): (bool, f64),
    work: &mut Vec<DVec3>,
    out: &mut Vec<DVec3>,
) {
    let count = line.len();
    let of = |k: usize| {
        beside.get(k).map_or(DVec3::ZERO, |b| match pose {
            FlouncePose::Beyond => b.away,
            FlouncePose::Fin { lean_deg } => {
                let (sin, cos) = lean_deg.to_radians().sin_cos();
                b.normal * cos + b.away * sin
            }
        })
    };
    out.clear();
    out.extend((0..count).map(|k| {
        let before = match k.checked_sub(1) {
            Some(before) => of(before),
            None if closed => of(count - 1),
            None => DVec3::ZERO,
        };
        let after = if closed || k + 1 < count {
            of(k)
        } else {
            DVec3::ZERO
        };
        (before + after).normalize_or_zero()
    }));
    let half = SMOOTH_POINTS / 2;
    for pass in 0..SMOOTH_PASSES {
        if pass > 0 && !meet(line, out, closed, depth_mm) {
            break;
        }
        work.clear();
        work.extend((0..count).map(|k| {
            let near = (0..SMOOTH_POINTS).filter_map(|d| {
                if closed {
                    // Round the line, however short it is.
                    out.get((k + d + count * SMOOTH_POINTS - half) % count)
                } else {
                    out.get((k + d).checked_sub(half)?)
                }
            });
            near.sum::<DVec3>().normalize_or(out[k])
        }));
        std::mem::swap(work, out);
    }
    if !closed {
        lap(line, beside, out);
    }
}

/// Lays the first end of an open `line` over the last where the two meet: see the
/// [module docs](self), "Two free ends". Nothing where they do not.
fn lap(line: &[DVec3], beside: &[Beside], out: &mut [DVec3]) {
    let (Some(&first), Some(&last), Some(cloth)) = (line.first(), line.last(), beside.first())
    else {
        return;
    };
    if line.len() < 3 || first.distance(last) > ENDS_MEET_MM {
        return;
    }
    // Square to the flounce and to the line, on the right side of the cloth. Not the normal of the cloth:
    // a flounce that stands out of the garment goes nearly that way itself.
    let square = out[0].cross(line[1] - first).normalize_or_zero();
    let side = if square.dot(cloth.normal) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let up = square * side * LAP_DEG.to_radians().tan();
    let over = LAP_DEG.to_radians().tan();
    let count = line.len();
    // The first end from the start of the line, the last one from its end, each past the other.
    for (at, up) in [(0, up), (count - 1, DVec3::ZERO)] {
        let k = |i: usize| at.abs_diff(i);
        let along = (line[k(0)] - line[k(1)]).normalize_or_zero();
        let mut from_end = 0.0;
        for i in 0..count {
            if i > 0 {
                from_end += line[k(i)].distance(line[k(i - 1)]);
            }
            let share = 1.0 - from_end / LAP_MM;
            if share <= 0.0 {
                break;
            }
            let dir = &mut out[k(i)];
            // Past the other by so much whatever it was: round a tight neck the rows fan away from the
            // opening.
            let past = along * (over - dir.dot(along));
            *dir = (*dir + (up + past) * share).normalize_or(*dir);
        }
    }
}

/// Whether two rows next to each other meet before their far ends: see the [module docs](self).
fn meet(line: &[DVec3], dirs: &[DVec3], closed: bool, depth_mm: f64) -> bool {
    let count = line.len();
    let segments = if closed {
        count
    } else {
        count.saturating_sub(1)
    };
    (0..segments).any(|k| {
        let next = (k + 1) % count;
        let along = line[next] - line[k];
        let far = along + (dirs[next] - dirs[k]) * depth_mm;
        far.dot(along) < FAN_KEEP * along.length_squared()
    })
}

/// What [`place_flounce`] places.
#[derive(Debug, Clone, Copy)]
pub struct FlounceInput3<'a> {
    /// The mesh of a ring, made from the outline of
    /// [`FlouncePiece::outline`](mou_pattern::flounce::FlouncePiece::outline): the stretches of its
    /// inner edge, then a cut, the outer edge and the other cut.
    pub mesh: &'a SimMesh,
    /// The centre of its arcs in the frame of [`SimMesh::rest`], and the radius of the inner one, mm.
    pub centre: DVec2,
    pub radius_mm: f64,
    /// Where each vertex of the inner edge starts, one after the other, and the direction the flounce
    /// leaves it in ([`leave`]).
    pub line: &'a [DVec3],
    pub leaves: &'a [DVec3],
}

/// What the pose of a ring measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FlounceStats {
    /// Pairs of its triangles with no vertex in common that cross in the pose.
    pub crossed: u32,
}

/// Buffers of [`place_flounce`], reused from one ring to the next.
#[derive(Debug, Default)]
pub struct FlounceWorkspace {
    /// Per vertex of the inner edge, how far the ring has turned there, radians.
    turns: Vec<f64>,
    /// The vertices of the inner edge.
    inner: Vec<u32>,
    at: Vec<[f32; 4]>,
    points: Vec<DVec3>,
    cross: CrossWork,
}

impl FlounceWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }
}

/// Writes into `out` where the ring `input` starts, outside `skin`, and the metric each of its
/// triangles starts with. See the [module docs](self).
///
/// The vertices of the inner edge are at the points of the line to the bit: what they are sewn to
/// starts on them. Never panics.
///
/// # Errors
///
/// [`PlaceError::Mismatch`] if the mesh is not that of a ring or the line has not one point for each
/// vertex of its inner edge, [`PlaceError::NotFinite`]; `out` is then empty.
pub fn place_flounce(
    input: &FlounceInput3<'_>,
    skin: &dyn Collider,
    ws: &mut FlounceWorkspace,
    out: &mut Placed,
) -> Result<FlounceStats, PlaceError> {
    out.clear();
    let done = ws.place(input, skin, out);
    if done.is_err() {
        out.clear();
    }
    done
}

impl FlounceWorkspace {
    fn place(
        &mut self,
        input: &FlounceInput3<'_>,
        skin: &dyn Collider,
        out: &mut Placed,
    ) -> Result<FlounceStats, PlaceError> {
        let mesh = input.mesh;
        self.read(input)?;
        self.points.clear();
        for &rest in &mesh.rest {
            let at = self.start(input, skin, rest - input.centre);
            if !at.is_finite() {
                return Err(PlaceError::NotFinite);
            }
            self.points.push(at);
        }
        for (&v, &at) in self.inner.iter().zip(input.line) {
            self.points[v as usize] = at;
        }
        out.positions
            .extend(self.points.iter().map(|p| p.as_vec3().to_array()));
        for tri in &mesh.triangles {
            let [a, b, c] = tri.map(|v| v as usize);
            // `JᵀJ` of the map from the cloth to where the triangle starts, as for the pieces of
            // the garment (`place.rs`).
            let (e1, e2) = (
                mesh.fabric[b] - mesh.fabric[a],
                mesh.fabric[c] - mesh.fabric[a],
            );
            let (d1, d2) = (
                self.points[b] - self.points[a],
                self.points[c] - self.points[a],
            );
            let det = e1.perp_dot(e2);
            let along_u = (d1 * e2.y - d2 * e1.y) / det;
            let along_v = (d2 * e1.x - d1 * e2.x) / det;
            #[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
            let metric = [
                along_u.length_squared() as f32,
                along_u.dot(along_v) as f32,
                along_v.length_squared() as f32,
            ];
            if !metric.iter().all(|g| g.is_finite()) {
                return Err(PlaceError::NotFinite);
            }
            out.metric0.push(metric);
        }
        self.at.clear();
        self.at
            .extend(out.positions.iter().map(|&[x, y, z]| [x, y, z, 0.0]));
        let indices = mesh.triangles.as_flattened();
        Ok(FlounceStats {
            crossed: crossings(&self.at, indices, &[], &mut self.cross).pairs,
        })
    }

    /// The vertices of the inner edge and how far the ring has turned at each.
    fn read(&mut self, input: &FlounceInput3<'_>) -> Result<(), PlaceError> {
        let mesh = input.mesh;
        self.inner.clear();
        self.turns.clear();
        let inner = (mesh.edges as usize)
            .checked_sub(3)
            .filter(|&n| n > 0 && !mesh.is_unfolded())
            .ok_or(PlaceError::Mismatch)?;
        for edge in 0..inner {
            // The first vertex of a stretch is the last of the one before.
            let own = mesh.edge(edge);
            self.inner
                .extend(own.iter().skip(usize::from(edge > 0)).copied());
        }
        let count = self.inner.len();
        if count < 2 || input.line.len() != count || input.leaves.len() != count {
            return Err(PlaceError::Mismatch);
        }
        let first = mesh.rest[self.inner[0] as usize] - input.centre;
        for &v in &self.inner {
            let own = mesh.rest[v as usize] - input.centre;
            self.turns.push(turn(first, own));
        }
        self.turns[0] = 0.0;
        // An open ring: less than a turn, and always the same way.
        if self.turns.windows(2).any(|w| w[1].is_nan() || w[1] <= w[0]) {
            return Err(PlaceError::Mismatch);
        }
        Ok(())
    }

    /// Where the vertex `from_centre` of the centre of the arcs starts.
    fn start(&self, input: &FlounceInput3<'_>, skin: &dyn Collider, from_centre: DVec2) -> DVec3 {
        let last = self.turns.len() - 1;
        let first = input.mesh.rest[self.inner[0] as usize] - input.centre;
        let own = turn(first, from_centre);
        // Past the last cut by a rounding, or before the first one by one: across the gap.
        let end = self.turns[last];
        let own = if own > f64::midpoint(end, TAU) {
            0.0
        } else {
            own.min(end)
        };
        let k = self.turns.partition_point(|&t| t <= own).clamp(1, last) - 1;
        let share = (own - self.turns[k]) / (self.turns[k + 1] - self.turns[k]);
        let on = input.line[k].lerp(input.line[k + 1], share);
        let leaves = input.leaves[k]
            .lerp(input.leaves[k + 1], share)
            .normalize_or_zero();
        let deep = from_centre.length() - input.radius_mm;
        let mut at = on + leaves * deep;
        if deep > ON_LINE_MM && at.is_finite() {
            for _ in 0..CLEAR_STEPS {
                let (far, slope) = skin.sample(at.as_vec3());
                let far = f64::from(far);
                if !(far < OFFSET_MM && slope.is_finite()) {
                    break;
                }
                at += slope.as_dvec3() * (OFFSET_MM - far);
            }
        }
        at
    }
}

/// How far the ring turns from the direction `first` to the direction `own`, from 0 to a turn: the
/// way its inner edge runs, which is from x to y on a table with y down.
fn turn(first: DVec2, own: DVec2) -> f64 {
    let turn = first.perp_dot(own).atan2(first.dot(own));
    if turn < 0.0 { turn + TAU } else { turn }
}
