//! Geometric recipes: where the landmarks, the reference lines and the
//! measurement rings of a body are (task M1-T14; hip line and side lines
//! redone in M2, decision "M2 — linea del fianco").
//!
//! The recipes run once, on the neutral body, when the asset is built; the
//! result is stored in the asset as points fixed on the topology
//! ([`refs`](super::refs)) and follows the body through every size. They are
//! our own: nothing comes from the measurement code of `MakeHuman`.
//!
//! # Sections
//!
//! Almost every line is a *section*: where a plane cuts the surface. A
//! section is computed from one number per vertex, the signed distance from
//! the plane, as **the boundary of the part of the surface where that number
//! is positive** ([`section_loops`]). A vertex on the plane counts as not
//! positive. This definition has no special cases: a plane through a vertex,
//! along an edge or along a whole face gives closed loops like any other,
//! and where the plane only touches the surface it gives nothing. Each loop
//! is a valid [`SurfacePath`] of points on edges and vertices.
//!
//! The same rule decides what happens at a saddle. The armhole plane passes
//! through the underarm point, where arm and trunk meet, and continues into
//! the trunk: the level set is a figure of eight there. Taking the side of
//! the arm as positive, the boundary of the positive part is the ring round
//! the arm, by construction.
//!
//! # The recipes
//!
//! Frame of decision D15: Y up, +Z in front, +X the body's left. The body
//! must be closed and mirror-symmetric, with edges along the plane `x = 0`.
//! Heights are named by what they are on a standing figure.
//!
//! **Where the limbs join.** Fill the body from the ground up. The legs are
//! two separate pools until the water reaches the *crotch*; later each arm,
//! which hangs from the hand up, joins the trunk at an *underarm point*.
//! These are the saddles of the height function with a long limb below them
//! (sublevel-set persistence: Edelsbrunner, Letscher, Zomorodian,
//! "Topological persistence and simplification", 2002), found with a
//! union-find over the vertices sorted by height.
//!
//! **Centre front, centre back.** The section with the plane of symmetry.
//! The front runs from the pit of the throat to the crotch, the back from
//! the base of the nape to the crotch.
//!
//! **Bust.** The bust points are the most forward vertex of each side of the
//! chest, in the band below the underarm. The bust line is the level section
//! through them.
//!
//! **Hips.** The level section at the greatest prominence of the buttocks
//! seen from the side (the hip girth of ISO 8559-1). The buttocks are as far
//! back as they get, to within a millimetre or two, over some 35 mm of
//! height, and the single most backward point is near the top of that
//! stretch: the hip line is level through its middle
//! ([`SEAT_PLATEAU_MM`]), which is where the seat looks fullest and stays
//! there on every size. Not the largest girth below the waist: on this body
//! that is 30 mm above the crotch, round the top of the thighs, where no
//! tape is ever held.
//!
//! **Waist.** The level section with the smallest taut-tape girth between
//! the hip line and the bust line.
//!
//! **Underbust.** On the vertical profile through a bust point, the foot of
//! the breast: the point between bust line and waist line farthest behind
//! the straight line that joins them. The underbust line is level through it.
//!
//! **Side plane.** The vertical plane through the two underarm points,
//! facing forward. Seen from the side it is a plumb line through the armpit:
//! the classic position of the shoulder seam. On it lie:
//! - the *shoulder point*: where the skin is closest to the centre of the
//!   shoulder joint, above it (the bone is right under the skin there);
//! - the *neck side point*: between the shoulder point and the head, where
//!   the outline turns from shoulder to neck, as steep as it is flat (the
//!   point that minimises `|x| + y`);
//! - the *shoulder line* between the two.
//!
//! **Side lines.** A side seam: it gives the front and the back of a
//! garment the same width where it matters. Each starts at the underarm
//! point; it crosses the waist line where the arc from the centre front is
//! as long as the arc to the centre back, and the hip line likewise
//! ([`SIDE_WAIST_FRONT_EXTRA_MM`], [`SIDE_HIPS_FRONT_EXTRA_MM`]); below the
//! hip line it hangs plumb, down to the knee ([`SIDE_LINE_END_HEIGHT`]).
//! At the bust it is not asked to balance anything: the front is longer
//! there. The line is again a section, with a surface that is not a plane:
//! `z = depth(y)`, the same for the two sides, where `depth` is the depth of
//! the three points above at their heights and, in between, the cubic with
//! no slope at either end. Seen from the side the line is that curve: it
//! leans forward from the underarm to the waist and back from the waist to
//! the hips, because this body carries its waist some 40 mm in front of the
//! middle of its hips, and it has no corner. The plumb line it replaces
//! (the side plane) gave a front 67 mm wider than the back at the waist.
//!
//! **Neck base.** The pit of the throat is the deepest point of the hollow
//! between chest and chin on the centre front. The neck base is the section
//! with the plane through it and the two neck side points; where it crosses
//! the centre back is the back neck point.
//!
//! **Armhole.** The section with the plane through the shoulder point and
//! the underarm point that is seen edge-on from the front.
//!
//! **Elbow, wrist.** The points of the skin closest to the centres of the
//! joints: the outside of the bent elbow, the back of the wrist.
//!
//! **Shoulder width.** The path from shoulder point to shoulder point across
//! the back, in the plane through the two and the back neck point: the way a
//! taut tape lies.
//!
//! Every recipe ends with a plausibility check against anatomical ranges
//! (the constants below): a body on which a line would land in the wrong
//! place is refused with a [`RecipeError`], not given a wrong line.

use glam::{DVec2, DVec3, Vec3A};
use mou_math::tol::LEN_EPS_MM;

use super::refs::{BodyRefs, LandmarkKey, MeasureDef, MeasureDefs, MeasureKey, RefLineKey};
use crate::bvh::Bvh;
use crate::ids::{HalfEdgeId, VertexId};
use crate::path::{PathPoint, SurfacePath};
use crate::surface_point::SurfacePoint;
use crate::topology::Topology;

/// A vertex closer than this to a section plane is on the plane, mm. It
/// absorbs the rounding of a plane built through vertices, which must pass
/// through them exactly.
pub const PLANE_SNAP_MM: f64 = LEN_EPS_MM;

/// A crossing closer than this fraction of its edge to an end of the edge is
/// moved onto the vertex. Ten times `BARY_SNAP`: an edge point of a section
/// stays an edge point when it is rounded to a `SurfacePoint`.
pub const EDGE_END_SNAP: f64 = 1e-3;

/// A limb hangs at least this far below the point where it joins the body,
/// mm: fingers and toes do not count as limbs.
pub const LIMB_MIN_DROP_MM: f64 = 250.0;

/// The bust points are searched in a band this tall below the underarm
/// points, as a fraction of the stature.
pub const BUST_BAND: f64 = 0.08;

/// Step of the search of the waist level, mm: first coarse, then fine around
/// the best coarse level.
pub const WAIST_COARSE_STEP_MM: f64 = 1.0;
pub const WAIST_FINE_STEP_MM: f64 = 0.1;

/// The seat is a plateau: seen from the side the buttocks are as far back as
/// they get, to within this much, over a few centimetres of height. The hip
/// line goes through the middle of that stretch, mm.
pub const SEAT_PLATEAU_MM: f64 = 2.0;

/// Step of the levels at which the seat is sampled, mm.
pub const SEAT_STEP_MM: f64 = 1.0;

/// Where the side line crosses the waist line and the hip line: front arc
/// minus back arc of the half girth, mm. Zero is a side seam that gives a
/// front and a back of the same width.
pub const SIDE_WAIST_FRONT_EXTRA_MM: f64 = 0.0;
pub const SIDE_HIPS_FRONT_EXTRA_MM: f64 = 0.0;

