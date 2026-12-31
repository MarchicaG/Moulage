//! What a tap would take off the pattern (M8): a zip put in the seam a flounce is sewn into leaves the
//! flounce in the document but nowhere on the garment, and nobody wants to find that out after.
//!
//! The answer is that of the finish itself, not a second set of rules: the finders run on a copy of the
//! settings with what the tap would add ([`PatternScene::losses`]), in buffers of their own that are
//! swapped with those of the table and swapped back ([`TrialState`]). Nothing the table shows changes.

use glam::DVec2;
use mou_mesh::body::passage::ADULT_HAND_MM;
use mou_pattern::allowance::{Allowances, CutLine, Sewing, Wide, cut_line_wide};
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::Rings;
use mou_pattern::seams::SeamTable;
use mou_pattern::sheet::CentreSide;

use super::{
    BandBuffers, FinishWs, Opening, OutlineCentre, PatternInput, PatternScene, SeamsOf,
    ShownCentre, Slot, collars, decide, flounces, fly, held_laps, hooks, laps, outline_kind,
    pockets, slits, straight_run,
};
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, Edges, PieceId};
use crate::scene::bands::{BandSet, CUFF_LEN_MIN_MM};
use crate::scene::closures::ClosureSet;
use crate::scene::collars::{COLLAR_FRONT_BUTTON_MM, CollarSet};
use crate::scene::entry::{EntryOpenings, NO_ROOM_MM, Verdict};
use crate::scene::facings::FacingSet;
use crate::scene::fly::FlySet;
use crate::scene::laps::LapSet;
use crate::update::{CuffProblem, LapProblem, Lost};

const CENTRES: [CurveId; 2] = [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK];

/// What a tap puts, with the line it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Put {
    Zip(CurveId),
    /// The zip there is taken off.
    NoZip,
    Slit(CurveId),
    Pocket(CurveId),
    Band(CurveId),
    Facing(CurveId),
    /// The collar of a neckline, with the buttons of its tap down a front that is closed.
    Collar(CurveId, bool),
    /// A strip cut on the bias in the place of the finish of a neckline: that finish is taken off.
    Bias,
    Cuff(CurveId),
    /// The cuff there is taken off.
    NoCuff,
    /// A zip down the front, which is sewn all along for it.
    FrontZip,
    /// With the centres it sews, front and back.
    Elastic(CurveId, [bool; 2]),
    /// The elastic there is taken off.
    NoElastic,
    /// Down a centre, with buttons of this many mm.
    Buttons(CurveId, u8),
    /// The centre of one piece laid on the fold, sewn or left open.
    Centre(EdgeKey, CentreKind),
}

impl Put {
    /// It changes how a centre is, and so the seams.
    pub(crate) const fn moves_centre(self) -> bool {
        match self {
            Self::Centre(..) | Self::FrontZip => true,
            Self::Elastic(_, [front, back]) => front || back,
            _ => self.buttons().is_some(),
        }
    }

    /// The centre whose buttons go by the tap itself, or are changed for others: nobody asks.
    const fn own_buttons(self) -> Option<CurveId> {
        match self {
            Self::Buttons(centre, _) => Some(centre),
            Self::Centre(edge, _) => Some(edge.curve),
            _ => None,
        }
    }

    /// The buttons it puts: the centre and how wide they are, mm.
    pub(crate) const fn buttons(self) -> Option<(CurveId, u8)> {
        match self {
            Self::Buttons(centre, mm) => Some((centre, mm)),
            Self::Collar(_, true) => Some((CurveId::CENTRE_FRONT, COLLAR_FRONT_BUTTON_MM)),
            _ => None,
        }
    }
}

/// What the pattern would be with a [`Put`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tried {
    /// What would be gone.
    pub lost: Lost,
    /// The garment, that can be put on now, no more could.
    pub shut_out: bool,
    /// Why the cuff would not hold.
    pub cuff: Option<CuffProblem>,
    /// A piece is laid with another line straight, or a hem let down ends at another centre: what holds is
    /// known only on the pattern made so.
    pub lays_anew: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Zip,
    Fly,
    Slit,
    Pocket,
    Band,
    Facing,
    Flounce,
    Collar,
    Cuff,
    Buttons,
    Elastic,
}

