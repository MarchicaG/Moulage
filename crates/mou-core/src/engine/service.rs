//! A service engine (D112, M5-T08): an engine of its own, never seen by the UI, on which the
//! check of the sizes ([`crate::scene::SizesScene`]) computes the garment at the sizes of the
//! table, a slice at a time, while the engine of the UI keeps its body and its table.
//!
//! It is the engine the reference garments are checked with (`tests/golden.rs`): the same
//! graph, the same table, the same conditions of the print, so a size checked here is what
//! the UI would show at that size. Only the way it is driven differs: no commands, no undo
//! history (the document and the measurements are written in place), always the pattern
//! mode, and the graph of a size in slices of at most some 3 ms:
//!
//! 1. the body without its ease ([`Engine::service_shape`]);
//! 2. its ease field, if it has an ease ([`Engine::service_ease_field`]);
//! 3. the ease, then the curves ([`Engine::service_body`], [`Engine::service_cut`]);
//! 4. the cut and the pieces, never in a slice in which the curves took work;
//! 5. the flattening, a unit of work at a time ([`Engine::service_graph`]): the clock says
//!    which units go in which slice, never what comes out of them.

use mou_mesh::body::{HoldAt, SizeRow};

use super::{Engine, SketchPlan};
use crate::command::Mode;
use crate::doc::{Document, Measurement};
use crate::edit::{Dirty, Edit};
use crate::scene::hang::held;
use crate::scene::{BodyScene, ClockMs, SizePrint};
use crate::update::SizeState;

/// What a size came out as, once its graph has settled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SizeOutcome {
    pub state: SizeState,
    pub worst_seam_mm: f64,
    /// A warning of the size is a seam whose sides differ ([`SizeCheck::seam_off`]).
    ///
    /// [`SizeCheck::seam_off`]: crate::update::SizeCheck::seam_off
    pub seam_off: bool,
    /// [`SizeCheck::closure_short`](crate::update::SizeCheck::closure_short).
    pub closure_short: bool,
}

impl Engine {
    /// A service engine on `body`, a body scene of the base body as [`BodyScene::new`] makes
    /// it, in the pattern mode. Its document is a new one until
    /// [`Engine::service_load`].
    pub(crate) fn service(body: BodyScene) -> Self {
        let mut engine = Self::with_body(Document::new_project(), body);
        engine.service = true;
        engine.interaction.mode = Mode::Pattern;
        engine
    }

    /// Takes `doc` as the document, as it is, without an undo step: everything derived from
    /// the document is brought up to date by the next slices.
    pub(crate) fn service_load(&mut self, doc: &Document) {
        self.doc.clone_from(doc);
        self.copies_for = None;
        self.changed(Dirty::ALL);
    }

    /// Where the garment of `plan` hangs from ([`Hang::hold_at`]), if it has an ease
    /// to hold there while the body the plan was made on has it whole: it is then planned again,
    /// after [`Engine::service_hold`].
    ///
    /// [`Hang::hold_at`]: crate::scene::hang::Hang::hold_at
    pub(crate) fn service_plan_hangs(&mut self, plan: &SketchPlan) -> Option<HoldAt> {
        if self.hang.hold_at().is_some() {
            return None;
        }
        let drawn = Self::sketch_document(&self.doc, plan).ok()?;
        let at = held(self.hang.read(self.scene.body.asset(), &drawn));
        at.filter(|_| drawn.fit.ease_mm > 0.0)
    }

    /// The document is taken as that of a garment that hangs from `at`, until the
    /// edits of its plan are applied.
    pub(crate) fn service_hold(&mut self, at: HoldAt) {
        self.hang.suppose(at);
    }

    /// The edits of a plan ([`Engine::plan_sketch`], M6-T05) applied in order to the
    /// document, without an undo step.
    ///
    /// # Errors
    /// The first edit the document refuses; those before it stay applied.
    pub(crate) fn service_apply(&mut self, edits: &[Edit]) -> Result<(), crate::EditError> {
        for edit in edits {
            if let Some(applied) = self.doc.apply(edit)? {
                self.changed(applied.dirty);
            }
        }
        Ok(())
    }

