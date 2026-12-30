//! The straight waistband of a ring of free border (M8-T15).
//!
//! A rectangle as long as the ring is round and twice as high as the band:
//! it is folded in half along its length, one long edge is sewn to the
//! garment and the other is turned in behind it. [`waistband`] cuts it for
//! one ring of [`Rings`]: its length is the **sewn** one
//! ([`Ring::sewn_mm`](crate::rings::Ring::sewn_mm)), so a gathered waist
//! gets the band it is gathered to.
//!
//! # Along the band
//!
//! `s` runs along the band, in mm, from left to right as one looks at the
//! garment from outside with the band above the line and the garment below
//! it (for a border at the bottom of a garment, a hem or the waist of a
//! bodice, with the garment upside down). From one end:
//!
//! - **Where it starts.** At the opening, if the ring passes one
//!   ([`BandSpec::opening`], else a centre left open, the back one if both
//!   are): there the band ends too, and it is [`BAND_OVERLAP_MM`] longer, to
//!   be buttoned on itself. The overlap is at the right end, beyond the
//!   garment; [`BandSpec::overlap_mm`] and [`BandSpec::overlap_left`] say
//!   otherwise (over a fly). At a buttoned centre ([`BandSpec::lap_mm`]) the band goes past
//!   the garment at **both** ends instead, by the lap of the centre, and
//!   the centre is a notch at that distance from each end. Without an opening the band is a closed ring as the waist is,
//!   and its own seam goes where it shows least: at the centre back, or, for
//!   a garment without a known centre back (drawn all round with the mirror
//!   off), at the first seam of the ring, or where the ring starts if it has
//!   none.
//! - **Notches** ([`BandNotch`]): at both centres, at the seams that are not
//!   darts, at the openings and at the ends of the parts. Each says which
//!   points of which edges of the garment go there ([`BandOrigin`]), so
//!   that whoever marks the garment marks the same point: the two are one
//!   number, not two that agree.
//! - **Parts.** A band longer than [`BandSpec::max_mm`] with its margins is
//!   cut in more than one part, joined by seams ([`BandPiece::parts`]). The
//!   first cut is at the centre back. If the band starts there, or is still
//!   too long, the part is cut at the seam of the garment nearest to its
//!   middle, so that two seams meet; without a seam, at the centre front;
//!   without that, in the middle. No part is shorter than [`PART_MIN_MM`].
//!
//! # What gets a band
//!
//! A **closed** ring that goes **round the body**. The rings know nothing of
//! the body, but with the mirror on they say it all the same: the plane of
//! the middle cuts the body in a front and a back line, and a ring goes
//! round the body exactly when it crosses each an odd number of times. An
//! armhole or the hem of a leg crosses neither, a keyhole in the front
//! crosses the front twice. Half a garment (mirror off) has a closed ring
//! that runs down its middle and never changes side: it is refused. For a
//! garment drawn all round with the mirror off the caller has to say it
//! ([`BandSpec::around`]).
//!
//! # A waist too curved for it
//!
//! A straight band has two edges of the same length. The garment, went it on
//! above the line, would not: on the pattern, closed along its seams, the
//! curve parallel to the line at distance `d` above it is longer than the
//! line by `K d`, `K` being the total turning of the line (Steiner's formula
//! for the length of parallel curves in the plane). `K` is what the edges
//! turn, plus at every seam crossed `π` less the angles of the corners that
//! meet there: zero for a tube, negative where the garment narrows upwards.
//!
//! It is read on the outlines as they were before they were opened
//! ([`BandInput::unopened`]): a waist opened to flare the hem is as curved
//! on paper as the fan is wide, and gathers curve it too, but it is sewn to
//! the same line of the body. When a straight band is not advised any more
//! is said by [`BandPiece::better_shaped`].
//!
//! The pattern knows how the garment goes below the line, not how the body
//! goes above it. At the natural waist the body stops narrowing and a
//! straight band is right although `K` is not zero; some centimetres lower
//! it is not, with nearly the same `K`. The two are not told apart here.
//!
//! # Cost
//!
//! Linear in the edges of the ring, but for [`Rings::step_to`] (linear in
//! them too). Nothing is allocated once [`BandPiece`] has grown to the size
//! of the ring; the same input gives the same bytes.

use std::f64::consts::PI;
use std::ops::Range;

use glam::DVec2;

use crate::outline::{CentreKind, Contact, PatternEdge, PatternPiece};
use crate::piece::{NO_ARC, RimKind};
use crate::rings::{Place, RingEdge, RingPiece, Rings};
use crate::seams::{SeamKind, SeamTable};
use crate::sheet::CentreSide;
use crate::turn::Turns;

/// How high a finished band may be, mm (M8 §3.3).
pub const BAND_HEIGHT_MIN_MM: f64 = 20.0;
/// See [`BAND_HEIGHT_MIN_MM`].
pub const BAND_HEIGHT_MAX_MM: f64 = 80.0;

