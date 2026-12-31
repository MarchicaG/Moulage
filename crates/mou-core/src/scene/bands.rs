//! The waistbands of the document on the pattern (M8-T14, D165): for every line with a band,
//! the ring of free border it is on, and the pieces to cut.
//!
//! [`BandSet::resolve`] reads the bands of the document ([`Bands`]), the seam table and the
//! pieces as printed, finds the rings of the garment and asks
//! [`mou_pattern::band::waistband`] for the band of each. It is derived data: never in the
//! file. A band is the first piece of a garment that is no region of the body: it is not a
//! piece of the document and has no [`PieceId`](crate::PieceId); what lists the pieces lists
//! the bands after them.
//!
//! # Which ring
//!
//! The one that runs along the line. The band is that of the whole ring, whatever other lines
//! it runs along: a waist drawn as a line in front and another behind has one band, and the
//! second line that asks for it is [`BandProblem::Taken`]. If several rings run along the line
//! the first that can have a band has it. A line with no edge on the table is an orphan and is
//! left out; one that is only sewn is [`BandProblem::Sewn`]. While a piece has no outline yet
//! nothing is said of any band. A ring a slit starts from has none ([`BandProblem::Slit`]): the
//! band would be sewn across the opening.
//!
//! With the mirror off nothing says which borders go round the body, so it is read on the
//! body: how many times the ring turns about the upright axis in the middle of it. Half a
//! garment goes up the front as it comes down the back, an armhole and the hem of a leg do not
//! have the axis inside: 0 for all of them.
//!
//! # Where it opens
//!
//! At the longest opening that reaches the ring, and it is sewn over the others: with a short zip
//! more the garment opens as before. [`BandStart::before`] is the one rule, here and in
//! `scene::entry`; the drawing on the body and the print follow the band. Each size has its own
//! lengths, so the longest can be another one: the print says it by sizes. A seam the garment has
//! twice opens on the traced side only.
//!
//! # Letters and marks
//!
//! The band and the border it is sewn to have a letter, after those of all the seams, so none
//! of these changes. A joint of a band that falls where the garment has nothing to match asks
//! for a notch there: [`BandSet::joints`].
//!
//! # Cuffs
//!
//! The cuffs of the document (M10) are straight bands too, at the ends of the sleeves:
//! [`BandSet::find_cuffs`], after the waistbands. They are a list of their own
//! ([`BandSet::cuffs`]), so that who reads [`BandSet::bands`] has the waistbands alone; the parts,
//! the letters and the joints of the two are in one row, the waistbands first.
//!
//! - **Which ring**: a closed one whose pieces are all sleeves ([`super::entry`]). The same sleeve
//!   on the other side of the body has the same cuff, which is cut twice.
//! - **Whether it opens**: if the hand has not [`JUST_ROOM_MM`] in the closed one, at each size on
//!   its own. Then the end of the seam of the sleeve is left open above it, as long as the hand
//!   needs ([`super::entry::cuff_opening`]); of several seams the one furthest back, on the neutral
//!   body so that it is the same at every size. If none can be left open, a cuff the hand just
//!   passes stays closed, and one it does not is refused.
//! - **Which end goes under**: that on the back edge of the opening, as a shirt; of an opening right
//!   at the back, that on the side of the body. This too is read on the neutral body.
//!
//! # Elastics
//!
//! Those of the document (M11) are found before all of these, by [`super::elastics`]: their borders
//! take nothing else, and the casings at the waists are the last bands of [`BandSet::held`].
//!
//! Nothing is allocated once the buffers have grown.

use std::f64::consts::TAU;

use glam::{DVec2, DVec3};
use mou_io::lang::{DerivedPiece, Lang};
use mou_io::pdf::{
    Band, BandMeets, BandNotch, BandPart, BandRefusal, Bands as PrintBands, CuffNote, CuffOpening,
    CuffRefusal, ElasticNote, ElasticPlace, ElasticRefusal, Opening, OpeningMark,
};
use mou_mesh::body::BodyAsset;
use mou_pattern::allowance::{CutLine, NotchMark, notch_marks};
use mou_pattern::band::{
    BAND_ALLOWANCE_MM, BandCorner, BandError, BandInput, BandMark, BandPiece, BandSpec, waistband,
};
use mou_pattern::facing::FacingWorkspace;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::piece::PieceMesh;
use mou_pattern::rings::{Place, RingEdge, RingPiece, Rings, rings};
use mou_pattern::seams::{NO_NOTCH, Notch, NotchKind, Seam, SeamKind, SeamSide, SeamTable};
use mou_pattern::sheet::{CentreSide, FABRIC_WIDTH_MM, PrintPiece, fits_across};
use mou_pattern::turn::Turns;

use super::closures::{ClosureSet, SeamClosure, along_edge, ends_of, runs_along};
use super::collars::CollarSet;
use super::elastics::{ElasticAt, GarmentElastic};
use super::entry::{CuffSeam, JUST_ROOM_MM, NO_ROOM_MM, OpenSpan, Verdict, is_sleeve};
use super::facings::twin_of;
use super::fly::{FLY_BAND_MM, FlySet, OVER_IS_WEARERS_RIGHT};
use super::names::CutName;
use crate::bands::Bands;
use crate::lines::CurveId;
use crate::update::{BandProblem, CuffProblem, ElasticProblem};

/// Two places on the chain of a closure closer than this are the same, mm.
const SAME_MM: f64 = 1e-6;

/// The seam of a notch that is of no seam of the table.
const NO_SEAM: u32 = u32::MAX;

/// What opens a garment. Of openings as long as each other the first takes the band.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum StartKind {
    /// A zip of the user.
    Zip,
    /// The opening found by itself (D116).
    Found,
    /// A centre left open, whole.
    CentreBack,
    CentreFront,
}

/// An opening of the garment, as a place for a band to start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandStart {
    /// All of it, over the lines it goes along, mm.
    pub len_mm: f64,
    pub kind: StartKind,
    /// Its line where it reaches the border.
    pub curve: CurveId,
}

impl BandStart {
    /// Whether a band on a border that both reach starts at this one: the longest, to a
    /// thousandth of mm; then the first by kind, then by line. A total order.
    pub fn before(&self, other: &Self) -> bool {
        let step = |mm: f64| (mm * 1e3).round();
        let longer = step(other.len_mm).total_cmp(&step(self.len_mm));
        longer
            .then(self.kind.cmp(&other.kind))
            .then(self.curve.0.cmp(&other.curve.0))
            .is_lt()
    }
}

/// An opening where it reaches a border.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandOpening {
    pub start: BandStart,
    /// The seam it is in; none for a centre left open.
    pub seam: Option<u32>,
    pub(super) corner: BandCorner,
}

/// The garment, as [`BandSet::resolve`] reads it. The slices are per piece, in the order of the
/// seam table.
#[derive(Clone, Copy)]
pub struct BandsInput<'a> {
    pub table: &'a SeamTable,
    pub pieces: &'a [RingPiece<'a>],
    /// Per edge, which centre of the body it is on.
    pub sides: &'a [&'a [Option<CentreSide>]],
    /// The outlines before the openings.
    pub unopened: &'a [&'a PatternPiece],
    pub bodies: &'a [BandBody<'a>],
    /// The laps of the buttoned centres (M8) that hold: one refused is an open centre.
    pub laps: &'a [HeldLap],
    /// The collars of the garment (M10): their necklines take nothing else.
    pub collars: &'a CollarSet,
    pub closures: &'a ClosureSet,
    pub slits: &'a ClosureSet,
    /// The flies (M8): their zips are among `closures`.
    pub flies: &'a FlySet,
    /// The opening found by itself (D116), empty with a closure that holds.
    pub found: &'a [Opening],
    pub mirror: bool,
    /// Per edge, whether it is a hem: free, with the piece above it.
    pub hems: &'a [&'a [bool]],
}

/// A buttoned edge with its lap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldLap {
    /// The piece, as in the seam table, and its edge along the centre.
    pub piece: u32,
    pub edge: u32,
    /// How far the lap goes past the centre, mm.
    pub lap_mm: f64,
    /// The same along its upper end as it is cut, mm, where the stand of a collar lies on it: a border
    /// that meets the centre askew is a little longer. 0 in a garment without collars.
    pub top_mm: f64,
    /// How wide its buttons are, mm.
    pub button_mm: f64,
}

