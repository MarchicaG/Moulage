//! Opening an edge: flare and gathering (D51).
//!
//! On the table a flared hem and a gathered sleeve head are the same
//! thing: **one edge made longer while every other stays as long as it
//! was**. [`spread`] does it the way it is done with paper and scissors
//! ("slash and spread"): the piece is slit from the edge to the stretch of
//! outline across from it, every slit is a hinge at the point it arrives
//! at, the piece is opened like a fan until the edge has the length asked
//! for, and the edge is drawn again, smooth, through the parts.
//!
//! The piece stays what [`outline`](crate::outline::outline) and
//! [`drop_hem`](crate::hem::drop_hem) wrote: the same edges with the same
//! indices, a closed polyline that runs the same way round, the same
//! guarantees ([`PatternPiece::contact`]). So what comes after in the chain
//! (seams, cutting line, notches, sheets) reads the opened piece as it
//! reads any other. The opening comes **after** the hem (plan M3, 2.2).
//!
//! # Which edges
//!
//! The document asks by line: [`spread`] opens every edge of the piece
//! along `curve` ([`spread_edges`] says which), each by the same ratio.
//! Never the lip of a dart, the leg of a dart drawn as a V, or an edge
//! along a centre ([`Rigid`]). The edges along the line that follow each
//! other on the outline, with nothing between them but darts, are a
//! **run** (a hem divided by a dart, a shoulder divided by a junction) and
//! are opened together.
//!
//! Nor a side of a **seam of the piece with itself** (a sleeve closed
//! under the arm, a skirt in one piece): across it is its own other side,
//! which is sewn to it and cannot be hinged on. A line that is only that
//! on the piece is refused too ([`SpreadError::SelfSeam`], M5-T12): the
//! view offers it as a seam, so an opening of it says why it opens
//! nothing; a ratio that adds nothing to speak of is no opening, as on
//! any line. A line with no edge on the piece at all, or only lips, legs
//! and centres, has no edge to open ([`SpreadError::Edge`]). A line that
//! is that for a stretch and an edge that opens for another (a side line
//! that leaves the piece below where it is sewn) is opened **nowhere**
//! ([`SpreadError::SelfSeam`]): the line is taken by all the edges the
//! piece has along it or by none, and a refusal says so, where an opening
//! of half the line would say nothing (M4 review G1). Darts and centres
//! are not edges of the line in this sense: what is asked of a line is
//! never asked of them.
//!
//! # The rule
//!
//! For each run:
//!
//! - The line that leaves each end of the run is a **side**: all the edges
//!   of that line that follow each other from that end, darts included.
//!   The sides do not bend (the two pieces sewn along a side seam stay the
//!   same shape). What is left of the outline between the two sides is the
//!   stretch **across**. A run whose sides meet has none
//!   ([`SpreadError::NoPivot`]).
//! - Each edge of the run is slit every [`SLIT_STEP_MM`] at most: `n`
//!   slits at `(j − ½)/n` of its length. A slit is a straight segment to
//!   its **hinge** on the stretch across, darts and what cannot bend left
//!   out.
//! - **The hinge of a slit is the foot of the normal of the edge**: where
//!   the perpendicular to the edge at the slit arrives at the stretch
//!   across. The edge is read as the curve its points stand for, whose
//!   tangent turns evenly from a point to the next (`tangent_at`): a hem
//!   of five points is an arc, not five chords. What is beyond a slit
//!   turns about its hinge, so a point of the edge moves square to the
//!   line from the hinge: with the hinge on the normal it moves along the
//!   edge, and a hem that was level with the waist stays level (M3-T30e;
//!   with the slits to the same fraction of the waist as of the hem, a
//!   side out of square lifted the hem by 4 to 7 mm). A normal that passes
//!   beside the stretch arrives at the end it passes.
//! - **The hinges are kept in the order of the slits**, never on a side:
//!   normals that cross before they arrive share one hinge, the nearest
//!   in the sum of squares (`in_order`). The slits whose hinge is so
//!   brought to an end of the stretch are a **fan** about that corner of
//!   the piece: the part of a hem that reaches beyond the waist, beside a
//!   side that leans away. Anywhere else the hinges are no closer to each
//!   other than if the slits shared the stretch evenly, so that it does
//!   not bend all in one place: where the normals say nothing (a sleeve
//!   head, whose normals all cross) the slits go to the same fraction of
//!   the stretch across as of the run, as they did until M3-T30e.
//! - The hinge of a fan is half of what each slit has of the stretch from
//!   its end, or, where the side is in the way of the slits that come from
//!   furthest (a side seam that curves in under the waist), the place
//!   nearest to that where all of them can be made (`fan_out`).
//! - A slit is made only if it lies inside the piece and touches the
//!   outline at its two ends alone (exact, [`mou_math::orient2d`]): one
//!   that would run into a dart is not made, and the others share its
//!   opening. Which slits are made, and where they hinge, depends on the
//!   piece alone, never on the ratio: dragging the ratio opens the same
//!   slits further. An edge left with fewer than [`SLITS_MIN_SHARE`] of
//!   its slits cannot be opened ([`SpreadError::NoPivot`]): it would open
//!   all in one place. **For a fan it can**, as long as each of the few
//!   opens by [`FEW_TURN_TAN`] at most, which nobody sees: a front whose
//!   bust dart lies across it can be slit from the middle third of its hem
//!   alone, and a few degrees go there. Beyond that the fan is refused as
//!   one too wide ([`SpreadError::Turn`]). The hem that has no slit is then
//!   carried as it is, with the points it had, and the slits add what the
//!   whole edge gains.
//! - The far end of a slit is a hinge: a point added to the outline, once
//!   for all the slits that share it, about which what is beyond the slit
//!   turns. Nothing else moves, so **every other edge keeps its length**:
//!   a hinge only turns the two halves of the segment it is on.
//! - No hinge is ever on the lip or the leg of a dart, on a seam of the
//!   piece with itself, on a centre, or on the prolongation of a
//!   lengthened hem.
//!
//! # The waist of a leg
//!
//! From the waist of trousers the stretch across is the hem, and slits down to it widen the whole leg.
//! Trousers that are pulled on are cut otherwise: wider from the waist to the crotch and the same below.
//! With [`Rigid::rise`] the slits are made so. They hinge on the two lines that leave the ends of the run,
//! from the height of the crotch up to [`RISE_BEND_SHARE`] of the way to the run: the half of the run next
//! to a line opens about it, the first slit highest, and a dart that parts the run near its middle parts
//! the two halves too. So those lines bend there, a little at each hinge, and keep their lengths, as the
//! others do: a line sewn to another piece, or a centre with a seam; not a fold. A hinge the slit cannot
//! be made to, on the hollow of the crotch, goes up its line until it can. The part with the leg stays
//! still: below the lowest hinge nothing moves, to the bit. Where the two halves meet with no dart
//! between them the edge comes out with a corner (17 degrees on the front of a pair of trousers opened by
//! 1.4), and is drawn round over [`RISE_ROUND_MM`] on either side: that takes less than a millimetre off
//! its length, which is measured after.
//!
//! # The edge afterwards
//!
//! The parts between the slits are stiff, and the edge they carry would
//! come out a saw: between the two lips of a slit the outline would run
//! square to the slit, not along the edge (teeth of 5 to 14 degrees on a
//! hem, of 35 to 65 on a sleeve head, whose slits are far from square to
//! it). Who slashes and spreads paper draws the edge again through the
//! pieces: so here. **The opened edge is redrawn through one point of each
//! part**: its two ends, which do not move on their parts, and between two
//! slits that follow each other the point of the edge half way between
//! them. Those are the points of the smooth curve the saw stands on: what
//! the saw comes to as the slits get closer.
//!
//! Each slit opens by the angle that takes the two points on either side
//! of it as far from each other as the edge between them was long, times
//! the ratio (`open_slits`, a quadratic equation in the tangent of half
//! the angle). So the edge as it is printed measures `ratio × length` as a
//! polyline, to the rounding, and is gathered evenly along its length,
//! also where the slits are not square to it. A corner the edge had is
//! still there, milder by the ratio. Along a prolongation of the edge (a
//! side that is opened below a lengthened hem) nothing is slit, and the
//! rest of the edge gains what the whole must.
//!
//! What this gives up: between its ends the opened edge is no longer the
//! points it had, carried by the parts. It passes across what each part
//! had of the edge, no deeper than half the distance between two slits
//! that follow each other; and the smallest opening already redraws it,
//! through fewer points than it had (hundredths of a millimetre, and of a
//! degree of fan, on an edge with corners).
//!
//! A rectangle `W × H` opened along its lower side is a sector of a ring:
//! the hinges lie on a circle of radius `H / (ratio − 1)` to a few
//! hundredths of a millimetre, the points of the hem on one `H` beyond the
//! middles of the chords of the first, the sides are radii, the angle
//! between them is [`Spread::turn_deg`].
//!
//! # What stays still
//!
//! The parts between the slits turn about each other; one of them does
//! not move at all, bit for bit: the one that carries the fold, or else a
//! centre (the grain of such a piece is its centre, D50), or else the
//! middle one (a sleeve opens evenly about its middle). The others are
//! turned by rotations composed from that one outwards, with sums and
//! products and square roots alone: no trigonometry, so the same bits on
//! every target (review M3-b-1). A fold stays the straight line it was.
//!
//! The label goes with the part it is on, and the grain line is the
//! upright chord beside it, as the outline draws it. A label with less
//! room than the redrawn edge passes across its part is left outside, and
//! then has no room ([`PatternPiece::label_room_mm`]).
//! [`PatternPiece::bbox`] is the box of the new outline: its first corner
//! is no longer the origin.
//!
//! # What the outline says afterwards
//!
//! - The points of an opened edge between its two ends are those it is
//!   redrawn through, not those it had; every other edge has the points
//!   it had, and one more for each hinge.
//! - [`PatternPiece::rim_at`]: a point that was there keeps its rim
//!   vertex; a point added on a segment gets one between those of its two
//!   ends. The first two points and the last two of an edge share a rim
//!   vertex only where a hem was continued, as before:
//!   [`prolonged_mm`](crate::hem::prolonged_mm) reads what it read (but
//!   for an edge of a single rim step, which cannot tell).
//! - [`PatternPiece::welds`]: the same pairs, at their new indices; a dart
//!   is always whole in one part, so its welded points stay equal.
//! - `len_mm` of an opened edge is measured again on its points; that of
//!   every other edge is not touched.
//!
//! # The fan
//!
//! A flared hem is asked for by its **fan** (D59): the angle between the
//! two sides of the run once it is opened, degrees ([`Spread::fan_deg`]).
//! A side is read by its chord, from its end on the stretch across to its
//! end on the run; the fan is how far the chord of the side after the run
//! is turned from that of the side before it, in the sense an opening
//! turns it. On a piece on the fold whose hem starts at the centre, one of
//! the two sides is the centre: the fan is counted from the centre to the
//! side, and 90 is "a quarter of a circle" for half a front. A piece with
//! no centre is counted from side to side: the whole of its sector.
//!
//! The fan of a piece that is not opened is its **base** ([`base_fan`]): 0
//! for a rectangle, more for a panel that widens towards the hem, less
//! than 0 for one that narrows. The sides do not bend and an opening turns
//! one from the other by [`Spread::turn_deg`]: the fan of the opened piece
//! is base + turn, and it is counted so, with no wrapping, past the half
//! turn too. Over several runs of one line the fans add up, as the turns
//! do; the base is that of the piece before any of them is opened.
//!
//! [`spread_to_fan`] finds the ratio that gives a fan. The turn grows with
//! the ratio, a little faster than in proportion (the edge is a polygon in
//! its arc):
//! the false position, Illinois variant, falling back on bisection, gets
//! within [`FAN_TOL_DEG`] in three to five measures. On a line with one
//! run, which is nearly every line, a measure is a sum over the slits,
//! found once: nothing is opened until the ratio is known.
//!
//! The ratio a fan needs is not one of the document, and [`SPREAD_MAX`]
//! has no say in it: for a given fan it grows with the length of the piece
//! (the hem of a circle skirt is as many times its hem line as the skirt
//! is long). What stops a fan is the piece: a slit too short for its
//! opening ([`SpreadError::Turn`]), an outline that would cross itself
//! ([`SpreadError::Crossing`]), and, against numbers that mean nothing,
//! [`FAN_RATIO_MAX`] ([`SpreadError::Ratio`]). When it is the slits or the
//! ratio, [`SpreadWorkspace::fan_most`] says the widest fan they allow.
//! [`spread_at`] opens by a ratio found so.
//!
//! # Outcomes
//!
//! [`spread`] never panics, and either opens the piece or leaves it as it
//! was, bit for bit. A ratio of 1 (or one that adds less than
//! [`SPREAD_MIN_MM`]) is `Ok` with nothing done ([`Spread::is_none`]). The
//! result is checked exactly with the rules of the outline
//! ([`contact_of`]), and a piece on the fold must still be on one side of
//! it: an outline that would touch or cross itself is
//! [`SpreadError::Crossing`], never a wrong outline. A slit that would
//! have to open by more than a quarter turn, or is too short for the two
//! points on either side of it to get as far apart as they must, is
//! [`SpreadError::Turn`].
//!
//! # Cost
//!
//! Slits × points of the outline for the slits (a box test for nearly
//! every pair) and slits × segments of the stretch across for the
//! normals, `n log n` for the check. Nothing is allocated once the
//! workspace and the piece have grown to the size of the opened outline.

use std::ops::Range;

use glam::DVec2;
use mou_math::orient2d;

use crate::hem::{HemWorkspace, contact_of, copy_piece};
use crate::outline::{CentreKind, Contact, PatternPiece, fold_line};
use crate::piece::RimKind;

/// The largest ratio an edge can be opened by: what the document allows
/// (`mou_core::MAX_SPREAD`, M3-T23).
pub const SPREAD_MAX: f64 = 6.0;

/// The slits of an edge are this far from each other at most, mm, along
/// the edge as it was.
pub const SLIT_STEP_MM: f64 = 5.0;

/// An opening that adds less than this in all, mm, is none: the piece is
/// not touched.
pub const SPREAD_MIN_MM: f64 = 0.01;

