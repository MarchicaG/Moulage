//! The shirt collar in the engine (M10, `docs/plans/M10-colletto.md`):
//! [`Command::SetCollar`](crate::Command::SetCollar), the only way in for the UI, since a collar
//! needs a front that opens. Where it is closed the buttons go down it in the same step of undo, and
//! what they make needless is closed as for [`Command::SetButtons`](crate::Command::SetButtons)
//! (`engine::buttons`). The chip says before the tap what the pattern would answer.
//!
//! A tap never makes a garment that can be put on into one that cannot. Buttons stop above the crotch:
//! a jumpsuit with them opens too little, and the chip refuses ([`CollarProblem::ShutOut`]) with the
//! zip down the front that would let the wearer in ([`Command::SetFrontZip`](crate::Command::SetFrontZip)),
//! where one does. Both are tried on the garment as it is now; once it is computed with them the
//! verdict is looked at again, and a tap that does not keep its word is taken back.

use super::Engine;
use super::buttons::{ButtonsStep, ForCollar};
use crate::bands::COLLAR_DEFAULT_MM;
use crate::closures::{Closure, ClosureFrom, ClosureKind};
use crate::command::Mode;
use crate::doc::Document;
use crate::edit::{Edit, EditLabel, GestureId};
use crate::event::RejectReason;
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, Mirrored};
use crate::scene::collars::COLLAR_FRONT_BUTTON_MM;
use crate::scene::entry::Verdict;
use crate::scene::pattern::{Cutting, PatternInput};
use crate::scene::{BodyScene, PieceScene};
use crate::update::{BandEdgeView, CollarChip, CollarProblem, SelectionView};
use mou_io::lang::Lang;

/// A tap for a collar that was taken back once the garment was computed with it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Refused {
    curve: CurveId,
    /// [`History::step`](crate::History::step): the document it is so in.
    step: u32,
    why: CollarProblem,
    /// It was the zip.
    zip: bool,
}

/// The garment of the document, with the copies of its pieces, as the pattern reads it to be asked
/// something of the table as it is: nothing is computed again. `context`: the revision of the settings,
/// whether the garment is symmetric, the language.
pub(super) fn trial_input<'a>(
    body: &'a BodyScene,
    pieces: &'a PieceScene,
    doc: &'a Document,
    copies: &'a Mirrored,
    (settings_revision, mirror, lang): (u32, bool, Lang),
) -> PatternInput<'a> {
    PatternInput {
        body,
        pieces,
        doc_pieces: &doc.pieces,
        doc_edges: &doc.edges,
        doc_mirrored: copies,
        settings_revision,
        active: true,
        focus: None,
        clock: None,
        budget_ms: 0.0,
        paced: false,
        hold: false,
        held: None,
        print: None,
        mirror,
        knit: doc.fabric == crate::FabricPreset::Jersey,
        lang,
    }
}

/// The zip of [`Command::SetFrontZip`](crate::Command::SetFrontZip), `mm` long.
pub(super) const fn front_zip(mm: f64) -> Closure {
    Closure {
        from: ClosureFrom::Start,
        mm: Some(mm),
        kind: ClosureKind::Zip,
    }
}

