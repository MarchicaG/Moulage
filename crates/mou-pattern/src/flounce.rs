//! The rings of a cascading flounce (M8, `docs/plans/M8-volant.md`, T1).
//!
//! A flounce is cut as open rings: the inner edge of a ring is sewn to the
//! garment and laid straight there, the outer one is longer and falls in
//! waves. [`flounce`] says how many rings a line needs and how much of a turn
//! each is; [`FlouncePiece::outline`] draws them.
//!
//! # Along the flounce
//!
//! `s` runs along the line the flounce is sewn to, in mm, as that of a band
//! ([`crate::band`]): from left to right as one looks at the garment from
//! outside **with the flounce above the line** and the garment below it. For
//! a flounce that hangs from a hem that is with the garment upside down; with
//! the garment upright, `s` runs from right to left. The stretches of
//! [`FlounceInput`] are in that order. In the other order every notch would be
//! on the wrong side.
//!
//! # The numbers
//!
//! Two arcs of the same angle are as long as their radii, so the outer edge
//! is `(r + w) / r` times the inner one, `w` being the depth: a fullness `f`
//! asks for the inner radius
//!
//! `r = w / (f − 1)`.
//!
//! Below [`FLOUNCE_RADIUS_MIN_MM`] the inner margin cannot be sewn: the radius
//! stays there and the fullness is what it gives, `1 + w / r`
//! ([`FlouncePiece::fullness`]).
//!
//! **How much of a turn a ring can be.** Let `a` be the margin of the two
//! straight cuts, `b` that of the inner edge. The margins of the two cuts face
//! each other across the gap of the ring, and are nearest at their inner end,
//! which is not on the seam line but at the bottom of the inner margin: a
//! point `x = r − b` along the cut and `a` across it. It is in the direction
//! `atan(a / x)` from the cut, at `d = √(x² + a²)` from the centre. For it to
//! stay `c` clear of the middle of the gap ([`FLOUNCE_GAP_MM`] between the two
//! margins is `2c`) half the gap is
//!
//! `g = atan(a / x) + asin(c / d)`, and the ring turns by `2π − 2g` at most.
//!
//! (The plan had `g = (a + c) / r`, measured on the seam line: with `r` = 35
//! the two margins overlapped by 2 mm, and the ring could not be cut.)
//!
//! **The sheet.** The ring with its margins has to fit in
//! [`FlounceInput::sheet_mm`], upright or turned a quarter, as the layout of
//! the sheets does. Its box only grows with the angle, so the largest one
//! that fits is found by bisection. The full ring is `2 (r + w + 5)` wide, but
//! a ring that is too large for the sheet may fit with a part of a turn that
//! is more than half.
//!
//! # Lengths
//!
//! What is printed and sewn is a polyline, and a chord is shorter than its
//! arc. So a stretch of `m` mm is `k` chords of exactly `m / k` mm, each with
//! its two ends on the circle: it turns by `2 k asin(m / 2kr)`, a little more
//! than `m / r` (by a ten-thousandth). The inner edge of every stretch is as
//! long as asked but for rounding, and the ends of the stretches are vertices.
//!
//! # Rings
//!
//! All as long as each other but for [`FLOUNCE_SNAP_MM`]: a joint nearer than
//! that to a seam of the garment is on the seam, or there would be an edge
//! shorter than a stitch between the two. They have one shape, but **not the
//! same notches**, since the seams of the garment fall elsewhere on each: they
//! are different pieces to print, not one to cut `n` times.
//!
//! # A tapered end
//!
//! A free end cut square lies flat on the garment, a flap with its corner in
//! the air. Where the line ends inside the garment the flounce is born from the
//! seam instead ([`FlounceInput::tapered`]): at `s` mm from that end it is
//!
//! `w · t (2 − t)` deep, `t = s / T`,
//!
//! and `w` from `T` on. The parabola gets to the full depth with no corner, and
//! leaves the seam line at the angle `atan(2w / T)`: 45° for `T = 2w`
//! ([`FLOUNCE_TAPER`]), so there is no thin point, that nobody could hem. (One
//! that starts along the seam too, as a cubic does, is less than 5 mm deep for
//! the first 28 of 160.) The margin of the inner edge is whole up to the point
//! and goes past it, so the rolled hem runs on into it and is caught.
//!
//! In a ring too short for that `T` is shorter ([`FlouncePart::taper_mm`]):
//! at a joint both rings are at their full depth, and the two cuts match.
//!
//! The curve takes the place of the straight cut: the outline has the same
//! edges in the same order, with the same margins.
//!
//! The outline is a simple polygon by construction: two arcs about one centre
//! and two rays, or two curves whose distance from the centre only grows as
//! they turn, less than a full turn. `tests/flounce_props.rs` checks it, and
//! that the margins do not overlap, with the exact predicate.
//!
//! No allocation once the buffers have grown; the same input gives the same
//! bytes.

use std::f64::consts::{FRAC_PI_2, PI};
use std::ops::Range;

use glam::DVec2;

use crate::outline::{Contact, GRAIN_INSET_MM, PatternEdge, PatternPiece};
use crate::piece::{NO_ARC, RimKind};
use crate::pocket::{length, small};