/// A piece on the body.
#[derive(Clone, Copy)]
pub struct BandBody<'a> {
    pub mesh: &'a PieceMesh,
    /// Its vertices on the body.
    pub pos: &'a [DVec3],
}

/// A band of the document on its garment.
#[derive(Clone, Debug, PartialEq)]
pub struct GarmentBand {
    pub curve: CurveId,
    /// Height asked, folded, mm.
    pub height_mm: f64,
    /// Why there is no band: the pattern is then as without it, and what follows is empty.
    pub problem: Option<BandProblem>,
    /// Its letter as a number (`mou_pattern::seams::letters`), after those of the seams.
    pub label: u32,
    /// The band: lengths, parts, notches with the points of the garment they meet, curve.
    pub piece: BandPiece,
    /// The ring it is on, in the [`Rings`] of the garment: the same number as in those of
    /// `scene::entry`, that are of the same pieces and seams.
    pub ring: u32,
    /// The free edges it is sewn to, round the ring ([`Rings::edges_of`]): pieces by their
    /// index in the seam table.
    pub edges: Vec<RingEdge>,
    /// The opening it starts at, and whether others reach the border, which it is sewn over.
    pub opening: Option<BandOpening>,
    pub others: bool,
    /// The lines of the zips among those others: they do not open at the top any more.
    pub shut: Vec<CurveId>,
    /// The least and the widest margin of those edges, mm: the band has the widest there, a
    /// margin too wide can be trimmed. See [`BandSet::set_margins`].
    pub margins_mm: [f64; 2],
}

impl GarmentBand {
    /// Where the opening it starts at is, for the PDF.
    pub(crate) fn opens(&self) -> Option<BandMeets> {
        self.opening.and_then(|o| match o.start.curve {
            CurveId::CENTRE_FRONT => Some(BandMeets::CentreFront),
            CurveId::CENTRE_BACK => Some(BandMeets::CentreBack),
            _ => o.seam.map(BandMeets::Seam),
        })
    }

    pub(super) fn new() -> Self {
        Self {
            curve: CurveId(0),
            height_mm: 0.0,
            problem: None,
            label: 0,
            piece: BandPiece::new(),
            ring: 0,
            edges: Vec::new(),
            opening: None,
            others: false,
            shut: Vec::new(),
            margins_mm: [BAND_ALLOWANCE_MM; 2],
        }
    }

    pub(super) fn clear(&mut self) {
        self.problem = None;
        self.label = 0;
        self.opening = None;
        self.others = false;
        self.shut.clear();
        self.piece.clear();
        self.ring = 0;
        self.edges.clear();
        self.margins_mm = [BAND_ALLOWANCE_MM; 2];
    }

    /// The edges of the pieces it is sewn to, `(piece, edge)`, once each, in the order of the
    /// ring: a piece on the fold or cut twice is there more than once.
    pub fn sewn_edges(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        once_each(&self.edges)
    }
}

/// The edges of the pieces a ring goes along, `(piece, edge)`, once each, in its order.
pub(super) fn once_each(edges: &[RingEdge]) -> impl Iterator<Item = (u32, u32)> + '_ {
    let key = |e: &RingEdge| (e.piece, e.edge);
    let all = edges.iter().enumerate();
    all.filter(move |(i, e)| edges[..*i].iter().all(|b| key(b) != key(e)))
        .map(move |(_, e)| key(e))
}

/// The end of a sleeve is as long as this at least to have a cuff, sewn, mm.
pub const CUFF_LEN_MIN_MM: f64 = 150.0;

/// How much of a step towards the body counts beside one backwards, to tell which edge of an
/// opening goes under: only an opening within some 15 degrees of the back or of the front of the arm
/// is decided by it.
const TO_BODY: f64 = 0.25;

/// What the print adds to the line of a cuff for its number ([`Band::id`]): after those of all the
/// waistbands, and never one of theirs.
const CUFF_ID: u32 = 1 << 31;

/// The same of the casing of an elastic.
const CASING_ID: u32 = 1 << 30;

/// The seam of a sleeve left open above its cuff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CuffGap {
    /// The seam, by its index in the table.
    pub seam: u32,
    /// How much of it stays open, mm along its side 0.
    pub mm: f64,
    /// That side.
    pub side: CuffSeam,
    /// Where the sewing stops, on each side of the seam.
    pub marks: [Option<OpeningMark>; 2],
    /// The piece the front edge of the opening is of; `None` where both edges are of one piece.
    pub front: Option<u32>,
}

impl CuffGap {
    /// The stretch left open, on side 0 of the seam.
    pub fn span(&self) -> OpenSpan {
        self.side.span(self.mm)
    }
}

/// A cuff of the document on its garment.
#[derive(Clone, Debug, PartialEq)]
pub struct GarmentCuff {
    /// The band it is: line, height, letter, geometry, ring and edges. [`GarmentBand::problem`] and
    /// [`GarmentBand::opening`] say nothing here: `problem` and `opening` below do.
    pub band: GarmentBand,
    /// Why there is no cuff: the pattern is then as without it.
    pub problem: Option<CuffProblem>,
    /// What is left open above it; `None` if it is closed.
    pub opening: Option<CuffGap>,
    /// The end of the same sleeve on the other side of the body, if the garment has it.
    pub twin: Option<u32>,
}

impl GarmentCuff {
    fn new() -> Self {
        Self {
            band: GarmentBand::new(),
            problem: None,
            opening: None,
            twin: None,
        }
    }

    fn clear(&mut self) {
        self.band.clear();
        (self.problem, self.opening, self.twin) = (None, None, None);
    }

    /// The garment has the sleeve on both sides: it is cut twice.
    pub fn pair(&self) -> bool {
        self.twin.is_some()
    }

    /// The rings it is on.
    pub fn rings(&self) -> impl Iterator<Item = u32> + '_ {
        std::iter::once(self.band.ring).chain(self.twin)
    }
}

/// What [`BandSet::find_cuffs`] reads besides the garment.
#[derive(Clone, Copy)]
pub struct CuffsInput<'a> {
    pub asset: &'a BodyAsset,
    /// What a hand needs to pass, mm.
    pub hand_mm: f64,
    /// The line of the flounce of the document: its border takes no cuff.
    pub flounce: Option<CurveId>,
}

/// A piece to cut of a band: all of it, or a part of one too long for a sheet. It stands, as
/// the grain does: see [`BandPiece::outline`] for its frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BandCut {
    /// Index into [`BandSet::bands`], or for a cuff into [`BandSet::cuffs`] and for a casing into
    /// [`BandSet::elastics`], and which of its parts, of how many.
    pub band: u32,
    pub part: u32,
    pub parts: u32,
    /// It is of a cuff; and it is cut twice.
    pub cuff: bool,
    pub pair: bool,
    /// It is of the casing of an elastic.
    pub casing: bool,
    /// "Waistband, cut 1 + interfacing": [`BandSet::set_names`].
    pub name: CutName,
    /// The seam line: edge 0 is the one sewn to the garment.
    pub piece: PatternPiece,
    pub cut: CutLine,
    /// The notches drawn on the cut line: those of [`BandPiece::notches_of`] that are not
    /// corners.
    pub marks: Vec<NotchMark>,
    /// The line it is folded along, from its left end to its right end.
    pub fold: [DVec2; 2],
}

impl BandCut {
    /// The part as the sheets, the fabric and the PDF take it: on no centre, and cut once but for
    /// the cuffs of two sleeves. The PDF says itself how many to cut.
    pub fn print(&self) -> PrintPiece<'_> {
        PrintPiece {
            piece: &self.piece,
            cut_line: &self.cut,
            notches: &self.marks,
            name: self.name.bare(),
            mirrored_pair: self.pair,
            centre: &[],
            gather: &[],
        }
    }

    /// The box it takes, in its frame.
    pub fn room(&self) -> [DVec2; 2] {
        self.cut.bbox
    }
}

/// The bands of a document on its garment.
#[derive(Clone, Debug, Default)]
pub struct BandSet {
    /// The first `used` are the bands, by increasing line; the others wait with their buffers.
    bands: Vec<GarmentBand>,
    used: usize,
    /// The same of the cuffs.
    cuffs: Vec<GarmentCuff>,
    used_cuffs: usize,
    /// The same of the elastics ([`super::elastics`]).
    pub(super) elastics: Vec<GarmentElastic>,
    pub(super) used_elastics: usize,
    /// The same of the parts, band after band, then cuff after cuff, then casing after casing.
    parts: Vec<BandCut>,
    used_parts: usize,
    /// See [`BandSet::joints`].
    joints: Vec<Notch>,
}

