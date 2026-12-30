//! The laps of the buttoned centres on the table (M8, `docs/plans/M8-bottoni.md`), at every
//! finish, in two halves.
//!
//! [`PatternScene::plan_laps`], before the cut lines: which edges are buttoned, how they go on
//! one below the other in a row, where the buttons are. A buttoned edge has no margin of its own.
//! [`PatternScene::cut_laps`], after them: the strip, the cut line with it, the facing, with the
//! parts of the facings of the borders that end there glued to it. A lap that cannot be cut takes
//! its whole row with it, and those pieces are cut again as with the centre open: never half a
//! front that overlaps.

use glam::{DVec2, DVec3};
use mou_io::pdf::{Edging, band_crosses, strip_crosses};
use mou_pattern::allowance::{
    AllowanceError, AllowanceWorkspace, Allowances, CutLine, Sewing, cut_line_with, notch_marks,
};
use mou_pattern::interfacing::{Interfaced, interfacing_mm};
use mou_pattern::lap::{
    ButtonSpec, LAP_MARGIN_MM, Lap, LapInput, LapWorkspace, buttons, front_facing, lap, lap_mm,
    match_corners,
};
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::seams::{SeamKind, SeamSide, SeamStep, SeamTable, StepKind};
use mou_pattern::sheet::CentreSide;

use super::{
    Down, Finish, PatternInput, PatternScene, blank_extra, narrow, push_points, slits, to_u32,
};
use crate::lines::CurveId;
use crate::refs::RefLineKey;
use crate::scene::bands::BandSet;
use crate::scene::body::BodyScene;
use crate::scene::closures::{ClosureSet, along_edge};
use crate::scene::entry::{OpenSide, Verdict, Way};
use crate::scene::facings::{FacingSet, LapJoin, dart_notch};
use crate::scene::fly::FlyPart;
use crate::scene::laps::{GarmentLap, HOLE_PAST_MM, LapFacingCut, LapSet};
use crate::update::{
    ClosurePlace, ExtraKind, LapProblem, LapView, SewingStepKind, SewingStepView, Span, SpareKind,
    SpareOpening,
};

/// Two ends of centres this near on the body are one point, mm: they are of one vertex of the cut.
const SAME_END_MM: f64 = 0.01;

/// The most edges the facing of a front has: four, and the far end of a facing glued at each end.
const FACING_EDGES: usize = 6;

/// The laps as last found, the next ones, and the buffers that find them.
#[derive(Default)]
pub(super) struct LapState {
    pub set: LapSet,
    pub(super) next: LapSet,
    /// The buttoned edges from the top down, front then back.
    links: Vec<Link>,
    /// The centres left open without buttons: whether at the back, and their upper and lower ends
    /// on the body.
    open_ends: Vec<(bool, [DVec3; 2])>,
    /// Along a row, mm from its top: where seams cross it, and its buttons.
    crossings: Vec<f64>,
    at_mm: Vec<f64>,
    walk: Vec<(usize, f64, u32)>,
    joins: Vec<LapJoin>,
    ws: LapWorkspace,
    cut: AllowanceWorkspace,
    /// The boxes of the pieces cut in interfacing, for its length.
    interfaced: Vec<DVec2>,
}

impl LapState {
    /// The laps just planned are the ones that hold, without cutting them: for a trial.
    pub fn take_planned(&mut self) {
        std::mem::swap(&mut self.set, &mut self.next);
    }
}

/// A buttoned edge as it goes down the body.
#[derive(Clone, Copy)]
struct Link {
    /// Its index in the laps.
    lap: u32,
    back: bool,
    button_mm: f64,
    len_mm: f64,
    /// Its upper and its lower end on the body.
    ends: [DVec3; 2],
    /// How far down it the line of the bust is, mm.
    bust_mm: Option<f64>,
    /// Its lower end is at a hem below the hips.
    to_hem: bool,
    /// The seams across its upper end and its lower one, as in the seam table.
    across: [Option<u32>; 2],
    /// A zip or a slit is on it.
    closed: bool,
}

