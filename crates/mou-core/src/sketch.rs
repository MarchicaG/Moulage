//! The vocabulary of the sketch (M6-T02): what the model answers to a sentence (M6-D1).
//!
//! The model never produces geometry: it names points on the body, lines between them, pieces,
//! darts, hems and centres. This module reads its answer and applies the first two classes of
//! checks of the plan (`docs/plans/M6.md` §5): reading (`malformed`) and the static rules
//! (`outOfRange`, `unknownRef`, `duplicate`). What needs the body (anchors, cut, pattern) comes
//! later, in the engine.
//!
//! The JSON schema given to the model is generated from these types (M6-D10) by the test
//! `tests/sketch_json.rs` into `apps/web/src/generated/sketch.schema.json`; `JsonSchema` is
//! derived only with the `schema` feature, which only that test enables. The schema has no
//! minimum or maximum (the API does not apply them): the limits below are checked here.
//!
//! No text written by the model reaches the screen (M6-D11): a [`SketchProblem`] carries keys,
//! indices and numbers to the UI, never text. The ids of the sketch it names (`cites`, `id`,
//! and only if they pass [`valid_id`]) stay in the core, for the text for the model: they are
//! not serialized and the TypeScript type does not have them (review M6-a-1 m6).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::pieces::CentreKind;
use crate::refs::{LandmarkKey, RefLineKey};

/// At most this many points in a sketch.
pub const MAX_POINTS: usize = 40;
/// At most this many lines in a sketch.
pub const MAX_LINES: usize = 24;
/// At most this many darts in a sketch.
pub const MAX_DARTS: usize = 8;
/// At most this many pieces in a sketch.
pub const MAX_PIECES: usize = 8;
/// At most one hem per line.
pub const MAX_HEMS: usize = MAX_LINES;
/// At most two centres (front and back) per piece.
pub const MAX_CENTRES: usize = 2 * MAX_PIECES;
/// At most this many points on one line (every point of the sketch).
pub const MAX_THROUGH: usize = MAX_POINTS;
/// Longest id, bytes; ids are ASCII letters, digits, `_` and `-`.
pub const MAX_ID_LEN: usize = 32;
/// Longest answer read, bytes: well above what 4096 output tokens can write.
pub const MAX_ANSWER_BYTES: usize = 64 * 1024;
/// Longest distance along a taut line, mm.
pub const MAX_TOWARD_MM: u32 = 1500;
/// Longest gap between the tip of a dart and its target, mm.
pub const MAX_DART_STOP_MM: u32 = 300;
/// Longest hem drop, mm: the range of `Edit::SetCurveDrop`.
pub const MAX_HEM_MM: u32 = 1500;
/// The eases the model may ask for, mm (`Edit::SetEase` takes `[0, 20]`).
pub const EASES_MM: [u32; 4] = [0, 5, 10, 20];
/// At most this many problems are reported for one answer.
pub const MAX_PROBLEMS: usize = 16;

// ---------------------------------------------------------------------------------------
// The answer.

/// The whole answer of the model: a sketch to draw, or a reasoned no.
///
/// `sketch` is required with `draw` and `reason` with `decline`; the other one is ignored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SketchAnswer {
    /// Draw the garment, or decline the sentence.
    pub answer: AnswerKind,
    /// The garment, with `draw`; null with `decline`.
    pub sketch: Option<Sketch>,
    /// Why not, with `decline`; null with `draw`.
    pub reason: Option<DeclineReason>,
}

/// Draw or decline.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum AnswerKind {
    Draw,
    Decline,
}

/// Why the model declines a sentence (M6-D11). A key: the UI turns it into words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum DeclineReason {
    /// The garment has sleeves.
    Sleeves,
    /// The garment has legs.
    Trousers,
    /// The garment has a collar.
    Collar,
    /// More than one layer.
    Layers,
    /// The sentence does not describe a garment.
    NotAGarment,
    /// The sentence is not clear enough to draw.
    Unclear,
}