/// How deep a flounce may be, mm.
pub const FLOUNCE_DEPTH_MIN_MM: f64 = 50.0;
/// See [`FLOUNCE_DEPTH_MIN_MM`].
pub const FLOUNCE_DEPTH_MAX_MM: f64 = 150.0;

/// How many times longer than the inner edge the outer one may be asked.
pub const FLOUNCE_FULLNESS_MIN: f64 = 1.5;
/// See [`FLOUNCE_FULLNESS_MIN`].
pub const FLOUNCE_FULLNESS_MAX: f64 = 3.0;

/// The least inner radius, mm: with less, the inner margin is not sewn.
pub const FLOUNCE_RADIUS_MIN_MM: f64 = 35.0;

/// The margin of the inner edge, mm.
pub const FLOUNCE_INNER_MARGIN_MM: f64 = 10.0;

/// The margin of a straight cut that is sewn to another, mm.
pub const FLOUNCE_CUT_MARGIN_MM: f64 = 10.0;

/// The margin that is rolled: of the outer edge and of the free ends, mm.
pub const FLOUNCE_HEM_MM: f64 = 5.0;

/// Between the margins of the two cuts of a ring, on the paper, mm: scissors
/// go through.
pub const FLOUNCE_GAP_MM: f64 = 4.0;

/// The shortest line a flounce is sewn to, mm.
pub const FLOUNCE_LEN_MIN_MM: f64 = 150.0;

/// The longest, mm: more than any hem of the reference garments three times
/// over.
pub const FLOUNCE_LEN_MAX_MM: f64 = 10_000.0;

/// Where a flounce needs more than one ring, none may be shorter than this, mm.
pub const FLOUNCE_PART_MIN_MM: f64 = 100.0;

/// The most a notch is from the next, mm.
pub const FLOUNCE_NOTCH_MM: f64 = 100.0;

/// A joint within this of a seam of the garment is on it, mm.
pub const FLOUNCE_SNAP_MM: f64 = 1.0;

/// No notch between two seams is nearer than this to a joint, mm: the joint
/// is a mark already.
pub const FLOUNCE_NOTCH_CLEAR_MM: f64 = 15.0;

/// The most a chord of the outer edge is from its arc, mm; one of the inner
/// edge, less.
pub const FLOUNCE_CHORD_MM: f64 = 0.05;
/// A joint this near to a seam of the line is on it, mm: far more than the rounding of a length, far less
/// than an edge.
const ON_SEAM_MM: f64 = 1e-6;

/// The most the inner edge between two cuts of its margin may be from a
/// straight line, mm: [`FlouncePiece::snip_step_mm`].
pub const FLOUNCE_SNIP_SAG_MM: f64 = 0.5;

/// The cuts of the inner margin are no farther apart than this, mm.
pub const FLOUNCE_SNIP_MAX_MM: f64 = 20.0;

/// The cuts of the inner margin are at whole multiples of this, mm.
const SNIP_ROUND_MM: f64 = 5.0;

/// How long the taper of an end is along the line, in depths of the flounce. See
/// "A tapered end" in the [module docs](self).
pub const FLOUNCE_TAPER: f64 = 2.0;

/// How much of the inner edge of a ring the tapers leave at the full depth, mm;
/// of a ring shorter than twice this, half.
pub const FLOUNCE_TAPER_CLEAR_MM: f64 = 30.0;

/// Kept free on the sheet for what the chords add to the box, mm.
const SHEET_SLACK_MM: f64 = 0.1;

/// Halvings of the angle that fits the sheet: a turn to `10⁻¹⁵`.
const HALVINGS: u32 = 50;

/// "No curve" in the edges of [`FlouncePiece::outline`].
const NO_CURVE: u32 = u32::MAX;

/// What [`flounce`] reads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlounceInput<'a> {
    /// The line the flounce is sewn to, **as sewn**, one length for each edge
    /// of the garment on it, mm. For the order, see "Along the flounce" in the
    /// [module docs](self).
    pub stretches_mm: &'a [f64],
    /// Whether the line closes: then the two ends of the flounce are sewn to
    /// each other, otherwise they are free.
    pub closed: bool,
    /// Whether the flounce grows from nothing at the start of the line and at
    /// its end, instead of being cut square there: see "A tapered end" in the
    /// [module docs](self). Not read if the line closes.
    pub tapered: [bool; 2],
    /// From the seam line to the outer edge, mm.
    pub depth_mm: f64,
    /// Outer edge over inner edge.
    pub fullness: f64,
    /// The room for one ring with its margins, mm: the printable part of a
    /// sheet less what the layout keeps clear.
    pub sheet_mm: DVec2,
}

/// Why there is no flounce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FlounceError {
    /// The depth, the fullness or the sheet is out of range.
    #[error("the depth or the fullness of the flounce is out of range")]
    Spec,
    /// There is no line, or a stretch of it has no length.
    #[error("the line of the flounce has no length")]
    NoLength,
    /// Below [`FLOUNCE_LEN_MIN_MM`].
    #[error("the line is too short for a flounce")]
    TooShort,
    /// Above [`FLOUNCE_LEN_MAX_MM`].
    #[error("the line is too long for a flounce")]
    TooLong,
    /// The sheet is too small for a ring worth sewing.
    #[error("no ring of the flounce fits on the sheet")]
    DoesNotFit,
}

