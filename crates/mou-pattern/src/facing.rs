//! The facing of a ring of free border: a neckline, an armhole, a waist
//! (M8, `docs/plans/M8-paramontura.md`, T2).
//!
//! A facing is a strip of the garment itself, [`FacingPiece::width_mm`] wide
//! along the border, cut again and sewn to the border right sides together,
//! then turned inside. [`facing`] cuts it for one ring of [`Rings`], one
//! **part** for each piece of the garment the ring passes, in the frame of
//! that piece: grain, fold and "cut two" are those of the garment.
//!
//! # A part
//!
//! Its outline has four edges, in the order of the outline of the piece
//! (the part on the left as one walks, y down):
//!
//! - **edge 0, the sewn edge**: the edges of the border of the piece, moved
//!   by rigid motions only, so it is as long as the border by construction;
//! - **edge 1, end B**: the first `w` mm of the edge of the piece that
//!   follows the border (a seam, a centre, the fold), exactly `w` long;
//! - **edge 2, the inner edge**: not sewn. The parallel of the sewn edge at
//!   `w`, its loops cut off, sampled evenly and smoothed;
//! - **edge 3, end A**: the last `w` mm of the edge of the piece before the
//!   border.
//!
//! # Darts
//!
//! Where the border passes the mouth of a dart, the stretch beyond it is
//! turned about the tip until the two sides of the mouth are one point: the
//! facing has no dart, it is the garment with the dart sewn. Where the mouth
//! was is said in [`FacingPiece::dart_at_mm`], for a notch. The stretch that
//! touches the fold stays where it is (the fold must stay on its line), else
//! the first one does.
//!
//! # The width
//!
//! The same on the whole ring: [`FacingSpec::width_mm`], but no more than
//! the shortest edge an end runs along, and no more than half of it if that
//! edge ends on another free border (a shoulder between neckline and
//! armhole: the two facings meet in its middle). Below [`FACING_MIN_MM`] the
//! ring gets none ([`FacingError::Narrow`]).
//!
//! Where a part of that width is not a plain strip of its piece (see
//! below), the ring is tried narrower, at each of [`NARROWER_MM`]: a
//! narrower facing is better than none. The ends of the parts still meet,
//! because the width is one for the ring.
//!
//! # Never a wrong piece
//!
//! A part is given only if:
//!
//! - its outline is a simple polygon that runs the same way as the piece,
//!   decided with exact predicates (Shewchuk 1997, through
//!   [`mou_math::orient2d`]);
//! - its sewn edge is as long as the border, and its ends as long as the
//!   facing is wide, within [`FACING_LENGTH_TOL_MM`];
//! - its inner edge is between [`INNER_NEAR`] and [`INNER_FAR`] times the
//!   width from the sewn one;
//! - its inner edge stays inside the piece, read with its darts sewn: where
//!   the piece is not as deep as the facing is wide (a strap, another border
//!   nearby) the strip would hang out of the garment. It may lie over a
//!   dart: one that is sewn is flat on both sides of its seam.
//!
//! Anything else, at every width that is tried, is [`FacingError::Shape`]
//! for the whole ring.
//!
//! What is not looked at: a dart whose tip is inside the strip. The part is
//! flat and the garment is a cone there, so the inner edge, which is not
//! sewn, is off by the angle of the dart times what the strip goes beyond
//! the tip (some mm). And a dart in the edge an end runs along (a shoulder
//! dart) is not closed: the width stops at its mouth.
//!
//! # Cost
//!
//! Quadratic in the points of a part, with small constants (a box test
//! before every exact predicate). Nothing is allocated once
//! [`FacingPiece`] and [`FacingWorkspace`] have grown to the size of the
//! ring; the same input gives the same bytes.

use std::f64::consts::PI;
use std::ops::Range;

use glam::DVec2;
use mou_math::orient2d;

use crate::band::BandCorner;
use crate::outline::{CentreKind, Contact, PatternEdge, PatternPiece};
use crate::piece::{NO_ARC, RimKind};
use crate::rings::{Crossing, RingEdge, RingPiece, Rings};
use crate::seams::{SeamKind, SeamTable};

/// Width of a facing, mm (to be confirmed on cloth).
pub const FACING_WIDTH_MM: f64 = 60.0;
/// Below this width a border gets no facing, mm.
pub const FACING_MIN_MM: f64 = 25.0;
/// How much the end of a facing is turned back at a zip, mm. Not geometry:
/// the outline is the same, the instructions say it.
pub const FACING_TURN_MM: f64 = 15.0;

/// The widths that are tried, mm, where the widest that fits has no simple
/// shape: the first that has one is the width of the whole ring.
pub const NARROWER_MM: [f64; 4] = [50.0, 40.0, 30.0, FACING_MIN_MM];

/// The sewn edge of a part and the border it is sewn to differ by no more
/// than this, mm; so do an end and the width.
pub const FACING_LENGTH_TOL_MM: f64 = 0.01;

/// The two sides of the mouth of a dart the border passes are as far from
/// its tip as each other within this, mm: what the two sides of a seam of a
/// reference garment may differ by (CONTRIBUTING.md, "Qualità"). The waist dart
/// of the reference bodice at size 54 is at 0.55. The facing is as long as
/// the border all the same: the mouth is closed by a rigid motion, and what
/// the legs differ by only turns the stretch beyond by that over their
/// length.
pub const DART_LEG_TOL_MM: f64 = 1.0;

/// The inner edge is no nearer to the sewn one than this many widths.
pub const INNER_NEAR: f64 = 0.6;
/// The inner edge is no farther from the sewn one than this many widths.
pub const INNER_FAR: f64 = 1.2;

/// The step the inner edge is sampled at, mm.
const INNER_STEP_MM: f64 = 6.0;

/// The step of the arcs of the parallel round a corner, radians.
const ARC_STEP: f64 = PI / 12.0;

/// Passes of the smoothing of the inner edge (each point to the mean of
/// itself, twice, and its two neighbours).
const SMOOTH_PASSES: usize = 2;

/// Where the border turns towards the parallel by more than this, the two
/// moved sides are not brought to the point where they meet, which is far
/// from the corner (a jog of a few mm in a line would throw a spike across
/// the piece): `1 + cos` of the turn, 60 degrees.
const MITER_MIN: f64 = 1.5;