/// The garment as named points on the body and lines between them (M6-D1).
///
/// Ids of points, lines and pieces are one namespace: each id is used once. A point cites only
/// points declared before it; lines, darts and pieces cite any point; hems cite lines and
/// centres cite pieces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sketch {
    /// The mirror: the garment is the same on both sides of the body and only the body's left
    /// half (`...L` landmarks, `sideL`) is drawn.
    pub symmetric: bool,
    /// The ease of the garment, mm: 0, 5, 10 or 20.
    #[cfg_attr(feature = "schema", schemars(schema_with = "ease_schema"))]
    pub ease_mm: u32,
    /// At most 40.
    pub points: Vec<SketchPoint>,
    /// At most 24.
    pub lines: Vec<SketchLine>,
    /// At most 8.
    pub darts: Vec<SketchDart>,
    /// At most 8.
    pub pieces: Vec<SketchPiece>,
    /// At most one per line.
    pub hems: Vec<SketchHem>,
    /// At most one per piece and side.
    pub centres: Vec<SketchCentre>,
}

#[cfg(feature = "schema")]
fn ease_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
    schemars::json_schema!({
        "description": "The ease of the garment, mm.",
        "type": "integer",
        "enum": EASES_MM,
    })
}

/// A named point on the body.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SketchPoint {
    /// ASCII letters, digits, `_` or `-`, at most 32.
    pub id: String,
    pub at: PointAt,
}

/// Where a point is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PointAt {
    /// A landmark of the body.
    Landmark { key: LandmarkKey },
    /// On a reference line, `t` (0 to 1) of the way from the landmark `from` to the landmark
    /// `to`, both on that line.
    OnLine {
        line: RefLineKey,
        from: LandmarkKey,
        to: LandmarkKey,
        t: f64,
    },
    /// Where two reference lines cross. Two reference lines that meet do so once, so `a` and
    /// `b` can be given in either order.
    Cross { a: RefLineKey, b: RefLineKey },
    /// On the taut line from the point `from` to the point `to`, both declared before.
    Toward {
        from: String,
        to: String,
        along: Along,
    },
}

/// Front (the chest) or back of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum SketchSide {
    Front,
    Back,
}

/// How far along a taut line.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Along {
    /// This far from the start, whole mm.
    Mm { mm: u32 },
    /// This fraction of the way, 0 to 1.
    Fraction { t: f64 },
}

/// A line of the cut.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SketchLine {
    /// A smooth curve through the points, in order (at least 2).
    Soft { id: String, through: Vec<String> },
    /// The shortest lines on the body between consecutive points (at least 2).
    Taut { id: String, through: Vec<String> },
    /// Along a reference line: from the point `from` to the point `to`, both on it, or the
    /// whole line with both null. The line passes through every point of the sketch declared
    /// on that reference line between its ends (`onLine` on it, a `cross` with it), so a dart
    /// or another line can start there (M6-T01); the engine finds them, they are not listed.
    Trace {
        id: String,
        line: RefLineKey,
        from: Option<String>,
        to: Option<String>,
    },
}

impl SketchLine {
    /// The id of the line.
    pub fn id(&self) -> &str {
        match self {
            Self::Soft { id, .. } | Self::Taut { id, .. } | Self::Trace { id, .. } => id,
        }
    }
}

/// A dart: from a point of a line towards a target, stopping short of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SketchDart {
    /// The point where the dart opens, on a line.
    pub from: String,
    pub toward: DartTarget,
    /// How far before the target the dart stops, whole mm.
    pub stop_mm: u32,
}

/// Where a dart points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum DartTarget {
    Landmark { key: LandmarkKey },
    Point { point: String },
}

/// A piece: the zone closed by the lines around the point `inside`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SketchPiece {
    /// An id, never shown: the core names the pieces.
    pub id: String,
    pub inside: String,
    /// Cut twice, the second in mirror.
    pub mirrored: bool,
}

/// A hem: the free edges along a line lengthened down to a level, maybe opened in a wheel.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SketchHem {
    /// The line of the hem.
    pub line: String,
    pub to: HemTo,
    /// How far the garment turns along its hem; null for a straight hem.
    pub wheel: Option<Wheel>,
}