/// An end of a slit closer than this, mm, to a point of the outline is
/// that point: no segment of the outline is made shorter than this.
pub const SLIT_SNAP_MM: f64 = 0.001;

/// A slit shorter than this, mm, is not made: the edge and the stretch
/// across touch there.
pub const SLIT_MIN_MM: f64 = 1.0;

/// An edge is opened only if at least this share of its slits can be
/// made: with fewer the opening would be all in one place, and an edge
/// that is gathered would not be gathered evenly.
pub const SLITS_MIN_SHARE: f64 = 0.5;

/// How far up from the crotch to the lowest end of the run the lines beside it bend
/// ([`Rigid::rise`]).
pub const RISE_BEND_SHARE: f64 = 0.4;

/// How far on either side of the place where the two halves of a waist meet it is drawn round, mm.
pub const RISE_ROUND_MM: f64 = 40.0;
/// With fewer slits than [`SLITS_MIN_SHARE`], tangent of half the widest
/// angle each opens by for a fan: a degree and a seventh. The hem turns by
/// that much every [`SLIT_STEP_MM`] or so, which is a curve and no corner.
pub const FEW_TURN_TAN: f64 = 0.01;

/// The hinges of a run are at least this far from each other, mm, well
/// above [`SLIT_SNAP_MM`]: a stretch across too short for that is none.
pub const HINGE_ROOM_MM: f64 = 0.01;

/// Where a slit to the corner of a fan cannot be made, the place nearest
/// to the corner where it can is looked for by halves this many times: to
/// a sixty-fourth of what the slits have of the stretch each.
const SIGHT_STEPS: u32 = 6;

/// Sine of half the widest angle one slit opens by: a quarter turn, the
/// tangent of half of which is 1. A slit too short for its opening would
/// need more ([`SpreadError::Turn`]).
pub const SLIT_TURN_MAX_SIN: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// An edge is slit this many times at most; a longer one has its slits
/// further apart than [`SLIT_STEP_MM`].
pub const SLITS_MAX: u32 = 2048;

/// [`spread_to_fan`] stops when the fan is this close, degrees, to the one
/// asked for (D59).
pub const FAN_TOL_DEG: f64 = 0.01;

/// [`spread_to_fan`] measures the fan at this many ratios at most (D59).
pub const FAN_STEPS_MAX: u32 = 24;

/// The largest ratio [`spread_to_fan`] opens an edge by, and [`spread_at`]
/// takes. Not a rule of the trade, which for a fan is the piece itself (a
/// slit opens by a quarter turn at most, the outline does not cross): a
/// guard against lengths that mean nothing. A hem line of 200 mm opened 64
/// times is a hem of 12.8 m, a whole circle of 2 m of radius; a gore of
/// 100 mm, 1.5 m long, comes to a quarter of a circle at 25 times.
pub const FAN_RATIO_MAX: f64 = 64.0;

/// How far below the ratio at which a slit opens by a quarter turn the
/// search for a fan stops, as a share of it: the rounding of the opening
/// worked out the other way round, a million times over.
const TURN_MARGIN: f64 = 1e-9;

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// What of a piece an opening must not bend, as whoever calls knows it:
/// both from the outline before any hem and any opening (rule 5 of the
/// plan M3). The default is nothing.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rigid<'a> {
    /// What the edges along the centre line of the body are: one for each
    /// edge, `None` for those that are not on the centre; empty if none
    /// is. An edge on a centre is never opened and never hinged, and the
    /// part that carries one does not move: the fold first.
    pub centre: &'a [Option<CentreKind>],
    /// The darts drawn as a V that are sewn leg to leg: for each, the edge
    /// of the leg the outline enters the wedge along and that of the leg
    /// it leaves it along
    /// ([`SeamTable::legs_of`](crate::seams::SeamTable::legs_of)), as for
    /// [`cut_line_with`](crate::allowance::cut_line_with). A pair that is
    /// not two legs of this outline is passed over.
    pub legs: &'a [[u32; 2]],
    /// How high above the crotch each vertex of the rim is on the body, mm, for a piece of a leg whose
    /// waist opens ([module docs](self#the-waist-of-a-leg)); empty for anything else. A piece all above
    /// the crotch opens as if it were empty.
    pub rise: &'a [f64],
}

/// What [`spread`] did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Spread {
    /// Length added to the edges along the line, mm, in all.
    pub added_mm: f64,
    /// The angle the piece was opened by, degrees: how far the side after
    /// a run has turned from the side before it (90 for "a quarter of a
    /// circle"). Summed over the runs, if the line has several.
    pub turn_deg: f64,
    /// Slits made.
    pub slits: u32,
    /// The fan of the piece after the opening, degrees: the angle between
    /// the two sides of the run, base + turn (see the
    /// [module docs](self#the-fan)). 0 when [`spread`] did nothing, which
    /// does not look at the piece then: [`base_fan`] says it.
    pub fan_deg: f64,
}

impl Spread {
    /// Whether nothing was done: the piece is as it was.
    pub fn is_none(&self) -> bool {
        self.slits == 0
    }
}

/// Why a piece was not opened. The piece is as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SpreadError {
    /// No edge of the piece along the line can be opened: there is none,
    /// or they are lips or legs of darts or run along a centre.
    #[error("no edge along the line can be opened")]
    Edge,
    /// Along the line the piece has sides of a seam with itself, which
    /// cannot be opened, and edges that can, or nothing else (M5-T12): the
    /// line is opened on all the edges the piece has along it or on none
    /// (M4 review G1). No ratio and no fan does, but one that opens
    /// nothing (a ratio adding less than [`SPREAD_MIN_MM`], a fan the piece
    /// already has), which is no opening.
    #[error("the line is in part a seam of the piece with itself")]
    SelfSeam,
    /// The ratio is not a number, is below 1 or above [`SPREAD_MAX`]
    /// ([`FAN_RATIO_MAX`] for [`spread_at`]); or the fan asked for is not
    /// a number, or needs a ratio above [`FAN_RATIO_MAX`].
    #[error("the ratio is not one an edge can be opened by")]
    Ratio,
    /// A slit is too short for its opening: it would have to open by more
    /// than a quarter turn ([`SLIT_TURN_MAX_SIN`]), or the two points of
    /// the edge on either side of it cannot get as far apart as the ratio
    /// asks. The edge is too close to what it hinges on to be opened so
    /// far; a smaller ratio, or a smaller fan, does.
    #[error("the edge is too close to what is across it to open so far")]
    Turn,
    /// There is nothing to hinge on: the sides of a run meet (a piece with
    /// three sides), the stretch across cannot bend or is too short, or
    /// too many slits of an edge would run into the outline (a dart in
    /// the way).
    #[error("nothing across the edge to hinge on")]
    NoPivot,
    /// The opened outline would touch or cross itself, or reach across
    /// its fold. A smaller ratio may do.
    #[error("the opened outline would cross itself")]
    Crossing,
    /// The outline is not what [`outline`](crate::outline::outline)
    /// writes, or there is not one centre kind for each edge.
    #[error("the outline of the piece is malformed")]
    Malformed,
}

/// Buffers of [`spread`], reused from one piece to the next.
#[derive(Debug, Default)]
pub struct SpreadWorkspace {
    /// For the check of the opened outline.
    hem: HemWorkspace,
    /// The piece as it is opened, run after run.
    work: PatternPiece,
    /// The piece before its hem is lengthened, and the one it is opened and
    /// lengthened in ([`drop_hem_fanned`](crate::fanned::drop_hem_fanned)).
    pub(crate) short: PatternPiece,
    pub(crate) tried: PatternPiece,
    /// The piece before its hem is lengthened over a body
    /// ([`drop_hem_covering`](crate::fanned::drop_hem_covering)).
    pub(crate) bare: PatternPiece,
    /// Per edge: part of a dart (a lip, a leg of a V).
    lip: Vec<bool>,
    /// Per edge: opened by this call.
    open: Vec<bool>,
    /// Lips whose other lip has not come yet.
    stack: Vec<u32>,
    /// The runs: first and last edge.
    runs: Vec<[u32; 2]>,
    /// The segments of the stretch across that can be hinged on.
    across: Vec<Across>,
    /// Where the slits of the run would start, in its order.
    starts: Vec<Start>,
    /// For each of those, where along the stretch across it would hinge,
    /// mm from the end of the stretch the run starts beside.
    wants: Vec<f64>,
    /// Blocks of [`in_order`]: sum and count.
    pool: Vec<[f64; 2]>,
    /// The slits of the run.
    slits: Vec<Slit>,
    /// The part with the leg, of a run opened above it ([`Rigid::rise`]).
    leg: Option<usize>,
    /// The points the edges of the run are redrawn through, in its order,
    /// without the ends of the edges.
    drawn: Vec<Drawn>,
    /// Whether the opening is for a fan, which few slits can make.
    for_fan: bool,
    /// Whether an edge of the run has few slits: how far each may open.
    few: bool,
    /// Per part of the run: how it moves.
    turns: Vec<Turn>,
    /// The part that does not move.
    still: usize,
    /// The new outline.
    points: Vec<DVec2>,
    rim_at: Vec<u32>,
    /// Per point of the old ring: its index in the new one (the first of
    /// the two, for a point a slit starts at).
    at: Vec<u32>,
    /// Per edge: its first point in the new outline.
    first: Vec<u32>,
    /// Ratios the last [`spread_to_fan`] measured the fan at.
    steps: u32,
    /// The widest fan the last [`spread_to_fan`] found the slits and the
    /// ratio allow, if they are what refused it.
    most: Option<f64>,
}

impl SpreadWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }

    /// At how many ratios the last [`spread_to_fan`] measured the fan
    /// before it settled: 0 if it had nothing to look for, never more than
    /// [`FAN_STEPS_MAX`].
    pub fn fan_steps(&self) -> u32 {
        self.steps
    }

    /// After a [`spread_to_fan`] refused with [`SpreadError::Turn`], or
    /// with [`SpreadError::Ratio`] for a fan that is a number: the widest
    /// fan, degrees, the piece can be asked for along that line without
    /// either. That fan, and any smaller, is opened to or refused for
    /// another reason (an outline that would cross itself). `None` after
    /// any other outcome, and for a line with several runs, whose limit is
    /// not looked for.
    pub fn fan_most(&self) -> Option<f64> {
        self.most
    }
}

/// A segment of the stretch across.
#[derive(Debug, Clone, Copy)]
struct Across {
    /// The segment: from point `seg` of the ring to the next.
    seg: u32,
    /// Its edge.
    edge: u32,
    /// Length of the segments before it, mm.
    before: f64,
    len: f64,
}

/// One end of a slit on the outline.
#[derive(Debug, Clone, Copy)]
struct End {
    /// The segment it is on, or the point of the ring it is (`vertex`).
    seg: u32,
    vertex: bool,
    /// The edge of that segment.
    edge: u32,
    /// Where along the segment, 0 to 1.
    share: f64,
    at: DVec2,
}

/// Where a slit would start.
#[derive(Debug, Clone, Copy)]
struct Start {
    /// Its end on the edge, if one can be there.
    from: Option<End>,
    edge: u32,
    /// mm along the body of the edge.
    along: f64,
}

/// A slit: from the opened edge to its hinge.
#[derive(Debug, Clone, Copy)]
struct Slit {
    from: End,
    to: End,
    /// Its length, mm.
    len: f64,
    /// Where it starts, mm along the body of its edge.
    along: f64,
    /// The two points the edge is redrawn through on either side of it:
    /// the first on the part before the slit, the second on the part after.
    nodes: [DVec2; 2],
    /// Length of the edge between the two, mm, as it was.
    span: f64,
    /// What the body of the edge gains for each unit of ratio above 1, as
    /// a share of its length: 1, but beside a prolongation.
    gain: f64,
    /// Sine of half the angle it opens by, and cosine and sine of that
    /// angle.
    half: f64,
    cos: f64,
    sin: f64,
}

/// A point an opened edge is redrawn through.
#[derive(Debug, Clone, Copy)]
struct Drawn {
    edge: u32,
    /// The part it is on: how many slits of the run come before it.
    part: u32,
    at: DVec2,
    rim: u32,
}

/// How a part moves: `p ↦ M p + t`, with `M = [[c, s], [−s, c]]` (a
/// rotation that takes the far side of a slit forward along the edge, in
/// the frame of the table, y down).
#[derive(Debug, Clone, Copy)]
struct Turn {
    c: f64,
    s: f64,
    t: DVec2,
    /// The part that does not move: its points are copied.
    still: bool,
}

impl Turn {
    const STILL: Self = Self {
        c: 1.0,
        s: 0.0,
        t: DVec2::ZERO,
        still: true,
    };

    /// `M p`.
    fn turned(&self, p: DVec2) -> DVec2 {
        DVec2::new(self.c * p.x + self.s * p.y, -self.s * p.x + self.c * p.y)
    }

    fn apply(&self, p: DVec2) -> DVec2 {
        if self.still {
            p
        } else {
            self.turned(p) + self.t
        }
    }

    /// This, after a turn by (`cos`, `sin`) about `pivot`: the rotations
    /// multiply as complex numbers, and the pivot goes where this takes
    /// it.
    fn after(&self, cos: f64, sin: f64, pivot: DVec2) -> Self {
        let mut next = Self {
            c: self.c * cos - self.s * sin,
            s: self.c * sin + self.s * cos,
            t: DVec2::ZERO,
            still: false,
        };
        next.t = self.apply(pivot) - next.turned(pivot);
        next
    }
}

// ---------------------------------------------------------------------------
// Which edges
// ---------------------------------------------------------------------------

/// An index as `u32`. Outlines are far below 2³² points; one that is not
/// saturates, and then names nothing.
fn small(k: usize) -> u32 {
    u32::try_from(k).unwrap_or(NONE)
}

/// The kind of the centre edge `e` runs along, if it does.
fn centre_of(rigid: Rigid<'_>, e: usize) -> Option<CentreKind> {
    rigid.centre.get(e).copied().flatten()
}

