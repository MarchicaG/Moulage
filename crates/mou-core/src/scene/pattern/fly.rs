//! The fly of the garment on the table (M8): found at every finish right after the zips, for the
//! bands start at it; cut last, when the margins are known. What a fly is, and which front it is on,
//! is in [`scene::fly`](crate::scene::fly).

use glam::DVec2;
use mou_pattern::allowance::{AllowanceWorkspace, Wide};
use mou_pattern::fly::{FLY_SHIELD_MM, FLY_WIDTH_MM, FlyWorkspace};
use mou_pattern::seams::SeamTable;

use super::zip_lines::{Cutting, closure_pieces};
use super::{PatternInput, PatternScene, blank_extra, narrow, push_points, slits, to_u32};
use crate::closures::{Closure, ClosureKind, Closures};
use crate::lines::CurveId;
use crate::refs::RefLineKey;
use crate::scene::body::BodyScene;
use crate::scene::closures::{ClosurePiece, ClosureSet, ClosureWork, along_edge, resolve};
use crate::scene::fly::{FLY_PAST_MM, FlyPart, FlySet, GarmentFly, seat, straight_mm};
use crate::update::{
    ClosureNote, ExtraKind, FlyProblem, FlyView, SewingStepKind, SewingStepView, Span,
};

/// The flies as last found, the next ones, and the buffers that find them.
#[derive(Default)]
pub(super) struct FlyState {
    pub set: FlySet,
    next: FlySet,
    /// The closures of the document, the zip of the fly shorter.
    shorter: Closures,
    /// What a fly not in the document yet would be.
    pub(super) trial: Trial,
    shape: FlyWorkspace,
    cut: AllowanceWorkspace,
}

#[derive(Default)]
pub(super) struct Trial {
    doc: Closures,
    pub set: ClosureSet,
    flies: FlySet,
}

pub(super) fn waist_y(body: &BodyScene) -> f64 {
    slits::line_height(body, RefLineKey::Waist)
}

impl FlyState {
    /// The flies on the closures of this finish: not cut yet.
    pub fn found(&self) -> &FlySet {
        &self.next
    }

    /// Those on the table, as last cut.
    pub fn shown(&self) -> &FlySet {
        &self.set
    }

    /// Where the centre bends before the end of a fly of `next`, the closures of `doc` just
    /// resolved, its zip stops where it is still straight ([`ClosureNote::Moved`]): the facing
    /// could not be sewn farther down.
    pub fn hold_straight<'a>(
        &mut self,
        doc: &Closures,
        table: &SeamTable,
        (mirror, waist): (bool, f64),
        piece: &impl Fn(u32) -> Option<ClosurePiece<'a>>,
        ws: &mut ClosureWork,
        next: &mut ClosureSet,
    ) {
        let is_fly = |c: &Closure| c.kind == ClosureKind::Fly;
        let mut all = (0..).zip(&next.closures);
        let Some((k, own)) = all.find(|(_, c)| is_fly(&c.asked) && c.problem.is_none()) else {
            return;
        };
        let (curve, asked) = (own.curve, own.asked);
        let mm = seat(next, k, piece, waist)
            .ok()
            .and_then(|seat| straight_mm(&seat, piece(seat.piece)?.outline));
        let Some(mm) = mm else { return };
        self.shorter.copy_from(doc);
        let mm = Some(mm);
        self.shorter.set(curve, Some(Closure { mm, ..asked }));
        resolve(&self.shorter, table, mirror, piece, ws, next);
        if let Some(own) = next.closures.iter_mut().find(|c| c.curve == curve) {
            own.asked = asked;
            own.note = own.note.or(Some(ClosureNote::Moved));
        }
    }
}