/// How far down a hem goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum HemTo {
    /// Down to a level of the body.
    Level { level: HemLevel },
    /// This far below the line, whole mm (0 for none).
    Mm { mm: u32 },
}

/// A level of the body a hem goes down to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum HemLevel {
    Knee,
    MidCalf,
    Ankle,
    Floor,
}

/// How far a flared garment turns along its hem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub enum Wheel {
    Quarter,
    Half,
    ThreeQuarters,
    Full,
}

/// What the edge of a piece along a centre of the body is (needs `symmetric`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SketchCentre {
    pub piece: String,
    /// The centre front or the centre back.
    pub side: SketchSide,
    pub kind: CentreKind,
}

// ---------------------------------------------------------------------------------------
// The problems.

/// Why an answer is refused (`docs/plans/M6.md` §5). The checks of this module produce the
/// first four; the checks on the body add theirs (from [`SketchProblem::OffBody`]). Keys,
/// places and numbers only: the core composes the text for the model, the UI turns keys into words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum SketchProblem {
    /// Not readable as an answer. `line` and `column` (from 1) where the reader stopped, 0
    /// when it read the whole text.
    Malformed {
        what: MalformedKind,
        line: u32,
        column: u32,
    },
    /// A count, a length, a fraction or an id outside its limits, `min` and `max` included.
    OutOfRange {
        at: SketchPlace,
        what: LimitKind,
        value: f64,
        min: f64,
        max: f64,
    },
    /// A reference to an id that is not declared where it should be: not at all, of the
    /// wrong kind (a hem citing a point), or later (a point citing a later point).
    UnknownRef {
        at: SketchPlace,
        field: RefField,
        /// The id cited, when it is a valid id: for the text for the model only, never sent
        /// to the UI (M6-D11).
        #[serde(skip)]
        #[ts(skip)]
        cites: Option<String>,
    },
    /// Something said twice: `at` repeats `first`.
    Duplicate {
        at: SketchPlace,
        first: SketchPlace,
        what: DuplicateKind,
        /// The id involved, when there is one: for the text for the model only, never sent
        /// to the UI (M6-D11).
        #[serde(skip)]
        #[ts(skip)]
        id: Option<String>,
    },
    // The checks on the body (`docs/plans/M6.md` §5, classes 3 to 5), by the plan of the
    // edits (`Engine::plan_sketch`).
    /// A point that is not on the body as named: a landmark or a line the body does not have,
    /// an `onLine` whose landmarks are not on its line, a `cross` of two lines that do not
    /// meet.
    OffBody { at: SketchPlace },
    /// With `symmetric`, a point, a line or a dart on the right half of the body (or a
    /// reference of the right half), which the mirror draws by itself.
    RightSide { at: SketchPlace },
    /// A point along a taut line past its end, a dart that stops before it starts, or a taut
    /// line that cannot be drawn between its two points.
    Unreachable { at: SketchPlace },
    /// A line that cannot be drawn as asked; `what` says why.
    LineInvalid { at: SketchPlace, what: LineFault },
    /// A line (or a dart) that runs along the line `with` for a stretch, or along the middle
    /// line of the body with `symmetric` (`with` null): two lines on one seam.
    Overlaps {
        at: SketchPlace,
        with: Option<SketchPlace>,
    },
    /// A piece whose `inside` point is on a line: it names no zone. Or (the verification) a
    /// piece whose zone is not closed: it wraps around the body or has a hole.
    PieceOpen { at: SketchPlace },
    /// A piece in the zone of the piece `first`.
    Twin { at: SketchPlace, first: SketchPlace },
    /// A setting of an edge that the garment does not have (`at` a centre): a centre without
    /// `symmetric`, or (the verification) the centre of a piece that does not reach it. On a
    /// piece (`at` a piece, the verification): a stretch of its outline is longer or shorter
    /// than its line on the body (the warning `edgeOff` of the table).
    EdgeOff { at: SketchPlace },
    /// A hem that cannot go down to its level: the level is above the line, or more than
    /// [`MAX_HEM_MM`] below it; or (the verification) the drop or the wheel of the hem does
    /// not fit a piece along it: the edges would cross; or a hem without a wheel on a line
    /// along which no piece has a hem (a seam, a waist).
    HemRefused { at: SketchPlace },
    // The verification on the service engine (`docs/plans/M6.md` §5, classes 5 and 6:
    // `scene::SketchScene`). `pieceOpen` and `twin` come from there too: a piece whose zone
    // is not closed (it wraps around the body or has a hole), a piece in the zone of another.
    /// A piece whose zone holds the head, a hand or a foot: a line is missing below or around.
    PieceNotWearable { at: SketchPlace },
    /// The two sides of a seam, or the lips of a dart, differ by `diffMm` (side 1 − side 0,
    /// as sewn or as printed, the larger), 0.5 mm or more as printed or 1 mm as sewn. `at` is
    /// the line (or dart) of the seam; a piece for a centre seam.
    SeamOff { at: SketchPlace, diff_mm: f64 },
    /// The fabric of the piece `at` is shorter than the body by `pct` % where it pulls most,
    /// beyond the limit of 12 %: a dart or more ease is wanted there.
    Tight { at: SketchPlace, pct: f64 },
    /// The garment is closed all round and cannot be put on: a centre seam or an opening is
    /// wanted (`at` is the sketch).
    ClosedAround { at: SketchPlace },
    /// Something stops the print of the garment (`why`), at the piece `at` or the sketch.
    Blocked { at: SketchPlace, why: BlockedWhy },
    /// The hem `at` turns the garment by `gotDeg` degrees instead of the `askedDeg` of its
    /// wheel: the pieces along the hem are not those the wheel was divided by.
    WheelOff {
        at: SketchPlace,
        asked_deg: f64,
        got_deg: f64,
    },
    /// Without `symmetric`, the piece `at`, cut once, is sewn to the piece `with`, cut twice
    /// (`mirrored`), and the second copy of `with` has nothing to be sewn to on the other half
    /// of the body: no piece cut once has a free edge where the mirror image of the seam falls
    /// (a half piece, a piece that crosses the middle by a sliver, or one that covers where
    /// the copy goes).
    CopiesMismatch { at: SketchPlace, with: SketchPlace },
    /// Without `symmetric`, the piece `at`, cut once, has a free edge along a centre of the
    /// body and no piece on the other side of that centre: half a garment.
    HalfGarment { at: SketchPlace },
}