/// A point of the parallel is kept if it is this many widths from the
/// border or more: nearer, it is inside a loop of the parallel, where the
/// border bends more tightly than the facing is wide. The points where two
/// moved sides meet are nearer than the width by what the chords of a
/// curve cut off it, some parts in ten thousand.
const KEEP: f64 = 0.98;

/// An end of the inner edge is at a corner of the piece if it is this near
/// to it, mm: the rounding of the sum of the lengths of an edge.
const ANCHOR_TOL_MM: f64 = 1e-6;

/// "No curve" in the edges of [`FacingPiece::outline`].
const NO_CURVE: u32 = u32::MAX;

/// The garment, as [`facing`] reads it.
#[derive(Debug, Clone, Copy)]
pub struct FacingInput<'a> {
    pub table: &'a SeamTable,
    /// The pieces [`rings`](crate::rings::rings) was given.
    pub pieces: &'a [RingPiece<'a>],
    /// What [`rings`](crate::rings::rings) found on them.
    pub rings: &'a Rings,
    /// The ring that gets the facing: an index into [`Rings::rings`].
    pub ring: usize,
}

/// The facing that is asked for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FacingSpec<'a> {
    /// The width that is wished, mm; see "The width" in the
    /// [module docs](self).
    pub width_mm: f64,
    /// Where an opening along a seam (a zip, a slit) reaches a border: the
    /// corner at the end of that seam, at the place that opens. Those that
    /// do not reach this ring are not read. Centres left open need not be
    /// said.
    pub open: &'a [BandCorner],
}

/// What an end of a part is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FacingEnd {
    /// On the fold of the piece: not cut, not sewn.
    Fold,
    /// Along a seam of the garment, an index into [`SeamTable::seams`]:
    /// sewn to the part across it.
    Sewn { seam: u32 },
    /// Along an opening: turned back by [`FACING_TURN_MM`].
    Turned,
}

/// A part of a facing: what is cut for one piece of the garment.
#[derive(Debug, Clone, PartialEq)]
pub struct FacingPart {
    /// Index of the piece in [`FacingInput::pieces`].
    pub piece: u32,
    /// Whether it is cut twice, the second mirrored: the piece is, or the
    /// piece is on the fold and the part does not reach it.
    pub copy: bool,
    /// End A (edge 3 of the outline, where the sewn edge starts) and end B
    /// (edge 1, where it ends).
    pub ends: [FacingEnd; 2],
    /// Length of the sewn edge, mm.
    pub sewn_mm: f64,
    /// The edges of the garment it is sewn to, in
    /// [`FacingPiece::ring_edges`], in the order of the sewn edge.
    pub edges: Range<u32>,
    /// The darts its sewn edge passes, in [`FacingPiece::dart_at_mm`].
    pub darts: Range<u32>,
}

/// Where the points of a part are.
#[derive(Debug, Clone, PartialEq)]
struct Shape {
    /// In [`FacingPiece::points`]; the closing point is not there.
    points: Range<u32>,
    /// Where edges 1, 2 and 3 start, from the first point of the part.
    corners: [u32; 3],
    /// What was taken off the points to bring their box to the origin: a
    /// point of the part plus this is in the frame of the piece.
    origin: DVec2,
    /// Where the name goes: a point inside the part.
    label: DVec2,
}

/// The facing of a ring. See the [module docs](self).
///
/// Reused from one call of [`facing`] to the next.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FacingPiece {
    /// The width of every part, mm.
    pub width_mm: f64,
    /// The parts, in the order the ring passes their pieces, each piece
    /// once: the mirrored half and the mirrored copy are the same part.
    pub parts: Vec<FacingPart>,
    /// Per dart passed, where its mouth was along the sewn edge of its
    /// part, from the start of that edge, mm.
    pub dart_at_mm: Vec<f64>,
    /// The edges of the garment the parts are sewn to, one part after the
    /// other, as the ring says them (at the place of the first passage).
    pub ring_edges: Vec<RingEdge>,
    /// The points of the parts, one part after the other.
    points: Vec<DVec2>,
    shapes: Vec<Shape>,
}

/// Why a border gets no facing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FacingError {
    /// There is no such ring, or it is an open chain.
    #[error("the border does not close")]
    NotClosed,
    /// An edge of the border is gathered.
    #[error("the border is gathered")]
    Gathered,
    /// The widest facing that fits is below [`FACING_MIN_MM`].
    #[error("there is no room for a facing")]
    Narrow,
    /// A part does not come out as a plain strip along the border.
    #[error("the facing has no simple shape")]
    Shape,
}

/// Buffers of [`facing`], reused from one ring to the next.
#[derive(Debug, Clone, Default)]
pub struct FacingWorkspace {
    /// Per edge of the ring: an opening is at the crossing after it.
    turned: Vec<bool>,
    /// The inner edge while it is made.
    raw: Vec<DVec2>,
    /// The inner edge, sampled.
    even: Vec<DVec2>,
    /// End A.
    cap: Vec<DVec2>,
    /// The motion of each stretch of the sewn edge, from a dart to the next.
    motions: Vec<Rigid>,
    /// Per point of the sewn edge, the stretch that ends at it.
    stretch: Vec<u32>,
    /// Per point of the inner edge, the stretch it is nearest to.
    side: Vec<u32>,
}

impl FacingWorkspace {
    /// Empty buffers.
    pub fn new() -> Self {
        Self::default()
    }
}

/// A rotation and a translation of the table.
#[derive(Debug, Clone, Copy)]
struct Rigid {
    cos: f64,
    sin: f64,
    shift: DVec2,
}

impl Rigid {
    const SAME: Self = Self {
        cos: 1.0,
        sin: 0.0,
        shift: DVec2::ZERO,
    };

    fn turn(self, p: DVec2) -> DVec2 {
        DVec2::new(
            self.cos * p.x - self.sin * p.y,
            self.sin * p.x + self.cos * p.y,
        )
    }

    fn apply(self, p: DVec2) -> DVec2 {
        self.turn(p) + self.shift
    }

    /// `first`, then `self`.
    fn after(self, first: Self) -> Self {
        Self {
            cos: self.cos * first.cos - self.sin * first.sin,
            sin: self.sin * first.cos + self.cos * first.sin,
            shift: self.apply(first.shift),
        }
    }

