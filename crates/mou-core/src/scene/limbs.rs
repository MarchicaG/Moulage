//! The rings of the arms and of the legs: the elbow, the wrist, the knee and the ankle, where a
//! sleeve or a trouser leg ends.
//!
//! The asset of the body has no line there, so they are found once, when the body is loaded, as
//! plane sections of its neutral shape ([`mou_mesh::body::recipes::section_loops`]) through what
//! it does have. Like the other references they are paths of the topology: the same at every
//! size, evaluated on whatever positions the body has.
//!
//! - **Elbow**: through its landmark, square to the way of the arm there (halfway between that of
//!   the upper arm and that of the forearm).
//! - **Wrist**: square to the forearm, [`WRIST_CLEAR_MM`] up it from the landmark. Beyond the
//!   landmark is the hand ([`FaceZone::HAND`]), which no piece may take: a line traced between its
//!   nodes leaves the ring by a few millimetres and must stay clear of it.
//! - **Knee**: level, through the end of the side line, which is the knee.
//! - **Ankle**: level, [`ANKLE_CLEAR_MM`] over the top of the foot ([`FaceZone::FOOT`]).
//!
//! A plane meets more than one limb: the ring is the loop that passes nearest to the point the
//! plane was put through. A body without the points has no ring, like one without references.

use glam::{DVec3, Vec3A};
use mou_mesh::body::recipes::section_loops;
use mou_mesh::body::zones::FaceZone;
use mou_mesh::body::{BodyAsset, LandmarkKey as L, RefLineKey as R};
use mou_mesh::{FaceId, SurfacePath, Topology};

use crate::refs::RefLineKey;

/// How far up the forearm from the bone of the wrist its ring is, mm.
pub const WRIST_CLEAR_MM: f64 = 10.0;

/// How far over the foot the ring of the ankle is, mm.
pub const ANKLE_CLEAR_MM: f64 = 15.0;

const COUNT: usize = RefLineKey::LIMBS.len();

/// The rings of a body, in the order of [`RefLineKey::LIMBS`]. See the [module docs](self).
pub(crate) struct LimbRings {
    paths: [Option<SurfacePath>; COUNT],
    /// Their points on the working surface, back to back.
    points: Vec<Vec3A>,
    ends: [usize; COUNT],
}

impl LimbRings {
    /// The rings of `asset`, found on its neutral shape. Allocates.
    pub(crate) fn find(asset: &BodyAsset) -> Self {
        let _span = tracing::debug_span!("limb_rings").entered();
        let mut field = Vec::new();
        let paths = RefLineKey::LIMBS.map(|key| {
            let (at, normal) = plane(asset, key)?;
            ring(asset, at, normal, &mut field)
        });
        Self {
            paths,
            points: Vec::new(),
            ends: [0; COUNT],
        }
    }

    /// Puts the points where the body with the vertices `pos` has them. Allocates the first time.
    pub(crate) fn refresh(&mut self, topo: &Topology, pos: &[Vec3A]) {
        self.points.clear();
        for (path, end) in self.paths.iter().zip(&mut self.ends) {
            let points = path.iter().flat_map(|p| &p.points);
            self.points.extend(points.map(|p| p.position(topo, pos)));
            *end = self.points.len();
        }
    }

    pub(crate) fn path(&self, key: RefLineKey) -> Option<&SurfacePath> {
        self.paths[key.limb()?].as_ref()
    }

    /// Empty for a line that is not here.
    pub(crate) fn points(&self, key: RefLineKey) -> &[Vec3A] {
        let Some(i) = key.limb() else {
            return &[];
        };
        let start = i.checked_sub(1).map_or(0, |before| self.ends[before]);
        &self.points[start..self.ends[i]]
    }
}

/// The plane of the ring `key`: a point of it, which the ring passes near, and its normal.
fn plane(asset: &BodyAsset, key: RefLineKey) -> Option<(DVec3, DVec3)> {
    let (topo, pos) = (&asset.topology, &asset.neutral);
    let landmark = |key: L| asset.refs.landmark_position(key, topo, pos);
    let left = key.on_the_left().is_none();
    let of = |pair: [L; 2]| landmark(pair[usize::from(!left)]);
    match key.on_the_left().unwrap_or(key) {
        RefLineKey::ElbowL => {
            let shoulder = of([L::ShoulderL, L::ShoulderR])?;
            let elbow = of([L::ElbowL, L::ElbowR])?;
            let wrist = of([L::WristL, L::WristR])?;
            let way = (elbow - shoulder).normalize() + (wrist - elbow).normalize();
            Some((elbow, way.normalize()))
        }
        RefLineKey::WristL => {
            let elbow = of([L::ElbowL, L::ElbowR])?;
            let wrist = of([L::WristL, L::WristR])?;
            let way = (wrist - elbow).normalize();
            Some((wrist - way * WRIST_CLEAR_MM, way))
        }
        RefLineKey::KneeL => {
            let side = asset.refs.line(if left { R::SideL } else { R::SideR })?;
            let end = side.points.last()?.position(topo, pos);
            Some((end.as_dvec3(), DVec3::Y))
        }
        RefLineKey::AnkleL => {
            let feet = (0..topo.face_count()).map(FaceId);
            let feet = feet.filter(|f| asset.zones[f.index()].intersects(FaceZone::FOOT));
            let top = feet
                .flat_map(|f| topo.face_vertices(f))
                .map(|v| pos[v.index()])
                .filter(|p| (p.x > 0.0) == left)
                .max_by(|a, b| a.y.total_cmp(&b.y))?;
            Some((top.as_dvec3() + DVec3::Y * ANKLE_CLEAR_MM, DVec3::Y))
        }
        _ => None,
    }
}

/// The loop of the section of the neutral body by a plane that passes nearest to `at`; `field` is
/// a buffer.
fn ring(asset: &BodyAsset, at: DVec3, normal: DVec3, field: &mut Vec<f64>) -> Option<SurfacePath> {
    let (topo, pos) = (&asset.topology, &asset.neutral);
    field.clear();
    field.extend(pos.iter().map(|p| (p.as_dvec3() - at).dot(normal)));
    let from = |path: &SurfacePath| {
        let points = path.points.iter();
        points
            .map(|p| p.position(topo, pos).as_dvec3().distance_squared(at))
            .fold(f64::INFINITY, f64::min)
    };
    let loops = section_loops(topo, field).ok()?;
    loops.into_iter().min_by(|a, b| from(a).total_cmp(&from(b)))
}