/// What stops the print of a sketched garment ([`SketchProblem::Blocked`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum BlockedWhy {
    /// No piece.
    NoPieces,
    /// The piece folds on itself once flat.
    Flipped,
    /// The piece covers part of the table twice once flat (often the lips of a dart).
    Overlap,
    /// The piece cannot be flattened.
    NotFlattened,
    /// The cut line of the piece crosses itself, or two of its margins meet in a point.
    CutLine,
    /// The piece cannot be cut on the fold as its centre says.
    NotOnFold,
    /// An opening of an edge of the piece cannot be made.
    Opening,
    /// Anything else that stops the print.
    Other,
}

/// Why a line cannot be drawn ([`SketchProblem::LineInvalid`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum LineFault {
    /// An end of a traced line is not on its reference line.
    EndOffLine,
    /// No line on the body through its points (a taut or soft line that cannot be
    /// evaluated, a reference the body does not have).
    NoPath,
    /// It crosses itself.
    Crossing,
    /// Its points, once on the body, do not make a line: two of them at the same place one
    /// after the other, a closed line of fewer than three.
    Shape,
    /// A dart that starts at a point no line passes through: it would cut nothing.
    DartFree,
}

/// What made an answer unreadable.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum MalformedKind {
    /// Not JSON, or cut short.
    Json,
    /// A field that the vocabulary does not have.
    UnknownField,
    /// A key that is not in its list (a landmark, a kind, a reason).
    UnknownKey,
    /// A required field missing.
    MissingField,
    /// A value of the wrong type (a string for a number, a fraction for whole mm).
    WrongType,
    /// Longer than [`MAX_ANSWER_BYTES`].
    TooLong,
    /// `draw` without a sketch.
    NoSketch,
    /// `decline` without a reason.
    NoReason,
}

