//! The tape round an arm or a leg at any height: what an elastic at the end of a sleeve or of a leg
//! is cut for ([`super::elastics`]).
//!
//! A plane section of the skin, level for a leg and square to the arm for a sleeve, and the convex hull
//! of it, as a tape goes. A leg is not measured below its ankle nor an arm below its wrist: what is let
//! down past them hangs over the foot and the hand, and an elastic stays above.

use glam::{DVec2, DVec3, Vec3A};
use mou_math::convex_hull_perimeter;
use mou_mesh::FaceId;
use mou_mesh::body::zones::FaceZone;

use super::body::BodyScene;
use super::limbs::WRIST_CLEAR_MM;
use crate::refs::{LandmarkKey, RefLineKey};

/// Nothing of the limb is further than this from the middle of its section, mm.
const REACH_MM: f64 = 180.0;

/// Buffers of the section.
#[derive(Default)]
pub(crate) struct LimbTape {
    points: Vec<DVec2>,
    hull: Vec<DVec2>,
}

impl LimbTape {
    /// The tape round the arm (`arm`) or the leg that goes through `at`, `drop` mm further down it.
    /// `None` on a body without that limb.
    pub(crate) fn round(
        &mut self,
        body: &BodyScene,
        at: DVec3,
        drop: f64,
        arm: bool,
    ) -> Option<f64> {
        let left = at.x > 0.0;
        let (at, down) = if arm {
            down_the_arm(body, at, drop, left)?
        } else {
            let ankle = body.ref_line(RefLineKey::AnkleL).points.first()?;
            let low = (at.y - drop).max(f64::from(ankle.y));
            (DVec3::new(at.x, low, at.z), DVec3::NEG_Y)
        };
        let across = down.any_orthonormal_pair();
        let (topo, skin) = (body.topology(), body.skin_positions());
        let zones = &body.asset().zones;
        let reach = REACH_MM * REACH_MM;
        self.points.clear();
        for f in (0..topo.face_count()).map(FaceId) {
            if zones[f.index()].intersects(FaceZone::ARM.union(FaceZone::HAND)) != arm {
                continue;
            }
            let of = topo.face_vertices(f).map(|v| from(skin, v.index(), at));
            let low = of.map(|p| p.dot(down));
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                if (low[i] < 0.0) == (low[j] < 0.0) {
                    continue;
                }
                let cut = of[i].lerp(of[j], low[i] / (low[i] - low[j]));
                if cut.length_squared() < reach && (cut.x + at.x > 0.0) == left {
                    self.points
                        .push(DVec2::new(cut.dot(across.0), cut.dot(across.1)));
                }
            }
        }
        let round = convex_hull_perimeter(&self.points, &mut self.hull);
        (round > 0.0).then_some(round)
    }
}

fn from(skin: &[Vec3A], v: usize, at: DVec3) -> DVec3 {
    skin[v].as_dvec3() - at
}

/// `at`, `drop` mm further down the arm but not past the wrist, and the way of the arm there.
fn down_the_arm(body: &BodyScene, at: DVec3, drop: f64, left: bool) -> Option<(DVec3, DVec3)> {
    let of = |l, r| body.landmark(if left { l } else { r }).as_dvec3();
    let shoulder = of(LandmarkKey::ShoulderL, LandmarkKey::ShoulderR);
    let elbow = of(LandmarkKey::ElbowL, LandmarkKey::ElbowR);
    let wrist = of(LandmarkKey::WristL, LandmarkKey::WristR);
    let fore = (wrist - elbow).try_normalize()?;
    let upper = (elbow - shoulder).try_normalize()?;
    let way = if (at + upper * drop - elbow).dot(fore) < 0.0 {
        upper
    } else {
        fore
    };
    let at = at + way * drop;
    let past = (at - wrist).dot(fore) + WRIST_CLEAR_MM;
    Some((at - fore * past.max(0.0), way))
}
