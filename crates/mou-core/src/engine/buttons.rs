//! The buttons down a centre in the engine (M8, `docs/plans/M8-bottoni.md`):
//! [`Command::SetButtons`](crate::Command::SetButtons).
//!
//! # One way in
//!
//! Buttons from border to border let the wearer in by themselves, and a garment opens in one
//! place. So the first time a centre is buttoned, as soon as the table says that they are enough
//! ([`SpareOpening`](crate::update::SpareOpening)), the same step of undo:
//!
//! - sews the other centre, if it was left open: nothing closed it, it was only there to put the
//!   garment on;
//! - takes away a zip that the waistband, which now opens at the buttons, keeps shut at the top,
//!   and its seam is sewn whole.
//!
//! Any other zip stays, and the view says that it is not needed: the file does not know who chose
//! it, and it still works. [`InteractionView::buttons`](crate::update::InteractionView) says what
//! was done.
//!
//! # Never the wearer out
//!
//! Buttons stop above the crotch, and take the place of the opening the program found by itself (D116):
//! a garment that can be put on now may be one that cannot with them. The garment is asked before the
//! tap ([`Engine::buttons_shut`]), and then the tap does nothing and
//! [`InteractionView::buttons_shut`](crate::update::InteractionView) says where a zip goes instead. A
//! centre is laid straight for its buttons, so once the garment is computed with them it is looked at
//! again, and buttons that do not keep the word are taken back whole.

use super::Engine;
use super::losses::FIRST_BUTTON_MM;
use crate::edit::{Edit, GestureId};
use crate::event::RejectReason;
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, PieceId};
use crate::scene::entry::Verdict;
use crate::scene::pattern::Put;
use crate::scene::pieces::{CENTRE_BACK_BIT, CENTRE_FRONT_BIT};
use crate::update::{ButtonsNote, ButtonsShut, SelectionView, SpareKind};

/// What a tap for a collar put on a front that was closed ([`super::collar`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ForCollar {
    /// The neckline.
    pub curve: CurveId,
    /// The zip that lets the wearer in, without the collar; `false`: the collar and its buttons.
    pub zip: bool,
    /// The garment could be put on before.
    pub worn: bool,
}

/// Buttons just put, by themselves or with a collar, whose garment is still to be computed, or what they closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ButtonsStep {
    curve: CurveId,
    gesture: GestureId,
    /// [`History::step`](crate::History::step) of the command.
    step: u32,
    /// The collar they were put for: where it cannot be they go too.
    collar: Option<ForCollar>,
    /// The garment could be put on before them.
    worn: bool,
    /// What was closed, once the table was computed.
    note: Option<ButtonsNote>,
    looked: bool,
}

impl ButtonsStep {
    /// The buttons just put on the centre `curve`, in step `step` of `gesture`, for a `collar` if any,
    /// which looks by itself at whether the wearer still gets in.
    pub fn new(curve: CurveId, collar: Option<ForCollar>, gesture: GestureId, step: u32) -> Self {
        Self {
            curve,
            gesture,
            step,
            collar,
            worn: false,
            note: None,
            looked: false,
        }
    }
}

/// Buttons that were taken back once the garment was computed with them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ButtonsRefused {
    curve: CurveId,
    /// [`History::step`](crate::History::step): the document it is so in.
    step: u32,
}

impl Engine {
    /// The pieces along the centre `curve`, in the order of the document.
    pub(super) fn pieces_along(&self, curve: CurveId) -> Vec<PieceId> {
        let bit = match curve {
            CurveId::CENTRE_FRONT => CENTRE_FRONT_BIT,
            CurveId::CENTRE_BACK => CENTRE_BACK_BIT,
            _ => 0,
        };
        let along = |id: &PieceId| self.scene.pieces.centres(*id) & bit != 0;
        let pieces = self.doc.pieces.iter().map(|p| p.id);
        pieces.filter(along).collect()
    }

