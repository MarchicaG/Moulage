//! The girths of the body a garment has to get past to be put on (M8-T01):
//! head, hand, foot, bust, shoulders and hips. An opening is wide enough if
//! it is longer than what goes through it.
//!
//! Every girth is that of a taut tape: the perimeter of the convex hull of a
//! plane section of the skin (decision D18), with exact turns
//! ([`mou_math::convex_hull_perimeter`]). They differ in the plane:
//!
//! - **Foot.** From the heel over the instep. The plane passes through the
//!   back of the heel and rises forwards; of the angles between
//!   [`FOOT_TILT_DEG`], the one with the shortest tape: a hem finds it by
//!   itself, as the foot is pointed.
//! - **Hand.** Square to the forearm, [`KNUCKLES_MM`] past the wrist: over the
//!   knuckles, past the root of the thumb, which is folded in.
//! - **Head.** The widest level section. It is over the brow, the top of the
//!   ears and the back of the head. Bowing the head does not help: at any tilt
//!   from 0 to 28 degrees the widest section is 514 to 522 mm (size 42).
//! - **Bust, hips.** Level, on the reference lines: the same numbers as the
//!   measurements of the body.
//! - **Shoulders.** The widest level section between armpit and shoulder point
//!   **without the arms**, which stand off this body. Real shoulders are wider:
//!   see below.
//!
//! # A real woman beside the body
//!
//! The body has small feet and a bald, small head, neither of which follows
//! the size. So the first three have a value for an adult woman beside them
//! ([`Girth::adult_mm`]), the **mean** of the 1986 women of: C. C. Gordon et
//! al., *2012 Anthropometric Survey of U.S. Army Personnel: Methods and
//! Summary Statistics* (ANSUR II), Technical Report NATICK/TR-15/007, U.S.
//! Army Natick Soldier RD&E Center, December 2014. In mm:
//!
//! | Measure of the survey | 5th | mean | 95th | how it is taken |
//! | --- | --- | --- | --- | --- |
//! | (46) head circumference | 532 | 561 | 597 | above ears and brow |
//! | (43) hand circumference | 173 | 187 | 202 | over the knuckles, no thumb |
//! | (48) heel-ankle circumference | 287 | 310 | 337 | heel to front of ankle |
//!
//! Its limits: soldiers, not the public; braids are in the girth of the head
//! where worn; the thumb is not in that of the hand. The bust and the hips need
//! none: the size says them.
//!
//! The **shoulders** do follow the size, so theirs is a line on the bust
//! ([`adult_shoulders_mm`]): measure (76), shoulder circumference, over the
//! hanging arms, against (22), chest circumference, by least squares on the
//! public file of the same 1986 women. The means are 1028 and 947 mm, one woman
//! is 37 mm off the line (standard deviation). Arms put in one at a time take
//! less and raised arms another shape: a garment a little narrower may go.

use glam::{DVec2, DVec3, Vec3A};
use mou_math::convex_hull_perimeter;

use super::asset::BodyAsset;
use super::refs::{LandmarkKey, RefLineKey};
use super::zones::FaceZone;
use crate::ids::{FaceId, HalfEdgeId};

/// Mean head circumference of adult women, mm (ANSUR II, measure 46).
pub const ADULT_HEAD_MM: f64 = 561.0;
/// Mean hand circumference of adult women, mm (ANSUR II, measure 43).
pub const ADULT_HAND_MM: f64 = 187.0;
/// Mean heel-ankle circumference of adult women, mm (ANSUR II, measure 48).
pub const ADULT_FOOT_MM: f64 = 310.0;

/// Mean shoulder circumference over the hanging arms of adult women with this
/// bust, mm: a line on the women of ANSUR II (see the [module docs](self)).
pub fn adult_shoulders_mm(bust_mm: f64) -> f64 {
    0.4616 * bust_mm + 591.1
}

/// How far one woman is from [`adult_shoulders_mm`], standard deviation, mm.
pub const ADULT_SHOULDERS_SD_MM: f64 = 37.0;

/// The plane of the foot rises forwards from the heel by one of these angles,
/// a degree apart.
pub const FOOT_TILT_DEG: std::ops::Range<u8> = 30..60;
/// The heel is the rearmost point of the foot under this height, mm.
const HEEL_HEIGHT_MM: f32 = 30.0;
/// The section of the foot is within this distance of the heel, mm: the other
/// foot and the leg above the ankle are not.
const FOOT_REACH_MM: f32 = 180.0;

/// The knuckles are this far past the wrist along the forearm, mm.
pub const KNUCKLES_MM: f64 = 100.0;
/// The section of the hand is within this distance of its middle, mm.
const HAND_REACH_MM: f32 = 90.0;

