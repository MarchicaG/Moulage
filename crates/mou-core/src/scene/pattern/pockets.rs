//! The pockets of the garment on the table (M8): found at every finish after the zips, the slits,
//! the bands and the facings, with the margin of the garment along them. The rules are in
//! [`closures::pockets`](crate::scene::closures::pockets), the bags in
//! [`scene::pockets`](crate::scene::pockets).

use glam::DVec2;
use mou_pattern::allowance::{AllowanceWorkspace, Wide};
use mou_pattern::outline::PatternPiece;
use mou_pattern::pocket::{POCKET_DEPTH_MM, POCKET_MARGIN_MIN_MM, POCKET_PAST_MM, PocketWorkspace};
use mou_pattern::seams::{NO_NOTCH, Notch, NotchKind, SeamSide};

use super::zip_lines::{Cutting, closure_pieces};
use super::{PatternInput, PatternScene, blank_extra, margin, narrow, push_points, slits, to_u32};
use crate::closures::{ClosureFrom, Closures, POCKET_OPEN_MM, Pocket};
use crate::lines::CurveId;
use crate::pieces::EdgeKey;
use crate::refs::RefLineKey;
use crate::scene::body::BodyScene;
use crate::scene::closures::pockets::{
    PocketBody, PocketSet, SeamPocket, goes_on, resolve_pockets,
};
use crate::scene::closures::{ClosureEdge, ClosureWork, along_edge};
use crate::scene::facings::GarmentFacing;
use crate::scene::pockets::PocketCuts;
use crate::update::{
    ClosureEdgeView, ClosureMarkView, ExtraKind, PocketView, SewingStepKind, SewingStepView, Span,
};

/// The pockets as last found, the next ones, and the buffers that find them.
#[derive(Default)]
pub(super) struct PocketState {
    pub set: PocketSet,
    pub cuts: PocketCuts,
    next: PocketSet,
    next_cuts: PocketCuts,
    /// The ends of the stretches sewn to the bags, on the pieces of the garment.
    pub notches: Vec<Notch>,
    trial: PocketSet,
    trial_cuts: PocketCuts,
    /// The one pocket of a trial.
    asked: Closures,
    work: ClosureWork,
    bag: PocketWorkspace,
    cut: AllowanceWorkspace,
}

fn pocket_body(body: &BodyScene) -> PocketBody {
    PocketBody {
        waist_y: slits::line_height(body, RefLineKey::Waist),
        hips_y: slits::hip_height(body),
    }
}

impl PatternScene {
    /// The pockets of the document (M8), as last found, and their bags: pieces by their index in
    /// [`PatternScene::seam_pieces`], in the frames of the outlines printed.
    pub fn pockets(&self) -> (&PocketSet, &PocketCuts) {
        (&self.pockets.set, &self.pockets.cuts)
    }

    /// How far down a facing goes from the waist of the body, or from the border where that is
    /// lower, mm: of the one that goes farthest, 0 without any there.
    fn facing_depth(&self, body: &BodyScene) -> f64 {
        let waist = slits::line_height(body, RefLineKey::Waist);
        let depth = |f: &GarmentFacing| {
            let tops = f.sewn_edges().filter_map(|(piece, edge)| {
                let edge = self.centre_edge(SeamSide {
                    piece,
                    edge,
                    reversed: false,
                    twin: false,
                })?;
                edge.heights().map(|(_, y, _)| y).reduce(f64::max)
            });
            let top = tops.reduce(f64::max)?;
            Some(f.piece.width_mm - (top - waist).max(0.0))
        };
        self.facings.held().filter_map(depth).fold(0.0, f64::max)
    }

    /// The first letter after those of the seams, of the bands, of the facings and of the laps.
    pub(super) fn free_label(&self) -> u32 {
        self.first_lap_label() + to_u32(self.laps().held().count())
    }

    /// The first letter after those of the seams, of the bands and the cuffs, and of the facings.
    pub(super) fn first_lap_label(&self) -> u32 {
        let bands = self.bands.held().count();
        to_u32(self.seam_table.seams.len() + bands + self.facings.held().count())
    }

