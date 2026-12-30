//! The bag of a pocket in a seam (M8 §2.7): one fixed shape hung on a stretch
//! of the seam line of a piece of the garment.
//!
//! # What it is
//!
//! [`pocket_bag`] reads one edge of the outline of a piece and a stretch of
//! it, given by two distances along the edge from its upper end. It writes a
//! [`PatternPiece`] of two edges, in the frame of the piece:
//!
//! - **edge 0**, the sewn edge: the points of the stretch themselves, bit for
//!   bit, so that it is as long as the stretch and falls on it. Its two ends
//!   are new points on the segments of the edge they cut.
//! - **edge 1**, the bag: a fixed shape on the other side of the seam, as
//!   if the piece went on beyond it. The same right side as the piece
//!   therefore, and nothing is ever mirrored.
//!
//! # The frame of the bag
//!
//! The bag hangs along the chord of the stretch, from its upper end `T` to
//! its lower end `B`: `s` runs along the chord from `T`, `t` across it, away
//! from the piece. The bag is the polygon
//!
//! ```text
//!   T ── (0, out) ── (depth, out) ── (depth, heel) ── B
//! ```
//!
//! with its three corners rounded, where `out` is [`POCKET_WIDTH_MM`] beyond
//! the point of the stretch nearest to the piece: the bag is that wide and
//! [`POCKET_DEPTH_MM`] deep whatever way the seam bends. Along the seam and
//! not along the grain, because the bag is sewn to the seam, and on the body
//! a side seam hangs plumb whatever its slant on the table.
//!
//! # The direction of the outline
//!
//! An outline runs counter-clockwise on the table with the piece on its
//! left ([`crate::outline`]). The bag is on the other side of the seam from
//! its piece, so its sewn edge runs **against** the edge of the piece: edge
//! 0 starts at the upper end `T` when the edge of the piece ends there
//! (`top_first` false), and at the lower end `B` when the edge of the piece
//! starts there (`top_first` true). [`sewn_from_top`] says which.
//!
//! # Never a wrong bag
//!
//! Before giving it, [`pocket_bag`] checks, and answers
//! [`PocketError::Shape`] otherwise:
//!
//! - the stretch goes steadily down its chord and stays as near to it as an
//!   arc of radius [`POCKET_RADIUS_MIN_MM`] does: a tighter seam would not
//!   take the same bag on its two pieces;
//! - the bag goes at least [`POCKET_BELOW_MIN_MM`] below the stretch;
//! - the outline is a simple polygon the right way round, decided with the
//!   exact predicate (`orient2d`, Shewchuk 1997, "Adaptive Precision
//!   Floating-Point Arithmetic and Fast Robust Geometric Predicates");
//! - the sewn edge is as long as asked within [`POCKET_LENGTH_TOL_MM`];
//! - a circle of radius [`POCKET_ROOM_MIN_MM`] fits inside: a hand goes in.
//!
//! No allocation once the buffers have grown; the same input gives the same
//! bytes.

use std::f64::consts::PI;

use glam::DVec2;
use mou_math::orient2d;

use crate::outline::{Contact, PatternEdge, PatternPiece};
use crate::piece::{NO_ARC, RimKind};

/// How far below the waist of the body the sewn stretch starts, mm.
pub const POCKET_TOP_MM: f64 = 70.0;

/// How far the sewn stretch goes beyond each end of the opening, mm.
pub const POCKET_PAST_MM: f64 = 20.0;

/// Width of the bag across the seam, mm, from the point of the stretch
/// nearest to the piece.
pub const POCKET_WIDTH_MM: f64 = 150.0;

/// Depth of the bag along the chord of the stretch, mm, from its upper end.
pub const POCKET_DEPTH_MM: f64 = 270.0;

/// The least margin of the garment along the stretch, mm.
pub const POCKET_MARGIN_MIN_MM: f64 = 15.0;

/// Radius of the circle that must fit inside the bag, mm: a hand.
pub const POCKET_ROOM_MIN_MM: f64 = 55.0;

/// The tightest arc a stretch may follow, mm.
pub const POCKET_RADIUS_MIN_MM: f64 = 150.0;

/// How far below the lower end of the stretch the bag must go, mm: less
/// than the 30 mm left by the longest stretch there is (an opening of 200 mm
/// and [`POCKET_PAST_MM`] at each end), which must not hang on a rounding.
pub const POCKET_BELOW_MIN_MM: f64 = 25.0;

