//! The lap of a buttoned centre (M8, `docs/plans/M8-bottoni.md`): the strip
//! beyond the centre line, the cutting line with it, the facing of the front
//! and where the buttons go.
//!
//! # The centre does not move
//!
//! The outline of a piece with a buttoned centre stops at the centre line,
//! where the two sides meet on the body and where buttonholes and buttons
//! are. The lap is given apart: it is the **mirror image, about the centre
//! line, of the first `e` mm of the piece itself**. Under it or over it lies
//! the other front, which is its twin, so neckline and hem fall on each
//! other by construction, whatever angle they reach the centre at.
//!
//! [`lap`] reads the seam line of the piece and its cutting line with no
//! margin on the centre, and gives:
//!
//! - [`Lap::strip`]: the mirror image of the seam line within `e` of the
//!   centre, a closed polygon the same way round as an outline;
//! - [`Lap::edge`]: its border, the segment `e` beyond the centre;
//! - [`Lap::cut`]: `cut ∪ mirror(cut ∩ band(e + m))` with `m` =
//!   [`LAP_MARGIN_MM`], the margin of the border: the margins of the
//!   neckline and the turned hem of the lap come from the same rule.
//!
//! [`front_facing`] gives the facing of the front: the strip and
//! [`LAP_FACING_IN_MM`] of the piece, from one end of the centre to the
//! other; less where a dart is nearer ([`Lap::facing_in_mm`]). [`buttons`] says where the buttons are along the centre.
//!
//! Where neckline or hem leave the centre at less than a right angle, their
//! margins end square short of the centre line, and the line and its image
//! would meet in a notch down to the seam line: there the notch is closed
//! straight across, so the union has a little more than its two parts.
//!
//! # How a band is cut
//!
//! A band is what a closed polygon has within a distance of the centre
//! line. The points of the polygon are told apart by that distance in
//! floating point, each once, so the answer is always that of one polygon:
//! there is a band if the polygon enters it once and leaves it once, and
//! then the band is the chain between the two crossings, closed by one
//! segment parallel to the centre. Otherwise the band would be in several
//! parts and the answer is [`LapError::Shape`].
//!
//! The image of a simple chain in a line is simple, and it is on the other
//! side of the centre from the polygon it is added to. What that does not
//! say (the new chain against the whole line, rounding included) is checked
//! with the exact predicate (`orient2d`, Shewchuk 1997, "Adaptive Precision
//! Floating-Point Arithmetic and Fast Robust Geometric Predicates") before
//! anything is given.
//!
//! # The buttons
//!
//! Along the chain of buttoned centres, from its upper end ([`buttons`]):
//! the first `Ø/2 +` [`BUTTON_TOP_MM`] from the neckline; the last
//! [`BUTTON_HEM_MM`] from a finished hem below the hips, which is left to
//! open for walking, or `Ø/2 +` [`BUTTON_SEAM_END_MM`] from the seam or from
//! the hem above the hips the chain ends at, or the belly would come out.
//! No step is longer than [`button_step_max_mm`].
//!
//! - **No bust** on the chain: the step is what divides the stretch evenly.
//! - **A bust**: one button is at its height, so that the front does not
//!   gape there, and the stretches above it and below it are each divided
//!   evenly, with a step of their own.
//!
//! A button nearer than [`BUTTON_SEAM_CLEAR_MM`] to a seam across the centre
//! is moved to that distance from it, on its own side if it fits there, and
//! left out if it fits on neither. Fewer than two: [`LapError::Short`].
//!
//! # A facing glued to that of the front
//!
//! The facing of a border that ends at the centre (a neckline, the waist of
//! a skirt) is cut on the line [`Lap::facing_in_mm`] from the centre, and
//! what it has beyond is glued to the facing of the front
//! ([`FacingJoin`]): one piece up to the shoulder. That part must be one
//! chain that leaves the line and comes back to it, one of the two at the
//! point where the border itself crosses the line; whether the whole is a
//! simple polygon is then decided exactly. Otherwise [`LapError::Shape`]:
//! the facing of the front stands alone, and the other keeps a sewn end on
//! that line.
//!
//! No allocation once the buffers have grown; the same input gives the same
//! bytes.

use glam::DVec2;
use mou_math::orient2d;

use crate::allowance::{CutLine, GRID_MM};
use crate::outline::{Contact, FOLD_STRAIGHT_TOL_MM, PatternEdge, PatternPiece};
use crate::piece::{NO_ARC, RimKind};

/// The least a lap is wide, mm.
pub const LAP_MIN_MM: f64 = 15.0;

/// How far into the piece the facing of the front goes from the centre, mm.
pub const LAP_FACING_IN_MM: f64 = 45.0;

/// The facing of the front stops this far before a dart, mm.
pub const LAP_DART_CLEAR_MM: f64 = 3.0;

/// The facing of the front goes at least this much farther into the piece
/// than the lap is wide, mm: a buttonhole is not longer than that, and has
/// this much cloth beyond its end to be sewn on. With a dart nearer there is
/// no lap.
pub const LAP_FACING_PAST_MM: f64 = 8.0;
/// How far from the end of the border [`match_corners`] looks, mm.
pub const LAP_CORNER_REACH_MM: f64 = 40.0;