    fn inverse(self) -> Self {
        let back = Self {
            cos: self.cos,
            sin: -self.sin,
            shift: DVec2::ZERO,
        };
        Self {
            shift: -back.turn(self.shift),
            ..back
        }
    }
}

/// A stretch of the ring on one piece, between two ends.
#[derive(Debug, Clone, Copy)]
struct Run {
    piece: usize,
    /// Its first edge in the ring, as the ring walks, and how many.
    first: usize,
    count: usize,
    /// Whether the ring walks it against the outline of the piece.
    reversed: bool,
    ends: [FacingEnd; 2],
    /// The edges of the piece ends A and B run along.
    along: [usize; 2],
    /// The widest facing its ends leave room for, mm.
    room_mm: f64,
}

impl FacingPiece {
    /// No facing.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties everything, keeping the buffers.
    pub fn clear(&mut self) {
        self.width_mm = 0.0;
        self.parts.clear();
        self.dart_at_mm.clear();
        self.ring_edges.clear();
        self.points.clear();
        self.shapes.clear();
    }

    /// The edges of the garment part `part` is sewn to; empty if there is
    /// no such part.
    pub fn edges_of(&self, part: usize) -> &[RingEdge] {
        self.parts
            .get(part)
            .and_then(|p| {
                self.ring_edges
                    .get(p.edges.start as usize..p.edges.end as usize)
            })
            .unwrap_or(&[])
    }

    /// Where the mouths of the darts were along the sewn edge of part
    /// `part`, mm; empty if there is no such part.
    pub fn darts_of(&self, part: usize) -> &[f64] {
        self.parts
            .get(part)
            .and_then(|p| {
                self.dart_at_mm
                    .get(p.darts.start as usize..p.darts.end as usize)
            })
            .unwrap_or(&[])
    }

    /// What takes a point of [`FacingPiece::outline`] of part `part` to the
    /// frame of the outline of its piece, added to it: where the stretch
    /// that was not turned lies on the piece. Zero if there is no such
    /// part.
    pub fn origin(&self, part: usize) -> DVec2 {
        self.shapes.get(part).map_or(DVec2::ZERO, |s| s.origin)
    }

    /// Writes the seam line of part `part` into `out`, a [`PatternPiece`]
    /// like those of the garment, without its margins; empty if there is no
    /// such part.
    ///
    /// The part is upright as its piece is, with its box at the origin.
    /// Edge 0 is the sewn edge, 1 end B, 2 the inner edge, 3 end A.
    pub fn outline(&self, part: usize, out: &mut PatternPiece) {
        out.clear();
        let Some(shape) = self.shapes.get(part) else {
            return;
        };
        let Some(points) = self
            .points
            .get(shape.points.start as usize..shape.points.end as usize)
        else {
            return;
        };
        let (Some(&first), count) = (points.first(), small(points.len())) else {
            return;
        };
        out.points.extend_from_slice(points);
        out.points.push(first);
        out.rim_at.extend(0..=count);
        let [b, inner, a] = shape.corners;
        let mut max = DVec2::ZERO;
        for p in points {
            max = max.max(*p);
        }
        out.bbox = [DVec2::ZERO, max];
        for (from, to) in [(0, b), (b, inner), (inner, a), (a, count)] {
            let line = &out.points[from as usize..=to as usize];
            out.edges.push(PatternEdge {
                arc: NO_ARC,
                curve: NO_CURVE,
                kind: RimKind::Free,
                line: from..to + 1,
                len_mm: length(line),
            });
        }
        // The grain upright through the name, inside the circle that is
        // inside the part.
        let at = shape.label;
        let room = nearest(&out.points, at).0.sqrt();
        out.label_at = at;
        out.label_room_mm = room;
        // From its lower end to its upper one: y is down.
        let half = DVec2::new(0.0, 0.9 * room);
        out.grain = [at + half, at - half];
        out.contact = Contact::None;
    }
}

/// Writes into `out` the facing of ring `input.ring`. See the
/// [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `out` and
/// `ws` held before. Does not allocate once they have grown to the size of
/// the ring.
///
/// # Errors
///
/// [`FacingError`]: the ring gets no facing, and `out` is left empty.
pub fn facing(
    input: &FacingInput<'_>,
    spec: &FacingSpec<'_>,
    ws: &mut FacingWorkspace,
    out: &mut FacingPiece,
) -> Result<(), FacingError> {
    let _span = tracing::trace_span!("facing").entered();
    out.clear();
    let done = cut(input, spec, ws, out);
    if done.is_err() {
        out.clear();
    }
    done
}

fn cut(
    input: &FacingInput<'_>,
    spec: &FacingSpec<'_>,
    ws: &mut FacingWorkspace,
    out: &mut FacingPiece,
) -> Result<(), FacingError> {
    let ring = input
        .rings
        .rings
        .get(input.ring)
        .ok_or(FacingError::NotClosed)?;
    let edges = input.rings.edges_of(input.ring);
    let n = edges.len();
    if !ring.closed || n == 0 {
        return Err(FacingError::NotClosed);
    }
    if input.rings.missing > 0 {
        return Err(FacingError::Shape);
    }
    if edges.iter().any(|e| e.sewn_mm < e.printed_mm) {
        return Err(FacingError::Gathered);
    }
    if !spec.width_mm.is_finite() {
        return Err(FacingError::Narrow);
    }
    ws.turned.clear();
    ws.turned.resize(n, false);
    for o in spec.open {
        let (piece, corner) = (o.piece as usize, o.corner as usize);
        if let Some(step) = input.rings.step_to(input.ring, piece, corner, o.place) {
            ws.turned[step] = true;
        }
    }
    // A ring that never leaves its piece has no ends: a facing all round a
    // hole is not a strip.
    let ends_at = |k: usize| !goes_on(input, &edges[k], &edges[(k + 1) % n]);
    let start = (0..n).find(|&k| ends_at(k)).ok_or(FacingError::Shape)? + 1;
    // The runs, twice: first for the width, which is one for the ring.
    let mut width = spec.width_mm;
    let mut first = start;
    while first < start + n {
        let count = 1
            + (first..start + n)
                .position(ends_at_mod(&ends_at, n))
                .ok_or(FacingError::Shape)?;
        let run = read_run(input, &ws.turned, first % n, count)?;
        width = width.min(run.room_mm);
        first += count;
    }
    if width < FACING_MIN_MM {
        return Err(FacingError::Narrow);
    }
    // Where the widest has no simple shape (the piece is not as deep, the
    // parallel folds on itself), a narrower facing is better than none.
    let narrower = NARROWER_MM.into_iter().filter(|mm| *mm <= width - 1.0);
    let mut done = Err(FacingError::Shape);
    for width in std::iter::once(width).chain(narrower) {
        out.clear();
        out.width_mm = width;
        done = parts(input, edges, start, &ends_at, width, ws, out);
        if done.is_ok() {
            break;
        }
    }
    done
}