/// The side lines end at this height, a fraction of the stature above the
/// ground: the knee, the hem of a straight skirt.
pub const SIDE_LINE_END_HEIGHT: f64 = 0.30;

/// How far a section may pass from a point it was built through, mm.
pub const PIN_TOLERANCE_MM: f64 = 1e-4;

/// How far a left landmark may be from the mirror image of the right one, mm.
pub const SYMMETRY_TOLERANCE_MM: f64 = 2.0;

/// The highest point of the plane of symmetry must be this close to the
/// highest point of the body, mm.
pub const HEAD_TOP_SLACK_MM: f64 = 1.0;

/// Anatomical ranges, as fractions of the stature above the ground, of the
/// heights the recipes find. Wide enough for any adult, narrow enough to
/// catch a line on the wrong part of the body.
pub const CROTCH_HEIGHT: [f64; 2] = [0.42, 0.51];
pub const HIPS_HEIGHT: [f64; 2] = [0.47, 0.57];
pub const WAIST_HEIGHT: [f64; 2] = [0.58, 0.66];
pub const UNDERBUST_HEIGHT: [f64; 2] = [0.65, 0.73];
pub const BUST_HEIGHT: [f64; 2] = [0.69, 0.77];
pub const UNDERARM_HEIGHT: [f64; 2] = [0.72, 0.80];
pub const SHOULDER_HEIGHT: [f64; 2] = [0.78, 0.86];
pub const NECK_FRONT_HEIGHT: [f64; 2] = [0.79, 0.86];
pub const NECK_BACK_HEIGHT: [f64; 2] = [0.82, 0.89];

/// Ranges of lengths that do not scale with one height alone, as fractions
/// of the stature.
pub const SHOULDER_LINE_LENGTH: [f64; 2] = [0.05, 0.11];
pub const NECK_BASE_LENGTH: [f64; 2] = [0.18, 0.30];
pub const ARMHOLE_LENGTH: [f64; 2] = [0.17, 0.32];

/// Centres of the joints of one arm, mm, in the frame of the body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ArmJoints {
    pub shoulder: DVec3,
    pub elbow: DVec3,
    pub wrist: DVec3,
}

/// What the recipes need besides the surface: the joints of the two arms,
/// left then right. For the female body they are the centres of the joint
/// cubes of `base.obj`, CC0 data.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyJoints {
    pub arms: [ArmJoints; 2],
}

/// Why the recipes cannot place the references on a body.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum RecipeError {
    #[error("the surface is not closed, or the positions do not fit the topology")]
    NotABody,
    /// The body does not have the shape a recipe relies on.
    #[error("{0}")]
    Shape(&'static str),
    /// A recipe found its landmark outside the anatomical range.
    #[error("{what} is {value:.4}, outside the plausible range {range:?}")]
    Implausible {
        what: &'static str,
        value: f64,
        range: [f64; 2],
    },
}

/// The loops of a section: the boundary of the part of the surface where
/// `field`, one value per vertex, is positive. See the [module docs](self).
///
/// Each loop is a closed [`SurfacePath`] that passes [`SurfacePath::validate`].
/// Walking along a loop on the outside of the surface, the positive part is
/// on the left. A crossing lies where the field, interpolated along the
/// edge, is zero; closer than [`EDGE_END_SNAP`] to a vertex it is that
/// vertex. Loops that shrink to fewer than three points are dropped. The
/// order of the loops and their starting points depend only on the input.
///
/// A vertex with a NaN value counts as not positive.
///
/// # Errors
/// [`RecipeError::NotABody`] if the surface has a boundary or `field` does
/// not have one value per vertex.
pub fn section_loops(topo: &Topology, field: &[f64]) -> Result<Vec<SurfacePath>, RecipeError> {
    if u32::try_from(field.len()) != Ok(topo.vertex_count()) {
        return Err(RecipeError::NotABody);
    }
    let positive = |v: VertexId| field[v.index()] > 0.0;
    // A half-edge from a positive vertex to one that is not: where a loop
    // enters the face on its left.
    let enters = |h: HalfEdgeId| positive(topo.origin(h)) && !positive(topo.dest(h));

    let halfedges = topo.halfedge_count();
    let mut visited = vec![false; halfedges as usize];
    let mut loops = Vec::new();
    for start in (0..halfedges).map(HalfEdgeId) {
        if visited[start.index()] || !enters(start) {
            continue;
        }
        let mut points: Vec<PathPoint> = Vec::new();
        let mut h = start;
        loop {
            visited[h.index()] = true;
            let point = crossing(topo, field, h);
            if points.last() != Some(&point) {
                points.push(point);
            }
            // The face of `h` has vertices (origin, dest, third), with the
            // origin positive and the destination not. The loop leaves through
            // the other half-edge that runs from a non-positive vertex to a
            // positive one: the positive part stays on the left.
            let across = h.next();
            let exit = if positive(topo.dest(across)) {
                across
            } else {
                h.prev()
            };
            // The twin runs from positive to non-positive: it enters the
            // next face. Every entering half-edge has one successor and one
            // predecessor, so the walk comes back to where it started.
            h = topo.twin(exit).ok_or(RecipeError::NotABody)?;
            if h == start {
                break;
            }
        }
        while points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        if points.len() >= 3 {
            loops.push(SurfacePath {
                points,
                closed: true,
            });
        }
    }
    Ok(loops)
}

/// The point where the section crosses `h`, which runs from a positive
/// vertex to one that is not.
fn crossing(topo: &Topology, field: &[f64], h: HalfEdgeId) -> PathPoint {
    let (origin, dest) = (topo.origin(h), topo.dest(h));
    let (from, to) = (field[origin.index()], field[dest.index()]);
    // Zero of the linear interpolation, as a parameter from the origin. With
    // `to` zero (or NaN) the crossing is the destination itself.
    let s = if to < 0.0 { from / (from - to) } else { 1.0 };
    if s >= 1.0 - EDGE_END_SNAP {
        PathPoint::Vertex(dest)
    } else if s <= EDGE_END_SNAP {
        PathPoint::Vertex(origin)
    } else {
        let edge = topo.edge(h);
        let t = if edge.halfedge() == h { s } else { 1.0 - s };
        PathPoint::Edge { edge, t }
    }
}

/// Left or right of the body (decision D15: +X is the body's left).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
}

impl Side {
    const BOTH: [Self; 2] = [Self::Left, Self::Right];

