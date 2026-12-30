//! The garment of an accepted sketch on the scene shown (M6-T06, D140): "Ecco le linee".
//!
//! Once the verification of a sketch ([`crate::scene::SketchScene`]) accepts it, its plan is
//! applied to the document of the engine of the UI as one whole-document replacement, like
//! [`Command::OpenExample`](crate::Command::OpenExample): the lines, the pieces and their
//! settings are those of the plan, the body (and the fabric, the one the sketch was checked
//! with) the user's. The replacement goes into the block of the gesture of the `drawSketch`,
//! labelled [`EditLabel::DrawGarment`], and the block stays open: `endGesture` keeps the
//! garment ("Tieni", one undo removes all of it), `cancelGesture` discards it ("Scarta",
//! nothing to redo). The garment shown can be discarded until it is kept, also after edits
//! of the user on it (review M6-a-1 M4, "Puoi spostarle come le tue"): "Scarta" goes back
//! to the document of before the `drawGarment` step, those edits with it, nothing to redo.
//! It cannot while the document shown does not come from the garment (undone, another
//! opened: [`Engine::sketch_preview`]). A sketch accepted while the garment of another can
//! still be discarded takes its place: that one is discarded first. A garment equal to the
//! document already makes no step: it is shown, with nothing to discard (review M6-a-2 M7).
//! "Scarta" while the pen draws waits for the end of the gesture of the pen, the history
//! untouched until then (review M6-a-2 m10).
//!
//! `cancelGesture` with the gesture of a sketch still being checked, or accepted and not yet
//! shown, withdraws it: no garment comes of it (review M6-a-1 M2).
//!
//! The garment is put once per attempt, and not while a gesture of the pointer may still
//! edit the document (the pen drawing, a drag on the table): then it waits for its end. If
//! the body changed meanwhile, the sketch is checked again on the new one before it is
//! shown (review M6-a-1 m5).
//!
//! A whole garment arriving at once would put the body (a first ease field), every curve,
//! the cut and the first flattening in one frame, some 25 ms. Until the scene has caught up
//! with it the updates of the graph keep to a slice of [`GARMENT_SLICE_MS`], as those of a
//! service engine do: the curves and the flattening take what is left of it; a body that
//! takes half of it (its first ease field) has the update to itself, the rest of the graph
//! in the next (`scene/sketch_apply`, budget 16 ms).

use super::{Engine, Sections, SketchPlan};
use crate::doc::Document;
use crate::edit::{Dirty, Edit, EditError, EditLabel, GestureId};
use crate::update::SketchState;

/// How long an update of the graph takes, ms, while the garment of a sketch arrives: what is
/// left of a frame of 16 ms to the atomic steps (the body with a first ease field, the cut)
/// that may overrun it.
pub const GARMENT_SLICE_MS: f64 = 8.0;

/// What the engine keeps of the garment of a sketch.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct GarmentState {
    /// The attempt of the sketch whose garment was put on the scene: once each.
    shown: Option<u32>,
    /// [`History::loaded`](crate::history::History::loaded) right after the garment of
    /// `shown` was put: its `drawGarment` step, or the load the document already equal to
    /// the garment came from (review M6-a-2 M7). The garment is shown while the history
    /// says the same (review M6-a-2 m11). `None` if the put failed.
    loaded: Option<u32>,
    /// "Scarta" asked while the pen draws, with the gesture of the sketch: it waits for the
    /// end of the gesture of the pen, the history untouched until then (review M6-a-2 m10).
    discard_pending: Option<GestureId>,
    /// The gesture of the garment put on the scene and the identity of its `drawGarment`
    /// step ([`History::step`](crate::history::History::step)), until it is kept, discarded
    /// or another takes its place ([`Engine::sketch_preview`]).
    preview: Option<(GestureId, u32)>,
    /// The garment was put and the scene has not caught up with it yet: the updates until
    /// it does keep to a slice ([`Engine::begin_garment_slice`]).
    pub arriving: bool,
}