/// The wedge of the pair of legs `pair` on an outline with these kinds of
/// edges: the edge it starts at and how many edges further it ends. `None`
/// for a pair that is not two legs (the rule of
/// [`cut_line_with`](crate::allowance::cut_line_with)).
fn wedge(piece: &PatternPiece, pair: [u32; 2]) -> Option<(usize, usize)> {
    let edges = &piece.edges;
    let count = edges.len();
    let (enter, leave) = (pair[0] as usize, pair[1] as usize);
    if enter >= count || leave >= count || enter == leave {
        return None;
    }
    let span = (leave + count - enter) % count;
    let lips = (1..span).all(|k| edges[(enter + k) % count].kind == RimKind::Dart);
    let legs = edges[enter].kind != RimKind::Dart && edges[leave].kind != RimKind::Dart;
    (lips && legs && span + 1 < count).then_some((enter, span))
}

/// Whether [`spread`] along `curve` opens edge `e`.
fn opens(piece: &PatternPiece, curve: u32, rigid: Rigid<'_>, e: usize) -> bool {
    let edge = &piece.edges[e];
    edge.curve == curve
        && edge.kind != RimKind::Dart
        && centre_of(rigid, e).is_none()
        && !rigid.legs.iter().any(|&pair| {
            wedge(piece, pair).is_some_and(|_| pair[0] as usize == e || pair[1] as usize == e)
        })
}

/// Says which edges of `piece` [`spread`] opens along the line `curve`:
/// `out[e]` is whether edge `e` runs along it and is not the lip of a
/// dart, a side of a seam of the piece with itself, a leg of a dart drawn
/// as a V, or on a centre. The edges whose seams are to be told the
/// ratio. To be asked of the outline before the opening, or after: the
/// answer is the same. It does not say whether [`spread`] takes the line:
/// one that is also a seam of the piece with itself is refused
/// ([`SpreadError::SelfSeam`]), and these are then the edges left closed.
///
/// Does not allocate once `out` has the capacity.
pub fn spread_edges(piece: &PatternPiece, curve: u32, rigid: Rigid<'_>, out: &mut Vec<bool>) {
    let rigid = if rigid.centre.len() == piece.edges.len() {
        rigid
    } else {
        Rigid {
            centre: &[],
            ..rigid
        }
    };
    out.clear();
    out.extend((0..piece.edges.len()).map(|e| opens(piece, curve, rigid, e)));
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Opens the edges of `piece` along the line `curve` to `ratio` times
/// their length, leaving every other edge as long as it was. See the
/// [module docs](self).
///
/// `rigid` says what must not bend. The piece must be as
/// [`outline`](crate::outline::outline) wrote it, lengthened or not,
/// opened along other lines or not: the same line twice multiplies.
///
/// # Errors
///
/// [`SpreadError`]. The piece is then as it was.
///
/// Never panics. When there is nothing to do the piece is as it was, bit
/// for bit. The same input gives the same bytes, whatever `ws` held
/// before, on every target. Does not allocate once `ws` and the piece have
/// grown to the size of the opened outline.
pub fn spread(
    piece: &mut PatternPiece,
    curve: u32,
    ratio: f64,
    rigid: Rigid<'_>,
    ws: &mut SpreadWorkspace,
) -> Result<Spread, SpreadError> {
    let _span = tracing::trace_span!("spread").entered();
    if !(ratio.is_finite() && (1.0..=SPREAD_MAX).contains(&ratio)) {
        return Err(SpreadError::Ratio);
    }
    ws.for_fan = false;
    ws.open_by(piece, curve, ratio, rigid)
}

/// [`spread`] by a ratio that [`spread_to_fan`] found, which may be above
/// [`SPREAD_MAX`]: between 1 and [`FAN_RATIO_MAX`]. The same bytes
/// [`spread_to_fan`] wrote when it returned that ratio, and up to
/// [`SPREAD_MAX`] the same as [`spread`], which refuses an edge with few
/// slits. For whoever keeps the ratio
/// derived for a fan and opens the same outline again.
///
/// # Errors
///
/// As [`spread`]; [`SpreadError::Ratio`] outside 1 to [`FAN_RATIO_MAX`].
pub fn spread_at(
    piece: &mut PatternPiece,
    curve: u32,
    ratio: f64,
    rigid: Rigid<'_>,
    ws: &mut SpreadWorkspace,
) -> Result<Spread, SpreadError> {
    let _span = tracing::trace_span!("spread").entered();
    if !(ratio.is_finite() && (1.0..=FAN_RATIO_MAX).contains(&ratio)) {
        return Err(SpreadError::Ratio);
    }
    ws.for_fan = true;
    ws.open_by(piece, curve, ratio, rigid)
}

/// The fan of `piece` along the line `curve` as it is, degrees: the angle
/// between the two sides of the run [`spread`] would open, with nothing
/// opened (the base of the [module docs](self#the-fan)). Between −180 and
/// 180: a piece already opened past the half turn reads wrapped.
///
/// # Errors
///
/// What [`spread`] refuses before it slits anything:
/// [`SpreadError::Edge`], [`SpreadError::SelfSeam`],
/// [`SpreadError::NoPivot`] for sides that meet,
/// [`SpreadError::Malformed`]. An empty piece has a fan of 0.
///
/// Never panics, does not touch the piece, and does not allocate once `ws`
/// has grown. The same bits on every target.
pub fn base_fan(
    piece: &PatternPiece,
    curve: u32,
    rigid: Rigid<'_>,
    ws: &mut SpreadWorkspace,
) -> Result<f64, SpreadError> {
    if piece.is_empty() {
        return Ok(0.0);
    }
    Ok(ws.plan(piece, curve, rigid, None)?.unwrap_or(0.0))
}

/// Opens the edges of `piece` along the line `curve` until its fan is
/// `fan_deg` degrees ([`Spread::fan_deg`], within [`FAN_TOL_DEG`]), and
/// returns what [`spread`] returns together with the ratio it opened them
/// by. See the [module docs](self#the-fan).
///
/// A fan that the piece already has, or has more than
/// (`fan_deg ≤ base + FAN_TOL_DEG`), is a ratio of 1: the piece is as it
/// was, bit for bit, and the [`Spread`] returned says its base fan and no
/// slit. On a line that is in part a seam of the piece with itself too:
/// with nothing to open there is nothing to refuse. So is an opening that would add less than [`SPREAD_MIN_MM`], and
/// an empty piece.
///
/// The ratio is whatever the fan needs, up to [`FAN_RATIO_MAX`]: it may
/// be above [`SPREAD_MAX`], and then [`spread_at`] opens by it, not
/// [`spread`].
///
/// # Errors
///
/// What the piece cannot be opened to: [`SpreadError::Turn`] if a slit
/// would open by more than a quarter turn, [`SpreadError::Crossing`] if
/// the outline would cross itself or reach across its fold,
/// [`SpreadError::Ratio`] if `fan_deg` is not a number or needs a ratio
/// above [`FAN_RATIO_MAX`]. After `Turn` and that `Ratio`,
/// [`SpreadWorkspace::fan_most`] says the widest fan that is neither. The
/// others as [`spread`], whatever the fan asked for. The piece is then as
/// it was.
///
/// Never panics. The same input gives the same bytes and the same ratio,
/// whatever `ws` held before, on every target. Does not allocate once `ws`
/// and the piece have grown to the size of the opened outline.
pub fn spread_to_fan(
    piece: &mut PatternPiece,
    curve: u32,
    fan_deg: f64,
    rigid: Rigid<'_>,
    ws: &mut SpreadWorkspace,
) -> Result<(Spread, f64), SpreadError> {
    let _span = tracing::trace_span!("spread_to_fan").entered();
    ws.steps = 0;
    ws.most = None;
    ws.for_fan = true;
    if !fan_deg.is_finite() {
        return Err(SpreadError::Ratio);
    }
    if piece.is_empty() {
        return Ok((Spread::default(), 1.0));
    }
    let base = match ws.plan(piece, curve, rigid, None) {
        Ok(base) => base.unwrap_or(0.0),
        // A fan the piece already has opens nothing: not a refusal, even
        // on a line that is in part a seam of the piece with itself
        // (M4-2 review m3). Any wider fan is.
        Err(SpreadError::SelfSeam) => match ws.base(piece) {
            Ok(base) if fan_deg - base <= FAN_TOL_DEG => {
                let closed = Spread {
                    fan_deg: base,
                    ..Spread::default()
                };
                return Ok((closed, 1.0));
            }
            _ => return Err(SpreadError::SelfSeam),
        },
        Err(err) => return Err(err),
    };
    let closed = Spread {
        fan_deg: base,
        ..Spread::default()
    };
    if fan_deg - base <= FAN_TOL_DEG {
        return Ok((closed, 1.0));
    }
    let ratio = ws.ratio_for(piece, base, fan_deg - base, rigid)?;
    let done = ws.open_by(piece, curve, ratio, rigid)?;
    Ok(if done.is_none() {
        (closed, 1.0)
    } else {
        (done, ratio)
    })
}

/// The ratio [`spread_to_fan`] would open the edges along `curve` by to have
/// the fan `fan_deg`, without opening them: 1 where it opens nothing.
///
/// # Errors
///
/// As [`spread_to_fan`], but for an outline that would cross itself: that is
/// known only once it is opened.
/// [`SpreadError::NoPivot`] for an edge with few slits, which
/// [`spread_to_fan`] may open: what they add is beside the dart that leaves
/// them so few, not all along, and is no room to count on.
pub fn fan_ratio(
    piece: &PatternPiece,
    curve: u32,
    fan_deg: f64,
    rigid: Rigid<'_>,
    ws: &mut SpreadWorkspace,
) -> Result<f64, SpreadError> {
    ws.steps = 0;
    ws.most = None;
    ws.for_fan = false;
    if !fan_deg.is_finite() {
        return Err(SpreadError::Ratio);
    }
    let base = ws.plan(piece, curve, rigid, None)?.unwrap_or(0.0);
    if fan_deg - base <= FAN_TOL_DEG {
        return Ok(1.0);
    }
    ws.ratio_for(piece, base, fan_deg - base, rigid)
}

/// Checks that the points are finite and closed, that the edges cover
/// them, each starting where the one before ends, and that the centre
/// kinds are one for each edge, or none.
fn sound(piece: &PatternPiece, rigid: Rigid<'_>) -> Result<(), SpreadError> {
    let (points, edges) = (&piece.points, &piece.edges);
    let closed = points.len() >= 4 && points.first() == points.last();
    if !closed || piece.rim_at.len() != points.len() || !points.iter().all(|p| p.is_finite()) {
        return Err(SpreadError::Malformed);
    }
    let mut at = 0;
    for edge in edges {
        let (start, end) = (edge.line.start as usize, edge.line.end as usize);
        if start != at || end < start + 2 || end > points.len() || !edge.len_mm.is_finite() {
            return Err(SpreadError::Malformed);
        }
        at = end - 1;
    }
    let ring = small(points.len() - 1);
    let welds = (piece.welds.iter()).all(|weld| weld[0] < ring && weld[1] < ring);
    let kinds = rigid.centre.is_empty() || rigid.centre.len() == edges.len();
    if at != points.len() - 1 || !welds || !kinds || !piece.label_at.is_finite() {
        return Err(SpreadError::Malformed);
    }
    Ok(())
}

/// The segments of edge `e` that are fabric of the body: all of them but a
/// first and a last one that continue the edge to a lengthened hem, where
/// the two ends share a rim vertex (as [`prolonged_mm`] reads them).
///
/// [`prolonged_mm`]: crate::hem::prolonged_mm
fn body(piece: &PatternPiece, e: usize) -> Range<usize> {
    let line = &piece.edges[e].line;
    let (start, last) = (line.start as usize, line.end as usize - 1);
    let rim = &piece.rim_at;
    let whole = last - start >= 2;
    let from = start + usize::from(whole && rim[start] == rim[start + 1]);
    let to = last - usize::from(whole && rim[last - 1] == rim[last]);
    from..to.max(from)
}

/// The point at the share `share` of the segment from `a` to `b`. A
/// coordinate the two ends share is that of the point, to the bit: a
/// point added on an upright or level segment is on it.
fn between(a: DVec2, b: DVec2, share: f64) -> DVec2 {
    a + (b - a) * share
}

/// Length of segment `q` of the outline.
fn segment(piece: &PatternPiece, q: usize) -> f64 {
    piece.points[q].distance(piece.points[q + 1])
}

/// How many slits an edge with `len` mm of body gets.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn slit_count(len: f64) -> u32 {
    // Between 1 and `SLITS_MAX`: the cast is exact.
    (len / SLIT_STEP_MM).ceil().clamp(1.0, f64::from(SLITS_MAX)) as u32
}

/// The rim vertex of a point added at the share `share` of segment `q` of
/// edge `e`: between those of the two ends of the segment, and never that
/// of the first point of the edge on its first segment, nor that of its
/// last on its last, so that neither reads as a prolongation.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn rim_between(piece: &PatternPiece, e: usize, q: usize, share: f64) -> u32 {
    let line = &piece.edges[e].line;
    let (a, b) = (piece.rim_at[q], piece.rim_at[q + 1]);
    let steps = b.saturating_sub(a);
    let low = u32::from(q == line.start as usize);
    let high = steps.saturating_sub(u32::from(q + 2 == line.end as usize));
    if low > high {
        return a + steps;
    }
    // Between 0 and `steps`: the cast is exact.
    let along = (share * f64::from(steps))
        .round()
        .clamp(0.0, f64::from(steps)) as u32;
    a + along.clamp(low, high)
}

/// The angle whose half has the sine `h`, radians, for `0 ≤ h ≤ 1/√2`,
/// with sums, products and square roots alone: the same bits on every
/// target, which the `asin` of the platform does not promise.
fn opening(h: f64) -> f64 {
    // tan(x/2) = sin x / (1 + cos x) = tan x / (1 + √(1 + tan² x)): the
    // tangent of a quarter of the angle, then of an eighth, at most 0.2.
    let quarter = h / (1.0 + (1.0 - h * h).sqrt());
    let eighth = quarter / (1.0 + (1.0 + quarter * quarter).sqrt());
    8.0 * gregory(eighth)
}

/// `atan x` for `|x| ≤ 0.2`, with sums, products and divisions alone.
fn gregory(x: f64) -> f64 {
    // Gregory's series atan x = x − x³/3 + x⁵/5 − …: twelve terms leave
    // 0.2²⁵ / 25, below the rounding.
    let square = x * x;
    let mut sum = 0.0;
    for k in (0..12_u32).rev() {
        sum = 1.0 / f64::from(2 * k + 1) - square * sum;
    }
    x * sum
}

