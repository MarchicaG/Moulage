//! The verification of a sketch of the model (M6-T05, D138, D139): [`SketchView`].
//!
//! # What
//!
//! An answer of the model ([`Command::DrawSketch`](crate::Command::DrawSketch)) goes through
//! the classes of checks of `docs/plans/M6.md` §5, in order, and stops at the first class
//! that has a problem:
//!
//! 1. and 2. reading and the static rules ([`parse_answer_all`]): every problem of the class;
//! 3. and 4. the points on the body and the lines ([`Engine::plan_sketch`]): the first;
//! 5. the pieces, from the cut of the garment drawn: a zone that is not closed
//!    (`pieceOpen`), that holds the head, a hand or a foot (`pieceNotWearable`), that is the
//!    zone of another piece (`twin`);
//! 6. the pattern, once every piece is flat: what stops the print (`blocked`, `hemRefused`),
//!    the fabric that pulls beyond 12 % (`tight`, with the percentage), an outline off its line
//!    (`edgeOff`), a hem or a centre that the garment does not have (`hemRefused` on a line
//!    with no hem, `edgeOff` on a piece that does not reach the centre), the seams whose sides
//!    differ (`seamOff`, with the difference), a wheel that turns otherwise than asked
//!    (`wheelOff`), a garment that cannot be put on (`closedAround`), without `symmetric` a
//!    piece cut twice whose second copy has nothing to be sewn to (`copiesMismatch`) and half
//!    a garment (`halfGarment`).
//!
//! The sketch is accepted only with every piece `ok`, the print `ok` (the notes `snug` and
//! `loose` allowed) and the worst seam under [`SKETCH_SEAM_MM`] (D138): what the golden
//! garments are held to. A refusal carries the text for the model ([`feedback`]), composed
//! here from keys, ids of the sketch and numbers only (D140, M6-D11).
//!
//! # Where
//!
//! On a **service engine** of its own (D112, D139), made the first time a sketch is checked,
//! as the one of the check of the sizes ([`SizesScene`](crate::scene::SizesScene)): the
//! body of the user (the measurements and the form of the document shown), a new document
//! with the edits of the plan, the pattern mode. The engine of the UI is only read: its
//! document, its history and its scene do not change while a sketch is checked.
//!
//! # When
//!
//! A slice per update of the engine of the UI, at the end of its graph, while a sketch is
//! being checked (before a slice of the check of the sizes, which waits: one service engine
//! per frame): the answer read; the tree, the body scene and the engine (the first time
//! only); the document taken; the body brought to the measurements and the form; its ease
//! field; its ease; the plan made (its first slice, then one per hem with a wheel: [`SketchPlanJob`]) and
//! made once more if the garment
//! hangs from the waist ([`crate::scene::hang`]), and
//! applied; then the curves within [`SKETCH_SLICE_MS`], and the cut in a slice of its own
//! ([`Engine::service_cut`]), and the pieces checked (class 5) before anything is flattened;
//! then the flattening within [`SKETCH_SLICE_MS`], as many slices as it takes. Without a clock
//! the whole check runs in one update, with the same result to the bit. If the body of the
//! user changes meanwhile the check starts again from the document.
//!
//! # Memory
//!
//! It allocates (the answer, the plan, the document, the problems): it runs once per answer
//! of the model, not at every frame. Once the check is done nothing runs and nothing is
//! allocated.

use std::fmt::Write as _;

use glam::Vec3A;
use mou_mesh::cut::CutMesh;
use mou_mesh::{Bvh, HalfEdgeId, VertexId};
use serde::Serialize;

use crate::Engine;
use crate::doc::{AvatarSpec, Document};
use crate::edit::GestureId;
use crate::engine::{SketchPlan, SketchPlanJob};
use crate::lines::CurveId;
use crate::pieces::PieceId;
use crate::scene::pieces::{CENTRE_BACK_BIT, CENTRE_FRONT_BIT};
use crate::scene::{BodyScene, ClockMs, SIZES_SLICE_MS};
use crate::sketch::{
    AnswerKind, BlockedWhy, EASES_MM, LimitKind, MAX_PROBLEMS, Sketch, SketchAnswer, SketchList,
    SketchPlace, SketchProblem, SketchSide, Wheel, parse_answer_all, place, valid_id,
};
use crate::update::{
    FlattenIssueKind, NotPrintable, PatternRefusal, PatternView, PieceStatus, PrintWarning,
    SizeState, SketchState, SketchView,
};

/// What the curves and the flattening take of a slice of the check, ms, as in the check of
/// the sizes. Budget of a slice: 6 ms (`scene/sketch_check_slice`).
pub const SKETCH_SLICE_MS: f64 = SIZES_SLICE_MS;
/// A seam whose sides differ by this much as sewn, or more, refuses the sketch, mm (D138).
pub const SKETCH_SEAM_MM: f64 = 1.0;
/// A wheel that turns farther than this from what the sketch asks refuses it, degrees.
pub const WHEEL_TOL_DEG: f64 = 1.0;

/// Where the check is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// No check, or the check done.
    Idle,
    /// The answer is to be read.
    Read,
    /// The service engine is to be made: the BVH of the neutral body first.
    Bvh,
    /// The BVH is built: the body scene next.
    Body0,
    /// The body scene is made: the engine around it next.
    Engine,
    /// The document of the sketch is to be taken.
    Load,
    /// The document is taken: the body without the ease next.
    Shape,
    /// The body without the ease is there: the ease next.
    Body,
    /// The body is there: the first slice of the plan.
    Plan,
    /// The plan is begun: the pieces of fabric along a hem with a wheel per slice, then the
    /// plan applied ([`Engine::plan_sketch_step`]).
    Wheels,
    /// The plan is applied: the curves and the cut, in slices, the pattern not yet.
    Cut,
    /// The pieces are cut: the pattern, in slices, until it settles.
    Graph,
}