/// A place in the sketch: an element of one of its lists, or the sketch itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SketchPlace {
    pub list: SketchList,
    /// Index in the list, from 0; 0 for the sketch itself.
    pub index: u32,
}

/// The lists of a sketch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum SketchList {
    /// The sketch itself (its counts, its ease).
    Sketch,
    Points,
    Lines,
    Darts,
    Pieces,
    Hems,
    Centres,
}

/// The limit broken by an [`SketchProblem::OutOfRange`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum LimitKind {
    /// The length of the list of `at` (`at.index` is 0).
    Count,
    /// An id that is empty, too long or not ASCII letters, digits, `_` and `-`.
    Id,
    /// The ease, one of [`EASES_MM`].
    EaseMm,
    /// A fraction, `[0, 1]`.
    Fraction,
    /// A distance along a taut line, mm.
    TowardMm,
    /// The stop of a dart, mm.
    StopMm,
    /// The drop of a hem, mm.
    HemMm,
    /// The points of a line: at least 2.
    Through,
    /// The ends of a traced line: both or none (the value is how many are given).
    TraceEnds,
}

/// The field holding an unknown reference.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum RefField {
    From,
    To,
    Through,
    Toward,
    Inside,
    Line,
    Piece,
}

/// What an [`SketchProblem::Duplicate`] repeats.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum DuplicateKind {
    /// An id declared twice.
    Id,
    /// A point twice in a row on a line, or a taut line from a point to itself.
    Point,
    /// Two lines on the same points.
    Line,
    /// Two hems on one line.
    Hem,
    /// Two settings of one centre of one piece.
    Centre,
}

// ---------------------------------------------------------------------------------------
// Reading.

/// Reads the answer of the model and applies the static rules: the first problem found.
///
/// # Errors
///
/// The first problem of the first class that has one: [`MalformedKind`] if the text is not an
/// answer, else the first of the static rules ([`check_sketch`]).
pub fn parse_answer(json: &str) -> Result<SketchAnswer, SketchProblem> {
    parse_answer_all(json).map_err(|mut problems| problems.swap_remove(0))
}

/// [`parse_answer`] with every problem of the class, at most [`MAX_PROBLEMS`]: the repair text
/// can list them all at once.
///
/// # Errors
///
/// Never an empty list.
pub fn parse_answer_all(json: &str) -> Result<SketchAnswer, Vec<SketchProblem>> {
    let answer = read_answer(json).map_err(|p| vec![p])?;
    if answer.answer == AnswerKind::Draw {
        let sketch = answer
            .sketch
            .as_ref()
            .ok_or_else(|| vec![malformed(MalformedKind::NoSketch)])?;
        let mut problems = Vec::new();
        check_sketch(sketch, &mut problems);
        if !problems.is_empty() {
            return Err(problems);
        }
    }
    Ok(answer)
}

fn malformed(what: MalformedKind) -> SketchProblem {
    SketchProblem::Malformed {
        what,
        line: 0,
        column: 0,
    }
}

/// The JSON read into the types, with the answer and its payload consistent.
fn read_answer(json: &str) -> Result<SketchAnswer, SketchProblem> {
    if json.len() > MAX_ANSWER_BYTES {
        return Err(malformed(MalformedKind::TooLong));
    }
    let answer: SketchAnswer = serde_json::from_str(json).map_err(|e| {
        let what = match e.classify() {
            serde_json::error::Category::Data => data_kind(&e.to_string()),
            _ => MalformedKind::Json,
        };
        SketchProblem::Malformed {
            what,
            line: u32::try_from(e.line()).unwrap_or(u32::MAX),
            column: u32::try_from(e.column()).unwrap_or(u32::MAX),
        }
    })?;
    match answer.answer {
        AnswerKind::Draw if answer.sketch.is_none() => Err(malformed(MalformedKind::NoSketch)),
        AnswerKind::Decline if answer.reason.is_none() => Err(malformed(MalformedKind::NoReason)),
        _ => Ok(answer),
    }
}