/// How far from the chord the lower inner corner of the bag is, mm: the bag
/// leaves the seam at its lower end at an angle and not along it.
pub const POCKET_HEEL_MM: f64 = 30.0;

/// What the sewn edge may differ from the stretch asked, mm.
pub const POCKET_LENGTH_TOL_MM: f64 = 0.01;

/// Radii of the rounded corners of the bag, mm: upper outer, lower outer,
/// lower inner.
const ROUND_MM: [f64; 3] = [40.0, 50.0, 30.0];

/// A vertex of the edge nearer than this to an end of the stretch is left
/// out, mm: no segment shorter than this in the sewn edge.
const SPAN_TOL_MM: f64 = 1e-6;

/// What a stretch may be farther from its chord than the arc of radius
/// [`POCKET_RADIUS_MIN_MM`] of its length, mm: an outline is a polyline.
const BULGE_SLACK_MM: f64 = 0.5;

/// A rounded corner has a point every so much of its turn.
const ARC_STEP: f64 = PI / 12.0;

/// How far inside the outer side and the bottom of the bag the name is
/// tried, mm.
const LABEL_INSET_MM: [f64; 3] = [58.0, 66.0, 75.0];

/// "No curve" in [`PatternEdge::curve`].
const NO_CURVE: u32 = u32::MAX;

/// What [`pocket_bag`] reads.
#[derive(Debug, Clone, Copy)]
pub struct PocketInput<'a> {
    /// The seam line of the piece of the garment.
    pub outline: &'a PatternPiece,
    /// The edge of `outline` the bag is sewn to.
    pub edge: u32,
    /// Where the sewn stretch starts and ends, mm along the edge **from its
    /// upper end**, the smaller first.
    pub span_mm: [f64; 2],
    /// Whether the upper end of the edge is its first point; otherwise its
    /// last.
    pub top_first: bool,
}

/// Why there is no bag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PocketError {
    /// The edge ends before the stretch does.
    Short,
    /// The stretch gives no bag that is right. See the [module docs](self).
    Shape,
}

/// Buffers of [`pocket_bag`], reused from one bag to the next.
#[derive(Debug, Default)]
pub struct PocketWorkspace {
    /// The stretch, from its upper end.
    stretch: Vec<DVec2>,
}