/// How far `to` is turned from `from`, degrees, between −180 and 180,
/// positive in the sense an opening turns the side after a run (the `M` of
/// [`Turn`]); 0 if either has no length. An `atan2` with sums, products,
/// divisions and square roots alone, like [`opening`]: the base fan
/// decides the ratio [`spread_to_fan`] finds, and so the bytes of the
/// outline.
fn turned_deg(from: DVec2, to: DVec2) -> f64 {
    // `M` takes (0, 1) to (sin, cos): sine and cosine of the angle, times
    // the two lengths.
    let (sin, cos) = (to.perp_dot(from), from.dot(to));
    let (a, b) = (sin.abs(), cos.abs());
    let (small, large) = if a <= b { (a, b) } else { (b, a) };
    if !(large > 0.0 && large.is_finite()) {
        return 0.0;
    }
    // The angle within its eighth of a turn has a tangent of 1 at most:
    // halved twice as in `opening`, 0.2 at most.
    let tan = small / large;
    let half = tan / (1.0 + (1.0 + tan * tan).sqrt());
    let quarter = half / (1.0 + (1.0 + half * half).sqrt());
    let mut angle = 4.0 * gregory(quarter) * (180.0 / std::f64::consts::PI);
    if a > b {
        angle = 90.0 - angle;
    }
    if cos < 0.0 {
        angle = 180.0 - angle;
    }
    if sin < 0.0 { -angle } else { angle }
}

/// A place on the body of an edge, reached by walking along it: the
/// segment it is on and the length of those before it.
#[derive(Debug, Clone, Copy)]
struct Walk {
    q: usize,
    before: f64,
}

impl Walk {
    fn new(segments: &Range<usize>) -> Self {
        Self {
            q: segments.start,
            before: 0.0,
        }
    }

    /// Walks on to `along` mm, never back: how far along its segment that
    /// is, and how long the segment.
    fn to(&mut self, piece: &PatternPiece, segments: &Range<usize>, along: f64) -> (f64, f64) {
        while along > self.before + segment(piece, self.q) && self.q + 1 < segments.end {
            self.before += segment(piece, self.q);
            self.q += 1;
        }
        let reach = segment(piece, self.q);
        ((along - self.before).clamp(0.0, reach), reach)
    }

    /// The end of a slit at the place walked to, `on_segment` mm along a
    /// segment of `reach` mm of edge `e`: a point of the edge if it is
    /// within [`SLIT_SNAP_MM`] of one.
    fn end(&self, piece: &PatternPiece, e: usize, on_segment: f64, reach: f64) -> End {
        let q = self.q;
        let vertex = |q: usize| End {
            seg: small(q),
            vertex: true,
            edge: small(e),
            share: 0.0,
            at: piece.points[q],
        };
        if on_segment <= SLIT_SNAP_MM {
            vertex(q)
        } else if reach - on_segment <= SLIT_SNAP_MM {
            vertex(q + 1)
        } else {
            let share = on_segment / reach;
            End {
                seg: small(q),
                vertex: false,
                edge: small(e),
                share,
                at: between(piece.points[q], piece.points[q + 1], share),
            }
        }
    }
}

/// The tangent of the body of an edge (`segments`) at its point `knot`,
/// read as the curve the polyline stands for: that of the parabola through
/// the point and its two neighbours (Bessel's tangent: the directions of
/// the two segments that meet there, each weighted by the length of the
/// other), and at an end of the body that of the same parabola through the
/// first three points, twice the direction of the end segment less the
/// tangent at the next point. A unit vector, or nearly; zero where the
/// segments have no length.
fn tangent_at(piece: &PatternPiece, segments: &Range<usize>, knot: usize) -> DVec2 {
    let points = &piece.points;
    let way = |q: usize| {
        let along = points[q + 1] - points[q];
        (along.normalize_or_zero(), along.length())
    };
    let inner = |knot: usize| {
        let ((before, behind), (after, ahead)) = (way(knot - 1), way(knot));
        let sum = behind + ahead;
        if sum > 0.0 {
            (before * ahead + after * behind) / sum
        } else {
            DVec2::ZERO
        }
    };
    let single = segments.end - segments.start < 2;
    if knot <= segments.start {
        let end = way(segments.start).0;
        if single {
            end
        } else {
            2.0 * end - inner(segments.start + 1)
        }
    } else if knot >= segments.end {
        let end = way(segments.end - 1).0;
        if single {
            end
        } else {
            2.0 * end - inner(segments.end - 1)
        }
    } else {
        inner(knot)
    }
}

/// Where the normal of the opened edge at `start`, whose tangent there is
/// `tangent`, arrives at the stretch across: mm along what of it can be
/// hinged on (`across`, `total` mm in all), from its end beside the start
/// of the run. The stretch is the segments of the outline from point
/// `stretch[0]` to point `stretch[1]`.
///
/// On a part of the stretch that cannot be hinged on (a dart, a centre),
/// where what can starts again. A normal that passes beside the stretch
/// arrives at the end it passes: 0 or `total`. `None` if it neither
/// arrives nor passes beside it.
fn foot(
    piece: &PatternPiece,
    across: &[Across],
    stretch: [usize; 2],
    total: f64,
    start: DVec2,
    tangent: DVec2,
) -> Option<f64> {
    let points = &piece.points;
    let ring = points.len() - 1;
    // The piece is on this side of its outline (`orient2d < 0`).
    let inward = DVec2::new(tangent.y, -tangent.x);
    let [first, last] = stretch;
    let count = (last + ring - first) % ring;
    let mut nearest = f64::INFINITY;
    let mut hit = None;
    for step in 0..count {
        let seg = (first + step) % ring;
        let (from, along) = (points[seg] - start, points[seg + 1] - points[seg]);
        // start + reach × inward = points[seg] + share × along, by Cramer.
        let turn = inward.perp_dot(along);
        let reach = from.perp_dot(along) / turn;
        let share = from.perp_dot(inward) / turn;
        if reach > 0.0 && reach < nearest && (0.0..=1.0).contains(&share) {
            nearest = reach;
            hit = Some((step, share));
        }
    }
    let Some((step, share)) = hit else {
        // The run goes on towards the positive side of its normal: a
        // stretch that is all behind the normal is passed at its end
        // beside the end of the run, which is where it starts.
        let side = |point: usize| inward.perp_dot(points[point] - start);
        let sides = [side(first), side(last)];
        return if sides[0] < 0.0 && sides[1] < 0.0 {
            Some(total)
        } else if sides[0] > 0.0 && sides[1] > 0.0 {
            Some(0.0)
        } else {
            None
        };
    };
    // The outline runs back along the stretch.
    let after = |seg: u32| (seg as usize + ring - first) % ring;
    let next = across.partition_point(|s| after(s.seg) < step);
    let along = match across.get(next) {
        Some(s) if after(s.seg) == step => s.before + share * s.len,
        Some(s) => s.before,
        None => total,
    };
    Some(total - along)
}

/// Puts `values` in order: the nearest sequence, in the sum of squares,
/// in which each is at least `gap` more than the one before. The pool
/// adjacent violators algorithm (Ayer, Brunk, Ewing, Reid and Silverman,
/// "An empirical distribution function for sampling with incomplete
/// information", Ann. Math. Statist. 26, 1955) on `values[j] − j gap`:
/// neighbours out of order are replaced by their mean, until none is.
fn in_order(values: &mut [f64], gap: f64, pool: &mut Vec<[f64; 2]>) {
    pool.clear();
    for (j, value) in values.iter().enumerate() {
        let mut block = [value - f64::from(small(j)) * gap, 1.0];
        // The mean of the block before is above that of this one.
        while let Some(&[sum, count]) = pool.last() {
            if sum * block[1] <= block[0] * count {
                break;
            }
            block = [block[0] + sum, block[1] + count];
            pool.pop();
        }
        pool.push(block);
    }
    let mut j = 0;
    for &[sum, count] in pool.iter() {
        let mean = sum / count;
        // A count: the cast is exact.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for _ in 0..count as usize {
            values[j] = mean + f64::from(small(j)) * gap;
            j += 1;
        }
    }
}

/// Makes of the feet of the normals (`wants`, [`foot`]) the places of the
/// hinges along a stretch of `total` mm, in the order of the run (see the
/// [module docs](self#the-rule)). Returns how many are at the end of the
/// stretch beside the start of the run and how many at the other.
fn settle(wants: &mut [f64], total: f64, pool: &mut Vec<[f64; 2]>) -> [usize; 2] {
    let count = wants.len();
    // What each slit has of the stretch if they share it evenly; the
    // first and the last hinge are half of that from its ends at least.
    let room = total / f64::from(small(count));
    let (low, high) = (0.5 * room, total - 0.5 * room);
    for want in wants.iter_mut() {
        *want = want.clamp(low, high);
    }
    // In order: normals that cross before they arrive share a hinge.
    in_order(wants, 0.0, pool);
    // Those at the two ends of the stretch stay there, a fan about a
    // corner of the piece; anywhere else the slits are no closer than if
    // they shared the stretch evenly, so that it does not bend in one
    // place.
    let head = (wants.iter())
        .take_while(|&&v| v <= low + SLIT_SNAP_MM)
        .count();
    let tail = (wants[head..].iter().rev())
        .take_while(|&&v| v >= high - SLIT_SNAP_MM)
        .count();
    in_order(&mut wants[head..count - tail], room, pool);
    for (j, want) in wants.iter_mut().enumerate() {
        *want = if j < head {
            low
        } else if j >= count - tail {
            high
        } else {
            want.clamp(low, high)
        };
    }
    [head, tail]
}

/// Whether the closed segments `ab` and `cd` have a point in common. Exact.
fn segments_meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (o1, o2) = (orient2d(a, b, c), orient2d(a, b, d));
    let (o3, o4) = (orient2d(c, d, a), orient2d(c, d, b));
    let opposite = |p: f64, q: f64| (p > 0.0 && q < 0.0) || (p < 0.0 && q > 0.0);
    if opposite(o1, o2) && opposite(o3, o4) {
        return true;
    }
    // A point in line with a segment is on it when it is in its box.
    let within = |p: DVec2, q: DVec2, r: DVec2| {
        r.x >= p.x.min(q.x) && r.x <= p.x.max(q.x) && r.y >= p.y.min(q.y) && r.y <= p.y.max(q.y)
    };
    (o1 == 0.0 && within(a, b, c))
        || (o2 == 0.0 && within(a, b, d))
        || (o3 == 0.0 && within(c, d, a))
        || (o4 == 0.0 && within(c, d, b))
}

/// Whether the slit lies inside the piece and touches its outline at its
/// two ends alone. Exact but for where the ends are: a point computed on a
/// segment is on it to the rounding.
fn clear(piece: &PatternPiece, slit: &Slit) -> bool {
    let points = &piece.points;
    let ring = points.len() - 1;
    let (from, to) = (slit.from, slit.to);
    // The segments an end is on: one, or the two that meet at a vertex.
    let on = |end: End| {
        let seg = end.seg as usize;
        let other = if end.vertex {
            (seg + ring - 1) % ring
        } else {
            seg
        };
        [seg, other]
    };
    // Each end leaves its segment towards the piece: the other end is on
    // the side of the piece (`orient2d < 0`, see `outline`). At a vertex,
    // of both segments: fewer slits than there could be at a corner that
    // turns inwards, never one that runs outside.
    for (end, other) in [(from, to.at), (to, from.at)] {
        for q in on(end) {
            if orient2d(points[q], points[q + 1], other) >= 0.0 {
                return false;
            }
        }
    }
    let low = from.at.min(to.at);
    let high = from.at.max(to.at);
    let skip = [on(from), on(to)];
    (0..ring).all(|q| {
        let (c, d) = (points[q], points[q + 1]);
        let apart = c.x.min(d.x) > high.x
            || c.x.max(d.x) < low.x
            || c.y.min(d.y) > high.y
            || c.y.max(d.y) < low.y;
        apart || skip.iter().flatten().any(|&s| s == q) || !segments_meet(from.at, to.at, c, d)
    })
}

/// Whether `p` is in what is beyond `slit` of the piece whose outline is
/// `points`: inside the polygon that runs from the start of the slit on
/// along the outline to its hinge and back along the slit (even–odd).
fn beyond(points: &[DVec2], slit: &Slit, p: DVec2) -> bool {
    let ring = points.len() - 1;
    let mut inside = false;
    let mut cross = |a: DVec2, b: DVec2| {
        if (a.y <= p.y) != (b.y <= p.y) && a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) > p.x {
            inside = !inside;
        }
    };
    let mut at = slit.from.at;
    let mut q = (slit.from.seg as usize + 1) % ring;
    let stop = (slit.to.seg as usize + usize::from(!slit.to.vertex)) % ring;
    for _ in 0..ring {
        if q == stop {
            break;
        }
        cross(at, points[q]);
        at = points[q];
        q = (q + 1) % ring;
    }
    cross(at, slit.to.at);
    cross(slit.to.at, slit.from.at);
    inside
}

/// Distance from `p` to the closed polyline `points`, and whether `p` is
/// inside it (even–odd).
fn room(points: &[DVec2], p: DVec2) -> (f64, bool) {
    let mut nearest = f64::INFINITY;
    let mut inside = false;
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        let ab = b - a;
        let along = ((p - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
        // A segment with no length: its point.
        let foot = if along.is_nan() { a } else { a + along * ab };
        nearest = nearest.min(p.distance_squared(foot));
        if (a.y <= p.y) != (b.y <= p.y) && a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) > p.x {
            inside = !inside;
        }
    }
    (nearest.sqrt(), inside)
}