/// The margin of the border of the lap, mm.
pub const LAP_MARGIN_MM: f64 = 10.0;

/// What the border of the facing may differ from [`Lap::edge`], mm.
pub const LAP_LENGTH_TOL_MM: f64 = 0.01;

/// The first button is half its width and this from the neckline, mm.
pub const BUTTON_TOP_MM: f64 = 10.0;

/// No button is nearer than this to a finished hem below the hips, mm.
pub const BUTTON_HEM_MM: f64 = 100.0;

/// No button is nearer than half its width and this to the seam a chain
/// ends at, or to a hem above the hips, mm.
pub const BUTTON_SEAM_END_MM: f64 = 15.0;

/// No button is nearer than this to a seam across the centre, mm.
pub const BUTTON_SEAM_CLEAR_MM: f64 = 15.0;

/// Two buttons are never nearer than their width and this, mm.
pub const BUTTON_GAP_MIN_MM: f64 = 5.0;

/// A point of an outline farther than this beyond the centre line is outside
/// the piece, mm.
const ON_LINE_MM: f64 = 1e-6;

/// A point of a cutting line nearer than this to the centre line is on it,
/// mm: a cutting line is on a grid of [`GRID_MM`], so its points on the
/// centre are that far from it, on either side.
const CUT_ON_LINE_MM: f64 = 2.0 * GRID_MM;

/// How far the sewn edge of a facing to glue may be from the border of the
/// piece where both cross the inner line of the facing of the front, mm.
const JOIN_TOL_MM: f64 = 1e-6;

/// "No curve" in [`PatternEdge::curve`].
const NO_CURVE: u32 = u32::MAX;

/// How wide the lap of a button of width `button_mm` is, mm: the button,
/// and never less than [`LAP_MIN_MM`].
#[must_use]
pub fn lap_mm(button_mm: f64) -> f64 {
    button_mm.max(LAP_MIN_MM)
}

/// The most two buttons of width `button_mm` are apart, mm.
#[must_use]
pub fn button_step_max_mm(button_mm: f64) -> f64 {
    if button_mm > 15.0 { 110.0 } else { 90.0 }
}

/// What [`lap`] and [`front_facing`] read.
#[derive(Debug, Clone, Copy)]
pub struct LapInput<'a> {
    /// The seam line of the piece.
    pub outline: &'a PatternPiece,
    /// Its cutting line, with no margin on the centre.
    pub cut: &'a CutLine,
    /// The edge of `outline` on the centre.
    pub edge: u32,
    /// Width of the lap, mm: [`lap_mm`].
    pub lap_mm: f64,
}

/// The lap of a piece. See the [module docs](self).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lap {
    /// The strip beyond the centre, closed (the last point is the first
    /// again), in the frame of the piece and the same way round as an
    /// outline: the centre edge against the outline, from its last point to
    /// its first; the end at that first point; the border; the end at the
    /// last point. For a centre that runs down the table that is centre,
    /// top, border, bottom.
    pub strip: Vec<DVec2>,
    /// Where the parts of `strip` meet: the index of the first point of the
    /// centre edge, of the first point of the border and of its last.
    pub turns: [u32; 3],
    /// The border: its end towards the first point of the centre edge and
    /// the one towards the last.
    pub edge: [DVec2; 2],
    /// How far into the piece its facing goes from the centre, mm:
    /// [`LAP_FACING_IN_MM`], or [`LAP_DART_CLEAR_MM`] before the nearest
    /// dart. [`front_facing`] reads it: who makes one facing for more
    /// pieces lowers it to the least of theirs.
    pub facing_in_mm: f64,
    /// The cutting line of the piece with its lap.
    pub cut: CutLine,
}

impl Lap {
    /// An empty lap.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the lap, keeping its buffers.
    pub fn clear(&mut self) {
        self.strip.clear();
        self.turns = [0; 3];
        self.edge = [DVec2::ZERO; 2];
        self.facing_in_mm = 0.0;
        self.cut.clear();
    }
}

/// Why there is no lap, no facing or no row of buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LapError {
    /// The centre is not straight.
    Bent,
    /// The piece gives no lap that is right. See the [module docs](self).
    Shape,
    /// The chain is too short for two buttons.
    Short,
}

/// Buffers of [`lap`] and [`front_facing`], reused from one piece to the
/// next.
#[derive(Debug, Default)]
pub struct LapWorkspace {
    /// The cutting line on the side of the piece, from the centre line to
    /// the centre line.
    half: Vec<DVec2>,
    /// The cutting line before it starts at its leftmost point.
    line: Vec<DVec2>,
}

impl LapWorkspace {
    /// Empty buffers.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// A facing of a border that ends at the centre, to be glued to the facing
/// of the front ([`front_facing`]).
#[derive(Debug, Clone, Copy)]
pub struct FacingJoin<'a> {
    /// The part of that facing on this piece, in the frame of the piece.
    pub part: &'a PatternPiece,
    /// Whether it is at the first point of the centre edge; otherwise at
    /// its last.
    pub top: bool,
}