/// Two sets are the same if their bands and their joints are: the parts are cut from them.
impl PartialEq for BandSet {
    fn eq(&self, other: &Self) -> bool {
        self.bands() == other.bands()
            && self.cuffs() == other.cuffs()
            && self.elastics() == other.elastics()
            && self.joints == other.joints
    }
}

/// The buffers of [`BandSet::resolve`].
#[derive(Default)]
pub struct BandWork {
    pub(super) rings: Rings,
    /// The openings, once for each border they reach.
    pub(super) openings: Vec<BandOpening>,
    /// The rings that have a band.
    taken: Vec<usize>,
    /// The notches of a part.
    notches: Vec<Notch>,
    /// Of the facings ([`super::facings`]): where the openings reach a border, and the buffers
    /// of the geometry.
    pub(super) corners: Vec<BandCorner>,
    pub(super) facing: FacingWorkspace,
}

impl BandWork {
    /// The borders of the garment last read.
    pub(super) fn rings(&self) -> &Rings {
        &self.rings
    }

    /// A piece of it was not flattened yet.
    pub(super) fn is_missing(&self) -> bool {
        self.rings.missing > 0
    }
}

/// The edges of a border on the pieces turned.
pub(super) fn turn_ring(edges: &mut [RingEdge], turns: &Turns) {
    for edge in edges {
        turns.set(edge.piece, &mut edge.edge);
    }
}

impl BandSet {
    /// The same on the pieces turned: see `scene::nest`.
    pub(super) fn turn(&mut self, turns: &Turns) {
        let cuffs = &mut self.cuffs[..self.used_cuffs];
        for gap in cuffs.iter_mut().filter_map(|c| c.opening.as_mut()) {
            turns.set(gap.side.piece, &mut gap.side.edge);
        }
        let bands = self.bands[..self.used].iter_mut();
        for band in bands.chain(cuffs.iter_mut().map(|c| &mut c.band)) {
            turn_ring(&mut band.edges, turns);
            band.piece.turn(turns);
            if let Some(opening) = &mut band.opening {
                turns.set(opening.corner.piece, &mut opening.corner.corner);
            }
        }
        for joint in &mut self.joints {
            turns.set(joint.piece, &mut joint.edge);
        }
    }

    /// The waistbands, by increasing line, orphans left out.
    pub fn bands(&self) -> &[GarmentBand] {
        &self.bands[..self.used]
    }

    /// The cuffs, by increasing line, orphans left out.
    pub fn cuffs(&self) -> &[GarmentCuff] {
        &self.cuffs[..self.used_cuffs]
    }

    /// The cuffs that are cut.
    pub fn held_cuffs(&self) -> impl Iterator<Item = &GarmentCuff> + '_ {
        self.cuffs().iter().filter(|c| c.problem.is_none())
    }

    /// The waistbands, the cuffs and the casings that are cut, in the order of their letters.
    pub fn held(&self) -> impl Iterator<Item = &GarmentBand> + '_ {
        let bands = self.bands().iter().filter(|b| b.problem.is_none());
        let bands = bands.chain(self.held_cuffs().map(|c| &c.band));
        bands.chain(self.casings())
    }

    /// The edges that take nothing else: those the bands of [`BandSet::held`] are sewn to, and the
    /// hems with an elastic.
    pub(super) fn taken_edges(&self) -> impl Iterator<Item = &RingEdge> + '_ {
        let hems = self.held_elastics().filter(|e| e.casing().is_none());
        let bands = self.held().chain(hems.map(|e| &e.band));
        bands.flat_map(|b| &b.edges)
    }

    /// The band `cut` is a part of.
    pub fn band_of(&self, cut: &BandCut) -> &GarmentBand {
        let k = cut.band as usize;
        if cut.cuff {
            &self.cuffs()[k].band
        } else if cut.casing {
            &self.elastics()[k].band
        } else {
            &self.bands()[k]
        }
    }

    /// The pieces to cut, band after band, each band from left to right; then the cuffs, then the
    /// casings.
    pub fn parts(&self) -> &[BandCut] {
        &self.parts[..self.used_parts]
    }

    /// The notches the garment needs for the joints of the bands that meet nothing of it, with
    /// no seam; pieces by their index in the seam table.
    pub fn joints(&self) -> &[Notch] {
        &self.joints
    }

    pub fn is_empty(&self) -> bool {
        self.used == 0 && self.used_cuffs == 0 && self.used_elastics == 0
    }

    /// Whether a slit of `slits` starts from a border that has a band. `work` is that of the
    /// last [`BandSet::resolve`].
    pub fn meets(&self, work: &BandWork, slits: &ClosureSet) -> bool {
        let mut rings = self.held().map(|b| b.ring as usize);
        rings.any(|ring| work.slit_on(slits, ring))
    }

    /// Empties it, keeping the buffers.
    pub fn clear(&mut self) {
        self.clear_bands();
        self.used_elastics = 0;
    }

    /// The same but for the elastics.
    fn clear_bands(&mut self) {
        self.used = 0;
        self.used_cuffs = 0;
        self.used_parts = 0;
        self.joints.clear();
    }

    /// Reads the bands `doc` of a garment, which `work` has read ([`BandWork::read`]), after its
    /// elastics ([`BandSet::find_elastics`]). The parts are not cut yet: [`BandSet::cut`].
    pub fn resolve(&mut self, doc: &Bands, input: &BandsInput<'_>, work: &mut BandWork) {
        self.clear_bands();
        if doc.is_empty() {
            return;
        }
        let _span = tracing::trace_span!("bands").entered();
        if input.pieces.is_empty() || work.rings.missing > 0 {
            return;
        }
        work.taken.clear();
        let elastics = self.elastics[..self.used_elastics].iter();
        let elastics = elastics.filter(|e| e.problem.is_none());
        let rings = elastics.flat_map(GarmentElastic::rings);
        work.taken.extend(rings.map(|r| r as usize));
        let mut label = u32::try_from(input.table.seams.len()).unwrap_or(u32::MAX);
        for (curve, height_mm) in doc.iter() {
            if self.used == self.bands.len() {
                self.bands.push(GarmentBand::new());
            }
            let band = &mut self.bands[self.used];
            band.clear();
            (band.curve, band.height_mm) = (curve, height_mm);
            match work.find(input, band) {
                None => continue,
                Some(Err(problem)) => band.problem = Some(problem),
                Some(Ok(())) => {
                    band.label = label;
                    label = label.saturating_add(1);
                }
            }
            self.used += 1;
        }
        self.find_joints(input.pieces);
    }

    /// Reads the cuffs of `doc`, right after [`BandSet::resolve`] on the same `doc` and `garment`.
    /// `opens` says how much of a seam of a sleeve to leave open and what the hand then finds, or
    /// that there is no room ([`super::entry::cuff_opening`]).
    pub fn find_cuffs(
        &mut self,
        doc: &Bands,
        garment: &BandsInput<'_>,
        input: &CuffsInput<'_>,
        work: &mut BandWork,
        mut opens: impl FnMut(&CuffSeam, &Rings) -> Option<(f64, Verdict)>,
    ) {
        if doc.cuffs().len() == 0 || garment.pieces.is_empty() || work.rings.missing > 0 {
            return;
        }
        let _span = tracing::trace_span!("cuffs").entered();
        let held = self.bands().iter().filter(|b| b.problem.is_none()).count();
        let mut label = small(garment.table.seams.len() + held);
        for (curve, height_mm) in doc.cuffs() {
            if self.used_cuffs == self.cuffs.len() {
                self.cuffs.push(GarmentCuff::new());
            }
            let cuff = &mut self.cuffs[self.used_cuffs];
            cuff.clear();
            (cuff.band.curve, cuff.band.height_mm) = (curve, height_mm);
            match work.find_cuff(garment, input, cuff, &mut opens) {
                None => continue,
                Some(Err(problem)) => cuff.problem = Some(problem),
                Some(Ok(())) => {
                    cuff.band.label = label;
                    label = label.saturating_add(1);
                }
            }
            self.used_cuffs += 1;
        }
        self.find_joints(garment.pieces);
    }

    /// Gives every band the margin of the edges it is sewn to, `of` a piece and its edge, so
    /// that the two cut edges lie one on the other. Before [`BandSet::cut`].
    pub fn set_margins(&mut self, of: impl Fn(u32, u32) -> Option<f64>) {
        let elastics = self.elastics[..self.used_elastics].iter_mut();
        let elastics = elastics.filter(|e| e.casing().is_some());
        let cuffs = self.cuffs[..self.used_cuffs].iter_mut();
        let bands = self.bands[..self.used].iter_mut();
        let cuffs = cuffs.map(|c| &mut c.band);
        for band in bands.chain(cuffs).chain(elastics.map(|e| &mut e.band)) {
            let all = band
                .sewn_edges()
                .filter_map(|(piece, edge)| of(piece, edge));
            let [least, most] = all.fold([f64::MAX, f64::MIN], |[lo, hi], mm| {
                [lo.min(mm), hi.max(mm)]
            });
            if least <= most {
                band.margins_mm = [least, most];
            }
        }
    }

    /// Cuts the parts of the bands.
    pub fn cut(&mut self, work: &mut BandWork) {
        self.used_parts = 0;
        let bands = (0..).zip(&self.bands[..self.used]);
        let bands = bands.map(|(b, band)| (b, band, false, false));
        let cuffs = (0..).zip(&self.cuffs[..self.used_cuffs]);
        let cuffs = cuffs.map(|(c, cuff)| (c, &cuff.band, true, cuff.pair()));
        let cut = bands.chain(cuffs).map(|own| (own, false));
        let casings = (0..).zip(&self.elastics[..self.used_elastics]);
        let casings = casings.filter_map(|(e, own)| Some((e, own.casing()?, false, false)));
        for ((b, band, cuff, pair), casing) in cut.chain(casings.map(|own| (own, true))) {
            let count = small(band.piece.parts.len());
            for part in 0..count {
                if self.used_parts == self.parts.len() {
                    self.parts.push(BandCut::default());
                }
                let cut = &mut self.parts[self.used_parts];
                (cut.band, cut.part, cut.parts) = (b, part, count);
                (cut.cuff, cut.pair, cut.casing) = (cuff, pair, casing);
                cut.make(&band.piece, band.margins_mm[1], &mut work.notches);
                self.used_parts += 1;
            }
        }
    }

    /// Writes the names of the parts.
    pub(super) fn set_names(&mut self, lang: Lang) {
        for cut in &mut self.parts[..self.used_parts] {
            let (part, parts, pair) = (cut.part, cut.parts, cut.pair);
            let piece = if cut.cuff {
                DerivedPiece::Cuff { part, parts, pair }
            } else if cut.casing {
                DerivedPiece::Casing { part, parts }
            } else {
                DerivedPiece::Band { part, parts }
            };
            cut.name.write(piece, |_| {}, lang);
        }
    }

    /// Adds to `joints` the joints inside an edge of the garment, once each. One at a corner has
    /// the corner to match.
    pub(super) fn find_joints(&mut self, pieces: &[RingPiece<'_>]) {
        let bands = self.bands[..self.used].iter();
        let cuffs = self.cuffs[..self.used_cuffs].iter().map(|c| &c.band);
        let elastics = self.elastics[..self.used_elastics].iter();
        let casings = elastics.filter_map(GarmentElastic::casing);
        let notches = bands.chain(cuffs).chain(casings);
        let notches = notches.flat_map(|b| &b.piece.notches);
        for notch in notches.filter(|n| n.mark == BandMark::Joint) {
            // The two origins of a joint inside an edge are one point.
            let origin = notch.origins[0];
            let Some(outline) = pieces.get(origin.piece as usize).map(|p| p.outline) else {
                continue;
            };
            let edge = outline.edges.get(origin.edge as usize);
            let inside = |len_mm: f64| origin.along_mm > 0.0 && origin.along_mm < len_mm;
            if !edge.is_some_and(|e| inside(e.len_mm)) {
                continue;
            }
            // A joint is the end of a part and the start of the next.
            let again = |j: &Notch| {
                (j.piece, j.edge) == (origin.piece, origin.edge)
                    && (j.s_mm - origin.along_mm).abs() < SAME_MM
            };
            if self.joints.iter().any(again) {
                continue;
            }
            let at = along_edge(outline, origin.edge, origin.along_mm);
            if let Some((at, along)) = at {
                self.joints.push(Notch {
                    seam: NO_SEAM,
                    piece: origin.piece,
                    edge: origin.edge,
                    s_mm: origin.along_mm,
                    from_start_mm: origin.along_mm,
                    at,
                    // Out of the piece, which the outline has on its left (y down).
                    dir: along.perp(),
                    kind: NotchKind::Along,
                    mate: NO_NOTCH,
                });
            }
        }
    }
}