/// A point of the line on the garment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlounceOrigin {
    /// Index into [`FlounceInput::stretches_mm`].
    pub stretch: u32,
    /// From the start of that stretch, mm as sewn. On an edge that is
    /// gathered the point is at the same share of its length.
    pub along_mm: f64,
}

/// What a notch of the flounce meets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlounceMark {
    /// Where the line starts or ends; if it closes, where its ends meet.
    End,
    /// Where two stretches meet: a seam of the garment.
    Seam,
    /// A joint of two rings inside a stretch. The garment needs a mark there.
    Joint,
    /// A point between two seams. The garment needs a mark there.
    Between,
}

/// A notch on the inner edge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlounceNotch {
    /// From the start of the inner edge of its ring, mm.
    pub at_mm: f64,
    pub mark: FlounceMark,
    /// It is an end of the inner edge, a corner: the garment and the ring
    /// meet there, but there is no notch to draw.
    pub corner: bool,
    /// The point of the garment that goes there, on the stretch before it and
    /// on the one after: the same twice inside a stretch.
    pub origins: [FlounceOrigin; 2],
}

/// A ring.
#[derive(Debug, Clone, PartialEq)]
pub struct FlouncePart {
    /// How much it turns, radians.
    pub angle: f64,
    /// Where its inner edge starts along the line, mm.
    pub from_mm: f64,
    /// Length of its inner edge, mm.
    pub len_mm: f64,
    /// The stretches it is sewn to: edge `i` of its outline is on the `i`-th
    /// of them.
    pub stretches: Range<u32>,
    /// How far along its inner edge it takes to get to the full depth, from
    /// its start and from its end, mm; 0 where it is cut square.
    pub taper_mm: [f64; 2],
    /// Its notches in [`FlouncePiece::notches`].
    notches: Range<u32>,
    /// Its breaks in [`FlouncePiece::breaks`], one more than the stretches.
    breaks: Range<u32>,
    /// The top left corner of its box, from the centre of the arcs, mm.
    origin: DVec2,
}

/// An end of a stretch, or of a ring, on the inner edge of the ring.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Break {
    /// From the start of the inner edge, mm.
    at_mm: f64,
    /// From the first cut, radians.
    turn: f64,
}

/// The rings of a flounce. See the [module docs](self).
///
/// Reused from one call of [`flounce`] to the next.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlouncePiece {
    /// Radius of the inner edge, mm.
    pub radius_mm: f64,
    pub depth_mm: f64,
    /// Outer edge over inner edge: less than asked where the radius would be
    /// below [`FLOUNCE_RADIUS_MIN_MM`].
    pub fullness: f64,
    /// [`FlounceInput::closed`].
    pub closed: bool,
    /// [`FlounceInput::tapered`]; none if it is closed.
    pub tapered: [bool; 2],
    parts: Vec<FlouncePart>,
    notches: Vec<FlounceNotch>,
    breaks: Vec<Break>,
    /// Work: where each stretch starts along the line, and the end of the last.
    starts: Vec<f64>,
}

/// Writes into `out` the rings of the flounce `input`. See the
/// [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `out` held
/// before. Does not allocate once `out` has grown.
///
/// # Errors
///
/// [`FlounceError`]: there is no flounce, and `out` is left empty.
pub fn flounce(input: &FlounceInput<'_>, out: &mut FlouncePiece) -> Result<(), FlounceError> {
    out.clear();
    let done = out.fill(input);
    if done.is_err() {
        out.clear();
    }
    done
}

impl FlouncePiece {
    /// No flounce.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties everything, keeping the buffers.
    pub fn clear(&mut self) {
        self.radius_mm = 0.0;
        self.depth_mm = 0.0;
        self.fullness = 0.0;
        self.closed = false;
        self.tapered = [false; 2];
        self.parts.clear();
        self.notches.clear();
        self.breaks.clear();
        self.starts.clear();
    }

    /// The rings, along the line.
    #[must_use]
    pub fn parts(&self) -> &[FlouncePart] {
        &self.parts
    }

    /// The notches of ring `part`, along its inner edge: the first and the
    /// last are its two corners. Empty if there is no such ring.
    #[must_use]
    pub fn notches(&self, part: usize) -> &[FlounceNotch] {
        self.parts
            .get(part)
            .and_then(|p| {
                self.notches
                    .get(p.notches.start as usize..p.notches.end as usize)
            })
            .unwrap_or(&[])
    }

    /// The margin of edge `edge` of the outline of ring `part`, mm; 0 if there
    /// is no such edge.
    #[must_use]
    pub fn margin_mm(&self, part: usize, edge: usize) -> f64 {
        let Some(p) = self.parts.get(part) else {
            return 0.0;
        };
        let cut = |free: bool| {
            if free && !self.closed {
                FLOUNCE_HEM_MM
            } else {
                FLOUNCE_CUT_MARGIN_MM
            }
        };
        match edge.checked_sub(p.stretches.len()) {
            None => FLOUNCE_INNER_MARGIN_MM,
            Some(0) => cut(part + 1 == self.parts.len()),
            Some(1) => FLOUNCE_HEM_MM,
            Some(2) => cut(part == 0),
            Some(_) => 0.0,
        }
    }