impl Engine {
    /// The document an accepted sketch draws on the body of `doc`: a new document with the
    /// body and the fabric of `doc` and the edits of `plan` applied in order (the plan is
    /// made of edits of a new document, the ease of the sketch last). What the verification
    /// checked, and what the scene shown takes.
    ///
    /// # Errors
    /// The first edit of the plan the new document refuses: never for a plan of
    /// [`Engine::plan_sketch`] on this body.
    pub fn sketch_document(doc: &Document, plan: &SketchPlan) -> Result<Document, EditError> {
        let mut drawn = Document::new_project();
        drawn.avatar = doc.avatar;
        drawn.fabric = doc.fabric;
        for edit in &plan.edits {
            drawn.apply(edit)?;
        }
        Ok(drawn)
    }

    /// Puts the garment of the sketch accepted last on the scene, once (see the
    /// [module docs](self)). Part of the update, after the slice of the verification.
    pub(super) fn show_sketch(&mut self) {
        let attempt = self.sketch.view().attempt;
        if self.garment.shown == Some(attempt) || self.tool_gesture_open() {
            return;
        }
        // The measures moved while the garment waited: it is not the one checked.
        if self.sketch.recheck(&self.doc) {
            return;
        }
        let Some((_, plan, gesture)) = self.sketch.accepted() else {
            return;
        };
        self.garment.shown = Some(attempt);
        self.garment.loaded = None;
        let drawn = Self::sketch_document(&self.doc, plan);
        self.put_garment(drawn, gesture);
    }

