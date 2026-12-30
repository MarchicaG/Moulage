//! Outline of a flattened piece as a 2D polyline (D37).
//!
//! [`outline`] turns the rim of a flattened piece into a [`PatternPiece`]:
//! the closed polyline that is drawn on the table and printed, divided into
//! one [`PatternEdge`] per stretch of the rim, with the length of each
//! measured on that polyline (rule 4 of the plan: what is measured is what
//! is printed).
//!
//! # Frame
//!
//! The flattening has y up ([`FlatPiece::uv`]); **from here on y is down**:
//! every length of a [`PatternPiece`] is in mm in the frame of the table,
//! x to the right, y down, with the origin at the top left corner of the
//! bounding box of the outline (`bbox[0]` is exactly `(0, 0)`). A rim point
//! `(u, v)` becomes `(u − min u, max v − v)`. The picture is the one of the
//! flattening, right side of the fabric up, grain vertical, top of the body
//! towards the top of the table (smaller y).
//!
//! The points follow the rim, so the outline runs **counter-clockwise as
//! seen on the table** with the piece on its left. With y down that reads
//! the other way in the numbers: the shoelace sum ([`PatternPiece::signed_area`])
//! is negative, and `orient2d(a, b, c) < 0` says that `c` is on the side of
//! the piece of the segment `a → b`.
//!
//! # Simplification
//!
//! Douglas–Peucker (Douglas & Peucker 1973) on each stretch, with two
//! conditions instead of one. A chord replaces the points between its ends
//! only if
//!
//! - none of them is farther than [`SIMPLIFY_TOL_MM`] from it, and
//! - it is shorter than the path it replaces by no more than the share of
//!   [`LENGTH_TOL_MM`] that falls to that path, in proportion to its length.
//!
//! The shares of the chords of a stretch add up to the whole, so a stretch
//! loses at most [`LENGTH_TOL_MM`], whatever its shape. The first condition
//! alone does not bound the length: a chord with a sagitta `h` over a span
//! `s` is shorter than its arc by `8h²/3s`, six microns for 0.2 mm over
//! 18 mm, and a long seam is thirty such chords.
//!
//! The ends of the stretches are never moved or dropped; neither are the
//! four points that touch the bounding box, so that the box of the outline
//! is the box of the rim.
//!
//! The two lips of a dart are the same line of the body, point for point
//! (M2-T13). They are simplified **together**: a point is kept on one lip
//! exactly when the point that was the same on the body is kept on the
//! other, and a chord is accepted only if the two lips lose the same length
//! to within the share of [`LIP_PAIR_TOL_MM`]. So the difference between the
//! lengths of the two lips grows by at most [`LIP_PAIR_TOL_MM`].
//!
//! # Darts, and what the outline guarantees
//!
//! A dart is part of the outline: an open notch, its two lips two stretches
//! of kind [`RimKind::Dart`]. The flattening may leave a dart closed at the
//! mouth, or all along (M2-T15): it holds the lips together with a spring,
//! so that there they are a micron apart, on either side of each other.
//! Such an outline would cross itself by that micron. Here two points that
//! were one on the body and are closer than [`WELD_MM`] are **welded**: both
//! are moved to their middle, and are equal to the bit ([`PatternPiece::welds`]).
//! The points move sideways, so the lengths change by a millionth; a dart
//! whose welds would change a stretch by more than [`WELD_LENGTH_TOL_MM`]
//! is not welded at all.
//!
//! What is then checked exactly ([`mou_math::orient2d`]), on the points
//! that are returned, and said in [`PatternPiece::contact`]:
//!
//! - [`Contact::None`]: a simple polygon. No two segments have a point in
//!   common, neighbours apart, which share their end and nothing else.
//! - [`Contact::Welded`]: a *weakly simple* polygon. The outline touches
//!   itself only at the welded points, and along a segment between two
//!   welded points that follow each other on both lips (a dart closed along
//!   a stretch: two equal segments); it never passes through itself there:
//!   the eye of the dart is outside the piece.
//! - [`Contact::Crossing`]: anything else. The flattening overlaps
//!   ([`FlattenIssue::Overlap`](crate::flatten::FlattenIssue::Overlap)), or
//!   touches itself by less than its slack.
//!
//! The simplification never makes this worse: if the simplified outline
//! touches itself where that is not allowed, the stretches involved get all
//! their points back and the check is repeated. An outline that still
//! touches itself there has every point of the rim on those stretches.
//!
//! # The centre and the fold
//!
//! An edge that runs along the centre line of the body is one of three
//! things ([`CentreKind`], D49), and whoever knows says which, edge by
//! edge: sewn to the mirrored copy of the piece, left open, or laid **on
//! the fold** of the fabric, where nothing is cut and the two halves are
//! one piece. The edges on the fold are in a line (the flattening holds
//! them there: [`FlatShape`](crate::flatten::FlatShape)) and the piece is
//! all on one side of it: that line is the [`FoldLine`], which
//! [`fold_line`] finds and checks. They may be several, with something
//! between them that is cut into the piece from the fold: a dart whose
//! mouth is on the centre, a keyhole.
//!
//! [`unfolded`] writes the other half: the outline mirrored about the
//! fold, from one end of the fold round to the other. With the outline
//! itself, less the fold, it is the outline of the whole piece as it comes
//! off the fabric.
//!
//! # Cost
//!
//! Linear in the rim for the simplification of a smooth line, `n log n` for
//! the check (a sweep along x), a few hundred distances to the outline for
//! the label. Nothing is allocated
//! once the workspace and the piece have grown to the size of the rim.

use std::ops::Range;

use glam::DVec2;
use mou_math::orient2d;

use crate::flatten::FlatPiece;
use crate::piece::{PieceMesh, RimKind};

/// No point dropped by the simplification is farther than this from the
/// segment that replaces it, mm (D37).
pub const SIMPLIFY_TOL_MM: f64 = 0.2;

/// The simplification makes a stretch shorter by at most this, mm. With the
/// welds ([`WELD_LENGTH_TOL_MM`]) a stretch stays within 0.05 mm of its
/// length in the flattening, and the two sides of a seam, each on its own
/// piece, drift apart by 0.1 mm at most.
pub const LENGTH_TOL_MM: f64 = 0.04;

/// The simplification changes the difference between the lengths of the two
/// lips of a dart by at most this, mm.
pub const LIP_PAIR_TOL_MM: f64 = 0.01;

