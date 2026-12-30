//! What a tap would take off the pattern (M8): a zip put in the seam a flounce is sewn into leaves the
//! flounce in the document but nowhere on the garment, and nobody wants to find that out after.
//!
//! The answer is that of the finish itself, not a second set of rules: the finders run on a copy of the
//! settings with what the tap would add ([`PatternScene::losses`]), in buffers of their own that are
//! swapped with those of the table and swapped back ([`TrialState`]). Nothing the table shows changes.

use glam::DVec2;
use mou_mesh::body::passage::ADULT_HAND_MM;
use mou_pattern::allowance::Wide;
use mou_pattern::lap::LapError;
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::Rings;
use mou_pattern::seams::SeamTable;

use super::{
    BandBuffers, Opening, OutlineCentre, PatternInput, PatternScene, SeamsOf, ShownCentre, Slot,
    collars, decide, flounces, fly, hooks, laps, outline_kind, pockets, slits,
};
use crate::lines::CurveId;
use crate::pieces::{CentreKind, EdgeKey, PieceId};
use crate::scene::bands::{BandSet, CUFF_LEN_MIN_MM};
use crate::scene::closures::ClosureSet;
use crate::scene::collars::{COLLAR_FRONT_BUTTON_MM, CollarSet};
use crate::scene::entry::{EntryOpenings, NO_ROOM_MM, Verdict};
use crate::scene::facings::FacingSet;
use crate::scene::fly::FlySet;
use crate::update::{CuffProblem, LapProblem, Lost};

/// What a tap puts, with the line it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Put {
    Zip(CurveId),
    Slit(CurveId),
    Pocket(CurveId),
    Band(CurveId),
    Facing(CurveId),
    /// The collar of a neckline, with the buttons of its tap down a front that is closed.
    Collar(CurveId, bool),
    Cuff(CurveId),
    /// A zip down the front, which is sewn all along for it.
    FrontZip,
    /// Down a centre, with buttons of this many mm.
    Buttons(CurveId, u8),
    /// The centre of one piece laid on the fold, sewn or left open.
    Centre(EdgeKey, CentreKind),
}

impl Put {
    /// It changes how a centre is, and so the seams.
    pub(crate) const fn moves_centre(self) -> bool {
        self.buttons().is_some() || matches!(self, Self::Centre(..) | Self::FrontZip)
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
        std::mem::swap(&mut self.lapped, &mut fin.lapped);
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
        std::mem::swap(&mut self.laps, &mut of.laps);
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
            && self.flounces.set.is_empty())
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

    /// What is on the pattern now and would not be once `put` is there; nothing if the pattern would
    /// not have `put` either, but for the centres, which are as it says in any case; and whether the
    /// wearer would still get in. `input` has the settings of the document with `put` in them; the
    /// buttons are put here. For a table that is settled.
    pub(crate) fn losses(&mut self, put: Put, input: &PatternInput<'_>) -> Tried {
        let worn = self.entry.as_ref().is_some_and(|e| e.verdict.lets_in());
        let mut trial = std::mem::take(&mut self.trial);
        trial.before.clear();
        let flounce = self.flounces.set.held().map(|f| f.curve);
        let of_now = (self.flies.shown(), &self.collars.set);
        self.push_held(of_now, flounce, &mut trial.before);
        trial.swap(self);
        if put.moves_centre() {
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
            }
            trial.swap_hems(self, input);
            self.find_seams(input.pieces, SeamsOf::Lengthened);
        }
        self.find_trial(put.moves_centre(), input);
        trial.after.clear();
        let flounce = self.flounces.next.held().map(|f| f.curve);
        let found = (self.flies.found(), &self.collars.next);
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
            Put::Buttons(..) | Put::Centre(..) => true,
            Put::Zip(c) => trial.after.contains(&(Kind::Zip, c)),
            Put::FrontZip => trial.after.contains(&(Kind::Zip, CurveId::CENTRE_FRONT)),
            Put::Slit(c) => trial.after.contains(&(Kind::Slit, c)),
            Put::Pocket(c) => trial.after.contains(&(Kind::Pocket, c)),
            Put::Band(c) => trial.after.contains(&(Kind::Band, c)),
            Put::Facing(c) => trial.after.contains(&(Kind::Facing, c)),
            Put::Collar(c, _) => trial.after.contains(&(Kind::Collar, c)),
            Put::Cuff(c) => trial.after.contains(&(Kind::Cuff, c)),
        };
        trial.swap(self);
        if put.moves_centre() {
            trial.swap_centres(self);
            for (own, slot) in trial.hems.iter_mut().zip(&mut self.slots) {
                own.swap(slot);
            }
        }
        let mut lost = Lost::default();
        let gone = trial
            .before
            .iter()
            .filter(|own| there && !trial.after.contains(own));
        for &(kind, curve) in gone {
            match kind {
                // Its fly is said.
                Kind::Zip => lost.zip |= !trial.before.contains(&(Kind::Fly, curve)),
                Kind::Fly => lost.fly = true,
                Kind::Slit => lost.slit = true,
                Kind::Pocket => lost.pocket = true,
                Kind::Band => lost.band = true,
                Kind::Facing => lost.facing = true,
                Kind::Flounce => lost.flounce = true,
                Kind::Collar => lost.collar = true,
                Kind::Cuff => lost.cuff = true,
            }
        }
        self.trial = trial;
        Tried {
            lost,
            shut_out: then.is_some_and(|e| e.verdict == Verdict::No),
            cuff,
        }
    }

    /// The part of [`PatternScene::finish`] between the seams and the cut lines.
    fn find_trial(&mut self, centre: bool, input: &PatternInput<'_>) {
        self.find_closures(input);
        self.find_flies(input);
        self.find_opening(input.body);
        self.find_slits(input);
        self.find_bands(input);
        if centre {
            // The bands start at them.
            self.plan_laps(input.body);
            self.refuse_laps();
            self.laps.take_planned();
            self.find_bands(input);
        }
        self.find_pockets(input);
    }

    /// The rows planned that cannot be cut, as [`PatternScene::cut_laps`] would find them, are refused:
    /// they take nothing away. A centre that is not straight now is laid straight for its buttons.
    fn refuse_laps(&mut self) {
        let mut trial = std::mem::take(&mut self.collars);
        let laps = &mut self.laps.next;
        for (piece, &slot) in (0..).zip(&self.seam_slot) {
            let slot = &self.slots[slot as usize];
            loop {
                let own = laps.laps().iter();
                let own = own.filter(|l| l.piece == piece && l.problem.is_none());
                let on = own.map(|l| (l.edge, l.button_mm));
                let cut = trial.buttons().laps_on((slot, &slot.fin.next_wide), on);
                let edge = match cut {
                    Ok(()) | Err((_, LapError::Bent)) => break,
                    Err((edge, _)) => edge,
                };
                let mut own = laps.laps().iter();
                let row = own.find(|l| (l.piece, l.edge) == (piece, edge));
                let Some(row) = row.map(|l| l.row) else { break };
                let of_row = laps.laps_mut().iter_mut().filter(|l| l.row == row);
                of_row.for_each(|l| l.refuse(LapProblem::Shape));
            }
        }
        self.collars = trial;
    }

    /// What holds of all that is sewn to a line.
    fn push_held(
        &self,
        (flies, collars): (&FlySet, &CollarSet),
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
        out.extend(collars.held().map(|c| (Kind::Collar, c.curve)));
        out.extend(self.facings.held().map(|f| (Kind::Facing, f.curve)));
        out.extend(flounce.map(|c| (Kind::Flounce, c)));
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