/// Distance between the sections of the head and of the shoulders, mm.
const LEVEL_MM: f64 = 5.0;

/// A girth something of the garment has to pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Girth {
    /// On the skin of this body, mm; NaN if the body has not what it is
    /// measured on, or has a position there that is not finite.
    pub body_mm: f64,
    /// Of an adult woman, mm, where the body is not to be trusted and there is
    /// a source for it (see the [module docs](self)).
    pub adult_mm: Option<f64>,
}

impl Girth {
    /// What has to go through: the larger of the two. NaN if the body has none,
    /// whatever the other says.
    pub fn needed_mm(self) -> f64 {
        match self.adult_mm {
            Some(adult) if adult > self.body_mm => adult,
            _ => self.body_mm,
        }
    }
}

/// The girths of a body, for the opening of a garment. See the
/// [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PassageGirths {
    pub head: Girth,
    pub hand: Girth,
    pub foot: Girth,
    pub bust: Girth,
    pub shoulders: Girth,
    pub hips: Girth,
}

/// The working memory of [`passage_girths`].
#[derive(Debug, Clone, Default)]
pub struct PassageWorkspace {
    /// The edges of the part being measured.
    edges: Vec<[DVec3; 2]>,
    /// Where they cross the planes: which plane, and where on it.
    crossings: Vec<(u32, DVec2)>,
    points: Vec<DVec2>,
    hull: Vec<DVec2>,
}

/// Parallel planes: the first through `at`, the others [`LEVEL_MM`] apart
/// along the normal `u × v`.
#[derive(Debug, Clone, Copy)]
struct Planes {
    at: DVec3,
    /// Two orthogonal unit vectors in the planes.
    u: DVec3,
    v: DVec3,
    count: u32,
}

/// The girths of the body `asset` with the skin `skin`, one position per
/// vertex. A pure function of the two; does not allocate once `ws` has been
/// used with the body.
pub fn passage_girths(
    asset: &BodyAsset,
    skin: &[Vec3A],
    ws: &mut PassageWorkspace,
) -> PassageGirths {
    let _span = tracing::trace_span!("passage_girths").entered();
    let whole = skin.len() == asset.neutral.len();
    let mut on = |measure: fn(&BodyAsset, &[Vec3A], &mut PassageWorkspace) -> Option<f64>| {
        whole
            .then(|| measure(asset, skin, ws))
            .flatten()
            .unwrap_or(f64::NAN)
    };
    let girth = |body_mm, adult_mm| Girth { body_mm, adult_mm };
    let bust = on(|a, s, ws| ring(a, s, RefLineKey::Bust, ws));
    PassageGirths {
        head: girth(on(head), Some(ADULT_HEAD_MM)),
        hand: girth(on(hand), Some(ADULT_HAND_MM)),
        foot: girth(on(foot), Some(ADULT_FOOT_MM)),
        bust: girth(bust, None),
        shoulders: girth(on(shoulders), Some(adult_shoulders_mm(bust))),
        hips: girth(on(|a, s, ws| ring(a, s, RefLineKey::Hips, ws)), None),
    }
}

/// How big the body is round at every height of the trunk: the level tapes over
/// the skin without the arms, [`LEVEL_MM`] apart, from the crotch to the lower
/// armpit. Below the crotch the legs come together and a garment asks for less.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TrunkGirths {
    /// Height of the first tape, mm.
    low: f64,
    /// The tapes, upwards, mm.
    tapes: Vec<f64>,
}

impl TrunkGirths {
    /// Measures the body `asset` with the skin `skin`; empty if it has no trunk
    /// or a position is not finite. Does not allocate once `self` and `ws` have
    /// been used with the body.
    pub fn measure(&mut self, asset: &BodyAsset, skin: &[Vec3A], ws: &mut PassageWorkspace) {
        let _span = tracing::trace_span!("trunk_girths").entered();
        self.tapes.clear();
        if skin.len() != asset.neutral.len() {
            return;
        }
        let height = |key| {
            let point = asset.refs.landmark_position(key, &asset.topology, skin);
            point.map_or(f64::NAN, |p| p.y)
        };
        let low = height(LandmarkKey::Crotch);
        let high = height(LandmarkKey::UnderarmL).min(height(LandmarkKey::UnderarmR));
        if !(low.is_finite() && high > low) {
            return;
        }
        self.low = low;
        gather(asset, skin, ws, |zone, _| zone == FaceZone::NONE);
        // `z × x = y`: the levels go up.
        let base = DVec3::new(0.0, low, 0.0);
        let planes = Planes::over(base, DVec3::Z, DVec3::X, high - low);
        let tapes = &mut self.tapes;
        // A level that cuts nothing would leave the tapes above it out of place.
        let whole = sections(ws, &planes, |level, tape| {
            if tapes.len() == level as usize {
                tapes.push(tape);
            }
        });
        if whole.is_none() || tapes.len() != planes.count as usize {
            tapes.clear();
        }
    }

