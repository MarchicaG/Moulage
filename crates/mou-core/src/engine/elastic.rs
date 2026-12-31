//! The elastic in the engine (M11, `docs/plans/M11-elastico.md`):
//! [`Command::SetElastic`](crate::Command::SetElastic), the only way in for the UI. With an elastic the
//! wearer gets in through its border, a waist or the end of the sleeves or of the legs, so the tap takes
//! off, in the same step of undo, what else opens it or is sewn to it: a zip or a fly, a slit, buttons or
//! a centre left open, a waistband, a facing, a cuff (its line comes back down), a flounce.
//! `losses.elastic` says it before.
//!
//! A tap never makes a garment that can be put on into one that cannot. Whether the pieces have the room
//! to open is known only once they are opened: the garment is looked at again when it is computed, and a
//! tap whose elastic is refused is taken back whole, zip and all; the chip then says why. What writes the
//! document or takes the garment out before then waits for it ([`Engine::settle_elastic`]).
//!
//! The other way round it is the same: a zip put on a garment with an elastic takes its place, and what
//! the garment is without it is known once it is computed. Where the wearer cannot get in any more the zip
//! becomes the one the check asks for, in the step of the tap; where there is none on that seam the tap is
//! taken back, and the chip of the zip says why.

use super::Engine;
use crate::bands::stepped_elastic;
use crate::command::{Command, Mode, PointerRole};

use crate::edit::{Dirty, Edit, EditLabel, GestureId};
use crate::event::RejectReason;
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, Edges};
use crate::scene::elastics::ElasticAt;
use crate::scene::entry::Verdict;
use crate::scene::pattern::{Cutting, ElasticWay};
use crate::update::{ElasticChip, ElasticProblem, SelectionView};

/// An elastic just put, or a zip in the place of one, whose garment is still to be computed.
#[derive(Clone, Copy, Debug)]
struct Put {
    zip: bool,
    curve: CurveId,
    gesture: GestureId,
    /// [`History::step`](crate::History::step) of the command.
    step: u32,
    /// The garment could be put on before.
    worn: bool,
}

/// A tap that was taken back.
#[derive(Clone, Copy, Debug)]
struct Refused {
    curve: CurveId,
    /// The document it is so in.
    step: u32,
    why: ElasticProblem,
}

/// The elastic just put, and what the border it goes on has.
#[derive(Default)]
pub(super) struct ElasticTap {
    put: Option<Put>,
    refused: Option<Refused>,
    /// The seam and the document of a zip taken back.
    refused_zip: Option<(CurveId, u32)>,
    pub(super) way: ElasticWay,
}

impl Engine {
    /// [`Command::SetElastic`](crate::Command::SetElastic). The gesture stays open: a drag of the width
    /// goes on in the same step.
    #[inline(never)]
    pub(super) fn set_elastic(&mut self, curve: CurveId, mm: Option<f64>, gesture: GestureId) {
        if self.doc.lines.curve(curve).is_none() {
            self.reject(RejectReason::UnknownId, format!("no line {}", curve.0));
            return;
        }
        let bands = self.doc.edges.bands();
        let new = mm.is_some() && bands.elastic(curve).is_none();
        // Without a pattern nothing is known of the line: the pattern will say it.
        let known = new && self.scene.pattern.seam_pieces().next().is_some();
        if known {
            let taken = |chip: ElasticChip| chip.curve != curve || chip.problem.is_some();
            if self.first_elastic(curve).is_none_or(taken) {
                return;
            }
        }
        let mm = mm.map(stepped_elastic);
        let edit = Edit::SetElastic { curve, mm };
        match self.history.apply(&mut self.doc, edit, Some(gesture)) {
            Ok(dirty) => self.changed(dirty),
            Err(err) => {
                self.reject(err.into(), format!("{err}: {:?}", EditLabel::SetElastic));
                return;
            }
        }
        if !known {
            return;
        }
        let way = std::mem::take(&mut self.elastic.way);
        for &zip in &way.zips {
            self.take_zip(zip, gesture);
        }
        for &curve in &way.slits {
            self.edit_beside(Edit::SetSlit { curve, slit: None }, gesture);
        }
        for centre in way.sewn() {
            for piece in self.pieces_along(centre) {
                let curve = centre;
                let edge = EdgeKey { piece, curve };
                if opens(&self.doc.edges, edge) {
                    let kind = Some(CentreKind::Seam);
                    self.edit_beside(Edit::SetEdgeCentre { edge, kind }, gesture);
                }
            }
        }
        for &curve in &way.lines {
            let (mm, flounce) = (None, None);
            let bands = self.doc.edges.bands();
            let on = [
                bands.get(curve).map(|_| Edit::SetBand { curve, mm }),
                bands.facing(curve).map(|_| Edit::SetFacing { curve, mm }),
                (self.doc.edges.flounces().one())
                    .filter(|f| f.on == curve)
                    .map(|_| Edit::SetFlounce { curve, flounce }),
            ];
            for edit in on.into_iter().flatten() {
                self.edit_beside(edit, gesture);
            }
            if self.doc.edges.bands().cuff(curve).is_some() {
                self.set_cuff(curve, None, gesture);
                self.settle_cuff();
            }
        }
        self.elastic.way = way;
        let entry = self.scene.pattern.entry();
        self.elastic.put = Some(Put {
            zip: false,
            curve,
            gesture,
            step: self.history.step(),
            worn: entry.is_some_and(|e| e.verdict != Verdict::No),
        });
    }

