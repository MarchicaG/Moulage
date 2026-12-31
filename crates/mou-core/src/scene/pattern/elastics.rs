//! The elastics of the garment on the table (M11): how much each piece opens at their borders. Which
//! borders they are on is in [`elastics`](crate::scene::elastics).
//!
//! The opening is derived: the document says none of it. [`Asked`] keeps, from the last finish, what
//! has to pass each border and the edges it is made of; every finish measures them again as lengthened by the
//! hems and opens all of them by the same ratio, or by that of the user where it is more
//! ([`Finish::elastic`]). So a line that is dragged takes one round of the finish, not two: only another
//! elastic, or another border, takes the second.
//!
//! All or nothing: if a piece of the border does not open that much, or something the user asked of the
//! pattern no longer holds because of it, the border is left as without the elastic, which says why
//! ([`ElasticProblem::NoRoom`](crate::update::ElasticProblem)).

use std::ops::Range;

use mou_mesh::body::TrunkGirths;
use mou_pattern::hem::copy_piece;
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::RingEdge;
use mou_pattern::spread::{SpreadWorkspace, spread};

use super::{
    BandLists, Cutting, EdgeKey, Edges, EntryBuffers, Finish, PatternInput, PatternScene, Slot,
    decide_spreads, entry_pieces, of_last_cut, recycle_entry,
};
use crate::lines::CurveId;
use crate::pieces::PieceId;
use crate::scene::bands::{BandSet, BandWork, BandsInput, StartKind};
use crate::scene::closures::ClosureSet;
use crate::scene::collars::NO_COLLARS;
use crate::scene::elastics::{ELASTIC_ROOM_MM, ElasticAt, ElasticsInput, Places};
use crate::scene::entry::{EntryInput, Silence, border_end, elastic_places};
use crate::scene::facings::faced_margin;
use crate::scene::flounces::flounced_margin;
use crate::update::{BandEdgeView, ElasticView, SewingStepKind, SewingStepView};

/// A zip that comes this near to a border opens it, mm.
const REACH_MM: f64 = 0.5;

/// The waists of a piece of a leg that open above the crotch alone.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Rise {
    lines: Vec<u32>,
    /// Per vertex of the rim, how high it is above the crotch, mm; none without `lines`.
    high: Vec<f64>,
}

impl Clone for Rise {
    fn clone(&self) -> Self {
        let mut own = Self::default();
        own.clone_from(self);
        own
    }

    fn clone_from(&mut self, from: &Self) {
        self.lines.clone_from(&from.lines);
        self.high.clone_from(&from.high);
    }
}

impl Rise {
    /// [`Rigid::rise`](mou_pattern::spread::Rigid::rise) for an opening along `curve`.
    pub(super) fn of(&self, curve: u32) -> &[f64] {
        if self.lines.contains(&curve) {
            &self.high
        } else {
            &[]
        }
    }

    pub(super) fn clear(&mut self) {
        self.lines.clear();
        self.high.clear();
    }
}

/// A border of the garment to open for its elastic.
#[derive(Clone, Debug)]
struct Asked {
    on: CurveId,
    /// How long it has to be to let the wearer in, mm.
    most_mm: f64,
    waist: bool,
    /// It opens above the crotch alone.
    rises: bool,
    /// Its edges in [`ElasticState::edges`], those of a mirrored piece twice.
    edges: Range<usize>,
    /// The pieces do not open that much.
    shut: bool,
}

impl PartialEq for Asked {
    /// The same border: whether it opens is found after.
    fn eq(&self, other: &Self) -> bool {
        let own = |a: &Self| (a.on, a.most_mm.to_bits(), a.waist, a.edges.clone());
        own(self) == own(other)
    }
}

/// An edge of such a border.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Member {
    piece: PieceId,
    edge: u32,
    curve: u32,
}