impl PocketWorkspace {
    /// Empty buffers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// Whether edge 0 of the bag starts at the upper end of the stretch: it runs
/// against the edge of the piece. See the [module docs](self).
#[must_use]
pub fn sewn_from_top(top_first: bool) -> bool {
    !top_first
}

/// Writes into `out` the bag of the pocket sewn to the stretch `i.span_mm`
/// of edge `i.edge`. See the [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `out` and
/// `ws` held before. Does not allocate once they have grown.
///
/// # Errors
///
/// [`PocketError`]: there is no bag, and `out` is left empty.
pub fn pocket_bag(
    i: &PocketInput<'_>,
    ws: &mut PocketWorkspace,
    out: &mut PatternPiece,
) -> Result<(), PocketError> {
    out.clear();
    let done = bag(i, ws, out);
    if done.is_err() {
        out.clear();
    }
    done
}

fn bag(
    i: &PocketInput<'_>,
    ws: &mut PocketWorkspace,
    out: &mut PatternPiece,
) -> Result<(), PocketError> {
    let edge = i.outline.edge_points(i.edge as usize);
    let [from, to] = i.span_mm;
    let asked = to - from;
    if edge.len() < 2
        || !(from >= 0.0 && asked > 0.0 && to.is_finite())
        || edge.iter().any(|p| !p.is_finite())
    {
        return Err(PocketError::Shape);
    }
    stretch(edge, i.top_first, [from, to], &mut ws.stretch)?;
    let sewn = &ws.stretch;
    let (Some(&top), Some(&bottom)) = (sewn.first(), sewn.last()) else {
        return Err(PocketError::Short);
    };

    // The frame of the bag: `along` down the chord, `across` away from the
    // piece. A piece is on the left of its outline, where y is down: on the
    // side (d.y, -d.x) of a segment along d. The edge runs down the chord if
    // its upper end is its first point, up it otherwise.
    let chord = top.distance(bottom);
    if chord <= 0.0 || POCKET_DEPTH_MM - chord < POCKET_BELOW_MIN_MM {
        return Err(PocketError::Shape);
    }
    let along = (bottom - top) / chord;
    let across = if i.top_first {
        DVec2::new(-along.y, along.x)
    } else {
        DVec2::new(along.y, -along.x)
    };

    // The stretch goes steadily down the chord, no farther from it than the
    // arc of the tightest radius and of its length: R (1 - cos(L / 2R)).
    let half_turn = (0.5 * asked / POCKET_RADIUS_MIN_MM).min(0.5 * PI);
    let bulge_max = POCKET_RADIUS_MIN_MM * (1.0 - half_turn.cos()) + BULGE_SLACK_MM;
    let (mut before, mut nearest) = (f64::NEG_INFINITY, 0.0_f64);
    for p in sewn {
        let (s, t) = ((p - top).dot(along), (p - top).dot(across));
        if s <= before || t.abs() > bulge_max {
            return Err(PocketError::Shape);
        }
        before = s;
        nearest = nearest.min(t);
    }
    let outer = nearest + POCKET_WIDTH_MM;
    let at = |s: f64, t: f64| top + along * s + across * t;

    // The outline, with the bag on its left: the sewn edge against the edge
    // of the piece, then the bag from where that ends round to its start.
    let corners = [
        at(0.0, outer),
        at(POCKET_DEPTH_MM, outer),
        at(POCKET_DEPTH_MM, POCKET_HEEL_MM),
    ];
    if i.top_first {
        out.points.extend(sewn.iter().rev());
        let path = [top, corners[0], corners[1], corners[2], bottom];
        for k in 0..3 {
            round(
                path[k],
                path[k + 1],
                path[k + 2],
                ROUND_MM[k],
                &mut out.points,
            );
        }
        out.points.push(bottom);
    } else {
        out.points.extend_from_slice(sewn);
        let path = [bottom, corners[2], corners[1], corners[0], top];
        for k in 0..3 {
            let radius = ROUND_MM[2 - k];
            round(path[k], path[k + 1], path[k + 2], radius, &mut out.points);
        }
        out.points.push(top);
    }
    let count = close(small(sewn.len() - 1), out);

    let ring = &out.points[..count as usize];
    if (out.edges[0].len_mm - asked).abs() > POCKET_LENGTH_TOL_MM || !is_simple(ring) {
        return Err(PocketError::Shape);
    }

    // The name where the bag is widest, of a few places beside the stretch
    // and below it.
    let low = POCKET_DEPTH_MM - LABEL_INSET_MM[0];
    let (mut label, mut room) = (top, 0.0);
    for s in [
        0.5 * chord,
        0.75 * chord,
        chord,
        f64::midpoint(chord, low),
        low,
    ] {
        for inset in LABEL_INSET_MM {
            let p = at(s, outer - inset);
            let clear = clear_of(&out.points, p);
            if clear > room {
                (label, room) = (p, clear);
            }
        }
    }
    if room < POCKET_ROOM_MIN_MM || !holds(ring, label) {
        return Err(PocketError::Shape);
    }
    out.label_at = label;
    out.label_room_mm = room;
    // The grain upright through the name, as that of the piece, inside the
    // circle that is inside the bag; from its lower end to its upper one,
    // and y is down.
    let half = DVec2::new(0.0, 0.9 * room);
    out.grain = [label + half, label - half];
    Ok(())
}

/// Fills in the edges, the box and the rest of the outline `out` from its
/// points, closed: the sewn edge ends at point `turn`, where the bag starts.
/// Returns the index of the closing point.
fn close(turn: u32, out: &mut PatternPiece) -> u32 {
    let count = small(out.points.len() - 1);
    out.rim_at.extend(0..=count);
    let (mut min, mut max) = (out.points[0], out.points[0]);
    for p in &out.points {
        min = min.min(*p);
        max = max.max(*p);
    }
    out.bbox = [min, max];
    for (first, last) in [(0, turn), (turn, count)] {
        out.edges.push(PatternEdge {
            arc: NO_ARC,
            curve: NO_CURVE,
            kind: RimKind::Free,
            line: first..last + 1,
            len_mm: length(&out.points[first as usize..=last as usize]),
        });
    }
    out.contact = Contact::None;
    count
}

/// Writes into `out` the stretch `[from, to]` of the polyline `edge`,
/// measured from its first point if `top_first` and from its last otherwise,
/// from its upper end: the vertices of the edge inside it, bit for bit,
/// between two new points on the segments it cuts.
pub(crate) fn stretch(
    edge: &[DVec2],
    top_first: bool,
    [from, to]: [f64; 2],
    out: &mut Vec<DVec2>,
) -> Result<(), PocketError> {
    out.clear();
    let last = edge.len() - 1;
    let at = |j: usize| if top_first { edge[j] } else { edge[last - j] };
    let mut run = 0.0;
    for j in 0..last {
        let (p, q) = (at(j), at(j + 1));
        let len = p.distance(q);
        let next = run + len;
        if len <= 0.0 || (out.is_empty() && next <= from) {
            run = next;
            continue;
        }
        if out.is_empty() {
            // `from - run` is zero at a vertex, and the point is the vertex.
            out.push(p + (q - p) * ((from - run) / len));
        }
        if next < to - SPAN_TOL_MM {
            if next > from + SPAN_TOL_MM {
                out.push(q);
            }
            run = next;
            continue;
        }
        let part = (to - run) / len;
        out.push(if part >= 1.0 { q } else { p + (q - p) * part });
        return Ok(());
    }
    Err(PocketError::Short)
}

/// Appends to `out` the corner `corner` of the path `before`, `corner`,
/// `after`, rounded with radius `radius`: the arc tangent to its two sides
/// (a fillet), from the side it comes by to the side it leaves by, a point
/// every [`ARC_STEP`] of its turn.
pub(crate) fn round(before: DVec2, corner: DVec2, after: DVec2, radius: f64, out: &mut Vec<DVec2>) {
    let comes = (corner - before).normalize_or_zero();
    let leaves = (after - corner).normalize_or_zero();
    let turn = comes.perp_dot(leaves).atan2(comes.dot(leaves));
    // The arc touches each side `r tan(turn / 2)` from the corner, and its
    // centre is `r` from the first of those points, on the side of the turn.
    let reach = radius * (0.5 * turn.abs()).tan();
    let first = corner - comes * reach;
    let centre = first + comes.perp() * radius.copysign(turn);
    let spoke = first - centre;
    let steps = (turn.abs() / ARC_STEP).ceil().max(1.0);
    let mut step = 0.0;
    while step <= steps {
        let (sin, cos) = (turn * step / steps).sin_cos();
        out.push(centre + DVec2::new(spoke.x * cos - spoke.y * sin, spoke.x * sin + spoke.y * cos));
        step += 1.0;
    }
}

/// Length of the polyline `line`.
pub(crate) fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// How far `p` is from the polyline `line`.
pub(crate) fn clear_of(line: &[DVec2], p: DVec2) -> f64 {
    let mut least = f64::INFINITY;
    for w in line.windows(2) {
        let (a, d) = (w[0], w[1] - w[0]);
        let part = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        least = least.min((a + d * part).distance_squared(p));
    }
    least.sqrt()
}

/// Whether the segments `a b` and `c d` have a point in common, decided
/// exactly. Their boxes first: comparisons of coordinates are exact, and
/// nearly every pair of segments of an outline ends there.
pub(crate) fn meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let (low, high) = (a.min(b), a.max(b));
    let (other_low, other_high) = (c.min(d), c.max(d));
    if high.x < other_low.x || other_high.x < low.x || high.y < other_low.y || other_high.y < low.y
    {
        return false;
    }
    let (c_side, d_side) = (orient2d(a, b, c), orient2d(a, b, d));
    if (c_side > 0.0 && d_side > 0.0) || (c_side < 0.0 && d_side < 0.0) {
        return false;
    }
    let (a_side, b_side) = (orient2d(c, d, a), orient2d(c, d, b));
    !((a_side > 0.0 && b_side > 0.0) || (a_side < 0.0 && b_side < 0.0))
}

/// Whether the closed polygon `points` (the closing point not repeated) is
/// simple and runs as the outline of a piece does, decided exactly: no two
/// segments have a point in common but the end two neighbours share.
pub(crate) fn is_simple(points: &[DVec2]) -> bool {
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
/// repeated) and not on it, decided exactly by the crossing number.
pub(crate) fn holds(points: &[DVec2], p: DVec2) -> bool {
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

/// An index as `u32`: an outline has far fewer than four billion points.
pub(crate) fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