impl PatternScene {
    /// Why `fly`, put on `curve` of a garment with the closures `doc`, would be a plain zip; `None`
    /// if it holds. Nothing changes.
    pub(crate) fn fly_problem(
        &mut self,
        (curve, fly): (CurveId, Closure),
        doc: &Closures,
        cutting: Cutting<'_>,
        body: &BodyScene,
    ) -> Option<FlyProblem> {
        self.try_closure((curve, fly), doc, cutting, body);
        let piece = closure_pieces(&self.slots, &self.seam_slot, cutting.copies);
        let state = &mut self.flies;
        let mut trial = std::mem::take(&mut state.trial);
        let Trial { set, flies, .. } = &mut trial;
        flies.resolve(set, &piece, waist_y(body), &mut state.shape);
        let of = |k: u32| set.closures.get(k as usize).map(|c| c.curve);
        let mut found = flies.flies().iter();
        let found = found.find(|f| of(f.closure) == Some(curve));
        // No fly at all: its zip does not hold.
        let problem = found.map_or(Some(FlyProblem::Shape), |f| f.problem);
        state.trial = trial;
        problem
    }

    /// Puts in the closures of the trial those of `doc` with `closure` on `curve`. Nothing changes.
    pub(super) fn try_closure(
        &mut self,
        (curve, closure): (CurveId, Closure),
        doc: &Closures,
        cutting: Cutting<'_>,
        body: &BodyScene,
    ) {
        let piece = closure_pieces(&self.slots, &self.seam_slot, cutting.copies);
        let (table, ws, state) = (&self.seam_table, &mut self.closure_ws, &mut self.flies);
        let on = (cutting.mirror, waist_y(body));
        let mut trial = std::mem::take(&mut state.trial);
        trial.doc.copy_from(doc);
        trial.doc.set(curve, Some(closure));
        resolve(&trial.doc, table, on.0, &piece, ws, &mut trial.set);
        state.hold_straight(&trial.doc, table, on, &piece, ws, &mut trial.set);
        state.trial = trial;
    }

    /// Finds the flies on the closures just resolved, and the shape of their pieces.
    pub(super) fn find_flies(&mut self, input: &PatternInput<'_>) {
        let state = &mut self.flies;
        let fly = |c: &crate::scene::SeamClosure| c.asked.kind == ClosureKind::Fly;
        if !self.closures.closures.iter().any(fly) {
            state.next.clear();
            return;
        }
        let piece = closure_pieces(&self.slots, &self.seam_slot, input.doc_mirrored);
        let waist = waist_y(input.body);
        let ws = &mut state.shape;
        state.next.resolve(&self.closures, &piece, waist, ws);
    }

    /// Where the user chose a margin too narrow for a fly, that along it and a little more is what
    /// it takes. After [`PatternScene::find_slits`], before the cut lines.
    pub(super) fn widen_flies(&mut self) {
        for fly in self.flies.next.held() {
            for e in self.closures.edges_of(fly.closure) {
                let (Some([a, b]), true) = (e.open_mm, e.margin_mm < fly.margin_mm) else {
                    continue;
                };
                let slot = self.seam_slot.get(e.piece as usize);
                let Some(slot) = slot.and_then(|&i| self.slots.get_mut(i as usize)) else {
                    continue;
                };
                let fin = &mut slot.fin;
                let len = fin.opened.edges.get(e.edge as usize).map(|e| e.len_mm);
                let Some(len) = len else { continue };
                let down = e.chain_mm[0] <= e.chain_mm[1];
                fin.next_wide.push(Wide {
                    edge: e.edge,
                    span_mm: if down {
                        [a, (b + FLY_PAST_MM).min(len)]
                    } else {
                        [(a - FLY_PAST_MM).max(0.0), b]
                    },
                    width: fly.margin_mm,
                    open_mm: [0.0; 2],
                });
            }
        }
    }

