//! The avatar: a base body with a fixed topology, a neutral shape and morph
//! targets (decisions D17 and D18).
//!
//! - [`asset`]: [`BodyAsset`] and the rules it obeys; the triangulation of the
//!   source quads.
//! - [`mod@format`]: the `.moubody` byte layout; [`BodyAsset::decode`] and
//!   [`BodyAsset::encode`].
//! - [`refs`]: landmarks, reference lines and the definitions of the eight
//!   measurements, all as points fixed on the topology.
//! - [`recipes`]: the geometric recipes that find those references on the
//!   neutral body; run once, when the asset is built.
//! - [`morph`]: [`apply_morph`], the body for a set of weights, standing on
//!   the ground.
//! - [`measure`]: [`Measurer`], the eight measurements as a function of the
//!   weights, without morphing the body.
//! - [`fit`]: [`Fitter`], from eight measurements to the weights: a pure
//!   function, so that the body is derived data.
//! - [`sizes`]: the Italian sizes 38 to 54 (a provisional table).
//! - [`form`]: the tailoring form, the surface a taut cloth rests on: the
//!   skin with its hollows bridged ([`apply_form`]).
//! - [`ease`]: the surface a garment with ease is traced on: the form
//!   lifted along its normals, held back where the body leaves no room
//!   ([`EaseField`], [`apply_ease`]).
//! - [`legs`]: the legs of a garment with ease, which falls straight past the
//!   knee and the calf ([`apply_legs`]).
//! - [`passage`]: the girths a garment has to get past to be put on: head,
//!   hand, foot, bust, shoulders, hips ([`passage_girths`]), and the trunk at
//!   every height ([`TrunkGirths`]).
//! - [`zones`]: the body zones per face (head, hands, feet, arms).
//! - [`mirror`]: [`MirrorMap`], the symmetry of the body as a map of its
//!   mesh onto itself, and the middle line.
//! - [`place`]: [`Placer`], points placed by the references (on a line
//!   between two landmarks, where two lines cross), for the sketches (M6).
//!
//! The asset `assets/body/female-v1.moubody` is built from the `MakeHuman` CC0
//! data files by the example `build_body`; nothing here reads those files.

pub mod asset;
pub mod ease;
pub mod fit;
mod flank;
pub mod form;
pub mod format;
pub mod legs;
pub mod measure;
pub mod mirror;
pub mod morph;
pub mod passage;
pub mod place;
pub mod recipes;
pub mod refs;
pub mod sizes;
pub mod zones;

pub use asset::{
    AssetError, BODY_FEMALE_V1, BodyAsset, BodyMeta, ChunkTag, FORMAT_VERSION, MorphTarget,
    TargetAxis, TargetKey, TargetSide, Triangulation, topology_hash, triangulate_quads,
};
pub use ease::{
    EASE_EVEN_ROUNDS, EASE_FOLD_ROUNDS, EASE_FOLD_SHARE, EASE_MAX_MM, EASE_ROOM_CLEAR,
    EASE_ROOM_SHARE, EASE_SLOPE, EaseField, EaseFieldStats, EaseStats, EaseWorkspace, HOLD_ROOM_MM,
    HoldAt, WaistHold, apply_ease, apply_ease_held, bust_and_waist, waist_and_hips,
};
pub use fit::{
    BIAS_CAP_MM, FIT_ITERATIONS, FitResult, Fitter, REACHED_TOLERANCE_MM, WEIGHT_LIMITS,
    reachable_ranges,
};
pub use flank::FLANK_START;
pub use form::{
    FORM_BRIDGE_RADIUS_MM, FORM_CROTCH_CLEARANCE_MM, FORM_DIRECTIONS, FORM_FADE_MM,
    FORM_RING_STEP_MM, FormError, FormSpan, FormStats, FormStencil, FormWorkspace, apply_form,
    apply_form_with_radius,
};
pub use legs::{LEG_FULL_EASE_MM, LegStencil, LegWorkspace, apply_legs, leg_amount};
pub use measure::{MeasureScratch, Measurer};
pub use mirror::{CentrePart, MIRROR_MIN_STEPS, MIRROR_STEPS, MirrorError, MirrorMap, Side};
pub use morph::{MorphWeights, apply_morph};
pub use passage::{Girth, PassageGirths, PassageWorkspace, TrunkGirths, passage_girths};
pub use place::{Half, PLACE_SUBSTEPS, Placer, RING_TIE_SHARE, RefPoints, ring_goes_forward};
pub use recipes::{ArmJoints, BodyJoints, RecipeError, body_references};
pub use refs::{
    BodyRefs, LandmarkKey, MeasureDef, MeasureDefect, MeasureDefs, MeasureKey, RefLineKey,
};
pub use sizes::{
    DEFAULT_ARM_LENGTH_MM, DEFAULT_HEIGHT_MM, DEFAULT_RISE_MM, DEFAULT_SIZE, SIZES_IT, SizeRow,
};