/// Two points of the two lips of a dart that were one point on the body and
/// are closer than this, mm, are welded into one. The flattening holds a
/// closed dart to about a micron (`TIE_DEPTH_MM`); a weld moves a point by
/// half of this at most, sideways: the lengths hardly change.
pub const WELD_MM: f64 = 0.005;

/// The welds of a dart change the length of a stretch by at most this, mm:
/// a dart whose welds would change it more is not welded.
pub const WELD_LENGTH_TOL_MM: f64 = 0.01;

/// The grain line stops this far from the outline, mm, or a quarter of its
/// length if that is less.
pub const GRAIN_INSET_MM: f64 = 10.0;

/// The points of the edges on the fold are no farther than this, mm, from
/// the line through its two ends, and no point of the piece is farther
/// than this beyond it. The flattening puts them on the line to the bit; a
/// rotation or a lengthened hem leaves them within 10⁻¹² mm.
pub const FOLD_STRAIGHT_TOL_MM: f64 = 1e-6;

/// The label point is looked for on a grid of this many cells along the
/// longer side of the box.
const LABEL_CELLS: u32 = 16;

/// Halvings of the step that refines the label point.
const LABEL_REFINE: u32 = 6;

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// A stretch of the outline: one rim arc of the piece, all of it. Edge `i`
/// is rim arc `i` of the [`PieceMesh`].
#[derive(Debug, Clone, PartialEq)]
pub struct PatternEdge {
    /// [`RimArc::arc`](crate::piece::RimArc::arc).
    pub arc: u32,
    /// [`RimArc::curve`](crate::piece::RimArc::curve).
    pub curve: u32,
    /// [`RimArc::kind`](crate::piece::RimArc::kind).
    pub kind: RimKind,
    /// The points of the stretch in [`PatternPiece::points`], both ends
    /// included: at least two. Each stretch starts on the last point of the
    /// one before, and the last ends on the closing point.
    pub line: Range<u32>,
    /// Length of that polyline, mm: what is drawn, printed and sewn.
    pub len_mm: f64,
}

/// Where the outline touches itself. See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Contact {
    /// Nowhere: a simple polygon.
    #[default]
    None,
    /// Only where the lips of a dart are welded, without crossing: a weakly
    /// simple polygon.
    Welded,
    /// Somewhere else, or crossing.
    Crossing,
}

/// The outline of a piece on the table. See the [module docs](self) for the
/// frame (y down, origin at the top left of the box) and the guarantees.
///
/// Reused from one call of [`outline`] to the next. Empty (no points, no
/// edges) for a piece that has no flattening.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PatternPiece {
    /// The outline, closed: the last point is the first again, bit for bit.
    /// Counter-clockwise as seen on the table.
    pub points: Vec<DVec2>,
    /// Per point, the rim vertex it is: `points[q]` is vertex
    /// `rim[rim_at[q] % rim.len()]` of the piece. Increasing; the closing
    /// point has `rim.len()`. A point of the body between two rim vertices
    /// (a notch) is on the segment of the outline that spans them.
    pub rim_at: Vec<u32>,
    /// The stretches, in the order of the rim arcs of the piece.
    pub edges: Vec<PatternEdge>,
    /// Smallest and largest corner of the box of `points`. The first is the
    /// origin.
    pub bbox: [DVec2; 2],
    /// The grain line: a vertical segment inside the piece, from its lower
    /// end to its upper end (towards the top of the body).
    pub grain: [DVec2; 2],
    /// Where the name goes: the point of the piece farthest from the
    /// outline, nearly (a pole of inaccessibility found on a grid).
    pub label_at: DVec2,
    /// How far `label_at` is from the outline, mm: a circle of this radius
    /// around it is inside the piece.
    pub label_room_mm: f64,
    /// Whether and how the outline touches itself.
    pub contact: Contact,
    /// The welded points, as pairs of indices into `points`, the smaller
    /// first, by increasing first index: the two points of a pair are equal
    /// bit for bit.
    pub welds: Vec<[u32; 2]>,
}

impl PatternPiece {
    /// An empty outline.
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there is no outline: the piece has no flattening.
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// Size of the box of the outline, mm.
    pub fn size(&self) -> DVec2 {
        self.bbox[1] - self.bbox[0]
    }

    /// The same outline from the start of edge `first` on ([`crate::turn`]): the rim it is of is
    /// then taken to start there too.
    pub fn turn(&mut self, first: usize) {
        let Some(from) = self.edges.get(first).map(|e| e.line.start) else {
            return;
        };
        let Some(count) = small(self.points.len()).checked_sub(1).filter(|&n| n > 0) else {
            return;
        };
        if from == 0 || from >= count || self.rim_at.len() != self.points.len() {
            return;
        }
        let (k, last) = (from as usize, count as usize);
        // The closing point is the first again.
        self.points[..last].rotate_left(k);
        self.points[last] = self.points[0];
        let (base, rim) = (self.rim_at[k], self.rim_at[last]);
        self.rim_at[..last].rotate_left(k);
        for at in &mut self.rim_at[..last - k] {
            *at -= base;
        }
        for at in &mut self.rim_at[last - k..last] {
            *at += rim - base;
        }
        self.edges.rotate_left(first);
        for edge in &mut self.edges {
            let len = edge.line.end - edge.line.start;
            let start = (edge.line.start + count - from) % count;
            edge.line = start..start + len;
        }
        for weld in &mut self.welds {
            *weld = weld.map(|q| (q + count - from) % count);
            weld.sort_unstable();
        }
        self.welds.sort_unstable();
    }

    /// The shoelace sum of the outline, mm²: **negative** for a piece the
    /// right way up, because y is down (see the [module docs](self)).
    pub fn signed_area(&self) -> f64 {
        0.5 * self
            .points
            .windows(2)
            .map(|w| w[0].perp_dot(w[1]))
            .sum::<f64>()
    }

    /// The points of edge `edge`; empty if there is no such edge.
    pub fn edge_points(&self, edge: usize) -> &[DVec2] {
        self.edges
            .get(edge)
            .and_then(|e| self.points.get(e.line.start as usize..e.line.end as usize))
            .unwrap_or(&[])
    }