/// What [`buttons`] is asked for.
#[derive(Debug, Clone, Copy)]
pub struct ButtonSpec<'a> {
    /// Width of the button, mm.
    pub mm: f64,
    /// Where the bust is along the chain, mm from its upper end, if it is
    /// on it.
    pub bust_at_mm: Option<f64>,
    /// Whether the chain ends at a hem below the hips; otherwise at a seam,
    /// or at a hem above them.
    pub to_hem: bool,
    /// Where seams cross the centre, mm from the upper end of the chain.
    pub seams_at_mm: &'a [f64],
}

/// The centre line of a piece: where it is, and which side the piece is on.
#[derive(Debug, Clone, Copy)]
struct Centre {
    /// The first point of the centre edge.
    from: DVec2,
    /// Unit vector across the line, into the piece. A piece is on the left
    /// of its outline, where y is down: on the side `(d.y, -d.x)` of a
    /// segment along `d`.
    inward: DVec2,
    /// The first and the last point of the centre edge in the ring of the
    /// outline, and how many points the ring has.
    ends: [usize; 2],
    ring: usize,
}

impl Centre {
    /// How far inside the piece `p` is from the centre line, mm.
    fn depth(&self, p: DVec2) -> f64 {
        (p - self.from).dot(self.inward)
    }

    /// The image of `p` in the centre line.
    fn mirror(&self, p: DVec2) -> DVec2 {
        p - self.inward * (2.0 * self.depth(p))
    }
}

/// The centre line of the piece of `i`, if its centre edge is straight and
/// the piece is all on one side of it with no dart within `reach`.
fn centre(i: &LapInput<'_>, reach: f64) -> Result<Centre, LapError> {
    let outline = i.outline;
    let edge = outline.edges.get(i.edge as usize).ok_or(LapError::Shape)?;
    let line = outline.edge_points(i.edge as usize);
    let ring = outline.points.len().saturating_sub(1);
    let (Some(&from), Some(&to)) = (line.first(), line.last()) else {
        return Err(LapError::Shape);
    };
    let span = to - from;
    let finite = outline.points.iter().all(|p| p.is_finite());
    if ring < 3 || line.len() < 2 || !finite || !(i.lap_mm > 0.0 && reach.is_finite()) {
        return Err(LapError::Shape);
    }
    let along = span.normalize_or_zero();
    if along == DVec2::ZERO {
        return Err(LapError::Shape);
    }
    let c = Centre {
        from,
        inward: DVec2::new(along.y, -along.x),
        ends: [
            edge.line.start as usize % ring,
            (edge.line.end as usize - 1) % ring,
        ],
        ring,
    };
    // Straight as a fold is, and walked one way.
    let mut before = f64::NEG_INFINITY;
    for p in line {
        let at = (*p - from).dot(along);
        if c.depth(*p).abs() > FOLD_STRAIGHT_TOL_MM || at <= before {
            return Err(LapError::Bent);
        }
        before = at;
    }
    for (k, e) in outline.edges.iter().enumerate() {
        let dart = e.kind == RimKind::Dart;
        for p in outline.edge_points(k) {
            let depth = c.depth(*p);
            if depth < -ON_LINE_MM || (dart && depth <= reach) {
                return Err(LapError::Shape);
            }
        }
    }
    Ok(c)
}

/// How far into the piece the facing goes from the centre line `c`:
/// [`Lap::facing_in_mm`].
fn facing_in(i: &LapInput<'_>, c: &Centre) -> Result<f64, LapError> {
    let edges = i.outline.edges.iter().enumerate();
    let darts = edges.filter(|(_, e)| e.kind == RimKind::Dart);
    let points = darts.flat_map(|(k, _)| i.outline.edge_points(k));
    let nearest = points.map(|p| c.depth(*p)).fold(f64::INFINITY, f64::min);
    let free = nearest - LAP_DART_CLEAR_MM;
    if free >= LAP_FACING_IN_MM {
        Ok(LAP_FACING_IN_MM)
    } else if free >= i.lap_mm + LAP_FACING_PAST_MM {
        Ok(free)
    } else {
        Err(LapError::Shape)
    }
}

/// What a closed polygon has within a distance of the centre line: see "How
/// a band is cut" in the [module docs](self).
#[derive(Debug, Clone, Copy)]
struct Band {
    /// The first point of the polygon in the band and how many follow each
    /// other in it.
    first: usize,
    count: usize,
    /// Where the polygon enters the band and where it leaves it.
    enters: DVec2,
    leaves: DVec2,
}

/// The band of the polygon `ring` (the closing point not repeated) within
/// `reach` of the centre line `c`, if it is in one part; if `far`, what the
/// polygon has farther than `reach` instead.
fn band(ring: &[DVec2], c: &Centre, reach: f64, far: bool) -> Result<Band, LapError> {
    let n = ring.len();
    let within = |j: usize| (c.depth(ring[j % n]) <= reach) != far;
    let (mut entries, mut first) = (0, 0);
    for j in 0..n {
        if !within(j) && within(j + 1) {
            entries += 1;
            first = (j + 1) % n;
        }
    }
    if entries != 1 {
        return Err(LapError::Shape);
    }
    let mut count = 1;
    while count < n && within(first + count) {
        count += 1;
    }
    // Where the segment from `a` to `b` is `reach` from the centre.
    let cross = |a: DVec2, b: DVec2| {
        let (da, db) = (c.depth(a), c.depth(b));
        a + (b - a) * ((reach - da) / (db - da))
    };
    Ok(Band {
        first,
        count,
        enters: cross(ring[(first + n - 1) % n], ring[first]),
        leaves: cross(ring[(first + count - 1) % n], ring[(first + count) % n]),
    })
}

