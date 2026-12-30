//! Body zones per face: head, hands, feet and arms (D33).
//!
//! The asset stores one [`FaceZone`] per face ([`BodyAsset::zones`]). The
//! zones say which parts of the body cannot be clothed by a pattern piece:
//! - a piece is a region of the body bounded by drawn lines; "all the rest of
//!   the body" is a region too, and it is recognised because it holds the
//!   head, a hand or a foot;
//! - ears, fingers and toes are where a geodesic turns by almost 180°: they
//!   must stay out of the flattening.
//!
//! Lines may still be drawn anywhere. The zones are fixed on the topology,
//! like the references: they are found once, on the neutral body, and hold
//! for every size.
//!
//! # The recipes
//!
//! Every zone is a **fill**: start from a face that is certainly in the zone
//! and spread from face to face across the edges, without entering the faces
//! that the limit of the zone passes through. Those faces, which are partly
//! on either side, never belong to the zone: they stay with the part of the
//! body that can be clothed. So a line drawn exactly on a limit (a neckline
//! on the neck base, a cuff on the wrist) bounds a piece that touches no
//! forbidden face.
//!
//! A limit is either a ring stored in the asset or a plane:
//! - a **ring** stops the fill at every face it touches: the two faces of an
//!   edge it crosses, the whole fan of a vertex it passes through;
//! - a **plane** stops the fill at every face that is not strictly beyond
//!   it, that is with a vertex on the plane (within
//!   [`PLANE_SNAP_MM`](super::recipes::PLANE_SNAP_MM)) or on the near side.
//!   These are the faces touched by the section of the plane, as
//!   [`section_loops`](super::recipes::section_loops) defines it, plus all
//!   the near side, which the fill could not reach anyway.
//!
//! Frame of decision D15: Y up, +Z in front, +X the body's left.
//!
//! **Head.** From the top of the head down to the `NeckBase` ring.
//!
//! **Hand.** From a fingertip, the most lateral vertex of its side (the arms
//! hang away from the trunk), back to the wrist plane: the plane through the
//! wrist landmark, square to the line from the elbow landmark to the wrist
//! landmark. The right plane is the mirror image of the left one, so the two
//! hands are mirror images whatever the rounding of the landmarks.
//!
//! **Foot.** From the lowest vertex of each side up to the level plane at
//! the height of the ankle joint on the neutral body. The limit is low on
//! purpose, at the ankle bones and not at the narrowest part of the leg
//! 40 mm above: the hem of a pair of trousers drawn at the ankle must not
//! touch the foot.
//!
//! **Arm.** From the elbow landmark to the armhole ring on one side and to
//! the hand on the other; the faces on the wrist plane are arm.
//!
//! At the underarm point the armhole plane goes on into the trunk (see
//! [`recipes`](super::recipes)): the ring is what keeps the arm apart from
//! the flank, and it passes through the underarm vertex, whose whole fan
//! stops the fill.
//!
//! **Check.** A fill that finds a hole in its limit floods the neighbouring
//! part of the body. So at the end no face touched by a reference line may
//! be in a zone, and every seed must have been free when its fill started:
//! otherwise the body is refused with a [`RecipeError`].
//!
//! [`BodyAsset::zones`]: super::asset::BodyAsset::zones

use glam::{DVec3, Vec3A};

use super::recipes::{PLANE_SNAP_MM, RecipeError};
use super::refs::{BodyRefs, LandmarkKey, RefLineKey};
use crate::ids::{FaceId, VertexId};
use crate::path::{PathPoint, SurfacePath};
use crate::topology::Topology;

/// The zones of the body a face, or a set of faces, belongs to: a set of
/// flags, one byte.
///
/// A face of an asset is in one zone or in none ([`FaceZone::NONE`]: trunk
/// and legs). The zones of a region are the union of those of its faces
/// ([`FaceZone::union`], [`FaceZone::of_faces`]); [`FaceZone::is_wearable`]
/// then says whether the region can be a pattern piece.
///
/// The bits are part of the file format: they never change meaning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FaceZone(u8);

impl FaceZone {
    /// No zone: trunk and legs.
    pub const NONE: Self = Self(0);
    /// Above the neck base.
    pub const HEAD: Self = Self(1);
    /// Beyond the wrist.
    pub const HAND: Self = Self(1 << 1);
    /// Below the ankle.
    pub const FOOT: Self = Self(1 << 2);
    /// From the armhole to the wrist. Wearable.
    pub const ARM: Self = Self(1 << 3);