/// Another set of all that is found at a finish after the seams; after a trial, junk to write over.
#[derive(Default)]
pub(super) struct TrialState {
    closures: ClosureSet,
    openings: Vec<Opening>,
    slits: slits::SlitState,
    pockets: pockets::PocketState,
    flies: fly::FlyState,
    flounces: flounces::FlounceState,
    bands: BandSet,
    band_ws: BandBuffers,
    facings: FacingSet,
    collars: collars::CollarState,
    /// Per slot.
    marks: Vec<SlotMarks>,
    laps: laps::LapState,
    /// Per slot.
    cuts: Vec<SlotCuts>,
    /// The rows of buttons that hold once their centre is laid straight.
    laid: Vec<u32>,
    seam_table: SeamTable,
    seams_made: u64,
    /// The rings of the check "can it be put on?", and the openings it was asked with.
    rings: Rings,
    opens: EntryOpenings,
    /// Per slot.
    shown: Vec<ShownCentre>,
    hems: Vec<TrialHem>,
    hem_refused: Vec<(u32, PieceId)>,
    before: Vec<(Kind, CurveId)>,
    after: Vec<(Kind, CurveId)>,
}

/// What the finders tell a slot of its edges.
#[derive(Default)]
struct SlotMarks {
    zip: Vec<bool>,
    wide: Vec<Wide>,
    banded: Vec<bool>,
    faced: Vec<bool>,
    flounced: Vec<bool>,
    turned: Vec<f64>,
    lapped: Vec<bool>,
}

impl SlotMarks {
    fn swap(&mut self, slot: &mut Slot) {
        let fin = &mut slot.fin;
        std::mem::swap(&mut self.zip, &mut fin.zip);
        std::mem::swap(&mut self.wide, &mut fin.next_wide);
        std::mem::swap(&mut self.banded, &mut fin.banded);
        std::mem::swap(&mut self.faced, &mut fin.faced);
        std::mem::swap(&mut self.flounced, &mut fin.flounced);
        std::mem::swap(&mut self.turned, &mut fin.turned);
        std::mem::swap(&mut self.lapped, &mut fin.lapped);
    }
}

/// The cut line of a slot the laps are cut on.
#[derive(Default)]
struct SlotCuts {
    widths: Vec<f64>,
    raw: Vec<bool>,
    plain: CutLine,
    cut: CutLine,
}

impl SlotCuts {
    fn swap(&mut self, slot: &mut Slot) {
        let fin = &mut slot.fin;
        std::mem::swap(&mut self.widths, &mut fin.widths);
        std::mem::swap(&mut self.raw, &mut fin.raw);
        std::mem::swap(&mut self.plain, &mut fin.plain);
        std::mem::swap(&mut self.cut, &mut fin.cut);
    }
}

impl TrialState {
    fn swap(&mut self, of: &mut PatternScene) {
        std::mem::swap(&mut self.closures, &mut of.closures);
        std::mem::swap(&mut self.openings, &mut of.openings);
        std::mem::swap(&mut self.slits, &mut of.slits);
        std::mem::swap(&mut self.pockets, &mut of.pockets);
        std::mem::swap(&mut self.flies, &mut of.flies);
        std::mem::swap(&mut self.flounces, &mut of.flounces);
        std::mem::swap(&mut self.bands, &mut of.bands);
        std::mem::swap(&mut self.band_ws, &mut of.band_ws);
        std::mem::swap(&mut self.facings, &mut of.facings);
        std::mem::swap(&mut self.collars, &mut of.collars);
        std::mem::swap(&mut self.rings, &mut of.entry_ws.rings);
        self.marks.resize_with(of.slots.len(), SlotMarks::default);
        for (marks, slot) in self.marks.iter_mut().zip(&mut of.slots) {
            marks.swap(slot);
        }
    }