/// The borders the elastics of the document are on, as of the last finish.
#[derive(Default)]
pub(super) struct ElasticState {
    asked: Vec<Asked>,
    edges: Vec<Member>,
    next_asked: Vec<Asked>,
    next_edges: Vec<Member>,
    /// The lines with no room, for [`BandSet::find_elastics`].
    no_room: Vec<CurveId>,
    /// The lines whose opening is refused without any elastic too.
    refused: Vec<u32>,
    /// Of [`PatternScene::elastic_way`].
    way: BandWork,
    /// Of [`ElasticState::let_go`].
    pub(super) gone: Vec<bool>,
}

/// What is on the border an elastic would go on: with it none of this has a place there.
#[derive(Clone, Debug, Default)]
pub(crate) struct ElasticWay {
    /// The lines it is made of: a waistband, a facing, a cuff or a flounce is on one of them.
    pub lines: Vec<CurveId>,
    /// The lines of the zips that reach it.
    pub zips: Vec<CurveId>,
    /// The lines of the slits that start from it.
    pub slits: Vec<CurveId>,
    /// Whether the front and the back are left open there.
    pub open: [bool; 2],
}

impl ElasticWay {
    /// The centres to sew.
    pub fn sewn(&self) -> impl Iterator<Item = CurveId> + use<> {
        let centres = [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK];
        let own = centres.into_iter().zip(self.open);
        own.filter_map(|(centre, open)| open.then_some(centre))
    }
}

impl ElasticState {
    pub(super) fn no_room(&self) -> &[CurveId] {
        &self.no_room
    }

    /// Whether an elastic of `edges` lets the wearer in at the waist.
    pub(super) fn at_waist(&self, edges: &Edges) -> bool {
        let mut own = self.asked.iter().filter(|a| a.waist && !a.shut);
        own.any(|a| edges.bands().elastic(a.on).is_some())
    }

    /// Takes the borders of the elastics `set` has just found. Whether they are others.
    fn take(&mut self, set: &BandSet, slots: &[Slot], seam_slot: &[u32]) -> bool {
        self.next_asked.clear();
        self.next_edges.clear();
        for elastic in set.elastics().iter().filter(|e| e.asks()) {
            let start = self.next_edges.len();
            let own = elastic.band.edges.iter().filter_map(|e| {
                let slot = slots.get(*seam_slot.get(e.piece as usize)? as usize)?;
                Some(Member {
                    piece: slot.id,
                    edge: e.edge,
                    curve: slot.fin.hemmed.edges.get(e.edge as usize)?.curve,
                })
            });
            self.next_edges.extend(own);
            self.next_asked.push(Asked {
                on: elastic.band.curve,
                most_mm: elastic.need_mm + ELASTIC_ROOM_MM,
                waist: elastic.at == ElasticAt::Waist,
                rises: elastic.at == ElasticAt::Waist && elastic.legs,
                edges: start..self.next_edges.len(),
                shut: false,
            });
        }
        if (&self.asked, &self.edges) == (&self.next_asked, &self.next_edges) {
            return false;
        }
        std::mem::swap(&mut self.asked, &mut self.next_asked);
        std::mem::swap(&mut self.edges, &mut self.next_edges);
        self.no_room.clear();
        true
    }

    /// Tells every slot by how much its edges open for an elastic, from their lengths now.
    pub(super) fn tell(&self, slots: &mut [Slot]) {
        for slot in slots.iter_mut() {
            slot.fin.elastic.clear();
            slot.fin.rise.clear();
        }
        for asked in self.asked.iter().filter(|a| !a.shut) {
            let edges = &self.edges[asked.edges.clone()];
            let len = |m: &Member| {
                let slot = slots.binary_search_by_key(&m.piece, |s| s.id).ok()?;
                let edge = slots[slot].fin.hemmed.edges.get(m.edge as usize)?;
                (edge.curve == m.curve).then_some(edge.len_mm)
            };
            // Cut again since: the finders tell where it is now.
            let Some(traced) = edges.iter().map(len).sum::<Option<f64>>() else {
                continue;
            };
            let ratio = (asked.most_mm / traced).max(1.0);
            for m in edges {
                let Ok(i) = slots.binary_search_by_key(&m.piece, |s| s.id) else {
                    continue;
                };
                if asked.rises {
                    slots[i].rises(m.curve);
                }
                let own = &mut slots[i].fin.elastic;
                match own.iter_mut().find(|e| e.0 == m.curve) {
                    Some(e) => e.1 = e.1.max(ratio),
                    None => own.push((m.curve, ratio)),
                }
            }
        }
    }