    /// Empties the outline, keeping its buffers.
    pub fn clear(&mut self) {
        self.points.clear();
        self.rim_at.clear();
        self.edges.clear();
        self.bbox = [DVec2::ZERO; 2];
        self.grain = [DVec2::ZERO; 2];
        self.label_at = DVec2::ZERO;
        self.label_room_mm = 0.0;
        self.contact = Contact::None;
        self.welds.clear();
    }
}

/// Buffers of [`outline`], reused from one piece to the next.
#[derive(Debug, Default)]
pub struct OutlineWorkspace {
    /// The rim on the table, one point more than the rim: the first again.
    raw: Vec<DVec2>,
    /// The rim as it was flattened, before the welds.
    before: Vec<DVec2>,
    /// Length of the rim up to each point.
    cum: Vec<f64>,
    /// Per rim vertex: whether it is in the outline.
    keep: Vec<bool>,
    /// Per rim vertex: the rim vertex it is welded to, or `NONE`.
    weld: Vec<u32>,
    /// Per rim vertex: its index in the outline, or `NONE`.
    index: Vec<u32>,
    /// Per rim arc: the other lip of its dart, or `NONE`.
    mate: Vec<u32>,
    /// Per rim arc: whether it has all its points back.
    whole: Vec<bool>,
    /// Per segment of the outline: its edge.
    edge_of: Vec<u32>,
    /// Spans still to simplify.
    stack: Vec<(u32, u32)>,
    /// Segments by increasing smallest x.
    order: Vec<u32>,
    /// Crossings of a row with the outline.
    xs: Vec<f64>,
}

impl OutlineWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Writes the outline of the piece `mesh`, flattened as `flat`, into `out`.
/// See the [module docs](self).
///
/// `flat` may be the preview of a flattening that is not finished: only
/// [`FlatPiece::uv`] is read.
///
/// Never panics. If mesh and flattening do not belong together, or a point
/// of the rim is not finite, `out` is left empty. The same input gives the
/// same bytes, whatever `ws` and `out` held before. Does not allocate once
/// `ws` and `out` have grown to the size of the rim.
pub fn outline(
    mesh: &PieceMesh,
    flat: &FlatPiece,
    ws: &mut OutlineWorkspace,
    out: &mut PatternPiece,
) {
    out.clear();
    if !ws.load(mesh, flat) {
        return;
    }
    ws.find_mates(mesh);
    ws.weld_lips(mesh);
    let size = ws.move_to_table();
    ws.pin(mesh);
    ws.simplify(mesh);
    // Give back the points of the stretches where the simplified outline
    // touches itself, until nothing more is asked for.
    loop {
        ws.build(mesh, out);
        let verdict = ws.verify(out);
        if verdict.grew {
            ws.restore(mesh);
            continue;
        }
        out.contact = match (verdict.bad, out.welds.is_empty()) {
            (true, _) => Contact::Crossing,
            (false, false) => Contact::Welded,
            (false, true) => Contact::None,
        };
        break;
    }
    measure(mesh, out);
    out.bbox = [DVec2::ZERO, size];
    ws.label(out);
    OutlineWorkspace::grain(out);
}

// ---------------------------------------------------------------------------
// The centre and the fold
// ---------------------------------------------------------------------------

/// What an edge that runs along the centre line of the body is (D49). See
/// the [module docs](self).
///
/// Given edge by edge as a slice of `Option<CentreKind>`, one for each
/// [`PatternEdge`], `None` for the edges that are not on the centre; an
/// empty slice says that no edge is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CentreKind {
    /// On the fold of the fabric: the piece is cut once, through both
    /// layers, and is whole when it is opened. Nothing is sewn here and
    /// nothing is cut: no seam, no margin, the cutting line runs along the
    /// edge.
    Fold,
    /// Sewn to the mirrored copy of the piece: a seam of the piece with
    /// its twin, with a letter, notches and a margin as any other.
    Seam,
    /// Left open (a fastening, a slit): a free edge, with its margin and
    /// no letter.
    Open,
}

/// The line a piece is folded along. See the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoldLine {
    /// The first and the last edge on the fold, in the order of the
    /// outline: the same edge if there is one.
    pub edges: [u32; 2],
    /// The two ends of the fold on the seam line: where the outline comes
    /// onto the fold and where it leaves it. Where a mark goes in print.
    pub ends: [DVec2; 2],
    /// Those two points in [`PatternPiece::points`]; never the closing
    /// point.
    pub at: [u32; 2],
}

impl FoldLine {
    /// Unit vector along the fold, as the outline runs; zero for a fold
    /// of no length. Exactly `(0, ±1)` for an upright fold.
    pub fn dir(&self) -> DVec2 {
        let span = self.ends[1] - self.ends[0];
        // Divided, not multiplied by the reciprocal: `l / l` is one.
        let dir = span / span.length();
        if dir.is_finite() { dir } else { DVec2::ZERO }
    }

    /// How far `p` is beyond the fold, mm: positive on the side where the
    /// piece is not, zero on the line.
    pub fn beyond(&self, p: DVec2) -> f64 {
        // The outline keeps the piece on its left as seen on the table:
        // with y down the outside of a segment along `d` is `(−d.y, d.x)`.
        let dir = self.dir();
        (p - self.ends[0]).dot(DVec2::new(-dir.y, dir.x))
    }

    /// `p` mirrored about the fold: where the same point of the other half
    /// is on the table. For an upright fold, which is what the flattening
    /// gives, only `x` changes, and a point on the fold is itself to the
    /// bit.
    pub fn mirror(&self, p: DVec2) -> DVec2 {
        let dir = self.dir();
        let across = DVec2::new(-dir.y, dir.x);
        p - 2.0 * (p - self.ends[0]).dot(across) * across
    }
}

/// Why a piece cannot be laid on the fold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FoldError {
    /// There is not one kind for each edge (an empty slice is fine: no
    /// edge is on the centre).
    #[error("{kinds} centre kinds for {edges} edges")]
    Kinds {
        /// Edges of the piece.
        edges: u32,
        /// Kinds given.
        kinds: u32,
    },
    /// The outline is not what [`outline`] writes, the lip of a dart is
    /// said to be on the fold, or the fold has no length.
    #[error("the outline of the piece is malformed")]
    Malformed,
    /// The edges on the fold are not in one straight line, or one of them
    /// runs back along it: the piece was not flattened with its centre
    /// kept straight, or it touches the centre twice (front and back) and
    /// both are said to be on the fold.
    #[error("the edges on the fold are not in a straight line")]
    Bent,
    /// A point of the piece is beyond the line of the fold: folded there,
    /// the piece would lie on its own other half.
    #[error("the piece reaches across its fold")]
    Across,
}

