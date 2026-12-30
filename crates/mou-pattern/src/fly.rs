//! The fly of the trousers (M8, `docs/plans/M8-patta.md`): the facing behind
//! the side that lies over, the shield behind the zip, and the line of the
//! topstitching.
//!
//! # Which way round the facing is
//!
//! The facing is **one** piece, cut once, and it is not symmetric. Drawn the
//! wrong way round it cannot be sewn: so here is the sewing, step by step,
//! every piece named by the shape it shows with the **right side of the
//! fabric up**, as all outlines are ([`crate::outline`]).
//!
//! 1. The front that lies over lies on the table, right side up. Call `S` the
//!    strip of it along the centre, from the waist down, [`FLY_WIDTH_MM`] wide.
//! 2. The facing is laid on it right sides together, so **face down**, its
//!    sewn edge and its waist on those of the front. Seen from above it covers
//!    `S`: face down it has the shape `S`.
//! 3. Turned over, right side up, it has the shape of the mirror image of
//!    `S`. That is what is drawn.
//! 4. Once sewn it is folded to the inside about that seam, and lies under the
//!    front wrong side on wrong side: from above it covers `S` again, and the
//!    topstitching, done on the right side of the front, catches it.
//!
//! The outline given here is one front of the two, and the other is its
//! mirror image. Hence two cases ([`FlyInput::over_is_copy`]):
//!
//! | who lies over | its strip `S` | the facing, `mirror(S)` |
//! |---|---|---|
//! | the copy | the mirror image of the strip of the outline | **the strip of the outline as it is** |
//! | the outline itself | the strip of the outline | **its mirror image** |
//!
//! This is not the bag of a pocket ([`crate::pocket`]), which hangs beyond the
//! seam as if the piece went on: there the sewn edge is that of the piece
//! itself, on the other side of the cloth. A facing is folded back under the
//! piece it is sewn to and has to follow its edge there, bends included; so
//! the bends of the sewn edge are mirrored with all the rest.
//!
//! The mirror is upright, through the upper end of the centre, and not along
//! the centre: the centre of the reference trousers leans by 13 to 16 degrees,
//! and a mirror along it would turn the grain by twice as much. Only an
//! upright one leaves the grain of the front upright on the facing. The two
//! images differ by a turn on the table and by nothing else.
//!
//! # The outline of the facing
//!
//! Four edges, with the sewn one first, in the order of an outline
//! (counter-clockwise on the table). The free edge is always edge
//! [`FLY_FREE_EDGE`]; the other two change places with the way the sewn edge
//! runs ([`sewn_from_top`], [`waist_edge`]):
//!
//! - **sewn**: the centre from the waist to the end of the opening, its
//!   points those of the edge of the front, or their image;
//! - **below**: the centre for [`FLY_BELOW_MM`] more. Nothing is sewn to it;
//!   it takes the margin of the sewn edge, so that the two cut edges lie on
//!   each other;
//! - **free**: across, round a corner of [`FLY_ROUND_MM`] and up to the waist,
//!   [`FLY_WIDTH_MM`] from the chord of the opening. No margin;
//! - **waist**: the edge of the front beside the centre, point by point: the
//!   waistband takes both.
//!
//! # Never a wrong facing
//!
//! [`fly_facing`] gives none where the opening bends
//! ([`FlyError::Curved`]), where the centre is too short for it
//! ([`FlyError::Short`]), and ([`FlyError::Shape`]) where a dart opens in the
//! strip, where the strip leaves the front, or where the outline is not a
//! simple polygon the right way round. The last two are decided with the exact
//! predicate (`orient2d`, Shewchuk 1997, "Adaptive Precision Floating-Point
//! Arithmetic and Fast Robust Geometric Predicates").
//!
//! No allocation once the buffers have grown; the same input gives the same
//! bytes.

use glam::DVec2;

use crate::outline::{PatternEdge, PatternPiece};
use crate::piece::{NO_ARC, RimKind};
use crate::pocket::{PocketError, clear_of, holds, is_simple, length, meet, round, small, stretch};

/// Width of the facing from the chord of the opening, mm.
pub const FLY_WIDTH_MM: f64 = 40.0;

/// How far below the opening the facing goes, mm along the centre.
pub const FLY_BELOW_MM: f64 = 25.0;

/// Width of the shield once folded, mm.
pub const FLY_SHIELD_MM: f64 = 40.0;

