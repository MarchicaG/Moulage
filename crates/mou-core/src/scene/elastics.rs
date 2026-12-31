//! The elastics of the document on the garment (M11, `docs/plans/M11-elastico.md`): for every line
//! with one, the border it is on, what has to pass there and how much the border opens for it.
//!
//! [`BandSet::find_elastics`] reads them before the waistbands and the cuffs, on the same garment.
//! It is derived data: the document has the line and the width of the elastic, nothing else.
//!
//! # Which border
//!
//! The one that runs along the line, all round, as for a waistband: a waist, the end of a sleeve or
//! that of a leg, as "can it be put on?" tells them ([`super::entry::elastic_places`]). Of a border
//! the garment has on both sides the two are one elastic, put in twice.
//!
//! The waist of trousers opens from the crotch up ([`GarmentElastic::legs`],
//! [`mou_pattern::spread::Rigid::rise`]): slits down to the hem, as those of a skirt, would widen the
//! thighs and the knees too.
//!
//! # How much it opens
//!
//! What has to pass (the hips, the hand, the foot: the girths of that same check) and
//! [`ELASTIC_ROOM_MM`], over the border as traced. Each size has its own.
//! The opening itself is of [`super::pattern`], which asks it of every piece of the border. The
//! elastic then holds the border as long as it was traced, or, at the end of a sleeve or of a leg wider
//! than the arm or the leg there, as long as the tape round these ([`super::limb_tape`]): a longer one
//! would hold nothing.
//!
//! What a waist has to let through is the widest the trunk is from there down, which on a body is a few
//! centimetres under the line of the hips.
//!
//! # What it goes with
//!
//! An elastic lets the wearer in, so nothing else opens its border: the opening found by itself (D116)
//! gives way to it; a zip, a slit or a centre left open do not, and the elastic is refused
//! ([`ElasticProblem::Opening`]) as long as they are there. A waistband, a facing, a cuff or a flounce
//! does not go on a border with an elastic: they are looked for after, and find it taken. So none of
//! those taps ever shuts the wearer out.
//!
//! # The casing
//!
//! At a waist the elastic runs in a straight band folded in two ([`GarmentElastic::casing`]), a closed
//! ring as long as the border **as opened**: the two are sewn flat, and nothing is gathered. In the hem
//! of a sleeve or of a leg there is no piece to cut: the hem is turned up over the elastic, and its
//! margin is at least [`GarmentElastic::hem_mm`].

use mou_pattern::band::{BAND_LEN_MAX_MM, BandInput, BandSpec, waistband};
use mou_pattern::outline::PatternPiece;
use mou_pattern::rings::{Crossing, RingEdge};
use mou_pattern::seams::{SeamKind, SeamTable};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use super::bands::{BandSet, BandWork, BandsInput, GarmentBand, StartKind, small};
use super::closures::runs_along;
use super::facings::twin_of;
use crate::bands::{
    Bands, ELASTIC_END_MAX_MM, ELASTIC_MAX_MM, ELASTIC_MIN_MM, ELASTIC_WAIST_MIN_MM,
};
use crate::lines::CurveId;
use crate::update::ElasticProblem;

/// The border opened is this much longer than what has to pass, mm: twice the room under which the
/// check says "just enough".
pub const ELASTIC_ROOM_MM: f64 = 40.0;
/// The finished casing is this much higher than its elastic, mm.
pub const CASING_ROOM_MM: f64 = 6.0;
/// What the hem of a sleeve or of a leg takes besides the width of its elastic, mm: the room of a casing
/// and the edge turned in.
pub const ELASTIC_HEM_MM: f64 = CASING_ROOM_MM + 9.0;
/// How long the elastic is under what it holds, before it is sewn into a ring.
const ELASTIC_TIGHT: f64 = 0.9;
/// At the end of a sleeve or of a leg the elastic is never so short that it has to stretch more than this
/// over the hand or the foot: as much as at the slimmest waist over the hips. The wrists and the ankles of
/// the body are slimmer than those of most.
const ELASTIC_STRETCH: f64 = 1.65;
/// The ends of the elastic lie one over the other for this long, mm.
pub const ELASTIC_LAP_MM: f64 = 25.0;
/// The elastic is cut to a multiple of this, before that lap, mm.
const ELASTIC_CUT_STEP_MM: f64 = 5.0;
/// A border shorter than this, as traced, takes no elastic, mm.
const ELASTIC_BORDER_MIN_MM: f64 = 100.0;

/// The elastic to cut for what is `worn_mm` round on the body, mm, its lap included.
pub fn elastic_cut_mm(worn_mm: f64) -> f64 {
    let step = ELASTIC_CUT_STEP_MM;
    (ELASTIC_TIGHT * worn_mm / step).round() * step + ELASTIC_LAP_MM
}