    /// Sign of `x` on this side.
    fn sign(self) -> f64 {
        match self {
            Self::Left => 1.0,
            Self::Right => -1.0,
        }
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// A loop of a section with the position of each of its points.
#[derive(Debug, Clone)]
struct Ring {
    points: Vec<PathPoint>,
    at: Vec<DVec3>,
}

impl Ring {
    fn len(&self) -> usize {
        self.points.len()
    }

    /// Makes point `start` the first.
    fn rotate(&mut self, start: usize) {
        self.points.rotate_left(start);
        self.at.rotate_left(start);
    }

    /// Reverses the direction, keeping the first point first.
    fn reverse(&mut self) {
        self.points[1..].reverse();
        self.at[1..].reverse();
    }

    /// Index of the point of the ring on the same vertex or edge as `point`.
    fn index_of(&self, point: &PathPoint) -> Option<usize> {
        self.points.iter().position(|p| match (p, point) {
            (PathPoint::Vertex(a), PathPoint::Vertex(b)) => a == b,
            (PathPoint::Edge { edge: a, .. }, PathPoint::Edge { edge: b, .. }) => a == b,
            _ => false,
        })
    }

    /// Makes the ring pass exactly through `pin`, a point its plane was built
    /// through: the crossing computed on the same edge, a rounding away from
    /// it, is replaced by `pin`. Returns the index.
    fn pin(&mut self, body: &Body<'_>, pin: &Landmark) -> Result<usize, RecipeError> {
        let index = self.index_of(&pin.on_path).ok_or(RecipeError::Shape(
            "a section misses a point it was built through",
        ))?;
        if self.at[index].distance(pin.at) > PIN_TOLERANCE_MM {
            return Err(RecipeError::Shape(
                "a section passes too far from a point it was built through",
            ));
        }
        self.points[index] = pin.on_path;
        self.at[index] = body.position(&pin.on_path);
        Ok(index)
    }

    /// The landmark at point `index` of the ring. A landmark is stored
    /// rounded to `f32`: the rounded point takes the place of the original
    /// in the ring, so that the line passes through its landmark exactly.
    fn place(&mut self, body: &Body<'_>, index: usize) -> Result<Landmark, RecipeError> {
        let landmark = body.landmark(&self.points[index])?;
        self.points[index] = landmark.on_path;
        self.at[index] = landmark.at;
        Ok(landmark)
    }

    /// The points from `from` to `to`, both included, walking forward
    /// (wrapping past the end).
    fn arc(&self, from: usize, to: usize) -> Vec<PathPoint> {
        let n = self.len();
        let count = (to + n - from) % n + 1;
        (0..count).map(|k| self.points[(from + k) % n]).collect()
    }

    /// Length of the closed polyline, mm.
    fn length(&self) -> f64 {
        let n = self.len();
        (0..n)
            .map(|i| self.at[i].distance(self.at[(i + 1) % n]))
            .sum()
    }

    /// Girth with a taut tape held level (decision D18): the perimeter of the
    /// convex hull of the ring seen from above.
    fn hull_girth(&self, flat: &mut Vec<DVec2>, scratch: &mut Vec<DVec2>) -> f64 {
        flat.clear();
        flat.extend(self.at.iter().map(|p| DVec2::new(p.x, p.z)));
        mou_math::convex_hull_perimeter(flat, scratch)
    }

    /// Index of the point, among those `keep` accepts, with the smallest `key`.
    fn argmin(
        &self,
        range: std::ops::Range<usize>,
        keep: impl Fn(DVec3) -> bool,
        key: impl Fn(DVec3) -> f64,
    ) -> Option<usize> {
        range
            .filter(|&i| keep(self.at[i]))
            .min_by(|&i, &j| key(self.at[i]).total_cmp(&key(self.at[j])))
    }

    fn path(self) -> SurfacePath {
        SurfacePath {
            points: self.points,
            closed: true,
        }
    }
}

/// A landmark while the recipes run: as it is stored, as a point of a path,
/// and where it is on the neutral body.
#[derive(Debug, Clone, Copy)]
struct Landmark {
    point: SurfacePoint,
    on_path: PathPoint,
    at: DVec3,
}

/// The neutral body and what is measured on it once.
struct Body<'a> {
    topo: &'a Topology,
    pos: &'a [Vec3A],
    /// Positions in `f64`.
    points: Vec<DVec3>,
    /// Height of the lowest and of the highest point.
    ground: f64,
    top: f64,
}

impl<'a> Body<'a> {
    fn new(topo: &'a Topology, pos: &'a [Vec3A]) -> Result<Self, RecipeError> {
        let fits = u32::try_from(pos.len()) == Ok(topo.vertex_count());
        if !fits || pos.is_empty() || topo.boundary_loops() != 0 {
            return Err(RecipeError::NotABody);
        }
        if pos.iter().any(|p| !p.is_finite()) {
            return Err(RecipeError::NotABody);
        }
        let points: Vec<DVec3> = pos.iter().map(|p| p.as_dvec3()).collect();
        let (ground, top) = points
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p.y), hi.max(p.y))
            });
        Ok(Self {
            topo,
            pos,
            points,
            ground,
            top,
        })
    }

    fn stature(&self) -> f64 {
        self.top - self.ground
    }

    fn vertex(&self, v: VertexId) -> DVec3 {
        self.points[v.index()]
    }

    fn position(&self, point: &PathPoint) -> DVec3 {
        point.position_f64(self.topo, self.pos)
    }

    /// The vertices, with their positions.
    fn vertices(&self) -> impl Iterator<Item = (VertexId, DVec3)> + '_ {
        (0..).map(VertexId).zip(self.points.iter().copied())
    }

    /// Checks that the height `y` is in `range`, a fraction of the stature.
    fn check_height(&self, what: &'static str, y: f64, range: [f64; 2]) -> Result<(), RecipeError> {
        check(what, (y - self.ground) / self.stature(), range)
    }

    /// The loops of the section where `distance`, the signed distance from a
    /// plane in mm, changes sign; vertices within [`PLANE_SNAP_MM`] are on
    /// the plane.
    fn rings(&self, distance: impl Fn(DVec3) -> f64) -> Result<Vec<Ring>, RecipeError> {
        self.rings_of(&self.field(distance))
    }

    /// The field of a section: `distance` at every vertex, zero within
    /// [`PLANE_SNAP_MM`].
    fn field(&self, distance: impl Fn(DVec3) -> f64) -> Vec<f64> {
        self.points
            .iter()
            .map(|&p| {
                let d = distance(p);
                if d.abs() <= PLANE_SNAP_MM { 0.0 } else { d }
            })
            .collect()
    }

    /// The loops of the section of `field`, with their positions.
    fn rings_of(&self, field: &[f64]) -> Result<Vec<Ring>, RecipeError> {
        Ok(section_loops(self.topo, field)?
            .into_iter()
            .map(|path| Ring {
                at: path.points.iter().map(|p| self.position(p)).collect(),
                points: path.points,
            })
            .collect())
    }

    /// The loops of the section with the plane through `origin` with normal
    /// `normal`, positive on the side the normal points to.
    fn plane_rings(&self, origin: DVec3, normal: DVec3) -> Result<Vec<Ring>, RecipeError> {
        let normal = normal.try_normalize().ok_or(RecipeError::Shape(
            "three points of a section plane are aligned",
        ))?;
        self.rings(|p| normal.dot(p - origin))
    }

    /// The level section of the trunk at height `y`: the one loop that
    /// crosses the plane of symmetry, starting on the centre front and going
    /// round by the body's left. Arms and hands, which are separate loops at
    /// most heights of the trunk, are left out.
    fn trunk_ring(&self, y: f64) -> Result<Ring, RecipeError> {
        let mut crossing = self
            .rings(|p| p.y - y)?
            .into_iter()
            .filter(|ring| ring.at.iter().any(|p| p.x > 0.0) && ring.at.iter().any(|p| p.x < 0.0));
        let (Some(mut ring), None) = (crossing.next(), crossing.next()) else {
            return Err(RecipeError::Shape(
                "a level section does not cross the plane of symmetry exactly once",
            ));
        };
        // With above positive, the ring leaves the centre front toward +X.
        let front =
            ring.argmin(0..ring.len(), |p| p.x == 0.0, |p| -p.z)
                .ok_or(RecipeError::Shape(
                    "the body has no edges along its plane of symmetry",
                ))?;
        ring.rotate(front);
        Ok(ring)
    }

    /// The landmark at `point`, rounded to what the asset stores.
    fn landmark(&self, point: &PathPoint) -> Result<Landmark, RecipeError> {
        let face = match *point {
            PathPoint::Vertex(v) => self.topo.vertex_halfedge(v).face(),
            PathPoint::Edge { edge, .. } => edge.halfedge().face(),
            PathPoint::Face(p) => p.face,
        };
        let point = point
            .on_face(self.topo, face)
            .ok_or(RecipeError::Shape("a landmark is not on the surface"))?;
        Ok(self.landmark_at(point))
    }

    fn landmark_at(&self, point: SurfacePoint) -> Landmark {
        let on_path = PathPoint::from_surface_point(self.topo, point);
        Landmark {
            point,
            on_path,
            at: self.position(&on_path),
        }
    }
}