/// How far into the piece the facing of lap `k` goes: the least of its row, so that the inner
/// edges meet at the seam between two pieces. `None` for a lap that is not held.
fn row_facing_in_mm(laps: &[GarmentLap], k: usize) -> Option<f64> {
    let own = &laps[k];
    let row = laps
        .iter()
        .filter(|l| l.row == own.row && l.problem.is_none());
    let least = row.map(|l| l.lap.facing_in_mm).reduce(f64::min);
    least.filter(|_| own.problem.is_none())
}

/// Copies `from`, reusing the buffers of `to`.
fn copy_cut(from: &CutLine, to: &mut CutLine) {
    let CutLine {
        points,
        bbox,
        grain,
        darts,
        fold,
    } = from;
    to.points.clone_from(points);
    to.darts.clone_from(darts);
    (to.bbox, to.grain, to.fold) = (*bbox, *grain, *fold);
}

/// The edges before and after edge `edge` of `piece` along its outline.
fn beside(piece: &PatternPiece, edge: u32) -> [usize; 2] {
    let (k, count) = (edge as usize, piece.edges.len().max(1));
    [(k + count - 1) % count, (k + 1) % count]
}

/// Whether edge `k` is a hem to turn up, not one a band is sewn to.
fn hem(fin: &Finish, k: usize) -> bool {
    fin.hems.get(k) == Some(&true) && fin.banded.get(k) != Some(&true)
}

impl PatternScene {
    /// The laps of the buttoned centres (M8), as [`PatternScene::bands`].
    pub fn laps(&self) -> &LapSet {
        &self.laps.set
    }

    /// Whether there are buttons down the centre `curve` that do not hold.
    pub(crate) fn refuses_buttons(&self, curve: CurveId) -> bool {
        let side = match curve {
            CurveId::CENTRE_FRONT => CentreSide::Front,
            CurveId::CENTRE_BACK => CentreSide::Back,
            _ => return false,
        };
        let mut laps = self.laps().laps().iter();
        laps.any(|l| l.side == side && l.problem.is_some())
    }

    /// Finds the buttoned centres and their buttons, and tells every slot which of its edges are
    /// buttoned. After the closures and the bands, before the cut lines.
    pub(super) fn plan_laps(&mut self, body: &BodyScene) {
        for slot in &mut self.slots {
            slot.fin.lapped.clear();
        }
        let mut state = std::mem::take(&mut self.laps);
        state.next.clear();
        self.find_links(body, &mut state);
        find_rows(&mut state);
        for lap in state.next.held() {
            let slot = self.seam_slot.get(lap.piece as usize);
            let Some(slot) = slot.and_then(|&i| self.slots.get_mut(i as usize)) else {
                continue;
            };
            let fin = &mut slot.fin;
            fin.lapped.resize(fin.opened.edges.len(), false);
            fin.lapped[lap.edge as usize] = true;
        }
        self.laps = state;
    }