    /// What a [`Put::moves_centre`] changes before the finders run: how the centres are, and so the seams.
    fn swap_centres(&mut self, of: &mut PatternScene) {
        std::mem::swap(&mut self.seam_table, &mut of.seam_table);
        std::mem::swap(&mut self.seams_made, &mut of.seams_made);
        self.shown.resize_with(of.slots.len(), ShownCentre::default);
        for (shown, slot) in self.shown.iter_mut().zip(&mut of.slots) {
            std::mem::swap(shown, &mut slot.shown);
        }
    }
}

/// A piece whose centre is as the tap makes it: its folds, and its outline where that has other hems.
#[derive(Default)]
struct TrialHem {
    on_fold: Vec<bool>,
    opened: PatternPiece,
    /// Swapped with those of the slot.
    moved: bool,
}

impl TrialHem {
    fn swap(&mut self, slot: &mut Slot) {
        if self.moved {
            std::mem::swap(&mut self.on_fold, &mut slot.fin.on_fold);
            std::mem::swap(&mut self.opened, &mut slot.fin.opened);
        }
    }
}

impl TrialState {
    /// Which hems hold with the centres as they are now, `shown`: one that a fold does not let down may
    /// come down once the centre is open, and what is sewn there then has another border. A piece with
    /// openings keeps the outline it has.
    fn swap_hems(&mut self, of: &mut PatternScene, input: &PatternInput<'_>) {
        self.hems.resize_with(of.slots.len(), TrialHem::default);
        let mut any = false;
        for (own, slot) in self.hems.iter_mut().zip(&mut of.slots) {
            let fin = &mut slot.fin;
            own.on_fold.clone_from(&fin.on_fold);
            let kinds = own.on_fold.iter_mut().zip(&slot.shown.kinds);
            for (on_fold, kind) in kinds.filter(|(_, kind)| kind.is_some()) {
                *on_fold = *kind == Some(OutlineCentre::Fold);
            }
            own.moved = false;
            any |= !fin.drops.is_empty() && own.on_fold != fin.on_fold;
        }
        if !any {
            return;
        }
        for (own, slot) in self.hems.iter_mut().zip(&mut of.slots) {
            std::mem::swap(&mut own.on_fold, &mut slot.fin.on_fold);
        }
        let edges = input.doc_edges;
        let drops = edges.drops().map(|(c, mm)| (c.0, mm));
        let refused = &mut self.hem_refused;
        decide(
            &mut of.slots,
            drops,
            edges,
            false,
            None,
            &mut of.fin_ws,
            refused,
        );
        for (own, slot) in self.hems.iter_mut().zip(&mut of.slots) {
            let fin = &mut slot.fin;
            let holds = |c: u32| self.hem_refused.iter().all(|r| r.0 != c);
            let mut held = fin.drops.iter().filter(|d| holds(d.0));
            let same = fin
                .applied
                .iter()
                .all(|a| held.next().is_some_and(|h| h.0 == a.0));
            own.moved = !(same && held.next().is_none()) && fin.spreads.is_empty();
            if own.moved {
                std::mem::swap(&mut own.opened, &mut fin.opened);
                std::mem::swap(&mut fin.opened, &mut fin.work);
            } else {
                std::mem::swap(&mut own.on_fold, &mut fin.on_fold);
            }
        }
    }
}

/// How wide the piece is `up` mm up from its edges along `curve`: from side to side, there where each
/// has come that far. `None` if it has none, or no sides.
fn width_above(piece: &PatternPiece, curve: CurveId, up: f64) -> Option<f64> {
    let n = piece.edges.len();
    let on = |k: usize| piece.edges[k % n].curve == curve.0;
    let first = (0..n).find(|&k| on(k) && !on(k + n - 1))?;
    let last = (first..first + n).take_while(|&k| on(k)).last()?;
    let line = |k: usize| {
        let line = &piece.edges[k % n].line;
        piece.points.get(line.start as usize..line.end as usize)
    };
    // From the corner of the edge along the side.
    let along = |side: &mut dyn Iterator<Item = DVec2>| {
        let (mut at, mut left) = (side.next()?, up);
        for next in side {
            let step = at.distance(next);
            if step >= left {
                return Some(at.move_towards(next, left));
            }
            (at, left) = (next, left - step);
        }
        None
    };
    let before = along(&mut line(first + n - 1)?.iter().rev().copied())?;
    let after = along(&mut line(last + 1)?.iter().copied())?;
    Some(before.distance(after))
}