/// Cuts every part of the ring `width` mm wide: the runs from edge `start`
/// of the ring on.
fn parts(
    input: &FacingInput<'_>,
    edges: &[RingEdge],
    start: usize,
    ends_at: &impl Fn(usize) -> bool,
    width: f64,
    ws: &mut FacingWorkspace,
    out: &mut FacingPiece,
) -> Result<(), FacingError> {
    let n = edges.len();
    let mut first = start;
    while first < start + n {
        let count = 1
            + (first..start + n)
                .position(ends_at_mod(ends_at, n))
                .ok_or(FacingError::Shape)?;
        let run = read_run(input, &ws.turned, first % n, count)?;
        first += count;
        let edge = |k: usize| edges[(run.first + k) % n];
        let lead = edge(if run.reversed { run.count - 1 } else { 0 });
        // The same edges at another place: the mirrored half or copy. One
        // part for both, turned back if either is.
        let twin = out.parts.iter_mut().zip(&out.shapes).find(|(p, _)| {
            let e = out.ring_edges[p.edges.start as usize];
            (e.piece, e.edge) == (lead.piece, lead.edge)
        });
        if let Some((part, _)) = twin {
            for (end, other) in part.ends.iter_mut().zip(run.ends) {
                if other == FacingEnd::Turned && *end != FacingEnd::Fold {
                    *end = FacingEnd::Turned;
                }
            }
            continue;
        }
        build(input, edges, &run, width, ws, out)?;
    }
    Ok(())
}

/// `ends_at` for an index that has gone round.
fn ends_at_mod(ends_at: &impl Fn(usize) -> bool, n: usize) -> impl FnMut(usize) -> bool + '_ {
    move |k| ends_at(k % n)
}

/// Whether the ring goes on along the same part from `from` to `to`: round
/// a corner of the border, or over the mouth of a dart.
fn goes_on(input: &FacingInput<'_>, from: &RingEdge, to: &RingEdge) -> bool {
    if from.piece != to.piece || from.place != to.place {
        return false;
    }
    match from.next {
        Crossing::Along => true,
        Crossing::Seam(k) => {
            let seam = input.table.seams.get(k as usize);
            seam.is_some_and(|s| s.kind == SeamKind::Dart)
        }
        Crossing::Open | Crossing::End => false,
    }
}

/// Reads the run of `count` edges of the ring from edge `first`.
fn read_run(
    input: &FacingInput<'_>,
    turned: &[bool],
    first: usize,
    count: usize,
) -> Result<Run, FacingError> {
    let edges = input.rings.edges_of(input.ring);
    let n = edges.len();
    let head = edges[first];
    let p = head.piece as usize;
    let piece = input.pieces.get(p).ok_or(FacingError::Shape)?;
    let sides = piece.outline.edges.len();
    if sides < 3 {
        return Err(FacingError::Shape);
    }
    let last = edges[(first + count - 1) % n];
    if (0..count).any(|k| edges[(first + k) % n].reversed != head.reversed) {
        return Err(FacingError::Shape);
    }
    // In the order of the outline: the first and the last edge, and the
    // crossings before and after them.
    let (before, after) = ((first + n - 1) % n, (first + count - 1) % n);
    let (a, b, open) = if head.reversed {
        (last, head, [turned[after], turned[before]])
    } else {
        (head, last, [turned[before], turned[after]])
    };
    let along = [
        (a.edge as usize + sides - 1) % sides,
        (b.edge as usize + 1) % sides,
    ];
    // The corner at the far end of each: where edge `along[0]` starts,
    // where edge `along[1]` ends.
    let far = [along[0], (along[1] + 1) % sides];
    let mut run = Run {
        piece: p,
        first,
        count,
        reversed: head.reversed,
        ends: [FacingEnd::Turned; 2],
        along,
        room_mm: f64::INFINITY,
    };
    for end in 0..2 {
        let edge = along[end];
        let centre = piece.centre.get(edge).copied().flatten();
        let seam = input.table.seam_of(p, edge);
        run.ends[end] = if centre == Some(CentreKind::Fold) {
            FacingEnd::Fold
        } else if open[end] || (centre == Some(CentreKind::Open) && seam.is_none()) {
            FacingEnd::Turned
        } else {
            let seam = seam.ok_or(FacingError::Shape)?;
            let kind = input.table.seams.get(seam as usize).map(|s| s.kind);
            if kind != Some(SeamKind::Join) {
                return Err(FacingError::Shape);
            }
            FacingEnd::Sewn { seam }
        };
        let len = piece.outline.edges[edge].len_mm;
        let shared = input.rings.through(p, far[end], head.place).is_some();
        run.room_mm = run.room_mm.min(if shared { 0.5 * len } else { len });
    }
    Ok(run)
}