    /// Puts in `out`, per piece of the seam table, whether it has an elastic that a zip of `zips` takes
    /// away: one that opens up to its border. What the user opened by hand on such a piece is not told
    /// from what the elastic did: without either it is narrower, and the wearer is never shut out. In
    /// `gathers`, as [`gathers_of`](super::gathers_of) puts it, those pieces are gathered no more.
    pub(super) fn let_go(
        &self,
        zips: &ClosureSet,
        (slots, seam_slot): (&[Slot], &[u32]),
        gathers: &mut [f64],
        out: &mut Vec<bool>,
    ) {
        out.clear();
        out.resize(seam_slot.len(), false);
        let slot = |piece: u32| slots.get(*seam_slot.get(piece as usize)? as usize);
        let held = |piece: u32, edge: usize| {
            let slot = slot(piece)?;
            let curve = slot.fin.opened.edges.get(edge)?.curve;
            let own = |m: &Member| (m.piece, m.curve) == (slot.id, curve);
            let mut asked = self.asked.iter().filter(|a| !a.shut);
            asked.find(|a| self.edges[a.edges.clone()].iter().any(own))
        };
        for e in &zips.edges {
            let edges = slot(e.piece).map_or(&[][..], |s| &s.fin.opened.edges);
            let (k, n) = (e.edge as usize, edges.len());
            let (Some(open), Some(own)) = (e.open_mm, edges.get(k)) else {
                continue;
            };
            let before = (open[0] < REACH_MM).then_some((k + n - 1) % n);
            let after = (open[1] > own.len_mm - REACH_MM).then_some((k + 1) % n);
            for asked in [before, after].into_iter().flatten() {
                let Some(asked) = held(e.piece, asked) else {
                    continue;
                };
                let members = &self.edges[asked.edges.clone()];
                for (gone, &i) in out.iter_mut().zip(seam_slot) {
                    let id = slots.get(i as usize).map(|s| s.id);
                    *gone |= members.iter().any(|m| Some(m.piece) == id);
                }
            }
        }
        let mut left = gathers;
        for (&i, &gone) in seam_slot.iter().zip(&*out) {
            let count = slots[i as usize].fin.opened.edges.len();
            let own;
            (own, left) = left.split_at_mut(count);
            if gone {
                own.fill(1.0);
            }
        }
    }

    /// Whether every edge of `asked` opens as much as was told: more than
    /// [`SPREAD_MAX`](mou_pattern::spread::SPREAD_MAX) is not even tried.
    fn opens(&self, asked: &Asked, slots: &[Slot]) -> bool {
        self.edges[asked.edges.clone()].iter().all(|m| {
            let slot = slots.binary_search_by_key(&m.piece, |s| s.id);
            let fin = slot.ok().map(|i| &slots[i].fin);
            fin.is_none_or(|fin| {
                let Some(ratio) = fin.elastic_ratio(m.curve) else {
                    // Not told: cut again since.
                    return true;
                };
                let mut taken = fin.taken.iter();
                super::is_closed(ratio) || taken.any(|&(c, r)| c == m.curve && r >= ratio)
            })
        })
    }
}