/// The verification of the sketches. See the [module docs](self).
pub struct SketchScene {
    service: Option<Box<Engine>>,
    /// The BVH of the neutral body and the body scene of the service engine, between the
    /// slices that make it.
    bvh: Option<Bvh>,
    body: Option<BodyScene>,
    phase: Phase,
    /// The answer of the attempt being checked, until it is read.
    json: Box<str>,
    /// The gesture of the attempt (M6-T06 shows the garment in it).
    gesture: GestureId,
    /// The sketch read, from the moment it is.
    sketch: Option<Sketch>,
    /// The body the check is of: a change of it starts the check again.
    avatar: Option<AvatarSpec>,
    /// The plan of the sketch on that body while it is made, then the plan.
    job: Option<SketchPlanJob>,
    /// The garment planned hangs from the waist: it is planned again on the body with the ease
    /// held there, once.
    held: bool,
    plan: Option<SketchPlan>,
    view: SketchView,
    changed: bool,
}

impl Default for SketchScene {
    fn default() -> Self {
        Self::new()
    }
}

impl SketchScene {
    /// No sketch, no service engine.
    pub fn new() -> Self {
        Self {
            service: None,
            bvh: None,
            body: None,
            phase: Phase::Idle,
            json: Box::default(),
            gesture: GestureId(0),
            sketch: None,
            avatar: None,
            job: None,
            held: false,
            plan: None,
            view: SketchView::default(),
            changed: false,
        }
    }

    /// A new answer to check (`drawSketch`), in place of the one being checked if any.
    pub fn request(&mut self, json: Box<str>, gesture: GestureId) {
        self.json = json;
        self.gesture = gesture;
        self.sketch = None;
        self.job = None;
        self.plan = None;
        self.avatar = None;
        self.phase = Phase::Read;
        self.view.attempt = self.view.attempt.wrapping_add(1);
        self.view.state = SketchState::Checking;
        self.view.problems.clear();
        self.view.feedback.clear();
        self.view.reason = None;
        self.changed = true;
    }

    /// A sketch is being checked: what [`Engine::settle`] waits for.
    pub fn running(&self) -> bool {
        self.phase != Phase::Idle
    }

    /// The `sketch` section.
    pub fn view(&self) -> &SketchView {
        &self.view
    }

    /// Whether the view changed since the last call.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// The sketch accepted last, with its plan on the body it was checked on and the gesture
    /// of its `drawSketch`: what the scene shown takes (M6-T06). `None` unless the view is
    /// `accepted`.
    pub fn accepted(&self) -> Option<(&Sketch, &SketchPlan, GestureId)> {
        if self.view.state != SketchState::Accepted {
            return None;
        }
        Some((self.sketch.as_ref()?, self.plan.as_ref()?, self.gesture))
    }

    /// Withdraws the sketch of `gesture` if it is being checked or accepted (`cancelGesture`,
    /// review M6-a-1 M2): the check stops and no garment comes of it; the view goes back to
    /// `idle`. `true` if it did. The engine does not call it for a garment kept.
    pub fn withdraw(&mut self, gesture: GestureId) -> bool {
        if self.gesture != gesture
            || !matches!(
                self.view.state,
                SketchState::Checking | SketchState::Accepted
            )
        {
            return false;
        }
        self.sketch = None;
        self.plan = None;
        self.avatar = None;
        self.view.shown = false;
        self.finish(SketchState::Idle);
        true
    }

    /// Checks the sketch accepted last again if the body of `doc` is not the one it was
    /// checked on (review M6-a-1 m5): its garment waited and the measures moved meanwhile.
    /// `true` if it did.
    pub fn recheck(&mut self, doc: &Document) -> bool {
        if self.view.state != SketchState::Accepted || self.avatar == Some(doc.avatar) {
            return false;
        }
        self.plan = None;
        self.phase = Phase::Load;
        self.view.state = SketchState::Checking;
        self.changed = true;
        true
    }

    /// Whether the garment of the attempt is on the scene shown, and the gesture of the
    /// garment "Scarta" still takes away: the engine knows ([`Engine::sketch_preview`]).
    pub fn set_garment(&mut self, shown: bool, preview: Option<GestureId>) {
        if (self.view.shown, self.view.preview_gesture) != (shown, preview) {
            self.view.shown = shown;
            self.view.discardable = preview.is_some();
            self.view.preview_gesture = preview;
            self.changed = true;
        }
    }

    /// One slice of the check, with the body scene and the document of the engine of the UI
    /// (read only); the whole check without a clock. See the [module docs](self).
    pub fn step(&mut self, body: &BodyScene, doc: &Document, clock: Option<ClockMs>) {
        loop {
            let more = self.slice(body, doc, clock);
            if !more || clock.is_some() {
                return;
            }
        }
    }

