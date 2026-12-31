//! Document, commands, undo and frame loop.
#![forbid(unsafe_code)]

#[cfg(feature = "gpu")]
pub mod app;
pub mod assets;
pub mod bands;
pub mod camera;
pub mod closures;
pub mod command;
pub mod doc;
pub mod edit;
pub mod engine;
pub mod event;
#[cfg(feature = "gpu")]
mod fabric_look;
pub mod file;
pub mod flounces;
pub mod history;
pub mod lines;
pub mod pieces;
pub mod refs;
pub mod scene;
pub mod sketch;
pub mod system;
pub mod telemetry;
pub mod theme;
pub mod tool;
pub mod update;
pub mod view;

#[cfg(feature = "gpu")]
pub use app::{
    App, DRAPE_MAX_FALL_S, DRAPE_SPEED, FrameOutcome, PAUSE_MS, PERF_FALLBACK_FRAMES,
    PERF_INTERVAL_MS, SLOW_FRAMES, SNAP_MS, SOLVE_PASS, STEPS_CAP, TIMED_PASSES,
};
pub use bands::{
    BAND_STEP_MM, Bands, BandsError, COLLAR_DEFAULT_MM, COLLAR_FALL_MAX_MM, COLLAR_FALL_MIN_MM,
    CUFF_DEFAULT_MM, CUFF_HEIGHT_MAX_MM, CUFF_HEIGHT_MIN_MM, ELASTIC_END_MAX_MM, ELASTIC_END_MM,
    ELASTIC_MAX_MM, ELASTIC_MIN_MM, ELASTIC_WAIST_MIN_MM, ELASTIC_WAIST_MM, FACING_DEFAULT_MM,
    FACING_WIDTH_MAX_MM, FACING_WIDTH_MIN_MM, stepped_band, stepped_cuff, stepped_elastic,
    validate_band, validate_collar, validate_cuff, validate_elastic, validate_facing,
};
pub use camera::Camera;
pub use closures::{
    CLOSURE_STEP_MM, Closure, ClosureFrom, ClosureKind, Closures, ClosuresError, FLY_OPEN_MAX_MM,
    FLY_OPEN_MIN_MM, FLY_OPEN_MM, Pocket, Slit, validate_closure, validate_pocket, validate_slit,
};
pub use command::{
    Command, EdgeEnd, Lang, Mode, Paper, PatternTarget, PointerDevice, PointerPhase, PointerRole,
    ViewPreset,
};
pub use doc::{
    AvatarSpec, DEFAULT_FORM, Document, EASE_MAX_MM, Fit, Measurement, MeasurementSpec,
    Measurements, validate_ease,
};
pub use edit::{Applied, Dirty, Edit, EditError, EditLabel, GestureId};
pub use engine::{Engine, SETTLE_MAX_UPDATES, SketchPlan};
pub use event::{DocumentRefusal, Event, RejectReason};
pub use flounces::{
    FLOUNCE_DEPTH_MAX_MM, FLOUNCE_DEPTH_MIN_MM, FLOUNCE_DEPTH_STEP_MM, FLOUNCE_FULLNESS_MAX,
    FLOUNCE_FULLNESS_MIN, Flounce, FlounceSpec, Flounces, FlouncesError, validate_flounce,
};
pub use history::{CHECKPOINT_INTERVAL, History, MAX_CHECKPOINTS};
pub use lines::{Anchor, CurveId, CurveKind, CurveRef, Lines, LinesError, NodeId};
/// The key of the fabric of a document (D72, `Document.fabric`): it lives in `mou-sim`,
/// with the numbers of each preset.
pub use mou_sim::fabric::FabricPreset;
pub use pieces::{
    BUTTON_MAX_MM, BUTTON_MIN_MM, CentreKind, Copies, DEFAULT_ALLOWANCE_MM, EdgeKey, Edges,
    EdgesError, MAX_ALLOWANCE_MM, MAX_DROP_MM, MAX_FAN_DEG, MAX_SPREAD, Mirrored,
    PIECE_NAME_MAX_CHARS, PIECE_PALETTE, PieceId, PieceRef, Pieces, PiecesError, validate_fan,
    validate_spread,
};
pub use refs::{LandmarkKey, RefLineKey};
pub use scene::{
    BodyScene, CURVES_BUDGET_MS, ClockMs, CurveScene, CurvesStatus, DerivedCurve, DrawList,
    DrawState, GuideInput, GuideScene, HoverTarget, LineSeg, Paths, Polyline, Scene, SnapMark,
};
pub use system::{InitFailure, InitFailureKind};
pub use tool::{Exclude, Hit, Snap, hit_test, snap};
pub use update::{
    AnchorView, AnchorsView, AvatarView, BandEdgeView, BandMarkView, BandNotchView, BandOriginView,
    BandProblem, BandView, BiasView, ButtonsNote, ButtonsShut, ClosureChip, ClosureEdgeView,
    ClosureEnd, ClosureLevel, ClosureMarkView, ClosureNote, ClosurePlace, ClosureProblem,
    ClosureView, CollarChip, CollarProblem, CollarView, CuffChip, CuffProblem, CuffView,
    CurveProblem, CurveView, DrapeState, DrapeUnavailable, DrapeView, ElasticChip, ElasticProblem,
    ElasticView, EntryEdgeView, EntryRemedyView, EntryView, EntryWay, ExtraKind, ExtraPieceView,
    FabricView, FacingProblem, FacingView, FlattenIssueKind, FlounceChip, FlounceProblem,
    FlounceView, FlyProblem, FlyView, FoldProblem, GatherView, GpuStatus, GuideView, HemView,
    HistoryView, HoverKind, InteractionView, LapProblem, LapView, LinesView, Lost, MeasurementView,
    NotPrintable, OpeningView, PagesView, PassTimingView, PatternEdgeKind, PatternEdgeView,
    PatternPieceView, PatternRefusal, PatternView, PdfPagesView, PerfView, PieceCut, PieceStatus,
    PieceView, PiecesView, PocketChip, PocketProblem, PocketSides, PocketView, PrintMissing,
    PrintMissingWhy, PrintWarning, SeamKind, SeamSideView, SeamView, SelectionView, SewingStepKind,
    SewingStepView, SheetExtraView, SheetPieceView, SheetView, SizeCheck, SizeState, SizesRefusal,
    SizesView, SnapKey, SnugNote, Span, SpareKind, SpareOpening, SpreadAsk, SpreadProblem,
    SystemView, TapLosses, UiUpdate,
};
pub use view::Viewport;