impl BandCut {
    /// The part `self.part` of `band`, with `margin_mm` where it is sewn to the garment.
    fn make(&mut self, band: &BandPiece, margin_mm: f64, notches: &mut Vec<Notch>) {
        let part = self.part as usize;
        band.outline(part, &mut self.piece);
        let len_mm = band.parts.get(part).map_or(0.0, |p| p.len_mm);
        self.fold = band.fold(len_mm);
        let mut widths = [BAND_ALLOWANCE_MM; 4];
        widths[0] = margin_mm;
        cut_square(&self.piece, margin_mm, &mut self.cut);
        notches.clear();
        let drawn = band.notches_of(part).iter().filter(|n| !n.corner);
        notches.extend(drawn.map(|n| Notch {
            seam: NO_SEAM,
            piece: 0,
            edge: 0,
            s_mm: n.at_mm,
            from_start_mm: n.at_mm,
            at: band.at(len_mm, n.at_mm, 0.0),
            dir: DVec2::X,
            kind: NotchKind::Along,
            mate: NO_NOTCH,
        }));
        notch_marks(&self.piece, &widths, &self.cut, notches, &mut self.marks);
    }
}

impl BandWork {
    /// Finds the borders of the garment and, if every piece has its outline, the openings that
    /// reach them.
    pub(super) fn read(&mut self, input: &BandsInput<'_>) {
        rings(input.table, input.pieces, &mut self.rings);
        self.openings.clear();
        if !input.pieces.is_empty() && self.rings.missing == 0 {
            self.find_openings(input);
        }
    }

    /// Makes `band`, of which the line and the height are set. `None`: the line is not on the
    /// table.
    fn find(
        &mut self,
        input: &BandsInput<'_>,
        band: &mut GarmentBand,
    ) -> Option<Result<(), BandProblem>> {
        let curve = band.curve.0;
        let along = |piece: u32, edge: u32| {
            let body = input.bodies.get(piece as usize);
            body.is_some_and(|b| runs_along(b.mesh, edge, curve).is_some())
        };
        let mut why = None;
        for ring in 0..self.rings.rings.len() {
            let edges = self.rings.edges_of(ring);
            if !edges.iter().any(|e| along(e.piece, e.edge)) {
                continue;
            }
            let found = if self.taken.contains(&ring) || input.collars.collared(small(ring)) {
                Err(BandProblem::Taken)
            } else {
                self.band_on(input, ring, band)
            };
            let found = found.and_then(|()| {
                if !self.slit_on(input.slits, ring) {
                    return Ok(());
                }
                band.clear();
                Err(BandProblem::Slit)
            });
            match found {
                Ok(()) => {
                    band.ring = small(ring);
                    band.edges.extend_from_slice(self.rings.edges_of(ring));
                    self.taken.push(ring);
                    return Some(Ok(()));
                }
                Err(problem) => {
                    why.get_or_insert(problem);
                }
            }
        }
        let sewn = || {
            let mut sides = input.table.seams.iter().flat_map(|s| s.sides);
            sides.any(|s| along(s.piece, s.edge))
        };
        why.or_else(|| sewn().then_some(BandProblem::Sewn)).map(Err)
    }