/// Appends `p` to `line`, unless it is the point `line` ends with.
fn add(line: &mut Vec<DVec2>, p: DVec2) {
    if line.last() != Some(&p) {
        line.push(p);
    }
}

/// Appends to `line` the image in the centre of the band `b` of `ring`,
/// walked backwards and without the stretch from `from` to `to` (two points
/// of the ring, on the centre line): the chain from `from` back to where
/// the ring enters the band, the border, and the chain from where it leaves
/// the band back to `to`, which is not added. Returns the indices in `line`
/// of the two ends of the border, or nothing if the stretch is not inside
/// the band.
fn beyond(
    ring: &[DVec2],
    c: &Centre,
    b: &Band,
    [from, to]: [usize; 2],
    line: &mut Vec<DVec2>,
) -> Option<[usize; 2]> {
    let n = ring.len();
    let before = (from + n - b.first) % n;
    let after = (b.first + b.count - 1 + n - to) % n;
    if before + (to + n - from) % n + after + 1 != b.count {
        return None;
    }
    for k in 1..=before {
        add(line, c.mirror(ring[(from + n - k) % n]));
    }
    add(line, c.mirror(b.enters));
    let border = line.len() - 1;
    add(line, c.mirror(b.leaves));
    if line.len() != border + 2 {
        return None;
    }
    for k in (1..=after).rev() {
        add(line, c.mirror(ring[(to + k) % n]));
    }
    Some([border, border + 1])
}

/// Writes into `out` the lap of the piece of `i`. See the
/// [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `out` and
/// `ws` held before. Does not allocate once they have grown.
///
/// # Errors
///
/// [`LapError::Bent`] if the centre edge is not straight,
/// [`LapError::Shape`] if the piece gives no lap; `out` is left empty.
pub fn lap(i: &LapInput<'_>, ws: &mut LapWorkspace, out: &mut Lap) -> Result<(), LapError> {
    out.clear();
    let done = lap_of(i, ws, out);
    if done.is_err() {
        out.clear();
    }
    done
}

fn lap_of(i: &LapInput<'_>, ws: &mut LapWorkspace, out: &mut Lap) -> Result<(), LapError> {
    let wide = i.lap_mm + LAP_MARGIN_MM;
    let mid = centre(i, wide)?;
    out.facing_in_mm = facing_in(i, &mid)?;
    let ring = &i.outline.points[..mid.ring];
    let [first, last] = mid.ends;

    // The strip: the centre edge against the outline, then the image of
    // what the seam line has within `lap_mm` of it.
    let near = band(ring, &mid, i.lap_mm, false)?;
    let on_centre = (last + mid.ring - first) % mid.ring;
    for k in 0..=on_centre {
        out.strip.push(ring[(last + mid.ring - k) % mid.ring]);
    }
    let turn = out.strip.len() - 1;
    let [from, to] = beyond(ring, &mid, &near, mid.ends, &mut out.strip).ok_or(LapError::Shape)?;
    out.strip.push(ring[last]);
    out.turns = [small(turn), small(from), small(to)];
    out.edge = [out.strip[from], out.strip[to]];
    if !is_simple(&out.strip[..out.strip.len() - 1], 0) {
        return Err(LapError::Shape);
    }
    cut_with_lap(
        i.cut,
        &mid,
        [ring[first], ring[last]],
        wide,
        ws,
        &mut out.cut,
    )
}

