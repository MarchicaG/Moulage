//! The flounce of the garment on the table (M8): found at every finish right after the bands and the
//! facings, whose borders it leaves alone; cut last, when the other letters are given. What a flounce
//! is, is in [`scene::flounces`](crate::scene::flounces).

use glam::DVec2;

use super::zip_lines::Cutting;
use super::{
    BandLists, PatternInput, PatternScene, blank_extra, gathers_of, held_laps, narrow, push_points,
    sides_of, to_u32,
};
use crate::flounces::{Flounce, FlounceSpec};
use crate::lines::CurveId;
use crate::pieces::Edges;
use crate::scene::bands::{BandSet, BandWork, BandsInput};
use crate::scene::facings::FacingSet;
use crate::scene::flounces::FlounceSet;
use crate::update::{
    BandEdgeView, ExtraKind, FlounceChip, FlounceView, SewingStepKind, SewingStepView, Span,
};

/// The flounce as last found, and the next one.
#[derive(Default)]
pub(super) struct FlounceState {
    pub set: FlounceSet,
    pub next: FlounceSet,
    /// [`PatternScene::flounce_revision`].
    pub revision: u32,
    /// The line of a flounce of the document that is on no border and no seam of the table: a centre
    /// on the fold. Nothing shows that flounce.
    pub hidden: Option<CurveId>,
    /// One tried on another line, and what tries it.
    trial: FlounceSet,
    trial_work: BandWork,
}

impl FlounceState {
    /// Whether there is nothing to find, and there was not.
    pub fn idle(&self, input: &PatternInput<'_>) -> bool {
        input.doc_edges.flounces().is_empty() && self.set.is_empty() && self.next.is_empty()
    }

    /// The flounce of `edges` on the garment as it is now, with what is sewn to it `found` before.
    pub fn resolve(
        &mut self,
        edges: &Edges,
        garment: &BandsInput<'_>,
        found: (&BandSet, &FacingSet),
        work: &mut BandWork,
    ) {
        let asked = edges.flounces().one();
        let there = (self.next).resolve(asked, edges.closures(), garment, found, work);
        self.hidden = asked.map(|r| r.on).filter(|_| !there);
    }
}

impl PatternScene {
    /// Whether the document has a flounce on `curve` that nothing shows: its line is no border and no
    /// seam of the garment any more.
    pub(crate) fn flounce_hidden(&self, curve: CurveId) -> bool {
        self.flounces.hidden == Some(curve)
    }

    /// Whether the line `curve` would take the flounce a tap puts; `None` if it is no border and no seam
    /// of the table. As `find_bands`, on the garment as it is now: the same answer.
    pub(crate) fn first_flounce(
        &mut self,
        curve: CurveId,
        doc_edges: &Edges,
        cutting: Cutting<'_>,
    ) -> Option<FlounceChip> {
        let ws = &mut self.band_ws;
        ws.laps.clear();
        ws.laps.extend(held_laps(&self.laps.set, false));
        gathers_of(&self.slots, &self.seam_slot, doc_edges, &mut ws.gathers);
        sides_of(&self.slots, &self.seam_slot, &mut ws.sides);
        let edges = (ws.gathers.as_slice(), ws.sides.as_slice());
        let garment = (self.slots.as_slice(), self.seam_slot.as_slice());
        let lists = BandLists::of(&mut ws.lists, garment, edges, cutting.copies);
        let garment = BandsInput {
            table: &self.seam_table,
            pieces: &lists.ring_pieces,
            sides: &lists.piece_sides,
            unopened: &lists.unopened,
            bodies: &lists.bodies,
            laps: &ws.laps,
            collars: &self.collars.set,
            closures: &self.closures,
            slits: &self.slits.set,
            flies: self.flies.found(),
            found: if self.closures.chosen() {
                &[]
            } else {
                &self.openings
            },
            mirror: cutting.mirror,
            hems: &lists.hems,
        };
        let asked = Flounce {
            on: curve,
            spec: FlounceSpec::FIRST,
        };
        let state = &mut self.flounces;
        let there = state.trial.resolve(
            Some(asked),
            doc_edges.closures(),
            &garment,
            (&self.bands, &self.facings),
            &mut state.trial_work,
        );
        ws.lists = lists.recycle();
        let problem = state.trial.why_not();
        there.then_some(FlounceChip { curve, problem })
    }