    /// Finds the pockets of the document on the seams and cuts their bags; tells every slot where
    /// its margin is that of a pocket, after [`PatternScene::find_slits`]. `true` if anything of
    /// them changed.
    pub(super) fn find_pockets(&mut self, input: &PatternInput<'_>) -> bool {
        let doc = input.doc_edges.closures();
        if doc.pockets().len() == 0 && self.pockets.set.pockets.is_empty() {
            return false;
        }
        let (facing, label) = (self.facing_depth(input.body), self.free_label());
        let state = &mut self.pockets;
        resolve_pockets(
            doc,
            &self.seam_table,
            input.mirror,
            &closure_pieces(&self.slots, &self.seam_slot, input.doc_mirrored),
            &pocket_body(input.body),
            [&self.closures, &self.slits.set],
            &self.openings,
            facing,
            &mut state.work,
            &mut state.next,
        );
        let (slots, seam_slot) = (&mut self.slots, &self.seam_slot);
        let slot = |piece: u32| Some(*seam_slot.get(piece as usize)? as usize);
        // One margin for the two pieces and the bag, whose cut edges are laid together.
        let edges = &mut state.next.edges;
        for of in edges.chunk_by_mut(|a, b| a.closure == b.closure) {
            let own = |piece: u32, edge: u32| {
                let slot = slots.get(slot(piece)?)?;
                let curve = CurveId(slot.fin.opened.edges.get(edge as usize)?.curve);
                let piece = slot.id;
                let zip = slot.fin.zip.get(edge as usize) == Some(&true);
                Some(margin(input.doc_edges, EdgeKey { piece, curve }, zip))
            };
            let widest = of.iter().filter_map(|e| own(e.piece, e.edge));
            let widest = widest.fold(POCKET_MARGIN_MIN_MM, f64::max);
            for e in of {
                e.margin_mm = widest;
            }
        }
        state.next_cuts.cut(
            &mut state.next,
            &self.seam_table,
            |piece| Some(&slots.get(slot(piece)?)?.fin.opened),
            label,
            &mut state.bag,
            Some(&mut state.cut),
        );
        state.notches.clear();
        for e in &state.next.edges {
            let (Some([a, b]), Some(i)) = (e.open_mm, slot(e.piece)) else {
                continue;
            };
            let Some(fin) = slots.get_mut(i).map(|s| &mut s.fin) else {
                continue;
            };
            let Some(len) = fin.opened.edges.get(e.edge as usize).map(|e| e.len_mm) else {
                continue;
            };
            let joint = joints(&state.next.edges, e, &fin.opened);
            for (edge, span_mm) in margin_spans(&fin.opened, e.edge, len, [a, b], joint) {
                fin.next_wide.push(Wide {
                    edge,
                    span_mm,
                    width: e.margin_mm,
                    open_mm: [0.0; 2],
                });
            }
            let end = |mm| stretch_end(&fin.opened, (e.piece, e.edge, e.seam), mm);
            let ends = [a, b].into_iter().zip(joint);
            let ends = ends.filter_map(|(mm, joint)| (!joint).then_some(mm));
            state.notches.extend(ends.filter_map(end));
        }
        let changed = state.next != state.set || state.next_cuts != state.cuts;
        if changed {
            std::mem::swap(&mut state.set, &mut state.next);
            std::mem::swap(&mut state.cuts, &mut state.next_cuts);
        }
        changed
    }