/// The border an elastic is on. A key (D8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ElasticAt {
    /// The waist of a garment that hangs from it: in a casing of its own.
    Waist,
    /// The end of a sleeve, in its hem.
    Sleeve,
    /// The end of a leg, in its hem.
    Leg,
}

impl ElasticAt {
    /// The narrowest and the widest elastic there, mm.
    pub const fn widths_mm(self) -> [f64; 2] {
        match self {
            Self::Waist => [ELASTIC_WAIST_MIN_MM, ELASTIC_MAX_MM],
            Self::Sleeve | Self::Leg => [ELASTIC_MIN_MM, ELASTIC_END_MAX_MM],
        }
    }

    /// The width an elastic asked `mm` wide has there.
    fn width_mm(self, mm: f64) -> f64 {
        let [least, most] = self.widths_mm();
        mm.clamp(least, most)
    }
}

/// An elastic of the document on its garment.
#[derive(Clone, Debug, PartialEq)]
pub struct GarmentElastic {
    /// The line, the ring and its edges; at a waist the casing: its height, letter and geometry.
    /// [`GarmentBand::problem`] and [`GarmentBand::opening`] say nothing here.
    pub band: GarmentBand,
    /// The width of the elastic, mm: what was asked, within what that border takes.
    pub width_mm: f64,
    pub at: ElasticAt,
    /// The garment goes round each leg by itself: a waist opens above the crotch alone.
    pub legs: bool,
    /// What has to pass, mm.
    pub need_mm: f64,
    /// The border as traced, hems included, mm.
    pub traced_mm: f64,
    /// The arm or the leg where the border is, mm; infinite at a waist, which is traced on the body.
    pub limb_mm: f64,
    /// The border as opened, mm: how long the elastic stretches, and the casing is.
    pub ring_mm: f64,
    /// The same border on the other side of the body, if the garment has it.
    pub twin: Option<u32>,
    /// Darts end at the border.
    pub darts: bool,
    /// Why there is no elastic: the pattern is then as without it.
    pub problem: Option<ElasticProblem>,
}

impl GarmentElastic {
    pub(super) fn new() -> Self {
        Self {
            band: GarmentBand::new(),
            width_mm: 0.0,
            at: ElasticAt::Waist,
            legs: false,
            need_mm: 0.0,
            traced_mm: 0.0,
            limb_mm: f64::INFINITY,
            ring_mm: 0.0,
            twin: None,
            darts: false,
            problem: None,
        }
    }

    fn clear(&mut self) {
        self.band.clear();
        (self.width_mm, self.at, self.legs) = (0.0, ElasticAt::Waist, false);
        (self.need_mm, self.traced_mm, self.ring_mm) = (0.0, 0.0, 0.0);
        self.limb_mm = f64::INFINITY;
        (self.twin, self.darts, self.problem) = (None, false, None);
    }

    /// The garment has the border on both sides: two of them.
    pub fn pair(&self) -> bool {
        self.twin.is_some()
    }

    /// The rings it is on.
    pub fn rings(&self) -> impl Iterator<Item = u32> + '_ {
        std::iter::once(self.band.ring).chain(self.twin)
    }

    /// The casing, of one that holds at a waist.
    pub fn casing(&self) -> Option<&GarmentBand> {
        (self.problem.is_none() && self.at == ElasticAt::Waist).then_some(&self.band)
    }

    /// The least margin of its border, mm, of one that holds in the hem of a sleeve or of a leg.
    pub fn hem_mm(&self) -> Option<f64> {
        let there = self.problem.is_none() && self.at != ElasticAt::Waist;
        there.then_some(self.width_mm + ELASTIC_HEM_MM)
    }

    /// Whether its border is to be opened: it holds, or the pieces have not the room for it.
    pub(super) fn asks(&self) -> bool {
        matches!(self.problem, None | Some(ElasticProblem::NoRoom))
    }

    /// What the elastic holds the border to, mm.
    pub fn worn_mm(&self) -> f64 {
        let slimmest = match self.at {
            ElasticAt::Waist => 0.0,
            ElasticAt::Sleeve | ElasticAt::Leg => self.need_mm / (ELASTIC_TIGHT * ELASTIC_STRETCH),
        };
        self.traced_mm.min(self.limb_mm).max(slimmest)
    }

    /// The elastic to cut, mm.
    pub fn cut_mm(&self) -> f64 {
        elastic_cut_mm(self.worn_mm())
    }
}

