//! Moves the end of a sleeve along the arm (M10, `docs/plans/M10-colletto.md`, "Polsino"): what a
//! cuff takes from the length of the sleeve, so that the finished sleeve ends where it was drawn.
//!
//! A node goes along the skin on the curve of constant angle around the arm, for an arc of the length
//! asked. The arm bends at the elbow, so its axis is two straight lines that meet there, and the
//! angles of the two halves agree on the plane that halves the bend. The angle is read at the vertices
//! and is linear in between, so the curve is the zero of a function that is continuous over the mesh:
//! the walk crosses one face after another and never gets stuck. The curve depends on the body and on
//! the point alone: going up and then down by the same length comes back, and as two nodes keep
//! their angles, none overtakes another.

use glam::{Vec2, Vec3, Vec3A, Vec3Swizzles};
use mou_geodesic::BodySurface;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::{FaceId, HalfEdgeId, SurfacePoint};

use super::body::BodyScene;
use super::curves::{CurveScene, anchor, path_point_anchor};
use crate::lines::{Anchor, CurveId, Lines, NodeId};
use crate::refs::LandmarkKey;

/// A line of the garment is at least this far above the end moved up, mm: a piece shorter than this is
/// not sewn.
const LINE_CLEAR_MM: f32 = 30.0;
/// A node of a seam that reaches the end is at least this far above it, mm; nearer, it is slid up.
const NODE_CLEAR_MM: f32 = 10.0;
/// Half the length of the arm read around a landmark for its middle, mm.
const SLAB_MM: f32 = 15.0;
/// Faces a walk crosses at most: far more than there are along an arm.
const FACES_MAX: usize = 2048;

/// The nodes of the end of a sleeve and then the others of the seams that reach it, and where they are.
pub type Places = Vec<(NodeId, Anchor)>;

/// The nodes of an end before and after a move.
type Way<'a> = (&'a [(NodeId, Anchor)], &'a [(NodeId, Anchor)]);

/// The axis of an arm.
#[derive(Clone, Copy, Debug)]
struct Arm {
    elbow: Vec3A,
    /// Along the forearm and along the upper arm, both towards the shoulder.
    halves: [Vec3A; 2],
    /// The axis of the bend.
    bend: Vec3A,
    /// The normal of the plane that halves the bend, over the cosine of half of it: heights along
    /// either half are measured with it from that plane.
    height: Vec3A,
}

impl Arm {
    /// The arm of the side of `x`; `None` for a body that has none there.
    fn read(body: &BodyScene, surface: &BodySurface<'_>, x: f32) -> Option<Self> {
        let keys = if x > 0.0 {
            [
                LandmarkKey::WristL,
                LandmarkKey::ElbowL,
                LandmarkKey::ShoulderL,
            ]
        } else {
            [
                LandmarkKey::WristR,
                LandmarkKey::ElbowR,
                LandmarkKey::ShoulderR,
            ]
        };
        let [wrist, elbow, shoulder] = keys.map(|key| body.landmark(key));
        // Short of the wrist and of the armhole, where the slabs are whole.
        let slabs = [
            (wrist.lerp(elbow, 0.2), elbow - wrist),
            (elbow, shoulder - wrist),
            (elbow.lerp(shoulder, 0.55), shoulder - elbow),
        ]
        .map(|(at, along)| (at, along.normalize_or_zero()));
        let mut middles = [(Vec3A::ZERO, 0.0_f32); 3];
        for f in (0..surface.topo.face_count()).map(FaceId) {
            if !body.zone(f).intersects(FaceZone::ARM) {
                continue;
            }
            let corners = surface.topo.face_positions(f, surface.pos)?;
            let centre = (corners[0] + corners[1] + corners[2]) / 3.0;
            if centre.x * x <= 0.0 {
                continue;
            }
            for ((at, along), (sum, area)) in slabs.iter().zip(&mut middles) {
                if (centre - *at).dot(*along).abs() < SLAB_MM {
                    let sides = [corners[1] - corners[0], corners[2] - corners[0]];
                    let twice = sides[0].cross(sides[1]).length();
                    *sum += centre * twice;
                    *area += twice;
                }
            }
        }
        if middles.iter().any(|&(_, area)| area <= 0.0) {
            return None;
        }
        let [low, elbow, high] = middles.map(|(sum, area)| sum / area);
        let halves = [
            (elbow - low).try_normalize()?,
            (high - elbow).try_normalize()?,
        ];
        let bend = halves[0].cross(halves[1]);
        let bend = bend
            .try_normalize()
            .unwrap_or_else(|| halves[0].any_orthonormal_vector());
        let middle = (halves[0] + halves[1]).try_normalize()?;
        Some(Self {
            elbow,
            halves,
            bend,
            height: middle / middle.dot(halves[0]),
        })
    }