/// The fold of `piece`, whose edges are what `centre` says: `None` if no
/// edge is [`CentreKind::Fold`]. See the [module docs](self).
///
/// Never panics; linear in the outline; allocates nothing.
///
/// # Errors
///
/// See [`FoldError`]: the edges on the fold must be in a straight line to
/// within [`FOLD_STRAIGHT_TOL_MM`], and the piece on one side of it.
pub fn fold_line(
    piece: &PatternPiece,
    centre: &[Option<CentreKind>],
) -> Result<Option<FoldLine>, FoldError> {
    if centre.is_empty() {
        return Ok(None);
    }
    let (points, edges) = (&piece.points, &piece.edges);
    if centre.len() != edges.len() {
        return Err(FoldError::Kinds {
            edges: u32::try_from(edges.len()).unwrap_or(NONE),
            kinds: u32::try_from(centre.len()).unwrap_or(NONE),
        });
    }
    let on_fold = |e: usize| centre[e] == Some(CentreKind::Fold);
    if !(0..edges.len()).any(on_fold) {
        return Ok(None);
    }
    if points.len() < 4 || points.first() != points.last() || !points.iter().all(|p| p.is_finite())
    {
        return Err(FoldError::Malformed);
    }
    let ring = points.len() - 1;
    // The points of an edge on the fold; `None` for one that has none.
    let line = |e: usize| {
        let span = &edges[e].line;
        let (start, end) = (span.start as usize, span.end as usize);
        (edges[e].kind != RimKind::Dart && start + 2 <= end && end <= points.len())
            .then(|| (start, &points[start..end]))
    };
    // The direction: that of the longest of them.
    let mut axis: Option<(DVec2, DVec2)> = None;
    let mut longest = 0.0;
    for e in (0..edges.len()).filter(|&e| on_fold(e)) {
        let Some((_, [first, .., last])) = line(e) else {
            return Err(FoldError::Malformed);
        };
        let chord = *last - *first;
        if chord.length_squared() > longest {
            longest = chord.length_squared();
            axis = Some((*first, chord.normalize_or_zero()));
        }
    }
    let Some((origin, dir)) = axis.filter(|(_, dir)| *dir != DVec2::ZERO) else {
        return Err(FoldError::Malformed);
    };
    // Its ends: the start that is first along it and the end that is last.
    let mut low = (f64::INFINITY, 0, 0);
    let mut high = (f64::NEG_INFINITY, 0, 0);
    for e in (0..edges.len()).filter(|&e| on_fold(e)) {
        let Some((start, [first, .., last])) = line(e) else {
            return Err(FoldError::Malformed);
        };
        let end = start + edges[e].line.len() - 1;
        if (*first - origin).dot(dir) < low.0 {
            low = ((*first - origin).dot(dir), start, e);
        }
        if (*last - origin).dot(dir) > high.0 {
            high = ((*last - origin).dot(dir), end % ring, e);
        }
    }
    let fold = FoldLine {
        edges: [small(low.2), small(high.2)],
        ends: [points[low.1], points[high.1]],
        at: [small(low.1), small(high.1)],
    };
    let dir = fold.dir();
    if dir == DVec2::ZERO {
        return Err(FoldError::Malformed);
    }
    for e in (0..edges.len()).filter(|&e| on_fold(e)) {
        let Some((_, line)) = line(e) else {
            return Err(FoldError::Malformed);
        };
        let straight = line
            .iter()
            .all(|&p| fold.beyond(p).abs() <= FOLD_STRAIGHT_TOL_MM)
            && line.windows(2).all(|w| (w[1] - w[0]).dot(dir) >= 0.0);
        if !straight {
            return Err(FoldError::Bent);
        }
    }
    if points
        .iter()
        .any(|&p| fold.beyond(p) > FOLD_STRAIGHT_TOL_MM)
    {
        return Err(FoldError::Across);
    }
    Ok(Some(fold))
}

/// Writes into `out` the outline of the other half of a piece that is on
/// the fold: `piece` mirrored about its [`FoldLine`], as an open polyline
/// from the first end of the fold ([`FoldLine::ends`]) round the mirrored
/// half to the second. Those two points are the ends of the fold to the
/// bit. `out` is empty, and `None` is returned, for a piece with no edge
/// on the fold; empty also on an error.
///
/// The whole piece, as it is when the fabric is opened, is the outline of
/// `piece` from the second end of the fold on to the first, and then
/// `out`: counter-clockwise as seen on the table, as the outline is. What
/// is cut into the piece from the fold (a dart whose mouth is on the
/// centre) is inside the whole piece, and is not in `out`.
///
/// Never panics. The same input gives the same bytes. Does not allocate
/// once `out` has the capacity.
///
/// # Errors
///
/// See [`FoldError`].
pub fn unfolded(
    piece: &PatternPiece,
    centre: &[Option<CentreKind>],
    out: &mut Vec<DVec2>,
) -> Result<Option<FoldLine>, FoldError> {
    out.clear();
    let Some(fold) = fold_line(piece, centre)? else {
        return Ok(None);
    };
    let ring = piece.points.len() - 1;
    let (from, to) = (fold.at[1] as usize, fold.at[0] as usize);
    let steps = (to + ring - from) % ring;
    // The mirrored half runs the other way round: back from where the
    // outline comes onto the fold to where it leaves it.
    out.push(fold.ends[0]);
    out.extend(
        (1..steps)
            .rev()
            .map(|k| fold.mirror(piece.points[(from + k) % ring])),
    );
    out.push(fold.ends[1]);
    Ok(Some(fold))
}

/// The index of the rim, `usize` to `u32`: a rim is checked to be short
/// enough when it is loaded.
#[allow(clippy::cast_possible_truncation)]
fn small(k: usize) -> u32 {
    k as u32
}