/// What the garment says of its borders ([`super::entry::elastic_places`]).
#[derive(Clone, Copy)]
pub enum Places<'a> {
    /// Per ring, where on the body it is an elastic can go.
    Told(&'a [Option<ElasticAt>]),
    /// Half a garment, or two of them: no border is a waist.
    Untold,
    /// A piece is still to be flattened: as they were.
    Later,
}

/// What [`BandSet::find_elastics`] reads besides the garment.
#[derive(Clone, Copy)]
pub struct ElasticsInput<'a> {
    pub places: Places<'a>,
    /// Per ring, the arm or the leg at the end of a sleeve or of a leg, mm; infinite elsewhere.
    pub limb_mm: &'a [f64],
    /// What passes a waist, the end of a sleeve and that of a leg, mm; `None` with no body measured.
    pub need_mm: Option<[f64; 3]>,
    /// The lines whose pieces do not open enough.
    pub no_room: &'a [CurveId],
    /// The elastics before: where they were, for [`Places::Later`].
    pub shown: &'a [GarmentElastic],
}

impl BandSet {
    /// Reads the elastics of `doc` on `garment`, which `work` has read ([`BandWork::read`]), before
    /// [`BandSet::resolve`]. Their casings are cut after: [`BandSet::close_casings`].
    pub fn find_elastics(
        &mut self,
        doc: &Bands,
        garment: &BandsInput<'_>,
        input: &ElasticsInput<'_>,
        work: &BandWork,
    ) {
        self.used_elastics = 0;
        if garment.pieces.is_empty() || work.rings.missing > 0 {
            return;
        }
        let _span = tracing::trace_span!("elastics").entered();
        for (curve, mm) in doc.elastics() {
            if self.used_elastics == self.elastics.len() {
                self.elastics.push(GarmentElastic::new());
            }
            let (before, rest) = self.elastics.split_at_mut(self.used_elastics);
            let own = &mut rest[0];
            own.clear();
            (own.band.curve, own.width_mm) = (curve, mm);
            match find(garment, input, before, work, own) {
                None => continue,
                Some(Err(problem)) => own.problem = Some(problem),
                Some(Ok(())) => {}
            }
            self.used_elastics += 1;
        }
    }

    /// Cuts the casings on the borders as opened, which `work` has read again, and gives them the
    /// letters after those of the waistbands and the cuffs.
    pub fn close_casings(&mut self, garment: &BandsInput<'_>, work: &mut BandWork) {
        if self.used_elastics == 0 {
            return;
        }
        let held = self.bands().iter().filter(|b| b.problem.is_none()).count();
        let held = held + self.held_cuffs().count();
        let mut label = small(garment.table.seams.len() + held);
        let own = self.elastics[..self.used_elastics].iter_mut();
        for elastic in own.filter(|e| e.casing().is_some()) {
            let of = BandInput {
                table: garment.table,
                pieces: garment.pieces,
                sides: garment.sides,
                unopened: garment.unopened,
                rings: &work.rings,
                ring: elastic.band.ring as usize,
            };
            let spec = BandSpec {
                height_mm: elastic.band.height_mm,
                // A waist goes round the body.
                around: Some(true),
                ..BandSpec::default()
            };
            if waistband(&of, &spec, &mut elastic.band.piece).is_err() {
                elastic.problem = Some(ElasticProblem::Length);
                continue;
            }
            elastic.band.label = label;
            label = label.saturating_add(1);
        }
        self.find_joints(garment.pieces);
    }

    /// Every elastic, by increasing line, orphans left out.
    pub fn elastics(&self) -> &[GarmentElastic] {
        &self.elastics[..self.used_elastics]
    }

    /// Those that are on the garment.
    pub fn held_elastics(&self) -> impl Iterator<Item = &GarmentElastic> + '_ {
        self.elastics().iter().filter(|e| e.problem.is_none())
    }

    /// The casings to cut, at the waists.
    pub fn casings(&self) -> impl Iterator<Item = &GarmentBand> + '_ {
        self.elastics().iter().filter_map(GarmentElastic::casing)
    }
}

impl BandWork {
    /// Takes away the openings found by themselves that reach the waist of an elastic of `set`: the
    /// wearer gets in without. Whether there was any.
    pub(super) fn drop_found(&mut self, set: &BandSet) -> bool {
        let Self {
            openings, rings, ..
        } = self;
        let count = openings.len();
        openings.retain(|o| {
            let (piece, corner) = (o.corner.piece as usize, o.corner.corner as usize);
            let ring = rings.through(piece, corner, o.corner.place);
            let on = |b: &GarmentBand| ring == Some(b.ring as usize);
            o.start.kind != StartKind::Found || !set.casings().any(on)
        });
        openings.len() < count
    }
}