/// What of `before` is not in `after`, for the tap `put`; nothing if the pattern would not have it `there`.
fn gone(put: Put, before: &[(Kind, CurveId)], after: &[(Kind, CurveId)], there: bool) -> Lost {
    let mut lost = Lost::default();
    let gone = before.iter().filter(|own| there && !after.contains(own));
    for &(kind, curve) in gone {
        match kind {
            // Its fly is said.
            Kind::Zip => lost.zip |= !before.contains(&(Kind::Fly, curve)),
            Kind::Fly => lost.fly = true,
            Kind::Slit => lost.slit = true,
            Kind::Pocket => lost.pocket = true,
            Kind::Band => lost.band = true,
            Kind::Facing => lost.facing = true,
            Kind::Flounce => lost.flounce = true,
            Kind::Collar => lost.collar = true,
            Kind::Cuff => lost.cuff = true,
            Kind::Buttons => lost.buttons |= put.own_buttons() != Some(curve),
            Kind::Elastic => lost.elastic = true,
        }
    }
    // What is taken off goes by the tap itself: nobody asks.
    match put {
        Put::NoZip => (lost.zip, lost.fly) = (false, false),
        Put::NoCuff => lost.cuff = false,
        Put::NoElastic => lost.elastic = false,
        _ => {}
    }
    lost
}

impl PatternScene {
    /// Whether a cuff refused for `why` where the sleeve ends now may well hold where it goes, `up` mm
    /// higher: the end is too narrow here, and wide enough there.
    pub(crate) fn wide_above(&self, curve: CurveId, up: f64, why: CuffProblem) -> bool {
        let width = |up: f64| {
            let pieces = self.slots.iter().map(|s| &s.fin.opened);
            let widths = pieces.filter_map(|p| width_above(p, curve, up));
            widths.fold(0.0, |a, b| a + b)
        };
        let least = match why {
            CuffProblem::Length => CUFF_LEN_MIN_MM,
            CuffProblem::NoSeam => {
                let body = self.entry_ws.body.as_ref();
                body.map_or(ADULT_HAND_MM, |b| b.girths.hand.needed_mm()) + NO_ROOM_MM
            }
            _ => return false,
        };
        width(0.0) < least && width(up) >= least
    }

    /// Whether the pattern has anything a tap could take away.
    pub(crate) fn has_extras(&self) -> bool {
        !(self.closures.closures.is_empty()
            && self.slits.set.closures.is_empty()
            && self.pockets.set.pockets.is_empty()
            && self.bands.is_empty()
            && self.facings.is_empty()
            && self.collars.set.is_empty()
            && self.flounces.set.is_empty()
            && self.laps.set.held().next().is_none())
    }

    /// Whether the garment has a pocket that holds.
    pub(crate) fn has_pockets(&self) -> bool {
        self.pockets.set.pockets.iter().any(|p| p.problem.is_none())
    }

    /// Whether buttons hold down the centre `curve`.
    pub(crate) fn has_buttons(&self, curve: CurveId) -> bool {
        let mut held = self.laps.set.laps().iter().filter(|l| l.problem.is_none());
        held.any(|l| {
            let slot = self.seam_slot.get(l.piece as usize);
            let slot = slot.and_then(|&slot| self.slots.get(slot as usize));
            slot.and_then(|slot| slot.fin.opened.edges.get(l.edge as usize))
                .is_some_and(|edge| edge.curve == curve.0)
        })
    }

    /// The line of the collar on the neckline `curve` is part of, if it holds.
    pub(crate) fn collar_beside(&self, curve: CurveId) -> Option<CurveId> {
        let line = |(piece, edge): (u32, u32)| {
            let slot = self
                .slots
                .get(*self.seam_slot.get(piece as usize)? as usize)?;
            Some(CurveId(slot.fin.opened.edges.get(edge as usize)?.curve))
        };
        let mut held = self.collars.set.held();
        let on = held.find(|c| c.curve == curve || c.sewn_edges().any(|e| line(e) == Some(curve)));
        on.map(|c| c.curve)
    }