impl OutlineWorkspace {
    /// The rim with y down, not yet moved to its box. `false` if the input
    /// is not a flattened piece.
    fn load(&mut self, mesh: &PieceMesh, flat: &FlatPiece) -> bool {
        let count = mesh.rim.len();
        if count < 3 || u32::try_from(count + 1).is_err() || mesh.rim_arcs.is_empty() {
            return false;
        }
        // The arcs follow each other and cover the rim.
        let mut at = 0;
        for arc in &mesh.rim_arcs {
            if arc.rim.start != at || arc.rim.end <= at {
                return false;
            }
            at = arc.rim.end;
        }
        if at as usize != count {
            return false;
        }
        self.raw.clear();
        for &v in &mesh.rim {
            match flat.uv.get(v as usize) {
                Some(p) if p.is_finite() => self.raw.push(DVec2::new(p.x, -p.y)),
                _ => return false,
            }
        }
        true
    }

    /// The lips of the darts, two by two. A pair that is not the same
    /// points in opposite order (no piece that `extract` returns) is left
    /// as two stretches of their own.
    fn find_mates(&mut self, mesh: &PieceMesh) {
        let count = mesh.rim.len();
        self.mate.clear();
        self.mate.resize(mesh.rim_arcs.len(), NONE);
        for (i, lip) in mesh.rim_arcs.iter().enumerate() {
            if lip.kind != RimKind::Dart || self.mate[i] != NONE {
                continue;
            }
            let Some(j) = mesh.dart_mate(i) else {
                continue;
            };
            let other = &mesh.rim_arcs[j];
            if j <= i || self.mate[j] != NONE || other.len() != lip.len() {
                continue;
            }
            let base = other.rim.start + lip.rim.end;
            let source = |k: u32| {
                mesh.source
                    .get(mesh.rim[k as usize % count] as usize)
                    .copied()
            };
            let same = (lip.rim.start..=lip.rim.end).all(|k| {
                let (a, b) = (source(k), source(base - k));
                a.is_some() && a == b
            });
            if same {
                self.mate[i] = small(j);
                self.mate[j] = small(i);
            }
        }
    }

    /// Welds the points of the two lips of a dart that are one point on
    /// the body and nearly one on the table. A dart whose welds would
    /// change the length of a stretch by more than
    /// [`WELD_LENGTH_TOL_MM`] is left as it is.
    fn weld_lips(&mut self, mesh: &PieceMesh) {
        let count = mesh.rim.len();
        let arcs = mesh.rim_arcs.len();
        self.weld.clear();
        self.weld.resize(count, NONE);
        self.before.clear();
        self.before.extend_from_slice(&self.raw);
        for (i, lip) in mesh.rim_arcs.iter().enumerate() {
            let j = self.mate[i];
            if j == NONE || (j as usize) < i {
                continue;
            }
            let j = j as usize;
            let base = mesh.rim_arcs[j].rim.start + lip.rim.end;
            let pairs = (lip.rim.start..=lip.rim.end)
                .map(|k| (k as usize % count, (base - k) as usize % count));
            let mut welded = false;
            for (a, b) in pairs.clone() {
                // The apex is one vertex; a point is welded once.
                if a == b || self.weld[a] != NONE || self.weld[b] != NONE {
                    continue;
                }
                if self.raw[a].distance(self.raw[b]) <= WELD_MM {
                    let middle = 0.5 * (self.raw[a] + self.raw[b]);
                    self.raw[a] = middle;
                    self.raw[b] = middle;
                    self.weld[a] = small(b);
                    self.weld[b] = small(a);
                    welded = true;
                }
            }
            if !welded {
                continue;
            }
            // The stretches that have a welded point: the lips, and those
            // before and after each.
            let touched = [i + arcs - 1, i, i + 1, j + arcs - 1, j, j + 1];
            let too_much = touched.into_iter().any(|e| {
                let rim = mesh.rim_arcs[e % arcs].rim.clone();
                let length = |points: &[DVec2]| -> f64 {
                    rim.clone()
                        .map(|k| {
                            points[k as usize % count].distance(points[(k as usize + 1) % count])
                        })
                        .sum()
                };
                (length(&self.raw) - length(&self.before)).abs() > WELD_LENGTH_TOL_MM
            });
            if too_much {
                for (a, b) in pairs {
                    if self.weld[a] == small(b) {
                        self.raw[a] = self.before[a];
                        self.raw[b] = self.before[b];
                        self.weld[a] = NONE;
                        self.weld[b] = NONE;
                    }
                }
            }
        }
    }

    /// Moves the rim so that its box starts at the origin, closes it, and
    /// adds up its length. Returns the size of the box.
    fn move_to_table(&mut self) -> DVec2 {
        let mut low = DVec2::INFINITY;
        let mut high = DVec2::NEG_INFINITY;
        for p in &self.raw {
            low = low.min(*p);
            high = high.max(*p);
        }
        // The same subtraction for two welded points: they stay equal.
        for p in &mut self.raw {
            *p -= low;
        }
        let first = self.raw[0];
        self.raw.push(first);
        self.cum.clear();
        self.cum.push(0.0);
        let mut total = 0.0;
        for w in self.raw.windows(2) {
            total += w[0].distance(w[1]);
            self.cum.push(total);
        }
        high - low
    }

    /// The points that are in the outline whatever the simplification
    /// does: the ends of the stretches, the first point on each side of the
    /// box, the welded points.
    fn pin(&mut self, mesh: &PieceMesh) {
        let count = mesh.rim.len();
        self.keep.clear();
        self.keep.resize(count, false);
        self.whole.clear();
        self.whole.resize(mesh.rim_arcs.len(), false);
        for arc in &mesh.rim_arcs {
            self.keep[arc.rim.start as usize] = true;
        }
        let rim = &self.raw[..count];
        let mut extreme = [0; 4];
        for (k, p) in rim.iter().enumerate() {
            if p.x < rim[extreme[0]].x {
                extreme[0] = k;
            }
            if p.x > rim[extreme[1]].x {
                extreme[1] = k;
            }
            if p.y < rim[extreme[2]].y {
                extreme[2] = k;
            }
            if p.y > rim[extreme[3]].y {
                extreme[3] = k;
            }
        }
        for k in extreme {
            self.keep[k] = true;
        }
        for k in 0..count {
            if self.weld[k] != NONE {
                self.keep[k] = true;
            }
        }
        // A point pinned on a lip pins the same point of the other lip.
        for (i, lip) in mesh.rim_arcs.iter().enumerate() {
            let j = self.mate[i];
            if j == NONE || (j as usize) < i {
                continue;
            }
            let base = mesh.rim_arcs[j as usize].rim.start + lip.rim.end;
            for k in lip.rim.start..=lip.rim.end {
                let (a, b) = (k as usize % count, (base - k) as usize % count);
                let either = self.keep[a] || self.keep[b];
                self.keep[a] = either;
                self.keep[b] = either;
            }
        }
    }