/// Writes into `out` the cutting line `cut`, which has no margin on the
/// centre line `mid`, with the image of what it has within `wide` of it;
/// `corners` are the two ends of the centre edge on the seam line.
///
/// The margin of an edge that leaves the centre at more than a right angle
/// ends square and goes a little beyond the centre line. So the line is
/// first cut at the centre: what it has on the side of the piece is one
/// chain from the centre line to the centre line, and the cutting line with
/// the lap is that chain and the image of its band. What was beyond the
/// centre must be under that image (its own image inside the old line), or
/// some margin would be lost.
fn cut_with_lap(
    cut: &CutLine,
    mid: &Centre,
    corners: [DVec2; 2],
    wide: f64,
    ws: &mut LapWorkspace,
    out: &mut CutLine,
) -> Result<(), LapError> {
    let count = cut.points.len().saturating_sub(1);
    if count < 3 || cut.points.iter().any(|p| !p.is_finite()) {
        return Err(LapError::Shape);
    }
    let line = &cut.points[..count];
    let inside = |j: usize| mid.depth(line[j % count]) > CUT_ON_LINE_MM;
    let (mut runs, mut start) = (0, 0);
    for (j, p) in line.iter().enumerate() {
        if mid.depth(*p) < -CUT_ON_LINE_MM && !holds_or_touches(line, mid.mirror(*p)) {
            return Err(LapError::Shape);
        }
        if !inside(j) && inside(j + 1) {
            runs += 1;
            start = (j + 1) % count;
        }
    }
    if runs != 1 {
        return Err(LapError::Shape);
    }
    // Where the segment from `a` to `b` meets the centre line: `a` itself
    // if it is on it.
    let on_centre = |a: DVec2, b: DVec2| {
        let (da, db) = (mid.depth(a), mid.depth(b));
        if da.abs() <= CUT_ON_LINE_MM {
            a
        } else {
            a + (b - a) * (da / (da - db))
        }
    };
    ws.half.clear();
    ws.half
        .push(on_centre(line[(start + count - 1) % count], line[start]));
    let mut at = start;
    while inside(at) {
        add(&mut ws.half, line[at % count]);
        at += 1;
    }
    let (leaves, kept) = (
        on_centre(line[at % count], line[(at - 1) % count]),
        ws.half.len(),
    );
    add(&mut ws.half, leaves);
    // The line leaves the centre at the far end of the centre edge and
    // comes back to it at the near one.
    let along = DVec2::new(-mid.inward.y, mid.inward.x);
    if ws.half.len() != kept + 1 || (ws.half[0] - leaves).dot(along) <= 0.0 {
        return Err(LapError::Shape);
    }
    let near = band(&ws.half, mid, wide, false)?;
    ws.line.clear();
    ws.line.extend_from_slice(&ws.half);
    beyond(&ws.half, mid, &near, [kept, 0], &mut ws.line).ok_or(LapError::Shape)?;
    // Where the margin of an edge that leaves the centre at less than a
    // right angle ends square, the line and its image meet in a notch that
    // goes down to the seam line, at an end of the centre edge. The notch
    // is closed straight across (a mitre cut short): its point is left
    // out. A piece runs with its inside on the side where `orient2d` is
    // negative, so a notch is where it is positive. Where the two meet away
    // from the seam line they make the valley of a neckline that comes
    // down to the centre, and that stays.
    let mut new = kept;
    for at in [kept, 0] {
        let points = ws.line.len();
        if points < 4 {
            return Err(LapError::Shape);
        }
        let (before, after) = (
            ws.line[(at + points - 1) % points],
            ws.line[(at + 1) % points],
        );
        let here = ws.line[at];
        let on_seam = corners
            .iter()
            .any(|corner| corner.distance(here) <= CUT_ON_LINE_MM);
        if on_seam && orient2d(before, here, after) > 0.0 {
            ws.line.remove(at);
            new -= 1;
        }
    }
    if !is_simple(&ws.line, new) {
        return Err(LapError::Shape);
    }

    // From its leftmost point, the upper one of two, as every cutting line.
    let points = ws.line.len();
    let mut left = 0;
    for (k, p) in ws.line.iter().enumerate() {
        let best = ws.line[left];
        if p.x < best.x || (p.x <= best.x && p.y < best.y) {
            left = k;
        }
    }
    let (mut min, mut max) = (ws.line[left], ws.line[left]);
    for k in 0..=points {
        let p = ws.line[(left + k) % points];
        out.points.push(p);
        min = min.min(p);
        max = max.max(p);
    }
    out.bbox = [min, max];
    out.grain = cut.grain;
    out.darts.extend_from_slice(&cut.darts);
    out.fold = None;
    Ok(())
}

/// Appends to `out` what the facing `join` has farther than
/// `reach` from the centre line `mid`: one chain of its
/// outline, from where it leaves the inner line to where it comes back to
/// it. One of those two points is `onto`, where the border the facing is
/// sewn to crosses the inner line, which is not added: the last of the
/// chain at the first point of the centre edge, the first at the last.
/// Returns the indices in `out` of the two corners of the far end of the
/// facing, whose points are copied bit for bit.
fn glue(
    join: &FacingJoin<'_>,
    (mid, reach): (&Centre, f64),
    onto: DVec2,
    out: &mut Vec<DVec2>,
) -> Result<[usize; 2], LapError> {
    let part = join.part;
    let count = part.points.len().saturating_sub(1);
    if count < 3 || part.edges.len() != 4 || part.points.iter().any(|p| !p.is_finite()) {
        return Err(LapError::Shape);
    }
    let ring = &part.points[..count];
    let far = band(ring, mid, reach, true)?;
    // A facing is sewn along the outline: at the first point of the centre
    // it comes to the centre, and its far end is where its sewn edge
    // starts (edge 3); at the last point it leaves from the centre, and its
    // far end is where its sewn edge ends (edge 1).
    let (met, end) = if join.top {
        (far.leaves, 3)
    } else {
        (far.enters, 1)
    };
    let line = &part.edges[end].line;
    if met.distance(onto) > JOIN_TOL_MM || line.end <= line.start {
        return Err(LapError::Shape);
    }
    let [from, to] = [line.start as usize, line.end as usize - 1]
        .map(|at| (at % count + count - far.first) % count);
    if !(from < to && to < far.count) {
        return Err(LapError::Shape);
    }
    if join.top {
        out.push(far.enters);
    }
    let base = out.len();
    for k in 0..far.count {
        out.push(ring[(far.first + k) % count]);
    }
    if !join.top {
        out.push(far.leaves);
    }
    Ok([base + from, base + to])
}