/// What a band with an opening has beyond the garment, to be buttoned on the
/// other end, mm.
pub const BAND_OVERLAP_MM: f64 = 30.0;

/// The most [`BandSpec::overlap_mm`], mm.
pub const BAND_OVERLAP_MAX_MM: f64 = 60.0;

/// How high a finished cuff may be, mm (`docs/plans/M10-colletto.md`).
pub const CUFF_HEIGHT_MIN_MM: f64 = 30.0;
/// See [`CUFF_HEIGHT_MIN_MM`].
pub const CUFF_HEIGHT_MAX_MM: f64 = 100.0;

/// What a cuff that opens has beyond the sleeve, under the other end, mm:
/// room for a button of 12 mm.
pub const CUFF_OVERLAP_MM: f64 = 20.0;

/// The margin on the four sides of a part, mm.
pub const BAND_ALLOWANCE_MM: f64 = 10.0;

/// The longest part, margins included, that fits on a sheet of A0 along its
/// 1189 mm: less the 10 mm at each end that do not print
/// ([`Paper::printable_mm`](crate::sheet::Paper::printable_mm)) and the
/// [`EDGE_PAD_MM`](crate::sheet::EDGE_PAD_MM) the layout keeps clear there.
pub const BAND_PART_A0_MM: f64 = 1159.0;

/// No part of a divided band is shorter than this between its seams, mm.
pub const PART_MIN_MM: f64 = 50.0;

/// The least [`BandSpec::max_mm`]: a part longer than this can always be cut
/// into two that are not shorter than [`PART_MIN_MM`], the overlap apart.
pub const PART_MAX_LEAST_MM: f64 = 2.0 * (PART_MIN_MM + BAND_OVERLAP_MM + BAND_ALLOWANCE_MM);

/// No ring of a garment is longer than this, mm; it bounds the parts.
pub const BAND_LEN_MAX_MM: f64 = 20_000.0;

/// The stretch of the line [`BandCurve::sharpest`] looks at, mm: about what
/// is held flat under the needle at once.
pub const CURVE_WINDOW_MM: f64 = 100.0;

/// From this on the upper edge of the band stands off,
/// [`BandPiece::better_shaped`]: how much longer it is than the garment
/// would be there, over the length of the border. The natural waists of the
/// reference skirts, where a straight band is the usual one, are at 0.062 at
/// most at the nine sizes with a band of 40 mm; necklines at 0.47 and more
/// (`crates/mou-core/tests/band_golden.rs`). With this limit the most curved
/// of those waists passes it from a band of 65 mm. To be confirmed on cloth.
pub const STAND_OFF_MAX: f64 = 0.1;

/// From this on, radians in [`CURVE_WINDOW_MM`], the border has a point no
/// straight edge follows, [`BandPiece::better_shaped`]. The same waists are
/// at 0.61 at most, the necklines at 1.7 and more: between the two, as far
/// from one as from the other in ratio.
pub const SHARP_MAX: f64 = 1.0;

/// Corners that meet at one point of a garment, at most.
const FAN_MAX: usize = 32;

/// "No curve" in the edges of [`BandPiece::outline`].
const NO_CURVE: u32 = u32::MAX;

/// A corner of a piece of the garment, at one of the times it is in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BandCorner {
    /// Index of the piece in [`BandInput::pieces`].
    pub piece: u32,
    /// The corner where edge `corner` starts and the one before ends.
    pub corner: u32,
    pub place: Place,
}

/// The garment, as [`waistband`] reads it.
#[derive(Debug, Clone, Copy)]
pub struct BandInput<'a> {
    pub table: &'a SeamTable,
    /// The pieces [`rings`](crate::rings::rings) was given.
    pub pieces: &'a [RingPiece<'a>],
    /// Per piece and edge, which centre of the body the edge is on, for the
    /// edges that have a [`RingPiece::centre`]. Without them (empty slices)
    /// front and back are not told apart.
    pub sides: &'a [&'a [Option<CentreSide>]],
    /// Per piece, its outline before any edge was opened, with the same
    /// edges, for the curve of the border only; empty, to read it on
    /// `pieces`. A piece whose edges are not as many is read on `pieces`.
    pub unopened: &'a [&'a PatternPiece],
    /// What [`rings`](crate::rings::rings) found on them.
    pub rings: &'a Rings,
    /// The ring that gets the band: an index into [`Rings::rings`].
    pub ring: usize,
}

impl<'a> BandInput<'a> {
    /// The outline the curve of piece `piece` is read on, and whether it is
    /// the one before the openings.
    fn shape(&self, piece: usize) -> Option<(&'a PatternPiece, bool)> {
        let printed = self.pieces.get(piece)?.outline;
        let before = self
            .unopened
            .get(piece)
            .filter(|o| o.edges.len() == printed.edges.len());
        Some(before.map_or((printed, false), |o| (*o, true)))
    }
}