    /// Simplifies every stretch between its pinned points; the lips of a
    /// dart together.
    fn simplify(&mut self, mesh: &PieceMesh) {
        let count = mesh.rim.len();
        for (i, arc) in mesh.rim_arcs.iter().enumerate() {
            let j = self.mate[i];
            if j != NONE && (j as usize) < i {
                continue;
            }
            let lip = (j != NONE).then(|| {
                let other = &mesh.rim_arcs[j as usize];
                Lip {
                    base: other.rim.start + arc.rim.end,
                    rate: self.rate(other.rim.clone(), LENGTH_TOL_MM),
                    pair_rate: self.rate(arc.rim.clone(), LIP_PAIR_TOL_MM),
                }
            });
            let rate = self.rate(arc.rim.clone(), LENGTH_TOL_MM);
            let mut from = arc.rim.start;
            for k in arc.rim.start + 1..=arc.rim.end {
                if self.keep[k as usize % count] {
                    self.simplify_span(from, k, rate, lip.as_ref(), count);
                    from = k;
                }
            }
        }
    }

    /// How much length a chord may lose per mm of the path it replaces, on
    /// the stretch `rim` allowed to lose `tolerance` in all.
    fn rate(&self, rim: Range<u32>, tolerance: f64) -> f64 {
        let length = self.cum[rim.end as usize] - self.cum[rim.start as usize];
        if length > 0.0 {
            tolerance / length
        } else {
            0.0
        }
    }

    /// Douglas–Peucker between the kept points `from` and `to`, with the
    /// two conditions of the [module docs](self); on a lip, the same span
    /// of the other lip at once.
    fn simplify_span(&mut self, from: u32, to: u32, rate: f64, lip: Option<&Lip>, count: usize) {
        self.stack.clear();
        self.stack.push((from, to));
        while let Some((i, j)) = self.stack.pop() {
            if j <= i + 1 {
                continue;
            }
            let (far, mut at) = self.farthest(i, j);
            let (path, lost) = self.lost(i, j);
            let mut split = far > SIMPLIFY_TOL_MM * SIMPLIFY_TOL_MM || lost > rate * path;
            if let Some(lip) = lip {
                let (oi, oj) = (lip.base - j, lip.base - i);
                let (other_far, other_at) = self.farthest(oi, oj);
                let (other_path, other_lost) = self.lost(oi, oj);
                split |= other_far > SIMPLIFY_TOL_MM * SIMPLIFY_TOL_MM
                    || other_lost > lip.rate * other_path
                    || (lost - other_lost).abs() > lip.pair_rate * path;
                if other_far > far {
                    at = lip.base - other_at;
                }
            }
            if split {
                self.keep[at as usize % count] = true;
                if let Some(lip) = lip {
                    self.keep[(lip.base - at) as usize % count] = true;
                }
                self.stack.push((i, at));
                self.stack.push((at, j));
            }
        }
    }

    /// Of the points strictly between `i` and `j`, the farthest from the
    /// segment between the two: its squared distance and which it is. With
    /// every point on the segment, the middle one.
    fn farthest(&self, i: u32, j: u32) -> (f64, u32) {
        let (from, to) = (self.raw[i as usize], self.raw[j as usize]);
        let mut best = (0.0, i + (j - i) / 2);
        for k in i + 1..j {
            let away = distance_squared_to_segment(self.raw[k as usize], from, to);
            if away > best.0 {
                best = (away, k);
            }
        }
        best
    }

    /// Length of the rim from `i` to `j`, and how much shorter the chord
    /// is.
    fn lost(&self, i: u32, j: u32) -> (f64, f64) {
        let path = self.cum[j as usize] - self.cum[i as usize];
        let chord = self.raw[i as usize].distance(self.raw[j as usize]);
        (path, path - chord)
    }

    /// Gives all their points back to the stretches marked whole.
    fn restore(&mut self, mesh: &PieceMesh) {
        let count = mesh.rim.len();
        for (i, arc) in mesh.rim_arcs.iter().enumerate() {
            if self.whole[i] {
                for k in arc.rim.clone() {
                    self.keep[k as usize % count] = true;
                }
            }
        }
    }

    /// Writes points, edges and welds of the outline from the kept points.
    fn build(&mut self, mesh: &PieceMesh, out: &mut PatternPiece) {
        let count = mesh.rim.len();
        out.points.clear();
        out.rim_at.clear();
        out.edges.clear();
        out.welds.clear();
        self.index.clear();
        self.index.resize(count, NONE);
        for k in 0..count {
            if self.keep[k] {
                self.index[k] = small(out.points.len());
                out.points.push(self.raw[k]);
                out.rim_at.push(small(k));
            }
        }
        let segments = small(out.points.len());
        out.points.push(self.raw[count]);
        out.rim_at.push(small(count));
        self.edge_of.clear();
        for (i, arc) in mesh.rim_arcs.iter().enumerate() {
            let start = self.index[arc.rim.start as usize];
            let end = if arc.rim.end as usize == count {
                segments
            } else {
                self.index[arc.rim.end as usize]
            };
            self.edge_of
                .extend(std::iter::repeat_n(small(i), (end - start) as usize));
            out.edges.push(PatternEdge {
                arc: arc.arc,
                curve: arc.curve,
                kind: arc.kind,
                line: start..end + 1,
                len_mm: 0.0,
            });
        }
        for k in 0..count {
            let other = self.weld[k];
            if other != NONE && small(k) < other {
                out.welds.push([self.index[k], self.index[other as usize]]);
            }
        }
    }

    /// The point of the outline welded to point `q`, or `NONE`.
    fn partner(&self, out: &PatternPiece, q: u32) -> u32 {
        let other = self.weld[out.rim_at[q as usize] as usize];
        if other == NONE {
            NONE
        } else {
            self.index[other as usize]
        }
    }

    /// Marks edge `edge`, and the other lip if it is one, to get all its
    /// points back. Whether that is news.
    fn want_whole(&mut self, edge: u32) -> bool {
        let mut news = false;
        for e in [edge, self.mate[edge as usize]] {
            if e != NONE && !self.whole[e as usize] {
                self.whole[e as usize] = true;
                news = true;
            }
        }
        news
    }

