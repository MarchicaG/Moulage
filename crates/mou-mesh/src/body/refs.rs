//! References of the body: named points, named lines and the definitions of
//! the eight measurements (decisions D18 and D20).
//!
//! Everything here is *topological*: a landmark is a face and two barycentric
//! coordinates, a line is a [`SurfacePath`], a measurement is a function of
//! such points. Nothing stores a position, so the references follow the body
//! through every size: they are evaluated on whatever positions the morph
//! gives.
//!
//! The references of `assets/body/female-v1.moubody` are computed once, on
//! the neutral body, by the geometric recipes of [`recipes`](super::recipes).
//!
//! **Rules** (checked by [`BodyAsset::validate`](super::BodyAsset::validate)):
//! - landmarks and lines are sorted by key, each key at most once;
//! - a landmark is a canonical point of the topology;
//! - a line is a valid path of at least two points, closed exactly when its
//!   key says so ([`RefLineKey::is_closed`]);
//! - a measurement names only lines and landmarks the body has, and the path
//!   of a [`MeasureDef::PathLength`] is valid.
//!
//! A body may have no references at all (the shapes used in tests); the
//! female body has every key.

use glam::{DVec2, DVec3, Vec3A};

use super::asset::AssetError;
use crate::path::{PathError, PathPoint, SurfacePath};
use crate::surface_point::SurfacePoint;
use crate::topology::Topology;