    /// How far apart the cuts of the inner margin are, mm.
    ///
    /// Between two cuts `p` apart the seam line stays an arc, `p² / 8r` from
    /// straight, and it is laid on a straight line: with 20 mm and a radius of
    /// 35 that is 1.4 mm, a pleat. It is kept within [`FLOUNCE_SNIP_SAG_MM`].
    #[must_use]
    pub fn snip_step_mm(&self) -> f64 {
        let step = (8.0 * FLOUNCE_SNIP_SAG_MM * self.radius_mm).sqrt();
        ((step / SNIP_ROUND_MM).floor() * SNIP_ROUND_MM).min(FLOUNCE_SNIP_MAX_MM)
    }

    /// The point `along_mm` from the start of the inner edge of ring `part`
    /// and `across_mm` from it towards the outer one, in the frame of
    /// [`FlouncePiece::outline`]. At the ends of the stretches it is the vertex
    /// of the outline; between them it is on the arc.
    ///
    /// `along_mm` is taken within the ring; zero if there is no such ring.
    #[must_use]
    pub fn at(&self, part: usize, along_mm: f64, across_mm: f64) -> DVec2 {
        let Some(p) = self.parts.get(part) else {
            return DVec2::ZERO;
        };
        let turn = self.turn_at(p, along_mm.clamp(0.0, p.len_mm));
        spoke(p.angle, turn) * (self.radius_mm + across_mm) - p.origin
    }

    /// How deep ring `part` is `along_mm` from the start of its inner edge, mm:
    /// [`FlouncePiece::depth_mm`] but where an end tapers. Zero if there is no
    /// such ring.
    #[must_use]
    pub fn depth_at(&self, part: usize, along_mm: f64) -> f64 {
        (self.parts.get(part)).map_or(0.0, |p| self.depth_of(p, along_mm.clamp(0.0, p.len_mm)))
    }

    /// The lengths of the three edges of ring `part` that follow the inner one:
    /// the end, the outer edge and the start, mm. The outer one on its arc.
    #[must_use]
    pub fn far_mm(&self, part: usize) -> [f64; 3] {
        let Some(p) = self.parts.get(part) else {
            return [0.0; 3];
        };
        let [low, high] = self.full(p);
        let around = (high - low) * (self.radius_mm + self.depth_mm);
        let mut out = [self.depth_mm, around, self.depth_mm];
        for (edge, end) in [(0, 1), (2, 0)] {
            if p.taper_mm[end] > 0.0 {
                let count = self.taper_chords(p, end);
                let at = |k| self.taper_point(p, end, k, count);
                let long = (0..count).map(|k| at(k).distance(at(k + 1))).sum();
                out[edge] = long;
            }
        }
        out
    }

    /// The area of all the rings without their margins, mm².
    #[must_use]
    pub fn area_mm2(&self) -> f64 {
        let (r, w) = (self.radius_mm, self.depth_mm);
        let sector = |p: &FlouncePart| {
            // `((r + w g)² − r²) / 2` over the turn, with `g = t (2 − t)`, whose
            // mean is 2/3 and that of its square 8/15.
            let [low, high] = self.full(p);
            let tapers = p.angle - (high - low);
            w * ((r + 0.5 * w) * (high - low) + (2.0 / 3.0 * r + 4.0 / 15.0 * w) * tapers)
        };
        self.parts.iter().map(sector).sum()
    }

    /// The direction of the grain of ring `part` in the frame of
    /// [`FlouncePiece::outline`]: upright, along the radius in the middle of
    /// the ring, towards the edge that is sewn. Zero if there is no such ring.
    #[must_use]
    pub fn grain(&self, part: usize) -> DVec2 {
        if part < self.parts.len() {
            DVec2::NEG_Y
        } else {
            DVec2::ZERO
        }
    }