    /// The zones that cannot be part of a pattern piece.
    pub const NOT_WEARABLE: Self = Self(Self::HEAD.0 | Self::HAND.0 | Self::FOOT.0);
    /// Every zone.
    pub const ALL: Self = Self(Self::NOT_WEARABLE.0 | Self::ARM.0);

    /// The flags as stored in the file.
    #[inline]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// The set with these flags; `None` if a bit is not a zone.
    #[inline]
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits & !Self::ALL.0 == 0 {
            Some(Self(bits))
        } else {
            None
        }
    }

    /// True for a set with neither head nor hand nor foot: trunk, legs and
    /// arms.
    #[inline]
    pub const fn is_wearable(self) -> bool {
        self.0 & Self::NOT_WEARABLE.0 == 0
    }

    /// True if the two sets have a zone in common.
    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// The zones of either set.
    #[inline]
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// True for what a single face may hold: one zone or none.
    #[inline]
    pub const fn is_single(self) -> bool {
        self.0.count_ones() <= 1 && self.0 & !Self::ALL.0 == 0
    }

    /// The union of the zones of `faces`, with `zones` holding one entry per
    /// face of the body. A face out of range counts as [`FaceZone::NONE`].
    pub fn of_faces(zones: &[Self], faces: impl IntoIterator<Item = FaceId>) -> Self {
        faces.into_iter().fold(Self::NONE, |all, face| {
            all.union(zones.get(face.index()).copied().unwrap_or(Self::NONE))
        })
    }
}

/// Marks in `touched` the faces `ring` passes through: both faces of an edge
/// it crosses, every face round a vertex it passes through.
fn touch(topo: &Topology, ring: &SurfacePath, touched: &mut [bool]) {
    for point in &ring.points {
        match *point {
            PathPoint::Vertex(v) => {
                for h in topo.outgoing(v) {
                    touched[h.face().index()] = true;
                }
            }
            PathPoint::Edge { edge, .. } => {
                let h = edge.halfedge();
                touched[h.face().index()] = true;
                if let Some(twin) = topo.twin(h) {
                    touched[twin.face().index()] = true;
                }
            }
            PathPoint::Face(p) => touched[p.face.index()] = true,
        }
    }
}

/// Gives `zone` to `seed` and to every face reached from it across edges
/// through faces that are in no zone yet and for which `open` is true.
///
/// # Errors
/// If the seed itself is closed or already in a zone: the limit of the zone
/// is not where the recipe expects it.
fn fill(
    topo: &Topology,
    zones: &mut [FaceZone],
    stack: &mut Vec<FaceId>,
    seed: FaceId,
    zone: FaceZone,
    open: impl Fn(FaceId) -> bool,
) -> Result<(), RecipeError> {
    if zones[seed.index()] != FaceZone::NONE || !open(seed) {
        return Err(RecipeError::Shape(
            "the starting face of a body zone is outside its limit",
        ));
    }
    zones[seed.index()] = zone;
    stack.clear();
    stack.push(seed);
    while let Some(face) = stack.pop() {
        for corner in 0..3 {
            let Some(twin) = topo.twin(topo.halfedge(face, corner)) else {
                continue;
            };
            let next = twin.face();
            if zones[next.index()] == FaceZone::NONE && open(next) {
                zones[next.index()] = zone;
                stack.push(next);
            }
        }
    }
    Ok(())
}

/// A face round `v`.
fn face_at(topo: &Topology, v: VertexId) -> FaceId {
    topo.vertex_halfedge(v).face()
}

/// `p` mirrored through the plane of symmetry when `sign` is negative.
fn on_side(p: DVec3, sign: f64) -> DVec3 {
    DVec3::new(p.x * sign, p.y, p.z)
}

/// The vertex of the side `sign` of the body (+1 the left, where `x` is
/// positive) with the largest `key`; of two with the same, the first.
fn extreme(
    points: &[DVec3],
    sign: f64,
    key: impl Fn(DVec3) -> f64,
) -> Result<VertexId, RecipeError> {
    let mut best: Option<(VertexId, f64)> = None;
    for (v, &p) in (0..).map(VertexId).zip(points) {
        if p.x * sign > 0.0 && best.is_none_or(|(_, most)| key(p) > most) {
            best = Some((v, key(p)));
        }
    }
    best.map(|(v, _)| v)
        .ok_or(RecipeError::Shape("the body has no vertices on one side"))
}