    /// What is on the pattern now and is not on `laid`, the same garment as the tap `put` makes it.
    pub(crate) fn lost_on(&self, laid: &Self, put: Put) -> Lost {
        let held = |of: &Self| {
            let mut out = Vec::new();
            let flounce = of.flounces.set.held().map(|f| f.curve);
            let own = (of.flies.shown(), &of.collars.set, &of.laps.set);
            of.push_held(own, flounce, &mut out);
            out
        };
        gone(put, &held(self), &held(laid), true)
    }

    /// What is on the pattern now and would not be once `put` is there; nothing if the pattern would
    /// not have `put` either, but for the centres, which are as it says in any case; and whether the
    /// wearer would still get in. `input` has the settings of the document with `put` in them; the
    /// buttons are put here. For a table that is settled.
    pub(crate) fn losses(&mut self, put: Put, input: &PatternInput<'_>) -> Tried {
        let worn = self.entry.as_ref().is_some_and(|e| e.verdict.lets_in());
        let mut trial = std::mem::take(&mut self.trial);
        trial.before.clear();
        let flounce = self.flounces.set.held().map(|f| f.curve);
        let of_now = (self.flies.shown(), &self.collars.set, &self.laps.set);
        self.push_held(of_now, flounce, &mut trial.before);
        trial.swap(self);
        if put.moves_centre() {
            self.move_centres(&mut trial, put, input);
        }
        // The pieces are not opened again: a border a centre no longer lets open has no elastic.
        let shut = match put {
            Put::Centre(edge, _) => self.shut_elastics(edge.piece),
            _ => Vec::new(),
        };
        let lays_anew = put.moves_centre() && {
            let mut slots = self.slots.iter().zip(&trial.shown);
            slots.any(|(slot, was)| {
                // A hem let down holds or not by how the centre it ends at is.
                let hem = !slot.fin.drops.is_empty() && slot.shown.kinds != was.kinds;
                hem || slot.lays_anew()
            })
        };
        self.find_trial(&mut trial, input);
        self.free_elastics(&shut);
        trial.after.clear();
        let flounce = self.flounces.next.held().map(|f| f.curve);
        let found = (self.flies.found(), &self.collars.next, &self.laps.set);
        self.push_held(found, flounce, &mut trial.after);
        std::mem::swap(&mut trial.opens, &mut self.entry_ws.openings);
        let then = worn.then(|| self.check_entry(input, None)).flatten();
        std::mem::swap(&mut trial.opens, &mut self.entry_ws.openings);
        let cuff = match put {
            Put::Cuff(curve) => {
                let mut cuffs = self.bands.cuffs().iter();
                cuffs
                    .find(|c| c.band.curve == curve)
                    .and_then(|c| c.problem)
            }
            _ => None,
        };
        let there = match put {
            // The centre is not sewn with them, also where they do not hold.
            Put::Buttons(..)
            | Put::Centre(..)
            | Put::NoZip
            | Put::Bias
            | Put::NoCuff
            | Put::NoElastic => true,
            Put::Zip(c) => trial.after.contains(&(Kind::Zip, c)),
            Put::FrontZip => trial.after.contains(&(Kind::Zip, CurveId::CENTRE_FRONT)),
            Put::Slit(c) => trial.after.contains(&(Kind::Slit, c)),
            Put::Pocket(c) => trial.after.contains(&(Kind::Pocket, c)),
            Put::Band(c) => trial.after.contains(&(Kind::Band, c)),
            Put::Facing(c) => trial.after.contains(&(Kind::Facing, c)),
            Put::Collar(c, _) => trial.after.contains(&(Kind::Collar, c)),
            Put::Cuff(c) => trial.after.contains(&(Kind::Cuff, c)),
            Put::Elastic(c, _) => trial.after.contains(&(Kind::Elastic, c)),
        };
        trial.swap(self);
        std::mem::swap(&mut trial.laps, &mut self.laps);
        if put.moves_centre() {
            trial.swap_centres(self);
            for (own, slot) in trial.hems.iter_mut().zip(&mut self.slots) {
                own.swap(slot);
            }
        }
        let lost = gone(put, &trial.before, trial.after.as_slice(), there);
        self.trial = trial;
        Tried {
            lost,
            shut_out: then.is_some_and(|e| e.verdict == Verdict::No),
            cuff,
            lays_anew,
        }
    }