impl Finish {
    /// The margin of edge `k` of `opened` with what is sewn to it or run through its hem; `mm` by itself.
    pub(super) fn sewn_margin(&self, k: usize, mm: f64) -> f64 {
        let mm = mm.max(self.turned.get(k).copied().unwrap_or(0.0));
        let mm = faced_margin(mm, self.faced.get(k) == Some(&true));
        flounced_margin(mm, self.flounced.get(k) == Some(&true))
    }

    /// How much an elastic opens the edges along `curve`, 1 if the border is long enough; `None` with no
    /// elastic there.
    pub(super) fn elastic_ratio(&self, curve: u32) -> Option<f64> {
        let own = self.elastic.iter().find(|e| e.0 == curve);
        own.map(|e| e.1)
    }
}

impl Slot {
    /// Says that the waist along `curve` opens above the crotch alone.
    fn rises(&mut self, curve: u32) {
        let Self {
            mesh,
            pos,
            crotch_y,
            fin,
            ..
        } = self;
        let rise = &mut fin.rise;
        if rise.lines.is_empty() {
            let high = |v: &u32| pos.get(*v as usize).map_or(0.0, |p| p.y - *crotch_y);
            rise.high.extend(mesh.rim.iter().map(high));
        }
        if !rise.lines.contains(&curve) {
            rise.lines.push(curve);
        }
    }

    /// Whether the edges along `curve` are gathered: "Arriccia" on, or by an elastic.
    pub(super) fn gathered(&self, edges: &Edges, curve: CurveId) -> bool {
        let piece = self.id;
        self.fin.elastic_ratio(curve.0).is_some() || edges.gathered(EdgeKey { piece, curve })
    }
}

impl PatternScene {
    /// How much an elastic opens `edge`, as the pattern was last computed; `None` with none there.
    pub(crate) fn elastic_ratio(&self, edge: EdgeKey) -> Option<f64> {
        self.slot(edge.piece)?.fin.elastic_ratio(edge.curve.0)
    }

    /// Leaves out the elastics `piece`, with its centres as they are now, does not open enough for: a tap
    /// that is only looked at. Which they are, for [`PatternScene::free_elastics`].
    pub(super) fn shut_elastics(&mut self, piece: PieceId) -> Vec<CurveId> {
        let Some(slot) = self.slot(piece) else {
            return Vec::new();
        };
        let (mut trial, mut ws) = (PatternPiece::default(), SpreadWorkspace::default());
        let mut shut = |curve: u32| {
            let ratio = slot.fin.elastic_ratio(curve).unwrap_or(1.0);
            copy_piece(&slot.fin.hemmed, &mut trial);
            spread(&mut trial, curve, ratio, slot.rigid(curve), &mut ws).is_err()
        };
        let state = &self.elastics;
        let open = state.asked.iter().filter(|a| !a.shut);
        let own = open.filter(|a| {
            let edges = state.edges[a.edges.clone()].iter();
            let mut lines = edges.filter(|m| m.piece == piece).map(|m| m.curve);
            lines.any(&mut shut)
        });
        let own: Vec<CurveId> = own.map(|a| a.on).collect();
        let ElasticState { asked, no_room, .. } = &mut self.elastics;
        for asked in asked.iter_mut().filter(|a| own.contains(&a.on)) {
            asked.shut = true;
        }
        no_room.extend(&own);
        own
    }

    /// Takes back [`PatternScene::shut_elastics`].
    pub(super) fn free_elastics(&mut self, shut: &[CurveId]) {
        let ElasticState { asked, no_room, .. } = &mut self.elastics;
        for asked in asked.iter_mut().filter(|a| shut.contains(&a.on)) {
            asked.shut = false;
        }
        no_room.truncate(no_room.len() - shut.len());
    }