    /// The tape at height `y`, mm: evenly between two of those measured. `None`
    /// off the trunk.
    pub fn at(&self, y: f64) -> Option<f64> {
        let level = (y - self.low) / LEVEL_MM;
        if level.is_nan() || level < 0.0 {
            return None;
        }
        // At least 0; past the tapes there is nothing.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let k = level as usize;
        let (a, b) = (*self.tapes.get(k)?, *self.tapes.get(k + 1)?);
        Some(a + (b - a) * level.fract())
    }

    /// The tapes measured under height `y`, the highest first, each with its
    /// height, mm; none if `y` is off the trunk.
    pub fn below(&self, y: f64) -> impl Iterator<Item = (f64, f64)> + '_ {
        // `at` says that it is between 0 and the number of the tapes.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = match self.at(y) {
            Some(_) => ((y - self.low) / LEVEL_MM).ceil() as u32,
            None => 0,
        };
        let height = |k: u32| self.low + f64::from(k) * LEVEL_MM;
        (0..count)
            .rev()
            .filter_map(move |k| Some((height(k), *self.tapes.get(k as usize)?)))
    }
}

fn head(asset: &BodyAsset, skin: &[Vec3A], ws: &mut PassageWorkspace) -> Option<f64> {
    let top = asset
        .refs
        .landmark_position(LandmarkKey::TopOfHead, &asset.topology, skin)?;
    gather(asset, skin, ws, |zone, _| zone == FaceZone::HEAD);
    let low = ws.edges.iter().map(|[p, _]| p.y).fold(top.y, f64::min);
    // `x × z = −y`: the levels go down.
    widest(ws, &Planes::over(top, DVec3::X, DVec3::Z, top.y - low))
}

fn hand(asset: &BodyAsset, skin: &[Vec3A], ws: &mut PassageWorkspace) -> Option<f64> {
    let at = |key| asset.refs.landmark_position(key, &asset.topology, skin);
    let (elbow, wrist) = (at(LandmarkKey::ElbowL)?, at(LandmarkKey::WristL)?);
    let along = (wrist - elbow).try_normalize()?;
    let u = along.cross(DVec3::Y).try_normalize()?;
    let middle = wrist + along * KNUCKLES_MM;
    near(asset, skin, ws, middle.as_vec3a(), HAND_REACH_MM);
    widest(ws, &Planes::one(middle, u, along.cross(u)))
}

fn foot(asset: &BodyAsset, skin: &[Vec3A], ws: &mut PassageWorkspace) -> Option<f64> {
    let heel = skin
        .iter()
        .copied()
        .filter(|p| p.x > 0.0 && p.y < HEEL_HEIGHT_MM)
        .min_by(|a, b| a.z.total_cmp(&b.z))?;
    near(asset, skin, ws, heel, FOOT_REACH_MM);
    FOOT_TILT_DEG
        .map(|deg| {
            let forward = DVec2::from_angle(f64::from(deg).to_radians());
            let v = DVec3::new(0.0, forward.y, forward.x);
            widest(ws, &Planes::one(heel.as_dvec3(), DVec3::X, v))
        })
        .reduce(least)?
}

fn shoulders(asset: &BodyAsset, skin: &[Vec3A], ws: &mut PassageWorkspace) -> Option<f64> {
    let at = |key| asset.refs.landmark_position(key, &asset.topology, skin);
    let (armpit, tip) = (at(LandmarkKey::UnderarmL)?, at(LandmarkKey::ShoulderL)?);
    gather(asset, skin, ws, |zone, _| zone == FaceZone::NONE);
    // `z × x = y`: the levels go up.
    let planes = Planes::over(armpit, DVec3::Z, DVec3::X, tip.y - armpit.y);
    widest(ws, &planes)
}

/// The tape round the reference line `key`, held level.
fn ring(
    asset: &BodyAsset,
    skin: &[Vec3A],
    key: RefLineKey,
    ws: &mut PassageWorkspace,
) -> Option<f64> {
    let line = asset.refs.line(key)?;
    ws.points.clear();
    ws.points.extend(line.points.iter().map(|p| {
        let p = p.position_f64(&asset.topology, skin);
        DVec2::new(p.x, p.z)
    }));
    (ws.points.iter().all(|p| p.is_finite()))
        .then(|| convex_hull_perimeter(&ws.points, &mut ws.hull))
}