/// The band that is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandSpec {
    /// Height of the finished band, folded, mm: from
    /// [`BAND_HEIGHT_MIN_MM`] to [`BAND_HEIGHT_MAX_MM`]; a cuff has its own.
    pub height_mm: f64,
    /// Where an opening along a seam (a zip) reaches a border: the corner at
    /// the end of that seam, at the place that opens. Not read if the ring
    /// does not pass there: an opening that ends elsewhere does not open
    /// this border. Centres left open need not be said.
    pub opening: Option<BandCorner>,
    /// Whether the ring goes round the body, if the caller knows; `None` to
    /// have it read from the centres the ring crosses. See the
    /// [module docs](self).
    pub around: Option<bool>,
    /// The longest a part may be cut, margins included, mm: at least
    /// [`PART_MAX_LEAST_MM`].
    pub max_mm: f64,
    /// Width of the lap, mm, if the band starts at a buttoned centre
    /// ([`crate::lap::lap_mm`]): what it has beyond the centre at each end.
    /// From 0, no buttons, to [`BAND_OVERLAP_MM`]; not read if the ring has
    /// no opening.
    pub lap_mm: f64,
    /// What it has beyond the garment at one end where it opens, mm: from
    /// [`BAND_OVERLAP_MM`] to [`BAND_OVERLAP_MAX_MM`]. Not read with a
    /// [`BandSpec::lap_mm`].
    pub overlap_mm: f64,
    /// That end is the left one, not the right one.
    pub overlap_left: bool,
    /// It is a cuff ([`BandSpec::cuff`]): from [`CUFF_HEIGHT_MIN_MM`] to
    /// [`CUFF_HEIGHT_MAX_MM`] high, and it may overlap by
    /// [`CUFF_OVERLAP_MM`].
    pub cuff: bool,
}

impl BandSpec {
    /// The cuff of the bottom of a sleeve, `height_mm` high when folded: the
    /// same rectangle. `opening` is where the seam of the sleeve left open
    /// reaches the bottom, `None` if the hand passes the closed cuff.
    ///
    /// The end with [`CUFF_OVERLAP_MM`] more is the one that goes under, with
    /// the button. For a seam under the arm it is the one on the back edge of
    /// the opening: a band goes round from left to right with the garment below
    /// it, here with the sleeve upside down, so on the left arm it runs from
    /// under the arm to the back, outside, to the front, and its back end is
    /// the left one; on the right arm, the mirrored one ([`Place::across`]), the
    /// right one. For a seam elsewhere [`BandSpec::overlap_left`] is the
    /// caller's to say.
    #[must_use]
    pub fn cuff(height_mm: f64, opening: Option<BandCorner>) -> Self {
        Self {
            height_mm,
            opening,
            around: Some(true),
            overlap_mm: CUFF_OVERLAP_MM,
            overlap_left: opening.is_some_and(|o| !o.place.across()),
            cuff: true,
            ..Self::default()
        }
    }
}

impl Default for BandSpec {
    fn default() -> Self {
        Self {
            height_mm: 40.0,
            opening: None,
            around: None,
            max_mm: BAND_PART_A0_MM,
            lap_mm: 0.0,
            overlap_mm: BAND_OVERLAP_MM,
            overlap_left: false,
            cuff: false,
        }
    }
}

/// Why a border gets no straight band.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BandError {
    /// The height is not in the range, or the longest part is too short.
    #[error("the height or the longest part of the band is out of range")]
    Spec,
    /// There is no such ring.
    #[error("there is no such border")]
    NoRing,
    /// A piece has no outline yet: nothing can be said for now.
    #[error("a piece of the garment is not flattened yet")]
    Unfinished,
    /// The border is an open chain.
    #[error("the border does not close")]
    NotClosed,
    /// It closes, but not round the body: an armhole, the hem of a leg, the
    /// contour of half a garment.
    #[error("the border does not go round the body")]
    NotAround,
    /// It is not a length a band can have.
    #[error("the border is too short or too long for a band")]
    Length,
}

/// A point of the border of the garment: on edge `edge` of piece `piece`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandOrigin {
    /// Index into [`BandInput::pieces`].
    pub piece: u32,
    /// Index into [`PatternPiece::edges`].
    pub edge: u32,
    pub place: Place,
    /// Distance from the start of the edge along the **printed** edge, mm:
    /// 0 or its length at a corner of the outline.
    pub along_mm: f64,
}

/// What a notch of the band meets on the garment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BandMark {
    /// Where the garment opens.
    Opening,
    /// A centre, on the fold or sewn.
    Centre(CentreSide),
    /// A seam: an index into [`SeamTable::seams`]. Never a dart.
    Seam(u32),
    /// Nothing the garment has already: a joint of the band. The garment
    /// needs a mark there.
    Joint,
}

/// A notch on the edge of the band that is sewn to the garment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BandNotch {
    /// Distance from the left end of the seam line of its part, mm.
    pub at_mm: f64,
    pub mark: BandMark,
    /// It is an end of the seam line of the part, a corner: the garment and
    /// the band meet there, but there is no notch to draw.
    pub corner: bool,
    /// The point of the garment that goes there, on the edge to the left of
    /// it and on that to the right: two corners sewn together, or twice the
    /// same point inside an edge.
    pub origins: [BandOrigin; 2],
}