    /// The openings that reach the border `ring`.
    pub(super) fn openings_on(&self, ring: usize) -> impl Iterator<Item = &BandOpening> + '_ {
        self.openings.iter().filter(move |o| {
            let (piece, corner) = (o.corner.piece as usize, o.corner.corner as usize);
            self.rings.through(piece, corner, o.corner.place) == Some(ring)
        })
    }

    /// Whether a slit of `slits` that holds starts from the border `ring`.
    pub(super) fn slit_on(&self, slits: &ClosureSet, ring: usize) -> bool {
        self.slits_on(slits, ring).next().is_some()
    }

    /// The lines of the slits of `slits` that hold and start from the border `ring`, some more than once.
    pub(super) fn slits_on<'a>(
        &'a self,
        slits: &'a ClosureSet,
        ring: usize,
    ) -> impl Iterator<Item = CurveId> + 'a {
        let through = move |piece: u32, corner: u32| {
            let (piece, corner) = (piece as usize, corner as usize);
            // A seam the garment has twice opens on the traced side only.
            self.rings.through(piece, corner, Place::default())
        };
        let open = slits.edges.iter().filter(|e| e.open_mm.is_some());
        let on = open.filter(move |e| {
            let [first, last] = e.chain_mm.map(|mm| mm.abs() < SAME_MM);
            // Past the last corner there is the first: a slit that holds starts on a border.
            let at_last = || through(e.piece, e.edge + 1).or_else(|| through(e.piece, 0));
            (first && through(e.piece, e.edge) == Some(ring)) || (last && at_last() == Some(ring))
        });
        on.filter_map(|e| Some(slits.closures.get(e.closure as usize)?.curve))
    }

    fn band_on(
        &self,
        input: &BandsInput<'_>,
        ring: usize,
        band: &mut GarmentBand,
    ) -> Result<(), BandProblem> {
        let on_ring = || self.openings_on(ring);
        let first = on_ring().reduce(|a, b| if b.start.before(&a.start) { b } else { a });
        band.opening = first.copied();
        band.others = on_ring().any(|o| first.is_some_and(|f| f.start.before(&o.start)));
        for o in on_ring().filter(|o| o.start.kind == StartKind::Zip) {
            let over = first.is_some_and(|f| f.start.before(&o.start));
            if over && !band.shut.contains(&o.start.curve) {
                band.shut.push(o.start.curve);
            }
        }
        // The side with the shield lies under, and the band covers it.
        let fly = first.is_some_and(|o| {
            let mut zips = input.flies.held().map(|f| f.closure as usize);
            let own = |k: usize| input.closures.closures.get(k).map(|c| c.curve);
            o.start.kind == StartKind::Zip && zips.any(|k| own(k) == Some(o.start.curve))
        });
        let plain = BandSpec::default();
        let spec = BandSpec {
            height_mm: band.height_mm,
            opening: first.map(|o| o.corner),
            lap_mm: first.map_or(0.0, |o| lap_at(input, o)),
            overlap_mm: if fly { FLY_BAND_MM } else { plain.overlap_mm },
            // The left end of the band is on the left of the wearer at the centre front.
            overlap_left: fly && OVER_IS_WEARERS_RIGHT,
            around: (!input.mirror).then(|| turns(self.rings.edges_of(ring), input.bodies) != 0),
            ..plain
        };
        let of = BandInput {
            table: input.table,
            pieces: input.pieces,
            sides: input.sides,
            unopened: input.unopened,
            rings: &self.rings,
            ring,
        };
        waistband(&of, &spec, &mut band.piece).map_err(|err| match err {
            BandError::NotClosed | BandError::NoRing | BandError::Unfinished => {
                BandProblem::NotClosed
            }
            BandError::NotAround => BandProblem::NotAround,
            BandError::Length | BandError::Spec => BandProblem::Length,
        })
    }

    /// Makes `cuff`, of which the line and the height are set. `None`: the line is not on the
    /// table.
    fn find_cuff(
        &mut self,
        garment: &BandsInput<'_>,
        input: &CuffsInput<'_>,
        cuff: &mut GarmentCuff,
        opens: &mut impl FnMut(&CuffSeam, &Rings) -> Option<(f64, Verdict)>,
    ) -> Option<Result<(), CuffProblem>> {
        let runs = |curve: CurveId, piece: u32, edge: u32| {
            let body = garment.bodies.get(piece as usize);
            body.is_some_and(|b| runs_along(b.mesh, edge, curve.0).is_some())
        };
        let curve = cuff.band.curve;
        let mut why = None;
        for ring in 0..self.rings.rings.len() {
            let edges = self.rings.edges_of(ring);
            if !edges.iter().any(|e| runs(curve, e.piece, e.edge)) {
                continue;
            }
            // The same sleeve on the other side: a slit or a zip is on the traced one alone, and says
            // nothing there.
            if twin_of(&self.rings, ring).is_some_and(|t| (t as usize) < ring) {
                continue;
            }
            let sleeve = |e: &RingEdge| {
                let body = garment.bodies.get(e.piece as usize);
                body.is_some_and(|b| is_sleeve(b.mesh, &input.asset.zones))
            };
            let flounced = |on: CurveId| edges.iter().any(|e| runs(on, e.piece, e.edge));
            let found = if !self.rings.rings[ring].closed || !edges.iter().all(sleeve) {
                Err(CuffProblem::NotSleeve)
            } else if self.taken.contains(&ring) {
                Err(CuffProblem::Taken)
            } else if self.slit_on(garment.slits, ring) {
                Err(CuffProblem::Slit)
            } else if input.flounce.is_some_and(flounced) {
                Err(CuffProblem::Flounce)
            } else {
                self.cuff_on(garment, input, ring, cuff, opens)
            };
            match found {
                Ok(()) => {
                    cuff.band.ring = small(ring);
                    cuff.band.edges.extend_from_slice(self.rings.edges_of(ring));
                    cuff.twin = twin_of(&self.rings, ring);
                    self.taken.push(ring);
                    self.taken.extend(cuff.twin.map(|t| t as usize));
                    return Some(Ok(()));
                }
                Err(problem) => {
                    why.get_or_insert(problem);
                }
            }
        }
        let sewn = || {
            let mut sides = garment.table.seams.iter().flat_map(|s| s.sides);
            sides.any(|s| runs(curve, s.piece, s.edge))
        };
        why.or_else(|| sewn().then_some(CuffProblem::NotSleeve))
            .map(Err)
    }

    /// Cuts `cuff` for the end of a sleeve `ring`, and finds where it opens.
    fn cuff_on(
        &self,
        garment: &BandsInput<'_>,
        input: &CuffsInput<'_>,
        ring: usize,
        cuff: &mut GarmentCuff,
        opens: &mut impl FnMut(&CuffSeam, &Rings) -> Option<(f64, Verdict)>,
    ) -> Result<(), CuffProblem> {
        let ring_mm = self.rings.rings[ring].sewn_mm;
        if ring_mm.is_nan() || ring_mm < CUFF_LEN_MIN_MM {
            return Err(CuffProblem::Length);
        }
        let room = ring_mm - input.hand_mm;
        let mut spec = BandSpec::cuff(cuff.band.height_mm, None);
        if room < JUST_ROOM_MM {
            cuff.opening = self.gap(garment, input, ring, opens);
            if let Some(gap) = &mut cuff.opening {
                let from_start = gap.side.from_start;
                let count = garment.pieces[gap.side.piece as usize].outline.edges.len();
                let corner = BandCorner {
                    piece: gap.side.piece,
                    corner: (gap.side.edge + u32::from(!from_start)) % small(count).max(1),
                    place: Place::default(),
                };
                let pieces = garment.table.seams[gap.seam as usize].sides;
                gap.front = self.front_of_opening(garment, input, ring, &corner, pieces);
                spec = BandSpec {
                    overlap_left: self.left_goes_under(garment, input, ring, &corner),
                    ..BandSpec::cuff(cuff.band.height_mm, Some(corner))
                };
            } else if room < NO_ROOM_MM {
                return Err(CuffProblem::NoSeam);
            }
        }
        cuff.band.others = self.openings_on(ring).next().is_some();
        let of = BandInput {
            table: garment.table,
            pieces: garment.pieces,
            sides: garment.sides,
            unopened: garment.unopened,
            rings: &self.rings,
            ring,
        };
        let cut = waistband(&of, &spec, &mut cuff.band.piece);
        cut.map_err(|err| {
            cuff.opening = None;
            match err {
                BandError::NotClosed
                | BandError::NoRing
                | BandError::Unfinished
                | BandError::NotAround => CuffProblem::NotSleeve,
                BandError::Length | BandError::Spec => CuffProblem::Length,
            }
        })
    }

    /// The seam of the sleeve left open above a cuff on `ring`: the one furthest back that has room
    /// and nothing in it, at the first of which the hand passes; `None` without any.
    fn gap(
        &self,
        garment: &BandsInput<'_>,
        input: &CuffsInput<'_>,
        ring: usize,
        opens: &mut impl FnMut(&CuffSeam, &Rings) -> Option<(f64, Verdict)>,
    ) -> Option<CuffGap> {
        let table = garment.table;
        // How far forward the seam `k` comes to the cuff, and its side 0 from there.
        let comes = |k: usize| {
            let seam = table.seams.get(k)?;
            let side = seam.sides[0];
            let zips = garment.closures.edges.iter().chain(&garment.slits.edges);
            let mut zips = zips.filter(|e| e.open_mm.is_some());
            let taken = zips.any(|e| e.seam as usize == k);
            if seam.kind != SeamKind::Join || seam.gather().is_some() || taken {
                return None;
            }
            let from_start = self.reaches(garment, side.piece, side.edge, ring)?;
            let [first, last] = ends_of(garment.bodies.get(side.piece as usize)?.mesh, side.edge)?;
            let end = if from_start { first } else { last };
            let at = neutral(garment, input.asset, side.piece, end)?;
            let outline = garment.pieces.get(side.piece as usize)?.outline;
            let own = CuffSeam {
                ring_mm: self.rings.rings[ring].sewn_mm,
                piece: side.piece,
                edge: side.edge,
                edge_mm: outline.edges.get(side.edge as usize)?.len_mm,
                from_start,
            };
            Some((at.z, own))
        };
        // From the furthest back on, without a list: a sleeve has a few seams.
        let mut last: Option<(f64, usize)> = None;
        let mut kept: Option<(usize, CuffSeam, f64, Verdict)> = None;
        loop {
            let after = |key: (f64, usize)| {
                last.is_none_or(|l| key.0.total_cmp(&l.0).then(key.1.cmp(&l.1)).is_gt())
            };
            let seams = 0..table.seams.len();
            let next = seams
                .filter_map(|k| comes(k).map(|(z, own)| (z, k, own)))
                .filter(|&(z, k, _)| after((z, k)))
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let Some((z, k, own)) = next else {
                break;
            };
            last = Some((z, k));
            let Some((mm, found)) = opens(&own, &self.rings) else {
                continue;
            };
            if found != Verdict::No {
                kept = Some((k, own, mm, found));
                break;
            }
            // Too narrow above every opening: the sleeve is, not the cuff, and the check says so.
            kept.get_or_insert((k, own, mm, found));
        }
        let (k, own, mm, _) = kept?;
        let share = mm / own.edge_mm;
        let marks = table.seams[k].sides.map(|side| {
            let from_start = self.reaches(garment, side.piece, side.edge, ring)?;
            let outline = garment.pieces.get(side.piece as usize)?.outline;
            let len = outline.edges.get(side.edge as usize)?.len_mm;
            let at = if from_start { share } else { 1.0 - share };
            let (at, along) = along_edge(outline, side.edge, at * len)?;
            Some(OpeningMark {
                piece: side.piece,
                at,
                along,
            })
        });
        Some(CuffGap {
            seam: small(k),
            mm,
            side: own,
            marks,
            front: None,
        })
    }

    /// Whether edge `edge` of `piece`, as traced, has an end on `ring`: its start (`true`) or its end.
    fn reaches(&self, input: &BandsInput<'_>, piece: u32, edge: u32, ring: usize) -> Option<bool> {
        let count = input.pieces.get(piece as usize)?.outline.edges.len();
        let on = |corner: usize| {
            let corner = corner % count.max(1);
            self.rings.through(piece as usize, corner, Place::default()) == Some(ring)
        };
        if on(edge as usize) {
            Some(true)
        } else {
            on(edge as usize + 1).then_some(false)
        }
    }

    /// Whether the left end of a cuff that opens at `corner` of `ring` is that on the back edge of the
    /// opening (`docs/plans/M10-colletto.md`, step 9), on the neutral body.
    fn left_goes_under(
        &self,
        garment: &BandsInput<'_>,
        input: &CuffsInput<'_>,
        ring: usize,
        corner: &BandCorner,
    ) -> bool {
        let edges = self.rings.edges_of(ring);
        // The points of the ring, as it runs.
        let points = || {
            edges.iter().flat_map(|e| {
                let body = garment.bodies.get(e.piece as usize);
                let arc = body.and_then(|b| b.mesh.rim_arcs.get(e.edge as usize));
                let rim = arc.map_or(0..0, |a| a.rim.clone());
                let (from, to) = (rim.start, rim.end);
                rim.filter_map(move |k| {
                    let k = if e.reversed { from + to - k } else { k } as usize;
                    let rim = &garment.bodies.get(e.piece as usize)?.mesh.rim;
                    let p = neutral(garment, input.asset, e.piece, *rim.get(k % rim.len())?)?;
                    let x = if e.place.across() { -p.x } else { p.x };
                    Some(DVec3::new(x, p.y, p.z))
                })
            })
        };
        let start = || {
            let mesh = garment.bodies.get(corner.piece as usize)?.mesh;
            let v = ends_of(mesh, corner.corner)?[0];
            neutral(garment, input.asset, corner.piece, v)
        };
        let (Some(start), Some(mut last)) = (start(), points().last()) else {
            return false;
        };
        let (mut sum, mut count) = (DVec3::ZERO, 0.0);
        points().for_each(|p| (sum, count) = (sum + p, count + 1.0));
        let middle = sum / count;
        // Twice the area the ring goes round, as a vector: it turns about that, by the right hand.
        let mut area = DVec3::ZERO;
        for p in points() {
            area += (last - middle).cross(p - middle);
            last = p;
        }
        // From left to right as the band runs (`mou_pattern::band`): against the outline, but for a
        // mirrored piece.
        let to_right = edges
            .first()
            .is_some_and(|e| e.reversed != e.place.across());
        let on = area.cross(start - middle) * if to_right { 1.0 } else { -1.0 };
        // The way the left end goes from the opening: backwards, or else towards the body.
        on.normalize_or_zero().dot(backwards(start)) > 0.0
    }

    /// Of the two `sides` of the seam that opens at `corner` of `ring`, the piece before the opening: its
    /// edge is the front one, the other goes under ([`Self::left_goes_under`]). `None` with one piece.
    fn front_of_opening(
        &self,
        garment: &BandsInput<'_>,
        input: &CuffsInput<'_>,
        ring: usize,
        corner: &BandCorner,
        sides: [SeamSide; 2],
    ) -> Option<u32> {
        let [a, b] = sides.map(|side| side.piece);
        if a == b {
            return None;
        }
        let at = |piece: u32, v: u32| neutral(garment, input.asset, piece, v);
        let mesh = garment.bodies.get(corner.piece as usize)?.mesh;
        let start = at(corner.piece, ends_of(mesh, corner.corner)?[0])?;
        let back = backwards(start);
        // How far behind the opening the end of the piece is, on the average.
        let behind = |piece: u32| {
            let own = self.rings.edges_of(ring).iter();
            let points = own.filter(|e| e.piece == piece).flat_map(|e| {
                let body = garment.bodies.get(piece as usize);
                let arc = body.and_then(|b| b.mesh.rim_arcs.get(e.edge as usize));
                let rim = arc.map_or(0..0, |a| a.rim.clone());
                let all = body.map_or(&[][..], |b| &b.mesh.rim);
                rim.filter_map(move |k| at(piece, *all.get(k as usize % all.len())?))
            });
            let (sum, count) = points.fold((0.0, 0.0), |(sum, count), p| {
                (sum + (p - start).dot(back), count + 1.0)
            });
            (count > 0.0).then(|| sum / count)
        };
        Some(if behind(a)? < behind(b)? { a } else { b })
    }

    /// The openings of the garment.
    fn find_openings(&mut self, input: &BandsInput<'_>) {
        self.openings.clear();
        let openings = &mut self.openings;
        let edge_of = |piece: u32, edge: u32| {
            let outline = input.pieces.get(piece as usize)?.outline;
            outline.edges.get(edge as usize)
        };
        let mut push = |start: BandStart, seam: Option<u32>, piece: u32, edge: u32, last: bool| {
            let outline = input.pieces.get(piece as usize).map(|p| p.outline);
            let count = outline.map_or(0, |o| small(o.edges.len()));
            if edge < count {
                openings.push(BandOpening {
                    start,
                    seam,
                    corner: BandCorner {
                        piece,
                        corner: (edge + u32::from(last)) % count,
                        // A seam the garment has twice opens on the traced side only.
                        place: Place::default(),
                    },
                });
            }
        };
        for centre in [CentreSide::Back, CentreSide::Front] {
            let (start, edges) = open_centre(input, centre);
            for (p, e) in edges {
                push(start, None, p, e, false);
                push(start, None, p, e, true);
            }
        }
        for e in &input.closures.edges {
            let Some(zip) = input.closures.closures.get(e.closure as usize) else {
                continue;
            };
            let group = |c: &&SeamClosure| c.problem.is_none() && c.group == zip.group;
            let all = input.closures.closures.iter().filter(group);
            let start = BandStart {
                len_mm: all.map(SeamClosure::open_mm).sum(),
                kind: StartKind::Zip,
                curve: zip.curve,
            };
            for (at, _) in zip.span.iter().zip(zip.reaches).filter(|(_, open)| *open) {
                for (last, mm) in [false, true].into_iter().zip(e.chain_mm) {
                    if (mm - at).abs() < SAME_MM {
                        push(start, Some(e.seam), e.piece, e.edge, last);
                    }
                }
            }
        }
        let of_found = |o: &Opening| {
            let seams = input.table.seams.iter().filter(|s| {
                let run = input.table.runs.get(s.run as usize);
                run.is_some_and(|r| r.seams.start == o.run)
            });
            let len = |s: &Seam| Some(edge_of(s.sides[0].piece, s.sides[0].edge)?.len_mm);
            o.open_mm.min(seams.filter_map(len).sum())
        };
        let len_mm = input.found.iter().map(of_found).sum();
        for o in input.found {
            let start = BandStart {
                len_mm,
                kind: StartKind::Found,
                curve: if o.back {
                    CurveId::CENTRE_BACK
                } else {
                    CurveId::CENTRE_FRONT
                },
            };
            let of_run = |s: &Seam| {
                let run = input.table.runs.get(s.run as usize);
                run.is_some_and(|r| r.seams.start == o.run)
            };
            // Both ends of a seam that is open whole; else the top of the run.
            let ends = (0..).zip(&input.table.seams).filter(|(_, s)| of_run(s));
            let ends = ends.flat_map(|(k, s)| {
                let (piece, edge) = (s.sides[0].piece, s.sides[0].edge);
                let body = input.bodies.get(piece as usize);
                let ends = body.and_then(|b| Some(ends_of(b.mesh, edge)?.map(|v| (b, v))));
                let height = |(b, v): (&BandBody<'_>, u32)| b.pos.get(v as usize).map(|p| p.y);
                let ends = ends.into_iter().flatten().zip([false, true]);
                ends.filter_map(move |(end, last)| Some((height(end)?, k, piece, edge, last)))
            });
            if o.whole {
                ends.for_each(|(_, k, piece, edge, last)| push(start, Some(k), piece, edge, last));
            } else if let Some((_, k, piece, edge, last)) = ends.max_by(|a, b| a.0.total_cmp(&b.0))
            {
                push(start, Some(k), piece, edge, last);
            }
        }
    }
}