    /// The buttoned edges, piece after piece in the laps and from the top down in the links.
    fn find_links(&self, body: &BodyScene, state: &mut LapState) {
        state.links.clear();
        state.open_ends.clear();
        let (mut bust, mut hips) = (None, None);
        for (piece, &i) in (0..).zip(&self.seam_slot) {
            let slot = &self.slots[i as usize];
            let fin = &slot.fin;
            let refused = slot.centre_unbuttoned();
            for ((edge, &mm), &refused) in (0..).zip(slot.centre_buttons()).zip(refused) {
                if refused > 0 {
                    // Sewn: in no row, and the others go on without it.
                    let row = to_u32(state.next.laps().len());
                    let lap = state.next.push();
                    lap.refuse(LapProblem::Crotch);
                    (lap.piece, lap.edge, lap.row) = (piece, edge, row);
                    lap.button_mm = f64::from(refused);
                    let back = slot.shown.line.get(edge as usize) == Some(&CurveId::CENTRE_BACK.0);
                    lap.side = if back {
                        CentreSide::Back
                    } else {
                        CentreSide::Front
                    };
                    continue;
                }
                let side = SeamSide {
                    piece,
                    edge,
                    reversed: false,
                    twin: false,
                };
                let kind = slot.shown.print.get(edge as usize).copied().flatten();
                let open = kind.is_some_and(|c| c.kind == CentreKind::Open);
                let line = (mm > 0 || open).then(|| self.centre_edge(side));
                let Some(line) = line.flatten() else {
                    continue;
                };
                let mut ends = line.heights();
                let Some(first) = ends.next() else {
                    continue;
                };
                let last = ends.last().unwrap_or(first);
                let downward = first.1 >= last.1;
                let [upper, lower] = if downward {
                    [first, last]
                } else {
                    [last, first]
                };
                let on_body = |v: u32| slot.pos.get(v as usize).copied().unwrap_or(DVec3::NAN);
                if mm == 0 {
                    let back = slot.shown.line.get(edge as usize) == Some(&CurveId::CENTRE_BACK.0);
                    let ends = [upper.2, lower.2].map(on_body);
                    state.open_ends.push((back, ends));
                    continue;
                }
                let bust_y =
                    *bust.get_or_insert_with(|| slits::line_height(body, RefLineKey::Bust));
                let back = slot.shown.line.get(edge as usize) == Some(&CurveId::CENTRE_BACK.0);
                let bust_mm = match line.down_to(bust_y, &mut state.walk) {
                    Down::Cross { above, .. } if !back => Some(above),
                    _ => None,
                };
                let mut across = beside(&fin.opened, edge);
                if !downward {
                    across.reverse();
                }
                let mut hem_low = || {
                    let hip_y = || slits::line_height(body, RefLineKey::Hips);
                    let hip_y = *hips.get_or_insert_with(hip_y);
                    !matches!(line.down_to(hip_y, &mut state.walk), Down::Above(_))
                };
                let to_hem = hem(fin, across[1]) && hem_low();
                let closed = |set: &ClosureSet| {
                    let mut edges = set.edges.iter();
                    edges.any(|e| (e.piece, e.edge) == (piece, edge))
                };
                state.links.push(Link {
                    lap: to_u32(state.next.laps().len()),
                    back,
                    button_mm: f64::from(mm),
                    len_mm: fin.opened.edges[edge as usize].len_mm,
                    ends: [on_body(upper.2), on_body(lower.2)],
                    bust_mm,
                    to_hem,
                    across: across.map(|k| self.seam_table.seam_of(piece as usize, k)),
                    closed: closed(&self.closures) || closed(&self.slits.set),
                });
                let lap = state.next.push();
                (lap.piece, lap.edge, lap.downward) = (piece, edge, downward);
                lap.button_mm = f64::from(mm);
                lap.side = if back {
                    CentreSide::Back
                } else {
                    CentreSide::Front
                };
            }
        }
        state.links.sort_unstable_by(|a, b| {
            let down = b.ends[0].y.total_cmp(&a.ends[0].y);
            a.back.cmp(&b.back).then(down).then(a.lap.cmp(&b.lap))
        });
    }

    /// Cuts the laps planned and their facings, on the cut lines just made. `true` if anything of
    /// the laps changed.
    pub(super) fn cut_laps(&mut self, input: &PatternInput<'_>) -> bool {
        if self.laps.next.laps().is_empty() && self.laps.set.laps().is_empty() {
            return false;
        }
        let _span = tracing::trace_span!("laps").entered();
        let mut state = std::mem::take(&mut self.laps);
        // Every turn but the last refuses a row.
        while let Err((row, why)) = self.cut_all(&mut state) {
            for lap in state.next.laps_mut().iter_mut().filter(|l| l.row == row) {
                lap.refuse(why);
                let Some(&i) = self.seam_slot.get(lap.piece as usize) else {
                    continue;
                };
                let slot = &mut self.slots[i as usize];
                if let Some(on) = slot.fin.lapped.get_mut(lap.edge as usize) {
                    *on = false;
                }
                slot.finish_cut(input.doc_edges, &mut self.fin_ws);
            }
        }
        let mut label = self.first_lap_label();
        for lap in state.next.laps_mut() {
            if lap.problem.is_none() {
                lap.label = label;
                label = label.saturating_add(1);
            }
        }
        state.next.merged.sort_unstable();
        let glued = &state.next.merged;
        let merged = self.facings.merge(glued);
        let changed = state.next != state.set;
        if changed {
            std::mem::swap(&mut state.set, &mut state.next);
        }
        self.laps = state;
        // The pockets were found before: their letters come after these.
        let label = self.free_label();
        self.pockets.cuts.set_first_label(label);
        changed || merged
    }