    /// One slice; `true` if there is more to do.
    #[allow(clippy::too_many_lines)]
    fn slice(&mut self, ui_body: &BodyScene, doc: &Document, clock: Option<ClockMs>) -> bool {
        // The body of the user moved: the plan and the pattern are of another body.
        if matches!(
            self.phase,
            Phase::Shape | Phase::Body | Phase::Plan | Phase::Wheels | Phase::Cut | Phase::Graph
        ) && self.avatar != Some(doc.avatar)
        {
            self.phase = Phase::Load;
        }
        let asset = ui_body.asset();
        match self.phase {
            Phase::Idle => false,
            Phase::Read => {
                let _span = tracing::debug_span!("sketch_read").entered();
                match parse_answer_all(&self.json) {
                    Err(problems) => {
                        // Read (not malformed) but against the static rules: the sketch names
                        // the places of the problems in the text for the model.
                        if !matches!(problems.first(), Some(SketchProblem::Malformed { .. })) {
                            self.sketch = serde_json::from_str::<SketchAnswer>(&self.json)
                                .ok()
                                .and_then(|answer| answer.sketch);
                        }
                        self.refuse(problems);
                        false
                    }
                    Ok(answer) if answer.answer == AnswerKind::Decline => {
                        self.finish(SketchState::Declined);
                        self.view.reason = answer.reason;
                        false
                    }
                    Ok(answer) => {
                        self.sketch = answer.sketch;
                        self.json = Box::default();
                        self.phase = if self.service.is_some() {
                            Phase::Load
                        } else {
                            Phase::Bvh
                        };
                        true
                    }
                }
            }
            Phase::Bvh => {
                let _span = tracing::debug_span!("sketch_bvh").entered();
                self.bvh = Some(ui_body.neutral_tree());
                self.phase = Phase::Body0;
                true
            }
            Phase::Body0 => {
                let _span = tracing::debug_span!("sketch_body0").entered();
                let bvh = self.bvh.take().unwrap_or_else(|| ui_body.neutral_tree());
                let mut body = BodyScene::with_neutral_bvh(asset.clone(), bvh);
                body.share_ease_workspace(ui_body);
                self.body = Some(body);
                self.phase = Phase::Engine;
                true
            }
            Phase::Engine => {
                let _span = tracing::debug_span!("sketch_engine").entered();
                let body = self
                    .body
                    .take()
                    .unwrap_or_else(|| BodyScene::new(asset.clone()));
                self.service = Some(Box::new(Engine::service(body)));
                self.phase = Phase::Load;
                true
            }
            Phase::Load => {
                let _span = tracing::debug_span!("sketch_load").entered();
                let (Some(engine), Some(sketch)) = (self.service.as_deref_mut(), &self.sketch)
                else {
                    self.phase = Phase::Read;
                    return true;
                };
                // The garment of the sketch alone on the body of the user, as an example
                // (D141): the ease of the sketch from the start, so that the body is made once.
                let mut sketched = Document::new_project();
                sketched.avatar = doc.avatar;
                sketched.fabric = doc.fabric;
                #[allow(clippy::cast_precision_loss)]
                {
                    sketched.fit.ease_mm = sketch.ease_mm as f32;
                }
                engine.service_load(&sketched);
                self.avatar = Some(doc.avatar);
                self.job = None;
                self.plan = None;
                self.held = false;
                self.phase = Phase::Shape;
                true
            }
            Phase::Shape => {
                if let Some(engine) = self.service.as_deref_mut() {
                    let _span = tracing::debug_span!("sketch_shape").entered();
                    engine.service_shape();
                }
                self.phase = Phase::Body;
                true
            }
            Phase::Body => {
                if let Some(engine) = self.service.as_deref_mut() {
                    // The tree of the first ease field in a slice of its own (D148), and the
                    // field in another.
                    if engine.service_ease_workspace() || engine.service_ease_field() {
                        return true;
                    }
                    let _span = tracing::debug_span!("sketch_body").entered();
                    engine.service_body();
                }
                self.phase = Phase::Plan;
                true
            }
            Phase::Plan => {
                let _span = tracing::debug_span!("sketch_plan").entered();
                let (Some(engine), Some(sketch)) = (self.service.as_deref_mut(), &self.sketch)
                else {
                    self.phase = Phase::Read;
                    return true;
                };
                match engine.plan_sketch_start(sketch) {
                    Ok(job) => self.job = Some(job),
                    Err(problem) => {
                        self.refuse(vec![problem]);
                        return false;
                    }
                }
                self.phase = Phase::Wheels;
                true
            }
            Phase::Wheels => {
                let (Some(engine), Some(sketch), Some(job)) =
                    (self.service.as_deref_mut(), &self.sketch, self.job.as_mut())
                else {
                    self.phase = Phase::Read;
                    return true;
                };
                let plan = match engine.plan_sketch_step(sketch, job) {
                    None => return true,
                    Some(Ok(plan)) => plan,
                    Some(Err(problem)) => {
                        self.job = None;
                        self.refuse(vec![problem]);
                        return false;
                    }
                };
                self.job = None;
                let again = engine.service_plan_hangs(&plan).filter(|_| !self.held);
                if let Some(at) = again {
                    self.held = true;
                    engine.service_hold(at);
                    self.phase = Phase::Body;
                    return true;
                }
                let _span = tracing::debug_span!("sketch_apply_plan").entered();
                if let Err(err) = engine.service_apply(&plan.edits) {
                    // The plan is made of edits of a new document: never.
                    tracing::error!(%err, "an edit of the plan refused");
                    self.refuse(vec![SketchProblem::Blocked {
                        at: place(SketchList::Sketch, 0),
                        why: BlockedWhy::Other,
                    }]);
                    return false;
                }
                self.plan = Some(plan);
                self.phase = Phase::Cut;
                true
            }
            Phase::Cut => {
                let (Some(engine), Some(plan)) = (self.service.as_deref_mut(), &self.plan) else {
                    self.phase = Phase::Read;
                    return true;
                };
                let cut = {
                    let _span = tracing::debug_span!("sketch_cut").entered();
                    engine.service_cut(clock, SKETCH_SLICE_MS)
                };
                let pieces = &engine.scene().pieces;
                if !cut
                    || plan
                        .pieces
                        .iter()
                        .any(|&id| pieces.status(id).0 == PieceStatus::Waiting)
                {
                    return true;
                }
                // Class 5 from the cut alone: a piece that is not one is said before anything
                // is flattened.
                let mut problems = Vec::new();
                piece_problems(engine, plan, &mut problems);
                if !problems.is_empty() {
                    self.refuse(problems);
                    return false;
                }
                self.phase = Phase::Graph;
                true
            }
            Phase::Graph => {
                let (Some(engine), Some(sketch), Some(plan)) =
                    (self.service.as_deref_mut(), &self.sketch, &self.plan)
                else {
                    self.phase = Phase::Read;
                    return true;
                };
                let outcome = {
                    let _span = tracing::debug_span!("sketch_graph").entered();
                    engine.service_graph(clock, SKETCH_SLICE_MS)
                };
                let Some(outcome) = outcome else {
                    return true;
                };
                let _span = tracing::debug_span!("sketch_problems").entered();
                let mut problems = Vec::new();
                piece_problems(engine, plan, &mut problems);
                if problems.is_empty() {
                    pattern_problems(engine, sketch, plan, &mut problems);
                }
                let accepted = outcome.state == SizeState::Ok
                    && outcome.worst_seam_mm < SKETCH_SEAM_MM
                    && problems.is_empty();
                if accepted {
                    self.finish(SketchState::Accepted);
                } else {
                    if problems.is_empty() {
                        // Not `ok` for a reason the classes above do not name: never, as the
                        // print state is made of what they read.
                        problems.push(SketchProblem::Blocked {
                            at: place(SketchList::Sketch, 0),
                            why: BlockedWhy::Other,
                        });
                    }
                    self.refuse(problems);
                }
                false
            }
        }
    }

    /// The check done with `state`.
    fn finish(&mut self, state: SketchState) {
        self.phase = Phase::Idle;
        self.json = Box::default();
        self.view.state = state;
        self.changed = true;
    }