/// How far a band that starts at `opening` goes past the garment at each end, mm: the lap of the
/// buttoned centre that ends there (M8), 0 if there is none.
fn lap_at(input: &BandsInput<'_>, opening: &BandOpening) -> f64 {
    lap_beside(input, opening).map_or(0.0, |l| l.lap_mm)
}

/// The widest lap of the buttoned centres that end at `opening`.
pub(super) fn lap_beside<'a>(input: &BandsInput<'a>, opening: &BandOpening) -> Option<&'a HeldLap> {
    let at = opening.corner;
    let outline = input.pieces.get(at.piece as usize).map(|p| p.outline);
    let count = outline.map_or(0, |o| small(o.edges.len()));
    if opening.seam.is_some() || at.corner >= count {
        return None;
    }
    // The centre ends at the corner or starts there.
    let beside = [at.corner, (at.corner + count - 1) % count];
    let own = input.laps.iter().filter(|l| l.piece == at.piece);
    own.filter(|l| beside.contains(&l.edge))
        .max_by(|a, b| a.lap_mm.total_cmp(&b.lap_mm))
}

/// The centre `side` as an opening, as long as its edges left open, and these: piece and edge.
fn open_centre<'a>(
    input: &BandsInput<'a>,
    side: CentreSide,
) -> (BandStart, impl Iterator<Item = (u32, u32)> + 'a) {
    let (pieces, sides) = (input.pieces, input.sides);
    let open = (Some(CentreKind::Open), Some(side));
    let edges = move || {
        (0..)
            .zip(pieces.iter().zip(sides))
            .flat_map(move |(p, (piece, sides))| {
                let of = (0..).zip(piece.centre.iter().zip(*sides));
                of.filter(move |(_, (kind, side))| (**kind, **side) == open)
                    .map(move |(e, _)| (p, e))
            })
    };
    let len = |(p, e): (u32, u32)| {
        let outline = pieces.get(p as usize)?.outline;
        Some(outline.edges.get(e as usize)?.len_mm)
    };
    let (kind, curve) = match side {
        CentreSide::Back => (StartKind::CentreBack, CurveId::CENTRE_BACK),
        CentreSide::Front => (StartKind::CentreFront, CurveId::CENTRE_FRONT),
    };
    let start = BandStart {
        len_mm: edges().filter_map(len).sum(),
        kind,
        curve,
    };
    (start, edges())
}