    /// Every lap that is planned, its facing and the cut line of its piece; or the first row that
    /// has one that cannot be cut, and why.
    fn cut_all(&mut self, state: &mut LapState) -> Result<(), (u32, LapProblem)> {
        let LapState {
            next,
            joins,
            ws,
            cut,
            ..
        } = state;
        next.clear_parts();
        for k in 0..next.laps().len() {
            let (before, rest) = next.laps_mut().split_at_mut(k);
            let own = &mut rest[0];
            let Some(&slot) = self.seam_slot.get(own.piece as usize) else {
                continue;
            };
            if own.problem.is_some() {
                continue;
            }
            let (row, piece) = (own.row, own.piece);
            let fin = &mut self.slots[slot as usize].fin;
            // Two buttoned centres on a piece: the second goes on from the first.
            let mut before = before.iter().rev();
            let before = before.find(|l| l.piece == piece && l.problem.is_none());
            let input = LapInput {
                outline: &fin.opened,
                cut: before.map_or(&fin.plain, |l| &l.lap.cut),
                edge: own.edge,
                lap_mm: lap_mm(own.button_mm),
            };
            lap(&input, ws, &mut own.lap).map_err(|err| (row, err.into()))?;
            place(own, &fin.opened);
            copy_cut(&own.lap.cut, &mut fin.cut);
        }
        // The facings, when the width of every row is known.
        for k in 0..next.laps().len() {
            let Some(facing_in_mm) = row_facing_in_mm(next.laps(), k) else {
                continue;
            };
            let own = &mut next.laps_mut()[k];
            own.lap.facing_in_mm = facing_in_mm;
            let Some(&slot) = self.seam_slot.get(own.piece as usize) else {
                continue;
            };
            let own = &next.laps()[k];
            let (row, piece) = (own.row, own.piece);
            let fin = &self.slots[slot as usize].fin;
            let used = self.facings.joins(piece, own.edge, joins);
            let input = LapInput {
                outline: &fin.opened,
                cut: &fin.plain,
                edge: own.edge,
                lap_mm: lap_mm(own.button_mm),
            };
            let (part, laps, merged) = next.push_part();
            part.lap = to_u32(k);
            let done = face(&input, &laps[k].lap, &joins[..used], ws, &mut part.piece);
            let glued = done.map_err(|why| (row, why))?;
            merged.extend(glued.iter().map(|j| [j.facing, j.part]));
            cut_facing(
                part,
                fin,
                (input.edge, &laps[k].lap),
                (&self.facings, glued),
                cut,
            )
            .map_err(|err| {
                tracing::debug!(%err, "the facing of a front has no cut line");
                (row, LapProblem::Shape)
            })?;
        }
        Ok(())
    }

    /// The interfacing of every piece that is cut in it, mm of its length, as the cover of the print
    /// counts it ([`mou_pattern::interfacing`]); `None` without any.
    pub(super) fn interfacing_mm(&mut self) -> Option<f64> {
        let faced = !self.facings.parts().is_empty()
            || !self.laps.set.parts().is_empty()
            || !self.flies.set.parts().is_empty();
        let banded = !self.bands.parts().is_empty();
        if !faced && !banded && self.collars.set.parts().is_empty() {
            return None;
        }
        let times = |pair: bool| if pair { 2 } else { 1 };
        let borders = self.facings.parts().iter();
        let borders = borders.map(|p| Interfaced::new(&p.cut, times(p.pair), false));
        let fronts = self.laps.set.parts().iter();
        let fronts = fronts.map(|p| Interfaced::new(&p.cut, 2, false));
        let flies = self.flies.set.parts().iter();
        let flies = flies.filter(|p| p.part == FlyPart::Facing);
        let flies = flies.map(|p| Interfaced::new(&p.cut, 1, false));
        // Of the two of a collar and of its stand only one has it.
        let collars = self.collars.set.parts().iter();
        let collars = collars.map(|p| Interfaced::new(&p.cut, 1, false));
        // A cuff is cut for each sleeve.
        let bands = self.bands.parts().iter();
        let bands = bands.map(|p| Interfaced::new(&p.cut, times(p.cuff), true));
        let all = borders
            .chain(fronts)
            .chain(flies)
            .chain(collars)
            .chain(bands);
        let long = interfacing_mm(all, &mut self.laps.interfaced);
        (long > 0.0).then_some(long)
    }