/// The grain line of `piece` for its label: the upright chord half the
/// room of the label to its left, shortened at both ends, as
/// [`outline`](crate::outline::outline) draws it.
fn grain(piece: &mut PatternPiece) {
    let at = piece.label_at;
    piece.grain = [at, at];
    let x = at.x - 0.5 * piece.label_room_mm;
    let (mut above, mut below) = (f64::NEG_INFINITY, f64::INFINITY);
    for w in piece.points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if (a.x <= x) != (b.x <= x) {
            let y = a.y + (x - a.x) / (b.x - a.x) * (b.y - a.y);
            if y <= at.y {
                above = above.max(y);
            } else {
                below = below.min(y);
            }
        }
    }
    if above.is_finite() && below.is_finite() {
        let inset = crate::outline::GRAIN_INSET_MM.min(0.25 * (below - above));
        piece.grain = [DVec2::new(x, below - inset), DVec2::new(x, above + inset)];
    }
}

impl SpreadWorkspace {
    /// Reads `piece` for an opening along `curve`: which edges open, in
    /// which runs, and the base fan, degrees. `None` if the opening by
    /// `ratio`, when one is given, adds nothing to speak of.
    fn plan(
        &mut self,
        piece: &PatternPiece,
        curve: u32,
        rigid: Rigid<'_>,
        ratio: Option<f64>,
    ) -> Result<Option<f64>, SpreadError> {
        sound(piece, rigid)?;
        self.classify(piece, curve, rigid);
        if !self.open.contains(&true) {
            // Only a seam of the piece with itself (a skirt in one piece,
            // an underarm): offered by the view as a seam, so a ratio on
            // it is told why it opens nothing (M3-T23, M5-T12). A ratio
            // that adds nothing to speak of is no opening, as anywhere.
            let sewn = (0..piece.edges.len())
                .filter(|&e| self.sewn_to_itself(piece, curve, e))
                .map(|e| piece.edges[e].len_mm)
                .sum::<f64>();
            if sewn <= 0.0 {
                return Err(SpreadError::Edge);
            }
            return match ratio {
                Some(ratio) if (ratio - 1.0) * sewn < SPREAD_MIN_MM => Ok(None),
                _ => Err(SpreadError::SelfSeam),
            };
        }
        if let Some(ratio) = ratio {
            let asked = self.asked(piece, ratio);
            if asked.is_nan() || asked < SPREAD_MIN_MM {
                return Ok(None);
            }
        }
        // All the edges the piece has along the line or none (M4 review
        // G1): a line that is here an edge to open and there a seam of the
        // piece with itself would be opened in part.
        if (0..piece.edges.len()).any(|e| self.sewn_to_itself(piece, curve, e)) {
            return Err(SpreadError::SelfSeam);
        }
        self.base(piece).map(Some)
    }

    /// The base fan of the runs of the edges [`Self::classify`] marked to
    /// open, degrees, whatever else the line is on the piece: what
    /// [`Self::plan`] says once it knows the line opens.
    fn base(&mut self, piece: &PatternPiece) -> Result<f64, SpreadError> {
        self.find_runs(piece.edges.len());
        if self.runs.is_empty() {
            return Err(SpreadError::NoPivot);
        }
        let mut base = 0.0;
        for r in 0..self.runs.len() {
            let run = self.runs[r];
            let [from, until] = self
                .stretch_across(piece, run)
                .ok_or(SpreadError::NoPivot)?;
            // The side before the run ends where the run starts, the side
            // after it starts where the run ends: each chord from the
            // stretch across to the run.
            let at = |e: usize| piece.points[piece.edges[e].line.start as usize];
            let end = piece.points[piece.edges[run[1] as usize].line.end as usize - 1];
            base += turned_deg(at(run[0] as usize) - at(until), end - at(from));
        }
        Ok(base)
    }

    /// What an opening by `ratio` adds to the edges that open, mm.
    fn asked(&self, piece: &PatternPiece, ratio: f64) -> f64 {
        (piece.edges.iter().zip(&self.open))
            .filter(|&(_, &open)| open)
            .map(|(edge, _)| (ratio - 1.0) * edge.len_mm)
            .sum()
    }

    /// Opens the runs of `piece` by `ratio` in [`Self::work`], which is
    /// the opened piece if all goes well.
    fn try_open(
        &mut self,
        piece: &PatternPiece,
        ratio: f64,
        rigid: Rigid<'_>,
    ) -> Result<Spread, SpreadError> {
        let on_fold = matches!(fold_line(piece, rigid.centre), Ok(Some(_)));
        // The buffers of the piece being opened stay with the workspace
        // also when the opening is refused.
        let mut work = std::mem::take(&mut self.work);
        copy_piece(piece, &mut work);
        let done = self.open_runs(&mut work, ratio, rigid, on_fold);
        self.work = work;
        done
    }

    /// Opens the runs of `piece` by `ratio`, or leaves it as it was.
    /// `base` is its fan before.
    fn open_piece(
        &mut self,
        piece: &mut PatternPiece,
        ratio: f64,
        rigid: Rigid<'_>,
        base: f64,
    ) -> Result<Spread, SpreadError> {
        let mut done = self.try_open(piece, ratio, rigid)?;
        copy_piece(&self.work, piece);
        done.fan_deg = base + done.turn_deg;
        Ok(done)
    }

    /// [`spread`] by a ratio that is a number, 1 at least.
    fn open_by(
        &mut self,
        piece: &mut PatternPiece,
        curve: u32,
        ratio: f64,
        rigid: Rigid<'_>,
    ) -> Result<Spread, SpreadError> {
        // No opening at all is exactly 1.
        #[allow(clippy::float_cmp)]
        if ratio == 1.0 || piece.is_empty() {
            return Ok(Spread::default());
        }
        let Some(base) = self.plan(piece, curve, rigid, Some(ratio))? else {
            return Ok(Spread::default());
        };
        self.open_piece(piece, ratio, rigid, base)
    }

    /// The ratio that turns the sides of the runs of `piece`, read by
    /// [`Self::plan`], by `turn` degrees in all, within [`FAN_TOL_DEG`].
    /// `base` is the fan of the piece. The piece is not touched.
    ///
    /// The turn is the sum of the openings of the slits, which do not
    /// depend on the ratio ([`Self::open_slits`]): it grows with it,
    /// convex, and nearly in proportion while what a slit adds is short
    /// beside the slit. The false
    /// position with the Illinois rule (the value at an end kept twice is
    /// halved: Dowell and Jarratt, "A modified regula falsi method for
    /// computing the root of an equation", BIT 11, 1971), which a convex
    /// function would otherwise approach from one side only.
    ///
    /// The interval is [1, [`SPREAD_MAX`]] first, as most fans are there.
    /// When the turn at its end is short of the one asked for, the other
    /// end is where a turn in proportion would get there: the turn being
    /// convex and none at 1, that ratio turns as much or more. Neither end
    /// is ever above the ceiling: [`FAN_RATIO_MAX`], or, with one run, the
    /// ratio at which the first slit can open no further
    /// ([`Self::turn_limit`]), below which every measure has a value. With
    /// several runs a measure is an opening, and where the piece cannot be
    /// opened so far there is no value: the interval is halved instead.
    ///
    /// The turn does not start from none: the edge is redrawn through
    /// fewer points than it had, across its corners, and the slits open by
    /// what that takes before the edge gains anything (thousandths of a
    /// degree on a hem). A turn below that has no ratio: the search ends
    /// at one that adds less than [`SPREAD_MIN_MM`], which is no opening.
    #[allow(clippy::too_many_lines)]
    fn ratio_for(
        &mut self,
        piece: &PatternPiece,
        base: f64,
        turn: f64,
        rigid: Rigid<'_>,
    ) -> Result<f64, SpreadError> {
        // One run: its slits once, then every measure is a sum over them.
        let single = self.runs.len() == 1;
        // The largest ratio there is, and what it is to need more.
        let (mut ceiling, mut beyond) = (FAN_RATIO_MAX, SpreadError::Ratio);
        if single {
            self.find_slits(piece, self.runs[0], rigid)?;
            let limit = self.turn_limit();
            if limit.is_nan() || limit <= 1.0 {
                // A slit that cannot open at all: the fan the piece has
                // is the widest.
                self.most = Some(base);
                return Err(SpreadError::Turn);
            }
            if limit < ceiling {
                (ceiling, beyond) = (limit, SpreadError::Turn);
            }
        }
        let (mut low, mut under) = (1.0, -turn);
        let (mut high, mut over) = (ceiling.min(SPREAD_MAX), None::<f64>);
        // Whether `high` is where to look next and not yet an end: nothing
        // has been measured there or above.
        let mut open = true;
        // Which end the last measure moved: −1 the low one, 1 the high.
        let mut moved = 0_i8;
        let mut ratio = high;
        // Why the last ratio with no value had none.
        let mut refused = SpreadError::Crossing;
        loop {
            if self.steps == FAN_STEPS_MAX {
                // No ratio before the piece cannot be opened.
                return Err(refused);
            }
            // The smallest opening there is turns the sides by more than
            // is asked (redrawn, an edge with corners is a little shorter
            // than it was, and opens by that before it gains anything):
            // nothing to speak of, the piece as it is.
            if self.asked(piece, ratio) < SPREAD_MIN_MM {
                return Ok(ratio);
            }
            self.steps += 1;
            let measured = if single {
                self.open_slits(ratio).map(|()| self.turn_deg())
            } else {
                self.try_open(piece, ratio, rigid).map(|done| done.turn_deg)
            };
            match measured {
                Ok(now) => {
                    let off = now - turn;
                    if off.abs() <= FAN_TOL_DEG {
                        return Ok(ratio);
                    }
                    if off < 0.0 && open {
                        if ratio >= ceiling {
                            self.most = Some(base + now);
                            return Err(beyond);
                        }
                        // In proportion from here; twice as far if the
                        // turn is not a number to divide by.
                        let reach = 1.0 + (ratio - 1.0) * (turn / now);
                        let next = if reach > ratio { reach } else { 2.0 * ratio };
                        (low, under) = (ratio, off);
                        high = next.min(ceiling);
                        ratio = high;
                        continue;
                    }
                    if off < 0.0 {
                        (low, under) = (ratio, off);
                        if moved == -1 {
                            over = over.map(|over| 0.5 * over);
                        }
                        moved = -1;
                    } else {
                        (high, over) = (ratio, Some(off));
                        if moved == 1 {
                            under *= 0.5;
                        }
                        moved = 1;
                    }
                }
                Err(error @ (SpreadError::Crossing | SpreadError::Turn)) => {
                    refused = error;
                    (high, over) = (ratio, None);
                    moved = 0;
                }
                Err(error) => return Err(error),
            }
            open = false;
            let middle = f64::midpoint(low, high);
            let chord = over.map_or(middle, |over| low - under * (high - low) / (over - under));
            ratio = if chord > low && chord < high {
                chord
            } else {
                middle
            };
        }
    }

    /// The largest ratio at which every slit found can open, and by no
    /// more than a quarter turn, less [`TURN_MARGIN`]. The two points on
    /// either side of a slit ([`Self::open_slits`]) move apart as it
    /// opens, until they are in line with the hinge, |a| + |b| apart. If
    /// they are seen from the hinge under less than a quarter turn
    /// (a·b ≥ 0) the slit opens by a quarter turn before that, and there
    /// they are √(|a|² + |b|² − 2 a×b) apart (cos θ = 0, sin θ = 1). The
    /// slit that gets to its limit at the smallest ratio gets there first.
    fn turn_limit(&self) -> f64 {
        let mut least = f64::INFINITY;
        for slit in &self.slits {
            let (a, b) = (slit.nodes[0] - slit.to.at, slit.nodes[1] - slit.to.at);
            let most = if self.few {
                // As below, where the slit opens by all that few may.
                let square = 1.0 + FEW_TURN_TAN * FEW_TURN_TAN;
                let cos = (1.0 - FEW_TURN_TAN * FEW_TURN_TAN) / square;
                let sin = 2.0 * FEW_TURN_TAN / square;
                (a.length_squared() + b.length_squared()
                    - 2.0 * (a.dot(b) * cos + a.perp_dot(b) * sin))
                    .sqrt()
            } else if a.dot(b) >= 0.0 {
                (a.length_squared() + b.length_squared() - 2.0 * a.perp_dot(b)).sqrt()
            } else {
                a.length() + b.length()
            };
            least = least.min((most / slit.span - 1.0) / slit.gain);
        }
        1.0 + least * (1.0 - TURN_MARGIN)
    }

    /// The angle the slits of the run open by in all, degrees.
    fn turn_deg(&self) -> f64 {
        let turn: f64 = self.slits.iter().map(|slit| opening(slit.half)).sum();
        turn * (180.0 / std::f64::consts::PI)
    }

    /// Says which edges are parts of darts and which are opened.
    fn classify(&mut self, piece: &PatternPiece, curve: u32, rigid: Rigid<'_>) {
        let edges = &piece.edges;
        let count = edges.len();
        self.lip.clear();
        self.lip.resize(count, false);
        // The lips of a dart are the two sides of one arc of the cut, and
        // follow each other on the outline; where a dart branches they
        // nest, like brackets. An edge of the piece itself with no such
        // mate beside it is a seam of the piece with itself (a sleeve
        // closed under the arm): an edge like any other, here.
        if let Some(origin) = edges.iter().position(|e| e.kind != RimKind::Dart) {
            self.stack.clear();
            for k in 1..=count {
                let e = (origin + k) % count;
                if edges[e].kind != RimKind::Dart {
                    self.stack.clear();
                    continue;
                }
                match self.stack.last() {
                    Some(&top) if edges[top as usize].arc == edges[e].arc => {
                        self.stack.pop();
                        self.lip[top as usize] = true;
                        self.lip[e] = true;
                    }
                    _ => self.stack.push(small(e)),
                }
            }
        }
        for &pair in rigid.legs {
            if let Some((enter, span)) = wedge(piece, pair) {
                for k in 0..=span {
                    self.lip[(enter + k) % count] = true;
                }
            }
        }
        self.open.clear();
        self.open
            .extend((0..count).map(|e| opens(piece, curve, rigid, e)));
    }

    /// Whether edge `e` is a side of a seam of the piece with itself along
    /// the line `curve`: an edge of the piece itself that [`Self::classify`]
    /// found no lip of a dart. Never opened and never hinged on: across it
    /// is its own other side.
    fn sewn_to_itself(&self, piece: &PatternPiece, curve: u32, e: usize) -> bool {
        let edge = &piece.edges[e];
        edge.curve == curve && edge.kind == RimKind::Dart && !self.lip[e]
    }