    /// The pocket a tap puts on line `curve`; `None` if the line takes none.
    pub(crate) fn first_pocket(
        &mut self,
        curve: CurveId,
        body: &BodyScene,
        cutting: Cutting<'_>,
    ) -> Option<SeamPocket> {
        let facing = self.facing_depth(body);
        let state = &mut self.pockets;
        // From either end: the upper one is the one it holds from.
        let mut first = None;
        for from in [ClosureFrom::Start, ClosureFrom::End] {
            let mm = POCKET_OPEN_MM;
            state.asked.copy_from(&Closures::default());
            state.asked.set_pocket(curve, Some(Pocket { from, mm }));
            resolve_pockets(
                &state.asked,
                &self.seam_table,
                cutting.mirror,
                &closure_pieces(&self.slots, &self.seam_slot, cutting.copies),
                &pocket_body(body),
                [&self.closures, &self.slits.set],
                &self.openings,
                facing,
                &mut state.work,
                &mut state.trial,
            );
            // Whether there is a bag for it.
            state.trial_cuts.cut(
                &mut state.trial,
                &self.seam_table,
                |piece| {
                    let i = *self.seam_slot.get(piece as usize)?;
                    Some(&self.slots.get(i as usize)?.fin.opened)
                },
                0,
                &mut state.bag,
                None,
            );
            // Of a line that is no side nothing is offered.
            let found = state.trial.pockets.first().copied();
            let found = found.filter(|p| p.seam_mm > 0.0);
            if found.is_some_and(|p| p.problem.is_none()) {
                return found;
            }
            first = first.or(found);
        }
        first
    }

    /// The pockets of the view being built, and their bags on the table after the facings.
    pub(super) fn refresh_pockets(&mut self) {
        let first = self.facing_count();
        let (set, cuts) = (&self.pockets.set, &self.pockets.cuts);
        let (view, geometry) = (&mut self.next_view, &mut self.next_geometry);
        view.pockets.clear();
        view.pockets
            .extend(set.pockets.iter().enumerate().map(|(k, p)| {
                let held = p.problem.is_none();
                PocketView {
                    curve: p.curve,
                    problem: p.problem,
                    label: if held { cuts.label(set, k) } else { 0 },
                    sides: p.sides,
                    open_mm: if held { p.open[1] - p.open[0] } else { 0.0 },
                }
            }));
        let slot = |piece: u32| {
            let i = *self.seam_slot.get(piece as usize)?;
            self.slots.get(i as usize)
        };
        view.pocket_edges.clear();
        view.pocket_edges.extend(set.edges.iter().filter_map(|e| {
            Some(ClosureEdgeView {
                closure: e.closure,
                piece: slot(e.piece)?.id,
                edge: e.edge,
                label: e.seam,
                chain_mm: e.chain_mm,
                open_mm: e.open_mm,
            })
        }));
        view.pocket_marks.clear();
        view.pocket_marks.extend(set.marks.iter().filter_map(|m| {
            let slot = slot(m.piece)?;
            let at = m.at - slot.fin.room().map_or(DVec2::ZERO, |b| b[0]);
            Some(ClosureMarkView {
                closure: m.closure,
                piece: slot.id,
                edge: m.edge,
                end: m.end,
                stop: m.stop,
                slider: m.slider,
                at_mm: [narrow(at.x), narrow(at.y)],
                along: [narrow(m.along.x), narrow(m.along.y)],
            })
        }));
        for (i, cut) in (first..).zip(cuts.parts()) {
            let origin = cut.room()[0];
            let at = self.at.get(self.slots.len() + i).copied();
            let at = at.unwrap_or(DVec2::ZERO) + origin;
            if i == view.extras.len() {
                view.extras.push(blank_extra());
            }
            let extra = &mut view.extras[i];
            extra.kind = ExtraKind::Pocket;
            (extra.band, extra.part, extra.parts) = (cut.pocket, cut.part, cut.parts);
            (*cut.name).clone_into(&mut extra.name);
            extra.label = cuts.label(set, cut.pocket as usize);
            extra.at_mm = [narrow(at.x), narrow(at.y)];
            extra.len_mm = cut.piece.edges[0].len_mm;
            extra.height_mm = POCKET_DEPTH_MM;
            extra.outline = push_points(geometry, cut.piece.points.iter().copied(), origin);
            extra.cut_line = push_points(geometry, cut.cut.points.iter().copied(), origin);
            extra.fold = Span::default();
            extra.grain = push_points(geometry, cut.piece.grain.into_iter(), origin);
            let strokes = cut.marks.iter().flat_map(|m| [m.from, m.to]);
            extra.notches = push_points(geometry, strokes, origin);
            let middle = along_edge(&cut.piece, 0, 0.5 * extra.len_mm);
            let middle = middle.map_or(DVec2::ZERO, |(at, _)| at - origin);
            extra.letter_mm = [narrow(middle.x), narrow(middle.y)];
        }
    }
}