    /// The laps of the view being built, and their facings on the table after those of the
    /// borders.
    /// The openings beside a centre buttoned all along, in the view being built.
    pub(super) fn refresh_spare(&mut self) {
        let spare = &mut self.next_view.spare_openings;
        spare.clear();
        let set = &self.laps.set;
        if set.held().next().is_none() {
            return;
        }
        for (side, way, other, place) in [
            (
                CentreSide::Front,
                OpenSide::Front,
                CurveId::CENTRE_BACK,
                ClosurePlace::CentreBack,
            ),
            (
                CentreSide::Back,
                OpenSide::Back,
                CurveId::CENTRE_FRONT,
                ClosurePlace::CentreFront,
            ),
        ] {
            let mut own = set.laps().iter().filter(|l| l.side == side);
            if !own.clone().any(|l| l.problem.is_none()) {
                continue;
            }
            // From border to border, and that lets the wearer in.
            let through = own.all(|l| l.problem.is_none() && l.caught == [None; 2]);
            let enters = self.entry.as_ref().is_some_and(|e| {
                e.way == Some(Way::Undone(way)) && !matches!(e.verdict, Verdict::No)
            });
            let enough = through && enters;
            let open = self.slots.iter().any(|slot| {
                let kinds = slot.shown.print.iter().zip(&slot.shown.line);
                let buttons = slot.centre_buttons().iter().map(|mm| *mm > 0);
                kinds.zip(buttons).any(|((kind, line), buttons)| {
                    let open = kind.is_some_and(|c| c.kind == CentreKind::Open);
                    open && !buttons && *line == other.0
                })
            });
            if open {
                spare.push(SpareOpening {
                    curve: other,
                    place,
                    kind: if enough {
                        SpareKind::Open
                    } else {
                        SpareKind::OpenNeeded
                    },
                });
            }
            if !enough {
                continue;
            }
            let zips = self.closures.closures.iter();
            for zip in zips.filter(|c| c.problem.is_none()) {
                let mut bands = self.bands.bands().iter().filter(|b| b.problem.is_none());
                let shut = bands.any(|b| {
                    let at = b.opening.map(|o| o.start.curve);
                    at != Some(other) && b.shut.contains(&zip.curve)
                });
                // One that only opens the hem lets a foot through, not the body.
                let at_hem = zip.fall >= 0.0 && zip.reaches == [false, true]
                    || zip.fall < 0.0 && zip.reaches == [true, false];
                if shut || !at_hem {
                    spare.push(SpareOpening {
                        curve: zip.curve,
                        place: zip.place,
                        kind: if shut {
                            SpareKind::ZipShut
                        } else {
                            SpareKind::Zip
                        },
                    });
                }
            }
        }
    }