/// Writes into `out` the facing of the front of the piece of `i`, whose lap
/// is `lap`: the strip and [`Lap::facing_in_mm`] of the piece, in the frame
/// of the piece. See the [module docs](self).
///
/// Edge 0 is the border, sewn to the border of the lap, from its end
/// towards the first point of the centre edge. Then, in order: the end at
/// the last point of the centre edge; the inner edge; the end at the first
/// point. With a facing glued at an end (`joins`: that of the neckline or
/// of the waist, a part of [`crate::facing`] in the frame of the piece, cut
/// on the inner line), the end there goes on along the border that facing
/// is sewn to, and the far end of that facing is an edge of its own, its
/// points bit for bit: after the end at the last point, before the end at
/// the first. So there are four edges and one more for each facing glued,
/// and the end at the first point, then the border, are sewn without a
/// break.
///
/// Never panics; does not allocate once the buffers have grown.
///
/// # Errors
///
/// [`LapError`]: there is no facing, and `out` is left empty.
pub fn front_facing(
    i: &LapInput<'_>,
    lap: &Lap,
    joins: &[FacingJoin<'_>],
    _ws: &mut LapWorkspace,
    out: &mut PatternPiece,
) -> Result<(), LapError> {
    out.clear();
    let done = facing_of(i, lap, joins, out);
    if done.is_err() {
        out.clear();
    }
    done
}

fn facing_of(
    i: &LapInput<'_>,
    lap: &Lap,
    joins: &[FacingJoin<'_>],
    out: &mut PatternPiece,
) -> Result<(), LapError> {
    let [turn, from, to] = lap.turns.map(|k| k as usize);
    let reach = lap.facing_in_mm;
    if i.lap_mm >= reach || !(turn < from && from < to && to + 1 < lap.strip.len()) {
        return Err(LapError::Shape);
    }
    // At most one facing to glue at each end.
    let (mut top, mut bottom) = (None, None);
    for join in joins {
        let end = if join.top { &mut top } else { &mut bottom };
        if end.replace(join).is_some() {
            return Err(LapError::Shape);
        }
    }
    let c = centre(i, reach)?;
    let ring = &i.outline.points[..c.ring];
    let [first, last] = c.ends;
    let b = band(ring, &c, reach, false)?;
    let before = (first + c.ring - b.first) % c.ring;
    let after = (b.first + b.count - 1 + c.ring - last) % c.ring;
    let on_centre = (last + c.ring - first) % c.ring;
    if lap.strip[turn] != ring[first] || before + on_centre + after + 1 != b.count {
        return Err(LapError::Shape);
    }

    // The border, the end of the strip at the last point of the centre,
    // the piece from there to the inner line, a facing glued there, the
    // inner line, a facing glued at the other end, the piece up to the
    // first point of the centre, the end of the strip there. `marks` are
    // where one edge ends and the next starts.
    let (mut marks, mut edges) = ([0_usize; 7], 2);
    marks[1] = 1;
    let mut mark = |at: usize| {
        marks[edges] = at;
        edges += 1;
    };
    out.points.push(lap.strip[from]);
    out.points.extend_from_slice(&lap.strip[to..]);
    for k in 1..=after {
        add(&mut out.points, ring[(last + k) % c.ring]);
    }
    add(&mut out.points, b.leaves);
    // Along the inner line the outline runs against the centre edge: each
    // point on it is less far down the centre than the one before.
    let along = DVec2::new(-c.inward.y, c.inward.x);
    let down = |p: DVec2| (p - c.from).dot(along);
    let mut level = down(b.leaves);
    if let Some(join) = bottom {
        let [far_from, far_to] = glue(join, (&c, reach), b.leaves, &mut out.points)?;
        mark(far_from);
        mark(far_to);
        let back = down(out.points[out.points.len() - 1]);
        if back >= level {
            return Err(LapError::Shape);
        }
        level = back;
    } else {
        mark(out.points.len() - 1);
    }
    if let Some(join) = top {
        let comes = out.points.len();
        let [far_from, far_to] = glue(join, (&c, reach), b.enters, &mut out.points)?;
        mark(far_from);
        mark(far_to);
        let back = down(out.points[comes]);
        if back >= level {
            return Err(LapError::Shape);
        }
        level = back;
        out.points.push(b.enters);
    } else {
        add(&mut out.points, b.enters);
        mark(out.points.len() - 1);
    }
    if down(b.enters) >= level {
        return Err(LapError::Shape);
    }
    for k in (1..=before).rev() {
        add(&mut out.points, ring[(first + c.ring - k) % c.ring]);
    }
    out.points.extend_from_slice(&lap.strip[turn..=from]);
    mark(out.points.len() - 1);
    let ends = [ring[first], ring[last]];
    finish(i.lap_mm, lap, &c, ends, &marks[..edges], out)
}

/// Fills in the edges, the box, the name and the grain of the facing `out`
/// from its points, closed, and checks it: `marks` are where one edge ends
/// and the next starts, `ends` the two ends of the centre edge.
fn finish(
    lap_mm: f64,
    lap: &Lap,
    c: &Centre,
    ends: [DVec2; 2],
    marks: &[usize],
    out: &mut PatternPiece,
) -> Result<(), LapError> {
    let count = small(out.points.len() - 1);
    out.rim_at.extend(0..=count);
    let (mut min, mut max) = (out.points[0], out.points[0]);
    for p in &out.points {
        min = min.min(*p);
        max = max.max(*p);
    }
    out.bbox = [min, max];
    for pair in marks.windows(2) {
        if pair[0] >= pair[1] {
            return Err(LapError::Shape);
        }
        out.edges.push(PatternEdge {
            arc: NO_ARC,
            curve: NO_CURVE,
            kind: RimKind::Free,
            line: small(pair[0])..small(pair[1]) + 1,
            len_mm: length(&out.points[pair[0]..=pair[1]]),
        });
    }
    out.contact = Contact::None;
    let asked = lap.edge[0].distance(lap.edge[1]);
    let closed = &out.points[..count as usize];
    if (out.edges[0].len_mm - asked).abs() > LAP_LENGTH_TOL_MM || !is_simple(closed, 0) {
        return Err(LapError::Shape);
    }

    // The name halfway along the centre and halfway across the facing; the
    // grain upright through it, as that of the piece, inside the circle
    // that is inside the facing. From its lower end to its upper one: y is
    // down.
    let across = 0.5 * (lap.facing_in_mm - lap_mm);
    let label = ends[0].lerp(ends[1], 0.5) + c.inward * across;
    let room = clear_of(&out.points, label);
    if !holds(closed, label) {
        return Err(LapError::Shape);
    }
    out.label_at = label;
    out.label_room_mm = room;
    let half = DVec2::new(0.0, 0.9 * room);
    out.grain = [label + half, label - half];
    Ok(())
}

/// Gives the cutting line `cut` of the facing `facing` of `lap` the corners
/// that the piece has at the two ends of the border. An acute corner is cut
/// straight across by [`cut_line_with`](crate::allowance::cut_line_with),
/// but the piece has a whole one there, and the two are sewn edge on edge.
/// So the line of the piece is taken, from its corner to the first point
/// that the two lines have in common. Where they have none within
/// [`LAP_CORNER_REACH_MM`] of the end of the border (a hem, which has
/// another margin on the piece) the corner stays.
///
/// Never panics; does not allocate once `cut` has grown.
pub fn match_corners(lap: &Lap, facing: &PatternPiece, cut: &mut CutLine) {
    let Some(border) = facing.edges.first() else {
        return;
    };
    let ends = [border.line.start, border.line.end.saturating_sub(1)];
    let [Some(&start), Some(&end)] = ends.map(|k| facing.points.get(k as usize)) else {
        return;
    };
    let across = (end - start).normalize_or_zero().perp();
    // On the cutting line of the border.
    let outer = |p: DVec2| ((p - start).dot(across).abs() - LAP_MARGIN_MM).abs() <= CUT_ON_LINE_MM;
    let own = &lap.cut.points[..lap.cut.points.len().saturating_sub(1)];
    for corner in [start, end] {
        let near = |p: DVec2| p.distance(corner) <= LAP_CORNER_REACH_MM;
        let end_of = |line: &[DVec2]| {
            let ends = (0..line.len()).filter(|&k| near(line[k]) && outer(line[k]));
            ends.min_by(|&i, &j| {
                let away = |k: usize| line[k].distance_squared(corner);
                away(i).total_cmp(&away(j))
            })
        };
        let count = cut.points.len().saturating_sub(1);
        let line = &cut.points[..count];
        let (Some(from), Some(at)) = (end_of(own), end_of(line)) else {
            continue;
        };
        // Which way each line goes away from the border.
        let onward = |line: &[DVec2], k: usize| !outer(line[(k + 1) % line.len()]);
        let on = onward(line, at);
        if on != onward(own, from) {
            continue;
        }
        let step = |k: usize, by: usize, len: usize| {
            if on {
                (k + by) % len
            } else {
                (k + len - by) % len
            }
        };
        let common = (1..own.len())
            .take_while(|&i| near(own[step(from, i, own.len())]))
            .find_map(|i| {
                let p = own[step(from, i, own.len())];
                let same = |j: &usize| line[step(at, *j, count)].distance(p) <= CUT_ON_LINE_MM;
                (1..count).find(same).map(|j| (i, j))
            });
        let Some((taken, dropped)) = common else {
            continue;
        };
        let [first, own_first] = if on {
            [at, from]
        } else {
            [step(at, dropped, count), step(from, taken, own.len())]
        };
        cut.points.truncate(count);
        cut.points.rotate_left(first);
        let stretch = (0..=taken).map(|k| own[(own_first + k) % own.len()]);
        cut.points.splice(0..=dropped, stretch);
        // From its leftmost point, the upper one of two, as every cutting line.
        let left = (0..cut.points.len()).min_by(|&i, &j| {
            let (p, q) = (cut.points[i], cut.points[j]);
            p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y))
        });
        cut.points.rotate_left(left.unwrap_or(0));
        cut.points.push(cut.points[0]);
        let (mut min, mut max) = (cut.points[0], cut.points[0]);
        for p in &cut.points {
            (min, max) = (min.min(*p), max.max(*p));
        }
        cut.bbox = [min, max];
    }
}