fn check(what: &'static str, value: f64, range: [f64; 2]) -> Result<(), RecipeError> {
    if (range[0]..=range[1]).contains(&value) {
        Ok(())
    } else {
        Err(RecipeError::Implausible { what, value, range })
    }
}

/// The one item of `items`, or the error `what`.
fn only<T>(items: impl IntoIterator<Item = T>, what: &'static str) -> Result<T, RecipeError> {
    let mut items = items.into_iter();
    match (items.next(), items.next()) {
        (Some(item), None) => Ok(item),
        _ => Err(RecipeError::Shape(what)),
    }
}

/// Where the limbs join the body: the crotch and the two underarm points
/// (left, right).
///
/// Sweep the vertices from the lowest up, keeping the connected components of
/// what is below the sweep in a union-find. A vertex that joins two
/// components is a saddle of the height; the younger component dies there,
/// and how far below the saddle it was born is its persistence. A limb is a
/// component that dies at least [`LIMB_MIN_DROP_MM`] above its lowest point.
/// A standing body has three: a leg, at the crotch, and the two arms.
fn limb_joins(body: &Body<'_>) -> Result<(VertexId, [VertexId; 2]), RecipeError> {
    fn find(parent: &mut [u32], mut v: u32) -> u32 {
        while parent[v as usize] != v {
            parent[v as usize] = parent[parent[v as usize] as usize];
            v = parent[v as usize];
        }
        v
    }
    let count = body.topo.vertex_count();
    let height = |v: u32| body.points[v as usize].y;
    let mut order: Vec<u32> = (0..count).collect();
    order.sort_unstable_by(|&a, &b| height(a).total_cmp(&height(b)).then(a.cmp(&b)));
    let mut rank = vec![0_u32; count as usize];
    for (r, &v) in (0_u32..).zip(&order) {
        rank[v as usize] = r;
    }
    // A component is named by its lowest vertex, which stays its root.
    let mut parent: Vec<u32> = (0..count).collect();
    let mut joins = Vec::new();
    let mut below: Vec<u32> = Vec::new();
    for &v in &order {
        below.clear();
        for w in body.topo.neighbors(VertexId(v)) {
            if rank[w.index()] < rank[v as usize] {
                below.push(find(&mut parent, w.0));
            }
        }
        below.sort_unstable_by_key(|&root| rank[root as usize]);
        below.dedup();
        let Some(&oldest) = below.first() else {
            continue;
        };
        if below[1..]
            .iter()
            .any(|&root| height(v) - height(root) >= LIMB_MIN_DROP_MM)
        {
            joins.push(VertexId(v));
        }
        for &root in &below[1..] {
            parent[root as usize] = oldest;
        }
        parent[v as usize] = oldest;
    }
    let &[crotch, a, b] = joins.as_slice() else {
        return Err(RecipeError::Shape(
            "the body does not have two legs and two arms that hang from it",
        ));
    };
    let (left, right) = if body.vertex(a).x > 0.0 {
        (a, b)
    } else {
        (b, a)
    };
    if body.vertex(crotch).x != 0.0 || body.vertex(left).x <= 0.0 || body.vertex(right).x >= 0.0 {
        return Err(RecipeError::Shape(
            "the legs do not join on the plane of symmetry, or the arms on its two sides",
        ));
    }
    Ok((crotch, [left, right]))
}

/// The vertex with the largest `key` among those `keep` accepts, which must
/// also be a peak: no neighbour has a larger key. A maximum on the border of
/// the search zone is not a peak, and means the zone missed what it was for.
fn peak(
    body: &Body<'_>,
    keep: impl Fn(DVec3) -> bool,
    key: impl Fn(DVec3) -> f64,
    what: &'static str,
) -> Result<VertexId, RecipeError> {
    let (best, at) = body
        .vertices()
        .filter(|&(_, p)| keep(p))
        .max_by(|a, b| key(a.1).total_cmp(&key(b.1)).then(b.0.cmp(&a.0)))
        .ok_or(RecipeError::Shape(what))?;
    let is_peak = body
        .topo
        .neighbors(best)
        .all(|w| key(body.vertex(w)) <= key(at));
    if is_peak {
        Ok(best)
    } else {
        Err(RecipeError::Shape(what))
    }
}

/// The value at `point` of `field`, one value per vertex, interpolated
/// linearly on the faces: the function whose zero set a section is.
fn field_at(topo: &Topology, field: &[f64], point: &PathPoint) -> Option<f64> {
    match *point {
        PathPoint::Vertex(v) => Some(field[v.index()]),
        PathPoint::Edge { edge, t } => {
            let [a, b] = topo.edge_vertices(edge).map(|v| field[v.index()]);
            Some(a + (b - a) * t)
        }
        PathPoint::Face(_) => None,
    }
}

/// The point of the segment from point `index` of `ring` to the next where a
/// function that is linear on the face of the segment, and has the values
/// `from` and `to` (of opposite signs) at its ends, is zero: a point of the
/// face the segment lies in.
fn crossing_of_segment(
    body: &Body<'_>,
    ring: &Ring,
    index: usize,
    (from, to): (f64, f64),
) -> Result<SurfacePoint, RecipeError> {
    let next = (index + 1) % ring.len();
    let (a, b) = (&ring.points[index], &ring.points[next]);
    let lost = RecipeError::Shape("a segment of a section does not lie in a face");
    let face = PathPoint::common_face(body.topo, a, b).ok_or(lost.clone())?;
    let (Some(pa), Some(pb)) = (a.on_face(body.topo, face), b.on_face(body.topo, face)) else {
        return Err(lost);
    };
    let s = from / (from - to);
    // Barycentric coordinates are affine along a segment of the face. The
    // rounding to `f32` is the precision of a stored point.
    #[allow(clippy::cast_possible_truncation)]
    let lerp = |k: usize| {
        let (from, to) = (f64::from(pa.uv[k]), f64::from(pb.uv[k]));
        (from + (to - from) * s) as f32
    };
    SurfacePoint::new(face, [lerp(0), lerp(1)]).ok_or(lost)
}

/// Landmarks and lines found on the side plane, per side.
struct SidePlane {
    shoulder: [Landmark; 2],
    neck_side: [Landmark; 2],
    shoulder_line: [Vec<PathPoint>; 2],
}

/// The side plane and what lies on it; see the [module docs](self).
fn side_plane(
    body: &Body<'_>,
    underarm: [VertexId; 2],
    joints: &BodyJoints,
) -> Result<SidePlane, RecipeError> {
    let z = f64::midpoint(body.vertex(underarm[0]).z, body.vertex(underarm[1]).z);
    // Behind the plane is positive: from the top of the head the outline
    // goes down the body's left side first (checked below).
    let mut ring = only(
        body.rings(|p| z - p.z)?.into_iter().filter(|ring| {
            underarm
                .iter()
                .all(|&v| ring.index_of(&PathPoint::Vertex(v)).is_some())
        }),
        "the side plane does not cut the body in one outline through both underarm points",
    )?;
    let top = ring
        .argmin(0..ring.len(), |_| true, |p| -p.y)
        .ok_or(RecipeError::NotABody)?;
    ring.rotate(top);
    let n = ring.len();
    let under = underarm.map(|v| ring.index_of(&PathPoint::Vertex(v)).unwrap_or(0));
    if under[0] >= under[1] {
        return Err(RecipeError::Shape(
            "the outline of the side plane does not go round the body as expected",
        ));
    }
    // The stretch of the outline from the top of the head to each underarm
    // point: over the shoulder and along the arm.
    let stretch = [0..under[0], under[1] + 1..n];

    let mut shoulder_index = [0; 2];
    let mut neck_index = [0; 2];
    for side in Side::BOTH {
        let s = side.index();
        let joint = joints.arms[s].shoulder;
        // The bone is closest to the skin on top of the joint.
        let shoulder = ring
            .argmin(
                stretch[s].clone(),
                |p| p.y > joint.y,
                |p| p.distance_squared(joint),
            )
            .ok_or(RecipeError::Shape("no skin above a shoulder joint"))?;
        // Between the shoulder point and the head, the outline is a hollow:
        // flat along the shoulder, steep up the neck. `|x| + y` is smallest
        // where the two meet, at the point of slope 1.
        let toward_head = match side {
            Side::Left => 0..shoulder + 1,
            Side::Right => shoulder..n,
        };
        let neck = ring
            .argmin(toward_head, |_| true, |p| side.sign() * p.x + p.y)
            .ok_or(RecipeError::NotABody)?;
        shoulder_index[s] = shoulder;
        neck_index[s] = neck;
    }
    let shoulder = [
        ring.place(body, shoulder_index[0])?,
        ring.place(body, shoulder_index[1])?,
    ];
    let neck_side = [
        ring.place(body, neck_index[0])?,
        ring.place(body, neck_index[1])?,
    ];

    // Lines run from the neck out on both sides: the right one is walked
    // against the outline.
    let mut right = ring.arc(shoulder_index[1], neck_index[1]);
    right.reverse();
    Ok(SidePlane {
        shoulder,
        neck_side,
        shoulder_line: [ring.arc(neck_index[0], shoulder_index[0]), right],
    })
}