/// A part of the band, between two of its seams or ends.
#[derive(Debug, Clone, PartialEq)]
pub struct BandPart {
    /// Where it starts along the whole band, mm.
    pub from_mm: f64,
    /// Its length between the seam lines of its ends, the overlap included,
    /// mm.
    pub len_mm: f64,
    /// Its notches in [`BandPiece::notches`], from left to right: the first
    /// is its left end; the last its right end. Where the band goes on
    /// beyond the garment it is the edge of the opening instead.
    pub notches: Range<u32>,
}

/// How curved the border is on the pattern, sewn together. See "A waist too
/// curved for it" in the [module docs](self). A gathered edge is not counted
/// without its outline before the opening.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BandCurve {
    /// The total turning `K`, radians: a parallel line `d` mm above the
    /// border is longer by `K d`. Negative where the garment narrows
    /// upwards. NaN if the angles at a seam could not be read.
    pub turning: f64,
    /// The largest turning, without its sign, of a stretch of
    /// [`CURVE_WINDOW_MM`], radians: a point in the line, a V.
    pub sharpest: f64,
}

/// A point the ring passes between two edges, while [`waistband`] runs.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Pass {
    /// Where, along the band, mm.
    at_mm: f64,
    /// Turning there, radians; NaN if the corners do not lead across.
    turn: f64,
    /// The first seam crossed that is not a dart.
    seam: Option<u32>,
    centre: Option<CentreSide>,
    /// Whether the ring goes to the other side of the body.
    across: bool,
    /// Whether a centre left open is crossed, or [`BandSpec::opening`] is
    /// here.
    open: bool,
}

/// A cut between two parts: where, and at which pass.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cut {
    at_mm: f64,
    pass: Option<u32>,
}

/// A straight waistband. See the [module docs](self).
///
/// Reused from one call of [`waistband`] to the next.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BandPiece {
    /// Height of the finished band, mm: the fold line is this far from the
    /// edge sewn to the garment, the other edge twice as far.
    pub height_mm: f64,
    /// Length of the border it is sewn to, as sewn, mm.
    pub ring_mm: f64,
    /// What the band has beyond the border: [`BandSpec::overlap_mm`] with an
    /// opening, twice [`BandPiece::lap_mm`] at a buttoned centre, else 0.
    pub overlap_mm: f64,
    /// The part of [`BandPiece::overlap_mm`] that is at the left end, mm:
    /// [`BandSpec::lap_mm`] at a buttoned centre, all of it with
    /// [`BandSpec::overlap_left`], else 0.
    pub lap_mm: f64,
    /// The parts, from left to right.
    pub parts: Vec<BandPart>,
    /// The notches of the parts, one part after the other. A joint is in
    /// both parts it joins.
    pub notches: Vec<BandNotch>,
    pub curve: BandCurve,
    /// Work: the edges of the ring from left to right, from the start.
    walk: Vec<RingEdge>,
    /// Work: the point each edge of `walk` starts at.
    passes: Vec<Pass>,
    /// Work: the ends of the parts.
    cuts: Vec<Cut>,
    /// Work: turnings along the border, `(where, how much)`.
    turns: Vec<(f64, f64)>,
}

impl BandPiece {
    /// No band.
    pub fn new() -> Self {
        Self::default()
    }

    /// The same band on the pieces turned ([`crate::turn`]).
    pub fn turn(&mut self, turns: &Turns) {
        for origin in self.notches.iter_mut().flat_map(|n| &mut n.origins) {
            turns.set(origin.piece, &mut origin.edge);
        }
        for edge in &mut self.walk {
            turns.set(edge.piece, &mut edge.edge);
        }
    }

    /// Empties everything, keeping the buffers.
    pub fn clear(&mut self) {
        self.height_mm = 0.0;
        self.ring_mm = 0.0;
        self.overlap_mm = 0.0;
        self.lap_mm = 0.0;
        self.parts.clear();
        self.notches.clear();
        self.curve = BandCurve::default();
        self.walk.clear();
        self.passes.clear();
        self.cuts.clear();
        self.turns.clear();
    }

    /// Whether it goes past the garment at both ends, as at a buttoned
    /// centre.
    pub fn past_both(&self) -> bool {
        self.lap_mm > 0.0 && self.overlap_mm > self.lap_mm
    }

    /// Length of the band, the overlap included, mm.
    pub fn len_mm(&self) -> f64 {
        self.ring_mm + self.overlap_mm
    }

    /// How much longer the upper edge of the band is than the garment would
    /// be there if it went on, over the length of the border: `-K h / L`.
    /// Negative if it is shorter.
    pub fn stand_off(&self) -> f64 {
        -self.curve.turning * self.height_mm / self.ring_mm
    }