    /// A point around the arm: across the axis in the first two, up from the elbow in the third, mm.
    fn around(&self, p: Vec3A) -> Vec3 {
        let v = p - self.elbow;
        let up = v.dot(self.height);
        let along = self.halves[usize::from(up >= 0.0)];
        Vec3::new(v.dot(self.bend), v.dot(along.cross(self.bend)), up)
    }

    /// Where the walk of `mm` from `from` ends, towards the shoulder if positive; `None` if the
    /// surface ends before.
    fn walk(&self, surface: &BodySurface<'_>, from: Anchor, mm: f32) -> Option<Anchor> {
        let topo = surface.topo;
        if from.face >= topo.face_count() {
            return None;
        }
        let mut face = FaceId(from.face);
        let mut at = Vec3::new(1.0 - from.u - from.v, from.u, from.v);
        let corners =
            |f: FaceId| Some(topo.face_positions(f, surface.pos)?.map(|p| self.around(p)));
        let mut around = corners(face)?;
        let mut left = mm.abs();
        let mut came: Option<HalfEdgeId> = None;
        // On a vertex or an edge rounding may leave the curve outside the face: a hair inside.
        if across_of(&around, at).is_none_or(|n| exits(&around, n).count() < 2) {
            at = at.lerp(Vec3::splat(1.0 / 3.0), 1e-3);
        }
        let across = across_of(&around, at)?;
        for _ in 0..FACES_MAX {
            let ways =
                exits(&around, across).filter(|&(k, ..)| came != Some(topo.halfedge(face, k)));
            let up = |to: Vec3| mm.signum() * mix(&around, to).z;
            let (k, t, to) = ways.max_by(|a, b| up(a.2).total_cmp(&up(b.2)))?;
            let points = topo.face_positions(face, surface.pos)?;
            let place = |b: Vec3| points[0] * b.x + points[1] * b.y + points[2] * b.z;
            let step = place(at).distance(place(to));
            if left <= step {
                let b = at.lerp(to, left / step.max(f32::MIN_POSITIVE));
                let end = SurfacePoint {
                    face,
                    uv: [b.y, b.z],
                };
                return anchor(end.canonical()).validated().ok();
            }
            left -= step;
            let twin = topo.twin(topo.halfedge(face, k))?;
            came = Some(twin);
            face = topo.face_of(twin);
            around = corners(face)?;
            let start = usize::from(twin.corner());
            at = Vec3::ZERO;
            at[start] = t;
            at[(start + 1) % 3] = 1.0 - t;
        }
        None
    }
}

/// The value at the barycentric coordinates `at` of what is `corners` at the corners.
fn mix(corners: &[Vec3; 3], at: Vec3) -> Vec3 {
    corners[0] * at.x + corners[1] * at.y + corners[2] * at.z
}

/// The direction across the angle of the point `at`; `None` on the axis.
fn across_of(around: &[Vec3; 3], at: Vec3) -> Option<Vec2> {
    Some(mix(around, at).xy().try_normalize()?.perp())
}

/// Where the curve of the angle that `across` is across of leaves the face: the edge, how far along
/// it, and the point. A corner on the curve counts as on one side of it, the same in all its faces.
fn exits(around: &[Vec3; 3], across: Vec2) -> impl Iterator<Item = (u8, f32, Vec3)> {
    let side = around.map(|c| c.xy().dot(across));
    (0..3_u8).filter_map(move |k| {
        let (from, next) = (usize::from(k), (usize::from(k) + 1) % 3);
        let sides = [side[from], side[next]];
        ((sides[0] >= 0.0) != (sides[1] >= 0.0)).then(|| {
            let along = sides[0] / (sides[0] - sides[1]);
            let mut to = Vec3::ZERO;
            to[from] = 1.0 - along;
            to[next] = along;
            (k, along, to)
        })
    })
}

/// What the end is moved among.
#[derive(Clone, Copy)]
pub struct Around<'a> {
    pub body: &'a BodyScene,
    pub lines: &'a Lines,
    pub curves: &'a CurveScene,
    /// The lines the end is made of, and how many of the nodes moved are theirs: the first ones.
    pub end: &'a [CurveId],
    pub nodes: usize,
}

/// The arm read last, and the buffers of the moves.
#[derive(Default)]
pub struct ArmShift {
    /// The revision of the body, the garment and the side the arm is of.
    arm_for: Option<(u32, u32, bool)>,
    arm: Option<Arm>,
    /// The end before and after a move, by increasing angle around the arm: the angle and the height.
    before: Vec<(f32, f32)>,
    after: Vec<(f32, f32)>,
}