/// Writes into `out` where the buttons are along a chain of buttoned
/// centres `chain_mm` long, mm from its upper end, from the top. See "The
/// buttons" in the [module docs](self).
///
/// Never panics; does not allocate once `out` has grown.
///
/// # Errors
///
/// [`LapError::Short`]: fewer than two buttons fit, and `out` is left
/// empty. [`LapError::Shape`]: a measure is not a number.
pub fn buttons(chain_mm: f64, spec: &ButtonSpec<'_>, out: &mut Vec<f64>) -> Result<(), LapError> {
    out.clear();
    let width = spec.mm;
    if !(chain_mm.is_finite() && width > 0.0 && width.is_finite()) {
        return Err(LapError::Shape);
    }
    let top = 0.5 * width + BUTTON_TOP_MM;
    let bottom = if spec.to_hem {
        chain_mm - BUTTON_HEM_MM
    } else {
        chain_mm - (0.5 * width + BUTTON_SEAM_END_MM)
    };
    let gap = width + BUTTON_GAP_MIN_MM;
    if bottom - top < gap {
        return Err(LapError::Short);
    }
    let most = button_step_max_mm(width);
    // A bust too near the first button or the last to have one of its own
    // is as none: that button holds the front closed there.
    let bust = spec
        .bust_at_mm
        .filter(|at| *at - top >= gap && bottom - *at >= gap);
    // What the stretch from `from` to `to` is divided into.
    let divide = |from: f64, to: f64| ((to - from) / most).ceil().max(1.0);
    let middle = bust.unwrap_or(bottom);
    let above = divide(top, middle);
    let below = bust.map_or(0.0, |bust| divide(bust, bottom));
    let last = bottom;
    let clear = |at: f64| {
        spec.seams_at_mm
            .iter()
            .all(|seam| (at - seam).abs() >= BUTTON_SEAM_CLEAR_MM)
    };
    let mut k = 0.0;
    while k < above + below + 0.5 {
        // The one at the bust and the one at the limit are those points
        // themselves, not a sum of steps.
        let at = if k < above - 0.5 {
            top + (middle - top) * (k / above)
        } else if k < above + 0.5 {
            middle
        } else if k < above + below - 0.5 {
            middle + (bottom - middle) * ((k - above) / below)
        } else {
            bottom
        };
        k += 1.0;
        let after = out.last().map_or(f64::NEG_INFINITY, |p| *p + gap);
        let fits = |at: f64| at >= top && at <= last && at >= after && clear(at);
        if fits(at) {
            out.push(at);
            continue;
        }
        // Too near a seam: to the clear distance from the nearest one, on
        // its own side first. Too near the one before, which was moved: none.
        let mut near = None::<f64>;
        for &seam in spec.seams_at_mm {
            let off = (at - seam).abs();
            if off < BUTTON_SEAM_CLEAR_MM && near.is_none_or(|best| off < (at - best).abs()) {
                near = Some(seam);
            }
        }
        let Some(near) = near else {
            continue;
        };
        let side = if at >= near { 1.0 } else { -1.0 };
        for way in [side, -side] {
            let moved = near + way * BUTTON_SEAM_CLEAR_MM;
            if fits(moved) {
                out.push(moved);
                break;
            }
        }
    }
    if out.len() < 2 {
        out.clear();
        return Err(LapError::Short);
    }
    Ok(())
}