    /// Decides the openings ([`decide_spreads`]) with those of the elastics, which give way first.
    /// `true` if any was decided.
    pub(super) fn open_pieces(&mut self, edges: &Edges) -> bool {
        self.elastics.tell(&mut self.slots);
        let mut open = std::mem::take(&mut self.redo.spread);
        for slot in &mut self.slots {
            open |= slot.spread_inputs(edges);
        }
        if !open {
            return false;
        }
        if self.elastics.asked.iter().any(|a| a.shut) {
            self.shut(edges, false);
        }
        self.elastics.no_room.clear();
        self.decide(edges);
        open
    }

    fn decide(&mut self, edges: &Edges) {
        decide_spreads(&mut self.slots, &mut self.fin_ws, &mut self.spread_refused);
        if self.elastics.asked.is_empty() {
            return;
        }
        // What the user asked and does not hold: is it because of an elastic?
        self.elastics.refused.clear();
        if !self.spread_refused.is_empty() {
            self.shut(edges, true);
            decide_spreads(&mut self.slots, &mut self.fin_ws, &mut self.spread_refused);
            let refused = self.spread_refused.iter().map(|r| r.0);
            self.elastics.refused.extend(refused);
            self.shut(edges, false);
            decide_spreads(&mut self.slots, &mut self.fin_ws, &mut self.spread_refused);
        }
        for _ in 0..self.elastics.asked.len() {
            let state = &self.elastics;
            let own = |a: &Asked| !a.shut && !state.opens(a, &self.slots);
            let spoilt = self.spread_refused.iter();
            let spoilt = spoilt.filter(|r| !state.refused.contains(&r.0)).count() > 0;
            let last = || state.asked.iter().rposition(|a| !a.shut).filter(|_| spoilt);
            let Some(k) = state.asked.iter().position(own).or_else(last) else {
                break;
            };
            self.elastics.asked[k].shut = true;
            self.tell_and_decide(edges);
        }
        let ElasticState { asked, no_room, .. } = &mut self.elastics;
        no_room.extend(asked.iter().filter(|a| a.shut).map(|a| a.on));
    }

    fn tell_and_decide(&mut self, edges: &Edges) {
        self.elastics.tell(&mut self.slots);
        for slot in &mut self.slots {
            slot.spread_inputs(edges);
        }
        decide_spreads(&mut self.slots, &mut self.fin_ws, &mut self.spread_refused);
    }

    /// Leaves out every elastic, or none, and tells the slots, before a decision.
    fn shut(&mut self, edges: &Edges, shut: bool) {
        for asked in &mut self.elastics.asked {
            asked.shut = shut;
        }
        self.elastics.tell(&mut self.slots);
        for slot in &mut self.slots {
            // With no decision between, what the one before found is as old as it was.
            let kept = slot.fin.kept;
            slot.spread_inputs(edges);
            slot.fin.kept &= kept;
        }
    }