/// Declares a key enum with `COUNT`, `ALL`, `index`, `code` and `from_code`.
/// The discriminant is the code stored in the file: variants are only ever
/// appended.
macro_rules! key_enum {
    (
        $(#[$meta:meta])*
        $name:ident, $count:literal: $($(#[$vmeta:meta])* $variant:ident),+ $(,)?
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Number of keys.
            pub const COUNT: usize = $count;

            /// Every key, in index order.
            pub const ALL: [Self; Self::COUNT] = [$(Self::$variant),+];

            /// Index of the key, `0..COUNT`.
            #[inline]
            pub const fn index(self) -> usize {
                self as usize
            }

            /// The key as stored in the file: its index.
            #[inline]
            pub const fn code(self) -> u32 {
                self as u32
            }

            /// Inverse of `code`; `None` for a code no key has.
            #[inline]
            pub fn from_code(code: u32) -> Option<Self> {
                Self::ALL.get(usize::try_from(code).ok()?).copied()
            }
        }
    };
}

key_enum! {
    /// A named point of the body. `L` and `R` are the body's own left and
    /// right (decision D15: +X is the body's left).
    ///
    /// Same names and order as `mou_core::refs::LandmarkKey`.
    LandmarkKey, 21:
    /// Highest point of the head, on the plane of symmetry.
    TopOfHead,
    /// Lowest point of the body, under the left foot (the right one is at
    /// the same height).
    Sole,
    /// Where the two legs join, on the plane of symmetry.
    Crotch,
    /// Bust points: the most forward point of each breast.
    BustApexL,
    BustApexR,
    /// Pit of the throat, on the centre front.
    NeckFront,
    /// Base of the nape, on the centre back.
    NeckBack,
    /// Where the neck meets the shoulder: the inner end of the shoulder line.
    NeckSideL,
    NeckSideR,
    /// Shoulder points: the outer end of the shoulder line, top of the armhole.
    ShoulderL,
    ShoulderR,
    /// Where the arm joins the trunk: the bottom of the armhole.
    UnderarmL,
    UnderarmR,
    /// Outside of the elbow.
    ElbowL,
    ElbowR,
    /// Outside of the wrist.
    WristL,
    WristR,
    /// Where the waist line crosses the centre front, the centre back and
    /// the two side lines.
    WaistFront,
    WaistBack,
    WaistSideL,
    WaistSideR,
}

key_enum! {
    /// A named line of the body.
    ///
    /// Same names and order as `mou_core::refs::RefLineKey`.
    RefLineKey, 13:
    /// From the pit of the throat down to the crotch, on the plane of symmetry.
    CenterFront,
    /// From the base of the nape down to the crotch, on the plane of symmetry.
    CenterBack,
    /// Girths, closed. Each starts on the centre front and goes round by the
    /// body's left.
    Bust,
    Underbust,
    Waist,
    Hips,
    /// Side lines, from the underarm point down to the knee: the side seam
    /// that gives front and back the same width at the waist and at the hips.
    SideL,
    SideR,
    /// Shoulder lines, from the neck to the shoulder point.
    ShoulderLineL,
    ShoulderLineR,
    /// Base of the neck, closed; starts at the pit of the throat and goes
    /// round by the body's left.
    NeckBase,
    /// Armholes, closed; each starts at the shoulder point and goes down the
    /// front first.
    ArmholeL,
    ArmholeR,
}

impl RefLineKey {
    /// Whether the line is a ring. Part of what the key means: a girth that
    /// is not closed is not a girth.
    #[inline]
    pub const fn is_closed(self) -> bool {
        matches!(
            self,
            Self::Bust
                | Self::Underbust
                | Self::Waist
                | Self::Hips
                | Self::NeckBase
                | Self::ArmholeL
                | Self::ArmholeR
        )
    }
}

key_enum! {
    /// The eight measurements of the body, in the order of
    /// [`MeasureDefs::defs`] (and of `mou_core::doc::Measurement`).
    MeasureKey, 8:
    Height,
    Bust,
    Underbust,
    Waist,
    Hips,
    /// Shoulder width, across the back.
    Shoulders,
    /// Shoulder point to wrist over the elbow.
    ArmLength,
    /// Height of the waist above the crotch.
    Rise,
}

/// Landmarks and reference lines of a body. See the [module docs](self).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BodyRefs {
    /// Sorted by key.
    pub landmarks: Vec<(LandmarkKey, SurfacePoint)>,
    /// Sorted by key.
    pub lines: Vec<(RefLineKey, SurfacePath)>,
}

impl BodyRefs {
    /// The landmark `key`, if the body has it.
    pub fn landmark(&self, key: LandmarkKey) -> Option<SurfacePoint> {
        let index = self.landmarks.binary_search_by_key(&key, |l| l.0).ok()?;
        self.landmarks.get(index).map(|l| l.1)
    }

    /// The line `key`, if the body has it.
    pub fn line(&self, key: RefLineKey) -> Option<&SurfacePath> {
        let index = self.lines.binary_search_by_key(&key, |l| l.0).ok()?;
        self.lines.get(index).map(|l| &l.1)
    }

    /// Whether every landmark and every line is there.
    pub fn is_complete(&self) -> bool {
        self.landmarks.len() == LandmarkKey::COUNT && self.lines.len() == RefLineKey::COUNT
    }

    /// Position of the landmark `key` on the body with vertex positions
    /// `pos`, in `f64`: on its vertex, along its edge or inside its face.
    /// `None` if the body does not have the landmark.
    pub fn landmark_position(
        &self,
        key: LandmarkKey,
        topo: &Topology,
        pos: &[Vec3A],
    ) -> Option<DVec3> {
        let point = self.landmark(key)?;
        // Through the path point, so that a landmark on an edge is evaluated
        // along the edge: exactly where a line through it passes.
        Some(PathPoint::from_surface_point(topo, point).position_f64(topo, pos))
    }

    /// Checks the rules of the [module docs](self) against `topo`.
    ///
    /// # Errors
    /// The first broken rule: landmarks first, then lines.
    pub(super) fn validate(&self, topo: &Topology) -> Result<(), AssetError> {
        for (index, (key, point)) in self.landmarks.iter().enumerate() {
            if index > 0 && self.landmarks[index - 1].0 >= *key {
                return Err(AssetError::RefOrder {
                    what: "landmark",
                    index,
                });
            }
            if !point.is_on(topo) || !point.is_canonical() {
                return Err(AssetError::Landmark { key: *key });
            }
        }
        for (index, (key, path)) in self.lines.iter().enumerate() {
            if index > 0 && self.lines[index - 1].0 >= *key {
                return Err(AssetError::RefOrder {
                    what: "reference line",
                    index,
                });
            }
            if path.closed != key.is_closed() || path.points.len() < 2 {
                return Err(AssetError::RefLineShape { key: *key });
            }
            path.validate(topo)
                .map_err(|error| AssetError::RefLine { key: *key, error })?;
        }
        Ok(())
    }
}

/// How a measurement is taken. Every variant is a function of points fixed
/// on the topology, so it can be evaluated on any size of the body.
///
/// [`MeasureDef::evaluate`] is the reference implementation of each.
#[derive(Debug, Clone, PartialEq)]
pub enum MeasureDef {
    /// A girth taken with a taut tape held level (decision D18): the
    /// perimeter of the convex hull of the points of `line` projected on the
    /// horizontal plane. The tape bridges the hollows, as a real one does.
    HullGirth { line: RefLineKey },
    /// The length of `path` as it lies on the body.
    PathLength { path: SurfacePath },
    /// The length of the straight segments joining the landmarks in order.
    /// With no points it measures nothing: 0 mm.
    Polyline { points: Vec<LandmarkKey> },
    /// How much higher `from` is than `to`: the mean height of the points of
    /// the line minus the height of the landmark.
    Drop { from: RefLineKey, to: LandmarkKey },
    /// Stature: the height of [`LandmarkKey::TopOfHead`] above
    /// [`LandmarkKey::Sole`].
    Height,
}

/// What is wrong with a [`MeasureDef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum MeasureDefect {
    #[error("it names the line {0:?}, which the body does not have")]
    MissingLine(RefLineKey),
    #[error("it names the landmark {0:?}, which the body does not have")]
    MissingLandmark(LandmarkKey),
    #[error("its path is not valid: {0}")]
    Path(PathError),
}