    /// Whether the border is too curved for a straight band, and one shaped
    /// as the garment (traced on the body as a piece) is to be advised:
    /// beyond [`STAND_OFF_MAX`], either way, or [`SHARP_MAX`]. An advice,
    /// not a refusal; `false` if the curve could not be read.
    pub fn better_shaped(&self) -> bool {
        self.stand_off().abs() > STAND_OFF_MAX || self.curve.sharpest > SHARP_MAX
    }

    /// The notches of part `part`; empty if there is no such part.
    pub fn notches_of(&self, part: usize) -> &[BandNotch] {
        self.parts
            .get(part)
            .and_then(|p| {
                self.notches
                    .get(p.notches.start as usize..p.notches.end as usize)
            })
            .unwrap_or(&[])
    }

    /// The point `s` mm from the left end of a part `len_mm` long and `up`
    /// mm from the edge sewn to the garment, in the frame of
    /// [`BandPiece::outline`].
    pub fn at(&self, len_mm: f64, s: f64, up: f64) -> DVec2 {
        DVec2::new(2.0 * self.height_mm - up, len_mm - s)
    }

    /// The fold line of a part `len_mm` long, from its left end to its
    /// right end, in the frame of [`BandPiece::outline`].
    pub fn fold(&self, len_mm: f64) -> [DVec2; 2] {
        [0.0, len_mm].map(|s| self.at(len_mm, s, self.height_mm))
    }

    /// Writes the seam line of part `part` into `out`, a [`PatternPiece`]
    /// like those of the garment, without its margins; empty if there is no
    /// such part.
    ///
    /// The grain of a band runs along it and that of a pattern piece is
    /// upright, so the band **stands**: turned a quarter anticlockwise, its
    /// left end is at the bottom and the edge sewn to the garment on the
    /// right. Edge 0 is that one, from the left end of the band to the
    /// right end; 1 the right end; 2 the edge turned in; 3 the left end.
    pub fn outline(&self, part: usize, out: &mut PatternPiece) {
        out.clear();
        let Some(part) = self.parts.get(part) else {
            return;
        };
        let (len, h) = (part.len_mm, self.height_mm);
        let at = |s, up| self.at(len, s, up);
        out.points.extend([
            at(0.0, 0.0),
            at(len, 0.0),
            at(len, 2.0 * h),
            at(0.0, 2.0 * h),
            at(0.0, 0.0),
        ]);
        out.rim_at.extend(0..5);
        for (i, len_mm) in (0..).zip([len, 2.0 * h, len, 2.0 * h]) {
            out.edges.push(PatternEdge {
                arc: NO_ARC,
                curve: NO_CURVE,
                kind: RimKind::Free,
                line: i..i + 2,
                len_mm,
            });
        }
        out.bbox = [DVec2::ZERO, DVec2::new(2.0 * h, len)];
        // Neither on the fold line: the name on the half that shows, the
        // grain on the half turned in.
        let inset = crate::outline::GRAIN_INSET_MM.min(0.25 * len);
        out.grain = [at(inset, 1.5 * h), at(len - inset, 1.5 * h)];
        out.label_at = at(0.5 * len, 0.5 * h);
        out.label_room_mm = (0.5 * h).min(0.5 * len);
        out.contact = Contact::None;
    }

    /// Fills `walk`, from left to right as seen from outside.
    fn load(&mut self, edges: &[RingEdge]) {
        // The outline of a piece runs anticlockwise as seen from outside:
        // with the band above the border and the piece below, from right to
        // left. A mirrored piece the other way round.
        let to_right = |e: &RingEdge| e.reversed != e.place.across();
        self.walk.extend_from_slice(edges);
        if !edges.first().is_some_and(to_right) {
            self.walk.reverse();
            for e in &mut self.walk {
                e.reversed = !e.reversed;
            }
        }
    }

    /// Fills `passes`, all but where they are.
    fn pass(&mut self, input: &BandInput<'_>, opening: Option<usize>) {
        let n = self.walk.len();
        for i in 0..n {
            let (from, to) = (self.walk[(i + n - 1) % n], self.walk[i]);
            let mut pass = cross(input, &from, &to);
            pass.across = from.place.across() != to.place.across();
            pass.open |= opening == Some(i);
            self.passes.push(pass);
        }
    }

    /// Whether the ring goes round the body, from the centres it crosses.
    fn goes_around(&self) -> bool {
        let count = |centre| {
            let at = |p: &&Pass| p.across && p.centre == centre;
            self.passes.iter().filter(at).count()
        };
        let (front, back) = (
            count(Some(CentreSide::Front)),
            count(Some(CentreSide::Back)),
        );
        let unknown = count(None);
        if unknown == 0 {
            front % 2 == 1 && back % 2 == 1
        } else {
            front + back + unknown >= 2
        }
    }