    /// Finds the runs: the opened edges that follow each other with
    /// nothing but darts between them.
    fn find_runs(&mut self, count: usize) {
        self.runs.clear();
        for e in (0..count).filter(|&e| self.open[e]) {
            // The edge before it that is not part of a dart.
            let mut back = (e + count - 1) % count;
            while self.lip[back] && back != e {
                back = (back + count - 1) % count;
            }
            if self.open[back] {
                // Not the first of its run; or alone on the outline.
                continue;
            }
            let mut last = e;
            loop {
                let mut next = (last + 1) % count;
                while self.lip[next] && next != e {
                    next = (next + 1) % count;
                }
                if next == e || !self.open[next] {
                    break;
                }
                last = next;
            }
            self.runs.push([small(e), small(last)]);
        }
    }

    /// Opens every run, each on the outline the one before left.
    fn open_runs(
        &mut self,
        work: &mut PatternPiece,
        ratio: f64,
        rigid: Rigid<'_>,
        on_fold: bool,
    ) -> Result<Spread, SpreadError> {
        let mut done = Spread::default();
        let before = work.contact;
        let opened_len = |piece: &PatternPiece, open: &[bool]| -> f64 {
            (piece.edges.iter().zip(open))
                .filter(|&(_, &open)| open)
                .map(|(edge, _)| edge.len_mm)
                .sum()
        };
        let len_before = opened_len(work, &self.open);
        for r in 0..self.runs.len() {
            let run = self.runs[r];
            self.slit_run(work, run, ratio, rigid)?;
            done.turn_deg += self.fan(work, run, rigid);
            done.slits += small(self.slits.len());
            if !self.rebuild(work, run) {
                return Err(SpreadError::Malformed);
            }
            self.draw_round(work);
            // The rules of the outline, on the points that are returned.
            let contact = contact_of(work, &mut self.hem);
            if before != Contact::Crossing {
                if contact == Contact::Crossing {
                    return Err(SpreadError::Crossing);
                }
                work.contact = contact;
            }
        }
        // A piece on the fold is still on one side of it, and its fold is
        // the line it was.
        if on_fold && !matches!(fold_line(work, rigid.centre), Ok(Some(_))) {
            return Err(SpreadError::Crossing);
        }
        done.added_mm = opened_len(work, &self.open) - len_before;
        Ok(done)
    }

    /// Whether edge `e` can be hinged on.
    fn bends(&self, piece: &PatternPiece, rigid: Rigid<'_>, e: usize) -> bool {
        !self.lip[e] && piece.edges[e].kind != RimKind::Dart && centre_of(rigid, e).is_none()
    }

    /// The first edge of the stretch across from the run and the edge
    /// after its last: what is between the two sides.
    fn stretch_across(&self, piece: &PatternPiece, run: [u32; 2]) -> Option<[usize; 2]> {
        let edges = &piece.edges;
        let count = edges.len();
        let (first, last) = (run[0] as usize, run[1] as usize);
        let next = |e: usize| (e + 1) % count;
        let prev = |e: usize| (e + count - 1) % count;
        // The side after the run: the edges of the line that leaves it.
        let mut side = next(last);
        while self.lip[side] && side != first {
            side = next(side);
        }
        if side == first {
            return None;
        }
        let from = loop {
            let mut e = next(side);
            while self.lip[e] && e != first {
                e = next(e);
            }
            if e == first {
                return None;
            }
            if edges[e].curve != edges[side].curve {
                break next(side);
            }
            side = e;
        };
        // The side before it, back to where the other ends at most.
        let stop = prev(from);
        let mut side = prev(first);
        while self.lip[side] && side != stop {
            side = prev(side);
        }
        if side == stop {
            return None;
        }
        loop {
            let mut e = prev(side);
            while self.lip[e] && e != stop {
                e = prev(e);
            }
            if e == stop {
                return None;
            }
            if edges[e].curve != edges[side].curve {
                return Some([from, side]);
            }
            side = e;
        }
    }

    /// Finds the slits of the run on `piece`, which is not touched: where
    /// each starts and where it hinges, those that can be made, and how
    /// far each opens.
    fn slit_run(
        &mut self,
        piece: &PatternPiece,
        run: [u32; 2],
        ratio: f64,
        rigid: Rigid<'_>,
    ) -> Result<(), SpreadError> {
        self.find_slits(piece, run, rigid)?;
        self.open_slits(ratio)
    }

    /// Finds the slits of the run on `piece`: where each starts and where
    /// it hinges, those that can be made, and the points the edge is
    /// redrawn through. The ratio has no say in it.
    #[allow(clippy::too_many_lines)]
    fn find_slits(
        &mut self,
        piece: &PatternPiece,
        run: [u32; 2],
        rigid: Rigid<'_>,
    ) -> Result<(), SpreadError> {
        let count = piece.edges.len();
        let (first, last) = (run[0] as usize, run[1] as usize);
        self.leg = None;
        if let Some(split) = self.above_leg(piece, run, rigid) {
            return self.slits_above_leg(piece, run, split);
        }
        let [from, until] = self
            .stretch_across(piece, run)
            .ok_or(SpreadError::NoPivot)?;
        // What can be hinged on, in the order of the outline.
        self.across.clear();
        let mut across_len = 0.0;
        let mut e = from;
        while e != until {
            if self.bends(piece, rigid, e) {
                for q in body(piece, e) {
                    let len = segment(piece, q);
                    if len > 0.0 {
                        self.across.push(Across {
                            seg: small(q),
                            edge: small(e),
                            before: across_len,
                            len,
                        });
                        across_len += len;
                    }
                }
            }
            e = (e + 1) % count;
        }
        let stretch = [from, until].map(|e| piece.edges[e].line.start as usize);
        let body_len = |e: usize| body(piece, e).map(|q| segment(piece, q)).sum::<f64>();
        let span = (last + count - first) % count;
        let run_edges = move || (0..=span).map(move |k| (first + k) % count);
        let run_len: f64 = (run_edges().filter(|&e| self.open[e])).map(body_len).sum();
        if self.across.is_empty() || across_len.is_nan() || run_len.is_nan() || run_len <= 0.0 {
            return Err(SpreadError::NoPivot);
        }
        // Where the slits start, and where the normal of the edge there
        // arrives across. The ratio has no say in any of this.
        self.starts.clear();
        self.wants.clear();
        let mut step = f64::INFINITY;
        let mut offset = 0.0;
        for e in run_edges().filter(|&e| self.open[e]) {
            let segments = body(piece, e);
            let len = body_len(e);
            let n = slit_count(len);
            step = step.min(len / f64::from(n));
            if segments.is_empty() {
                return Err(SpreadError::NoPivot);
            }
            let mut here = Walk::new(&segments);
            for j in 0..n {
                // (j + ½) / n of the way along the edge.
                let along = len * f64::from(2 * j + 1) / f64::from(2 * n);
                let (on_segment, reach) = here.to(piece, &segments, along);
                let end = here.end(piece, e, on_segment, reach);
                // Not on an end of the edge.
                let inner = !end.vertex
                    || (end.seg as usize > segments.start && (end.seg as usize) < segments.end);
                // The tangent of the curve the edge stands for: on a
                // parabola it turns evenly from a point to the next.
                let share = if reach > 0.0 { on_segment / reach } else { 0.0 };
                let tangent = tangent_at(piece, &segments, here.q)
                    .lerp(tangent_at(piece, &segments, here.q + 1), share);
                let want = foot(piece, &self.across, stretch, across_len, end.at, tangent);
                // With no normal to follow, the same fraction of the
                // stretch as of the run.
                self.wants
                    .push(want.unwrap_or(across_len * (offset + along) / run_len));
                self.starts.push(Start {
                    from: inner.then_some(end),
                    edge: small(e),
                    along,
                });
            }
            offset += len;
        }
        let fans = settle(&mut self.wants, across_len, &mut self.pool);
        self.fan_out(piece, across_len, fans);
        self.make_slits(piece, across_len, None)?;
        // Hinges that would fall on each other: no stretch to speak of.
        if step * across_len / run_len < HINGE_ROOM_MM {
            return Err(SpreadError::NoPivot);
        }
        Ok(())
    }

    /// The slits of [`Self::starts`] to the hinges of [`Self::wants`], along `total` mm, that can be made. The
    /// leg is after those of the first `parted`.
    fn make_slits(
        &mut self,
        piece: &PatternPiece,
        total: f64,
        parted: Option<usize>,
    ) -> Result<(), SpreadError> {
        self.slits.clear();
        self.drawn.clear();
        self.few = false;
        let mut at = 0;
        while at < self.starts.len() {
            let e = self.starts[at].edge;
            let n = (self.starts[at..].iter())
                .take_while(|start| start.edge == e)
                .count();
            let made_before = self.slits.len();
            for k in at..at + n {
                if parted == Some(k) {
                    self.leg = Some(self.slits.len());
                }
                if let Some(slit) = self.slit_to(piece, total, self.starts[k], self.wants[k]) {
                    self.slits.push(slit);
                }
            }
            let made = small(self.slits.len() - made_before);
            let few = f64::from(made) < SLITS_MIN_SHARE * f64::from(small(n));
            if made == 0 || few && !self.for_fan {
                return Err(SpreadError::NoPivot);
            }
            if few {
                self.few = true;
                self.thread_few(piece, e as usize, made_before, small(n));
            } else {
                self.thread(piece, e as usize, made_before);
            }
            at += n;
        }
        if parted == Some(at) {
            self.leg = Some(self.slits.len());
        }
        Ok(())
    }

    /// Puts in [`Self::across`] what the slits of `run` hinge on above the leg, and returns from which
    /// segment on it is beside the start of the run; `None` with no [`Rigid::rise`], or for a piece all above
    /// the crotch.
    fn above_leg(
        &mut self,
        piece: &PatternPiece,
        run: [u32; 2],
        rigid: Rigid<'_>,
    ) -> Option<usize> {
        let (rise, edges) = (rigid.rise, &piece.edges);
        if rise.is_empty() {
            return None;
        }
        let ring = piece.points.len() - 1;
        let high = |q: usize| rise[piece.rim_at[q % ring] as usize % rise.len()];
        let edge_of = |q: usize| edges.partition_point(|e| e.line.end as usize - 1 <= q);
        let start = edges[run[0] as usize].line.start as usize;
        let end = edges[run[1] as usize].line.end as usize - 1;
        let top = RISE_BEND_SHARE * high(start).min(high(end));
        // A centre goes to its end, under the body; any other line to the height of the crotch.
        let above = |q: usize| {
            let e = edge_of(q);
            centre_of(rigid, e).is_some() || high(q).min(high(q + 1)) >= 0.0
        };
        let count = (start + ring - end) % ring;
        let after = (0..count).take_while(|k| above((end + k) % ring)).count();
        let before = (0..count - after)
            .take_while(|k| above((start + ring - 1 - k) % ring))
            .count();
        if after + before >= count {
            return None;
        }
        self.across.clear();
        let (mut total, mut split) = (0.0, 0);
        for k in (0..after).chain(count - before..count) {
            let q = (end + k) % ring;
            let e = edge_of(q);
            let fold = centre_of(rigid, e) == Some(CentreKind::Fold);
            let rigid = self.lip[e] || fold || edges[e].kind == RimKind::Dart;
            let len = segment(piece, q);
            if rigid || !body(piece, e).contains(&q) || high(q).max(high(q + 1)) > top || len <= 0.0
            {
                continue;
            }
            self.across.push(Across {
                seg: small(q),
                edge: small(e),
                before: total,
                len,
            });
            total += len;
            if k < after {
                split = self.across.len();
            }
        }
        Some(split)
    }

    /// [`Self::find_slits`] with the hinges of [`Self::above_leg`], those from segment `from_start` on
    /// beside the start of the run.
    fn slits_above_leg(
        &mut self,
        piece: &PatternPiece,
        run: [u32; 2],
        from_start: usize,
    ) -> Result<(), SpreadError> {
        let count = piece.edges.len();
        let (first, last) = (run[0] as usize, run[1] as usize);
        let total: f64 = self.across.iter().map(|s| s.len).sum();
        let split: f64 = self.across[from_start..].iter().map(|s| s.len).sum();
        let body_len = |e: usize| body(piece, e).map(|q| segment(piece, q)).sum::<f64>();
        let span = (last + count - first) % count;
        let run_edges = move || (0..=span).map(move |k| (first + k) % count);
        let run_len: f64 = (run_edges().filter(|&e| self.open[e])).map(body_len).sum();
        if !(total > 0.0 && run_len > 0.0) {
            return Err(SpreadError::NoPivot);
        }
        // Where the run is parted: at its middle, or at the dart nearest to it.
        let mut half = 0.5;
        let (mut offset, mut nearest) = (0.0, 0.25);
        for e in run_edges().filter(|&e| self.open[e]) {
            offset += body_len(e) / run_len;
            if (offset - 0.5_f64).abs() < nearest {
                (half, nearest) = (offset, (offset - 0.5).abs());
            }
        }
        if split <= 0.0 {
            half = 0.0;
        } else if split >= total {
            half = 1.0;
        }
        self.starts.clear();
        self.wants.clear();
        let mut parted = 0;
        let mut offset = 0.0;
        for e in run_edges().filter(|&e| self.open[e]) {
            let segments = body(piece, e);
            let len = body_len(e);
            let n = slit_count(len);
            if segments.is_empty() {
                return Err(SpreadError::NoPivot);
            }
            let mut here = Walk::new(&segments);
            for j in 0..n {
                let along = len * f64::from(2 * j + 1) / f64::from(2 * n);
                let (on_segment, reach) = here.to(piece, &segments, along);
                let end = here.end(piece, e, on_segment, reach);
                let inner = !end.vertex
                    || (end.seg as usize > segments.start && (end.seg as usize) < segments.end);
                let share = (offset + along) / run_len;
                self.wants.push(if share < half {
                    parted += 1;
                    split * share / half
                } else {
                    split + (total - split) * (share - half) / (1.0 - half)
                });
                self.starts.push(Start {
                    from: inner.then_some(end),
                    edge: small(e),
                    along,
                });
            }
            offset += len;
        }
        self.climb(piece, total, parted);
        self.make_slits(piece, total, Some(parted))
    }