/// The kind of a data error of serde, from the standard messages of `serde::de::Error`.
fn data_kind(message: &str) -> MalformedKind {
    if message.starts_with("unknown field") {
        MalformedKind::UnknownField
    } else if message.starts_with("unknown variant") {
        MalformedKind::UnknownKey
    } else if message.starts_with("missing field") {
        MalformedKind::MissingField
    } else {
        MalformedKind::WrongType
    }
}

/// Whether `id` may name a point, a line or a piece: 1 to [`MAX_ID_LEN`] ASCII letters,
/// digits, `_` or `-`. Only such ids are echoed in problems.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn echo(id: &str) -> Option<String> {
    valid_id(id).then(|| id.to_owned())
}

/// What an id names.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Point,
    Line,
    Piece,
}

/// The problems collected by the static checks, with the declared ids.
struct Checker<'a> {
    problems: &'a mut Vec<SketchProblem>,
    /// Every declared id: what it names, where, and (points) the index of the point.
    ids: HashMap<&'a str, (Kind, SketchPlace)>,
}

pub(crate) const fn place(list: SketchList, index: usize) -> SketchPlace {
    // The lists are capped well below u32::MAX by the counts checked first.
    #[allow(clippy::cast_possible_truncation)]
    SketchPlace {
        list,
        index: index as u32,
    }
}

impl Checker<'_> {
    fn push(&mut self, problem: SketchProblem) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(problem);
        }
    }

    fn range(&mut self, at: SketchPlace, what: LimitKind, value: f64, min: f64, max: f64) {
        if !(min..=max).contains(&value) {
            self.push(SketchProblem::OutOfRange {
                at,
                what,
                value,
                min,
                max,
            });
        }
    }

    /// `cites` must name something of `kind`; for points, declared before `before` if given.
    fn cite(
        &mut self,
        at: SketchPlace,
        field: RefField,
        cites: &str,
        kind: Kind,
        before: Option<usize>,
    ) {
        let ok = self
            .ids
            .get(cites)
            .is_some_and(|&(k, p)| k == kind && before.is_none_or(|b| (p.index as usize) < b));
        if !ok {
            self.push(SketchProblem::UnknownRef {
                at,
                field,
                cites: echo(cites),
            });
        }
    }
}