    /// The pass the band starts at.
    fn start(&self, opening: Option<usize>) -> usize {
        let find = |f: &dyn Fn(&Pass) -> bool| self.passes.iter().position(f);
        let back = Some(CentreSide::Back);
        opening
            .or_else(|| find(&|p| p.open && p.centre == back))
            .or_else(|| find(&|p| p.open))
            .or_else(|| find(&|p| p.across && p.centre == back))
            .or_else(|| find(&|p| p.seam.is_some()))
            .unwrap_or(0)
    }

    /// Fills `cuts`: the ends of the parts, none longer than `room` mm.
    fn divide(&mut self, room: f64) {
        // From the start of the border on, as the passes.
        let (from, to) = (-self.lap_mm, self.len_mm() - self.lap_mm);
        self.cuts.push(Cut {
            at_mm: from,
            pass: Some(0),
        });
        self.cuts.push(Cut {
            at_mm: to,
            pass: Some(0),
        });
        let mut i = 0;
        while i + 1 < self.cuts.len() {
            let (from, to) = (self.cuts[i].at_mm, self.cuts[i + 1].at_mm);
            if to - from <= room {
                i += 1;
                continue;
            }
            let cut = self.cut_between(from, to);
            self.cuts.insert(i + 1, cut);
        }
    }

    /// Where the part from `from` to `to` mm is cut. Not nearer than
    /// [`PART_MIN_MM`] to its ends, nor to those of the garment.
    fn cut_between(&self, from: f64, to: f64) -> Cut {
        let middle = f64::midpoint(from, to);
        let nearest = |f: &dyn Fn(&Pass) -> bool| {
            (0..)
                .zip(&self.passes)
                .filter(|(_, p)| {
                    p.at_mm >= from.max(0.0) + PART_MIN_MM
                        && p.at_mm <= to.min(self.ring_mm) - PART_MIN_MM
                        && f(p)
                })
                .min_by(|(_, a), (_, b)| {
                    let off = |p: &Pass| (p.at_mm - middle).abs();
                    off(a).total_cmp(&off(b))
                })
                .map(|(i, p)| Cut {
                    at_mm: p.at_mm,
                    pass: Some(i),
                })
        };
        nearest(&|p| p.centre == Some(CentreSide::Back))
            .or_else(|| nearest(&|p| p.centre.is_none() && p.seam.is_some()))
            .or_else(|| nearest(&|p| p.centre.is_some()))
            .unwrap_or(Cut {
                at_mm: middle,
                pass: None,
            })
    }

    /// Fills `parts` and `notches`.
    fn mark(&mut self) {
        for i in 1..self.cuts.len() {
            let (left, right) = (self.cuts[i - 1], self.cuts[i]);
            let first = small(self.notches.len());
            // Beyond the garment there is only the lap: its first point is
            // where the opening is.
            let start = left.at_mm.max(0.0);
            let origins = self.origins(left);
            self.notches.push(BandNotch {
                at_mm: start - left.at_mm,
                mark: self.mark_of(left.pass).unwrap_or(BandMark::Joint),
                corner: i > 1 || self.lap_mm == 0.0,
                origins,
            });
            for k in 0..self.passes.len() {
                let at_mm = self.passes[k].at_mm;
                let k = Some(small(k));
                // The ends by their pass: a sum need not come back to them.
                if k == left.pass || k == right.pass || k == Some(0) {
                    continue;
                }
                if at_mm < left.at_mm || at_mm > right.at_mm {
                    continue;
                }
                if let Some(mark) = self.mark_of(k) {
                    let origins = self.origins(Cut { at_mm, pass: k });
                    self.notches.push(BandNotch {
                        at_mm: at_mm - left.at_mm,
                        mark,
                        corner: false,
                        origins,
                    });
                }
            }
            // Beyond the overlap there is no garment: the last point of it
            // is where the opening is.
            let last = i + 1 == self.cuts.len();
            let end = if last { self.ring_mm } else { right.at_mm };
            let origins = self.origins(right);
            self.notches.push(BandNotch {
                at_mm: end - left.at_mm,
                mark: self.mark_of(right.pass).unwrap_or(BandMark::Joint),
                corner: !last || self.overlap_mm <= self.lap_mm,
                origins,
            });
            self.parts.push(BandPart {
                from_mm: left.at_mm + self.lap_mm,
                len_mm: right.at_mm - left.at_mm,
                notches: first..small(self.notches.len()),
            });
        }
    }

    /// What there is at pass `pass`; `None` for a dart or a plain corner.
    fn mark_of(&self, pass: Option<u32>) -> Option<BandMark> {
        let p = self.passes.get(pass? as usize)?;
        if p.open {
            Some(BandMark::Opening)
        } else if let Some(side) = p.centre {
            Some(BandMark::Centre(side))
        } else {
            p.seam.map(BandMark::Seam)
        }
    }