    pub(super) fn refresh_laps(&mut self) {
        let (slots, seam_slot) = (&self.slots, &self.seam_slot);
        let slot = |piece: u32| slots.get(*seam_slot.get(piece as usize)? as usize);
        let set = &self.laps.set;
        let (view, geometry) = (&mut self.next_view, &mut self.next_geometry);
        view.laps.clear();
        view.laps.extend(set.laps().iter().filter_map(|l| {
            let slot = slot(l.piece)?;
            let origin = slot.fin.room().map_or(DVec2::ZERO, |b| b[0]);
            Some(LapView {
                piece: slot.id,
                edge: l.edge,
                lap_mm: lap_mm(l.button_mm),
                button_mm: l.button_mm,
                strip: push_points(geometry, l.lap.strip.iter().copied(), origin),
                holes: push_points(geometry, l.holes.iter().flatten().copied(), origin),
                buttons: push_points(geometry, l.buttons.iter().copied(), origin),
                problem: l.problem,
                label: l.label,
            })
        }));
        let first = self.flounces.set.cuts().len() + self.facings.parts().len();
        for (i, cut) in (first..).zip(set.parts()) {
            let lap = &set.laps()[cut.lap as usize];
            let origin = cut.room()[0];
            let at = self.at.get(slots.len() + i).copied();
            let at = at.unwrap_or(DVec2::ZERO) + origin;
            if i == view.extras.len() {
                view.extras.push(blank_extra());
            }
            let extra = &mut view.extras[i];
            extra.kind = ExtraKind::FrontFacing;
            (extra.band, extra.part, extra.parts) = (cut.lap, 0, 1);
            (*cut.name).clone_into(&mut extra.name);
            extra.label = lap.label;
            extra.at_mm = [narrow(at.x), narrow(at.y)];
            extra.len_mm = cut.piece.edges[0].len_mm;
            extra.height_mm = lap_mm(lap.button_mm) + lap.lap.facing_in_mm;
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

/// Puts the links in rows, and the buttons of every row on its laps.
fn find_rows(state: &mut LapState) {
    let LapState {
        next,
        links,
        open_ends,
        crossings,
        at_mm,
        ..
    } = state;
    // Every other centre left open, those with other buttons too.
    let goes_open = |of: &Link, end: usize| {
        let to = of.ends[end];
        let mut open = open_ends.iter().copied();
        let mut buttoned = links.iter().map(|l| (l.back, l.ends));
        let meets = |(back, ends): (bool, [DVec3; 2])| {
            back == of.back && ends[1 - end].distance(to) <= SAME_END_MM
        };
        of.across[end].is_some() && (open.any(meets) || buttoned.any(meets))
    };
    let goes_on = |a: &Link, b: &Link| {
        (a.back, a.button_mm.to_bits()) == (b.back, b.button_mm.to_bits())
            && a.ends[1].distance(b.ends[0]) <= SAME_END_MM
    };
    for row in links.chunk_by(goes_on) {
        crossings.clear();
        let (mut long, mut bust, mut first) = (0.0, None, u32::MAX);
        for link in row {
            if long > 0.0 {
                crossings.push(long);
            }
            bust = bust.or(link.bust_mm.map(|mm| long + mm));
            long += link.len_mm;
            first = first.min(link.lap);
        }
        let spec = ButtonSpec {
            mm: row[0].button_mm,
            bust_at_mm: bust,
            to_hem: row[row.len() - 1].to_hem,
            seams_at_mm: crossings,
        };
        let problem = if row.iter().any(|l| l.closed) {
            Some(LapProblem::Closure)
        } else if goes_open(&row[0], 0) || goes_open(&row[row.len() - 1], 1) {
            Some(LapProblem::Beyond)
        } else {
            buttons(long, &spec, at_mm).err().map(LapProblem::from)
        };
        let mut from = 0.0;
        for (k, link) in row.iter().enumerate() {
            let lap = &mut next.laps_mut()[link.lap as usize];
            lap.row = first;
            lap.caught = [
                link.across[0].filter(|_| k == 0),
                link.across[1].filter(|_| k + 1 == row.len()),
            ];
            if let Some(why) = problem {
                lap.refuse(why);
                continue;
            }
            let own = at_mm.iter().map(|at| at - from);
            let own = own.filter(|at| (0.0..=link.len_mm).contains(at));
            lap.buttons_mm.extend(own);
            from += link.len_mm;
        }
    }
}

/// Puts the buttons and the buttonholes of `lap` on `outline`.
fn place(lap: &mut GarmentLap, outline: &PatternPiece) {
    lap.buttons.clear();
    lap.holes.clear();
    let len = outline.edges[lap.edge as usize].len_mm;
    for &mm in &lap.buttons_mm {
        let mm = if lap.downward { mm } else { len - mm };
        let Some((at, along)) = along_edge(outline, lap.edge, mm) else {
            continue;
        };
        // Out of the piece, which the outline has on its left (y down).
        let out = along.perp();
        lap.buttons.push(at);
        lap.holes
            .push([at - out * lap.button_mm, at + out * HOLE_PAST_MM]);
    }
}

/// Writes into `out` the facing of the lap `lap` with as many of `joins` glued as it takes: all,
/// or the first it takes alone, or none. Which.
fn face<'a>(
    input: &LapInput<'_>,
    lap: &Lap,
    joins: &'a [LapJoin],
    ws: &mut LapWorkspace,
    out: &mut PatternPiece,
) -> Result<&'a [LapJoin], LapProblem> {
    if let [a, b] = joins
        && front_facing(input, lap, &[a.join(), b.join()], ws, out).is_ok()
    {
        return Ok(joins);
    }
    for join in joins.chunks(1) {
        if front_facing(input, lap, &[join[0].join()], ws, out).is_ok() {
            return Ok(join);
        }
    }
    front_facing(input, lap, &[], ws, out)?;
    Ok(&[])
}

/// The cut line of the facing `part` along edge `edge` of the piece of `fin`: at its ends the
/// margins of the garment, but at the hem, where it is sewn on the line of the hem and turned; at
/// the far ends of the parts glued to it those they had.
fn cut_facing(
    part: &mut LapFacingCut,
    fin: &Finish,
    (edge, lap): (u32, &Lap),
    (facings, glued): (&FacingSet, &[LapJoin]),
    ws: &mut AllowanceWorkspace,
) -> Result<(), AllowanceError> {
    let [before, after] = beside(&fin.opened, edge).map(|k| {
        if hem(fin, k) {
            LAP_MARGIN_MM
        } else {
            fin.widths.get(k).copied().unwrap_or(LAP_MARGIN_MM)
        }
    });
    let count = part.piece.edges.len().clamp(4, FACING_EDGES);
    let mut widths = [0.0; FACING_EDGES];
    widths[0] = LAP_MARGIN_MM;
    widths[1] = after;
    widths[count - 1] = before;
    for join in glued {
        let facing = &facings.facings()[join.facing as usize];
        let margins = facing.fits[join.part as usize].margins_mm;
        // The part has its sewn edge, end B, the inner edge and end A.
        if join.top {
            widths[count - 2] = margins[3];
        } else {
            widths[2] = margins[1];
        }
    }
    let allowances = Allowances {
        widths: &widths[..count],
        centre_x: f64::NAN,
        centre: &[],
    };
    let sewing = Sewing {
        legs: &[],
        free: &[false; FACING_EDGES],
    };
    cut_line_with(&part.piece, allowances, sewing, ws, &mut part.cut)?;
    match_corners(lap, &part.piece, &mut part.cut);
    part.notches.clear();
    for join in glued {
        // The sewn edge of the part is the first stretch of the end at the top, the last of the
        // one at the bottom.
        let edge = if join.top { count - 1 } else { 1 };
        let from = if join.top {
            0.0
        } else {
            part.piece.edges[edge].len_mm - join.piece.edges[0].len_mm
        };
        let darts = join.darts_mm.iter();
        let darts = darts.filter_map(|mm| dart_notch(&part.piece, to_u32(edge), from + mm));
        part.notches.extend(darts);
    }
    let widths = &widths[..count];
    notch_marks(
        &part.piece,
        widths,
        &part.cut,
        &part.notches,
        &mut part.marks,
    );
    Ok(())
}

/// The seams that take the end of a row of buttons.
fn caught(set: &LapSet) -> impl Iterator<Item = u32> + Clone + '_ {
    set.held().flat_map(|l| l.caught).flatten()
}