impl Engine {
    /// [`Command::SetCollar`](crate::Command::SetCollar). The gesture stays open: the facing the
    /// collar takes the place of goes in the same step.
    #[inline(never)]
    pub(super) fn set_collar(&mut self, curve: CurveId, on: bool, gesture: GestureId) {
        if self.doc.lines.curve(curve).is_none() {
            self.reject(RejectReason::UnknownId, format!("no line {}", curve.0));
            return;
        }
        // One read from a file keeps its fall.
        if self.doc.edges.bands().collar(curve).is_some() == on {
            return;
        }
        let mut buttons = false;
        // Without a pattern nothing is known of the line: the pattern will say it.
        if on && self.scene.pattern.seam_pieces().next().is_some() {
            match self.first_collar(curve) {
                Some(chip) if chip.problem.is_none() => buttons = chip.adds_buttons,
                _ => return,
            }
        }
        let mm = on.then_some(COLLAR_DEFAULT_MM);
        let edit = Edit::SetCollar { curve, mm };
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => {
                self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetCollar));
                return;
            }
        }
        if !buttons {
            return;
        }
        let collar = Some(self.for_collar(curve, false));
        let curve = CurveId::CENTRE_FRONT;
        let mm = COLLAR_FRONT_BUTTON_MM;
        for piece in self.pieces_along(curve) {
            let edge = EdgeKey { piece, curve };
            let kind = Some(CentreKind::Buttons { mm });
            if self.doc.edges.centre(edge) != kind {
                self.edit_beside(Edit::SetEdgeCentre { edge, kind }, gesture);
            }
        }
        let step = self.history.step();
        self.buttons_step = Some(ButtonsStep::new(curve, collar, gesture, step));
    }

    /// [`Command::SetBias`](crate::Command::SetBias). The gesture stays open, as for the collar.
    #[inline(never)]
    pub(super) fn set_bias(&mut self, curve: CurveId, gesture: GestureId) {
        if self.doc.lines.curve(curve).is_none() {
            self.reject(RejectReason::UnknownId, format!("no line {}", curve.0));
            return;
        }
        for edit in self.finishes_of(curve).into_iter().flatten() {
            let label = Some(EditLabel::SetBias);
            match (self.history).apply_labeled(&mut self.doc, edit, Some(gesture), label) {
                Ok(dirty) => self.changed(dirty),
                Err(err) => self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetBias)),
            }
        }
    }

    /// What takes away the collar, the facing and the waistband of the border `curve` is part of: each may
    /// be on another line of it.
    pub(super) fn finishes_of(&self, curve: CurveId) -> [Option<Edit>; 3] {
        let view = self.scene.pattern.view();
        let bands = self.doc.edges.bands();
        let beside = |edges: &[BandEdgeView]| {
            let line = |e: &&BandEdgeView| {
                let piece = view.pieces.iter().find(|p| p.id == e.piece);
                let edge = piece.and_then(|p| p.edges.get(e.edge as usize));
                edge.is_some_and(|edge| edge.curve == curve)
            };
            edges.iter().find(line).map(|e| e.band as usize)
        };
        let mm = None;
        let collar = bands.collar(curve).map(|_| curve);
        let collar = collar.or_else(|| Some(view.collars.get(beside(&view.collar_edges)?)?.curve));
        let facing = bands.facing(curve).map(|_| curve);
        let facing = facing.or_else(|| Some(view.facings.get(beside(&view.facing_edges)?)?.curve));
        let band = bands.get(curve).map(|_| curve);
        let band = band.or_else(|| Some(view.bands.get(beside(&view.band_edges)?)?.curve));
        [
            collar.map(|curve| Edit::SetCollar { curve, mm }),
            facing.map(|curve| Edit::SetFacing { curve, mm }),
            band.map(|curve| Edit::SetBand { curve, mm }),
        ]
    }

    /// [`Command::SetFrontZip`](crate::Command::SetFrontZip).
    #[inline(never)]
    pub(super) fn set_front_zip(&mut self, neck: CurveId, gesture: GestureId) {
        let Some(mm) = self.first_collar(neck).and_then(|chip| chip.zip_mm) else {
            return;
        };
        let collar = Some(self.for_collar(neck, true));
        let curve = CurveId::CENTRE_FRONT;
        // First the zip: the step takes its name.
        self.write_closure(curve, Some(front_zip(mm)), gesture);
        for piece in self.pieces_along(curve) {
            let edge = EdgeKey { piece, curve };
            let kind = Some(CentreKind::Seam);
            if self.doc.edges.centre(edge) != kind {
                self.edit_beside(Edit::SetEdgeCentre { edge, kind }, gesture);
            }
        }
        self.end_gesture(gesture);
        let step = self.history.step();
        self.buttons_step = Some(ButtonsStep::new(curve, collar, gesture, step));
    }

    fn for_collar(&self, curve: CurveId, zip: bool) -> ForCollar {
        let entry = self.scene.pattern.entry();
        let worn = entry.is_some_and(|e| e.verdict != Verdict::No);
        ForCollar { curve, zip, worn }
    }

    /// Takes back the tap that put the collar and its buttons, or the zip, once the garment is computed
    /// with them, if the front did not take them after all or the wearer cannot get in any more: nothing
    /// of its step is left, and the chip says why. `false` if they stay.
    pub(super) fn take_back_collar(
        &mut self,
        put: ForCollar,
        gesture: GestureId,
        step: u32,
    ) -> bool {
        let pattern = &self.scene.pattern;
        let mut collars = pattern.collars().collars().iter();
        let entry = pattern.entry();
        let why = if collars.any(|c| c.curve == put.curve && c.problem.is_some()) {
            CollarProblem::Buttons
        } else if put.worn && entry.is_some_and(|e| e.verdict == Verdict::No) {
            CollarProblem::ShutOut
        } else {
            return false;
        };
        if !self.history.reopen_step(step, gesture) {
            return false;
        }
        let dirty = self.history.cancel_gesture(&mut self.doc, gesture);
        self.changed(dirty);
        self.buttons_step = None;
        self.collar_refused = Some(Refused {
            curve: put.curve,
            step: self.history.step(),
            why,
            zip: put.zip,
        });
        self.collar_chip_for = None;
        true
    }

    /// The chip of the collar of the line selected, after the table is brought up to date.
    pub(super) fn refresh_collar_chip(&mut self) {
        let key = self.chip_key(None);
        if self.collar_chip_for == Some(key) {
            return;
        }
        self.collar_chip_for = Some(key);
        self.interaction.collar = self.collar_chip();
    }

    fn collar_chip(&mut self) -> Option<CollarChip> {
        if !matches!(self.interaction.mode, Mode::Lines | Mode::Pattern) {
            return None;
        }
        let curve = match self.interaction.selection? {
            SelectionView::Curve { id, .. } => id,
            SelectionView::Edge { curve, .. } => curve,
            SelectionView::Centre { .. }
            | SelectionView::Node { .. }
            | SelectionView::Piece { .. } => return None,
        };
        self.first_collar(curve)
    }

    /// What the pattern says of a collar on `curve`, and whether the wearer would still get in; or what
    /// a tap has just found out.
    fn first_collar(&mut self, curve: CurveId) -> Option<CollarChip> {
        let mirror = self.mirror_on();
        let copies = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let cutting = Cutting { copies, mirror };
        let (pattern, body) = (&mut self.scene.pattern, &self.scene.body);
        let mut chip = pattern.first_collar(curve, &self.doc.edges, body, cutting)?;
        if !chip.adds_buttons {
            return Some(chip);
        }
        let step = self.history.step();
        let refused = self.collar_refused;
        let refused = refused.filter(|r| r.curve == curve && r.step == step);
        let context = (self.settings_revision, mirror, self.lang.to_print());
        let input = trial_input(body, &self.scene.pieces, &self.doc, copies, context);
        let shut = pattern.buttons_shut_out(&input) == Some(true);
        chip.problem = match refused {
            Some(refused) if !refused.zip => Some(refused.why),
            _ => shut.then_some(CollarProblem::ShutOut),
        };
        chip.adds_buttons = chip.problem.is_none();
        let zipped = self.doc.edges.closures();
        let free = zipped.get(CurveId::CENTRE_FRONT).is_none() && refused.is_none_or(|r| !r.zip);
        if chip.problem == Some(CollarProblem::ShutOut) && free {
            chip.zip_mm = pattern.front_zip(&input);
        }
        Some(chip)
    }
}