    /// The points of the garment at `cut`.
    fn origins(&self, cut: Cut) -> [BandOrigin; 2] {
        // `t` is how far along the edge, from left to right.
        let on = |e: &RingEdge, t: f64| BandOrigin {
            piece: e.piece,
            edge: e.edge,
            place: e.place,
            along_mm: e.printed_mm * if e.reversed { 1.0 - t } else { t },
        };
        let n = self.walk.len();
        if let Some(pass) = cut.pass {
            let i = pass as usize;
            return [on(&self.walk[(i + n - 1) % n], 1.0), on(&self.walk[i], 0.0)];
        }
        let i = self
            .passes
            .partition_point(|p| p.at_mm <= cut.at_mm)
            .saturating_sub(1);
        let e = &self.walk[i];
        let t = ((cut.at_mm - self.passes[i].at_mm) / e.sewn_mm).clamp(0.0, 1.0);
        [on(e, t); 2]
    }

    /// Measures the curve of the border.
    fn measure(&mut self, input: &BandInput<'_>) {
        let n = self.walk.len();
        // A gathered edge, on paper, is not curved as it is sewn.
        let unread = |e: &RingEdge| {
            let before = input.shape(e.piece as usize).is_some_and(|s| s.1);
            e.sewn_mm < e.printed_mm && !before
        };
        for i in 0..n {
            let e = self.walk[i];
            if unread(&e) {
                continue;
            }
            let from = self.passes[i].at_mm;
            if !unread(&self.walk[(i + n - 1) % n]) {
                self.turns.push((from, self.passes[i].turn));
            }
            let Some((outline, _)) = input.shape(e.piece as usize) else {
                continue;
            };
            let line = outline.edge_points(e.edge as usize);
            let line_mm: f64 = line.windows(2).map(|w| w[0].distance(w[1])).sum();
            let first = self.turns.len();
            let (mut along, mut before) = (0.0, DVec2::ZERO);
            for w in line.windows(2) {
                let step = w[1] - w[0];
                if step == DVec2::ZERO {
                    continue;
                }
                if before != DVec2::ZERO {
                    let t = along / line_mm;
                    let t = if e.reversed { 1.0 - t } else { t };
                    self.turns
                        .push((from + t * e.sewn_mm, outward(before, step)));
                }
                along += step.length();
                before = step;
            }
            if e.reversed {
                self.turns[first..].reverse();
            }
        }
        self.curve.turning = self.turns.iter().map(|t| t.1).sum();
        // The window from each turn on, round the ring.
        let count = self.turns.len();
        let window = CURVE_WINDOW_MM.min(0.5 * self.ring_mm);
        let (mut last, mut sum) = (0, 0.0);
        for first in 0..count {
            while last < first + count {
                let lap = if last >= count { self.ring_mm } else { 0.0 };
                if self.turns[last % count].0 + lap > self.turns[first].0 + window {
                    break;
                }
                sum += self.turns[last % count].1;
                last += 1;
            }
            self.curve.sharpest = self.curve.sharpest.max(sum.abs());
            sum -= self.turns[first].1;
        }
    }
}

/// Writes into `out` the straight band of ring `input.ring`. See the
/// [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `out` held
/// before. Does not allocate once `out` has grown to the size of the ring.
///
/// # Errors
///
/// [`BandError`]: the ring gets no straight band, and `out` is left empty.
pub fn waistband(
    input: &BandInput<'_>,
    spec: &BandSpec,
    out: &mut BandPiece,
) -> Result<(), BandError> {
    let _span = tracing::trace_span!("waistband").entered();
    out.clear();
    let done = cut_band(input, spec, out);
    if done.is_err() {
        out.clear();
    }
    done
}

fn cut_band(input: &BandInput<'_>, spec: &BandSpec, out: &mut BandPiece) -> Result<(), BandError> {
    let (heights, overlap_min) = if spec.cuff {
        (CUFF_HEIGHT_MIN_MM..=CUFF_HEIGHT_MAX_MM, CUFF_OVERLAP_MM)
    } else {
        (BAND_HEIGHT_MIN_MM..=BAND_HEIGHT_MAX_MM, BAND_OVERLAP_MM)
    };
    if !heights.contains(&spec.height_mm)
        || !(0.0..=BAND_OVERLAP_MM).contains(&spec.lap_mm)
        || !(overlap_min..=BAND_OVERLAP_MAX_MM).contains(&spec.overlap_mm)
        || spec.max_mm.is_nan()
        || spec.max_mm < PART_MAX_LEAST_MM
    {
        return Err(BandError::Spec);
    }
    let ring = input.rings.rings.get(input.ring).ok_or(BandError::NoRing)?;
    if input.rings.missing > 0 {
        return Err(BandError::Unfinished);
    }
    if !ring.closed {
        return Err(BandError::NotClosed);
    }
    let edges = input.rings.edges_of(input.ring);
    out.load(edges);
    let n = edges.len();
    // The step that comes to the opening, in the ring; the pass, in `walk`,
    // which may run the other way.
    let turned = out.walk.first() != edges.first();
    let opening = spec
        .opening
        .and_then(|o| {
            let (piece, corner) = (o.piece as usize, o.corner as usize);
            input.rings.step_to(input.ring, piece, corner, o.place)
        })
        .map(|step| if turned { n - 1 - step } else { (step + 1) % n });
    out.pass(input, opening);
    if !spec.around.unwrap_or_else(|| out.goes_around()) {
        return Err(BandError::NotAround);
    }
    let start = out.start(opening);
    out.walk.rotate_left(start);
    out.passes.rotate_left(start);
    let mut at_mm = 0.0;
    for (pass, edge) in out.passes.iter_mut().zip(&out.walk) {
        pass.at_mm = at_mm;
        at_mm += edge.sewn_mm;
    }
    if !(2.0 * PART_MIN_MM..=BAND_LEN_MAX_MM).contains(&at_mm) {
        return Err(BandError::Length);
    }
    out.height_mm = spec.height_mm;
    out.ring_mm = at_mm;
    if out.passes.first().is_some_and(|p| p.open) {
        (out.lap_mm, out.overlap_mm) = if spec.lap_mm > 0.0 {
            (spec.lap_mm, 2.0 * spec.lap_mm)
        } else if spec.overlap_left {
            (spec.overlap_mm, spec.overlap_mm)
        } else {
            (0.0, spec.overlap_mm)
        };
    }
    out.divide(spec.max_mm - 2.0 * BAND_ALLOWANCE_MM);
    out.mark();
    out.measure(input);
    Ok(())
}