/// Length of the polyline `line`.
fn length(line: &[DVec2]) -> f64 {
    line.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// How far `p` is from the polyline `line`.
fn clear_of(line: &[DVec2], p: DVec2) -> f64 {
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
fn meet(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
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

/// Whether the closed polygon `points` (the closing point not repeated)
/// runs as the outline of a piece does and none of its segments from
/// segment `new` on has a point in common with any other, but the end two
/// neighbours share; decided exactly. With `new` zero: whether it is
/// simple. With the segments before `new` known not to meet each other, the
/// same at a fraction of the cost.
fn is_simple(points: &[DVec2], new: usize) -> bool {
    let n = points.len();
    if n < 3 {
        return false;
    }
    let at = |i: usize| points[i % n];
    let mut area = 0.0;
    for i in 0..n {
        let (a, b, c) = (at(i), at(i + 1), at(i + 2));
        area += a.perp_dot(b);
        if i + 1 < new {
            continue;
        }
        // Two neighbours: no length, or folded back on each other.
        if a == b || (orient2d(a, b, c) == 0.0 && (b - a).dot(c - b) <= 0.0) {
            return false;
        }
        if i < new {
            continue;
        }
        let rest = if new == 0 { i + 2..n } else { 0..n };
        for j in rest {
            let apart = (j + n - i) % n;
            if apart < 2 || apart == n - 1 || (j >= new && j < i) {
                continue;
            }
            if meet(a, b, at(j), at(j + 1)) {
                return false;
            }
        }
    }
    // Counter-clockwise on the table, where y is down.
    area < 0.0
}

/// Whether `p` is inside the closed polygon `points` (the closing point not
/// repeated) and not on it, decided exactly by the crossing number.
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

/// Whether `p` is inside the closed polygon `points` or within
/// [`CUT_ON_LINE_MM`] of it.
fn holds_or_touches(points: &[DVec2], p: DVec2) -> bool {
    if holds(points, p) {
        return true;
    }
    let n = points.len();
    (0..n).any(|k| {
        let (a, d) = (points[k], points[(k + 1) % n] - points[k]);
        let part = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
        (a + d * part).distance(p) <= CUT_ON_LINE_MM
    })
}

/// An index as `u32`: an outline has far fewer than four billion points.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