/// Finds the zone of every face of the body with topology `topo`, neutral
/// positions `pos` and references `refs`, by the recipes of the
/// [module docs](self). `ankle_height_mm` is the height of the ankle joints
/// in the frame of the body (for the female body, the centre of the joint
/// cube `joint-l-ankle` of `base.obj`, CC0 data).
///
/// Deterministic: the result depends only on the arguments. Meant to run
/// once, when an asset is built. Every face gets one zone or none.
///
/// # Errors
/// [`RecipeError::NotABody`] if the positions do not fit the topology, are
/// not finite, or `ankle_height_mm` is not finite;
/// [`RecipeError::Shape`] if a reference is missing or a zone is not closed
/// by its limit.
pub fn body_zones(
    topo: &Topology,
    pos: &[Vec3A],
    refs: &BodyRefs,
    ankle_height_mm: f64,
) -> Result<Vec<FaceZone>, RecipeError> {
    use LandmarkKey as L;
    use RefLineKey as R;

    let fits = u32::try_from(pos.len()) == Ok(topo.vertex_count());
    if !fits || pos.is_empty() || !ankle_height_mm.is_finite() {
        return Err(RecipeError::NotABody);
    }
    if pos.iter().any(|p| !p.is_finite()) {
        return Err(RecipeError::NotABody);
    }
    let missing = RecipeError::Shape("the body zones need every landmark and reference line");
    if !refs.is_complete() {
        return Err(missing);
    }
    let landmark = |key: L| {
        let point = refs.landmark(key).ok_or(missing.clone())?;
        let at = refs
            .landmark_position(key, topo, pos)
            .ok_or(missing.clone())?;
        Ok::<_, RecipeError>((point.face, at))
    };
    let line = |key: R| refs.line(key).ok_or(missing.clone());
    let points: Vec<DVec3> = pos.iter().map(|p| p.as_dvec3()).collect();
    // The face is strictly beyond the plane `distance = 0`.
    let beyond = |face: FaceId, distance: &dyn Fn(DVec3) -> f64| {
        topo.face_vertices(face)
            .iter()
            .all(|v| distance(points[v.index()]) > PLANE_SNAP_MM)
    };

    let faces = topo.face_count() as usize;
    let mut zones = vec![FaceZone::NONE; faces];
    let mut stack = Vec::new();
    let mut touched = vec![false; faces];

    // Head.
    touch(topo, line(R::NeckBase)?, &mut touched);
    let (top_face, _) = landmark(L::TopOfHead)?;
    fill(
        topo,
        &mut zones,
        &mut stack,
        top_face,
        FaceZone::HEAD,
        |f| !touched[f.index()],
    )?;

    // Hands: both from the landmarks of the left arm, mirrored for the right.
    let (_, wrist) = landmark(L::WristL)?;
    let (_, elbow) = landmark(L::ElbowL)?;
    let forearm = (wrist - elbow).try_normalize().ok_or(RecipeError::Shape(
        "elbow and wrist landmarks are the same point",
    ))?;
    for sign in [1.0, -1.0] {
        let (origin, normal) = (on_side(wrist, sign), on_side(forearm, sign));
        let past_wrist = |p: DVec3| normal.dot(p - origin);
        let tip = extreme(&points, sign, |p| p.x * sign)?;
        fill(
            topo,
            &mut zones,
            &mut stack,
            face_at(topo, tip),
            FaceZone::HAND,
            |f| beyond(f, &past_wrist),
        )?;
    }

    // Feet.
    let below_ankle = |p: DVec3| ankle_height_mm - p.y;
    for sign in [1.0, -1.0] {
        let sole = extreme(&points, sign, |p| -p.y)?;
        fill(
            topo,
            &mut zones,
            &mut stack,
            face_at(topo, sole),
            FaceZone::FOOT,
            |f| beyond(f, &below_ankle),
        )?;
    }

    // Arms: stopped by the armhole ring and by the hand, which is in a zone.
    for (ring, elbow) in [(R::ArmholeL, L::ElbowL), (R::ArmholeR, L::ElbowR)] {
        touched.fill(false);
        touch(topo, line(ring)?, &mut touched);
        let (elbow_face, _) = landmark(elbow)?;
        fill(
            topo,
            &mut zones,
            &mut stack,
            elbow_face,
            FaceZone::ARM,
            |f| !touched[f.index()],
        )?;
    }

    // A zone that leaked through its limit has flooded part of the trunk.
    touched.fill(false);
    for (_, path) in &refs.lines {
        touch(topo, path, &mut touched);
    }
    let (crotch_face, _) = landmark(L::Crotch)?;
    touched[crotch_face.index()] = true;
    if (zones.iter().zip(&touched)).any(|(zone, on_line)| *on_line && *zone != FaceZone::NONE) {
        return Err(RecipeError::Shape(
            "a body zone is not closed by its limit: it reaches a reference line",
        ));
    }
    Ok(zones)
}