    /// Cuts the rings of the flounce found, now that the other letters are given. `true` if anything
    /// of it changed.
    pub(super) fn cut_flounces(&mut self) -> bool {
        if self.flounces.next.is_empty() && self.flounces.set.is_empty() {
            return false;
        }
        let label = self.after_collars_label();
        let state = &mut self.flounces;
        state.next.set_label(label);
        let changed = state.next != state.set;
        if changed {
            let same = match (state.set.held(), state.next.held()) {
                (Some(was), Some(is)) => was.worn_as(is),
                (was, is) => was.is_none() && is.is_none(),
            };
            if !same {
                state.revision = state.revision.wrapping_add(1);
            }
            state.next.cut();
            std::mem::swap(&mut state.set, &mut state.next);
            // What is found is found again at every finish while the document has a flounce.
            if state.set.is_empty() {
                state.next.clear();
            }
        }
        changed
    }

    /// The flounce of the view being built, and its rings on the table: the first pieces after those
    /// of the garment.
    pub(super) fn refresh_flounces(&mut self) {
        let set = &self.flounces.set;
        let (view, geometry) = (&mut self.next_view, &mut self.next_geometry);
        view.flounces.clear();
        view.flounces
            .extend(set.flounces().iter().map(|r| FlounceView {
                curve: r.curve,
                depth_mm: r.asked.depth_mm,
                fullness: r.piece.fullness,
                asked_fullness: r.asked.fullness,
                problem: r.problem,
                label: r.label,
                len_mm: r.len_mm(),
                rings: to_u32(r.piece.parts().len()),
                pair: r.pair,
                in_seam: r.in_seam,
            }));
        let id = |piece: u32| {
            let i = *self.seam_slot.get(piece as usize)?;
            Some(self.slots.get(i as usize)?.id)
        };
        view.flounce_edges.clear();
        if let Some(flounce) = set.held() {
            let edges = flounce.sewn_edges().filter_map(|(piece, edge)| {
                let piece = id(piece)?;
                Some(BandEdgeView {
                    band: 0,
                    piece,
                    edge,
                })
            });
            view.flounce_edges.extend(edges);
        }
        for (i, cut) in set.cuts().iter().enumerate() {
            let own = &set.flounces()[0];
            let origin = cut.room()[0];
            let at = self.at.get(self.slots.len() + i).copied();
            let at = at.unwrap_or(DVec2::ZERO) + origin;
            if i == view.extras.len() {
                view.extras.push(blank_extra());
            }
            let extra = &mut view.extras[i];
            let part = cut.part as usize;
            extra.kind = ExtraKind::Flounce;
            (extra.band, extra.part, extra.parts) = (0, cut.part, cut.parts);
            (*cut.name).clone_into(&mut extra.name);
            extra.label = own.label;
            extra.at_mm = [narrow(at.x), narrow(at.y)];
            extra.len_mm = own.piece.parts()[part].len_mm;
            extra.height_mm = own.piece.depth_mm;
            extra.outline = push_points(geometry, cut.piece.points.iter().copied(), origin);
            extra.cut_line = push_points(geometry, cut.cut.points.iter().copied(), origin);
            extra.fold = Span::default();
            extra.grain = push_points(geometry, cut.piece.grain.into_iter(), origin);
            let strokes = cut.marks.iter().flat_map(|m| [m.from, m.to]);
            extra.notches = push_points(geometry, strokes, origin);
            let middle = own.piece.at(part, 0.5 * extra.len_mm, 0.0) - origin;
            extra.letter_mm = [narrow(middle.x), narrow(middle.y)];
        }
    }
}

/// Puts in `sewing` the step of a flounce. On a border: where that border would be hemmed, before the
/// buttons. In a seam: before the first of its seams is sewn, for it is basted on one side.
pub(super) fn flounce_step(set: &FlounceSet, sewing: &mut Vec<SewingStepView>) {
    let Some(flounce) = set.held() else {
        return;
    };
    let before = |s: &SewingStepView| match s.kind {
        SewingStepKind::Seam | SewingStepKind::Gathered | SewingStepKind::Close => {
            let own = s.label..s.label + s.count;
            flounce.seams.iter().any(|seam| own.contains(seam))
        }
        SewingStepKind::Hem | SewingStepKind::Buttons => !flounce.in_seam,
        _ => false,
    };
    let at = sewing.iter().position(before).unwrap_or(sewing.len());
    sewing.insert(
        at,
        SewingStepView {
            kind: SewingStepKind::Flounce,
            label: flounce.label,
            count: 1,
            opening: None,
            closure: None,
            place: None,
            bias: None,
            elastic: None,
        },
    );
}