    /// Writes the seam line of ring `part` into `out`, a [`PatternPiece`] like
    /// those of the garment, right side of the fabric up, without its margins;
    /// empty if there is no such ring.
    ///
    /// The ring hangs: the middle of its inner edge is above that of the outer
    /// one. The first edges are the inner one, a stretch each
    /// ([`FlouncePart::stretches`]); then the cut at its end, the outer edge,
    /// and the cut at its start.
    pub fn outline(&self, part: usize, out: &mut PatternPiece) {
        out.clear();
        let Some(p) = self.parts.get(part) else {
            return;
        };
        let (inner, outer) = (self.radius_mm, self.radius_mm + self.depth_mm);
        let point = |turn, radius| spoke(p.angle, turn) * radius - p.origin;

        out.points.push(point(0.0, inner));
        for w in self.breaks_of(p).windows(2) {
            let from = out.points.len() - 1;
            turns(w, inner, outer, |turn| out.points.push(point(turn, inner)));
            add_edge(out, from);
        }
        let mut from = out.points.len() - 1;
        let mut now = 0;
        self.far_side(p, |edge, at| {
            if edge != now {
                add_edge(out, from);
                (from, now) = (out.points.len() - 1, edge);
            }
            out.points.push(at - p.origin);
        });
        // It ends where it started, to the bit.
        let last = out.points.len() - 1;
        out.points[last] = out.points[0];
        add_edge(out, from);

        out.rim_at.extend(0..small(out.points.len()));
        let mut max = DVec2::ZERO;
        for q in &out.points {
            max = max.max(*q);
        }
        out.bbox = [DVec2::ZERO, max];
        // The grain on the radius in the middle, the name beside it, half way
        // to the cut.
        let deep = self.depth_of_turn(p, 0.5 * p.angle);
        let inset = GRAIN_INSET_MM.min(0.25 * deep);
        out.grain =
            [inner + deep - inset, inner + inset].map(|radius| point(0.5 * p.angle, radius));
        let middle = f64::midpoint(inner, outer);
        out.label_at = point(0.25 * p.angle, middle);
        out.label_room_mm = (0.5 * self.depth_mm - FLOUNCE_CHORD_MM)
            .min(middle * (0.25 * p.angle).min(FRAC_PI_2).sin());
        if p.taper_mm.iter().any(|&mm| mm > 0.0) {
            // On the side with more room, in the middle of what depth is there.
            let on = |share: f64| {
                let turn = share * p.angle;
                let at = point(turn, inner + 0.5 * self.depth_of_turn(p, turn));
                (at, room(&out.points, at))
            };
            let [first, second] = [0.25, 0.75].map(on);
            (out.label_at, out.label_room_mm) = if second.1 > first.1 { second } else { first };
        }
        out.contact = Contact::None;
    }

    /// Writes into `out` the same flounce with its rings joined at `joints`, points of the line in
    /// order, and not where [`flounce`] put them: the garment worn, whose cloth can only be joined
    /// where the mesh of the garment has a vertex. The shape, the line and its stretches are the
    /// same; a joint moved along the line makes one ring turn by more and the next by less. A joint
    /// that is not after the one before it, or not before the end, is left out.
    ///
    /// The rings may turn by a little more than the most they are cut at: they are not to print.
    /// Does not allocate once `out` has grown.
    pub fn joined_at(&self, joints: &[FlounceOrigin], out: &mut Self) {
        out.clear();
        let Some(&end) = self.starts.last().filter(|_| !self.parts.is_empty()) else {
            return;
        };
        out.radius_mm = self.radius_mm;
        out.depth_mm = self.depth_mm;
        out.fullness = self.fullness;
        out.closed = self.closed;
        out.tapered = self.tapered;
        out.starts.extend_from_slice(&self.starts);
        let mut from = 0.0;
        for joint in joints {
            let stretch = joint.stretch as usize;
            let (Some(&start), Some(&next)) =
                (self.starts.get(stretch), self.starts.get(stretch + 1))
            else {
                continue;
            };
            // On a seam to the bit, also with the rounding of a sum: a ring would else have an edge of
            // no length there.
            let to = if joint.along_mm >= next - start - ON_SEAM_MM {
                next
            } else if joint.along_mm <= ON_SEAM_MM {
                start
            } else {
                start + joint.along_mm
            };
            if to > from && to < end {
                out.ring(from, to);
                from = to;
            }
        }
        out.ring(from, end);
    }

    fn breaks_of(&self, part: &FlouncePart) -> &[Break] {
        &self.breaks[part.breaks.start as usize..part.breaks.end as usize]
    }

    /// How far ring `part` has turned `along` mm from the start of its inner edge.
    fn turn_at(&self, part: &FlouncePart, along: f64) -> f64 {
        self.breaks_of(part)
            .windows(2)
            .find(|w| along <= w[1].at_mm)
            .map_or(part.angle, |w| {
                let share = (along - w[0].at_mm) / (w[1].at_mm - w[0].at_mm);
                w[0].turn + (w[1].turn - w[0].turn) * share
            })
    }

    /// [`FlouncePiece::depth_at`] within the ring. See "A tapered end" in the
    /// [module docs](self).
    fn depth_of(&self, part: &FlouncePart, along: f64) -> f64 {
        let share = |from: f64, taper: f64| {
            if from < taper {
                let t = from / taper;
                t * (2.0 - t)
            } else {
                1.0
            }
        };
        let [start, end] = part.taper_mm;
        self.depth_mm * share(along, start).min(share(part.len_mm - along, end))
    }

    /// [`FlouncePiece::depth_at`] where the ring has turned by `turn`.
    fn depth_of_turn(&self, part: &FlouncePart, turn: f64) -> f64 {
        let on = self.breaks_of(part).windows(2);
        let mut on = on.filter(|w| turn <= w[1].turn);
        let along = on.next().map_or(part.len_mm, |w| {
            let share = (turn - w[0].turn) / (w[1].turn - w[0].turn);
            w[0].at_mm + (w[1].at_mm - w[0].at_mm) * share
        });
        self.depth_of(part, along)
    }

    /// From where to where ring `part` is at its full depth, radians.
    fn full(&self, part: &FlouncePart) -> [f64; 2] {
        let [start, end] = part.taper_mm;
        let low = if start > 0.0 {
            self.turn_at(part, start)
        } else {
            0.0
        };
        let high = if end > 0.0 {
            self.turn_at(part, part.len_mm - end)
        } else {
            part.angle
        };
        [low, high]
    }