impl ArmShift {
    /// Moves the end at `from` by `mm` along the arm, up if positive, into `to`; the other nodes stay.
    /// `false`, with `to` of no use, if a node would leave the arm.
    pub fn shift(
        &mut self,
        around: Around<'_>,
        from: &[(NodeId, Anchor)],
        mm: f64,
        to: &mut Places,
    ) -> bool {
        to.clear();
        let Some(garment) = self.read(around, from) else {
            return false;
        };
        let Some(arm) = self.arm else { return false };
        let surface = around.body.surface_of(garment);
        #[allow(clippy::cast_possible_truncation)] // A height, mm.
        let mm = mm as f32;
        for (i, &(id, at)) in from.iter().enumerate() {
            let at = if i < around.nodes {
                let Some(at) = arm.walk(&surface, at, mm) else {
                    return false;
                };
                if !on_arm(around.body, at) {
                    return false;
                }
                at
            } else {
                at
            };
            to.push((id, at));
        }
        true
    }

    /// [`ArmShift::shift`] up by `mm`, if there is room for the end there: no line of the garment is
    /// in the way, and the seams that reach the end keep some length. Their nodes it would pass are
    /// slid up, evenly between it and the next node. The end may be anywhere at the moment: `from`
    /// says where it starts.
    pub fn raise(
        &mut self,
        around: Around<'_>,
        from: &[(NodeId, Anchor)],
        mm: f64,
        to: &mut Places,
    ) -> bool {
        if !self.shift(around, from, mm, to) {
            return false;
        }
        let (Some(arm), Some((_, garment, _))) = (self.arm, self.arm_for) else {
            return false;
        };
        let room = self.room(around, (from, to), arm, garment);
        let surface = room.surface;
        for curve in around.curves.curves() {
            let Some(line) = around.lines.curve(curve.id()) else {
                continue;
            };
            if around.end.contains(&curve.id()) || curve.garment() != garment {
                continue;
            }
            let ends = &from[..around.nodes];
            if line
                .nodes
                .iter()
                .any(|id| ends.iter().any(|(own, _)| own == id))
            {
                if !room.slide(line.nodes, from, to) {
                    return false;
                }
            } else {
                let points = curve.path().path.points.iter();
                let mut points = points.filter_map(|p| path_point_anchor(surface.topo, p));
                if points.any(|at| room.in_the_way(at, LINE_CLEAR_MM)) {
                    return false;
                }
            }
        }
        // A seam that meets the end elsewhere than with its own ends.
        !(to[around.nodes..].iter()).any(|&(_, at)| room.in_the_way(at, 1.0))
    }

    /// Moves the seed of a piece from where the end passes when it goes from `from` to `to`: up on the
    /// same curve to the first of `clear` mm over the end that `inside` takes. `None` if none does;
    /// the seed itself if it is not in the way.
    pub fn clear_seed(
        &mut self,
        around: Around<'_>,
        (from, to): Way<'_>,
        seed: Anchor,
        clear: [f32; 2],
        inside: impl Fn(Anchor) -> bool,
    ) -> Option<Anchor> {
        let garment = self.read(around, from)?;
        let room = self.room(around, (from, to), self.arm?, garment);
        let of_garment = around.body.garment_at(seed) == garment;
        if !of_garment || !room.in_the_way(seed, 1.0) {
            return Some(seed);
        }
        let p = room.place(seed)?;
        let up = height_at(room.after, angle_of(p)) - p.z;
        let mut places = clear.into_iter();
        places.find_map(|clear| {
            let at = room.arm.walk(&room.surface, seed, up + clear)?;
            inside(at).then_some(at)
        })
    }

    /// What is between the end at `from` and at `to`.
    fn room<'a>(
        &'a mut self,
        around: Around<'a>,
        (from, to): Way<'_>,
        arm: Arm,
        garment: u32,
    ) -> Room<'a> {
        let surface = around.body.surface_of(garment);
        for (list, nodes) in [(&mut self.before, from), (&mut self.after, to)] {
            list.clear();
            let points = nodes.iter().take(around.nodes);
            let points = points.filter_map(|&(_, at)| around.body.surface_point(at));
            list.extend(points.map(|p| {
                let p = arm.around(p.position(surface.topo, surface.pos));
                (angle_of(p), p.z)
            }));
            list.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        }
        Room {
            around,
            surface,
            arm,
            before: &self.before,
            after: &self.after,
        }
    }

    /// Reads the arm the end at `from` is on, unless it is the last one read. The garment of the end.
    fn read(&mut self, around: Around<'_>, from: &[(NodeId, Anchor)]) -> Option<u32> {
        let body = around.body;
        let &(id, at) = from.first()?;
        let garment = body.garment_of_node(id, at);
        let surface = body.surface_of(garment);
        let x = body
            .surface_point(at)?
            .position(surface.topo, surface.pos)
            .x;
        let key = (body.revision(), garment, x > 0.0);
        if self.arm_for != Some(key) {
            self.arm = Arm::read(body, &surface, x);
            self.arm_for = Some(key);
        }
        Some(garment)
    }
}