impl MeasureDef {
    /// The measurement of a body without references: nothing, 0 mm.
    const NONE: Self = Self::Polyline { points: Vec::new() };

    /// Checks that the definition can be evaluated on a body with these
    /// references and this topology.
    fn validate(&self, refs: &BodyRefs, topo: &Topology) -> Result<(), MeasureDefect> {
        let line = |key: RefLineKey| {
            refs.line(key)
                .map(|_| ())
                .ok_or(MeasureDefect::MissingLine(key))
        };
        let landmark = |key: LandmarkKey| {
            refs.landmark(key)
                .map(|_| ())
                .ok_or(MeasureDefect::MissingLandmark(key))
        };
        match self {
            Self::HullGirth { line: key } => line(*key),
            Self::PathLength { path } => path.validate(topo).map_err(MeasureDefect::Path),
            Self::Polyline { points } => points.iter().try_for_each(|key| landmark(*key)),
            Self::Drop { from, to } => line(*from).and_then(|()| landmark(*to)),
            Self::Height => {
                landmark(LandmarkKey::TopOfHead).and_then(|()| landmark(LandmarkKey::Sole))
            }
        }
    }

    /// The measurement, in mm, on the body with vertex positions `pos`.
    ///
    /// The reference implementation: it says what each definition means, and
    /// it allocates. The fitting uses its own evaluation on a reduced set of
    /// points, which must agree with this one.
    ///
    /// `None` if the definition names a line or a landmark `refs` does not
    /// have. NaN if `pos` is too short for the topology.
    pub fn evaluate(&self, refs: &BodyRefs, topo: &Topology, pos: &[Vec3A]) -> Option<f64> {
        let at = |key: LandmarkKey| refs.landmark_position(key, topo, pos);
        Some(match self {
            Self::HullGirth { line } => {
                let points: Vec<DVec2> = refs
                    .line(*line)?
                    .points
                    .iter()
                    .map(|p| {
                        let p = p.position_f64(topo, pos);
                        DVec2::new(p.x, p.z)
                    })
                    .collect();
                if points.iter().any(|p| !p.is_finite()) {
                    return Some(f64::NAN);
                }
                mou_math::convex_hull_perimeter(&points, &mut Vec::new())
            }
            Self::PathLength { path } => path.length(topo, pos),
            Self::Polyline { points } => {
                let mut length = 0.0;
                let mut previous: Option<DVec3> = None;
                for key in points {
                    let p = at(*key)?;
                    length += previous.map_or(0.0, |q| q.distance(p));
                    previous = Some(p);
                }
                length
            }
            Self::Drop { from, to } => {
                let line = refs.line(*from)?;
                let sum: f64 = line
                    .points
                    .iter()
                    .map(|p| p.position_f64(topo, pos).y)
                    .sum();
                // A line has at most 2^32 points: the count is exact in f64.
                #[allow(clippy::cast_precision_loss)]
                let mean = sum / line.points.len() as f64;
                mean - at(*to)?.y
            }
            Self::Height => at(LandmarkKey::TopOfHead)?.y - at(LandmarkKey::Sole)?.y,
        })
    }
}

/// The definitions of the eight measurements, indexed by [`MeasureKey`].
///
/// The default, for a body without references, measures nothing: eight
/// empty [`MeasureDef::Polyline`].
#[derive(Debug, Clone, PartialEq)]
pub struct MeasureDefs {
    pub defs: [MeasureDef; MeasureKey::COUNT],
}

impl Default for MeasureDefs {
    fn default() -> Self {
        Self {
            defs: [MeasureDef::NONE; MeasureKey::COUNT],
        }
    }
}

impl MeasureDefs {
    /// The definition of the measurement `key`.
    #[inline]
    pub fn get(&self, key: MeasureKey) -> &MeasureDef {
        &self.defs[key.index()]
    }

    /// All eight measurements, in mm, on the body with vertex positions
    /// `pos`; see [`MeasureDef::evaluate`].
    pub fn evaluate(
        &self,
        refs: &BodyRefs,
        topo: &Topology,
        pos: &[Vec3A],
    ) -> Option<[f64; MeasureKey::COUNT]> {
        let mut out = [0.0; MeasureKey::COUNT];
        for (value, def) in out.iter_mut().zip(&self.defs) {
            *value = def.evaluate(refs, topo, pos)?;
        }
        Some(out)
    }

    /// Checks every definition against the references and the topology.
    ///
    /// # Errors
    /// The first definition that cannot be evaluated.
    pub(super) fn validate(&self, refs: &BodyRefs, topo: &Topology) -> Result<(), AssetError> {
        for (index, def) in self.defs.iter().enumerate() {
            def.validate(refs, topo)
                .map_err(|defect| AssetError::Measure { index, defect })?;
        }
        Ok(())
    }
}