    /// [`Command::SetButtons`](crate::Command::SetButtons).
    #[inline(never)]
    pub(super) fn set_buttons(&mut self, curve: CurveId, mm: Option<u8>, gesture: GestureId) {
        let pieces = self.pieces_along(curve);
        if pieces.is_empty() {
            let detail = format!("no piece along the centre {}", curve.0);
            self.reject(RejectReason::UnknownId, detail);
            return;
        }
        let kind = mm.map(|mm| CentreKind::Buttons { mm });
        let mut centres = self.doc.edges.centres();
        // Another diameter is no new opening: what the user left open since stays.
        let first = !centres.any(|(at, kind)| at.curve == curve && kind.button_mm().is_some());
        drop(centres);
        if first && kind.is_some() && self.buttons_shut(curve) {
            return;
        }
        let worn = self.worn();
        let before = self.history.step();
        for piece in pieces {
            let edge = EdgeKey { piece, curve };
            let now = self.doc.edges.centre(edge);
            let buttoned = now.and_then(CentreKind::button_mm).is_some();
            if now == kind || kind.is_none() && !buttoned {
                continue;
            }
            // A centre under the crotch had no buttons but a seam, and its default is the fold,
            // where it cannot lie.
            let sewn = kind.is_none() && self.scene.pattern.unbuttoned(piece, curve);
            let kind = if sewn { Some(CentreKind::Seam) } else { kind };
            let edit = Edit::SetEdgeCentre { edge, kind };
            match self.history.apply(&mut self.doc, edit, Some(gesture)) {
                Ok(dirty) => self.changed(dirty),
                Err(err) => {
                    self.reject(err.into(), format!("{err}: piece {}", piece.0));
                    break;
                }
            }
        }
        // A tap: the step is complete.
        self.end_gesture(gesture);
        let step = self.history.step();
        let new = first && kind.is_some() && step != before;
        self.buttons_step = new.then(|| ButtonsStep {
            worn,
            ..ButtonsStep::new(curve, None, gesture, step)
        });
    }

    /// Whether it is known that the garment on the table can be put on.
    pub(super) fn worn(&self) -> bool {
        let entry = self.scene.pattern.entry();
        entry.is_some_and(|e| e.verdict.lets_in())
    }

    /// Whether the garment, that can be put on now, no more could with buttons down the centre `curve`.
    fn buttons_shut(&mut self, curve: CurveId) -> bool {
        let step = self.history.step();
        let refused = |r: &ButtonsRefused| (r.curve, r.step) == (curve, step);
        self.buttons_refused.as_ref().is_some_and(refused)
            || self.buttons_shut_with(curve, None) == Some(true)
    }

    /// The same with a zip on the centre `zip` too; `None` where that cannot be said.
    fn buttons_shut_with(&mut self, curve: CurveId, zip: Option<CurveId>) -> Option<bool> {
        if !self.worn() || !self.scene.pattern.settled() {
            return None;
        }
        let zip = match zip {
            Some(zip) => {
                let tap = self.first_zip(zip, self.zip_makes_fly(zip))?;
                tap.first.problem.is_none().then_some(())?;
                Some((zip, tap.closure()))
            }
            None => None,
        };
        let tried = self.try_put(Put::Buttons(curve, FIRST_BUTTON_MM), |edges| {
            if let Some((zip, closure)) = zip {
                edges.set_closure(zip, Some(closure));
            }
        });
        Some(tried.shut_out)
    }