/// What the end finds between where it was and where it goes.
struct Room<'a> {
    around: Around<'a>,
    surface: BodySurface<'a>,
    arm: Arm,
    /// The end before and after, as in [`ArmShift`].
    before: &'a [(f32, f32)],
    after: &'a [(f32, f32)],
}

impl Room<'_> {
    fn place(&self, at: Anchor) -> Option<Vec3> {
        let point = self.around.body.surface_point(at)?;
        let at = point.position(self.surface.topo, self.surface.pos);
        Some(self.arm.around(at))
    }

    /// Whether `at` is where the end passes or less than `clear` above where it stops. Off the arm
    /// nothing is: the lines of the trunk pass beside it.
    fn in_the_way(&self, at: Anchor, clear: f32) -> bool {
        on_arm(self.around.body, at)
            && self.place(at).is_some_and(|p| {
                let angle = angle_of(p);
                p.z > height_at(self.before, angle) && p.z < height_at(self.after, angle) + clear
            })
    }

    /// Slides in `to` the nodes of the seam `line` that the end would pass, from either of its ends.
    /// `false` if too little of the seam is left.
    fn slide(&self, line: &[NodeId], from: &[(NodeId, Anchor)], to: &mut Places) -> bool {
        let last = line.len() - 1;
        for backwards in [false, true] {
            let index = |i: usize| {
                let id = line[if backwards { last - i } else { i }];
                from.iter().position(|&(own, _)| own == id)
            };
            if index(0).is_none_or(|i| i >= self.around.nodes) {
                continue;
            }
            let at = |i: usize| Some(from[index(i)?].1);
            let passed = |&i: &usize| at(i).is_some_and(|at| self.in_the_way(at, NODE_CLEAR_MM));
            let count = (1..=last).take_while(passed).count();
            // The first node that stays.
            let next = (count < last).then(|| at(count + 1)).flatten();
            let Some((next, top)) = next.and_then(|at| Some((at, self.place(at)?))) else {
                return false;
            };
            // The other end of the seam is above, unless it is on the trunk, beside the arm.
            let far = count + 1 == last && (count > 0 || on_arm(self.around.body, next));
            let clear = if far { LINE_CLEAR_MM } else { 0.0 };
            if (far || count > 0) && top.z < height_at(self.after, angle_of(top)) + clear {
                return false;
            }
            // Near a node that stays, as one slid up before stays, the other end is looked at too.
            if !far && top.z < height_at(self.after, angle_of(top)) + LINE_CLEAR_MM {
                let end = at(last).and_then(|at| self.place(at));
                let clear = |p: Vec3| p.z >= height_at(self.after, angle_of(p)) + LINE_CLEAR_MM;
                if !end.is_some_and(clear) {
                    return false;
                }
            }
            for i in 1..=count {
                let Some(own) = index(i) else { return false };
                let (id, at) = from[own];
                let shared = self.around.lines.curves_using(id).count() > 1;
                let Some(p) = self.place(at).filter(|_| !shared) else {
                    return false;
                };
                let end = height_at(self.after, angle_of(p));
                #[allow(clippy::cast_precision_loss)] // A few nodes.
                let part = i as f32 / (count + 1) as f32;
                let up = end + (top.z - end) * part - p.z;
                let Some(at) = self.arm.walk(&self.surface, at, up) else {
                    return false;
                };
                to[own].1 = at;
            }
        }
        true
    }
}

fn on_arm(body: &BodyScene, at: Anchor) -> bool {
    at.face < body.topology().face_count() && body.zone(FaceId(at.face)).intersects(FaceZone::ARM)
}

fn angle_of(around: Vec3) -> f32 {
    around.y.atan2(around.x)
}

/// The height of the end, `list` by increasing angle, at `angle`.
fn height_at(list: &[(f32, f32)], angle: f32) -> f32 {
    let (Some(&start), Some(&end)) = (list.first(), list.last()) else {
        return 0.0;
    };
    let turn = std::f32::consts::TAU;
    let next = list.partition_point(|&(at, _)| at < angle);
    let before = next
        .checked_sub(1)
        .map_or((end.0 - turn, end.1), |i| list[i]);
    let after = (list.get(next).copied()).unwrap_or((start.0 + turn, start.1));
    let t = (angle - before.0) / (after.0 - before.0).max(f32::MIN_POSITIVE);
    before.1 + (after.1 - before.1) * t.clamp(0.0, 1.0)
}