/// Which ends of the stretch on `e`, first and last along the edge, are where the pocket goes on
/// into the next edge of the same piece: no end of the bag.
fn joints(edges: &[ClosureEdge], e: &ClosureEdge, outline: &PatternPiece) -> [bool; 2] {
    let count = to_u32(outline.edges.len()).max(1);
    let mut own =
        (edges.iter()).filter(|o| (o.closure, o.piece) == (e.closure, e.piece) && o.edge != e.edge);
    own.next().map_or([false; 2], |o| {
        [
            (o.edge + 1) % count == e.edge,
            (e.edge + 1) % count == o.edge,
        ]
    })
}

/// Where the margin of a pocket is, whose bag is sewn to `[a, b]` of edge `edge`, `len` mm long:
/// along it and [`POCKET_PAST_MM`] past each end, on the next stretch of the same seam too if the
/// edge ends before; not past an end where the bag goes on (`joint`), which has its own. Edges and
/// spans; an empty span is none.
fn margin_spans(
    outline: &PatternPiece,
    edge: u32,
    len: f64,
    [a, b]: [f64; 2],
    joint: [bool; 2],
) -> impl Iterator<Item = (u32, [f64; 2])> {
    let count = to_u32(outline.edges.len()).max(1);
    let (before, after) = ((edge + count - 1) % count, (edge + 1) % count);
    let length = |k: u32| outline.edges.get(k as usize).map_or(0.0, |e| e.len_mm);
    let over = |past: f64, on: bool| if on { past.max(0.0) } else { 0.0 };
    let low = !joint[0] && goes_on(outline, before, edge);
    let low = over(POCKET_PAST_MM - a, low).min(length(before));
    let high = !joint[1] && goes_on(outline, edge, after);
    let high = over(b + POCKET_PAST_MM - len, high).min(length(after));
    let spans = [
        (
            edge,
            [(a - POCKET_PAST_MM).max(0.0), (b + POCKET_PAST_MM).min(len)],
        ),
        (before, [length(before) - low, length(before)]),
        (after, [0.0, high]),
    ];
    spans.into_iter().filter(|(_, [a, b])| a < b)
}

/// The notch at an end of a stretch sewn to a bag, `mm` along the edge.
fn stretch_end(
    outline: &PatternPiece,
    (piece, edge, seam): (u32, u32, u32),
    mm: f64,
) -> Option<Notch> {
    let (at, along) = along_edge(outline, edge, mm)?;
    Some(Notch {
        seam,
        piece,
        edge,
        s_mm: mm,
        from_start_mm: mm,
        at,
        // Out of the piece, which the outline has on its left (y down).
        dir: along.perp(),
        kind: NotchKind::Along,
        mate: NO_NOTCH,
    })
}

/// Puts in `sewing` a step for every pocket that holds, right before that of its seam, the first of
/// two: the bags are sewn on first, then the seam goes round them.
pub(super) fn pocket_steps(
    (set, cuts): (&PocketSet, &PocketCuts),
    sewing: &mut Vec<SewingStepView>,
) {
    let held = set.pockets.iter().enumerate();
    for (k, pocket) in held.filter(|(_, p)| p.problem.is_none()) {
        let of_seam = |s: &SewingStepView| {
            use SewingStepKind::{Close, Gathered, Seam};
            matches!(s.kind, Seam | Gathered | Close)
                && [Some(pocket.seam), pocket.below]
                    .into_iter()
                    .flatten()
                    .any(|seam| (s.label..s.label + s.count).contains(&seam))
        };
        let at = sewing.iter().position(of_seam).unwrap_or(sewing.len());
        sewing.insert(
            at,
            SewingStepView {
                kind: SewingStepKind::Pocket,
                label: cuts.label(set, k),
                count: 1,
                opening: None,
                closure: None,
                place: None,
                bias: None,
                elastic: None,
            },
        );
    }
}