    /// In how many chords the taper at the start of ring `part` (`end` 0) or at its
    /// end (1) is divided.
    ///
    /// A chord that turns by `u` is `u² |ρ² + 2ρ'² − ρρ''| / 8 √(ρ² + ρ'²)` from the
    /// curve `ρ(φ)`, by its curvature in polar coordinates. Here `ρ'` is largest at the
    /// seam line, `2w / Φ` with `Φ` the turn of the whole taper, `ρ''` is `−2w / Φ²`,
    /// and `ρ` at most `R`: what multiplies `u² / 8` is below `2 √(R² + ρ'²) + |ρ''|`.
    fn taper_chords(&self, part: &FlouncePart, end: usize) -> u32 {
        let [low, high] = self.full(part);
        let turned = if end == 0 { low } else { part.angle - high };
        let slope = 2.0 * self.depth_mm / turned;
        let bends = 2.0 * (self.radius_mm + self.depth_mm).hypot(slope) + slope / turned;
        whole(turned / (0.999 * (8.0 * FLOUNCE_CHORD_MM / bends).sqrt()))
    }

    /// The end of chord `k` of the `count` of a taper, from the centre of the arcs: 0 on the seam
    /// line, `count` on the outer edge.
    fn taper_point(&self, part: &FlouncePart, end: usize, k: u32, count: u32) -> DVec2 {
        let from = part.taper_mm[end] * f64::from(k) / f64::from(count);
        let along = if end == 0 { from } else { part.len_mm - from };
        let deep = if k == count {
            self.depth_mm
        } else {
            self.depth_of(part, along)
        };
        spoke(part.angle, self.turn_at(part, along)) * (self.radius_mm + deep)
    }

    /// Gives to `each` the outline of ring `part` past its inner edge, from the
    /// centre of the arcs, but for its first point, that is on that edge: which of
    /// the three edges a point is on (0 the end, 1 the outer one, 2 the start; a
    /// corner on the one it ends) and the point.
    fn far_side(&self, part: &FlouncePart, mut each: impl FnMut(usize, DVec2)) {
        let (inner, outer) = (self.radius_mm, self.radius_mm + self.depth_mm);
        let point = |turn, radius| spoke(part.angle, turn) * radius;
        let [low, high] = self.full(part);
        if part.taper_mm[1] > 0.0 {
            let count = self.taper_chords(part, 1);
            (1..=count).for_each(|k| each(0, self.taper_point(part, 1, k, count)));
        } else {
            each(0, point(part.angle, outer));
        }
        if part.taper_mm.iter().all(|&mm| mm <= 0.0) {
            // The outer edge has the turns of the inner one, backwards.
            for w in self.breaks_of(part).windows(2).rev() {
                let (count, turn) = divided(w, inner, outer);
                (0..count)
                    .rev()
                    .for_each(|k| each(1, point(turn(k), outer)));
            }
        } else {
            let count = whole((high - low) / chord_max(outer));
            for k in (0..count).rev() {
                let turn = low + (high - low) * f64::from(k) / f64::from(count);
                each(1, point(turn, outer));
            }
        }
        if part.taper_mm[0] > 0.0 {
            let count = self.taper_chords(part, 0);
            (0..count)
                .rev()
                .for_each(|k| each(2, self.taper_point(part, 0, k, count)));
        } else {
            each(2, point(0.0, inner));
        }
    }

    fn fill(&mut self, i: &FlounceInput<'_>) -> Result<(), FlounceError> {
        if !((FLOUNCE_DEPTH_MIN_MM..=FLOUNCE_DEPTH_MAX_MM).contains(&i.depth_mm)
            && (FLOUNCE_FULLNESS_MIN..=FLOUNCE_FULLNESS_MAX).contains(&i.fullness)
            && i.sheet_mm.cmpgt(DVec2::ZERO).all())
        {
            return Err(FlounceError::Spec);
        }
        let mut total = 0.0;
        self.starts.push(0.0);
        for &mm in i.stretches_mm {
            // Not a number too.
            if !(mm > 0.0 && mm.is_finite()) {
                return Err(FlounceError::NoLength);
            }
            total += mm;
            self.starts.push(total);
        }
        if i.stretches_mm.is_empty() {
            return Err(FlounceError::NoLength);
        }
        if total < FLOUNCE_LEN_MIN_MM {
            return Err(FlounceError::TooShort);
        }
        if total > FLOUNCE_LEN_MAX_MM {
            return Err(FlounceError::TooLong);
        }

        let radius = (i.depth_mm / (i.fullness - 1.0)).max(FLOUNCE_RADIUS_MIN_MM);
        self.radius_mm = radius;
        self.depth_mm = i.depth_mm;
        self.fullness = 1.0 + i.depth_mm / radius;
        self.closed = i.closed;
        self.tapered = i.tapered.map(|end| end && !i.closed);

        let angle = angle_max(radius, i.depth_mm, i.sheet_mm).ok_or(FlounceError::DoesNotFit)?;
        // Chords of `u` radii turn by `2 asin(u / 2) < u (1 + u² / 20)`.
        let chord = chord_max(radius + i.depth_mm);
        let longest = radius * angle / (1.0 + chord * chord / 20.0);
        let count = if total <= longest {
            1
        } else {
            // Both ends of a ring may move to a seam.
            let longest = longest - 2.0 * FLOUNCE_SNAP_MM;
            if longest < FLOUNCE_PART_MIN_MM {
                return Err(FlounceError::DoesNotFit);
            }
            whole(total / longest)
        };
        let mut from = 0.0;
        for k in 1..=count {
            let to = if k == count {
                total
            } else {
                self.snapped(total * f64::from(k) / f64::from(count))
            };
            self.ring(from, to);
            from = to;
        }
        Ok(())
    }