/// The point of the left half of `ring`, a girth that starts on the centre
/// front and crosses the centre back at point `back`, where the arc from the
/// centre front is longer than the arc to the centre back by `front_extra`
/// mm. Arcs are measured along the ring, on the skin.
fn balance_point(ring: &Ring, back: usize, front_extra: f64) -> Result<DVec3, RecipeError> {
    let half: f64 = (0..back).map(|i| ring.at[i].distance(ring.at[i + 1])).sum();
    let target = f64::midpoint(half, front_extra);
    let mut walked = 0.0;
    for i in 0..back {
        let step = ring.at[i].distance(ring.at[i + 1]);
        if walked + step >= target && step > 0.0 {
            return Ok(ring.at[i].lerp(ring.at[i + 1], (target - walked) / step));
        }
        walked += step;
    }
    Err(RecipeError::Shape(
        "a girth is too short for its side point",
    ))
}

/// The side seam seen from the side of the body: the depth `z` of the side
/// line at each height. See the [module docs](self).
#[derive(Debug, Clone, Copy)]
struct SideProfile {
    /// Height and depth of the points the line is led through, from the top
    /// down: the underarm point, the side point of the waist, the side point
    /// of the hips.
    knots: [SideKnot; 3],
}

/// A point of the side seam seen from the side: height `y`, depth `z`.
#[derive(Debug, Clone, Copy)]
struct SideKnot {
    y: f64,
    z: f64,
}

impl SideProfile {
    /// Depth of the side line at height `y`. Above the first knot and below
    /// the last it is constant; between two knots it is the cubic with no
    /// slope at either, `3t² − 2t³` (a Hermite cubic with zero tangents).
    /// That is monotone between knots (Fritsch and Carlson, "Monotone
    /// piecewise cubic interpolation", 1980: zero tangents always are), so
    /// the line never swings beyond a knot, and it has no corner anywhere.
    fn depth(&self, y: f64) -> f64 {
        let [top, .., bottom] = self.knots;
        if y >= top.y {
            return top.z;
        }
        if y <= bottom.y {
            return bottom.z;
        }
        let below = self.knots.iter().position(|knot| knot.y <= y).unwrap_or(2);
        let (a, b) = (self.knots[below - 1], self.knots[below]);
        let t = (a.y - y) / (a.y - b.y);
        a.z + (b.z - a.z) * t * t * (3.0 - 2.0 * t)
    }
}

/// The side lines, left and right, and the field they are a section of:
/// behind the side seam is positive.
fn side_lines(
    body: &Body<'_>,
    underarm: [VertexId; 2],
    profile: &SideProfile,
    end_y: f64,
) -> Result<([Vec<PathPoint>; 2], Vec<f64>), RecipeError> {
    let field = body.field(|p| profile.depth(p.y) - p.z);
    let mut ring = only(
        body.rings_of(&field)?.into_iter().filter(|ring| {
            underarm
                .iter()
                .all(|&v| ring.index_of(&PathPoint::Vertex(v)).is_some())
        }),
        "the side seam does not cut the body in one outline through both underarm points",
    )?;
    let top = ring
        .argmin(0..ring.len(), |_| true, |p| -p.y)
        .ok_or(RecipeError::NotABody)?;
    ring.rotate(top);
    let under = underarm.map(|v| ring.index_of(&PathPoint::Vertex(v)).unwrap_or(0));
    // From the top of the head the outline goes down the body's left first.
    if under[0] >= under[1] {
        return Err(RecipeError::Shape(
            "the outline of the side seam does not go round the body as expected",
        ));
    }
    // Down the outside of each leg to the first point at the end height or
    // below it; the right line is walked against the outline.
    let at_end = |i: &usize| ring.at[*i].y <= end_y;
    let short = RecipeError::Shape("the side line does not reach its end height");
    let left_end = (under[0]..under[1]).find(at_end).ok_or(short.clone())?;
    let right_end = (under[0]..under[1]).rev().find(at_end).ok_or(short)?;
    if left_end >= right_end {
        return Err(RecipeError::Shape(
            "the two side lines meet before they end",
        ));
    }
    let mut right = ring.arc(right_end, under[1]);
    right.reverse();
    Ok(([ring.arc(under[0], left_end), right], field))
}

/// The level of the middle of the seat; see the [module docs](self).
///
/// `peak_y` is the height of the most backward point of the buttocks. How
/// far back the trunk reaches at a level, seen from the side, is at its
/// largest there; but that profile is flat, and the largest value is held to
/// a fraction of a millimetre over centimetres: where exactly the peak falls
/// is decided by the facets, and on this body it is near the upper end of
/// the flat stretch. The level returned is the middle of the stretch round
/// the peak where the profile is within [`SEAT_PLATEAU_MM`] of its largest
/// value: what the eye takes for the fullest point. The profile is sampled
/// every [`SEAT_STEP_MM`] outward from the peak, and each end of the stretch
/// is where the straight line between two samples meets the threshold, so
/// that the level moves continuously with the shape.
fn seat_level(body: &Body<'_>, peak_y: f64, low: f64, high: f64) -> Result<f64, RecipeError> {
    let back_at = |y: f64| -> Result<f64, RecipeError> {
        let ring = body.trunk_ring(y)?;
        Ok(ring
            .at
            .iter()
            .map(|p| -p.z)
            .fold(f64::NEG_INFINITY, f64::max))
    };
    let threshold = back_at(peak_y)? - SEAT_PLATEAU_MM;
    // Distance from the peak to the end of the stretch, downward and upward.
    let mut reach = [0.0; 2];
    for (reach, direction) in reach.iter_mut().zip([-1.0, 1.0]) {
        // How far above the threshold the last sample was.
        let mut inside = SEAT_PLATEAU_MM;
        for k in 1_u32.. {
            let y = peak_y + direction * f64::from(k) * SEAT_STEP_MM;
            if y <= low || y >= high {
                return Err(RecipeError::Shape(
                    "the seat does not end between crotch and waist",
                ));
            }
            let above = back_at(y)? - threshold;
            if above <= 0.0 {
                let last = f64::from(k - 1) * SEAT_STEP_MM;
                *reach = last + SEAT_STEP_MM * inside / (inside - above);
                break;
            }
            inside = above;
        }
    }
    Ok(peak_y + (reach[1] - reach[0]) / 2.0)
}