    #[cold]
    #[inline(never)]
    fn put_garment(&mut self, drawn: Result<Document, EditError>, gesture: GestureId) {
        let _span = tracing::info_span!("sketch_apply").entered();
        let drawn = match drawn {
            Ok(drawn) => drawn,
            Err(err) => {
                tracing::error!(%err, "the plan of an accepted sketch refused");
                self.reject(err.into(), format!("{err}: drawGarment"));
                return;
            }
        };
        // The garment of a sketch before, still shown and not kept: this one takes its place.
        self.discard_preview();
        self.garment.preview = None;
        // What a gesture of another kind left open (a slider) is kept as it is.
        if self.history.open_gesture() != Some(gesture) {
            self.history.close_gesture();
        }
        let edit = Edit::ReplaceDocument {
            doc: Box::new(drawn),
        };
        let below = self.history.step();
        match self.history.apply_labeled(
            &mut self.doc,
            edit,
            Some(gesture),
            Some(EditLabel::DrawGarment),
        ) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => {
                self.reject(err.into(), format!("{err}: drawGarment"));
                return;
            }
        }
        self.garment.loaded = Some(self.history.loaded());
        // A document already equal to the garment makes no step (review M6-a-2 M7): the
        // garment is shown, and there is nothing of it to discard.
        let step = self.history.step();
        if step == below {
            return;
        }
        self.garment.preview = Some((gesture, step));
        self.garment.arriving = true;
        self.forget_interaction();
    }

    /// At the start of an update of the graph: a slice of [`GARMENT_SLICE_MS`] while the
    /// garment of a sketch arrives, on the engine of the UI with a clock. `true` if it began
    /// one.
    pub(super) fn begin_garment_slice(&mut self) -> bool {
        if !self.garment.arriving || self.slice.is_some() || self.export_request.is_some() {
            return false;
        }
        let Some(now) = self.clock else {
            self.garment.arriving = false;
            return false;
        };
        self.slice = Some((now(), GARMENT_SLICE_MS));
        true
    }

    /// Right after the body, in an update that began a slice: `true` if the body took half
    /// of it or more (a first ease field, some 7 ms): the slice ends there and the rest of
    /// the graph, whose dirty flags are kept, waits for the next update.
    pub(super) fn garment_body_only(&mut self) -> bool {
        if self.budget(GARMENT_SLICE_MS) > GARMENT_SLICE_MS / 2.0 {
            return false;
        }
        self.end_garment_slice(true);
        true
    }

    /// At the end of an update of the graph that began a slice: the slice ends, and the
    /// garment has arrived once nothing of it is left to do.
    pub(super) fn end_garment_slice(&mut self, began: bool) {
        if !began {
            return;
        }
        self.slice = None;
        if self.curves_pending == 0
            && self.scene.pattern.pending() == 0
            && self.graph_dirty == Dirty::NONE
            && self.pending_dirty == Dirty::NONE
        {
            self.garment.arriving = false;
        }
    }

    /// `true` from the update that puts the garment of a sketch until the scene has caught up
    /// with it (the updates keep to a slice meanwhile).
    pub fn garment_arriving(&self) -> bool {
        self.garment.arriving
    }

    /// The gesture of the sketch whose garment is shown and can still be discarded: put, not
    /// kept, not discarded, and the document shown comes from it (its `drawGarment` is the
    /// last load at or below the step of the history: edits of the user on it keep it, an
    /// undo of it or another document opened do not). What "Tieni" and "Scarta" act on.
    pub fn sketch_preview(&self) -> Option<GestureId> {
        self.garment
            .preview
            .filter(|&(_, step)| self.history.loaded() == step)
            .map(|(gesture, _)| gesture)
    }

    /// Discards the garment shown, if it can still be: the history goes back to before its
    /// `drawGarment` step, the edits on it too, nothing to redo. `true` if it did.
    fn discard_preview(&mut self) -> bool {
        if self.sketch_preview().is_none() {
            return false;
        }
        let Some((_, step)) = self.garment.preview.take() else {
            return false;
        };
        let Some(dirty) = self.history.discard_step(&mut self.doc, step) else {
            return false;
        };
        self.changed(dirty);
        self.forget_interaction();
        true
    }

    /// `cancelGesture` with `gesture`, for the sketches: "Scarta" on the garment of `gesture`
    /// if it can still be discarded; else the sketch of `gesture` withdrawn if it is being
    /// checked or accepted and not yet shown. See the [module docs](self).
    ///
    /// `true` if "Scarta" waits for the end of the gesture of the pen (review M6-a-2 m10):
    /// the gesture of the pen stays whole, and the caller leaves the history alone.
    pub(super) fn cancel_sketch(&mut self, gesture: GestureId) -> bool {
        if self.sketch_preview() == Some(gesture) {
            if self.tool_gesture_open() {
                self.garment.discard_pending = Some(gesture);
                return true;
            }
            if self.discard_preview() {
                self.sketch.withdraw(gesture);
            }
            return false;
        }
        if self.garment.shown != Some(self.sketch.view().attempt) {
            self.sketch.withdraw(gesture);
        }
        false
    }

    /// The "Scarta" that waited for the pen, once its gesture has ended: part of the update.
    pub(super) fn discard_after_pen(&mut self) {
        if self.tool_gesture_open() {
            return;
        }
        if let Some(gesture) = self.garment.discard_pending.take() {
            self.cancel_command(gesture);
        }
    }

    /// `endGesture` with `gesture`, for the sketches: "Tieni", the garment of `gesture` is
    /// kept and can no longer be discarded.
    pub(super) fn keep_sketch(&mut self, gesture: GestureId) {
        if self
            .garment
            .preview
            .is_some_and(|(shown, _)| shown == gesture)
        {
            self.garment.preview = None;
        }
        if self.garment.discard_pending == Some(gesture) {
            self.garment.discard_pending = None;
        }
    }

    /// Brings `shown` and `discardable` of the `sketch` section up to date: at the end of
    /// the part of the update that puts the garment.
    pub(super) fn refresh_garment_view(&mut self) {
        let view = self.sketch.view();
        let shown = view.state == SketchState::Accepted
            && self.garment.shown == Some(view.attempt)
            && self.garment.loaded == Some(self.history.loaded());
        let preview = self.sketch_preview();
        self.sketch.set_garment(shown, preview);
        if self.sketch.take_changed() {
            self.to_send.insert(Sections::SKETCH);
        }
    }
}