    /// Makes the centres as `put` has them, and the hems and the seams with them.
    fn move_centres(&mut self, trial: &mut TrialState, put: Put, input: &PatternInput<'_>) {
        trial.swap_centres(self);
        for (slot, was) in self.slots.iter_mut().zip(&trial.shown) {
            slot.shown.clone_from(was);
            let (id, mesh, shown) = (slot.id, &slot.mesh, &mut slot.shown);
            if let Some((centre, mm)) = put.buttons() {
                shown.button(centre, mm, |edge| hooks(mesh, edge, input.body));
            }
            if let Put::Centre(edge, kind) = put
                && edge.piece == id
            {
                shown.put(edge.curve, |_| (outline_kind(kind), 0, 0));
            }
            if put == Put::FrontZip {
                let sewn = outline_kind(CentreKind::Seam);
                shown.put(CurveId::CENTRE_FRONT, |_| (sewn, 0, 0));
            }
            if let Put::Elastic(_, sewn) = put {
                for (centre, _) in CENTRES.into_iter().zip(sewn).filter(|(_, on)| *on) {
                    shown.sew(centre);
                }
            }
        }
        trial.swap_hems(self, input);
        self.find_seams(input.pieces, SeamsOf::Lengthened);
    }

    /// The part of [`PatternScene::finish`] between the seams and the laps. The laps on the table go to
    /// `trial`, and those found are in their place: swapped back by who calls.
    fn find_trial(&mut self, trial: &mut TrialState, input: &PatternInput<'_>) {
        self.find_closures(input);
        self.find_flies(input);
        self.find_opening(input);
        self.find_slits(input);
        self.find_bands(input);
        std::mem::swap(&mut trial.laps, &mut self.laps);
        self.find_laps(trial, input);
        // The bands start at them.
        let collars = self.collars.next.held().count();
        if !held_laps(&self.laps.set, true).eq(held_laps(&trial.laps.set, true)) {
            self.find_bands(input);
            if self.collars.next.held().count() != collars {
                self.find_laps(trial, input);
            }
        }
        self.find_pockets(input);
    }

    /// The laps the pattern would have, those that cannot be cut refused.
    fn find_laps(&mut self, trial: &mut TrialState, input: &PatternInput<'_>) {
        self.plan_laps(input.body);
        if self.laps.next.held().next().is_some() {
            trial.cuts.resize_with(self.slots.len(), SlotCuts::default);
            for (own, slot) in trial.cuts.iter_mut().zip(&mut self.slots) {
                own.swap(slot);
            }
            self.refuse_laps(&mut trial.laid, input.doc_edges);
            for (own, slot) in trial.cuts.iter_mut().zip(&mut self.slots) {
                own.swap(slot);
            }
        }
        self.laps.take_planned();
    }