    /// Looks at the elastic just put, once the garment is computed with it: takes the tap back if the
    /// pieces refuse it, or if the wearer cannot get in any more. `true` if the document changed.
    pub(super) fn take_back_elastic(&mut self) -> bool {
        let Some(put) = self.elastic.put else {
            return false;
        };
        // While the finger that put it drags the width, the step goes on with it.
        let open = self.history.open_gesture() == Some(put.gesture);
        // Undone, it is looked at when it is done again.
        let there = self.history.step() == put.step;
        if open || !there || !self.scene.pattern.settled() {
            return false;
        }
        self.elastic.put = None;
        if put.zip {
            return self.look_at_zip(put);
        }
        let pattern = &self.scene.pattern;
        let mut own = pattern.bands().elastics().iter();
        let own = own.find(|e| e.band.curve == put.curve);
        let shut = put.worn && (pattern.entry()).is_some_and(|e| e.verdict == Verdict::No);
        let why = match own.map(|e| e.problem) {
            Some(Some(why)) => why,
            Some(None) if !shut => return false,
            Some(None) => ElasticProblem::NoRoom,
            None => ElasticProblem::NotHere,
        };
        if !self.history.reopen_step(put.step, put.gesture) {
            return false;
        }
        self.cancel_gesture(put.gesture);
        self.elastic.refused = Some(Refused {
            curve: put.curve,
            step: self.history.step(),
            why,
        });
        self.elastic_chip_for = None;
        true
    }

    /// Whether the garment has an elastic the wearer gets in through, asked before a zip is put.
    pub(super) fn worn_with_elastic(&self) -> bool {
        let mut own = self.scene.pattern.bands().elastics().iter();
        let entry = self.scene.pattern.entry();
        own.any(|e| e.problem.is_none()) && entry.is_some_and(|e| e.verdict != Verdict::No)
    }

    /// The zip of `gesture`, just put on `curve` of a garment [worn](Engine::worn_with_elastic) with an
    /// elastic, is looked at once the garment is computed with it.
    pub(super) fn watch_zip(&mut self, curve: CurveId, gesture: GestureId) {
        self.elastic.put = Some(Put {
            zip: true,
            curve,
            gesture,
            step: self.history.step(),
            worn: true,
        });
    }

    /// Whether a zip on `curve` of this document was taken back: it lets nobody in.
    pub(super) fn zip_refused(&self, curve: CurveId) -> bool {
        self.elastic.refused_zip == Some((curve, self.history.step()))
    }

    /// Makes the zip just put as long as the check asks, or takes it back: see the [module docs](self).
    /// `true` if the document changed.
    fn look_at_zip(&mut self, put: Put) -> bool {
        let entry = self.scene.pattern.entry();
        if !entry.is_some_and(|e| e.verdict == Verdict::No) {
            return false;
        }
        let longer = self.zips_of_remedy(put.curve, false);
        if !self.history.reopen_step(put.step, put.gesture) {
            return false;
        }
        if longer.is_empty() {
            self.cancel_gesture(put.gesture);
            self.elastic.refused_zip = Some((put.curve, self.history.step()));
        } else {
            for (of, closure) in longer {
                self.write_closure(of, Some(closure), put.gesture);
            }
            self.end_gesture(put.gesture);
        }
        self.zip_chip_for = None;
        true
    }