    /// The check done, the sketch refused for `problems` (at most [`MAX_PROBLEMS`]).
    fn refuse(&mut self, mut problems: Vec<SketchProblem>) {
        problems.truncate(MAX_PROBLEMS);
        self.view.feedback = feedback(self.sketch.as_ref(), &problems);
        self.view.problems = problems;
        self.finish(SketchState::Refused);
    }
}

// ---------------------------------------------------------------------------------------
// Classes 5 and 6.

/// The place of the piece of the sketch that is `id` in the plan, or the sketch.
fn piece_place(plan: &SketchPlan, id: PieceId) -> SketchPlace {
    plan.pieces
        .iter()
        .position(|&p| p == id)
        .map_or(place(SketchList::Sketch, 0), |k| {
            place(SketchList::Pieces, k)
        })
}

/// The place of the line or dart of the sketch that is `curve` in the plan.
fn curve_place(plan: &SketchPlan, curve: CurveId) -> Option<SketchPlace> {
    if let Some(k) = plan.lines.iter().position(|&c| c == curve) {
        return Some(place(SketchList::Lines, k));
    }
    plan.darts
        .iter()
        .position(|&c| c == curve)
        .map(|k| place(SketchList::Darts, k))
}

/// The place of the hem of the sketch along `curve`, if it has one.
fn hem_place(sketch: &Sketch, plan: &SketchPlan, curve: CurveId) -> Option<SketchPlace> {
    let line = plan.lines.iter().position(|&c| c == curve)?;
    let id = sketch.lines.get(line)?.id();
    sketch
        .hems
        .iter()
        .position(|h| h.line == id)
        .map(|k| place(SketchList::Hems, k))
}

/// The place of the centre `centre` of the piece `piece` in the sketch, if it sets it.
fn centre_place(
    sketch: &Sketch,
    plan: &SketchPlan,
    piece: PieceId,
    centre: CurveId,
) -> Option<SketchPlace> {
    let k = plan.pieces.iter().position(|&p| p == piece)?;
    let id = &sketch.pieces.get(k)?.id;
    let side = if centre == CurveId::CENTRE_BACK {
        SketchSide::Back
    } else {
        SketchSide::Front
    };
    sketch
        .centres
        .iter()
        .position(|c| c.piece == *id && c.side == side)
        .map(|k| place(SketchList::Centres, k))
}

/// Class 5: every piece of the sketch is a closed zone, a disc, wearable, its own.
fn piece_problems(engine: &Engine, plan: &SketchPlan, out: &mut Vec<SketchProblem>) {
    let pieces = &engine.scene().pieces;
    for (k, &id) in plan.pieces.iter().enumerate() {
        let at = place(SketchList::Pieces, k);
        let problem = match pieces.status(id).0 {
            PieceStatus::Ok | PieceStatus::Waiting => continue,
            PieceStatus::NotDisk => SketchProblem::PieceOpen { at },
            PieceStatus::NotWearable => SketchProblem::PieceNotWearable { at },
            PieceStatus::Twin { of } => SketchProblem::Twin {
                at,
                first: piece_place(plan, of),
            },
        };
        push(out, problem);
    }
}

/// Class 6: the pattern of the pieces, settled.
#[allow(clippy::too_many_lines)]
fn pattern_problems(
    engine: &Engine,
    sketch: &Sketch,
    plan: &SketchPlan,
    out: &mut Vec<SketchProblem>,
) {
    let scene = engine.scene();
    let view = scene.pattern.view();
    if plan.pieces.is_empty() {
        push(
            out,
            SketchProblem::Blocked {
                at: place(SketchList::Sketch, 0),
                why: BlockedWhy::NoPieces,
            },
        );
        return;
    }
    // What stops the print, piece by piece.
    for piece in &view.pieces {
        let at = piece_place(plan, piece.id);
        match piece.issue {
            Some(FlattenIssueKind::Flipped) => push(out, blocked(at, BlockedWhy::Flipped)),
            Some(FlattenIssueKind::Overlap) => push(out, blocked(at, BlockedWhy::Overlap)),
            Some(FlattenIssueKind::Failed) => push(out, blocked(at, BlockedWhy::NotFlattened)),
            _ => {}
        }
        match piece.refused {
            None => {}
            Some(
                PatternRefusal::HemCrossing { curve, .. }
                | PatternRefusal::SpreadRefused { curve, .. },
            ) if hem_place(sketch, plan, curve).is_some() => {
                let hem = hem_place(sketch, plan, curve).unwrap_or(at);
                push(out, SketchProblem::HemRefused { at: hem });
            }
            Some(PatternRefusal::HemCrossing { .. }) => {
                push(out, SketchProblem::HemRefused { at });
            }
            Some(PatternRefusal::SpreadRefused { .. }) => {
                push(out, blocked(at, BlockedWhy::Opening));
            }
            Some(PatternRefusal::CutCrossing {} | PatternRefusal::CutPinched {}) => {
                push(out, blocked(at, BlockedWhy::CutLine));
            }
            Some(PatternRefusal::NotOnFold { .. }) => {
                let centre = piece
                    .edges
                    .iter()
                    .find_map(|e| e.centre)
                    .and_then(|c| centre_place(sketch, plan, piece.id, c))
                    .unwrap_or(at);
                push(out, blocked(centre, BlockedWhy::NotOnFold));
            }
        }
    }
    // Whatever else stops the print (the table checks more than the pieces say).
    if out.is_empty()
        && let Some(why) =
            scene
                .pattern
                .not_printable(&scene.pieces, &engine.document().pieces, true)
    {
        let at = why
            .piece()
            .map_or(place(SketchList::Sketch, 0), |p| piece_place(plan, p));
        let why = match why {
            NotPrintable::NoPieces {} => BlockedWhy::NoPieces,
            NotPrintable::Flipped { .. } => BlockedWhy::Flipped,
            NotPrintable::Overlap { .. } => BlockedWhy::Overlap,
            NotPrintable::NotFlattened { .. } => BlockedWhy::NotFlattened,
            NotPrintable::CutCrossing { .. } | NotPrintable::CutPinched { .. } => {
                BlockedWhy::CutLine
            }
            NotPrintable::NotOnFold { .. } => BlockedWhy::NotOnFold,
            NotPrintable::SpreadRefused { .. } => BlockedWhy::Opening,
            NotPrintable::HemRefused { .. }
            | NotPrintable::Suspended { .. }
            | NotPrintable::TooLarge { .. }
            | NotPrintable::TooManyPages {} => BlockedWhy::Other,
        };
        push(out, blocked(at, why));
    }
    // The warnings of the fabric.
    for piece in &view.pieces {
        let at = piece_place(plan, piece.id);
        match piece.issue {
            Some(FlattenIssueKind::Tight) => push(
                out,
                SketchProblem::Tight {
                    at,
                    pct: f64::from(piece.tight_pct),
                },
            ),
            Some(FlattenIssueKind::EdgeOff) => push(out, SketchProblem::EdgeOff { at }),
            _ => {}
        }
    }
    // A hem that does not go round the body it covers: as one that cannot go down that far.
    for warning in scene.pattern.print_warnings() {
        if let PrintWarning::HemNarrow { curve, piece, .. } = warning {
            let at = hem_place(sketch, plan, curve).unwrap_or_else(|| piece_place(plan, piece));
            push(out, SketchProblem::HemRefused { at });
        }
    }
    setting_problems(engine, sketch, plan, out);
    copies_problems(engine, sketch, plan, view, out);
    seam_problems(sketch, plan, view, out);
    wheel_problems(sketch, plan, view, out);
    if scene.pattern.closed_around() {
        push(
            out,
            SketchProblem::ClosedAround {
                at: place(SketchList::Sketch, 0),
            },
        );
    }
}