    /// Rounds the corner of a waist opened above a leg, if it has one ([`RISE_ROUND_MM`]).
    fn draw_round(&self, work: &mut PatternPiece) {
        let Some(leg) = self.leg.filter(|&k| k > 0 && k < self.slits.len()) else {
            return;
        };
        let waist = self.slits[leg].from.edge;
        let own = |slits: &[Slit]| slits.iter().filter(|s| s.from.edge == waist).count();
        let before = own(&self.slits[..leg]);
        if before == 0 {
            // A dart parts them.
            return;
        }
        let segments = body(work, waist as usize);
        let corner = segments.start + before;
        let points = &mut work.points;
        // The arc to `end`, no longer than the round, and its far point.
        let reach = |points: &[DVec2], back: bool| {
            let (mut at, mut len) = (corner, 0.0);
            while len < RISE_ROUND_MM && at != if back { segments.start } else { segments.end } {
                let next = if back { at - 1 } else { at + 1 };
                len += points[at].distance(points[next]);
                at = next;
            }
            (at, len)
        };
        let ((from, up), (to, down)) = (reach(points, true), reach(points, false));
        let (start, tip, end) = (points[from], points[corner], points[to]);
        let (mut last, mut along) = (start, 0.0);
        for (at, point) in (from..to).zip(&mut points[from..to]) {
            along += last.distance(*point);
            last = *point;
            let t = along / (up + down);
            // The two straight sides, and the parabola that touches them at their ends.
            let straight = if at < corner {
                start.lerp(tip, along / up)
            } else {
                tip.lerp(end, (along - up) / down)
            };
            *point += start.lerp(tip, t).lerp(tip.lerp(end, t), t) - straight;
        }
        let edge = &mut work.edges[waist as usize];
        let line = edge.line.start as usize..edge.line.end as usize;
        edge.len_mm = (work.points[line].windows(2))
            .map(|w| w[0].distance(w[1]))
            .sum();
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for point in &work.points {
            (low, high) = (low.min(*point), high.max(*point));
        }
        work.bbox = [low, high];
    }

    /// Moves the hinges above a leg that a slit cannot be made to up their line, towards the run, until
    /// it can: the first `parted` are beside its start.
    fn climb(&mut self, piece: &PatternPiece, total: f64, parted: usize) {
        let count = self.wants.len();
        let room = total / f64::from(small(count));
        let mut cap = f64::INFINITY;
        for k in (0..parted).rev() {
            let (start, want) = (self.starts[k], self.wants[k].min(cap));
            self.wants[k] = want;
            if self.slit_to(piece, total, start, want).is_none()
                && let Some(seen) = self.sight(piece, total, start, [want, 0.5 * room], room)
            {
                self.wants[k] = seen;
                cap = seen;
            }
        }
        let mut floor = f64::NEG_INFINITY;
        for k in parted..count {
            let (start, want) = (self.starts[k], self.wants[k].max(floor));
            self.wants[k] = want;
            let limit = total - 0.5 * room;
            if self.slit_to(piece, total, start, want).is_none()
                && let Some(seen) = self.sight(piece, total, start, [want, limit], room)
            {
                self.wants[k] = seen;
                floor = seen;
            }
        }
        let mut before = f64::NEG_INFINITY;
        for want in &mut self.wants {
            if *want - before < HINGE_ROOM_MM {
                *want = before;
            }
            before = *want;
        }
    }

    /// The slit from `start` to the hinge `want` mm along the stretch
    /// across, of `total` mm, from its end beside the start of the run:
    /// `None` if it cannot be made.
    fn slit_to(&self, piece: &PatternPiece, total: f64, start: Start, want: f64) -> Option<Slit> {
        let ring = piece.points.len() - 1;
        let from = start.from?;
        // The outline runs back along the stretch across.
        let to = self.hinge(piece, ring, total - want)?;
        let slit = Slit {
            from,
            to,
            len: from.at.distance(to.at),
            along: start.along,
            nodes: [from.at; 2],
            span: 0.0,
            gain: 1.0,
            half: 0.0,
            cos: 1.0,
            sin: 0.0,
        };
        (slit.len >= SLIT_MIN_MM && clear(piece, &slit)).then_some(slit)
    }

    /// The hinge nearest to `want` that a slit from `start` can be made
    /// to, looking from there towards `limit`: first by steps that double
    /// from `room`, then by halves between the last place that cannot and
    /// the first that can, [`SIGHT_STEPS`] times.
    fn sight(
        &self,
        piece: &PatternPiece,
        total: f64,
        start: Start,
        [want, limit]: [f64; 2],
        room: f64,
    ) -> Option<f64> {
        let towards = if limit < want { -1.0 } else { 1.0 };
        let (mut blocked, mut step) = (want, room);
        let mut seen = loop {
            let at = want + towards * step;
            // Whether it is past the limit.
            if (limit - at) * towards <= 0.0 {
                self.slit_to(piece, total, start, limit)?;
                break limit;
            }
            if !(step > 0.0 && step.is_finite()) {
                return None;
            }
            if self.slit_to(piece, total, start, at).is_some() {
                break at;
            }
            (blocked, step) = (at, 2.0 * step);
        };
        for _ in 0..SIGHT_STEPS {
            let middle = f64::midpoint(blocked, seen);
            if self.slit_to(piece, total, start, middle).is_some() {
                seen = middle;
            } else {
                blocked = middle;
            }
        }
        Some(seen)
    }

    /// Moves the fans at the two ends of the stretch across, of `total`
    /// mm, where their slits can be made: the slits of a fan (`fans`: how
    /// many at either end, [`settle`]) are hinged beside a corner of the
    /// piece, and the side that leaves the corner may be in the way of
    /// those that come from furthest (a side seam that curves in under
    /// the waist). The hinge of a fan is then the place nearest to the
    /// corner that all of them reach, and the slits after it in the order
    /// of the run are hinged no nearer to the corner than that. Then
    /// hinges too close to tell apart are made one.
    fn fan_out(&mut self, piece: &PatternPiece, total: f64, [head, tail]: [usize; 2]) {
        let count = self.wants.len();
        let room = total / f64::from(small(count));
        let (low, high) = (0.5 * room, total - 0.5 * room);
        // The fan at the end of the run, from its last slit back.
        let mut cap = f64::INFINITY;
        for k in (0..count).rev() {
            let fan = k >= count - tail;
            if self.wants[k] > cap {
                self.wants[k] = cap;
            } else if !fan {
                break;
            }
            let (start, want) = (self.starts[k], self.wants[k]);
            if fan
                && start.from.is_some()
                && self.slit_to(piece, total, start, want).is_none()
                && let Some(seen) = self.sight(piece, total, start, [want, low], room)
            {
                self.wants[k] = seen;
                cap = seen;
            }
        }
        // The fan at its start, from its first slit on.
        let mut floor = f64::NEG_INFINITY;
        for k in 0..count {
            let fan = k < head;
            if self.wants[k] < floor {
                self.wants[k] = floor;
            } else if !fan {
                break;
            }
            let (start, want) = (self.starts[k], self.wants[k]);
            if fan
                && start.from.is_some()
                && self.slit_to(piece, total, start, want).is_none()
                && let Some(seen) = self.sight(piece, total, start, [want, high], room)
            {
                self.wants[k] = seen;
                floor = seen;
            }
        }
        let mut before = f64::NEG_INFINITY;
        for want in &mut self.wants {
            // Too close to tell apart: the same hinge.
            if *want - before < HINGE_ROOM_MM {
                *want = before;
            }
            before = *want;
        }
    }

    /// Says through which points edge `e` is redrawn once its slits, those
    /// from `at` on, are open: its two ends and, between two slits that
    /// follow each other, the point half way along the edge. Each is a
    /// point of the part it is on, and goes with it.
    fn thread(&mut self, piece: &PatternPiece, e: usize, at: usize) {
        let segments = body(piece, e);
        let len: f64 = segments.clone().map(|q| segment(piece, q)).sum();
        let gain = piece.edges[e].len_mm / len;
        let made = self.slits.len() - at;
        let mut walk = Walk::new(&segments);
        let mut node = piece.points[segments.start];
        let mut reached = 0.0;
        for k in at..at + made {
            let (next, rim, along) = if k + 1 == at + made {
                (piece.points[segments.end], piece.rim_at[segments.end], len)
            } else {
                let along = f64::midpoint(self.slits[k].along, self.slits[k + 1].along);
                let (on_segment, reach) = walk.to(piece, &segments, along);
                let end = walk.end(piece, e, on_segment, reach);
                let rim = if end.vertex {
                    piece.rim_at[end.seg as usize]
                } else {
                    rim_between(piece, e, end.seg as usize, end.share)
                };
                // Where the point is along the edge, not where it was
                // asked for: one moved to a point of the outline is at
                // that point. Else the edge between two points is taken
                // shorter than they are apart, and at a ratio a hair
                // above 1 has no opening (M3 review D, m1).
                let along = if !end.vertex {
                    along
                } else if end.seg as usize == walk.q {
                    walk.before
                } else {
                    walk.before + reach
                };
                (end.at, rim, along)
            };
            let slit = &mut self.slits[k];
            slit.nodes = [node, next];
            slit.span = along - reached;
            slit.gain = gain;
            (node, reached) = (next, along);
            if k + 1 < at + made {
                let part = small(k + 1);
                self.drawn.push(Drawn {
                    edge: small(e),
                    part,
                    at: next,
                    rim,
                });
            }
        }
    }

    /// [`Self::thread`] for an edge with few of its `n` slits, those from
    /// `at` on: each opens between the two points half a step to either side
    /// of it, one point for two slits that follow each other, and by as much
    /// more as makes the whole edge gain what it is asked for. Between two
    /// such points with no slit the edge keeps the points it had.
    fn thread_few(&mut self, piece: &PatternPiece, e: usize, at: usize, n: u32) {
        let segments = body(piece, e);
        let len: f64 = segments.clone().map(|q| segment(piece, q)).sum();
        let step = len / f64::from(n);
        let made = small(self.slits.len() - at);
        let gain = piece.edges[e].len_mm / (step * f64::from(made));
        let mut walk = Walk::new(&segments);
        // How far the edge is drawn: mm along it, and the next of its points.
        let (mut reached, mut next) = (0.0, segments.start + 1);
        let mut node = piece.points[segments.start];
        for k in at..self.slits.len() {
            let middle = self.slits[k].along;
            let mut ends = [reached; 2];
            for (side, along) in [middle - 0.5 * step, middle + 0.5 * step]
                .into_iter()
                .enumerate()
            {
                let part = small(k + side);
                // On an end of the edge, or where the slit before it ends.
                if along - reached > 0.25 * step {
                    if len - along < 0.25 * step {
                        node = piece.points[segments.end];
                        (reached, next) = (len, segments.end);
                    } else {
                        let (on_segment, reach) = walk.to(piece, &segments, along);
                        let end = walk.end(piece, e, on_segment, reach);
                        let seg = end.seg as usize;
                        if side == 0 {
                            self.keep(piece, e, next..seg + usize::from(!end.vertex), part);
                        }
                        let rim = if end.vertex {
                            piece.rim_at[seg]
                        } else {
                            rim_between(piece, e, seg, end.share)
                        };
                        node = end.at;
                        self.drawn.push(Drawn {
                            edge: small(e),
                            part,
                            at: node,
                            rim,
                        });
                        // Where it is, not where it was asked for, as in
                        // `thread`.
                        reached = if !end.vertex {
                            along
                        } else if seg == walk.q {
                            walk.before
                        } else {
                            walk.before + reach
                        };
                        next = seg + 1;
                    }
                }
                self.slits[k].nodes[side] = node;
                ends[side] = reached;
            }
            let span = ends[1] - ends[0];
            self.slits[k].span = span;
            self.slits[k].gain = gain * step / span;
        }
        self.keep(piece, e, next..segments.end, small(self.slits.len()));
    }

    /// The points `range` of edge `e`, drawn as they are on part `part`.
    fn keep(&mut self, piece: &PatternPiece, e: usize, range: Range<usize>, part: u32) {
        self.drawn.extend(range.map(|q| Drawn {
            edge: small(e),
            part,
            at: piece.points[q],
            rim: piece.rim_at[q],
        }));
    }

    /// Says how far each slit found on `piece` opens at `ratio`: so far
    /// that the two points the edge is redrawn through on either side of
    /// it are as far from each other as the edge between them was long,
    /// times the ratio. So the edge as it is redrawn is gathered evenly,
    /// and measures the ratio times what it did.
    fn open_slits(&mut self, ratio: f64) -> Result<(), SpreadError> {
        let widest = if self.few { FEW_TURN_TAN } else { 1.0 };
        for slit in &mut self.slits {
            let stretch = 1.0 + (ratio - 1.0) * slit.gain;
            if stretch.is_nan() || stretch <= 1.0 {
                return Err(SpreadError::Malformed);
            }
            // With `a` and `b` the two points seen from the hinge and `M`
            // the turn by θ of `Turn`, the distance wanted is
            // |a − M b|² = |a|² + |b|² − 2 (a·b) cos θ − 2 (a×b) sin θ.
            // In τ = tan(θ/2), cos θ = (1 − τ²) / (1 + τ²) and
            // sin θ = 2τ / (1 + τ²), it is a quadratic equation:
            // (|a + b|² − w²) τ² − 4 (a×b) τ − (w² − |a − b|²) = 0,
            // whose smaller root above 0 is the opening. No trigonometry.
            let (a, b) = (slit.nodes[0] - slit.to.at, slit.nodes[1] - slit.to.at);
            let want = stretch * slit.span;
            let cross = a.perp_dot(b);
            let sum = (a + b).length_squared() - want * want;
            let gap = want * want - (a - b).length_squared();
            let root = (4.0 * cross * cross + sum * gap).sqrt();
            // The form that does not cancel: seen from the hinge the edge
            // runs the way that makes `cross` negative.
            let tan = if cross <= 0.0 {
                gap / (root - 2.0 * cross)
            } else {
                (2.0 * cross + root) / sum
            };
            // Half a quarter turn at the most, or what few may. The two points are never
            // further apart than |a| + |b|: a slit too short for the
            // distance wanted has no root.
            if !(0.0..=widest).contains(&tan) {
                return Err(SpreadError::Turn);
            }
            let square = 1.0 + tan * tan;
            slit.half = tan / square.sqrt();
            slit.cos = (1.0 - tan * tan) / square;
            slit.sin = 2.0 * tan / square;
        }
        Ok(())
    }