    /// `at`, or the end of a stretch within [`FLOUNCE_SNAP_MM`] of it.
    fn snapped(&self, at: f64) -> f64 {
        let next = self.starts.partition_point(|&s| s < at);
        [next.saturating_sub(1), next]
            .into_iter()
            .filter_map(|j| self.starts.get(j).copied())
            .filter(|s| (s - at).abs() <= FLOUNCE_SNAP_MM)
            .min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()))
            .unwrap_or(at)
    }

    /// Adds the ring from `from` to `to` along the line.
    fn ring(&mut self, from: f64, to: f64) {
        let (inner, outer) = (self.radius_mm, self.radius_mm + self.depth_mm);
        let first_break = small(self.breaks.len());
        let first_notch = small(self.notches.len());
        // The stretch that goes on after `from`.
        let first = self.starts.partition_point(|&s| s <= from) - 1;
        let mut j = first;
        let mut turn = 0.0;
        self.breaks.push(Break { at_mm: 0.0, turn });
        self.notch(from, from, true);
        loop {
            let (start, end) = (self.starts[j], self.starts[j + 1]);
            let (low, high) = (start.max(from), end.min(to));
            // Between the seams, at the same shares of the stretch on every
            // ring and on the garment.
            let steps = whole((end - start) / FLOUNCE_NOTCH_MM);
            for k in 1..steps {
                let at = start + (end - start) * f64::from(k) / f64::from(steps);
                let clear = (from <= start || at - from >= FLOUNCE_NOTCH_CLEAR_MM)
                    && (to >= end || to - at >= FLOUNCE_NOTCH_CLEAR_MM);
                if clear {
                    self.notch(from, at, false);
                }
            }
            let last = self.breaks[self.breaks.len() - 1];
            turn += chords(high - low, inner, outer).1;
            self.breaks.push(Break {
                at_mm: last.at_mm + (high - low),
                turn,
            });
            j += 1;
            if high >= to {
                break;
            }
            self.notch(from, high, false);
        }
        self.notch(from, to, true);

        let len_mm = self.breaks[self.breaks.len() - 1].at_mm;
        let ends = [from <= 0.0, to >= self.starts[self.starts.len() - 1]];
        let mut taper_mm = [0, 1].map(|end| {
            let here = self.tapered[end] && ends[end];
            if here {
                FLOUNCE_TAPER * self.depth_mm
            } else {
                0.0
            }
        });
        let most = (len_mm - FLOUNCE_TAPER_CLEAR_MM).max(0.5 * len_mm);
        let both = taper_mm[0] + taper_mm[1];
        if both > most {
            taper_mm = taper_mm.map(|mm| mm * most / both);
        }
        let mut part = FlouncePart {
            angle: turn,
            from_mm: from,
            len_mm,
            stretches: small(first)..small(j),
            taper_mm,
            notches: first_notch..small(self.notches.len()),
            breaks: first_break..small(self.breaks.len()),
            origin: DVec2::ZERO,
        };
        // The same points as those of the outline, to the bit.
        let mut low = spoke(part.angle, 0.0) * inner;
        for w in self.breaks_of(&part).windows(2) {
            turns(w, inner, outer, |turn| {
                low = low.min(spoke(part.angle, turn) * inner);
            });
        }
        self.far_side(&part, |_, at| low = low.min(at));
        part.origin = low;
        self.parts.push(part);
    }

    /// Adds the notch at `at` along the line to the ring that starts at `from`.
    fn notch(&mut self, from: f64, at: f64, corner: bool) {
        let last = self.starts.len() - 1;
        let origin = |j: usize| FlounceOrigin {
            stretch: small(j),
            along_mm: at - self.starts[j],
        };
        let next = self.starts.partition_point(|&s| s < at);
        // A joint on a seam is there to the bit.
        let on_seam = (self.starts[next] <= at).then_some(next);
        let (mark, origins) = match on_seam {
            Some(j) if j == 0 || j == last => {
                let (start, end) = (
                    FlounceOrigin {
                        stretch: 0,
                        along_mm: 0.0,
                    },
                    FlounceOrigin {
                        stretch: small(last - 1),
                        along_mm: self.starts[last] - self.starts[last - 1],
                    },
                );
                let both = match (self.closed, j) {
                    (true, _) => [end, start],
                    (false, 0) => [start; 2],
                    (false, _) => [end; 2],
                };
                (FlounceMark::End, both)
            }
            Some(j) => (FlounceMark::Seam, [origin(j - 1), origin(j)]),
            None => {
                let mark = if corner {
                    FlounceMark::Joint
                } else {
                    FlounceMark::Between
                };
                (mark, [origin(next - 1); 2])
            }
        };
        self.notches.push(FlounceNotch {
            at_mm: at - from,
            mark,
            corner,
            origins,
        });
    }
}