/// Vertex `v` of a piece on the neutral body of `asset`, which no size, form or ease moves: what is
/// read there is the same at every size.
fn backwards(at: DVec3) -> DVec3 {
    let to_body = DVec3::new(-at.x.signum(), -1.0, 0.0).normalize();
    DVec3::NEG_Z + to_body * TO_BODY
}

pub(super) fn neutral(
    garment: &BandsInput<'_>,
    asset: &BodyAsset,
    piece: u32,
    v: u32,
) -> Option<DVec3> {
    let mesh = garment.bodies.get(piece as usize)?.mesh;
    let point = mesh.points.get(v as usize)?;
    let at = point.position_f64(&asset.topology, &asset.neutral);
    at.is_finite().then_some(at)
}

/// The bands of `set` for the PDF (M8-T16), pieces and seams by their index in the seam table;
/// the parts come after those pieces, in the order of [`BandSet::parts`].
pub(crate) fn print_bands(set: &BandSet) -> PrintBands {
    let mut out = PrintBands::NONE;
    for (b, band) in (0..).zip(set.bands()) {
        if let Some(why) = band.problem {
            out.refused.push(match why {
                BandProblem::NotClosed => BandRefusal::NotClosed,
                BandProblem::NotAround => BandRefusal::NotAround,
                BandProblem::Sewn => BandRefusal::Sewn,
                BandProblem::Taken => BandRefusal::Taken,
                BandProblem::Length => BandRefusal::Length,
                BandProblem::Slit => BandRefusal::Slit,
            });
            continue;
        }
        let opens = band.opens();
        let parts = set.parts().iter();
        let parts = parts.filter(|p| !p.cuff && !p.casing && p.band == b);
        out.bands.push(print_band(band, opens, parts));
    }
    for (c, cuff) in (0..).zip(set.cuffs()) {
        let id = cuff.band.curve.0 | CUFF_ID;
        if let Some(why) = cuff.problem {
            let why = match why {
                CuffProblem::NotSleeve => CuffRefusal::NotSleeve,
                CuffProblem::Taken => CuffRefusal::Taken,
                CuffProblem::Slit => CuffRefusal::Slit,
                CuffProblem::Flounce => CuffRefusal::Flounce,
                CuffProblem::NoSeam => CuffRefusal::NoSeam,
                CuffProblem::Length => CuffRefusal::Length,
            };
            out.refused_cuffs.push((id, why));
            continue;
        }
        let opens = cuff.opening.map(|o| BandMeets::Seam(o.seam));
        let parts = set.parts().iter().filter(|p| p.cuff && p.band == c);
        out.bands.push(Band {
            id,
            // It is the width of a wrist, not of a shape.
            better_shaped: false,
            cuff: Some(CuffNote {
                pair: cuff.pair(),
                opening: cuff.opening.map(|o| CuffOpening {
                    seam: o.seam,
                    mm: o.mm,
                    marks: o.marks.into_iter().flatten().collect(),
                    front: o.front,
                }),
            }),
            ..print_band(&cuff.band, opens, parts)
        });
    }
    for (e, elastic) in (0..).zip(set.elastics()) {
        if let Some(why) = elastic.problem {
            out.refused_elastics.push(match why {
                ElasticProblem::NotHere => ElasticRefusal::NotHere,
                ElasticProblem::Taken => ElasticRefusal::Taken,
                ElasticProblem::Opening => ElasticRefusal::Opening,
                ElasticProblem::NoRoom => ElasticRefusal::NoRoom,
                ElasticProblem::Length => ElasticRefusal::Length,
            });
            continue;
        }
        let casing = elastic.casing();
        out.elastics.push(ElasticNote {
            id: casing.map_or(elastic.band.curve.0, |c| c.curve.0 | CASING_ID),
            place: match elastic.at {
                ElasticAt::Waist => ElasticPlace::Waist,
                ElasticAt::Sleeve => ElasticPlace::Sleeve,
                ElasticAt::Leg => ElasticPlace::Leg,
            },
            width_mm: elastic.width_mm,
            cut_mm: elastic.cut_mm(),
            stretch_mm: elastic.need_mm,
            pair: elastic.pair(),
            edges: elastic.band.sewn_edges().collect(),
        });
        let Some(casing) = casing else {
            continue;
        };
        let parts = set.parts().iter().filter(|p| p.casing && p.band == e);
        out.bands.push(Band {
            id: casing.curve.0 | CASING_ID,
            ..print_band(casing, None, parts)
        });
    }
    out
}