/// How far below the opening the shield goes, mm.
pub const FLY_SHIELD_BELOW_MM: f64 = 35.0;

/// How far beyond the centre the side that lies under goes, mm: the margin of
/// 15 mm folded at 10. The zip and the shield are sewn to that fold.
pub const FLY_UNDER_MM: f64 = 5.0;

/// How far from the chord of the opening the topstitching runs, mm; the radius
/// of its bend too.
pub const FLY_STITCH_MM: f64 = 30.0;

/// How far below the opening the topstitching comes back to the centre, mm
/// along it.
pub const FLY_STITCH_BELOW_MM: f64 = 10.0;

/// What the opening may be away from its chord, mm: more, and no zip lies flat
/// in it.
pub const FLY_BENT_MM: f64 = 3.0;

/// Radius of the lower corner of the facing, mm.
pub const FLY_ROUND_MM: f64 = 35.0;

/// What the sewn edge may differ from the opening asked, mm.
pub const FLY_LENGTH_TOL_MM: f64 = 0.01;

/// The free edge of the facing, whichever way it was drawn.
pub const FLY_FREE_EDGE: u32 = 2;

/// The opening starts at the upper end of the centre within this, mm: below
/// it the two are one point.
const AT_TOP_MM: f64 = 1e-6;

/// A length measured twice, by [`straight_run_mm`] and by [`fly_facing`], is
/// the same within this, mm.
const ROUNDING_MM: f64 = 1e-6;

/// The bottom of the facing is straight for at least this much before its
/// rounded corner, mm.
const HEEL_MIN_MM: f64 = 1.0;

/// The two ends of the free edge are on the outline of the front: whether the
/// rest leaves it is looked at from this far inside, mm.
const INSET_MM: f64 = 0.5;

/// The least room for the name, mm: with less, the strip is not a strip.
const ROOM_MIN_MM: f64 = 12.0;

/// Where the name is tried, as shares of the opening from the waist.
const LABEL_AT: [f64; 3] = [0.5, 0.65, 0.35];

/// Half the length of the grain line, mm: the first that stays
/// [`GRAIN_CLEAR_MM`] inside.
const GRAIN_HALF_MM: [f64; 3] = [60.0, 45.0, 30.0];

/// How far from the outline the ends of the grain line are, mm.
const GRAIN_CLEAR_MM: f64 = 5.0;

/// Halvings of a segment by [`straight_run_mm`]: a metre to a nanometre.
const HALVINGS: u32 = 30;

/// "No curve" in [`PatternEdge::curve`].
const NO_CURVE: u32 = u32::MAX;

/// What [`fly_facing`] and [`fly_stitch`] read.
#[derive(Debug, Clone, Copy)]
pub struct FlyInput<'a> {
    /// The seam line of the front, as drawn: right side of the fabric up.
    pub outline: &'a PatternPiece,
    /// The edge of `outline` on the centre front.
    pub edge: u32,
    /// Where the opening starts and ends, mm along the edge **from its upper
    /// end**, the smaller first. It starts at the waist: the first is 0.
    pub open_mm: [f64; 2],
    /// Whether the upper end of the edge is its first point; otherwise its
    /// last.
    pub top_first: bool,
    /// Whether the front that lies over is the mirrored copy of `outline`;
    /// otherwise `outline` itself. See the [module docs](self).
    pub over_is_copy: bool,
}

/// Why there is no fly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlyError {
    /// The opening is farther than [`FLY_BENT_MM`] from its chord.
    Curved,
    /// The centre ends before the facing does.
    Short,
    /// The front gives no facing that is right. See the [module docs](self).
    Shape,
}

/// Buffers of [`fly_facing`], reused from one facing to the next. All in the
/// frame of the front.
#[derive(Debug, Default)]
pub struct FlyWorkspace {
    /// The opening, from the waist down.
    sewn: Vec<DVec2>,
    /// The centre below it, from the end of the opening.
    below: Vec<DVec2>,
    /// The free edge, from the end of `below` to the waist.
    free: Vec<DVec2>,
    /// The waist, from the centre to the free edge.
    waist: Vec<DVec2>,
}