/// How much the outline turns from `a` to `b`, radians: positive where a
/// line outside it, parallel to it, is longer. The outline runs with the
/// piece on its left as seen on the table; y is down.
fn outward(a: DVec2, b: DVec2) -> f64 {
    -a.perp_dot(b).atan2(a.dot(b))
}

/// The angle of a piece at corner `corner`, inside it, radians.
fn angle(piece: &PatternPiece, corner: usize) -> f64 {
    let n = piece.edges.len();
    let step = |w: &[DVec2]| Some(w[1] - w[0]).filter(|d| *d != DVec2::ZERO);
    let into = piece.edge_points((corner + n - 1) % n);
    let from = piece.edge_points(corner);
    match (
        into.windows(2).rev().find_map(step),
        from.windows(2).find_map(step),
    ) {
        (Some(a), Some(b)) => PI - outward(a, b),
        _ => f64::NAN,
    }
}

/// What is between `from`, an edge of the ring, and `to`, the next: goes
/// through the corners sewn together at the point, piece after piece. The
/// places need not be followed: a mirrored corner has the same angle, and
/// the mirrored half or copy the same edges.
fn cross(input: &BandInput<'_>, from: &RingEdge, to: &RingEdge) -> Pass {
    let mut pass = Pass {
        at_mm: 0.0,
        turn: f64::NAN,
        seam: None,
        centre: None,
        across: false,
        open: false,
    };
    let (mut p, mut came) = (from.piece as usize, from.edge as usize);
    let Some(count) = input.pieces.get(p).map(|x| x.outline.edges.len()) else {
        return pass;
    };
    let mut corner = if from.reversed {
        came
    } else {
        (came + 1) % count.max(1)
    };
    let mut angles = 0.0;
    for _ in 0..FAN_MAX {
        let Some(piece) = input.pieces.get(p) else {
            return pass;
        };
        let count = piece.outline.edges.len();
        if came >= count || corner >= count {
            return pass;
        }
        angles += input.shape(p).map_or(f64::NAN, |s| angle(s.0, corner));
        // Out by the other edge of the corner.
        let before = (corner + count - 1) % count;
        let next = if came == corner { before } else { corner };
        let centre = piece.centre.get(next).copied().flatten();
        let seam = input.table.seam_of(p, next);
        if centre.is_some() {
            let side = input.sides.get(p).and_then(|s| s.get(next));
            pass.centre = pass.centre.or(side.copied().flatten());
        }
        let found = seam.and_then(|k| Some((k, input.table.seams.get(k as usize)?)));
        if let Some((k, seam)) = found {
            if seam.kind != SeamKind::Dart {
                pass.seam = pass.seam.or(Some(k));
            }
            let [left, right] = seam.sides;
            if !right.twin {
                let here = (left.piece as usize, left.edge as usize) == (p, next);
                let there = if here { right } else { left };
                let flip = seam.kind == SeamKind::Dart || left.reversed != right.reversed;
                // At the start of `next`, or at its end.
                let at_start = next == corner;
                p = there.piece as usize;
                came = there.edge as usize;
                let Some(count) = input.pieces.get(p).map(|x| x.outline.edges.len()) else {
                    return pass;
                };
                corner = if at_start == flip {
                    (came + 1) % count.max(1)
                } else {
                    came
                };
                continue;
            }
        } else if centre.is_none() {
            // A free edge: the ring goes on along it.
            if (p, next) == (to.piece as usize, to.edge as usize) {
                pass.turn = PI - angles;
            }
            return pass;
        }
        pass.open |= centre == Some(CentreKind::Open) && seam.is_none();
        // Across the centre, the same corner mirrored.
        came = next;
    }
    pass
}

/// An index as `u32`: a garment has far fewer than four billion of anything.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