    /// The five measurements of size `row` in the document (stature, arm and rise stay, as
    /// `applySize` does), without an undo step.
    pub(crate) fn service_size(&mut self, row: &SizeRow) {
        for (key, value_mm) in row.entries() {
            let edit = Edit::SetMeasurement {
                key: Measurement::from_mesh(key),
                value_mm,
            };
            match self.doc.apply(&edit) {
                Ok(Some(applied)) => self.changed(applied.dirty),
                Ok(None) => {}
                // The table of the sizes is within the limits of the measurements.
                Err(err) => tracing::error!(%err, size = row.size, "a size out of range"),
            }
        }
    }

    /// The body brought to the measurements of the document, alone: `true` if it changed (the
    /// slice is then spent).
    pub(crate) fn service_body(&mut self) -> bool {
        let revision = self.scene.body.revision();
        self.sync_body_with(false);
        self.scene.body.revision() != revision
    }

    /// The workspace of the first ease field of the body made ready, if the document has an
    /// ease and the body has no field yet (D148): a slice of its own before
    /// [`Engine::service_ease_field`], which then refits the tree instead of building it.
    /// `true` if it did anything (the slice is then spent).
    pub(crate) fn service_ease_workspace(&mut self) -> bool {
        self.doc.fit.ease_mm > 0.0 && self.scene.body.prepare_ease_workspace()
    }

    /// The ease field of the body [`Engine::service_shape`] made, if the document has an ease:
    /// the longest part of the body, in a slice of its own. `true` if it was rebuilt (the
    /// slice is then spent).
    pub(crate) fn service_ease_field(&mut self) -> bool {
        self.doc.fit.ease_mm > 0.0 && self.scene.body.refresh_ease_field()
    }

    /// The body brought to the measurements and the form of the document without its ease
    /// (M6-T05): the fit and the form in a slice, the ease and its field in the next ones
    /// ([`Engine::service_ease_field`], [`Engine::service_body`]). `true` if it changed.
    pub(crate) fn service_shape(&mut self) -> bool {
        let avatar = &self.doc.avatar;
        self.scene
            .body
            .update(&avatar.measurements, avatar.form, 0.0, None)
    }

    /// The curves and the cut alone (M6-T05), in slices of their own before the flattening:
    /// the curves within `budget_ms`, then the cut, which with a clock waits for a slice in
    /// which no curve took work. `true` once the body is cut; [`Engine::service_graph`] then
    /// flattens the pieces.
    pub(crate) fn service_cut(&mut self, clock: Option<ClockMs>, budget_ms: f64) -> bool {
        // In the pieces mode the table is not looked at, so nothing is flattened (D39).
        self.interaction.mode = Mode::Pieces;
        self.service_graph(clock, budget_ms);
        self.interaction.mode = Mode::Pattern;
        self.curves_pending == 0 && !self.cut_waits
    }

    /// One update of the graph within `budget_ms` from now (by `clock`; without one, all of
    /// it): the curves, the cut, the pieces and their flattening. What the size came out as
    /// once nothing is left to do, `None` before.
    pub(crate) fn service_graph(
        &mut self,
        clock: Option<ClockMs>,
        budget_ms: f64,
    ) -> Option<SizeOutcome> {
        self.clock = clock;
        self.graph_dirty |= std::mem::take(&mut self.pending_dirty);
        self.slice = clock.map(|now| (now(), budget_ms));
        self.update_graph();
        self.slice = None;
        // What the UI would never read: dropped here, so that nothing piles up.
        self.events.clear();
        let pattern = &self.scene.pattern;
        if self.curves_pending > 0 || pattern.pending() > 0 || !pattern.settled() {
            return None;
        }
        let state = pattern.print_state(&self.scene.pieces, &self.doc.pieces)?;
        Some(SizeOutcome {
            state,
            worst_seam_mm: pattern.worst_seam_mm(),
            seam_off: pattern.seam_off(),
            closure_short: pattern.closure_short(),
        })
    }

    /// Keeps in `out` what the print of the size needs, once [`Engine::service_graph`] has
    /// said how it came out (M5-T09): see [`PatternScene::copy_print`](crate::scene::PatternScene).
    pub(crate) fn service_print(&self, out: &mut SizePrint) {
        let _span = tracing::debug_span!("sizes_print").entered();
        self.scene.pattern.copy_print(
            &self.scene.pieces,
            &self.doc,
            self.copies(),
            (
                &self.scene.body,
                (!self.mirror_on()).then_some(&self.scene.mirror),
            ),
            out,
        );
    }
}