    /// Puts in `out` what is on the border `curve` is part of, where an elastic can go: on both sleeves
    /// or both legs, if they are alike. `None`, with nothing in it, if it is part of none.
    pub(crate) fn elastic_way(
        &mut self,
        curve: CurveId,
        doc_edges: &Edges,
        cutting: Cutting<'_>,
        out: &mut ElasticWay,
    ) -> Option<ElasticAt> {
        out.lines.clear();
        out.zips.clear();
        out.slits.clear();
        out.open = [false; 2];
        let places = self.entry?.elastics;
        let line = |e: &RingEdge| {
            let slot = *self.seam_slot.get(e.piece as usize)?;
            let edges = &self.slots.get(slot as usize)?.fin.opened.edges;
            Some(CurveId(edges.get(e.edge as usize)?.curve))
        };
        let edges = |ring: u32| self.entry_ws.rings.edges_of(ring as usize).iter();
        let on = |ring: u32| edges(ring).any(|e| line(e) == Some(curve));
        let own = places.map(|place| place.filter(|&(ring, _)| on(ring)));
        let own = || own.iter().flatten().copied();
        let (_, at) = own().next()?;
        for (ring, _) in own() {
            out.lines.extend(edges(ring).filter_map(line));
        }
        out.lines.sort_unstable();
        out.lines.dedup();
        let ws = &mut self.band_ws;
        let slots = (self.slots.as_slice(), self.seam_slot.as_slice());
        ws.ready(slots, doc_edges, (&self.laps.set, false));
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
            collars: &NO_COLLARS,
            closures: &self.closures,
            slits: &self.slits.set,
            flies: self.flies.found(),
            found: &[],
            mirror: cutting.mirror,
            hems: &lists.hems,
        };
        let work = &mut self.elastics.way;
        work.read(&garment);
        for (ring, _) in own() {
            let starting = work.slits_on(garment.slits, ring as usize);
            out.slits.extend(starting);
        }
        out.slits.sort_unstable();
        out.slits.dedup();
        for own in own().flat_map(|(ring, _)| work.openings_on(ring as usize)) {
            let own = own.start;
            match own.kind {
                StartKind::Zip if !out.zips.contains(&own.curve) => out.zips.push(own.curve),
                StartKind::Zip | StartKind::Found => {}
                StartKind::CentreFront => out.open[0] = true,
                StartKind::CentreBack => out.open[1] = true,
            }
        }
        ws.lists = lists.recycle();
        Some(at)
    }

    /// The elastics of the view being built, and the edges they hold.
    pub(super) fn refresh_elastics(&mut self) {
        let view = &mut self.next_view;
        view.elastics.clear();
        view.elastic_edges.clear();
        for (k, own) in (0..).zip(self.bands.elastics()) {
            let held = own.problem.is_none();
            let mm = |mm: f64| if held { mm } else { 0.0 };
            view.elastics.push(ElasticView {
                curve: own.band.curve,
                width_mm: own.width_mm,
                at: own.at,
                problem: own.problem,
                ring_mm: mm(own.ring_mm),
                worn_mm: mm(own.worn_mm()),
                cut_mm: mm(own.cut_mm()),
                stretch_mm: mm(own.need_mm),
                ratio: mm(own.ring_mm / own.worn_mm()),
                pair: held && own.pair(),
                darts: held && own.darts,
                label: own.band.label,
            });
            let edges = own.band.sewn_edges().filter(|_| held);
            view.elastic_edges.extend(edges.filter_map(|(piece, edge)| {
                let slot = *self.seam_slot.get(piece as usize)?;
                Some(BandEdgeView {
                    band: k,
                    piece: self.slots.get(slot as usize)?.id,
                    edge,
                })
            }));
        }
    }

    /// After [`PatternScene::find_bands`]: whether the borders to open are others than those just
    /// opened, and the finish is to run again.
    pub(super) fn elastics_moved(&mut self, input: &PatternInput<'_>) -> bool {
        let asked = input.doc_edges.bands().elastics().len() > 0;
        if !asked && self.elastics.asked.is_empty() {
            return false;
        }
        if asked && self.band_ws.work.is_missing() {
            return false;
        }
        let moved = (self.elastics).take(&self.bands, &self.slots, &self.seam_slot);
        // Where the user had opened the border as much, the pieces are asked the same as before, and
        // whether they open is looked at all the same.
        self.redo.spread |= moved;
        moved
    }
}

/// Puts in `sewing` a step for every elastic in a hem, which it sews: after the other hems and before the
/// buttons.
pub(super) fn hem_steps(set: &BandSet, sewing: &mut Vec<SewingStepView>) {
    let buttons = sewing
        .iter()
        .position(|s| s.kind == SewingStepKind::Buttons);
    let at = buttons.unwrap_or(sewing.len());
    let own = (0..).zip(set.elastics());
    let own = own.filter(|(_, e)| e.hem_mm().is_some());
    for (k, (elastic, _)) in own.enumerate() {
        sewing.insert(
            at + k,
            SewingStepView {
                kind: SewingStepKind::Elastic,
                label: 0,
                count: 0,
                opening: None,
                closure: None,
                place: None,
                bias: None,
                elastic: Some(elastic),
            },
        );
    }
}