/// Puts `own`, of which the line and the width are set, on its border. `None`: the line is not on the
/// table, or nothing is known of the garment yet.
fn find(
    garment: &BandsInput<'_>,
    input: &ElasticsInput<'_>,
    before: &[GarmentElastic],
    work: &BandWork,
    own: &mut GarmentElastic,
) -> Option<Result<(), ElasticProblem>> {
    let (need, curve) = (input.need_mm?, own.band.curve);
    let along = |piece: u32, edge: u32| {
        let body = garment.bodies.get(piece as usize);
        body.is_some_and(|b| runs_along(b.mesh, edge, curve.0).is_some())
    };
    let place = |ring: usize| match input.places {
        Places::Told(places) => {
            let legs = places.contains(&Some(ElasticAt::Leg));
            let limb = input.limb_mm.get(ring).copied().unwrap_or(f64::INFINITY);
            Some((places.get(ring).copied().flatten()).map(|at| (at, legs, limb)))
        }
        Places::Untold => Some(None),
        Places::Later => {
            let mut shown = input.shown.iter().filter(|e| e.asks());
            let own = shown.find(|e| e.band.curve == curve);
            own.map(|e| Some((e.at, e.legs, e.limb_mm)))
        }
    };
    let rings = &work.rings;
    let mut why = None;
    for ring in 0..rings.rings.len() {
        let edges = rings.edges_of(ring);
        if !edges.iter().any(|e| along(e.piece, e.edge)) {
            continue;
        }
        let twin = twin_of(rings, ring);
        if twin.is_some_and(|t| (t as usize) < ring) {
            continue;
        }
        let both = || std::iter::once(ring).chain(twin.map(|t| t as usize));
        let taken = |e: &GarmentElastic| e.asks() && e.rings().any(|r| r as usize == ring);
        let opens = |ring: usize| {
            let mut own = work.openings_on(ring);
            own.any(|o| o.start.kind != StartKind::Found) || work.slit_on(garment.slits, ring)
        };
        let traced_mm = traced(garment.unopened, edges);
        let Some(place) = place(ring) else {
            // Whatever the border goes round, the elastic is not there.
            if both().any(opens) {
                why.get_or_insert(ElasticProblem::Opening);
                continue;
            }
            return None;
        };
        let Some((at, legs, limb_mm)) = place else {
            why.get_or_insert(ElasticProblem::NotHere);
            continue;
        };
        let need_mm = need[at as usize];
        let most = traced_mm.max(need_mm + ELASTIC_ROOM_MM);
        let problem = if before.iter().any(taken) {
            Some(ElasticProblem::Taken)
        } else if both().any(opens) {
            Some(ElasticProblem::Opening)
        } else if !(traced_mm >= ELASTIC_BORDER_MIN_MM && most <= BAND_LEN_MAX_MM) {
            Some(ElasticProblem::Length)
        } else {
            None
        };
        if let Some(problem) = problem {
            why.get_or_insert(problem);
            continue;
        }
        (own.at, own.legs) = (at, legs);
        (own.need_mm, own.traced_mm) = (need_mm, traced_mm);
        own.limb_mm = limb_mm;
        own.width_mm = at.width_mm(own.width_mm);
        own.ring_mm = rings.rings[ring].sewn_mm;
        own.twin = twin;
        own.darts = darts(garment.table, edges);
        own.band.height_mm = own.width_mm + CASING_ROOM_MM;
        own.band.ring = small(ring);
        own.band.edges.extend_from_slice(edges);
        return Some(if input.no_room.contains(&curve) {
            Err(ElasticProblem::NoRoom)
        } else {
            Ok(())
        });
    }
    let sewn = || {
        let mut sides = garment.table.seams.iter().flat_map(|s| s.sides);
        sides.any(|s| along(s.piece, s.edge))
    };
    why.or_else(|| sewn().then_some(ElasticProblem::NotHere))
        .map(Err)
}

/// The girth of the border made of `edges`, on the outlines before any opening, mm.
fn traced(unopened: &[&PatternPiece], edges: &[RingEdge]) -> f64 {
    let own = |e: &RingEdge| {
        let edge = unopened.get(e.piece as usize)?.edges.get(e.edge as usize)?;
        Some(edge.len_mm)
    };
    edges.iter().map(|e| own(e).unwrap_or(f64::NAN)).sum()
}

/// Whether the border made of `edges` goes over the mouth of a dart.
fn darts(table: &SeamTable, edges: &[RingEdge]) -> bool {
    let over = |e: &RingEdge| match e.next {
        Crossing::Seam(k) => {
            let seam = table.seams.get(k as usize);
            seam.is_some_and(|s| s.kind == SeamKind::Dart)
        }
        Crossing::Along | Crossing::Open | Crossing::End => false,
    };
    edges.iter().any(over)
}
