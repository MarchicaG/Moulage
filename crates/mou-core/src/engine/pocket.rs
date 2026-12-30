//! The pockets in the side seams in the engine (M8, `docs/plans/M8-tasche.md`): the chip "Tasca"
//! of the seam selected, and [`Command::SetPocket`](crate::Command::SetPocket). On the model of
//! [`engine::slit`](super::slit), without a gesture: a pocket has one size.

use super::Engine;
use crate::closures::Pocket;
use crate::edit::{Edit, EditLabel, GestureId};
use crate::event::RejectReason;
use crate::lines::CurveId;
use crate::scene::Scene;
use crate::scene::closures::pockets::SeamPocket;
use crate::scene::pattern::Cutting;
use crate::update::PocketChip;

impl Engine {
    /// [`Command::SetPocket`](crate::Command::SetPocket).
    #[inline(never)]
    pub(super) fn set_pocket(&mut self, curve: CurveId, on: bool, gesture: GestureId) {
        let curve = self.pocket_line(curve);
        let has = self.doc.edges.closures().pocket(curve).is_some();
        if on == has {
            return;
        }
        if on {
            let Some(first) = self.first_pocket(curve) else {
                self.reject(RejectReason::UnknownId, format!("no pocket on {}", curve.0));
                return;
            };
            if first.problem.is_none() {
                self.write_pocket(curve, Some(first.asked), gesture);
            }
        } else {
            self.write_pocket(curve, None, gesture);
        }
        self.end_gesture(gesture);
    }

    /// The pocket a tap would put on `curve`; `None` where none is offered.
    pub(super) fn first_pocket(&mut self, curve: CurveId) -> Option<SeamPocket> {
        let mirror = self.mirror_on();
        let copies = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let cutting = Cutting { copies, mirror };
        let Scene { pattern, body, .. } = &mut self.scene;
        pattern.first_pocket(curve, body, cutting)
    }

    /// The line of the side `curve` is of that has its pocket, or would take it: the side of the
    /// trousers is two lines, and a tap on either is for the same pocket.
    fn pocket_line(&mut self, curve: CurveId) -> CurveId {
        if self.doc.edges.closures().pocket(curve).is_some() {
            return curve;
        }
        let Some(line) = self.first_pocket(curve).map(|p| p.line) else {
            return curve;
        };
        let (set, _) = self.scene.pattern.pockets();
        let own = set.pockets.iter().find(|p| p.line == line);
        own.map_or(line, |p| p.curve)
    }

    fn write_pocket(&mut self, curve: CurveId, pocket: Option<Pocket>, gesture: GestureId) {
        let edit = Edit::SetPocket { curve, pocket };
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetPocket)),
        }
    }

    /// The chip "Tasca" of the seam selected, after the table is brought up to date.
    pub(super) fn refresh_pocket_chip(&mut self) {
        let key = self.chip_key(None);
        if self.pocket_chip_for == Some(key) {
            return;
        }
        self.pocket_chip_for = Some(key);
        self.interaction.pocket = self.pocket_chip();
    }

    fn pocket_chip(&mut self) -> Option<PocketChip> {
        let curve = self.chip_curve()?;
        let curve = self.pocket_line(curve);
        let on = self.doc.edges.closures().pocket(curve).is_some();
        let (set, _) = self.scene.pattern.pockets();
        let own = set.pockets.iter().find(|p| p.curve == curve).copied();
        let of = match own.filter(|_| on) {
            Some(own) => own,
            None => self.first_pocket(curve)?,
        };
        Some(PocketChip {
            curve,
            on,
            problem: of.problem,
        })
    }
}