impl FlyWorkspace {
    /// Empty buffers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// Whether the sewn edge of the facing, edge 0, starts at the waist. See the
/// [module docs](self).
#[must_use]
pub fn sewn_from_top(top_first: bool, over_is_copy: bool) -> bool {
    // The strip as it is runs as the outline does, its image the other way.
    top_first == over_is_copy
}

/// Which edge of the facing is on the waist; the one below the opening is the
/// other of 1 and 3.
#[must_use]
pub fn waist_edge(top_first: bool, over_is_copy: bool) -> u32 {
    if sewn_from_top(top_first, over_is_copy) {
        3
    } else {
        1
    }
}

/// The frame of an opening: `s` down its chord from the waist, `t` across it
/// into the front.
#[derive(Debug, Clone, Copy)]
struct Frame {
    top: DVec2,
    along: DVec2,
    inward: DVec2,
}

impl Frame {
    /// The frame of the opening from `top` to `bottom`; `None` if they are one
    /// point.
    fn new(top: DVec2, bottom: DVec2, top_first: bool) -> Option<Self> {
        let along = (bottom - top).try_normalize()?;
        // A piece is on the left of its outline, where y is down: on the side
        // (d.y, -d.x) of a segment along d. The edge runs down the chord if
        // its upper end is its first point, up it otherwise.
        let left = DVec2::new(along.y, -along.x);
        let inward = if top_first { left } else { -left };
        Some(Self { top, along, inward })
    }

    fn at(&self, s: f64, t: f64) -> DVec2 {
        self.top + self.along * s + self.inward * t
    }

    fn s(&self, p: DVec2) -> f64 {
        (p - self.top).dot(self.along)
    }

