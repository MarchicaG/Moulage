//! The flounce of the garment in the engine (M8, `docs/plans/M8-volant.md`):
//! [`Command::SetFlounce`](crate::Command::SetFlounce), which checks what
//! [`Edit::SetFlounce`](crate::Edit::SetFlounce) leaves to it: that the line exists, and that no
//! other has one. The chip says before the tap what the pattern would answer.

use super::Engine;
use crate::command::Mode;
use crate::edit::{Edit, EditLabel, GestureId};
use crate::event::RejectReason;
use crate::flounces::FlounceSpec;
use crate::lines::CurveId;
use crate::scene::pattern::Cutting;
use crate::update::{FlounceChip, FlounceProblem, SelectionView};

impl Engine {
    /// [`Command::SetFlounce`](crate::Command::SetFlounce).
    #[inline(never)]
    pub(super) fn set_flounce(
        &mut self,
        curve: CurveId,
        flounce: Option<FlounceSpec>,
        gesture: GestureId,
    ) {
        let own = self.doc.edges.flounces().one();
        if flounce.is_some() {
            if !self.doc.has_line(curve) {
                self.reject(RejectReason::UnknownId, format!("no line {}", curve.0));
                return;
            }
            // One on a line that is gone gives way, and so does one nothing shows: nobody could
            // take it away.
            let shown = |on| self.doc.has_line(on) && !self.scene.pattern.flounce_hidden(on);
            if let Some(own) = own.filter(|own| own.on != curve && shown(own.on)) {
                let detail = format!("line {} has the flounce", own.on.0);
                self.reject(RejectReason::OneFlounce, detail);
                return;
            }
            // A collar and a cuff stay: the chip says to take them away first.
            let new = own.is_none_or(|own| own.on != curve);
            if new
                && self
                    .first_flounce(curve)
                    .is_some_and(|c| c.problem.is_some_and(stays))
            {
                return;
            }
        } else if own.is_none_or(|own| own.on != curve) {
            return;
        }
        let flounce = flounce.map(FlounceSpec::stepped);
        let edit = Edit::SetFlounce { curve, flounce };
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetFlounce)),
        }
    }

    /// The chip "Volant" of the line selected, after the table is brought up to date.
    pub(super) fn refresh_flounce_chip(&mut self) {
        let key = self.chip_key(None);
        if self.flounce_chip_for == Some(key) {
            return;
        }
        self.flounce_chip_for = Some(key);
        self.interaction.flounce = self.flounce_chip();
    }

    fn flounce_chip(&mut self) -> Option<FlounceChip> {
        if !matches!(self.interaction.mode, Mode::Lines | Mode::Pattern)
            || self.scene.pattern.flounces().held().is_some()
        {
            return None;
        }
        let curve = match self.interaction.selection? {
            SelectionView::Curve { id, .. } => id,
            SelectionView::Centre { curve } | SelectionView::Edge { curve, .. } => curve,
            SelectionView::Node { .. } | SelectionView::Piece { .. } => return None,
        };
        self.first_flounce(curve)
    }

    fn first_flounce(&mut self, curve: CurveId) -> Option<FlounceChip> {
        let mirror = self.mirror_on();
        let copies = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let cutting = Cutting { copies, mirror };
        let pattern = &mut self.scene.pattern;
        pattern.first_flounce(curve, &self.doc.edges, cutting)
    }
}

/// Whether what is in the way of a flounce would go off the pattern with it.
const fn stays(why: FlounceProblem) -> bool {
    matches!(why, FlounceProblem::Collar | FlounceProblem::Cuff)
}