/// What a notch of a band meets, for the PDF.
pub(super) const fn meets(mark: BandMark) -> BandMeets {
    match mark {
        BandMark::Opening => BandMeets::Opening,
        BandMark::Centre(CentreSide::Front) => BandMeets::CentreFront,
        BandMark::Centre(CentreSide::Back) => BandMeets::CentreBack,
        BandMark::Seam(seam) => BandMeets::Seam(seam),
        BandMark::Joint => BandMeets::Joint,
    }
}

/// A band, cut in `parts`, that starts at the opening `opens`.
fn print_band<'a>(
    band: &GarmentBand,
    opens: Option<BandMeets>,
    parts: impl Iterator<Item = &'a BandCut> + Clone,
) -> Band {
    // A buttoned centre is not the end of the garment, which has its lap beyond it.
    let end = opens.filter(|_| band.piece.past_both());
    let notch = |n: &mou_pattern::band::BandNotch| BandNotch {
        at_mm: n.at_mm,
        corner: n.corner,
        meets: match n.mark {
            BandMark::Opening => end.unwrap_or(BandMeets::Opening),
            mark => meets(mark),
        },
    };
    Band {
        id: band.curve.0,
        label: band.label,
        height_mm: band.height_mm,
        ring_mm: band.piece.ring_mm,
        overlap_mm: band.piece.overlap_mm,
        lap_mm: band.piece.lap_mm,
        opens,
        others: band.others,
        margins_mm: band.margins_mm,
        better_shaped: band.piece.better_shaped(),
        across: parts.clone().all(|p| fits_across(&p.cut, FABRIC_WIDTH_MM)),
        parts: parts
            .map(|p| BandPart {
                fold: p.fold,
                notches: band
                    .piece
                    .notches_of(p.part as usize)
                    .iter()
                    .map(notch)
                    .collect(),
            })
            .collect(),
        edges: band.sewn_edges().collect(),
        cuff: None,
    }
}

/// The cut line of a rectangle, as `mou_pattern::allowance::cut_line` makes it but for its grid
/// of a thousandth: that one joins polygons, which allocates, and a band follows the finger.
/// `sewn_mm`: the margin of edge 0, on the right.
fn cut_square(piece: &PatternPiece, sewn_mm: f64, out: &mut CutLine) {
    let [low, high] = piece.bbox;
    let low = low - DVec2::splat(BAND_ALLOWANCE_MM);
    let high = high + DVec2::new(sewn_mm, BAND_ALLOWANCE_MM);
    out.points.clear();
    // Counter-clockwise on the table (y down), from the upper left corner.
    out.points.extend([
        low,
        DVec2::new(low.x, high.y),
        high,
        DVec2::new(high.x, low.y),
        low,
    ]);
    out.bbox = [low, high];
    out.grain = piece.grain;
    out.darts.clear();
    out.fold = None;
}

/// How many times the ring turns about the upright axis through the middle of the body (x = 0)
/// and of the ring.
fn turns(edges: &[RingEdge], bodies: &[BandBody<'_>]) -> i32 {
    let points = || {
        edges.iter().flat_map(|e| {
            let body = bodies.get(e.piece as usize);
            let arc = body.and_then(|b| Some((b, b.mesh.rim_arcs.get(e.edge as usize)?)));
            arc.into_iter().flat_map(move |(b, arc)| {
                let (from, to) = (arc.rim.start, arc.rim.end);
                (from..=to).filter_map(move |k| {
                    let k = if e.reversed { from + to - k } else { k } as usize;
                    let v = *b.mesh.rim.get(k % b.mesh.rim.len())?;
                    let p = b.pos.get(v as usize)?;
                    let x = if e.place.across() { -p.x } else { p.x };
                    Some(DVec2::new(x, p.z))
                })
            })
        })
    };
    let (sum, count) = points().fold((0.0, 0.0), |(z, n), p| (z + p.y, n + 1.0));
    if count == 0.0 {
        return 0;
    }
    let from_axis = |p: DVec2| p - DVec2::new(0.0, sum / count);
    let mut angle = 0.0;
    let mut before = points().last().map(from_axis);
    for p in points().map(from_axis) {
        if let Some(b) = before {
            angle += b.perp_dot(p).atan2(b.dot(p));
        }
        before = Some(p);
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "whole, and a ring turns a few times"
    )]
    let turns = (angle / TAU).round() as i32;
    turns
}

pub(super) fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use mou_pattern::allowance::{AllowanceWorkspace, Allowances, cut_line};

    use super::*;

    /// The longest, then a zip, what was found, the back, the front, then the line.
    #[test]
    fn the_longest_opening_takes_the_band() {
        let start = |len_mm: f64, kind, curve| BandStart {
            len_mm,
            kind,
            curve: CurveId(curve),
        };
        let order = [
            start(200.0, StartKind::CentreFront, 9),
            start(80.0, StartKind::Zip, 1),
            start(80.0 + 1e-9, StartKind::Zip, 4),
            start(80.0, StartKind::Found, 0),
            start(80.0, StartKind::CentreBack, 0),
            start(80.0, StartKind::CentreFront, 0),
            start(79.9, StartKind::Zip, 0),
        ];
        for (i, a) in order.iter().enumerate() {
            for (j, b) in order.iter().enumerate() {
                assert_eq!(a.before(b), i < j, "{a:?} {b:?}");
            }
        }
    }

    /// The cut line written by hand is that of any other piece.
    #[test]
    fn the_cut_line_of_a_band_is_that_of_a_piece() {
        let mut band = BandPiece::new();
        band.height_mm = 37.3;
        band.parts.push(mou_pattern::band::BandPart {
            from_mm: 0.0,
            len_mm: 751.234_567,
            notches: 0..0,
        });
        let mut piece = PatternPiece::new();
        band.outline(0, &mut piece);
        let (mut own, mut cut) = (CutLine::new(), CutLine::new());
        for sewn_mm in [BAND_ALLOWANCE_MM, 25.0, 0.0] {
            same_cut(&piece, sewn_mm, &mut own, &mut cut);
        }
    }

    fn same_cut(piece: &PatternPiece, sewn_mm: f64, own: &mut CutLine, cut: &mut CutLine) {
        cut_square(piece, sewn_mm, own);
        let mut widths = [BAND_ALLOWANCE_MM; 4];
        widths[0] = sewn_mm;
        let allowances = Allowances {
            widths: &widths,
            centre_x: f64::NAN,
            centre: &[],
        };
        let mut ws = AllowanceWorkspace::new();
        cut_line(piece, allowances, &mut ws, cut).expect("a cut line");
        assert_eq!(own.points.len(), cut.points.len());
        for (a, b) in own.points.iter().zip(&cut.points) {
            assert!(a.distance(*b) < 2e-3, "{a} {b}");
        }
        assert!(own.bbox[0].distance(cut.bbox[0]) < 2e-3);
        assert!(own.bbox[1].distance(cut.bbox[1]) < 2e-3);
        assert_eq!((own.grain, own.fold), (cut.grain, cut.fold));
        assert_eq!(own.darts, cut.darts);
    }
}