    fn t(&self, p: DVec2) -> f64 {
        (p - self.top).dot(self.inward)
    }
}

/// Writes into `out` the facing of the fly, right side of the fabric up. See
/// the [module docs](self) for its edges and which way round it is.
///
/// Never panics. The same input gives the same bytes, whatever `out` and `ws`
/// held before. Does not allocate once they have grown.
///
/// # Errors
///
/// [`FlyError`]: there is no facing, and `out` is left empty.
pub fn fly_facing(
    i: &FlyInput<'_>,
    ws: &mut FlyWorkspace,
    out: &mut PatternPiece,
) -> Result<(), FlyError> {
    out.clear();
    let done = strip(i, ws).and_then(|frame| draw(i, ws, &frame, out));
    if done.is_err() {
        out.clear();
    }
    done
}

/// The strip of the front the facing covers, into `ws`, in the frame of the
/// front.
fn strip(i: &FlyInput<'_>, ws: &mut FlyWorkspace) -> Result<Frame, FlyError> {
    let edge = i.outline.edge_points(i.edge as usize);
    let [from, to] = i.open_mm;
    if edge.len() < 2
        || !(from.abs() <= AT_TOP_MM && to > AT_TOP_MM && to.is_finite())
        || i.outline.points.iter().any(|p| !p.is_finite())
    {
        return Err(FlyError::Shape);
    }
    let end = to + FLY_BELOW_MM;
    let part = |span, out: &mut Vec<DVec2>| {
        stretch(edge, i.top_first, span, out).map_err(|why| match why {
            PocketError::Short => FlyError::Short,
            PocketError::Shape => FlyError::Shape,
        })
    };
    part([0.0, to], &mut ws.sewn)?;
    part([to, end], &mut ws.below)?;
    let (Some(&top), Some(&bottom)) = (ws.sewn.first(), ws.sewn.last()) else {
        return Err(FlyError::Short);
    };
    // One point, found twice: the same to the bit.
    if let Some(first) = ws.below.first_mut() {
        *first = bottom;
    }

    let frame = Frame::new(top, bottom, i.top_first).ok_or(FlyError::Curved)?;
    let mut before = f64::NEG_INFINITY;
    for &p in &ws.sewn {
        let s = frame.s(p);
        if s <= before || frame.t(p).abs() > FLY_BENT_MM + ROUNDING_MM {
            return Err(FlyError::Curved);
        }
        before = s;
    }
    for &p in &ws.below[1..] {
        let s = frame.s(p);
        if s <= before {
            return Err(FlyError::Shape);
        }
        before = s;
    }

    let waist = &mut ws.waist;
    waist.clear();
    waist.push(top);
    let crossing = along_waist(i, &frame, FLY_WIDTH_MM, |p| waist.push(p))?;
    waist.push(crossing);

    // The free edge: straight across from the end of the centre, a rounded
    // corner, and up beside the opening.
    let heel = ws.below[ws.below.len() - 1];
    if frame.t(heel) > FLY_WIDTH_MM - FLY_ROUND_MM - HEEL_MIN_MM
        || frame.s(crossing) > before - FLY_ROUND_MM - HEEL_MIN_MM
    {
        return Err(FlyError::Shape);
    }
    let corner = frame.at(before, FLY_WIDTH_MM);
    ws.free.clear();
    ws.free.push(heel);
    round(heel, corner, crossing, FLY_ROUND_MM, &mut ws.free);
    ws.free.push(crossing);
    if !stays_inside(&ws.free, i.outline) {
        return Err(FlyError::Shape);
    }
    Ok(frame)
}

/// Walks the outline from the upper end of the centre into the front, as far
/// as `width_mm` from the chord of the opening: gives every vertex on the way
/// to `each`, and returns where it gets there.
///
/// The waist has to go steadily away from the centre, not steeper than half a
/// right angle all in all, and with no dart on the way.
fn along_waist(
    i: &FlyInput<'_>,
    frame: &Frame,
    width_mm: f64,
    mut each: impl FnMut(DVec2),
) -> Result<DVec2, FlyError> {
    let count = i.outline.edges.len();
    let mut last = frame.top;
    for step in 1..count {
        // The outline comes to the upper end of an edge that runs down, and
        // goes on from that of one that runs up.
        let k = if i.top_first {
            (i.edge as usize + count - step) % count
        } else {
            (i.edge as usize + step) % count
        };
        if matches!(i.outline.edges[k].kind, RimKind::Dart) {
            return Err(FlyError::Shape);
        }
        let line = i.outline.edge_points(k);
        for j in 1..line.len() {
            let p = line[if i.top_first { line.len() - 1 - j } else { j }];
            let (t0, t1) = (frame.t(last), frame.t(p));
            if t1 <= t0 {
                return Err(FlyError::Shape);
            }
            let there = t1 >= width_mm;
            let p = if there {
                last + (p - last) * ((width_mm - t0) / (t1 - t0))
            } else {
                p
            };
            if frame.s(p).abs() > width_mm {
                return Err(FlyError::Shape);
            }
            if there {
                return Ok(p);
            }
            each(p);
            last = p;
        }
    }
    Err(FlyError::Shape)
}

/// Whether the polyline `free`, whose two ends are on the outline of `front`,
/// is inside it everywhere else, decided exactly but for [`INSET_MM`] at each
/// end.
fn stays_inside(free: &[DVec2], front: &PatternPiece) -> bool {
    let last = free.len() - 1;
    let inset = |end: DVec2, next: DVec2| end + (next - end).normalize_or_zero() * INSET_MM;
    let at = |j: usize| match j {
        0 => inset(free[0], free[1]),
        j if j == last => inset(free[last], free[last - 1]),
        j => free[j],
    };
    let (mut low, mut high) = (free[0], free[0]);
    for p in free {
        low = low.min(*p);
        high = high.max(*p);
    }
    let crossed = front.points.windows(2).any(|w| {
        w[0].min(w[1]).cmple(high).all()
            && w[0].max(w[1]).cmpge(low).all()
            && (0..last).any(|j| meet(w[0], w[1], at(j), at(j + 1)))
    });
    let ring = &front.points[..front.points.len().saturating_sub(1)];
    !crossed && holds(ring, at(0))
}

/// The strip in `ws` as the facing is cut: as it is, or its mirror image.
fn draw(
    i: &FlyInput<'_>,
    ws: &FlyWorkspace,
    frame: &Frame,
    out: &mut PatternPiece,
) -> Result<(), FlyError> {
    let axis = frame.top.x;
    let turned = |p: DVec2| {
        if i.over_is_copy {
            p
        } else {
            DVec2::new(2.0 * axis - p.x, p.y)
        }
    };
    out.points.push(DVec2::ZERO);
    if sewn_from_top(i.top_first, i.over_is_copy) {
        out.points[0] = turned(frame.top);
        add_edge(out, ws.sewn.iter().map(|&p| turned(p)));
        add_edge(out, ws.below.iter().map(|&p| turned(p)));
        add_edge(out, ws.free.iter().map(|&p| turned(p)));
        add_edge(out, ws.waist.iter().rev().map(|&p| turned(p)));
    } else {
        out.points[0] = turned(ws.below[0]);
        add_edge(out, ws.sewn.iter().rev().map(|&p| turned(p)));
        add_edge(out, ws.waist.iter().map(|&p| turned(p)));
        add_edge(out, ws.free.iter().rev().map(|&p| turned(p)));
        add_edge(out, ws.below.iter().rev().map(|&p| turned(p)));
    }
    close(out);

    let ring = &out.points[..out.points.len() - 1];
    let asked = i.open_mm[1];
    if (out.edges[0].len_mm - asked).abs() > FLY_LENGTH_TOL_MM || !is_simple(ring) {
        return Err(FlyError::Shape);
    }

    let (mut label, mut room) = (frame.top, 0.0);
    for share in LABEL_AT {
        let p = turned(frame.at(share * asked, 0.5 * FLY_WIDTH_MM));
        let clear = clear_of(&out.points, p);
        if clear > room {
            (label, room) = (p, clear);
        }
    }
    if room < ROOM_MIN_MM || !holds(ring, label) {
        return Err(FlyError::Shape);
    }
    // Upright through the name, from the lower end to the upper one (y is
    // down). The strip is very nearly convex, so both ends well inside it are
    // enough; the last resort is inside the circle around the name.
    let half = GRAIN_HALF_MM
        .into_iter()
        .find(|&half| {
            [half, -half].into_iter().all(|y| {
                let end = label + DVec2::new(0.0, y);
                holds(ring, end) && clear_of(&out.points, end) >= GRAIN_CLEAR_MM
            })
        })
        .unwrap_or(0.9 * room);
    out.label_at = label;
    out.label_room_mm = room;
    out.grain = [label + DVec2::new(0.0, half), label - DVec2::new(0.0, half)];
    Ok(())
}

/// Appends to `out` the edge through `line`, whose first point is the last of
/// `out` already.
fn add_edge(out: &mut PatternPiece, line: impl Iterator<Item = DVec2>) {
    let first = out.points.len() - 1;
    out.points.extend(line.skip(1));
    out.edges.push(PatternEdge {
        arc: NO_ARC,
        curve: NO_CURVE,
        kind: RimKind::Free,
        line: small(first)..small(out.points.len()),
        len_mm: length(&out.points[first..]),
    });
}

/// Fills in the box and the rim of `out` from its points.
fn close(out: &mut PatternPiece) {
    out.rim_at.extend(0..small(out.points.len()));
    let (mut min, mut max) = (out.points[0], out.points[0]);
    for p in &out.points {
        min = min.min(*p);
        max = max.max(*p);
    }
    out.bbox = [min, max];
}

/// Writes into `out` the shield of an opening of `open_mm`: a rectangle to
/// fold in two along its length, [`FLY_SHIELD_MM`] wide once folded and
/// [`FLY_SHIELD_BELOW_MM`] longer than the opening. Returns the fold, from the
/// waist down.
///
/// Its edges, margins not counted: 0 and 2 the two long ones, which are sewn
/// together to the side that lies under; 1 the bottom; 3 the waist. A
/// rectangle has no wrong way round.
///
/// An opening that is no length leaves `out` empty.
pub fn fly_shield(open_mm: f64, out: &mut PatternPiece) -> [DVec2; 2] {
    out.clear();
    if !(open_mm > 0.0 && open_mm.is_finite()) {
        return [DVec2::ZERO; 2];
    }
    let (wide, long) = (2.0 * FLY_SHIELD_MM, open_mm + FLY_SHIELD_BELOW_MM);
    // Counter-clockwise on the table, where y is down.
    let corners = [
        DVec2::ZERO,
        DVec2::new(0.0, long),
        DVec2::new(wide, long),
        DVec2::new(wide, 0.0),
        DVec2::ZERO,
    ];
    out.points.push(corners[0]);
    for side in corners.windows(2) {
        add_edge(out, side.iter().copied());
    }
    close(out);
    // On one half, clear of the fold.
    let middle = DVec2::new(0.5 * FLY_SHIELD_MM, 0.5 * long);
    out.label_at = middle;
    out.label_room_mm = middle.min_element();
    let half = DVec2::new(0.0, 0.3 * long);
    out.grain = [middle + half, middle - half];
    [
        DVec2::new(FLY_SHIELD_MM, 0.0),
        DVec2::new(FLY_SHIELD_MM, long),
    ]
}

/// Writes into `out` the line of the topstitching on the front `i.outline`, in
/// its frame: from the waist, [`FLY_STITCH_MM`] from the chord of the opening,
/// round a bend of the same radius and to the centre [`FLY_STITCH_BELOW_MM`]
/// below the opening. It is sewn on the front that lies over only.
///
/// Empty where there is no such line; where [`fly_facing`] gives a facing
/// there is one, and it stays on it.
pub fn fly_stitch(i: &FlyInput<'_>, out: &mut Vec<DVec2>) {
    out.clear();
    let edge = i.outline.edge_points(i.edge as usize);
    let open = i.open_mm[1];
    let on_centre = |mm| point_at(edge, i.top_first, mm);
    let (Some(top), Some(bottom), Some(end)) = (
        on_centre(0.0),
        on_centre(open),
        on_centre(open + FLY_STITCH_BELOW_MM),
    ) else {
        return;
    };
    let Some(frame) = Frame::new(top, bottom, i.top_first) else {
        return;
    };
    let Ok(start) = along_waist(i, &frame, FLY_STITCH_MM, |_| {}) else {
        return;
    };
    // Where the centre has come nearer to the line the bend is tighter, so that
    // it ends on the centre and square to the chord.
    let radius = (FLY_STITCH_MM - frame.t(end)).min(FLY_STITCH_MM);
    let low = frame.s(end);
    if !(radius > 0.0 && frame.s(start) < low - radius) {
        return;
    }
    out.push(start);
    round(start, frame.at(low, FLY_STITCH_MM), end, radius, out);
    // The bend ends on the centre, or before it where the centre is farther.
    if let Some(last) = out.last_mut()
        && last.distance(end) <= ROUNDING_MM
    {
        *last = end;
    } else {
        out.push(end);
    }
}

/// How long the edge `edge` of `outline` is straight from its upper end, mm
/// along it: every shorter stretch from there ending on a vertex, and that
/// one, are within `tol_mm` of their chords. The whole edge if it is straight
/// all along; 0 if there is no such edge.
///
/// The longest opening a fly takes, with `tol_mm` = [`FLY_BENT_MM`].
#[must_use]
pub fn straight_run_mm(outline: &PatternPiece, edge: u32, top_first: bool, tol_mm: f64) -> f64 {
    let line = outline.edge_points(edge as usize);
    if line.len() < 2 || tol_mm.is_nan() || tol_mm < 0.0 || line.iter().any(|p| !p.is_finite()) {
        return 0.0;
    }
    let last = line.len() - 1;
    let at = |j: usize| if top_first { line[j] } else { line[last - j] };
    let top = at(0);
    // Whether the vertices up to `k` go steadily down the chord from the top
    // to `end`, within the tolerance of it.
    let fits = |k: usize, end: DVec2| {
        let along = (end - top).normalize_or_zero();
        let mut before = 0.0;
        (1..=k).all(|j| {
            let d = at(j) - top;
            let s = d.dot(along);
            let steady = s >= before;
            before = s;
            steady && along.perp_dot(d).abs() <= tol_mm
        })
    };
    let mut run = 0.0;
    for j in 1..=last {
        let (p, q) = (at(j - 1), at(j));
        let len = p.distance(q);
        if !fits(j - 1, q) {
            // It ends inside this segment: at its first point it still holds.
            let (mut good, mut bad) = (0.0, 1.0);
            for _ in 0..HALVINGS {
                let middle = f64::midpoint(good, bad);
                if fits(j - 1, p + (q - p) * middle) {
                    good = middle;
                } else {
                    bad = middle;
                }
            }
            return run + len * good;
        }
        run += len;
    }
    run
}

/// The point of the polyline `edge` that is `mm` along it from its upper end;
/// `None` if it is not that long.
fn point_at(edge: &[DVec2], top_first: bool, mm: f64) -> Option<DVec2> {
    let last = edge.len().checked_sub(1)?;
    let at = |j: usize| if top_first { edge[j] } else { edge[last - j] };
    let mut run = 0.0;
    for j in 0..last {
        let (p, q) = (at(j), at(j + 1));
        let len = p.distance(q);
        if len > 0.0 && mm <= run + len {
            return Some(p + (q - p) * ((mm - run) / len));
        }
        run += len;
    }
    None
}