/// Puts the seams that take the end of a row of buttons after the others, before the hem, as the PDF
/// does: the two fronts are finished and one over the other by then.
pub(super) fn caught_last(set: &LapSet, seams: &SeamTable, steps: &mut [SeamStep]) {
    if caught(set).next().is_none() {
        return;
    }
    let catches = |s: &SeamStep| {
        let mut own = s.seams.clone().filter_map(|n| seams.seams.get(n as usize));
        own.any(|s| s.kind == SeamKind::Join && caught(set).any(|c| c == s.label))
    };
    steps.sort_by_key(|s| (s.kind == StepKind::Hem, catches(s)));
}

/// The centre whose two buttoned sides a waistband goes over, sewn to both as one piece: the first,
/// as in the print, by its rule. `count`: the edges of a piece.
pub(super) fn crossed_centre(
    set: &LapSet,
    bands: &BandSet,
    edging: &[Edging],
    count: impl Fn(u32) -> usize,
) -> Option<ClosurePlace> {
    let crossed = |l: &&GarmentLap| {
        let at = [l.piece, l.edge];
        let bands = bands.bands().iter().filter(|b| b.problem.is_none());
        let bands = bands.map(|b| (b.sewn_edges(), b.opens()));
        strip_crosses(at, edging)
            || band_crosses(at, l.side == CentreSide::Back, count(l.piece), bands)
    };
    set.held().find(crossed).map(|l| match l.side {
        CentreSide::Front => ClosurePlace::CentreFront,
        CentreSide::Back => ClosurePlace::CentreBack,
    })
}