/// The hems and the centres of the sketch that the garment does not have (review M6-a-1 m3),
/// which would otherwise change nothing in silence: a hem without a wheel on a line along
/// which no piece has a hem (`hemRefused`; with a wheel it is `wheelOff`), a centre of a piece
/// that does not reach that centre of the body (`edgeOff`).
fn setting_problems(
    engine: &Engine,
    sketch: &Sketch,
    plan: &SketchPlan,
    out: &mut Vec<SketchProblem>,
) {
    let pieces = &engine.scene().pieces;
    for (k, hem) in sketch.hems.iter().enumerate() {
        let curve = sketch
            .lines
            .iter()
            .position(|l| l.id() == hem.line)
            .and_then(|i| plan.lines.get(i));
        if hem.wheel.is_none() && curve.is_some_and(|&c| !pieces.is_hem(c)) {
            push(
                out,
                SketchProblem::HemRefused {
                    at: place(SketchList::Hems, k),
                },
            );
        }
    }
    for (k, centre) in sketch.centres.iter().enumerate() {
        let Some(&piece) = sketch
            .pieces
            .iter()
            .position(|p| p.id == centre.piece)
            .and_then(|i| plan.pieces.get(i))
        else {
            continue;
        };
        let bit = match centre.side {
            SketchSide::Front => CENTRE_FRONT_BIT,
            SketchSide::Back => CENTRE_BACK_BIT,
        };
        if pieces.centres(piece) & bit == 0 {
            push(
                out,
                SketchProblem::EdgeOff {
                    at: place(SketchList::Centres, k),
                },
            );
        }
    }
}

/// Without `symmetric`, the pieces whose copies do not make a whole garment (review M6-a-1
/// M1, review M6-a-2 M1). Two rules, both on the cut of the garment on the body, none on a
/// share of the area or of the triangles (a quota lets a sliver across the middle pass, and
/// refuses two different halves of the front):
///
/// 1. **A seam between a piece cut twice and one cut once** (`copiesMismatch`). The second copy
///    of the piece cut twice is the mirror image of the first, so the mirror image of their
///    sewn stretch is where that copy has to be sewn: it must lie, within [`COPY_ON_LINE_MM`],
///    on a free edge of a piece cut once (a stretch of its outline with no piece on the other
///    side, [`CopyCheck::copy_is_sewn`]). A whole symmetric piece has it (its other side seam);
///    a half piece, a piece that crosses the middle by a sliver, or one that covers three
///    quarters of the round (the copy falls inside it) does not. Two different halves of the
///    front, each cut once, pass: the image falls on the free edge of the other half.
/// 2. **Half a garment** (`halfGarment`): a piece cut once with a free edge along a centre of
///    the body for at least [`HALF_CENTRE_MM`], and no piece on the other side of it
///    ([`CopyCheck::half`]): every piece drawn once on one half, as if `symmetric` were on.
///    Not said again of a piece already in a `copiesMismatch`, whose fix is the same.
///
/// Without a cut or a mirror nothing is refused on a guess.
fn copies_problems(
    engine: &Engine,
    sketch: &Sketch,
    plan: &SketchPlan,
    view: &PatternView,
    out: &mut Vec<SketchProblem>,
) {
    if sketch.symmetric {
        return;
    }
    let mirrored = |id: PieceId| {
        plan.pieces
            .iter()
            .position(|&p| p == id)
            .and_then(|k| sketch.pieces.get(k))
            .map(|p| p.mirrored)
    };
    let Some(check) = CopyCheck::new(engine, |id| mirrored(id) == Some(false)) else {
        return;
    };
    let mut done: Vec<(PieceId, PieceId)> = Vec::new();
    for seam in &view.seams {
        let [a, b] = [seam.sides[0].piece, seam.sides[1].piece];
        let (Some(ma), Some(mb)) = (mirrored(a), mirrored(b)) else {
            continue;
        };
        if ma == mb {
            continue;
        }
        let pair = if ma { (b, a) } else { (a, b) };
        if done.contains(&pair) {
            continue;
        }
        done.push(pair);
        let (once, twice) = pair;
        if !check.copy_is_sewn(once, twice) {
            push(
                out,
                SketchProblem::CopiesMismatch {
                    at: piece_place(plan, once),
                    with: piece_place(plan, twice),
                },
            );
        }
    }
    for &id in &plan.pieces {
        if mirrored(id) != Some(false) {
            continue;
        }
        let at = piece_place(plan, id);
        let said = out
            .iter()
            .any(|p| matches!(p, SketchProblem::CopiesMismatch { at: a, .. } if *a == at));
        if !said && check.half(id) {
            push(out, SketchProblem::HalfGarment { at });
        }
    }
}