/// Cuts the part of `run`, `w` mm wide, and adds it to `out`.
#[allow(clippy::too_many_lines)]
fn build(
    input: &FacingInput<'_>,
    edges: &[RingEdge],
    run: &Run,
    w: f64,
    ws: &mut FacingWorkspace,
    out: &mut FacingPiece,
) -> Result<(), FacingError> {
    let n = edges.len();
    let piece = &input.pieces[run.piece];
    let outline = piece.outline;
    let sides = outline.edges.len();
    let base = out.points.len();
    let (first_edge, first_dart) = (small(out.ring_edges.len()), small(out.dart_at_mm.len()));

    // Edge 0: the border, the stretch after each dart turned about its tip.
    let mut motion = Rigid::SAME;
    let (mut sewn_mm, mut printed_mm) = (0.0, 0.0);
    let mut before: Option<usize> = None;
    let mut own = [0; 2];
    ws.motions.clear();
    ws.stretch.clear();
    ws.motions.push(motion);
    for k in 0..run.count {
        let step = if run.reversed { run.count - 1 - k } else { k };
        let edge = edges[(run.first + step) % n];
        let e = edge.edge as usize;
        let line = outline.edge_points(e);
        if line.len() < 2 {
            return Err(FacingError::Shape);
        }
        if let Some(prev) = before {
            match (e + sides - prev) % sides {
                1 => {}
                3 => {
                    let legs = [(prev + 1) % sides, (prev + 2) % sides];
                    let close = dart(input, run.piece, legs, line[0])?;
                    motion = motion.after(close);
                    ws.motions.push(motion);
                    out.dart_at_mm.push(sewn_mm);
                }
                _ => return Err(FacingError::Shape),
            }
        }
        for (i, p) in line.iter().enumerate() {
            let p = motion.apply(*p);
            match out.points.get(base..).and_then(<[DVec2]>::last) {
                // The stretches meet at one point, said once: that of the
                // stretch before, so that the mouth of a dart is closed to
                // the bit.
                Some(_) if i == 0 => {}
                Some(&last) => {
                    if p != last {
                        sewn_mm += last.distance(p);
                        out.points.push(p);
                        ws.stretch.push(small(ws.motions.len() - 1));
                    }
                }
                None => {
                    out.points.push(p);
                    ws.stretch.push(0);
                }
            }
        }
        if before.is_none() {
            own[0] = e;
        }
        own[1] = e;
        printed_mm += edge.printed_mm;
        out.ring_edges.push(edge);
        before = Some(e);
    }
    let corner_b = out.points.len() - base - 1;
    if corner_b == 0 || (sewn_mm - printed_mm).abs() > FACING_LENGTH_TOL_MM {
        return Err(FacingError::Shape);
    }

    // Edge 1, end B: along the edge after the border, with the last stretch.
    let after = outline.edge_points(run.along[1]);
    let fold = run.ends.map(|end| end == FacingEnd::Fold);
    let from = out.points[base + corner_b];
    if !stretch(
        after.iter().map(|p| motion.apply(*p)),
        from,
        w,
        fold[1],
        &mut out.points,
    ) {
        return Err(FacingError::Shape);
    }
    let corner_inner = out.points.len() - base - 1;

    // Edge 3, end A: along the edge before the border, towards its start.
    let lead = out.points[base];
    ws.cap.clear();
    let back = outline.edge_points(run.along[0]);
    if !stretch(back.iter().rev().copied(), lead, w, fold[0], &mut ws.cap) {
        return Err(FacingError::Shape);
    }
    ws.cap.reverse();

    // Edge 2: the inner edge.
    let (sewn, end_b) = out.points[base..].split_at(corner_b + 1);
    let (Some(&to_b), Some(&to_a)) = (end_b.last(), ws.cap.first()) else {
        return Err(FacingError::Shape);
    };
    parallel(sewn, w, to_b, to_a, &mut ws.raw);
    unloop(&mut ws.raw);
    even_out(&ws.raw, &mut ws.even);
    ws.side.clear();
    for p in &ws.even {
        let (d, _, at) = nearest(sewn, *p);
        if !(INNER_NEAR * w..=INNER_FAR * w).contains(&d.sqrt()) {
            return Err(FacingError::Shape);
        }
        ws.side.push(ws.stretch.get(at).copied().unwrap_or(0));
    }
    // A strip of the piece: where the piece is not as deep as the facing is
    // wide (a strap, another border nearby), there is none.
    let sewn_dart = |edge: usize| {
        let seam = input.table.seam_of(run.piece, edge);
        let seam = seam.and_then(|k| input.table.seams.get(k as usize));
        seam.is_some_and(|s| s.kind == SeamKind::Dart)
    };
    let strip = Strip {
        own,
        along: run.along,
        width: w,
        inner: &ws.even,
        side: &ws.side,
        motions: &ws.motions,
    };
    if !strip.stays_inside(outline, &sewn_dart) {
        return Err(FacingError::Shape);
    }
    out.points.extend_from_slice(&ws.even[1..]);
    let corner_a = out.points.len() - base - 1;
    // End A closes on the first point of the part, which is not said again.
    out.points.extend_from_slice(&ws.cap[1..]);

    // The stretch on the fold stays on it: all the rest is moved instead.
    let dart_count = out.dart_at_mm.len() - first_dart as usize;
    let part = &mut out.points[base..];
    if fold[1] && dart_count > 0 {
        if fold[0] {
            return Err(FacingError::Shape);
        }
        let back = motion.inverse();
        for p in part.iter_mut() {
            *p = back.apply(*p);
        }
    }
    let mut origin = DVec2::INFINITY;
    for p in part.iter() {
        origin = origin.min(*p);
    }
    for p in part.iter_mut() {
        *p -= origin;
    }
    // What is given is checked as it is given, after the last rounding.
    let part = &out.points[base..];
    let sewn_mm = length(&part[..=corner_b]);
    let ends_mm = [
        length(&part[corner_a..]) + part[part.len() - 1].distance(part[0]),
        length(&part[corner_b..=corner_inner]),
    ];
    let long = |mm: f64, as_mm: f64| (mm - as_mm).abs() <= FACING_LENGTH_TOL_MM;
    if !part.iter().all(|p| p.is_finite())
        || !long(sewn_mm, printed_mm)
        || !ends_mm.iter().all(|mm| long(*mm, w))
        || !is_simple(part)
    {
        return Err(FacingError::Shape);
    }
    // The name halfway between the inner edge and the sewn one, at the
    // middle of the part or, if that is not inside it (a part that bends
    // sharply), at the first of a few other places that is.
    let inner = &part[corner_inner..=corner_a];
    let label = [0.5, 1.0 / 3.0, 2.0 / 3.0, 0.25, 0.75]
        .into_iter()
        .find_map(|along| {
            // An index into a few hundred points.
            #[allow(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                clippy::cast_precision_loss
            )]
            let p = *inner.get((along * inner.len() as f64) as usize)?;
            let at = p.midpoint(nearest(&part[..=corner_b], p).1);
            holds(part, at).then_some(at)
        });
    let Some(label) = label else {
        return Err(FacingError::Shape);
    };
    let on_fold = piece.centre.contains(&Some(CentreKind::Fold));
    out.shapes.push(Shape {
        points: small(base)..small(out.points.len()),
        corners: [corner_b, corner_inner, corner_a].map(small),
        origin,
        label,
    });
    out.parts.push(FacingPart {
        piece: small(run.piece),
        copy: piece.copy || (on_fold && !fold.contains(&true)),
        ends: run.ends,
        sewn_mm,
        edges: first_edge..small(out.ring_edges.len()),
        darts: first_dart..small(out.dart_at_mm.len()),
    });
    Ok(())
}