    /// Whether the outline touches itself where it may not, exactly, and
    /// whether a stretch that is involved has points to get back.
    fn verify(&mut self, out: &PatternPiece) -> Verdict {
        let mut verdict = Verdict::default();
        let ring = Ring::of(out);
        if ring.count < 3 {
            verdict.bad = true;
            return verdict;
        }
        self.verify_neighbours(out, ring, &mut verdict);
        self.verify_pairs(out, ring, &mut verdict);
        self.verify_welds(out, ring, &mut verdict);
        verdict
    }

    /// Notes that the two segments `pair` touch where they may not: their
    /// stretches get their points back, if they have any to get.
    fn blame(&mut self, ring: Ring<'_>, verdict: &mut Verdict, pair: [u32; 2]) {
        verdict.bad = true;
        for segment in pair {
            verdict.grew |= self.want_whole(self.edge_of[(segment % ring.count) as usize]);
        }
    }

    /// Neighbours share an end, and must not fold back on each other,
    /// unless they are the two lips of a dart closed on each other at its
    /// apex.
    fn verify_neighbours(&mut self, out: &PatternPiece, ring: Ring<'_>, verdict: &mut Verdict) {
        for q in 0..ring.count {
            let closed = self.partner(out, q) == (q + 2) % ring.count;
            if !closed && folded(ring.at(q + 1), ring.at(q), ring.at(q + 2)) {
                self.blame(ring, verdict, [q, q + 1]);
            }
        }
    }

    /// Every pair of segments that are not neighbours: they may meet only
    /// at a weld. A sweep along x, as the overlap check of the flattening
    /// (a segment can only meet those that start before it ends).
    fn verify_pairs(&mut self, out: &PatternPiece, ring: Ring<'_>, verdict: &mut Verdict) {
        let min_x = |q: u32| ring.at(q).x.min(ring.at(q + 1).x);
        self.order.clear();
        self.order.extend(0..ring.count);
        self.order
            .sort_unstable_by(|&a, &b| min_x(a).total_cmp(&min_x(b)).then(a.cmp(&b)));
        for first in 0..self.order.len() {
            let one = self.order[first];
            let [from, to] = [ring.at(one), ring.at(one + 1)];
            let (right, low, high) = (from.x.max(to.x), from.y.min(to.y), from.y.max(to.y));
            for second in first + 1..self.order.len() {
                let other = self.order[second];
                let [start, end] = [ring.at(other), ring.at(other + 1)];
                if start.x.min(end.x) > right {
                    break;
                }
                if start.y.min(end.y) > high || start.y.max(end.y) < low {
                    continue;
                }
                let apart = one.abs_diff(other);
                if apart == 1 || apart == ring.count - 1 || !segments_meet(from, to, start, end) {
                    continue;
                }
                // Meeting at a weld is what a weld is; anything more is
                // not. `joint`: the welded point, and the other end of
                // each of the two segments.
                let mut shared = 0;
                let mut joint = [from, to, end];
                let next = (other + 1) % ring.count;
                for (p, here, there) in [(one, from, to), ((one + 1) % ring.count, to, from)] {
                    for (r, beyond) in [(other, end), (next, start)] {
                        if self.partner(out, p) == r {
                            shared += 1;
                            joint = [here, there, beyond];
                        }
                    }
                }
                let allowed = match shared {
                    0 => false,
                    1 => !folded(joint[0], joint[1], joint[2]),
                    _ => true,
                };
                if !allowed {
                    self.blame(ring, verdict, [one, other]);
                }
            }
        }
    }

    /// At a weld the outline passes twice through one point: the two
    /// passes must not cross. Along a dart closed for a stretch the side
    /// is asked where the lips part, at both ends, and must be the same.
    fn verify_welds(&mut self, out: &PatternPiece, ring: Ring<'_>, verdict: &mut Verdict) {
        let count = ring.count;
        let mut pending = None;
        for q in 0..count {
            let r = self.partner(out, q);
            if r == NONE || r < q {
                continue;
            }
            let (before, after) = ((q + count - 1) % count, (q + 1) % count);
            let (r_before, r_after) = ((r + count - 1) % count, (r + 1) % count);
            let pass = [ring.at(before), ring.at(q), ring.at(after)];
            // The other pass arrives from `r − 1` and leaves to `r + 1`;
            // each of the two is the same point as a neighbour of `q`
            // (welded to it, or the apex itself), or on one side.
            let leaves = if self.partner(out, before) == r_after {
                Some(None)
            } else {
                side(pass, ring.at(r_after)).map(Some)
            };
            let arrives = if r_before == after || self.partner(out, after) == r_before {
                Some(None)
            } else {
                side(pass, ring.at(r_before)).map(Some)
            };
            if leaves != Some(None) {
                // Not the continuation of a closed stretch.
                pending = None;
            }
            let fine = match (leaves, arrives) {
                (Some(Some(x)), Some(Some(y))) => x == y,
                (Some(Some(x)), Some(None)) => {
                    pending = Some(x);
                    true
                }
                (Some(None), Some(Some(y))) => pending.take().is_none_or(|x| x == y),
                (Some(None), Some(None)) => true,
                _ => false,
            };
            if !fine {
                self.blame(ring, verdict, [before, q]);
                self.blame(ring, verdict, [r_before, r]);
            }
        }
    }

    /// Distance from `p` to the outline, squared.
    fn clearance_squared(points: &[DVec2], p: DVec2) -> f64 {
        points
            .windows(2)
            .map(|w| distance_squared_to_segment(p, w[0], w[1]))
            .fold(f64::INFINITY, f64::min)
    }