    /// What is said of the buttons of the centre selected before the tap, if they would shut the wearer
    /// out.
    pub(super) fn buttons_chip(&mut self) -> Option<ButtonsShut> {
        let (SelectionView::Edge { curve, .. } | SelectionView::Centre { curve }) =
            self.interaction.selection?
        else {
            return None;
        };
        let buttoned =
            |(at, kind): (EdgeKey, CentreKind)| at.curve == curve && kind.button_mm().is_some();
        if !curve.is_centre() || self.doc.edges.centres().any(buttoned) || !self.buttons_shut(curve)
        {
            return None;
        }
        let zipped = self.doc.edges.closures().get(curve).is_some();
        let zip = match self.found_centre() {
            _ if zipped => Some(curve),
            // The zip takes the place of the opening found.
            Some(own) if own == curve => Some(curve),
            Some(other) => {
                let lets_in = self.buttons_shut_with(curve, Some(other)) == Some(false);
                lets_in.then_some(other)
            }
            None => None,
        };
        Some(ButtonsShut { curve, zip })
    }

    /// Takes back the buttons `own` if the garment computed with them, that could be put on before, no
    /// more can: nothing of their step is left. `false` if they stay.
    fn take_back_buttons(&mut self, own: ButtonsStep) -> bool {
        let entry = self.scene.pattern.entry();
        let shut = own.worn && entry.is_some_and(|e| e.verdict == Verdict::No);
        if !shut || !self.history.reopen_step(own.step, own.gesture) {
            return false;
        }
        let dirty = self.history.cancel_gesture(&mut self.doc, own.gesture);
        self.changed(dirty);
        self.buttons_step = None;
        self.buttons_refused = Some(ButtonsRefused {
            curve: own.curve,
            step: self.history.step(),
        });
        self.losses.forget();
        true
    }

    /// Closes what the buttons just put make needless, once the table is computed, in their step
    /// of undo; see the [module docs](self). `true` if the document changed.
    pub(super) fn close_beside_buttons(&mut self) -> bool {
        let Some(own) = self.buttons_step else {
            self.interaction.buttons = None;
            return false;
        };
        let last = self.history.step() == own.step;
        self.interaction.buttons = own.note.filter(|_| last);
        // A tap on a collar goes on after its buttons, with what is in the same step.
        let open = self.history.open_gesture() == Some(own.gesture);
        if own.looked || open || !last || !self.scene.pattern.settled() || self.history.can_redo() {
            return false;
        }
        self.buttons_step = Some(ButtonsStep {
            looked: true,
            ..own
        });
        if let Some(put) = own.collar {
            if self.take_back_collar(put, own.gesture, own.step) {
                return true;
            }
            if put.zip {
                return false;
            }
        } else if self.take_back_buttons(own) {
            return true;
        }
        let other = if own.curve == CurveId::CENTRE_FRONT {
            CurveId::CENTRE_BACK
        } else {
            CurveId::CENTRE_FRONT
        };
        let spare = &self.scene.pattern.view().spare_openings;
        let open = spare
            .iter()
            .any(|s| s.kind == SpareKind::Open && s.curve == other);
        let shut = spare.iter().filter(|s| s.kind == SpareKind::ZipShut);
        let shut: Vec<_> = shut.map(|s| (s.curve, s.place)).collect();
        if !open && shut.is_empty() || !self.history.reopen_step(own.step, own.gesture) {
            return false;
        }
        if open {
            let centres = self.doc.edges.centres();
            let open = centres.filter(|(at, kind)| at.curve == other && *kind == CentreKind::Open);
            let open: Vec<EdgeKey> = open.map(|(at, _)| at).collect();
            for edge in open {
                let kind = Some(CentreKind::Seam);
                self.edit_beside(Edit::SetEdgeCentre { edge, kind }, own.gesture);
            }
        }
        for &(curve, _) in &shut {
            self.take_zip(curve, own.gesture);
        }
        self.end_gesture(own.gesture);
        let note = ButtonsNote {
            curve: own.curve,
            sewn: open,
            zip: shut.first().map(|(_, place)| *place),
        };
        self.buttons_step = Some(ButtonsStep {
            note: Some(note),
            looked: true,
            ..own
        });
        self.interaction.buttons = Some(note);
        true
    }

    pub(super) fn edit_beside(&mut self, edit: Edit, gesture: GestureId) {
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => self.reject(err.into(), format!("{err}: beside the buttons")),
        }
    }
}