/// The motion that closes the dart whose legs are edges `legs` of piece
/// `piece`: it takes `mouth`, the side of the mouth after the dart, onto the
/// side before it, turning about the tip.
fn dart(
    input: &FacingInput<'_>,
    piece: usize,
    legs: [usize; 2],
    mouth: DVec2,
) -> Result<Rigid, FacingError> {
    let seam = |edge: usize| {
        let seam = input.table.seam_of(piece, edge)?;
        let kind = input.table.seams.get(seam as usize)?.kind;
        (kind == SeamKind::Dart).then_some(seam)
    };
    if seam(legs[0]).is_none() || seam(legs[0]) != seam(legs[1]) {
        return Err(FacingError::Shape);
    }
    let outline = input.pieces[piece].outline;
    let (Some(&before), Some(&tip)) = (
        outline.edge_points(legs[0]).first(),
        outline.edge_points(legs[1]).first(),
    ) else {
        return Err(FacingError::Shape);
    };
    let (a, b) = (before - tip, mouth - tip);
    let (la, lb) = (a.length(), b.length());
    if (la - lb).abs() > DART_LEG_TOL_MM {
        return Err(FacingError::Shape);
    }
    // The rotation that takes the direction of `b` to that of `a`.
    let (cos, sin) = (b.dot(a), b.perp_dot(a));
    let norm = cos.hypot(sin);
    let turn = if norm > 0.0 {
        Rigid {
            cos: cos / norm,
            sin: sin / norm,
            shift: DVec2::ZERO,
        }
    } else {
        Rigid::SAME
    };
    // About the tip if the legs are as long as each other; where they are
    // not quite, the mouth is closed all the same, and the motion is rigid.
    Ok(Rigid {
        shift: before - turn.turn(mouth),
        ..turn
    })
}

/// Adds to `out` the first `w` mm of the polyline `line`, which starts at
/// `from` (its first point is not read, `from` is not added). On the fold
/// the stretch is the straight line towards the last point. `false` if the
/// line is shorter.
fn stretch(
    line: impl DoubleEndedIterator<Item = DVec2> + Clone,
    from: DVec2,
    w: f64,
    fold: bool,
    out: &mut Vec<DVec2>,
) -> bool {
    if fold {
        let Some(far) = line.clone().next_back() else {
            return false;
        };
        let span = far - from;
        let len = span.length();
        if len < w || !len.is_finite() {
            return false;
        }
        out.push(from + span * (w / len));
        return true;
    }
    let (mut at, mut left) = (from, w);
    for p in line.skip(1) {
        let step = at.distance(p);
        if step >= left {
            out.push(at + (p - at) * (left / step));
            return true;
        }
        if step > 0.0 {
            out.push(p);
            left -= step;
            at = p;
        }
    }
    // Short by the rounding of a sum only: the whole edge.
    left <= 1e-9 && at != from
}

/// Unit normal of the segment from `a` to `b` towards the inside of the
/// piece, which the outline keeps on its left as seen on the table: with y
/// down, `(d.y, −d.x)`. Zero for a segment of no length.
fn inward(a: DVec2, b: DVec2) -> DVec2 {
    let d = (b - a).normalize_or_zero();
    DVec2::new(d.y, -d.x)
}

/// Adds to `out` the points of the arc of radius `w` about `centre` strictly
/// between the unit directions `from` and `to`, the short way round.
fn arc(centre: DVec2, from: DVec2, to: DVec2, w: f64, out: &mut Vec<DVec2>) {
    let angle = from.perp_dot(to).atan2(from.dot(to));
    // A few steps: the angle is within a turn.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = (angle.abs() / ARC_STEP).ceil() as u32;
    for k in 1..steps {
        let (sin, cos) = (angle * f64::from(k) / f64::from(steps)).sin_cos();
        let dir = DVec2::new(cos * from.x - sin * from.y, sin * from.x + cos * from.y);
        out.push(centre + w * dir);
    }
}

/// Writes into `out` the parallel of `sewn` at `w` inside the piece, from
/// the end of the line to its start, between `to_b` and `to_a`, the far
/// points of the two ends. What is left of its loops is still there.
///
/// The parallel of a polyline: each segment moved by `w` along its normal;
/// where the line turns away from the parallel, an arc about the vertex;
/// where it turns towards it, the point where the two moved segments meet,
/// `v + w (n₁ + n₂) / (1 + n₁·n₂)`. Then the points nearer to the border
/// than they should be are taken off.
fn parallel(sewn: &[DVec2], w: f64, to_b: DVec2, to_a: DVec2, out: &mut Vec<DVec2>) {
    out.clear();
    out.push(to_b);
    let last = sewn.len() - 1;
    let (end, start) = (sewn[last], sewn[0]);
    let mut after = inward(sewn[last - 1], end);
    // Where the end makes a wide angle with the border the parallel is
    // short of it: round the corner.
    arc(end, (to_b - end).normalize_or_zero(), after, w, out);
    out.push(end + w * after);
    for j in (1..last).rev() {
        let v = sewn[j];
        let before = inward(sewn[j - 1], v);
        // Positive where the line turns towards the inside.
        let turn = -before.perp_dot(after);
        if turn < 0.0 {
            out.push(v + w * after);
            arc(v, after, before, w, out);
            out.push(v + w * before);
        } else {
            let both = 1.0 + before.dot(after);
            if both < MITER_MIN {
                out.push(v + w * after);
                out.push(v + w * before);
            } else {
                out.push(v + (before + after) * (w / both));
            }
        }
        after = before;
    }
    out.push(start + w * after);
    arc(start, after, (to_a - start).normalize_or_zero(), w, out);
    // Where an end makes a narrow angle with the border the parallel goes
    // beyond it: what is outside the line of the end is cut off. Inside is
    // on the right of the way the outline runs (orient2d < 0, y down).
    let count = out[1..]
        .iter()
        .rposition(|p| orient2d(to_a, start, *p) < 0.0)
        .map_or(0, |k| k + 1);
    out.truncate(1 + count);
    let skip = out[1..]
        .iter()
        .position(|p| orient2d(end, to_b, *p) < 0.0)
        .unwrap_or(out.len() - 1);
    out.drain(1..=skip);
    // The parallel is where the border is `w` away: what is nearer to
    // another stretch of it goes (the inside of a loop, the spike of a
    // jog): the offset of a curve by distance, as for the pockets of Held,
    // "On the Computational Geometry of Pocket Machining" (1991).
    let mut first = true;
    out.retain(|p| std::mem::take(&mut first) || !nearer(sewn, *p, KEEP * w));
    out.push(to_a);
}