    /// Cuts the pieces of the flies found, now that the fronts are cut and the other letters are
    /// given. `true` if anything of the flies changed.
    pub(super) fn cut_flies(&mut self) -> bool {
        if self.flies.next.flies().is_empty() && self.flies.set.flies().is_empty() {
            return false;
        }
        let bags = self.pockets.set.pockets.iter();
        let label = self.free_label() + to_u32(bags.filter(|p| p.problem.is_none()).count());
        let (slots, seam_slot) = (&self.slots, &self.seam_slot);
        let state = &mut self.flies;
        let waist = |fly: &GarmentFly| {
            let slot = slots.get(*seam_slot.get(fly.piece as usize)? as usize)?;
            let fin = &slot.fin;
            let count = to_u32(fin.opened.edges.len());
            let beside = [(fly.edge + count - 1) % count, (fly.edge + 1) % count];
            let own = self.closures.edges_of(fly.closure);
            let mut own = own.filter(|e| (e.piece, e.edge) == (fly.piece, fly.edge));
            let down = own.next().is_none_or(|e| e.chain_mm[0] <= e.chain_mm[1]);
            let at = beside[usize::from(!down)] as usize;
            Some((*fin.widths.get(at)?, *fin.raw.get(at)?))
        };
        state.next.cut(label, waist, &mut state.cut);
        let changed = state.next != state.set;
        if changed {
            std::mem::swap(&mut state.set, &mut state.next);
        }
        changed
    }

    /// The flies of the view being built, and their pieces on the table after the bags of the
    /// pockets.
    pub(super) fn refresh_flies(&mut self) {
        let first = self.facing_count() + self.pockets.cuts.parts().len();
        let set = &self.flies.set;
        let (view, geometry) = (&mut self.next_view, &mut self.next_geometry);
        view.flies.clear();
        view.flies.extend(set.flies().iter().filter_map(|f| {
            let slot = *self.seam_slot.get(f.piece as usize)?;
            let slot = self.slots.get(slot as usize)?;
            let origin = slot.fin.room().map_or(DVec2::ZERO, |b| b[0]);
            let held = f.problem.is_none();
            Some(FlyView {
                closure: f.closure,
                piece: slot.id,
                stitch: if held {
                    push_points(geometry, f.stitch.iter().copied(), origin)
                } else {
                    Span::default()
                },
                problem: f.problem,
                label: f.label,
            })
        }));
        for (i, cut) in (first..).zip(set.parts()) {
            let origin = cut.room()[0];
            let at = self.at.get(self.slots.len() + i).copied();
            let at = at.unwrap_or(DVec2::ZERO) + origin;
            if i == view.extras.len() {
                view.extras.push(blank_extra());
            }
            let extra = &mut view.extras[i];
            (extra.kind, extra.height_mm) = match cut.part {
                FlyPart::Facing => (ExtraKind::FlyFacing, FLY_WIDTH_MM),
                FlyPart::Shield => (ExtraKind::FlyShield, FLY_SHIELD_MM),
            };
            (extra.band, extra.part, extra.parts) = (cut.fly, 0, 1);
            (*cut.name).clone_into(&mut extra.name);
            extra.label = set.flies()[cut.fly as usize].label;
            extra.at_mm = [narrow(at.x), narrow(at.y)];
            extra.len_mm = cut.piece.edges[0].len_mm;
            extra.outline = push_points(geometry, cut.piece.points.iter().copied(), origin);
            extra.cut_line = push_points(geometry, cut.cut.points.iter().copied(), origin);
            extra.fold = cut.fold.map_or_else(Span::default, |line| {
                push_points(geometry, line.into_iter(), origin)
            });
            extra.grain = push_points(geometry, cut.piece.grain.into_iter(), origin);
            let strokes = cut.marks.iter().flat_map(|m| [m.from, m.to]);
            extra.notches = push_points(geometry, strokes, origin);
            let middle = along_edge(&cut.piece, 0, 0.5 * extra.len_mm);
            let middle = middle.map_or(DVec2::ZERO, |(at, _)| at - origin);
            extra.letter_mm = [narrow(middle.x), narrow(middle.y)];
        }
    }
}

/// The step of the zip under a fly that holds is that of the fly.
pub(super) fn fly_steps(set: &FlySet, sewing: &mut [SewingStepView]) {
    for fly in set.held() {
        let own = |s: &&mut SewingStepView| {
            s.kind == SewingStepKind::Zip && s.closure == Some(fly.closure)
        };
        if let Some(step) = sewing.iter_mut().find(own) {
            (step.kind, step.label, step.count) = (SewingStepKind::Fly, fly.label, 1);
        }
    }
}