    /// Whether `cmd` is to find the elastic just put looked at.
    pub(super) fn waits_for_elastic(&self, cmd: &Command) -> bool {
        let looks = match cmd {
            // Not to undo what was before the tap.
            Command::Undo {} | Command::Redo {} => false,
            Command::Pointer { role, .. } => *role == PointerRole::Tool && super::ends_cuff(cmd),
            cmd => super::ends_cuff(cmd),
        };
        let put = self.elastic.put.filter(|_| looks);
        put.is_some_and(|put| put.step == self.history.step())
            && self.history.open_gesture().is_none()
            && !self.tool_gesture_open()
    }

    /// Computes the garment with the elastic just put, with no cap, for a command that cannot wait for
    /// the graph: a refused one is taken back before anything goes on top of its step.
    #[cold]
    #[inline(never)]
    pub(super) fn settle_elastic(&mut self) {
        let _span = tracing::info_span!("settle_elastic").entered();
        let clock = self.clock.take();
        let mut dirty = Dirty::default();
        for _ in 0..super::SETTLE_MAX_UPDATES {
            let new = std::mem::take(&mut self.pending_dirty);
            dirty |= new;
            self.graph_dirty |= new;
            self.update_graph();
            let left = self.curves_pending() > 0 || self.pattern_pending() > 0;
            if self.elastic.put.is_none() || !left {
                break;
            }
        }
        self.clock = clock;
        // What the caller of the commands is told of.
        self.pending_dirty |= dirty;
    }

    /// The chip of the elastic of the line selected, after the table is brought up to date.
    pub(super) fn refresh_elastic_chip(&mut self) {
        let key = self.chip_key(None);
        if self.elastic_chip_for == Some(key) {
            return;
        }
        self.elastic_chip_for = Some(key);
        self.interaction.elastic = self.elastic_chip();
    }

    fn elastic_chip(&mut self) -> Option<ElasticChip> {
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
        self.first_elastic(curve)
    }

    /// The elastic of the border `curve` is part of, there or not yet, with what is on that border in
    /// [`ElasticTap::way`]; `None` if it is part of none, but for one of the document that is refused.
    fn first_elastic(&mut self, curve: CurveId) -> Option<ElasticChip> {
        let mirror = self.mirror_on();
        let copies = if mirror {
            &self.copies
        } else {
            &self.doc.mirrored
        };
        let cutting = Cutting { copies, mirror };
        let way = &mut self.elastic.way;
        let bands = self.doc.edges.bands();
        let on = (self.scene.pattern).elastic_way(curve, &self.doc.edges, cutting, way);
        let mut own = way.lines.iter().copied();
        let own = own.find(|&line| bands.elastic(line).is_some());
        let own = own.or(bands.elastic(curve).map(|_| curve));
        // One that is refused where it is: with the widths it was put with.
        let shown = || {
            let mut set = self.scene.pattern.bands().elastics().iter();
            let shown = set.find(|e| Some(e.band.curve) == own);
            shown.map_or(ElasticAt::Waist, |e| e.at)
        };
        let at = on.or_else(|| own.map(|_| shown()))?;
        let [min_mm, most_mm] = at.widths_mm();
        let step = self.history.step();
        let refused = self.elastic.refused.filter(|r| r.step == step);
        let refused = refused.filter(|r| way.lines.contains(&r.curve));
        Some(ElasticChip {
            curve: own.unwrap_or(curve),
            at,
            min_mm,
            most_mm,
            problem: refused.map(|r| r.why),
        })
    }
}

/// Whether the centre `edge` is left open, with buttons or without.
pub(super) fn opens(edges: &Edges, edge: EdgeKey) -> bool {
    let kind = edges.centre(edge);
    kind.is_some_and(|kind| kind == CentreKind::Open || kind.button_mm().is_some())
}
