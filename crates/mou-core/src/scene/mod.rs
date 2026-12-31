//! Derived data of the document (D27): what is drawn and picked, never saved.
//!
//! Each part remembers the inputs it was computed from and recomputes only when they differ.
//! The engine brings the scene up to date before a command that picks and in the `graph`
//! phase of every frame: the body first, then the curves on it, then the cut and the pieces,
//! then the draw list, then the pattern of the pieces (only while the table is looked at),
//! then the garment on the body (only while it is worn), then the facts of the guide.

pub mod arm_shift;
pub mod bands;
pub mod body;
pub mod closures;
pub mod collars;
pub mod cover;
pub mod curves;
pub mod drape;
pub mod draw_list;
pub mod elastics;
pub mod entry;
pub mod facings;
pub mod flounces;
pub mod fly;
pub mod guide;
pub mod halves;
pub mod hang;
pub mod laps;
pub mod lattice;
pub mod limb_tape;
pub mod limbs;
mod middle;
pub mod mirror;
pub mod names;
pub mod nest;
pub mod pattern;
pub mod pieces;
pub mod pockets;
pub mod sizes;
pub mod sketch;
pub mod smooth;
pub mod trim;
pub mod worn_band;
pub mod worn_buttons;
pub mod worn_collar;
pub mod worn_flounce;
pub mod worn_slit;
pub mod worn_zip;
mod zips;

pub use bands::{BandCut, BandSet, GarmentBand};
pub use body::{BodyScene, Polyline};
pub use closures::{ClosureEdge, ClosureMark, ClosureSet, SeamClosure};
pub use collars::{CollarSet, GarmentCollar};
pub use curves::{
    CURVES_BUDGET_MS, ClockMs, CurveScene, CurvesStatus, DerivedCurve, anchor, path_point_anchor,
};
pub use drape::{DRAPE_SLICE_MS, DrapeInput, DrapeScene, DrapeStatus, FIELD_SLICE_MS};
pub use draw_list::{DrawList, DrawState, HoverTarget, LINE_SEG_BYTES, LineSeg, SnapMark};
pub use facings::{FacingCut, FacingSet, GarmentFacing};
pub use flounces::{FlounceCut, FlounceSet, GarmentFlounce};
pub use guide::{GuideInput, GuideScene, Paths};
pub use mirror::MirrorScene;
pub use nest::{NestPiece, SizePrint};
pub use pattern::{FanRefusal, PATTERN_BUDGET_MS, PatternInput, PatternScene, TABLE_GAP_MM};
pub use pieces::{
    CurveWarning, HemLine, InnerCut, MAX_CUT_ROUNDS, NOT_WEARABLE_TOLERANCE_FRACTION,
    NOT_WEARABLE_TOLERANCE_MM2, PieceDraw, PieceInput, PieceLook, PieceScene, PieceTarget,
    PiecesChanges,
};
pub use sizes::{SIZES_SLICE_MS, SizesScene};
pub use sketch::{SKETCH_SEAM_MM, SKETCH_SLICE_MS, SketchScene, WHEEL_TOL_DEG};
pub(crate) use zips::{print_edging, print_entry, print_zips};

/// Everything derived from the document.
pub struct Scene {
    pub body: BodyScene,
    /// The symmetry of the body and its middle line (D48).
    pub mirror: MirrorScene,
    pub curves: CurveScene,
    /// The body cut along the curves and the pieces on it.
    pub pieces: PieceScene,
    /// The segments of the line pass.
    pub draw: DrawList,
    /// The pieces flattened on the table.
    pub pattern: PatternScene,
    /// The garment on the body, while "Addosso" is on (M4).
    pub drape: DrapeScene,
    /// The facts of the first-garment guide (M5).
    pub guide: GuideScene,
}