    /// The hinge at `target` mm along the stretch across, if there can be
    /// one there: on a segment, or on a point between two segments that
    /// both can be hinged on.
    fn hinge(&self, piece: &PatternPiece, ring: usize, target: f64) -> Option<End> {
        let points = &piece.points;
        let k = (self.across)
            .partition_point(|s| s.before + s.len <= target)
            .min(self.across.len() - 1);
        let here = self.across[k];
        let seg = here.seg as usize;
        let on_segment = (target - here.before).clamp(0.0, here.len);
        if on_segment <= SLIT_SNAP_MM {
            let joined = k > 0 && (self.across[k - 1].seg as usize + 1) % ring == seg;
            joined.then(|| End {
                seg: here.seg,
                vertex: true,
                edge: here.edge,
                share: 0.0,
                at: points[seg],
            })
        } else if here.len - on_segment <= SLIT_SNAP_MM {
            let next = (seg + 1) % ring;
            let joined = self
                .across
                .get(k + 1)
                .is_some_and(|s| s.seg as usize == next);
            joined.then(|| End {
                seg: small(next),
                vertex: true,
                edge: here.edge,
                share: 0.0,
                at: points[next],
            })
        } else {
            let share = on_segment / here.len;
            Some(End {
                seg: here.seg,
                vertex: false,
                edge: here.edge,
                share,
                at: between(points[seg], points[seg + 1], share),
            })
        }
    }

    /// Works out how every part moves: the one that stays still, and the
    /// others turned about the hinges from that one outwards. Returns the
    /// angle the run is opened by, degrees.
    fn fan(&mut self, piece: &PatternPiece, run: [u32; 2], rigid: Rigid<'_>) -> f64 {
        let count = piece.edges.len();
        let slits = self.slits.len();
        // Part `k` is between slit `k` and slit `k + 1`, counted from 1:
        // part 0 has the side before the run, the last the side after it.
        // Along the stretch across the outline runs back, from the last
        // part to part 0.
        let after = |e: usize| (e + count - run[0] as usize) % count;
        let part_of = |e: usize| {
            if after(e) <= after(run[1] as usize) {
                (self.slits.iter())
                    .filter(|s| after(s.from.edge as usize) < after(e))
                    .count()
            } else {
                (self.slits.iter())
                    .filter(|s| after(s.to.edge as usize) > after(e))
                    .count()
            }
        };
        let kind = |e: usize| centre_of(rigid, e);
        let still = (0..count)
            .find(|&e| kind(e) == Some(CentreKind::Fold))
            .or_else(|| (0..count).find(|&e| kind(e).is_some()))
            .map_or(slits / 2, part_of);
        let still = self.leg.unwrap_or(still);
        self.turns.clear();
        self.turns.resize(slits + 1, Turn::STILL);
        for k in still + 1..=slits {
            let slit = self.slits[k - 1];
            self.turns[k] = self.turns[k - 1].after(slit.cos, slit.sin, slit.to.at);
        }
        for k in (1..=still).rev() {
            let slit = self.slits[k - 1];
            self.turns[k - 1] = self.turns[k].after(slit.cos, -slit.sin, slit.to.at);
        }
        self.still = still;
        self.turn_deg()
    }

    /// Adds a point of the new outline.
    fn push(&mut self, point: DVec2, rim: u32) -> u32 {
        self.points.push(point);
        self.rim_at.push(rim);
        small(self.points.len() - 1)
    }

    /// Writes the opened outline into `work`: points, rim vertices, where
    /// every edge starts, the lengths of the opened edges, welds, box,
    /// label and grain line.
    ///
    /// `false`, with `work` as it was, if the slits are not in the order
    /// of the outline: never, for slits found by [`Self::slit_run`].
    #[allow(clippy::too_many_lines)]
    fn rebuild(&mut self, work: &mut PatternPiece, run: [u32; 2]) -> bool {
        let ring = work.points.len() - 1;
        let slits = self.slits.len();
        let still = self.still;
        // Where the label is: the last part it is beyond the slit of.
        let (mut low, mut high) = (0, slits);
        while low < high {
            let middle = (low + high).div_ceil(2);
            if beyond(&work.points, &self.slits[middle - 1], work.label_at) {
                low = middle;
            } else {
                high = middle - 1;
            }
        }
        let label = self.turns[low].apply(work.label_at);

        // Round the ring from the start of the run: along the run a slit
        // takes to the next part, along the stretch across a hinge takes
        // back to the one before.
        self.points.clear();
        self.rim_at.clear();
        self.at.clear();
        self.at.resize(ring, NONE);
        let origin = work.edges[run[0] as usize].line.start as usize;
        let mut part = 0;
        let (mut made, mut drawn) = (0, 0);
        let mut left = slits;
        let mut i = 0;
        while i < ring {
            let q = (origin + i) % ring;
            let (point, rim) = (work.points[q], work.rim_at[q]);
            let ends =
                |slit: &Slit, vertex: bool| slit.to.vertex == vertex && slit.to.seg as usize == q;
            // The point itself, and the slits hinged on it: a hinge is a
            // point of every part it is between, and goes where the one
            // nearest to the still part takes it, so that the still part
            // has it where it was.
            let mut low = part;
            while left > 0 && low > 0 && ends(&self.slits[left - 1], true) {
                low -= 1;
                left -= 1;
            }
            self.at[q] = self.push(self.turns[still.clamp(low, part)].apply(point), rim);
            part = low;
            // The body of an opened edge that starts there: the edge is
            // redrawn from here through one point of every part between
            // two of its slits, to its other end.
            if made < slits && part < slits {
                let e = self.slits[made].from.edge;
                let segments = body(work, e as usize);
                if segments.start == q {
                    let of_edge = self.slits[made..]
                        .iter()
                        .take_while(|slit| slit.from.edge == e)
                        .count();
                    while let Some(&point) = self.drawn.get(drawn).filter(|d| d.edge == e) {
                        self.push(self.turns[point.part as usize].apply(point.at), point.rim);
                        drawn += 1;
                    }
                    (part, made) = (part + of_edge, made + of_edge);
                    i += segments.end - q;
                    continue;
                }
            }
            // The hinges along the segment that starts there, those at one
            // place as one point.
            while left > 0 && part > 0 && ends(&self.slits[left - 1], false) {
                let end = self.slits[left - 1].to;
                let mut low = part;
                while left > 0
                    && low > 0
                    && ends(&self.slits[left - 1], false)
                    && self.slits[left - 1].to.share.to_bits() == end.share.to_bits()
                {
                    low -= 1;
                    left -= 1;
                }
                let rim = rim_between(work, end.edge as usize, q, end.share);
                self.push(self.turns[still.clamp(low, part)].apply(end.at), rim);
                part = low;
            }
            i += 1;
        }
        if part != 0 || made != slits || left != 0 {
            return false;
        }

        // Back to the order of the outline: its first point first.
        let count = self.points.len();
        let turn = self.at[0] as usize % count;
        self.points.rotate_left(turn);
        self.rim_at.rotate_left(turn);
        let moved = |at: u32| small((at as usize + count - turn) % count);
        let closing = self.points[0];
        self.push(closing, work.rim_at[ring]);
        self.first.clear();
        (self.first).extend(
            work.edges
                .iter()
                .map(|e| moved(self.at[e.line.start as usize])),
        );
        self.first.push(small(count));
        for weld in &mut work.welds {
            let (a, b) = (
                moved(self.at[weld[0] as usize]),
                moved(self.at[weld[1] as usize]),
            );
            *weld = [a.min(b), a.max(b)];
        }
        work.welds.sort_unstable();
        // Copied, not swapped: every buffer keeps its part, and has grown
        // to it once and for all.
        work.points.clear();
        work.points.extend_from_slice(&self.points);
        work.rim_at.clear();
        work.rim_at.extend_from_slice(&self.rim_at);
        let points = &work.points;
        let edges = work.edges.len();
        let (first, last) = (run[0] as usize, run[1] as usize);
        for (e, edge) in work.edges.iter_mut().enumerate() {
            edge.line = self.first[e]..self.first[e + 1] + 1;
            let in_run = (e + edges - first) % edges <= (last + edges - first) % edges;
            if in_run && self.open[e] {
                // What is measured is what is printed.
                edge.len_mm = points[edge.line.start as usize..edge.line.end as usize]
                    .windows(2)
                    .map(|w| w[0].distance(w[1]))
                    .sum();
            }
        }
        let mut low = DVec2::INFINITY;
        let mut high = DVec2::NEG_INFINITY;
        for point in points {
            low = low.min(*point);
            high = high.max(*point);
        }
        work.bbox = [low, high];
        // The label rides on its part; the room it has is measured again.
        let (clearance, inside) = room(points, label);
        work.label_at = label;
        work.label_room_mm = if inside { clearance } else { 0.0 };
        grain(work);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Putting in order leaves what is in order, shares a place among
    /// those that are not, and keeps the gap asked for.
    #[test]
    fn values_out_of_order_share_their_mean() {
        let mut pool = Vec::new();
        let mut same = [1.0, 2.5, 2.5, 7.0];
        in_order(&mut same, 0.0, &mut pool);
        assert_eq!(same, [1.0, 2.5, 2.5, 7.0]);
        let mut crossed = [0.0, 3.0, 1.0, 2.0, 9.0];
        in_order(&mut crossed, 0.0, &mut pool);
        assert_eq!(crossed, [0.0, 2.0, 2.0, 2.0, 9.0]);
        // All at one place, a gap of 1: about that place, 1 apart.
        let mut heap = [4.0; 5];
        in_order(&mut heap, 1.0, &mut pool);
        assert_eq!(heap, [2.0, 3.0, 4.0, 5.0, 6.0]);
        // Far enough apart already.
        let mut apart = [0.0, 1.5, 4.0];
        in_order(&mut apart, 1.0, &mut pool);
        assert_eq!(apart, [0.0, 1.5, 4.0]);
        let mut none: [f64; 0] = [];
        in_order(&mut none, 1.0, &mut pool);
    }

    /// The feet of the normals become hinges: as they are where they
    /// arrive in order and no closer than evenly; a fan at an end of the
    /// stretch for those that pass beside it; the same fraction of the
    /// stretch as of the run where they all cross.
    #[test]
    fn the_feet_of_the_normals_settle_into_hinges() {
        let mut pool = Vec::new();
        // Ten slits on a stretch of 100: 10 each, the first and the last 5
        // from its ends, where a fan would be.
        let even: Vec<f64> = (0..10).map(|j| 5.0 + 10.0 * f64::from(j)).collect();
        let mut feet = even.clone();
        assert_eq!(settle(&mut feet, 100.0, &mut pool), [1, 1]);
        assert_eq!(feet, even);
        // Square under a waist half as long as the hem: every other slit
        // passes beside it, a fan at its end.
        let mut feet: Vec<f64> = (0..10).map(|j| 10.0 + 20.0 * f64::from(j)).collect();
        assert_eq!(settle(&mut feet, 100.0, &mut pool), [0, 5]);
        assert_eq!(feet[..5], [10.0, 30.0, 50.0, 70.0, 90.0]);
        assert_eq!(feet[5..], [95.0; 5]);
        // And at its start.
        let mut feet: Vec<f64> = (0..10).map(|j| -90.0 + 20.0 * f64::from(j)).collect();
        assert_eq!(settle(&mut feet, 100.0, &mut pool), [5, 0]);
        assert_eq!(feet[..5], [5.0; 5]);
        assert_eq!(feet[5..], [10.0, 30.0, 50.0, 70.0, 90.0]);
        // A sleeve head: the normals of one half arrive beyond those of
        // the other. The same fraction of the stretch as of the run.
        let mut feet: Vec<f64> = (0..10).map(|j| 95.0 - 10.0 * f64::from(j)).collect();
        assert_eq!(settle(&mut feet, 100.0, &mut pool), [0, 0]);
        for (hinge, same) in feet.iter().zip(&even) {
            assert!((hinge - same).abs() < 1e-12, "{feet:?}");
        }
        // Two normals that cross where the others do not: those two no
        // closer than evenly, about where they arrive.
        let mut feet = [30.0, 150.0, 140.0, 250.0, 270.0];
        assert_eq!(settle(&mut feet, 300.0, &mut pool), [1, 1]);
        assert_eq!(feet, [30.0, 115.0, 175.0, 250.0, 270.0]);
    }

    /// The arctangent written by hand is that of the library, all the way
    /// round and at the ends of every eighth of a turn.
    #[test]
    fn the_angle_between_two_chords_is_the_arctangent() {
        let mut worst: f64 = 0.0;
        let from = DVec2::new(0.3, 1.7);
        for k in -7200..=7200 {
            let angle = f64::from(k) / 20.0;
            let (sin, cos) = angle.to_radians().sin_cos();
            // `M` of `Turn`, by `angle`.
            let to = 2.5 * DVec2::new(cos * from.x + sin * from.y, cos * from.y - sin * from.x);
            let wrapped = (angle + 180.0).rem_euclid(360.0) - 180.0;
            let off = (turned_deg(from, to) - wrapped).abs();
            worst = worst.max(off.min(360.0 - off));
        }
        assert!(worst < 1e-12, "off by {worst} degrees");
        let (x, y) = (DVec2::X, DVec2::Y);
        for (to, by) in [(y, 0.0), (x, 90.0), (-y, 180.0), (-x, -90.0)] {
            assert_eq!(turned_deg(y, to).to_bits(), f64::to_bits(by), "{to}");
        }
        // No length, no angle.
        assert_eq!(turned_deg(DVec2::ZERO, y).to_bits(), 0.0_f64.to_bits());
        assert_eq!(turned_deg(y, DVec2::ZERO).to_bits(), 0.0_f64.to_bits());
        assert_eq!(
            turned_deg(y, DVec2::splat(f64::NAN)).to_bits(),
            0.0_f64.to_bits()
        );
        assert_eq!(
            turned_deg(y, DVec2::splat(f64::INFINITY)).to_bits(),
            0.0_f64.to_bits()
        );
    }
}