/// Puts in `sewing` a step for every row of buttons, right before the first step that finishes a
/// border, or before the hem, as its facing is sewn on in one go with theirs; but before a seam
/// that takes an end of the row ([`GarmentLap::caught`]), where the two fronts must lie finished
/// one over the other, tacked: a step of its own. And one at the end, for the buttonholes and the buttons.
pub(super) fn lap_steps(set: &LapSet, facings: &FacingSet, sewing: &mut Vec<SewingStepView>) {
    use SewingStepKind::{
        Band, Bias, Close, Facing, Gathered, Hem, OpenEdges, Overlap, Seam, Slit, WaistStrip, Zip,
    };
    let step = |kind, label, count| SewingStepView {
        kind,
        label,
        count,
        opening: None,
        closure: None,
        place: None,
        bias: None,
    };
    let catches = |s: &SewingStepView| {
        matches!(s.kind, Seam | Gathered | Close)
            && caught(set).any(|seam| (s.label..s.label + s.count).contains(&seam))
    };
    // The facings of the borders are sewn with those of the fronts, before such a seam; not one
    // turned back beside a zip that is put in after it, unless it is in one piece with them.
    if let Some(at) = sewing.iter().position(catches) {
        let late = sewing[at..].iter().any(|s| s.kind == Zip);
        sewing[at..].sort_by_key(|s| s.kind != Facing || late && facings.waits(s.label));
    }
    for (k, lap) in (0..).zip(set.laps()) {
        if lap.problem.is_some() || lap.row != k {
            continue;
        }
        let count = to_u32(set.held().filter(|l| l.row == k).count());
        let after = |s: &SewingStepView| {
            let finish = matches!(
                s.kind,
                Facing | Overlap | OpenEdges | Bias | WaistStrip | Band
            );
            finish
                || matches!(s.kind, SewingStepKind::Collar | SewingStepKind::Cuff)
                || matches!(s.kind, Slit | Hem)
                || catches(s)
        };
        let at = sewing.iter().position(after).unwrap_or(sewing.len());
        sewing.insert(at, step(SewingStepKind::Lap, lap.label, count));
        sewing.push(step(SewingStepKind::Buttons, lap.label, count));
    }
    if let Some(at) = sewing.iter().position(catches) {
        sewing.insert(at, step(Overlap, 0, 0));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::bands::HeldLap;
    use crate::scene::pattern::held_laps;

    /// The bands read the laps that hold and no other, whatever the reason.
    #[test]
    fn a_refused_lap_is_not_one_of_the_bands() {
        let mut set = LapSet::default();
        for (piece, why) in (0..).zip([
            Some(LapProblem::Short),
            Some(LapProblem::Bent),
            Some(LapProblem::Shape),
            None,
            Some(LapProblem::Closure),
            Some(LapProblem::Beyond),
            Some(LapProblem::Crotch),
        ]) {
            let lap = set.push();
            (lap.piece, lap.edge, lap.button_mm) = (piece, 2, 18.0);
            if let Some(why) = why {
                lap.refuse(why);
            }
        }
        let held: Vec<_> = held_laps(&set, false).collect();
        let (piece, edge, lap_mm, button_mm) = (3, 2, 18.0, 18.0);
        assert_eq!(
            held,
            [HeldLap {
                piece,
                edge,
                lap_mm,
                top_mm: 0.0,
                button_mm
            }]
        );
    }
}