    /// The rows planned that cannot be cut are refused, as [`PatternScene::cut_laps`] does: they take
    /// nothing away. A piece has one centre laid straight, and the tap may make it another.
    fn refuse_laps(&mut self, laid: &mut Vec<u32>, edges: &Edges) {
        let mut state = std::mem::take(&mut self.laps);
        laid.clear();
        for k in 0..state.next.laps().len() {
            let own = &state.next.laps()[k];
            let slot = self.slot_of(own.piece).filter(|_| own.problem.is_none());
            let Some(slot) = slot.map(|i| &self.slots[i]) else {
                continue;
            };
            let row = own.row;
            match (slot.straight_now(own.edge), slot.straight_then(own.edge)) {
                (false, true) => laid.push(row),
                (true, false) => self.refuse_row(&mut state.next, (row, LapProblem::Bent)),
                _ => {}
            }
        }
        let laps = state.next.laps();
        laid.retain(|&row| laps.iter().all(|l| l.row != row || l.problem.is_none()));
        for slot in &mut self.slots {
            if slot.fin.lapped.contains(&true) {
                slot.cut_plain(edges, &mut self.fin_ws);
            }
        }
        // Every turn but the last leaves a row out; one that is to be laid straight holds all the same.
        while let Err((row, why)) = self.cut_all(&mut state) {
            if why == LapProblem::Bent && laid.contains(&row) {
                let own = state.next.laps_mut().iter_mut();
                own.filter(|l| l.row == row)
                    .for_each(|l| l.problem = Some(why));
                continue;
            }
            self.refuse_row(&mut state.next, (row, why));
            for k in 0..state.next.laps().len() {
                let own = &state.next.laps()[k];
                if let Some(slot) = self.slot_of(own.piece).filter(|_| own.row == row) {
                    self.slots[slot].cut_plain(edges, &mut self.fin_ws);
                }
            }
        }
        let own = state.next.laps_mut().iter_mut();
        for lap in own.filter(|l| laid.contains(&l.row) && l.problem == Some(LapProblem::Bent)) {
            lap.problem = None;
        }
        self.laps = state;
    }

    fn slot_of(&self, piece: u32) -> Option<usize> {
        let slot = *self.seam_slot.get(piece as usize)? as usize;
        (slot < self.slots.len()).then_some(slot)
    }

    /// The laps of `row` are refused, and their edges have a margin again.
    fn refuse_row(&mut self, laps: &mut LapSet, (row, why): (u32, LapProblem)) {
        for lap in laps.laps_mut().iter_mut().filter(|l| l.row == row) {
            lap.refuse(why);
            let slot = self.slot_of(lap.piece);
            let on = slot.and_then(|i| self.slots[i].fin.lapped.get_mut(lap.edge as usize));
            if let Some(on) = on {
                *on = false;
            }
        }
    }

    /// What holds of all that is sewn to a line.
    fn push_held(
        &self,
        (flies, collars, laps): (&FlySet, &CollarSet, &LapSet),
        flounce: Option<CurveId>,
        out: &mut Vec<(Kind, CurveId)>,
    ) {
        for (set, kind) in [(&self.closures, Kind::Zip), (&self.slits.set, Kind::Slit)] {
            let own = set.closures.iter().filter(|c| c.problem.is_none());
            out.extend(own.map(|c| (kind, c.curve)));
        }
        let zip = |k: u32| Some(self.closures.closures.get(k as usize)?.curve);
        let flies = flies.held().filter_map(|f| zip(f.closure));
        out.extend(flies.map(|c| (Kind::Fly, c)));
        let pockets = self.pockets.set.pockets.iter();
        let pockets = pockets.filter(|p| p.problem.is_none());
        out.extend(pockets.map(|p| (Kind::Pocket, p.curve)));
        let bands = self.bands.bands().iter().filter(|b| b.problem.is_none());
        out.extend(bands.map(|b| (Kind::Band, b.curve)));
        let cuffs = self.bands.held_cuffs().map(|c| c.band.curve);
        out.extend(cuffs.map(|c| (Kind::Cuff, c)));
        let elastics = self.bands.held_elastics().map(|e| e.band.curve);
        out.extend(elastics.map(|c| (Kind::Elastic, c)));
        out.extend(collars.held().map(|c| (Kind::Collar, c.curve)));
        out.extend(self.facings.held().map(|f| (Kind::Facing, f.curve)));
        out.extend(flounce.map(|c| (Kind::Flounce, c)));
        out.extend(laps.held().map(|l| {
            let centre = match l.side {
                CentreSide::Front => CurveId::CENTRE_FRONT,
                CentreSide::Back => CurveId::CENTRE_BACK,
            };
            (Kind::Buttons, centre)
        }));
    }
}