    /// The label point: the point of a grid, or the middle of a chord of
    /// one of its rows, farthest from the outline, then moved uphill by
    /// steps that cannot leave the piece. An approximation of the pole of
    /// inaccessibility (the centre of the largest inscribed circle), good
    /// to a fraction of a cell where the grid has found the right basin.
    fn label(&mut self, out: &mut PatternPiece) {
        let points = &out.points;
        let size = out.bbox[1];
        let cell = size.max_element() / f64::from(LABEL_CELLS);
        let mut best = (0.0, 0.5 * size);
        if cell > 0.0 {
            let mut y = 0.5 * cell;
            while y < size.y {
                // Where the row crosses the outline: even–odd, each edge
                // closed below and open above.
                self.xs.clear();
                for w in points.windows(2) {
                    let (a, b) = (w[0], w[1]);
                    if (a.y <= y) != (b.y <= y) {
                        self.xs.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
                    }
                }
                self.xs.sort_unstable_by(f64::total_cmp);
                for chord in self.xs.as_chunks::<2>().0 {
                    let mut try_at = |x: f64| {
                        // No farther from the outline than from the ends
                        // of its chord: most points are passed over here.
                        let bound = (x - chord[0]).min(chord[1] - x);
                        if bound * bound > best.0 {
                            let p = DVec2::new(x, y);
                            let room = Self::clearance_squared(points, p);
                            if room > best.0 {
                                best = (room, p);
                            }
                        }
                    };
                    try_at(f64::midpoint(chord[0], chord[1]));
                    let mut x = cell * ((chord[0] / cell).floor() + 0.5);
                    while x < chord[1] {
                        try_at(x);
                        x += cell;
                    }
                }
                y += cell;
            }
        }
        // Uphill: a step shorter than the distance to the outline stays
        // inside.
        let mut step = cell;
        for _ in 0..LABEL_REFINE {
            step *= 0.5;
            let from = best;
            for (dx, dy) in [
                (-1.0, -1.0),
                (0.0, -1.0),
                (1.0, -1.0),
                (-1.0, 0.0),
                (1.0, 0.0),
                (-1.0, 1.0),
                (0.0, 1.0),
                (1.0, 1.0),
            ] {
                let offset = step * DVec2::new(dx, dy);
                if offset.length_squared() >= from.0 {
                    continue;
                }
                let p = from.1 + offset;
                let room = Self::clearance_squared(points, p);
                if room > best.0 {
                    best = (room, p);
                }
            }
        }
        out.label_at = best.1;
        out.label_room_mm = best.0.sqrt();
    }

    /// The grain line: the vertical chord of the piece half the room of
    /// the label to its left, through the height of the label, shortened
    /// at both ends. It is inside the circle of the label where it passes
    /// it, so it is a chord of the piece.
    fn grain(out: &mut PatternPiece) {
        let at = out.label_at;
        out.grain = [at, at];
        let x = at.x - 0.5 * out.label_room_mm;
        let (mut above, mut below) = (f64::NEG_INFINITY, f64::INFINITY);
        for w in out.points.windows(2) {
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
            let inset = GRAIN_INSET_MM.min(0.25 * (below - above));
            out.grain = [DVec2::new(x, below - inset), DVec2::new(x, above + inset)];
        }
    }
}

/// The points of an outline as a ring: point `q` for any `q`, the closing
/// point left out.
#[derive(Clone, Copy)]
struct Ring<'a> {
    points: &'a [DVec2],
    count: u32,
}

impl<'a> Ring<'a> {
    fn of(out: &'a PatternPiece) -> Self {
        let points = &out.points[..out.points.len().saturating_sub(1)];
        Self {
            points,
            count: small(points.len()),
        }
    }

    fn at(self, q: u32) -> DVec2 {
        self.points[(q % self.count) as usize]
    }
}

/// The other lip of the dart being simplified.
struct Lip {
    /// Point `k` of this lip is point `base − k` of the other.
    base: u32,
    /// Length the other lip may lose per mm.
    rate: f64,
    /// Difference of the losses of the two lips allowed per mm.
    pair_rate: f64,
}

/// What [`OutlineWorkspace::verify`] found.
#[derive(Debug, Default, Clone, Copy)]
struct Verdict {
    /// The outline touches itself where it may not.
    bad: bool,
    /// A stretch involved has points to get back.
    grew: bool,
}

/// The length of every edge, on the points of the outline. The segments
/// are added up along the curve, also where the rim runs against it, as
/// [`PieceMesh::arc_length`] does.
fn measure(mesh: &PieceMesh, out: &mut PatternPiece) {
    for (edge, arc) in out.edges.iter_mut().zip(&mesh.rim_arcs) {
        let line = &out.points[edge.line.start as usize..edge.line.end as usize];
        let lengths = line.windows(2).map(|w| w[0].distance(w[1]));
        edge.len_mm = if arc.reversed {
            lengths.rev().sum()
        } else {
            lengths.sum()
        };
    }
}

/// Distance from `p` to the segment `ab`, squared.
fn distance_squared_to_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let length = ab.length_squared();
    let t = if length > 0.0 {
        ((p - a).dot(ab) / length).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance_squared(a + t * ab)
}

/// Whether the segments `joint → a` and `joint → b` lie on each other for
/// a stretch: in line, on the same side of `joint`. Exact. A segment with
/// no length counts as folded.
fn folded(joint: DVec2, a: DVec2, b: DVec2) -> bool {
    if orient2d(joint, a, b) != 0.0 {
        return false;
    }
    // In line: compare along an axis on which `a` is away from `joint`.
    let same_side = |a: f64, b: f64, joint: f64| {
        if a < joint {
            Some(b < joint)
        } else if a > joint {
            Some(b > joint)
        } else {
            None
        }
    };
    same_side(a.x, b.x, joint.x)
        .or_else(|| same_side(a.y, b.y, joint.y))
        .unwrap_or(true)
}

/// On which side of the path `pass[0] → pass[1] → pass[2]` the point `p`
/// is, seen from the corner `pass[1]`: `true` on the left. `None` if it is
/// on the path, or the path folds back on itself. Exact.
///
/// The two segments divide the plane around the corner into two sectors.
/// Where the path turns left the left sector is the convex one, the points
/// to the left of both segments; where it turns right the right one is.
fn side(pass: [DVec2; 3], p: DVec2) -> Option<bool> {
    let [a, m, b] = pass;
    let (first, second) = (orient2d(a, m, p), orient2d(m, b, p));
    let turn = orient2d(a, m, b);
    if turn > 0.0 {
        if first > 0.0 && second > 0.0 {
            Some(true)
        } else if first < 0.0 || second < 0.0 {
            Some(false)
        } else {
            None
        }
    } else if turn < 0.0 {
        if first < 0.0 && second < 0.0 {
            Some(false)
        } else if first > 0.0 || second > 0.0 {
            Some(true)
        } else {
            None
        }
    } else if folded(m, a, b) || first == 0.0 {
        None
    } else {
        Some(first > 0.0)
    }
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