/// Cuts the loops off the open polyline `line`: where a segment meets a
/// later one, what is between the two goes, and the point where they meet
/// takes its place.
fn unloop(line: &mut Vec<DVec2>) {
    let mut at = 0;
    while at + 3 < line.len() {
        let (a, b) = (line[at], line[at + 1]);
        let hit = (at + 2..line.len() - 1)
            .rev()
            .find(|&later| meet(a, b, line[later], line[later + 1]));
        if let Some(later) = hit {
            let (c, span) = (line[later], line[later + 1] - line[later]);
            let along = (c - a).perp_dot(span) / (b - a).perp_dot(span);
            line[at + 1] = if along.is_finite() {
                a + (b - a) * along.clamp(0.0, 1.0)
            } else {
                c
            };
            line.drain(at + 2..=later);
        }
        at += 1;
    }
}

/// Writes into `out` the polyline `line` sampled every [`INNER_STEP_MM`] or
/// a little less, with the same ends, and smoothed.
fn even_out(line: &[DVec2], out: &mut Vec<DVec2>) {
    out.clear();
    let total = length(line);
    // Some hundreds of steps at most: a border is a few metres long.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = ((total / INNER_STEP_MM).ceil().clamp(1.0, 4096.0)) as u32;
    let step = total / f64::from(steps);
    let (Some(&first), Some(&last)) = (line.first(), line.last()) else {
        return;
    };
    out.push(first);
    let (mut walked, mut k) = (0.0, 1);
    for pair in line.windows(2) {
        let len = pair[0].distance(pair[1]);
        if len == 0.0 {
            continue;
        }
        while k < steps && f64::from(k) * step <= walked + len {
            let t = (f64::from(k) * step - walked) / len;
            out.push(pair[0].lerp(pair[1], t));
            k += 1;
        }
        walked += len;
    }
    out.push(last);
    for _ in 0..SMOOTH_PASSES {
        let mut before = first;
        for i in 1..out.len().saturating_sub(1) {
            let here = out[i];
            out[i] = 0.25 * (before + 2.0 * here + out[i + 1]);
            before = here;
        }
    }
}

/// Length of a polyline, mm.
fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The square of the distance from `p` to the polyline `line`, the point of
/// the line nearest to it, and the point of the line the segment it is on
/// ends at. Infinite for a line without segments.
fn nearest(line: &[DVec2], p: DVec2) -> (f64, DVec2, usize) {
    let mut best = (f64::INFINITY, p, 0);
    for (i, pair) in line.windows(2).enumerate() {
        if off_box(pair[0], pair[1], p) >= best.0 {
            continue;
        }
        let (a, span) = (pair[0], pair[1] - pair[0]);
        let t = ((p - a).dot(span) / span.length_squared()).clamp(0.0, 1.0);
        let foot = if t.is_finite() { a + span * t } else { a };
        let d = foot.distance_squared(p);
        if d < best.0 {
            best = (d, foot, i + 1);
        }
    }
    best
}

/// The square of the distance from `p` to the box of the segment `a b`: no
/// more than that to the segment.
fn off_box(a: DVec2, b: DVec2, p: DVec2) -> f64 {
    let off = (a.min(b) - p).max(p - a.max(b)).max(DVec2::ZERO);
    off.length_squared()
}

/// Whether `p` is nearer than `reach` to the polyline `line`.
fn nearer(line: &[DVec2], p: DVec2, reach: f64) -> bool {
    let reach = reach * reach;
    line.windows(2).any(|pair| {
        if off_box(pair[0], pair[1], p) >= reach {
            return false;
        }
        let (a, span) = (pair[0], pair[1] - pair[0]);
        let t = ((p - a).dot(span) / span.length_squared()).clamp(0.0, 1.0);
        let foot = if t.is_finite() { a + span * t } else { a };
        foot.distance_squared(p) < reach
    })
}

/// The strip of a part while it is checked against its piece.
struct Strip<'a> {
    /// The first and the last edge of the border on the piece.
    own: [usize; 2],
    /// The edges the two ends run along.
    along: [usize; 2],
    width: f64,
    /// The inner edge, from end B to end A.
    inner: &'a [DVec2],
    /// Per point of it, the stretch of the border it is nearest to.
    side: &'a [u32],
    /// The motion of each stretch.
    motions: &'a [Rigid],
}