impl EntryBuffers {
    /// Puts in `next` all that is sewn to the borders of `garment`, which `work` has read: the elastics,
    /// then the waistbands and the cuffs on what they leave, then the casings; `shown` is what was there
    /// before. Whether an elastic lets the wearer in where the garment opened by itself.
    pub(super) fn find_sewn_on(
        &mut self,
        input: &PatternInput<'_>,
        of: (&[Slot], &[u32], &[f64]),
        trunk: &TrunkGirths,
        garment: &BandsInput<'_>,
        (shown, next): (&BandSet, &mut BandSet),
        (work, no_room): (&mut BandWork, &[CurveId]),
    ) -> bool {
        let doc = input.doc_edges.bands();
        let elastic = doc.elastics().len() > 0;
        next.clear();
        if elastic {
            self.find_elastics(input, of, trunk, garment, (shown, next), (work, no_room));
        }
        let pulled_on = elastic && work.drop_found(next);
        next.resolve(doc, garment, work);
        if doc.cuffs().len() > 0 {
            self.find_cuffs(input, of, trunk, garment, (shown, next), work);
        }
        if elastic {
            next.close_casings(garment, work);
        }
        pulled_on
    }

    /// Puts in `next` the elastics of the document, before its waistbands, with the body measured by
    /// [`EntryBuffers::read_body`]; `shown` are the bands before.
    fn find_elastics(
        &mut self,
        input: &PatternInput<'_>,
        (slots, seam_slot, gathers): (&[Slot], &[u32], &[f64]),
        trunk: &TrunkGirths,
        garment: &BandsInput<'_>,
        (shown, next): (&BandSet, &mut BandSet),
        (work, no_room): (&BandWork, &[CurveId]),
    ) {
        let list = entry_pieces(slots, seam_slot, gathers, &mut self.pieces);
        let body = self.body.as_ref();
        let cut = (input.pieces.last_cut()).filter(|_| of_last_cut(slots, seam_slot, input));
        let mut places = Places::Later;
        self.limb_mm.clear();
        if let Some((body, cut)) = body.zip(cut) {
            let of = EntryInput {
                body,
                trunk,
                zones: &input.body.asset().zones,
                cut,
                mirror: input.mirror,
                pieces: &list,
                seams: garment.table,
                rings: work.rings(),
                bands: shown,
                openings: &self.openings,
                knit: input.knit,
            };
            places = match elastic_places(&of, &mut self.work, &mut self.places) {
                Ok(()) => Places::Told(&self.places),
                Err(Silence::NotReady) => Places::Later,
                Err(_) => Places::Untold,
            };
            if let Places::Told(told) = places {
                let tape = &mut self.tape;
                self.limb_mm
                    .extend(told.iter().enumerate().map(|(ring, at)| {
                        let arm = match at {
                            Some(ElasticAt::Sleeve) => true,
                            Some(ElasticAt::Leg) => false,
                            Some(ElasticAt::Waist) | None => return f64::INFINITY,
                        };
                        let end = border_end(&of, ring);
                        let round =
                            end.and_then(|(at, drop)| tape.round(input.body, at, drop, arm));
                        round.unwrap_or(f64::INFINITY)
                    }));
            }
        }
        let need_mm = body.map(|b| {
            let g = b.girths;
            let widest = trunk.below(b.waist_y).map(|(_, mm)| mm);
            let trunk = widest.fold(g.hips.needed_mm(), f64::max);
            [trunk, g.hand.needed_mm(), g.foot.needed_mm()]
        });
        let found = ElasticsInput {
            places,
            limb_mm: &self.limb_mm,
            need_mm,
            no_room,
            shown: shown.elastics(),
        };
        next.find_elastics(input.doc_edges.bands(), garment, &found, work);
        self.pieces = recycle_entry(list);
    }
}