/// The smaller of two girths, none if one is missing.
fn least(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    Some(a?.min(b?))
}

/// Puts in `ws`, once each, the edges of which `keep` accepts the ends and the
/// zone of a face beside them.
fn gather(
    asset: &BodyAsset,
    skin: &[Vec3A],
    ws: &mut PassageWorkspace,
    keep: impl Fn(FaceZone, [Vec3A; 2]) -> bool,
) {
    let topo = &asset.topology;
    ws.edges.clear();
    for (face, &zone) in (0..topo.face_count()).map(FaceId).zip(&asset.zones) {
        let corners = topo.face_vertices(face).map(|v| skin[v.index()]);
        for (k, corner) in (0..).zip(0..3) {
            let edge = [corners[corner], corners[(corner + 1) % 3]];
            if !keep(zone, edge) {
                continue;
            }
            // The face across the edge has given it already.
            let across = topo.twin(topo.halfedge(face, k)).map(HalfEdgeId::face);
            if across.is_some_and(|f| f < face && keep(asset.zones[f.index()], edge)) {
                continue;
            }
            ws.edges.push(edge.map(Vec3A::as_dvec3));
        }
    }
}

/// [`gather`] of the edges of the left half with an end within `reach` of `at`.
fn near(asset: &BodyAsset, skin: &[Vec3A], ws: &mut PassageWorkspace, at: Vec3A, reach: f32) {
    let reach2 = reach * reach;
    gather(asset, skin, ws, |_, edge| {
        edge.iter()
            .any(|p| p.x > 0.0 && p.distance_squared(at) < reach2)
    });
}

impl Planes {
    fn one(at: DVec3, u: DVec3, v: DVec3) -> Self {
        Self { at, u, v, count: 1 }
    }

    /// The planes over a length of `reach` mm.
    fn over(at: DVec3, u: DVec3, v: DVec3, reach: f64) -> Self {
        // The body is under 3 m: a few hundred. A reach that is negative or not
        // a number gives one plane.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let more = (reach / LEVEL_MM).clamp(0.0, 1000.0) as u32;
        Self {
            count: 1 + more,
            ..Self::one(at, u, v)
        }
    }
}

/// The longest of the tapes round the sections of the edges in `ws` by
/// `planes`. `None` if nothing is cut or an edge is not finite.
///
/// A vertex on a plane is a point of the section: the plane of the foot
/// passes through one, the heel. An edge that lies in a plane adds nothing to
/// what its neighbours say there.
fn widest(ws: &mut PassageWorkspace, planes: &Planes) -> Option<f64> {
    let mut widest: Option<f64> = None;
    sections(ws, planes, |_, tape| {
        widest = Some(widest.map_or(tape, |w| w.max(tape)));
    })?;
    widest
}