/// The static rules (`docs/plans/M6.md` §5, class 2) on a sketch: limits, unique ids,
/// references (points only backwards), lines with at least two points and no two lines on
/// the same full list of points (either way round; two lines that share only their ends are
/// two lines, as the front and back necklines). Appends at most [`MAX_PROBLEMS`] problems to `problems`; none when the
/// sketch passes.
#[allow(clippy::too_many_lines, clippy::cast_precision_loss)]
pub fn check_sketch(sketch: &Sketch, problems: &mut Vec<SketchProblem>) {
    let mut c = Checker {
        problems,
        ids: HashMap::new(),
    };
    let whole = place(SketchList::Sketch, 0);

    // Counts first: past them nothing else is looked at (no work on a flood).
    for (list, len, max) in [
        (SketchList::Points, sketch.points.len(), MAX_POINTS),
        (SketchList::Lines, sketch.lines.len(), MAX_LINES),
        (SketchList::Darts, sketch.darts.len(), MAX_DARTS),
        (SketchList::Pieces, sketch.pieces.len(), MAX_PIECES),
        (SketchList::Hems, sketch.hems.len(), MAX_HEMS),
        (SketchList::Centres, sketch.centres.len(), MAX_CENTRES),
    ] {
        c.range(
            place(list, 0),
            LimitKind::Count,
            len as f64,
            0.0,
            max as f64,
        );
    }
    if !c.problems.is_empty() {
        return;
    }
    if !EASES_MM.contains(&sketch.ease_mm) {
        c.push(SketchProblem::OutOfRange {
            at: whole,
            what: LimitKind::EaseMm,
            value: f64::from(sketch.ease_mm),
            min: 0.0,
            max: f64::from(EASES_MM[EASES_MM.len() - 1]),
        });
    }

    // Ids: well formed and unique across points, lines and pieces.
    let declared = sketch
        .points
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), Kind::Point, place(SketchList::Points, i)))
        .chain(
            sketch
                .lines
                .iter()
                .enumerate()
                .map(|(i, l)| (l.id(), Kind::Line, place(SketchList::Lines, i))),
        )
        .chain(
            sketch
                .pieces
                .iter()
                .enumerate()
                .map(|(i, p)| (p.id.as_str(), Kind::Piece, place(SketchList::Pieces, i))),
        );
    for (id, kind, at) in declared {
        if !valid_id(id) {
            c.push(SketchProblem::OutOfRange {
                at,
                what: LimitKind::Id,
                value: id.len() as f64,
                min: 1.0,
                max: MAX_ID_LEN as f64,
            });
        } else if let Some(&(_, first)) = c.ids.get(id) {
            c.push(SketchProblem::Duplicate {
                at,
                first,
                what: DuplicateKind::Id,
                id: echo(id),
            });
        } else {
            c.ids.insert(id, (kind, at));
        }
    }

    // Points: fractions, distances, references backwards only.
    for (i, point) in sketch.points.iter().enumerate() {
        let at = place(SketchList::Points, i);
        match &point.at {
            PointAt::Landmark { .. } | PointAt::Cross { .. } => {}
            PointAt::OnLine { t, .. } => c.range(at, LimitKind::Fraction, *t, 0.0, 1.0),
            PointAt::Toward { from, to, along } => {
                c.cite(at, RefField::From, from, Kind::Point, Some(i));
                c.cite(at, RefField::To, to, Kind::Point, Some(i));
                if from == to {
                    let first = c.ids.get(from.as_str()).map_or(at, |&(_, p)| p);
                    c.push(SketchProblem::Duplicate {
                        at,
                        first,
                        what: DuplicateKind::Point,
                        id: echo(from),
                    });
                }
                match *along {
                    Along::Mm { mm } => c.range(
                        at,
                        LimitKind::TowardMm,
                        f64::from(mm),
                        1.0,
                        f64::from(MAX_TOWARD_MM),
                    ),
                    Along::Fraction { t } => c.range(at, LimitKind::Fraction, t, 0.0, 1.0),
                }
            }
        }
    }

    // Lines: at least two points, none twice in a row, no two lines on the same points.
    let mut seen: Vec<(Vec<&str>, usize)> = Vec::with_capacity(sketch.lines.len());
    for (i, line) in sketch.lines.iter().enumerate() {
        let at = place(SketchList::Lines, i);
        let key: Vec<&str> = match line {
            SketchLine::Soft { through, .. } | SketchLine::Taut { through, .. } => {
                c.range(
                    at,
                    LimitKind::Through,
                    through.len() as f64,
                    2.0,
                    MAX_THROUGH as f64,
                );
                for id in through {
                    c.cite(at, RefField::Through, id, Kind::Point, None);
                }
                if let Some(w) = through.windows(2).find(|w| w[0] == w[1]) {
                    let first = c.ids.get(w[0].as_str()).map_or(at, |&(_, p)| p);
                    c.push(SketchProblem::Duplicate {
                        at,
                        first,
                        what: DuplicateKind::Point,
                        id: echo(&w[0]),
                    });
                }
                let mut key: Vec<&str> = through.iter().map(String::as_str).collect();
                // The same line read backwards is the same line.
                if key.iter().rev().lt(key.iter()) {
                    key.reverse();
                }
                key
            }
            SketchLine::Trace { line, from, to, .. } => {
                let ends = usize::from(from.is_some()) + usize::from(to.is_some());
                if ends == 1 {
                    c.push(SketchProblem::OutOfRange {
                        at,
                        what: LimitKind::TraceEnds,
                        value: 1.0,
                        min: 2.0,
                        max: 2.0,
                    });
                }
                for (field, end) in [(RefField::From, from), (RefField::To, to)] {
                    if let Some(id) = end {
                        c.cite(at, field, id, Kind::Point, None);
                    }
                }
                if let (Some(a), Some(b)) = (from, to)
                    && a == b
                {
                    let first = c.ids.get(a.as_str()).map_or(at, |&(_, p)| p);
                    c.push(SketchProblem::Duplicate {
                        at,
                        first,
                        what: DuplicateKind::Point,
                        id: echo(a),
                    });
                }
                // The reference line first, a tag no list of point ids can hold; then the
                // ends in their order: on a ring, `b` to `a` is the other arc.
                let mut key = vec![ref_line_tag(*line)];
                key.extend(from.iter().chain(to.iter()).map(String::as_str));
                key
            }
        };
        if let Some(&(_, first)) = seen.iter().find(|(k, _)| *k == key) {
            c.push(SketchProblem::Duplicate {
                at,
                first: place(SketchList::Lines, first),
                what: DuplicateKind::Line,
                id: echo(line.id()),
            });
        }
        seen.push((key, i));
    }

    for (i, dart) in sketch.darts.iter().enumerate() {
        let at = place(SketchList::Darts, i);
        c.cite(at, RefField::From, &dart.from, Kind::Point, None);
        if let DartTarget::Point { point } = &dart.toward {
            c.cite(at, RefField::Toward, point, Kind::Point, None);
            if *point == dart.from {
                let first = c.ids.get(point.as_str()).map_or(at, |&(_, p)| p);
                c.push(SketchProblem::Duplicate {
                    at,
                    first,
                    what: DuplicateKind::Point,
                    id: echo(point),
                });
            }
        }
        c.range(
            at,
            LimitKind::StopMm,
            f64::from(dart.stop_mm),
            0.0,
            f64::from(MAX_DART_STOP_MM),
        );
    }

    for (i, piece) in sketch.pieces.iter().enumerate() {
        let at = place(SketchList::Pieces, i);
        c.cite(at, RefField::Inside, &piece.inside, Kind::Point, None);
    }

    let mut hem_lines: Vec<(&str, usize)> = Vec::with_capacity(sketch.hems.len());
    for (i, hem) in sketch.hems.iter().enumerate() {
        let at = place(SketchList::Hems, i);
        c.cite(at, RefField::Line, &hem.line, Kind::Line, None);
        if let HemTo::Mm { mm } = hem.to {
            c.range(
                at,
                LimitKind::HemMm,
                f64::from(mm),
                0.0,
                f64::from(MAX_HEM_MM),
            );
        }
        if let Some(&(_, first)) = hem_lines.iter().find(|(l, _)| *l == hem.line) {
            c.push(SketchProblem::Duplicate {
                at,
                first: place(SketchList::Hems, first),
                what: DuplicateKind::Hem,
                id: echo(&hem.line),
            });
        }
        hem_lines.push((&hem.line, i));
    }

    let mut centres: Vec<(&str, SketchSide, usize)> = Vec::with_capacity(sketch.centres.len());
    for (i, centre) in sketch.centres.iter().enumerate() {
        let at = place(SketchList::Centres, i);
        c.cite(at, RefField::Piece, &centre.piece, Kind::Piece, None);
        if let Some(&(_, _, first)) = centres
            .iter()
            .find(|(p, s, _)| *p == centre.piece && *s == centre.side)
        {
            c.push(SketchProblem::Duplicate {
                at,
                first: place(SketchList::Centres, first),
                what: DuplicateKind::Centre,
                id: echo(&centre.piece),
            });
        }
        centres.push((&centre.piece, centre.side, i));
    }
}

/// A tag for a reference line in the key of a traced line: never a valid id (it has a space).
fn ref_line_tag(line: RefLineKey) -> &'static str {
    const TAGS: [&str; RefLineKey::COUNT] = [
        "ref 0", "ref 1", "ref 2", "ref 3", "ref 4", "ref 5", "ref 6", "ref 7", "ref 8", "ref 9",
        "ref 10", "ref 11", "ref 12", "ref 13", "ref 14", "ref 15", "ref 16", "ref 17", "ref 18",
        "ref 19", "ref 20",
    ];
    TAGS[line.index()]
}