/// The mirror image of a sewn stretch is on an edge within this distance of it, mm: as the
/// points of a sketch are on their reference lines (`ON_LINE_MM` of the plan, 5 mm). The
/// lines of the two halves are drawn from the references of each half, which the mirror of
/// the body maps one onto the other.
const COPY_ON_LINE_MM: f64 = 5.0;

/// A point of the body is on its middle line when its mirror image is within this distance of
/// it, mm. A line traced along a centre lies on the ring of the middle line (its image is
/// itself, to the rounding); a line that crosses the middle is within it for 1 mm or two.
const CENTRE_MM: f64 = 0.5;

/// A free edge along a centre this long or longer makes a piece cut once half a garment, mm:
/// far more than a neckline in V or a hem crossing the middle stays on it (a few mm), far less
/// than the shortest centre of a garment (a yoke, some 60 mm).
const HALF_CENTRE_MM: f64 = 30.0;

/// The cut of the garment on the body, with the mirror, for the checks of the copies
/// ([`copies_problems`]). It allocates (a position per vertex of the cut): once per check.
struct CopyCheck<'a> {
    engine: &'a Engine,
    /// Per vertex of the cut, its position and the one of its mirror image.
    pos: Vec<Vec3A>,
    image: Vec<Vec3A>,
    /// Per region of the cut, whether it is the zone of a piece cut once, of another piece,
    /// or of none.
    owner: Vec<Owner>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Owner {
    None,
    Once,
    Twice,
}

impl<'a> CopyCheck<'a> {
    fn new(engine: &'a Engine, once: impl Fn(PieceId) -> bool) -> Option<Self> {
        let scene = engine.scene();
        let cut = scene.pieces.last_cut()?;
        let map = scene.mirror.map()?;
        let surface = scene.body.surface();
        let mut pos = Vec::new();
        cut.positions(surface.topo, surface.pos, &mut pos);
        let image = cut
            .origin
            .iter()
            .map(|&p| {
                map.path_point(surface.topo, p)
                    .position(surface.topo, surface.pos)
            })
            .collect();
        let owner = (0..cut.region_count)
            .map(|r| match scene.pieces.region_owner(r) {
                None => Owner::None,
                Some(id) if once(id) => Owner::Once,
                Some(_) => Owner::Twice,
            })
            .collect();
        Some(Self {
            engine,
            pos,
            image,
            owner,
        })
    }

    fn cut(&self) -> &CutMesh {
        self.engine
            .scene()
            .pieces
            .last_cut()
            .expect("the cut the check was made of")
    }

    fn owner(&self, region: Option<u32>) -> Owner {
        region
            .and_then(|r| self.owner.get(r as usize).copied())
            .unwrap_or(Owner::None)
    }

    /// The region on each side of the half-edge `h` of the cut: its own face, its twin's
    /// (`None` on a border of the body).
    fn sides(&self, h: HalfEdgeId) -> (Option<u32>, Option<u32>) {
        let cut = self.cut();
        let region = |h| cut.region.get(cut.topo.face_of(h).index()).copied();
        (region(h), cut.topo.twin(h).and_then(region))
    }

    /// Whether the mirror image of the stretch sewn between `once` and `twice` is on a free
    /// edge of a piece cut once, every vertex of it within [`COPY_ON_LINE_MM`]; `true` when
    /// the two do not share a stretch of the cut (nothing to tell).
    fn copy_is_sewn(&self, once: PieceId, twice: PieceId) -> bool {
        let pieces = &self.engine.scene().pieces;
        let (Some(ro), Some(rt)) = (pieces.region(once), pieces.region(twice)) else {
            return true;
        };
        let cut = self.cut();
        let topo = &cut.topo;
        let halfedges = || (0..topo.halfedge_count()).map(HalfEdgeId);
        // The free edges of the pieces cut once, as segments.
        let free: Vec<[Vec3A; 2]> = halfedges()
            .filter(|&h| {
                let (own, other) = self.sides(h);
                own != other && self.owner(own) == Owner::Once && self.owner(other) == Owner::None
            })
            .map(|h| self.segment(h))
            .collect();
        halfedges()
            .filter(|&h| self.sides(h) == (Some(rt), Some(ro)))
            .flat_map(|h| [topo.origin(h), topo.dest(h)])
            .all(|v| {
                let p = self.image[v.index()];
                free.iter()
                    .any(|&[a, b]| f64::from(segment_distance(p, a, b)) <= COPY_ON_LINE_MM)
            })
    }

    /// Whether the piece `id` has a free edge along a centre of the body, with no piece on
    /// the other side, at least [`HALF_CENTRE_MM`] long.
    fn half(&self, id: PieceId) -> bool {
        let Some(region) = self.engine.scene().pieces.region(id) else {
            return false;
        };
        let topo = &self.cut().topo;
        let on_centre = |v: VertexId| {
            f64::from(self.pos[v.index()].distance(self.image[v.index()])) <= CENTRE_MM
        };
        let length: f64 = (0..topo.halfedge_count())
            .map(HalfEdgeId)
            .filter(|&h| {
                let (own, other) = self.sides(h);
                own == Some(region)
                    && own != other
                    && self.owner(other) == Owner::None
                    && on_centre(topo.origin(h))
                    && on_centre(topo.dest(h))
            })
            .map(|h| {
                let [a, b] = self.segment(h);
                f64::from(a.distance(b))
            })
            .sum();
        length >= HALF_CENTRE_MM
    }

    fn segment(&self, h: HalfEdgeId) -> [Vec3A; 2] {
        let topo = &self.cut().topo;
        [
            self.pos[topo.origin(h).index()],
            self.pos[topo.dest(h).index()],
        ]
    }
}

/// The distance from `p` to the segment `a`–`b`, mm.
fn segment_distance(p: Vec3A, a: Vec3A, b: Vec3A) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(f32::MIN_POSITIVE)).clamp(0.0, 1.0);
    p.distance(a + ab * t)
}