impl Strip<'_> {
    /// Whether the inner edge stays inside the piece `outline`: it meets no
    /// edge of it, and leaves both ends towards the inside.
    ///
    /// The piece is read with its darts sewn ([`sewn_outline`]): a dart
    /// that is sewn is flat on both sides of its seam (a cone is flat but
    /// at its tip), so the strip may lie over it, but not leave the piece
    /// through its mouth. The edges between the first and the last of the
    /// border do not count: they are the border and its own darts. Each
    /// segment is read where it is on the piece: moved back by the motion
    /// of the stretch of the border it is nearest to.
    fn stays_inside(&self, outline: &PatternPiece, sewn_dart: &dyn Fn(usize) -> bool) -> bool {
        let sides = outline.edges.len();
        let count = self.inner.len();
        let (Some(&start), Some(&end)) = (
            outline.edge_points(self.own[0]).first(),
            outline.edge_points(self.own[1]).last(),
        ) else {
            return false;
        };
        if count < 3 || self.side.len() != count || sides == 0 {
            return false;
        }
        let back = |k: usize| {
            let motion = self.motions.get(self.side[k] as usize);
            motion.map_or(Rigid::SAME, |m| m.inverse())
        };
        // Segment `k` of the inner edge, where it is on the piece.
        let on_piece = |k: usize| {
            let back = back(k);
            (back.apply(self.inner[k]), back.apply(self.inner[k + 1]))
        };
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for k in 0..count - 1 {
            let (from, to) = on_piece(k);
            low = low.min(from).min(to);
            high = high.max(from).max(to);
        }
        let span = (self.own[1] + sides - self.own[0]) % sides;
        let clear = sewn_outline(outline, sewn_dart, &mut |edge, a, b| {
            let own = (edge + sides - self.own[0]) % sides <= span;
            // Most of the outline is nowhere near the strip.
            if own || a.max(b).cmplt(low).any() || a.min(b).cmpgt(high).any() {
                return true;
            }
            (0..count - 1).all(|k| {
                let (from, to) = on_piece(k);
                // The two ends of the inner edge are on the outline: on the
                // edges the ends of the part run along, within the width of
                // the border, and at a corner if an end is as long as its
                // edge.
                let at_b = k == 0 && edge == self.along[1] && a.distance(end) <= self.width;
                let at_a =
                    k == count - 2 && edge == self.along[0] && b.distance(start) <= self.width;
                let on_outline = match k {
                    0 => Some(from),
                    _ if k == count - 2 => Some(to),
                    _ => None,
                };
                let touches = on_outline.is_some_and(|p| {
                    a.distance(p) <= ANCHOR_TOL_MM || b.distance(p) <= ANCHOR_TOL_MM
                });
                at_b || at_a || touches || !meet(from, to, a, b)
            })
        });
        clear
            && [1, count - 2]
                .into_iter()
                .all(|k| strictly_inside(outline, sewn_dart, back(k).apply(self.inner[k])))
    }
}

/// Calls `each` with every segment of the outline with its darts sewn, and
/// the edge it is on: the legs of a dart (`sewn_dart`) are one segment
/// across its mouth, on the first of them. Stops and gives `false` as soon
/// as `each` does.
fn sewn_outline(
    outline: &PatternPiece,
    sewn_dart: &dyn Fn(usize) -> bool,
    each: &mut dyn FnMut(usize, DVec2, DVec2) -> bool,
) -> bool {
    let mut mouth: Option<(usize, DVec2)> = None;
    for edge in 0..outline.edges.len() {
        let line = outline.edge_points(edge);
        let Some(&first) = line.first() else {
            continue;
        };
        if sewn_dart(edge) {
            mouth.get_or_insert((edge, first));
            continue;
        }
        if let Some((leg, from)) = mouth.take()
            && !each(leg, from, first)
        {
            return false;
        }
        for pair in line.windows(2) {
            if !each(edge, pair[0], pair[1]) {
                return false;
            }
        }
    }
    // A dart at the end of the outline: its mouth closes on the first point.
    match (mouth, outline.points.first()) {
        (Some((leg, from)), Some(&first)) => each(leg, from, first),
        _ => true,
    }
}

/// Whether `p` is inside the piece `outline` with its darts sewn
/// ([`sewn_outline`]) and not on its outline, decided exactly: the half
/// line from `p` towards larger x crosses the outline an odd number of
/// times (the crossing number; Shimrat 1962, with the half-open rule for
/// the vertices).
fn strictly_inside(outline: &PatternPiece, sewn_dart: &dyn Fn(usize) -> bool, p: DVec2) -> bool {
    let mut inside = false;
    let off = sewn_outline(outline, sewn_dart, &mut |_, a, b| {
        if (a.y > p.y) == (b.y > p.y) {
            return true;
        }
        let turn = orient2d(a, b, p);
        // The segment passes the level of `p` beyond it if `p` is on its
        // left as it goes towards larger y, on its right as it comes back.
        if (turn > 0.0) == (b.y > a.y) {
            inside = !inside;
        }
        turn != 0.0
    });
    off && inside
}

/// Whether the closed segments `a b` and `c d` have a point in common,
/// decided exactly.
fn meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    if a.max(b).cmplt(c.min(d)).any() || c.max(d).cmplt(a.min(b)).any() {
        return false;
    }
    let (c_side, d_side) = (orient2d(a, b, c), orient2d(a, b, d));
    if (c_side > 0.0 && d_side > 0.0) || (c_side < 0.0 && d_side < 0.0) {
        return false;
    }
    let (a_side, b_side) = (orient2d(c, d, a), orient2d(c, d, b));
    // Four points on one line: the boxes overlap, so the segments do.
    !((a_side > 0.0 && b_side > 0.0) || (a_side < 0.0 && b_side < 0.0))
}

/// Whether the closed polygon `points` (the closing point not repeated) is
/// simple and runs as the outline of a piece does, decided exactly: no two
/// segments have a point in common but the end two neighbours share.
fn is_simple(points: &[DVec2]) -> bool {
    let n = points.len();
    if n < 3 {
        return false;
    }
    let at = |i: usize| points[i % n];
    let mut area = 0.0;
    for i in 0..n {
        let (a, b, c) = (at(i), at(i + 1), at(i + 2));
        area += a.perp_dot(b);
        // Two neighbours: no length, or folded back on each other.
        if a == b || (orient2d(a, b, c) == 0.0 && (b - a).dot(c - b) <= 0.0) {
            return false;
        }
        for j in i + 2..n {
            if (i == 0 && j == n - 1) || !meet(a, b, at(j), at(j + 1)) {
                continue;
            }
            return false;
        }
    }
    // Counter-clockwise on the table, where y is down.
    area < 0.0
}

/// Whether `p` is inside the closed polygon `points` (the closing point not
/// repeated) and not on it, decided exactly by the crossing number, as
/// [`strictly_inside`].
fn holds(points: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    for (i, &a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        if (a.y > p.y) == (b.y > p.y) {
            continue;
        }
        let turn = orient2d(a, b, p);
        if turn == 0.0 {
            return false;
        }
        if (turn > 0.0) == (b.y > a.y) {
            inside = !inside;
        }
    }
    inside
}

/// An index as `u32`: a garment has far fewer than four billion of anything.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