impl Slot {
    /// With the centres as they are shown now another line is laid straight than on the table.
    fn lays_anew(&self) -> bool {
        let shown = &self.shown;
        let n = shown.kinds.len();
        let run = straight_run(&shown.line, &shown.kinds, &shown.buttons);
        let (start, len) = run.unwrap_or_default();
        let then = (0..len).map(|k| super::to_u32((start + k) % n));
        !then.eq(self.centre.straight.iter().copied())
    }

    /// Edge `edge` is laid straight on the table.
    fn straight_now(&self, edge: u32) -> bool {
        self.centre.straight.contains(&edge)
    }

    /// It will be, with the centres as they are shown now.
    fn straight_then(&self, edge: u32) -> bool {
        let shown = &self.shown;
        let run = straight_run(&shown.line, &shown.kinds, &shown.buttons);
        let (n, edge) = (shown.kinds.len(), edge as usize);
        run.is_some_and(|(start, len)| edge < n && (edge + n - start) % n < len)
    }

    /// The cut line without the laps, with the finishes as they are found now.
    fn cut_plain(&mut self, edges: &Edges, ws: &mut FinishWs) {
        let mut widths = std::mem::take(&mut self.fin.widths);
        self.margins(edges, &mut widths);
        let mut raw = std::mem::take(&mut self.fin.raw);
        self.raw_edges(&mut raw);
        let mut plain = std::mem::take(&mut self.fin.plain);
        let fin = &self.fin;
        let allowances = Allowances {
            widths: &widths,
            centre_x: fin.centre_x,
            centre: self.centre_kinds(),
        };
        let sewing = Sewing {
            legs: &fin.legs,
            free: &raw,
        };
        let (wide, ws) = (&fin.next_wide, &mut ws.allowance);
        if cut_line_wide(&fin.opened, allowances, sewing, wide, ws, &mut plain).is_err() {
            plain.clear();
        }
        let fin = &mut self.fin;
        (fin.widths, fin.raw, fin.plain) = (widths, raw, plain);
    }
}

impl ShownCentre {
    /// Puts buttons of `mm` down `centre`, but on the edges that go under the crotch (`hooked`): as
    /// [`Centre::refresh`](super::Centre) does.
    fn button(&mut self, centre: CurveId, mm: u8, hooked: impl Fn(usize) -> bool) {
        self.put(centre, |edge| {
            if hooked(edge) {
                (OutlineCentre::Seam, 0, mm)
            } else {
                (OutlineCentre::Open, mm, 0)
            }
        });
    }

    /// Sews `centre` where it is open or was asked for buttons: a fold stays.
    fn sew(&mut self, centre: CurveId) {
        let kinds = self.kinds.iter_mut().zip(&mut self.print);
        let buttons = self.buttons.iter_mut().zip(&mut self.unbuttoned);
        let edges = self.line.iter().zip(kinds).zip(buttons);
        for ((_, (kind, print)), (own, refused)) in edges.filter(|((c, _), _)| **c == centre.0) {
            if *kind != Some(OutlineCentre::Open) && *refused == 0 {
                continue;
            }
            *kind = Some(OutlineCentre::Seam);
            if let Some(print) = print {
                print.kind = OutlineCentre::Seam;
            }
            (*own, *refused) = (0, 0);
        }
    }

    /// Makes of each edge along `centre` what `is` says: its kind, the buttons on it, those refused.
    fn put(&mut self, centre: CurveId, is: impl Fn(usize) -> (OutlineCentre, u8, u8)) {
        let kinds = self.kinds.iter_mut().zip(&mut self.print);
        let buttons = self.buttons.iter_mut().zip(&mut self.unbuttoned);
        let edges = self.line.iter().zip(kinds).zip(buttons).enumerate();
        for (k, ((_, (kind, print)), (own, refused))) in
            edges.filter(|(_, ((line, _), _))| **line == centre.0)
        {
            let (now, mm, unbuttoned) = is(k);
            *kind = Some(now);
            if let Some(print) = print {
                print.kind = now;
            }
            (*own, *refused) = (mm, unbuttoned);
        }
    }
}