/// The height of the foot of the breast; see the [module docs](self).
fn underbust_height(body: &Body<'_>, apex: VertexId, waist_y: f64) -> Result<f64, RecipeError> {
    let apex_x = body.vertex(apex).x;
    let lost = RecipeError::Shape("no vertical profile through the bust point");
    let ring = body
        .rings(|p| p.x - apex_x)?
        .into_iter()
        .find(|ring| ring.index_of(&PathPoint::Vertex(apex)).is_some())
        .ok_or(lost.clone())?;
    let count = ring.len();
    let start = ring.index_of(&PathPoint::Vertex(apex)).ok_or(lost)?;
    // Down the front: the direction in which the profile descends.
    let forward = ring.at[(start + 1) % count].y < ring.at[start].y;
    let step = |index: usize| {
        if forward {
            (index + 1) % count
        } else {
            (index + count - 1) % count
        }
    };
    let mut profile = vec![ring.at[start]];
    let mut index = start;
    while profile.last().is_some_and(|p| p.y > waist_y) {
        index = step(index);
        if index == start {
            return Err(RecipeError::Shape(
                "the profile through the bust point never reaches the waist",
            ));
        }
        profile.push(ring.at[index]);
    }
    let (a, b) = (profile[0], profile[profile.len() - 1]);
    // Distance behind the chord from `a` down to `b`, in the plane (z, y):
    // the cross product of the chord and the vector to the point. Positive
    // toward -Z because the chord runs downward.
    let behind = |p: DVec3| (p.z - a.z) * (b.y - a.y) - (p.y - a.y) * (b.z - a.z);
    let foot = profile
        .iter()
        .copied()
        .max_by(|p, q| behind(*p).total_cmp(&behind(*q)))
        .filter(|p| behind(*p) > 0.0)
        .ok_or(RecipeError::Shape("no hollow under the bust point"))?;
    Ok(foot.y)
}

/// The level of the smallest taut-tape girth strictly between `low` and
/// `high`, and its ring.
fn waist_ring(body: &Body<'_>, low: f64, high: f64) -> Result<Ring, RecipeError> {
    let (mut flat, mut scratch) = (Vec::new(), Vec::new());
    let mut girth_at = |y: f64| -> Result<f64, RecipeError> {
        Ok(body.trunk_ring(y)?.hull_girth(&mut flat, &mut scratch))
    };
    // First level with the smallest girth among `start + k * step`, k in 1..=count.
    let mut search = |start: f64, step: f64, count: u32| -> Result<(u32, f64), RecipeError> {
        let mut best: Option<(u32, f64)> = None;
        for k in 1..=count {
            let girth = girth_at(start + f64::from(k) * step)?;
            if best.is_none_or(|(_, least)| girth < least) {
                best = Some((k, girth));
            }
        }
        best.ok_or(RecipeError::Shape("no room between hip line and bust line"))
    };
    // The spans are a few hundred mm: the counts are small integers.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = |span: f64, step: f64| (span / step).ceil().max(0.0) as u32;
    let count = steps(high - low, WAIST_COARSE_STEP_MM).saturating_sub(1);
    let (k, _) = search(low, WAIST_COARSE_STEP_MM, count)?;
    if k == 1 || k == count {
        return Err(RecipeError::Shape(
            "the trunk has no narrowest level between hip line and bust line",
        ));
    }
    let coarse = low + f64::from(k) * WAIST_COARSE_STEP_MM;
    let start = coarse - WAIST_COARSE_STEP_MM;
    let fine = steps(2.0 * WAIST_COARSE_STEP_MM, WAIST_FINE_STEP_MM).saturating_sub(1);
    let (k, _) = search(start, WAIST_FINE_STEP_MM, fine)?;
    body.trunk_ring(start + f64::from(k) * WAIST_FINE_STEP_MM)
}

/// The pit of the throat: walking up the centre front from the bust line,
/// the deepest point of the first stretch that lies behind where the centre
/// front is at the bust line. That stretch is the hollow of the neck: it ends
/// where the chin comes as far forward as the chest.
///
/// `midline` starts at the top of the head and goes down the front; `crotch`
/// is the index of the crotch in it.
fn neck_front(
    midline: &Ring,
    crotch: usize,
    bust_y: f64,
    chest_z: f64,
) -> Result<usize, RecipeError> {
    let lost = RecipeError::Shape("no hollow between chest and chin on the centre front");
    // Going up: decreasing index.
    let mut above = (0..crotch)
        .rev()
        .skip_while(|&i| midline.at[i].y <= bust_y)
        .skip_while(|&i| midline.at[i].z >= chest_z)
        .peekable();
    let mut deepest: Option<usize> = None;
    while let Some(i) = above.next_if(|&i| midline.at[i].z < chest_z) {
        if deepest.is_none_or(|d| midline.at[i].z < midline.at[d].z) {
            deepest = Some(i);
        }
    }
    // The hollow must end below the top of the head, at a chin.
    if above.peek().is_none() {
        return Err(lost);
    }
    deepest.ok_or(lost)
}

/// A closed ring through landmarks, rotated to start at `start`.
fn ring_through(
    body: &Body<'_>,
    rings: Vec<Ring>,
    start: &Landmark,
    others: &[&Landmark],
    what: &'static str,
) -> Result<Ring, RecipeError> {
    let mut ring = only(
        rings.into_iter().filter(|ring| {
            std::iter::once(&start)
                .chain(others)
                .all(|pin| ring.index_of(&pin.on_path).is_some())
        }),
        what,
    )?;
    let first = ring.pin(body, start)?;
    ring.rotate(first);
    for pin in others {
        ring.pin(body, pin)?;
    }
    Ok(ring)
}

/// The armhole of one side; see the [module docs](self).
fn armhole(
    body: &Body<'_>,
    side: Side,
    shoulder: &Landmark,
    underarm: &Landmark,
) -> Result<Ring, RecipeError> {
    // Seen edge-on from the front: the plane contains the direction Z. The
    // arm is on its positive side, so the section is the ring round the arm
    // also where the plane goes on into the trunk below the underarm point.
    let normal = (underarm.at - shoulder.at).cross(DVec3::Z);
    let normal = if normal.x * side.sign() < 0.0 {
        -normal
    } else {
        normal
    };
    let mut ring = ring_through(
        body,
        body.plane_rings(underarm.at, normal)?,
        shoulder,
        &[underarm],
        "the armhole plane does not cut one ring through shoulder and underarm points",
    )?;
    // Down the front first, on both sides.
    if ring.at[1].z < ring.at[ring.len() - 1].z {
        ring.reverse();
    }
    Ok(ring)
}

/// The references being collected.
#[derive(Default)]
struct Found {
    landmarks: Vec<(LandmarkKey, SurfacePoint)>,
    lines: Vec<(RefLineKey, SurfacePath)>,
}

impl Found {
    fn landmark(&mut self, key: LandmarkKey, landmark: &Landmark) {
        self.landmarks.push((key, landmark.point));
    }

    fn pair(&mut self, keys: [LandmarkKey; 2], pair: &[Landmark; 2]) -> Result<(), RecipeError> {
        let mirror = DVec3::new(-pair[1].at.x, pair[1].at.y, pair[1].at.z);
        if pair[0].at.distance(mirror) > SYMMETRY_TOLERANCE_MM {
            return Err(RecipeError::Shape(
                "a left landmark is not the mirror image of the right one",
            ));
        }
        self.landmark(keys[0], &pair[0]);
        self.landmark(keys[1], &pair[1]);
        Ok(())
    }

    fn open(&mut self, key: RefLineKey, points: Vec<PathPoint>) {
        let closed = false;
        self.lines.push((key, SurfacePath { points, closed }));
    }

    fn closed(&mut self, key: RefLineKey, ring: Ring) {
        self.lines.push((key, ring.path()));
    }
}