/// The seams whose sides differ: as printed (`diffMm`, the warning of the table) or by
/// [`SKETCH_SEAM_MM`] as sewn.
fn seam_problems(
    sketch: &Sketch,
    plan: &SketchPlan,
    view: &PatternView,
    out: &mut Vec<SketchProblem>,
) {
    for seam in &view.seams {
        let sewn = seam.sewn_mm[1] - seam.sewn_mm[0];
        let sewn_off = sewn.is_finite() && sewn.abs() >= SKETCH_SEAM_MM;
        let diff_mm = match seam.diff_mm {
            Some(printed) if !sewn_off || printed.abs() >= sewn.abs() => printed,
            _ if sewn_off => sewn,
            _ => continue,
        };
        let side = seam.sides[0];
        let at = view
            .pieces
            .iter()
            .find(|p| p.id == side.piece)
            .and_then(|p| p.edges.get(side.edge as usize))
            .and_then(|edge| {
                curve_place(plan, edge.curve).or_else(|| {
                    edge.centre
                        .and_then(|c| centre_place(sketch, plan, side.piece, c))
                })
            })
            .unwrap_or_else(|| piece_place(plan, side.piece));
        push(out, SketchProblem::SeamOff { at, diff_mm });
    }
}

/// The wheels that do not turn as asked: the turn of the garment along each hem with a wheel
/// (`wheelDeg`, the same on every stretch of the hem), against the wheel of the sketch.
fn wheel_problems(
    sketch: &Sketch,
    plan: &SketchPlan,
    view: &PatternView,
    out: &mut Vec<SketchProblem>,
) {
    for (k, hem) in sketch.hems.iter().enumerate() {
        let Some(wheel) = hem.wheel else {
            continue;
        };
        let at = place(SketchList::Hems, k);
        if out.contains(&SketchProblem::HemRefused { at }) {
            continue;
        }
        let Some(curve) = sketch
            .lines
            .iter()
            .position(|l| l.id() == hem.line)
            .and_then(|i| plan.lines.get(i))
        else {
            continue;
        };
        let got_deg = view
            .pieces
            .iter()
            .flat_map(|p| &p.edges)
            .find(|e| e.hem && e.curve == *curve)
            .map_or(0.0, |e| e.wheel_deg);
        let asked_deg = wheel_deg(wheel);
        if (got_deg - asked_deg).abs() > WHEEL_TOL_DEG {
            push(
                out,
                SketchProblem::WheelOff {
                    at,
                    asked_deg,
                    got_deg,
                },
            );
        }
    }
}

/// The turn of a wheel, degrees.
pub const fn wheel_deg(wheel: Wheel) -> f64 {
    match wheel {
        Wheel::Quarter => 90.0,
        Wheel::Half => 180.0,
        Wheel::ThreeQuarters => 270.0,
        Wheel::Full => 360.0,
    }
}

const fn blocked(at: SketchPlace, why: BlockedWhy) -> SketchProblem {
    SketchProblem::Blocked { at, why }
}

/// `problem` added once, within [`MAX_PROBLEMS`].
fn push(out: &mut Vec<SketchProblem>, problem: SketchProblem) {
    if out.len() < MAX_PROBLEMS && !out.contains(&problem) {
        out.push(problem);
    }
}

// ---------------------------------------------------------------------------------------
// The text for the model.

/// The text for the model of a refused sketch (D140): one line per problem, with its key, the
/// place in the sketch (the list, the index from 0 and the id when the element has one) and
/// its numbers (mm and % to the tenth, degrees to the unit), then what to do. Only keys, ids
/// that pass [`valid_id`] and numbers: never a word written by the model (M6-D11). `sketch`
/// is the sketch read, `None` when the answer could not be read.
pub fn feedback(sketch: Option<&Sketch>, problems: &[SketchProblem]) -> String {
    let mut text = String::from(
        "The sketch was refused. Fix every problem below and answer with the whole sketch again.\n",
    );
    for problem in problems {
        text.push_str("- ");
        problem_line(sketch, problem, &mut text);
        text.push('\n');
    }
    text
}

/// The key of a value of the protocol (`"seamOff"`, `"tooLong"`).
fn key<T: Serialize>(value: &T) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(s)) => s,
        Ok(serde_json::Value::Object(map)) => map
            .get("type")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        _ => String::new(),
    }
}

/// `at` as the model reads it: `lines[2] "side"`, `hems[0] (line "hem")`, `the sketch`.
fn describe(sketch: Option<&Sketch>, at: SketchPlace, out: &mut String) {
    let k = at.index as usize;
    let quoted = |id: &str| {
        if valid_id(id) {
            format!(" \"{id}\"")
        } else {
            String::new()
        }
    };
    let (list, id) = match at.list {
        SketchList::Sketch => {
            out.push_str("the sketch");
            return;
        }
        SketchList::Points => (
            "points",
            sketch.and_then(|s| s.points.get(k)).map(|p| quoted(&p.id)),
        ),
        SketchList::Lines => (
            "lines",
            sketch.and_then(|s| s.lines.get(k)).map(|l| quoted(l.id())),
        ),
        SketchList::Darts => (
            "darts",
            sketch
                .and_then(|s| s.darts.get(k))
                .map(|d| format!(" (from{})", quoted(&d.from))),
        ),
        SketchList::Pieces => (
            "pieces",
            sketch.and_then(|s| s.pieces.get(k)).map(|p| quoted(&p.id)),
        ),
        SketchList::Hems => (
            "hems",
            sketch
                .and_then(|s| s.hems.get(k))
                .map(|h| format!(" (line{})", quoted(&h.line))),
        ),
        SketchList::Centres => (
            "centres",
            sketch
                .and_then(|s| s.centres.get(k))
                .map(|c| format!(" (piece{})", quoted(&c.piece))),
        ),
    };
    let _ = write!(out, "{list}[{k}]{}", id.unwrap_or_default());
}