/// The direction from the centre of the arcs to the points `turn` from the
/// first cut, for a ring that turns by `angle`: the middle straight down (y is
/// down), the first cut on the right, so that the outline runs
/// counter-clockwise as seen on the table.
fn spoke(angle: f64, turn: f64) -> DVec2 {
    let (sin, cos) = (0.5 * angle - turn).sin_cos();
    DVec2::new(sin, cos)
}

/// The largest angle of a chord whose sagitta on the radius `outer` is
/// [`FLOUNCE_CHORD_MM`]: `h = R u² / 8`. A thousandth less, since the chords
/// turn by a little more than their length over the radius.
fn chord_max(outer: f64) -> f64 {
    0.999 * (8.0 * FLOUNCE_CHORD_MM / outer).sqrt()
}

/// In how many chords a stretch of `mm` on the radius `inner` is divided, and
/// how much they turn together.
fn chords(mm: f64, inner: f64, outer: f64) -> (u32, f64) {
    let count = whole(mm / (inner * chord_max(outer)));
    let chord = mm / f64::from(count);
    let each = 2.0 * (0.5 * chord / inner).asin();
    (count, each * f64::from(count))
}

/// In how many chords what is between two breaks is divided, and the turn of the end of each, from
/// 0 to that count; at the breaks it is theirs to the bit.
fn divided(between: &[Break], inner: f64, outer: f64) -> (u32, impl Fn(u32) -> f64) {
    let (a, b) = (between[0], between[1]);
    let (count, _) = chords(b.at_mm - a.at_mm, inner, outer);
    let turn = move |k: u32| {
        if k == 0 {
            a.turn
        } else if k == count {
            b.turn
        } else {
            a.turn + (b.turn - a.turn) * f64::from(k) / f64::from(count)
        }
    };
    (count, turn)
}

/// Gives to `each` the turns of the ends of the chords between two breaks, but
/// for the first.
fn turns(between: &[Break], inner: f64, outer: f64, each: impl FnMut(f64)) {
    let (count, turn) = divided(between, inner, outer);
    (1..=count).map(turn).for_each(each);
}

/// How far `at` is from the closed polyline `line`, mm.
fn room(line: &[DVec2], at: DVec2) -> f64 {
    let far = |w: &[DVec2]| {
        let along = w[1] - w[0];
        let share = (at - w[0]).dot(along) / along.length_squared();
        at.distance(w[0] + along * share.clamp(0.0, 1.0))
    };
    line.windows(2).map(far).fold(f64::INFINITY, f64::min)
}

/// The most a ring may turn, radians, for its margins to stay apart and to fit
/// in `sheet`; `None` if nothing fits. See "The numbers" in the
/// [module docs](self).
fn angle_max(inner: f64, depth: f64, sheet: DVec2) -> Option<f64> {
    // The two ends of the margin of a cut, along the cut and across it.
    let near = DVec2::new(inner - FLOUNCE_INNER_MARGIN_MM, FLOUNCE_CUT_MARGIN_MM);
    let far = DVec2::new(inner + depth + FLOUNCE_HEM_MM, FLOUNCE_CUT_MARGIN_MM);
    let gap = near.y.atan2(near.x) + (0.5 * FLOUNCE_GAP_MM / near.length()).asin();
    // The box of a ring that turns by twice `half`. A corner of the margin at
    // distance `d` and in the direction `e` from its cut is at `d sin(half +
    // e)` across and `d cos(half + e)` down from the centre. The margin of the
    // outer edge goes down to `far.x`. The width is that of the farther corner
    // at its widest from there on: never less than the true one.
    let room = sheet - DVec2::splat(SHEET_SLACK_MM);
    let fits = |half: f64| {
        let [n, f] = [near, far].map(|p| (p.length(), half + p.y.atan2(p.x)));
        let wide = 2.0 * f.0 * f.1.min(FRAC_PI_2).sin();
        let tall = far.x - (n.0 * n.1.cos()).min(f.0 * f.1.cos());
        (wide <= room.x && tall <= room.y) || (wide <= room.y && tall <= room.x)
    };
    let most = PI - gap;
    if fits(most) {
        return Some(2.0 * most);
    }
    if !fits(0.0) {
        return None;
    }
    let (mut good, mut bad) = (0.0, most);
    for _ in 0..HALVINGS {
        let middle = f64::midpoint(good, bad);
        if fits(middle) {
            good = middle;
        } else {
            bad = middle;
        }
    }
    Some(2.0 * good)
}

/// The least whole number that is not below `x`, and at least 1.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn whole(x: f64) -> u32 {
    // A cast from a float saturates.
    x.ceil().max(1.0) as u32
}

/// Appends to `out` the edge from its point `from` to its last one.
fn add_edge(out: &mut PatternPiece, from: usize) {
    out.edges.push(PatternEdge {
        arc: NO_ARC,
        curve: NO_CURVE,
        kind: RimKind::Free,
        line: small(from)..small(out.points.len()),
        len_mm: length(&out.points[from..]),
    });
}