/// Finds the landmarks, the reference lines and the measurement definitions
/// of the body with topology `topo` and neutral positions `pos`, by the
/// recipes of the [module docs](self).
///
/// Deterministic: the result depends only on the arguments. Meant to run
/// once, when an asset is built: it takes a few hundred sections of the mesh.
///
/// The result has every key and obeys the rules of [`refs`](super::refs)
/// (`BodyAsset::with_refs` checks them).
///
/// # Errors
/// The body is not closed, is not symmetric with edges on the plane `x = 0`,
/// or a recipe lands outside its anatomical range: see [`RecipeError`].
#[allow(clippy::too_many_lines)]
pub fn body_references(
    topo: &Topology,
    pos: &[Vec3A],
    joints: &BodyJoints,
) -> Result<(BodyRefs, MeasureDefs), RecipeError> {
    use LandmarkKey as L;
    use RefLineKey as R;

    let body = Body::new(topo, pos)?;
    let mut found = Found::default();
    let vertex = |v: VertexId| body.landmark(&PathPoint::Vertex(v));

    // Where the limbs join.
    let (crotch_vertex, underarm_vertices) = limb_joins(&body)?;
    let crotch = vertex(crotch_vertex)?;
    let underarm = [vertex(underarm_vertices[0])?, vertex(underarm_vertices[1])?];
    body.check_height("height of the crotch", crotch.at.y, CROTCH_HEIGHT)?;
    body.check_height(
        "height of the underarm points",
        underarm[0].at.y,
        UNDERARM_HEIGHT,
    )?;
    found.landmark(L::Crotch, &crotch);
    found.pair([L::UnderarmL, L::UnderarmR], &underarm)?;

    // The plane of symmetry: one loop of vertices, from the top of the head
    // down the front (the body's left is the positive side) and up the back.
    let mut midline = only(
        body.rings(|p| p.x)?,
        "the plane of symmetry does not cut the body in one loop",
    )?;
    let on_plane =
        |(point, at): (&PathPoint, &DVec3)| matches!(point, PathPoint::Vertex(_)) && at.x == 0.0;
    if !midline.points.iter().zip(&midline.at).all(on_plane) {
        return Err(RecipeError::Shape(
            "the body has no edges along its plane of symmetry",
        ));
    }
    let top = midline
        .argmin(0..midline.len(), |_| true, |p| -p.y)
        .ok_or(RecipeError::NotABody)?;
    midline.rotate(top);
    let crotch_index = midline.index_of(&crotch.on_path).ok_or(RecipeError::Shape(
        "the crotch is not on the plane of symmetry",
    ))?;
    let top_of_head = body.landmark(&midline.points[0])?;
    if body.top - top_of_head.at.y > HEAD_TOP_SLACK_MM {
        return Err(RecipeError::Shape(
            "the highest point of the body is not on the plane of symmetry",
        ));
    }
    found.landmark(L::TopOfHead, &top_of_head);

    // Lowest vertex; of two equally low, the one on the body's left.
    let sole = body
        .vertices()
        .min_by(|a, b| a.1.y.total_cmp(&b.1.y).then(b.1.x.total_cmp(&a.1.x)))
        .map(|(v, _)| vertex(v))
        .ok_or(RecipeError::NotABody)??;
    found.landmark(L::Sole, &sole);

    // Bust points and bust line.
    let underarm_y = f64::midpoint(underarm[0].at.y, underarm[1].at.y);
    let band = underarm_y - BUST_BAND * body.stature();
    let mut apex_vertices = [VertexId(0); 2];
    for side in Side::BOTH {
        let limit = underarm[side.index()].at.x * side.sign();
        apex_vertices[side.index()] = peak(
            &body,
            |p| {
                p.y > band
                    && p.y < underarm_y
                    && p.x * side.sign() > 0.0
                    && p.x * side.sign() < limit
            },
            |p| p.z,
            "no bust point on the chest below the underarm",
        )?;
    }
    let apex = [vertex(apex_vertices[0])?, vertex(apex_vertices[1])?];
    found.pair([L::BustApexL, L::BustApexR], &apex)?;
    let bust_y = f64::midpoint(apex[0].at.y, apex[1].at.y);
    body.check_height("height of the bust line", bust_y, BUST_HEIGHT)?;
    let bust = body.trunk_ring(bust_y)?;

    // Hip line, through the most backward point of the buttocks: between the
    // crotch and half-way to the underarm, which leaves the shoulder blades out.
    let seat_top = f64::midpoint(crotch.at.y, underarm_y);
    let mut peak_y = 0.0;
    for side in Side::BOTH {
        let seat = peak(
            &body,
            |p| p.y > crotch.at.y && p.y < seat_top && p.x * side.sign() > 0.0,
            |p| -p.z,
            "no buttock between crotch and waist",
        )?;
        peak_y += body.vertex(seat).y / 2.0;
    }
    let hips_y = seat_level(&body, peak_y, crotch.at.y, seat_top)?;
    body.check_height("height of the hip line", hips_y, HIPS_HEIGHT)?;
    let hips = body.trunk_ring(hips_y)?;

    // Waist, then underbust between waist and bust.
    let mut waist = waist_ring(&body, hips_y, bust_y)?;
    let waist_y = waist.at[0].y;
    body.check_height("height of the waist line", waist_y, WAIST_HEIGHT)?;
    let underbust_y = f64::midpoint(
        underbust_height(&body, apex_vertices[0], waist_y)?,
        underbust_height(&body, apex_vertices[1], waist_y)?,
    );
    body.check_height(
        "height of the underbust line",
        underbust_y,
        UNDERBUST_HEIGHT,
    )?;
    let underbust = body.trunk_ring(underbust_y)?;

    // Side plane: shoulder points, neck side points, shoulder lines.
    let side = side_plane(&body, underarm_vertices, joints)?;
    body.check_height(
        "height of the shoulder points",
        side.shoulder[0].at.y,
        SHOULDER_HEIGHT,
    )?;
    found.pair([L::ShoulderL, L::ShoulderR], &side.shoulder)?;
    found.pair([L::NeckSideL, L::NeckSideR], &side.neck_side)?;
    let [shoulder_line_l, shoulder_line_r] = side.shoulder_line;
    let shoulder_line = SurfacePath {
        points: shoulder_line_l.clone(),
        closed: false,
    };
    check(
        "length of the shoulder line over the stature",
        shoulder_line.length(topo, pos) / body.stature(),
        SHOULDER_LINE_LENGTH,
    )?;
    found.open(R::ShoulderLineL, shoulder_line_l);
    found.open(R::ShoulderLineR, shoulder_line_r);

    // Waist landmarks: on the centre front, on the centre back, on the side lines.
    // A ring that starts on the centre front crosses the plane of symmetry
    // once more, on the centre back.
    let back_of = |ring: &Ring, what: &'static str| -> Result<usize, RecipeError> {
        only((1..ring.len()).filter(|&i| ring.at[i].x == 0.0), what)
    };
    let on_back = |ring: &mut Ring, what: &'static str| -> Result<Landmark, RecipeError> {
        let index = back_of(ring, what)?;
        ring.place(&body, index)
    };
    let waist_front = waist.place(&body, 0)?;
    found.landmark(L::WaistFront, &waist_front);
    let waist_back = back_of(&waist, "the waist line does not cross the centre back once")?;
    found.landmark(L::WaistBack, &waist.place(&body, waist_back)?);

    // Side lines: from the underarm point through the points that balance
    // waist and hips, then straight down.
    let hips_back = back_of(&hips, "the hip line does not cross the centre back once")?;
    let waist_balance = balance_point(&waist, waist_back, SIDE_WAIST_FRONT_EXTRA_MM)?;
    let hips_balance = balance_point(&hips, hips_back, SIDE_HIPS_FRONT_EXTRA_MM)?;
    let side_end = body.ground + SIDE_LINE_END_HEIGHT * body.stature();
    let knot = |y: f64, z: f64| SideKnot { y, z };
    let profile = SideProfile {
        knots: [
            knot(
                underarm_y,
                f64::midpoint(underarm[0].at.z, underarm[1].at.z),
            ),
            knot(waist_y, waist_balance.z),
            knot(hips_y, hips_balance.z),
        ],
    };
    let ([side_l, side_r], side_field) = side_lines(&body, underarm_vertices, &profile, side_end)?;
    found.open(R::SideL, side_l);
    found.open(R::SideR, side_r);

    let lost = RecipeError::Shape("a section has a point inside a face");
    let mut waist_side: [Option<Landmark>; 2] = [None; 2];
    for i in 0..waist.len() {
        let next = (i + 1) % waist.len();
        let a = field_at(topo, &side_field, &waist.points[i]).ok_or(lost.clone())?;
        let b = field_at(topo, &side_field, &waist.points[next]).ok_or(lost.clone())?;
        if (a > 0.0) != (b > 0.0) {
            let landmark = body.landmark_at(crossing_of_segment(&body, &waist, i, (a, b))?);
            let slot = &mut waist_side[usize::from(landmark.at.x < 0.0)];
            if slot.replace(landmark).is_some() {
                return Err(RecipeError::Shape(
                    "the waist line crosses a side line more than once",
                ));
            }
        }
    }
    let [Some(waist_l), Some(waist_r)] = waist_side else {
        return Err(RecipeError::Shape("the waist line misses a side line"));
    };
    found.pair([L::WaistSideL, L::WaistSideR], &[waist_l, waist_r])?;

    // Neck: pit of the throat, neck base, back neck point.
    let chest_z = bust.at[0].z;
    let neck_front_index = neck_front(&midline, crotch_index, bust_y, chest_z)?;
    let neck_front = body.landmark(&midline.points[neck_front_index])?;
    body.check_height(
        "height of the pit of the throat",
        neck_front.at.y,
        NECK_FRONT_HEIGHT,
    )?;
    found.landmark(L::NeckFront, &neck_front);
    let [neck_l, neck_r] = &side.neck_side;
    // Left minus front, cross right minus front: points up.
    let normal = (neck_l.at - neck_front.at).cross(neck_r.at - neck_front.at);
    let mut neck_base = ring_through(
        &body,
        body.plane_rings(neck_front.at, normal)?,
        &neck_front,
        &[neck_l, neck_r],
        "the neck base plane does not cut one ring through the three neck points",
    )?;
    check(
        "length of the neck base over the stature",
        neck_base.length() / body.stature(),
        NECK_BASE_LENGTH,
    )?;
    let neck_back = on_back(
        &mut neck_base,
        "the neck base does not cross the centre back once",
    )?;
    body.check_height(
        "height of the back neck point",
        neck_back.at.y,
        NECK_BACK_HEIGHT,
    )?;
    found.landmark(L::NeckBack, &neck_back);

    // Centre front and centre back, both from the neck down to the crotch.
    found.open(R::CenterFront, midline.arc(neck_front_index, crotch_index));
    let no_back = RecipeError::Shape("the back neck point is not on the centre back");
    let back_index = match neck_back.on_path {
        PathPoint::Vertex(_) => midline.index_of(&neck_back.on_path),
        PathPoint::Edge { edge, .. } => {
            // The centre back runs along the edge the point is on: find the
            // end of that edge on the side of the crotch.
            let ends = topo.edge_vertices(edge).map(PathPoint::Vertex);
            (crotch_index..midline.len() - 1).find(|&i| {
                let pair = [midline.points[i], midline.points[i + 1]];
                pair == ends || pair == [ends[1], ends[0]]
            })
        }
        PathPoint::Face(_) => None,
    }
    .filter(|&i| i > crotch_index)
    .ok_or(no_back)?;
    let mut center_back = midline.arc(crotch_index, back_index);
    if center_back.last() != Some(&neck_back.on_path) {
        center_back.push(neck_back.on_path);
    }
    center_back.reverse();
    found.open(R::CenterBack, center_back);

    // Armholes.
    for (s, key) in Side::BOTH.into_iter().zip([R::ArmholeL, R::ArmholeR]) {
        let ring = armhole(&body, s, &side.shoulder[s.index()], &underarm[s.index()])?;
        check(
            "length of the armhole over the stature",
            ring.length() / body.stature(),
            ARMHOLE_LENGTH,
        )?;
        found.closed(key, ring);
    }

    // Elbows and wrists: the skin closest to the joints.
    let bvh = Bvh::build(topo, pos);
    let nearest = |joint: DVec3| -> Result<Landmark, RecipeError> {
        bvh.closest_point(topo, pos, joint.as_vec3a(), f32::INFINITY, |_| true)
            .map(|hit| body.landmark_at(hit.point))
            .ok_or(RecipeError::Shape("a joint is not a point in space"))
    };
    let [left, right] = &joints.arms;
    found.pair(
        [L::ElbowL, L::ElbowR],
        &[nearest(left.elbow)?, nearest(right.elbow)?],
    )?;
    found.pair(
        [L::WristL, L::WristR],
        &[nearest(left.wrist)?, nearest(right.wrist)?],
    )?;

    // Shoulder width: from the left shoulder point over the back neck point
    // to the right one. Back minus left, cross right minus left: the normal
    // points up and forward.
    let [shoulder_l, shoulder_r] = &side.shoulder;
    let normal = (neck_back.at - shoulder_l.at).cross(shoulder_r.at - shoulder_l.at);
    let across = ring_through(
        &body,
        body.plane_rings(shoulder_l.at, normal)?,
        shoulder_l,
        &[shoulder_r, &neck_back],
        "the plane of the shoulder width does not cut one ring through its three points",
    )?;
    let (to_right, to_back) = (
        across.index_of(&shoulder_r.on_path).unwrap_or(0),
        across.index_of(&neck_back.on_path).unwrap_or(0),
    );
    // With above positive the ring leaves the left shoulder toward the back.
    if to_back >= to_right {
        return Err(RecipeError::Shape(
            "the path of the shoulder width does not pass over the back",
        ));
    }
    let shoulders = SurfacePath {
        points: across.arc(0, to_right),
        closed: false,
    };

    found.closed(R::Bust, bust);
    found.closed(R::Underbust, underbust);
    found.closed(R::Waist, waist);
    found.closed(R::Hips, hips);
    found.closed(R::NeckBase, neck_base);
    found.landmarks.sort_by_key(|l| l.0);
    found.lines.sort_by_key(|l| l.0);

    let mut measures = MeasureDefs::default();
    let mut define = |key: MeasureKey, def: MeasureDef| measures.defs[key.index()] = def;
    define(MeasureKey::Height, MeasureDef::Height);
    define(MeasureKey::Bust, MeasureDef::HullGirth { line: R::Bust });
    define(
        MeasureKey::Underbust,
        MeasureDef::HullGirth { line: R::Underbust },
    );
    define(MeasureKey::Waist, MeasureDef::HullGirth { line: R::Waist });
    define(MeasureKey::Hips, MeasureDef::HullGirth { line: R::Hips });
    define(
        MeasureKey::Shoulders,
        MeasureDef::PathLength { path: shoulders },
    );
    define(
        MeasureKey::ArmLength,
        MeasureDef::Polyline {
            points: vec![L::ShoulderL, L::ElbowL, L::WristL],
        },
    );
    define(
        MeasureKey::Rise,
        MeasureDef::Drop {
            from: R::Waist,
            to: L::Crotch,
        },
    );
    let refs = BodyRefs {
        landmarks: found.landmarks,
        lines: found.lines,
    };
    Ok((refs, measures))
}