/// One line of [`feedback`].
#[allow(clippy::too_many_lines)]
fn problem_line(sketch: Option<&Sketch>, problem: &SketchProblem, out: &mut String) {
    out.push_str(&key(problem));
    if let SketchProblem::Malformed { what, line, column } = problem {
        let _ = write!(
            out,
            ": {} at line {line}, column {column}. Answer with JSON that follows the schema.",
            key(what)
        );
        return;
    }
    let at = match problem {
        SketchProblem::Malformed { .. } => return,
        SketchProblem::OutOfRange { at, .. }
        | SketchProblem::UnknownRef { at, .. }
        | SketchProblem::Duplicate { at, .. }
        | SketchProblem::OffBody { at }
        | SketchProblem::RightSide { at }
        | SketchProblem::Unreachable { at }
        | SketchProblem::LineInvalid { at, .. }
        | SketchProblem::Overlaps { at, .. }
        | SketchProblem::PieceOpen { at }
        | SketchProblem::Twin { at, .. }
        | SketchProblem::EdgeOff { at }
        | SketchProblem::HemRefused { at }
        | SketchProblem::PieceNotWearable { at }
        | SketchProblem::SeamOff { at, .. }
        | SketchProblem::Tight { at, .. }
        | SketchProblem::ClosedAround { at }
        | SketchProblem::Blocked { at, .. }
        | SketchProblem::WheelOff { at, .. }
        | SketchProblem::CopiesMismatch { at, .. }
        | SketchProblem::HalfGarment { at } => *at,
    };
    out.push_str(" at ");
    describe(sketch, at, out);
    out.push_str(": ");
    match problem {
        SketchProblem::Malformed { .. } => {}
        SketchProblem::OutOfRange {
            what: what @ LimitKind::EaseMm,
            value,
            ..
        } => {
            let _ = write!(out, "{} is {value}, it must be one of {EASES_MM:?}.", key(what));
        }
        SketchProblem::OutOfRange {
            what,
            value,
            min,
            max,
            ..
        } => {
            let _ = write!(
                out,
                "{} is {value}, allowed from {min} to {max}.",
                key(what)
            );
        }
        SketchProblem::UnknownRef { field, cites, .. } => {
            let cited = cites
                .as_deref()
                .filter(|id| valid_id(id))
                .map_or_else(|| "an id".to_owned(), |id| format!("\"{id}\""));
            let _ = write!(
                out,
                "{} cites {cited}, which is not declared as it should be (a point cites only points declared before it).",
                key(field)
            );
        }
        SketchProblem::Duplicate { first, what, .. } => {
            let _ = write!(out, "the same {} as ", key(what));
            describe(sketch, *first, out);
            out.push_str(". Say each thing once.");
        }
        SketchProblem::OffBody { .. } => out.push_str(
            "not on the body as named: the landmarks of an onLine must be on its line, the two lines of a cross must meet.",
        ),
        SketchProblem::RightSide { .. } => out.push_str(
            "on the right half of the body: with symmetric, draw only the left half (the ...L landmarks, sideL).",
        ),
        SketchProblem::Unreachable { .. } => out.push_str(
            "past the end of its taut line, or the taut line cannot be drawn: use a shorter distance or a fraction.",
        ),
        SketchProblem::LineInvalid { what, .. } => {
            let _ = write!(
                out,
                "{}: the line cannot be drawn through its points.",
                key(what)
            );
        }
        SketchProblem::Overlaps { with, .. } => {
            out.push_str("runs along ");
            match with {
                Some(with) => describe(sketch, *with, out),
                None => out.push_str("the middle line of the body"),
            }
            out.push_str(" for a stretch: one line per seam.");
        }
        SketchProblem::PieceOpen { .. } => out.push_str(
            "its zone is not closed by lines (it wraps around the body or has a hole), or its inside point is on a line.",
        ),
        SketchProblem::Twin { first, .. } => {
            out.push_str("its inside point is in the zone of ");
            describe(sketch, *first, out);
            out.push_str(": a line between them is missing, or one piece is too many.");
        }
        SketchProblem::EdgeOff { at, .. }
            if at.list == SketchList::Centres && sketch.is_some_and(|s| s.symmetric) =>
        {
            out.push_str(
                "the piece does not reach that centre of the body: set the centre of the piece that runs along it, or none.",
            );
        }
        SketchProblem::EdgeOff { at, .. } if at.list == SketchList::Centres => {
            out.push_str("a centre needs symmetric.");
        }
        SketchProblem::EdgeOff { .. } => {
            out.push_str("a stretch of its outline is off its line on the body.");
        }
        SketchProblem::HemRefused { .. } => out.push_str(
            "the hem cannot go down that far, its wheel does not fit a piece, or no piece has a hem along that line (a free lower edge): shorter, a smaller wheel, or on the line of the lower edge.",
        ),
        SketchProblem::PieceNotWearable { .. } => out.push_str(
            "its zone holds the head, a hand or a foot: a line that closes it is missing.",
        ),
        SketchProblem::SeamOff { diff_mm, .. } => {
            let _ = write!(
                out,
                "the two sides of the seam differ by {diff_mm:.1} mm (at most 1 mm): its two sides must have the same hem and run between the same points."
            );
        }
        SketchProblem::Tight { pct, .. } => {
            let _ = write!(
                out,
                "the fabric pulls by {pct:.1}% (at most 12%): add a dart there or more ease."
            );
        }
        SketchProblem::ClosedAround { .. } => out.push_str(
            "the garment is closed all round and cannot be put on: make a centre a seam or open.",
        ),
        SketchProblem::Blocked { why, .. } => {
            let _ = write!(out, "{}: the pattern cannot be printed.", key(why));
        }
        SketchProblem::CopiesMismatch { with, .. } => {
            out.push_str("it is cut once and sewn to ");
            describe(sketch, *with, out);
            out.push_str(
                ", cut twice (mirrored), and the second copy of that piece has nothing to sew to on the other half of the body: make this piece mirrored too, draw it whole across the middle of the body, or draw its other half too, cut once.",
            );
        }
        SketchProblem::HalfGarment { .. } => out.push_str(
            "it is cut once, with a free edge along a centre of the body and nothing on the other side: half a garment. Make every piece mirrored, or set symmetric.",
        ),
        SketchProblem::WheelOff {
            asked_deg, got_deg, ..
        } => {
            // Since the wheel is exact for pieces cut a different number of times, a wheel off
            // is one asked on a line that is not the free lower edge of a piece (a waist, a
            // seam): nothing there turns.
            if got_deg.abs() < WHEEL_TOL_DEG {
                let _ = write!(
                    out,
                    "a wheel of {asked_deg:.0} degrees was asked on a line that does not turn: a wheel only spreads a hem at the free lower edge of the pieces, so put it on that line, not on a waist or a seam."
                );
            } else {
                let _ = write!(
                    out,
                    "the garment turns {got_deg:.0} degrees along the hem instead of {asked_deg:.0}: put the wheel on the line along the whole free lower edge of the pieces."
                );
            }
        }
    }
}