/// The tapes round the sections of the edges in `ws` by `planes`, the first
/// plane first, those that cut nothing left out: which plane and how long. `None` if an edge is not finite.
fn sections(
    ws: &mut PassageWorkspace,
    planes: &Planes,
    mut each: impl FnMut(u32, f64),
) -> Option<()> {
    let normal = planes.u.cross(planes.v);
    ws.crossings.clear();
    for &[p, q] in &ws.edges {
        // Heights over the first plane, in levels.
        let [a, b] = [p, q].map(|x| (x - planes.at).dot(normal) / LEVEL_MM);
        if !(a.is_finite() && b.is_finite()) {
            return None;
        }
        let (low, high) = (a.min(b).ceil().max(0.0), a.max(b).floor());
        if low > high || b - a == 0.0 {
            continue;
        }
        // Both in range: `low` is at least 0, and past `count` nothing is kept.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let levels = low as u32..=high.min(f64::from(planes.count)) as u32;
        for level in levels.take_while(|&level| level < planes.count) {
            let x = p.lerp(q, (f64::from(level) - a) / (b - a)) - planes.at;
            let on = DVec2::new(x.dot(planes.u), x.dot(planes.v));
            ws.crossings.push((level, on));
        }
    }
    ws.crossings.sort_unstable_by_key(|&(level, _)| level);
    for section in ws.crossings.chunk_by(|a, b| a.0 == b.0) {
        ws.points.clear();
        ws.points.extend(section.iter().map(|&(_, p)| p));
        let tape = convex_hull_perimeter(&ws.points, &mut ws.hull);
        each(section[0].0, tape);
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The edges of a cone or a cylinder of `n` sides round the axis `u × v`:
    /// at the heights `from` and `to` its radii are `radii`.
    fn cone(ws: &mut PassageWorkspace, planes: &Planes, n: u32, h: [f64; 2], radii: [f64; 2]) {
        let up = planes.u.cross(planes.v);
        let at = |k: u32, end: usize| {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(k) / f64::from(n)).sin_cos();
            planes.at + up * h[end] + (planes.u * cos + planes.v * sin) * radii[end]
        };
        ws.edges.clear();
        for k in 0..n {
            ws.edges.push([at(k, 0), at(k, 1)]);
            ws.edges.push([at(k, 0), at((k + 1) % n, 0)]);
            ws.edges.push([at(k, 1), at((k + 1) % n, 1)]);
        }
    }

    /// The perimeter of the regular polygon of `n` sides and radius `r`.
    fn polygon(n: u32, r: f64) -> f64 {
        let n = f64::from(n);
        2.0 * n * r * (std::f64::consts::PI / n).sin()
    }

    #[test]
    fn the_tape_of_nothing_and_of_what_is_not_finite() {
        let mut ws = PassageWorkspace::default();
        let planes = Planes::over(DVec3::ZERO, DVec3::Z, DVec3::X, 100.0);
        assert_eq!(widest(&mut ws, &planes), None);
        // All above, all under, and in the plane.
        for y in [101.0, -1.0, 0.0] {
            ws.edges = vec![[DVec3::new(0.0, y, 0.0), DVec3::new(9.0, y, 0.0)]];
            assert_eq!(widest(&mut ws, &planes), None, "{y}");
        }
        ws.edges.push([DVec3::ZERO, DVec3::new(f64::NAN, 1.0, 0.0)]);
        assert_eq!(widest(&mut ws, &planes), None);
        // No number of planes that is not one.
        for reach in [f64::NAN, -5.0, 4.9] {
            let planes = Planes::over(DVec3::ZERO, DVec3::Z, DVec3::X, reach);
            assert_eq!(planes.count, 1, "{reach}");
        }
    }

    #[test]
    fn a_vertex_on_the_plane_is_in_the_section() {
        // Two triangles that meet on the plane, in one point.
        let mut ws = PassageWorkspace::default();
        let (tip, a, b) = (
            DVec3::ZERO,
            DVec3::new(-3.0, 5.0, 4.0),
            DVec3::new(3.0, -5.0, 4.0),
        );
        ws.edges = vec![[tip, a], [b, tip], [a, b]];
        let planes = Planes::one(DVec3::ZERO, DVec3::Z, DVec3::X);
        // From the tip to the middle of the third edge, and back.
        let tape = widest(&mut ws, &planes).expect("a section");
        assert!((tape - 8.0).abs() < 1e-12, "{tape}");
    }

    #[test]
    fn a_girth_is_the_larger_of_the_two_or_none() {
        let need = |body_mm, adult_mm| Girth { body_mm, adult_mm }.needed_mm();
        assert!((need(245.0, Some(310.0)) - 310.0).abs() < f64::EPSILON);
        assert!((need(320.0, Some(310.0)) - 320.0).abs() < f64::EPSILON);
        assert!((need(900.0, None) - 900.0).abs() < f64::EPSILON);
        assert!(need(f64::NAN, Some(310.0)).is_nan());
    }

    proptest! {
        /// The widest section of a cone, however it is turned, is at the widest
        /// plane that meets it.
        #[test]
        fn the_widest_section_of_a_cone(
            axis in prop::array::uniform3(-1.0_f64..1.0),
            n in 3_u32..40,
            low in 20.0_f64..100.0,
            high in 20.0_f64..100.0,
            tall in 1_u32..30,
        ) {
            let axis = DVec3::from_array(axis);
            prop_assume!(axis.length() > 0.1);
            let u = axis.normalize().any_orthonormal_vector();
            let v = axis.normalize().cross(u);
            let tall = f64::from(tall) * LEVEL_MM;
            let planes = Planes::over(axis * 500.0, u, v, tall);
            let mut ws = PassageWorkspace::default();
            // A little past the first and the last plane, on either side.
            let (h, slope) = ([-0.5, tall + 0.5], (high - low) / (tall + 1.0));
            cone(&mut ws, &planes, n, h, [low, high]);
            let widest_r = (low + 0.5 * slope).max(high - 0.5 * slope);
            let tape = widest(&mut ws, &planes).expect("a section");
            // The lengths are some hundreds of mm, the rounding of f64 far below.
            prop_assert!((tape - polygon(n, widest_r)).abs() < 1e-8, "{tape}");
        }
    }
}
