//! Rings of free border of a garment, read on its pattern (M8-T02).
//!
//! Once the garment is sewn, what is left of its border is the **free
//! border**: the edges of the outlines that are in no seam and not on the
//! centre (hem, neckline, waist, armhole, the bottom of a sleeve), on every
//! half and on every copy of the pieces. [`rings`] walks it: a waist goes
//! round the body through the side seams, over the mouths of the darts,
//! across the fold and through the mirrored copies, and comes back to where
//! it started. The length of that walk is what a head, a hand or the hips
//! must pass through, and what a waistband is as long as.
//!
//! The rule is that of `mou_sim::sew::loops`, which walks the segments of
//! the simulation meshes: here a whole edge is one step, and its length is
//! the printed one ([`PatternEdge::len_mm`](crate::outline::PatternEdge)),
//! in f64. The two find the same rings in the same order; the lengths of
//! the simulation are shorter by what its chords cut off the curves
//! (`crates/mou-core/tests/rings_golden.rs` measures it).
//!
//! # Places
//!
//! A piece is in the garment up to four times: itself, its mirrored half if
//! it is on the fold, its mirrored copy if it is cut twice, and the
//! mirrored half of that copy. The first and the last are on the traced
//! side of the body, the other two across ([`Place`]). Corner `c` of a
//! piece is where its edge `c` starts and the edge before it ends. On the
//! fold the two halves have the same corner, not two that are sewn.
//!
//! # The walk
//!
//! - **Along a piece**: at a corner with exactly two free ends the walk goes
//!   on from one edge to the other. This is also how it passes the fold.
//! - **Across a seam**: the corners sewn together, directly or through
//!   others (two seams that meet at one point), are one **point** of the
//!   garment, found with a union-find (Tarjan 1975) over the two ends of
//!   every seam. Round a point of the border the pieces are a fan, and only
//!   the first and the last have a free edge there: the walk goes from one
//!   to the other, whatever lies between. The pieces are sewn like to like
//!   on each side of the body, a centre seam to the copy, or to the other
//!   half if there is no copy.
//! - **A centre left open** ([`CentreKind::Open`]) is crossed as a sewn one,
//!   as the simulation wears it closed; the step says so
//!   ([`Crossing::Open`]): there the ring can be undone.
//! - **What does not close**: a point with one free end only (a centre
//!   whose mirrored copy is not there, a seam towards a piece that has no
//!   outline yet), or with more than two (borders that touch). The walk
//!   ends there, and what it passed is an **open chain**
//!   ([`Ring::closed`] is false).
//!
//! With the mirror off, the line along the middle of the body is an edge as
//! any other: free if nothing says what it is. Half a garment then has one
//! closed ring that runs down its middle too; it is closed, but it does not
//! go round a body.
//!
//! Every free edge, at every place it is in, is in exactly one ring or open
//! chain, once.
//!
//! # Lengths
//!
//! [`Ring::printed_mm`] is the sum of the printed lengths,
//! [`Ring::sewn_mm`] that of each length over the ratio its edge is
//! gathered by ([`RingPiece::gather`]). An edge opened to a fan (a flared
//! hem) is not gathered: it is as long worn as it is printed. A crossing
//! has no length.
//!
//! # Cost
//!
//! Linear in the edges and seams, but for the union-find. No hashing: the
//! same input gives the same bytes. Nothing is allocated once [`Rings`] has
//! grown to the size of the garment.

use std::ops::Range;

use crate::outline::{CentreKind, PatternPiece};
use crate::seams::{SeamKind, SeamTable};

/// No node, no end, no ring, in the work tables.
const NONE: u32 = u32::MAX;

/// In [`Rings::label`]: the point is on a centre left open. Seam `i` is
/// `i + 1`, so that the least label says the opening first.
const OPEN: u32 = 0;

/// The times a piece can be in the garment.
const PLACES: usize = 4;

/// The places on each side of the body: traced, mirrored.
const BY_SIDE: [[usize; 2]; 2] = [[0, 3], [1, 2]];

/// A piece of the garment, as [`rings`] reads it. The pieces are given in
/// the order of the seam table ([`SeamSide::piece`](crate::seams::SeamSide)).
#[derive(Debug, Clone, Copy)]
pub struct RingPiece<'a> {
    /// The outline as it is printed, hems and openings included; empty if
    /// the piece has not been flattened yet.
    pub outline: &'a PatternPiece,
    /// What the edges on the centre are, one per edge, or empty.
    pub centre: &'a [Option<CentreKind>],
    /// Per edge, the ratio a **free** edge is gathered by ("Arriccia"): its
    /// printed length over the length it is gathered to; or empty if none
    /// is. A ratio that is not a number above 1 is read as 1. Not the ratio
    /// a hem is opened by to flare.
    pub gather: &'a [f64],
    /// Whether the piece is cut twice, the second mirrored.
    pub copy: bool,
}

/// Which of the times a piece is in the garment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Place {
    /// On the mirrored copy of the piece, not on the piece.
    pub copy: bool,
    /// On the half across the fold.
    pub half: bool,
}

impl Place {
    /// Whether it is across the body from where the piece was traced. The
    /// mirrored half of a mirrored copy is on the traced side.
    pub fn across(self) -> bool {
        self.copy != self.half
    }

    fn index(self) -> usize {
        usize::from(self.half) + 2 * usize::from(self.copy)
    }

    fn of(index: usize) -> Self {
        Self {
            copy: index >= 2,
            half: index % 2 == 1,
        }
    }
}

/// How the walk goes from an edge to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Crossing {
    /// Along the outline of the same piece: a corner, or the fold.
    Along,
    /// Over a seam: an index into [`SeamTable::seams`]. Where several seams
    /// meet at the point, the first of them.
    Seam(u32),
    /// Over a centre left open.
    Open,
    /// Nowhere: the end of an open chain.
    End,
}

/// A free edge of the garment, as a ring passes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingEdge {
    /// Index of the piece in the slice given to [`rings`].
    pub piece: u32,
    /// Index of the edge in [`PatternPiece::edges`].
    pub edge: u32,
    pub place: Place,
    /// Whether the ring runs from the end of the edge to its start, in the
    /// order of the outline of the piece (at every place: a mirrored edge
    /// has the start of the edge it mirrors).
    pub reversed: bool,
    /// Its printed length, mm.
    pub printed_mm: f64,
    /// That length over the ratio it is gathered by, mm.
    pub sewn_mm: f64,
    /// How the ring goes on from here.
    pub next: Crossing,
}

/// A closed ring of free border, or an open chain of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Ring {
    /// Its edges in [`Rings::edges`], in the order of the walk.
    pub edges: Range<u32>,
    /// Sum of the printed lengths, mm.
    pub printed_mm: f64,
    /// Sum of the sewn lengths, mm: the girth of the border as it is worn.
    pub sewn_mm: f64,
    /// Whether the walk comes back to where it started.
    pub closed: bool,
}

/// An end of a chain of free edges at a corner, or two that go on into each
/// other.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Node {
    /// The first two ends of free edges here: end `2 s` is the start of
    /// free edge `s`, `2 s + 1` its end.
    ends: [u32; 2],
    /// How many there are; 3 for more.
    degree: u8,
    /// The node the walk jumps to, or [`NONE`].
    partner: u32,
}

/// The rings of free border of a garment. See the [module docs](self).
///
/// Reused from one call of [`rings`] to the next: it holds its own work
/// buffers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rings {
    /// The open chains, then the closed rings, each group in the order of
    /// its first edge: pieces, then edges, then places. A closed ring starts
    /// at that edge and runs as the outline does there.
    pub rings: Vec<Ring>,
    /// The edges of the rings, one ring after the other.
    pub edges: Vec<RingEdge>,
    /// Pieces that have no outline yet: the rings that would pass them are
    /// open chains or are not there, and nothing should be concluded.
    pub missing: u32,
    /// Work: per piece, its first node; one more at the end.
    first: Vec<u32>,
    /// Work: the free edges, in the order above.
    free: Vec<RingEdge>,
    /// Work: the nodes of the two ends of each free edge.
    corners: Vec<[u32; 2]>,
    /// Work: whether a walk has passed the free edge.
    used: Vec<bool>,
    /// Work: per corner at every place, the free edges there.
    nodes: Vec<Node>,
    /// Work: per node, another of the point it is sewn into; the root says
    /// itself. Once [`rings`] is done, the root.
    root: Vec<u32>,
    /// Work: per root, what is sewn there: the least of [`OPEN`] and the
    /// seams plus one.
    label: Vec<u32>,
    /// Per root: the ring that passes the point, or [`NONE`].
    through: Vec<u32>,
}

impl Rings {
    /// No ring.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties everything, keeping the buffers.
    pub fn clear(&mut self) {
        self.rings.clear();
        self.edges.clear();
        self.missing = 0;
        self.first.clear();
        self.free.clear();
        self.corners.clear();
        self.used.clear();
        self.nodes.clear();
        self.root.clear();
        self.label.clear();
        self.through.clear();
    }

    /// The edges of ring `ring`, in the order of the walk; empty if there is
    /// no such ring.
    pub fn edges_of(&self, ring: usize) -> &[RingEdge] {
        self.rings
            .get(ring)
            .and_then(|r| self.edges.get(r.edges.start as usize..r.edges.end as usize))
            .unwrap_or(&[])
    }

    /// The closed rings.
    pub fn closed(&self) -> impl Iterator<Item = (usize, &Ring)> + '_ {
        self.rings.iter().enumerate().filter(|(_, r)| r.closed)
    }

    /// The ring, or open chain, that passes the point where corner `corner`
    /// of piece `piece` is sewn: the start of its edge `corner`, which is
    /// the end of the edge before. The corner may be on no free edge itself.
    /// This is how one asks which border an opening along a seam reaches:
    /// with the two corners of an edge of that seam. `None` inside the
    /// garment, and for a corner or a place that is not there.
    pub fn through(&self, piece: usize, corner: usize, place: Place) -> Option<usize> {
        let first = *self.first.get(piece)? as usize;
        let count = (*self.first.get(piece + 1)? as usize - first) / PLACES;
        if corner >= count {
            return None;
        }
        let root = *self.root.get(first + place.index() * count + corner)?;
        let ring = *self.through.get(root as usize)?;
        (ring != NONE).then_some(ring as usize)
    }

    /// Where ring `ring` passes the point where corner `corner` of piece
    /// `piece` is sewn (see [`Rings::through`]): the step it comes to the
    /// point with, an index into [`Rings::edges_of`]. The next one leaves
    /// from it. `None` if the ring does not pass there; for an open chain,
    /// also if it starts there.
    pub fn step_to(&self, ring: usize, piece: usize, corner: usize, place: Place) -> Option<usize> {
        if self.through(piece, corner, place)? != ring {
            return None;
        }
        let node = |piece: usize, corner: usize, place: Place| {
            let first = *self.first.get(piece)? as usize;
            let count = (*self.first.get(piece + 1)? as usize - first) / PLACES;
            let corner = corner.checked_rem(count)?;
            self.root
                .get(first + place.index() * count + corner)
                .copied()
        };
        let point = node(piece, corner, place)?;
        self.edges_of(ring).iter().position(|e| {
            // Corner `e` is the start of edge `e`, the next one its end.
            let end = e.edge as usize + usize::from(!e.reversed);
            node(e.piece as usize, end, e.place) == Some(point)
        })
    }

    /// The root of the point `node` is sewn into, halving the path.
    fn find(&mut self, mut node: u32) -> u32 {
        loop {
            let parent = self.root[node as usize];
            if parent == node {
                return node;
            }
            let grand = self.root[parent as usize];
            self.root[node as usize] = grand;
            node = grand;
        }
    }

    /// Makes one point of two nodes, with what sews them.
    fn join(&mut self, a: u32, b: u32, label: u32) {
        let (a, b) = (self.find(a), self.find(b));
        // The lower node is the root: the same points whatever the order.
        let (low, high) = (a.min(b) as usize, a.max(b) as usize);
        self.root[high] = small(low);
        self.label[low] = self.label[low].min(self.label[high]).min(label);
    }

    /// Sews edge `a` at one place to edge `b` at another, start to start, or
    /// start to end if `flip`.
    fn sew(&mut self, a: [u32; 2], b: [u32; 2], flip: bool, label: u32) {
        let [start, end] = if flip { [b[1], b[0]] } else { b };
        self.join(a[0], start, label);
        self.join(a[1], end, label);
    }

    /// Where the walk goes on from end `end` of a free edge, and how.
    fn onward(&self, end: u32) -> Option<(u32, Crossing)> {
        let at = self.corners[end as usize / 2][end as usize % 2] as usize;
        let node = self.nodes[at];
        match node.degree {
            2 => {
                let [a, b] = node.ends;
                Some((if a == end { b } else { a }, Crossing::Along))
            }
            1 if node.partner != NONE => {
                let crossing = match self.label[self.root[at] as usize] {
                    OPEN => Crossing::Open,
                    label => Crossing::Seam(label - 1),
                };
                Some((self.nodes[node.partner as usize].ends[0], crossing))
            }
            _ => None,
        }
    }

    /// Walks from end `start` of a free edge, away from it, and writes the
    /// ring.
    fn walk(&mut self, start: u32) {
        let first = small(self.edges.len());
        let ring = small(self.rings.len());
        let (mut printed_mm, mut sewn_mm) = (0.0, 0.0);
        let mut closed = false;
        let mut leave = start;
        loop {
            let at = leave as usize / 2;
            self.used[at] = true;
            for node in self.corners[at] {
                let root = self.root[node as usize];
                self.through[root as usize] = ring;
            }
            // An edge has two ends, `2 s` and `2 s + 1`: the other one.
            let onward = self.onward(leave ^ 1);
            let edge = RingEdge {
                reversed: leave % 2 == 1,
                next: onward.map_or(Crossing::End, |(_, crossing)| crossing),
                ..self.free[at]
            };
            self.edges.push(edge);
            printed_mm += edge.printed_mm;
            sewn_mm += edge.sewn_mm;
            let Some((next, _)) = onward else { break };
            if next == start {
                closed = true;
                break;
            }
            // `onward` pairs the ends two by two, so the walk can only come
            // back to its start: this is not reached, and never turns for
            // ever if it were.
            if self.used[next as usize / 2] {
                break;
            }
            leave = next;
        }
        self.rings.push(Ring {
            edges: first..small(self.edges.len()),
            printed_mm,
            sewn_mm,
            closed,
        });
    }
}

/// Writes into `out` the rings and the open chains of free border of the
/// garment made of `pieces`, sewn as `table` says. See the
/// [module docs](self).
///
/// Never panics: a seam that names a piece or an edge that is not there is
/// not sewn. The same input gives the same bytes, whatever `out` held
/// before. Does not allocate once `out` has grown to the size of the
/// garment.
pub fn rings(table: &SeamTable, pieces: &[RingPiece<'_>], out: &mut Rings) {
    let _span = tracing::trace_span!("rings").entered();
    out.clear();
    let mut nodes = 0;
    for piece in pieces {
        out.first.push(small(nodes));
        nodes += PLACES * piece.outline.edges.len();
        out.missing += u32::from(piece.outline.edges.is_empty());
    }
    out.first.push(small(nodes));
    let nobody = Node {
        ends: [NONE; 2],
        degree: 0,
        partner: NONE,
    };
    out.nodes.resize(nodes, nobody);
    out.root.extend((0..nodes).map(small));
    out.label.resize(nodes, NONE);
    out.through.resize(nodes, NONE);

    sew_all(table, pieces, out);
    free_edges(table, pieces, out);
    // From here on every node says its root.
    for node in 0..nodes {
        let root = out.find(small(node));
        out.root[node] = root;
    }
    partners(out);

    out.used.resize(out.free.len(), false);
    // The chains that do not close: each from one of its ends.
    for s in 0..out.free.len() {
        for end in [2 * small(s), 2 * small(s) + 1] {
            if !out.used[s] && out.onward(end).is_none() {
                out.walk(end);
            }
        }
    }
    // What is left is rings.
    for s in 0..out.free.len() {
        if !out.used[s] {
            out.walk(2 * small(s));
        }
    }
}

/// Whether piece `piece` is in the garment at place `place`.
fn is_there(piece: &RingPiece<'_>, place: usize) -> bool {
    let place = Place::of(place);
    (!place.copy || piece.copy) && (!place.half || piece.centre.contains(&Some(CentreKind::Fold)))
}

/// What edge `edge` is on the centre, if it is there.
fn centre_of(piece: &RingPiece<'_>, edge: usize) -> Option<CentreKind> {
    piece.centre.get(edge).copied().flatten()
}

/// The nodes of the start and of the end of edge `edge` of piece `p` at
/// place `place`; `None` if any of the three is not there.
fn ends(
    pieces: &[RingPiece<'_>],
    first: &[u32],
    p: usize,
    edge: usize,
    place: usize,
) -> Option<[u32; 2]> {
    let piece = pieces.get(p)?;
    let count = piece.outline.edges.len();
    if edge >= count || !is_there(piece, place) {
        return None;
    }
    let base = *first.get(p)? as usize;
    Some([edge, (edge + 1) % count].map(|corner| {
        let before = (corner + count - 1) % count;
        let on_fold = [corner, before]
            .map(|e| centre_of(piece, e))
            .contains(&Some(CentreKind::Fold));
        // A corner on the fold is the same on the two halves.
        let place = if on_fold { place & !1 } else { place };
        small(base + place * count + corner)
    }))
}

/// Sews the seams of the table and the centres left open.
fn sew_all(table: &SeamTable, pieces: &[RingPiece<'_>], out: &mut Rings) {
    // The corners of the other half that are on the fold are those of the
    // half: said here for [`Rings::through`], the walk never sees them.
    for (p, piece) in pieces.iter().enumerate() {
        let count = piece.outline.edges.len();
        for place in [1, 3] {
            for corner in 0..count {
                if let Some([node, _]) = ends(pieces, &out.first, p, corner, place) {
                    let own = out.first[p] + small(place * count + corner);
                    out.join(node, own, NONE);
                }
            }
        }
    }
    for (index, seam) in table.seams.iter().enumerate() {
        let label = small(index).saturating_add(1);
        let [left, right] = seam.sides;
        let (p, e) = (left.piece as usize, left.edge as usize);
        let (q, f) = (right.piece as usize, right.edge as usize);
        if right.twin {
            across(pieces, out, p, e, label);
        } else if p == q {
            // The piece with itself: within each half and each copy.
            let flip = seam.kind == SeamKind::Dart || left.reversed != right.reversed;
            for place in 0..PLACES {
                if let (Some(a), Some(b)) = (
                    ends(pieces, &out.first, p, e, place),
                    ends(pieces, &out.first, q, f, place),
                ) {
                    out.sew(a, b, flip, label);
                }
            }
        } else {
            // Two pieces: like to like on each side of the body.
            let flip = left.reversed != right.reversed;
            for side in BY_SIDE {
                let at = |p, e, k: usize| {
                    let mut there = side
                        .into_iter()
                        .filter_map(|place| ends(pieces, &out.first, p, e, place));
                    there.nth(k)
                };
                let pairs = [0, 1].map(|k| at(p, e, k).zip(at(q, f, k)));
                for (a, b) in pairs.into_iter().flatten() {
                    out.sew(a, b, flip, label);
                }
            }
        }
    }
    for (p, piece) in pieces.iter().enumerate() {
        for (e, kind) in piece.centre.iter().enumerate() {
            if *kind == Some(CentreKind::Open) && table.seam_of(p, e).is_none() {
                across(pieces, out, p, e, OPEN);
            }
        }
    }
}

/// Sews edge `edge` of piece `p` to the same edge across the centre: on the
/// copy if there is one, each half to its own, else on the other half. To
/// nothing if there is neither.
fn across(pieces: &[RingPiece<'_>], out: &mut Rings, p: usize, edge: usize, label: u32) {
    let copy = pieces.get(p).is_some_and(|piece| piece.copy);
    let pairs: &[[usize; 2]] = if copy { &[[0, 2], [1, 3]] } else { &[[0, 1]] };
    for &[i, j] in pairs {
        if let (Some(a), Some(b)) = (
            ends(pieces, &out.first, p, edge, i),
            ends(pieces, &out.first, p, edge, j),
        ) {
            out.sew(a, b, false, label);
        }
    }
}

/// Lists the free edges at every place, and the ends of them at every node.
fn free_edges(table: &SeamTable, pieces: &[RingPiece<'_>], out: &mut Rings) {
    for (p, piece) in pieces.iter().enumerate() {
        for (e, edge) in piece.outline.edges.iter().enumerate() {
            if centre_of(piece, e).is_some() || table.seam_of(p, e).is_some() {
                continue;
            }
            let ratio = piece
                .gather
                .get(e)
                .copied()
                .filter(|r| r.is_finite() && *r > 1.0)
                .unwrap_or(1.0);
            for place in 0..PLACES {
                let Some(corners) = ends(pieces, &out.first, p, e, place) else {
                    continue;
                };
                let s = small(out.free.len());
                out.free.push(RingEdge {
                    piece: small(p),
                    edge: small(e),
                    place: Place::of(place),
                    reversed: false,
                    printed_mm: edge.len_mm,
                    sewn_mm: edge.len_mm / ratio,
                    next: Crossing::End,
                });
                out.corners.push(corners);
                for (end, corner) in [2 * s, 2 * s + 1].into_iter().zip(corners) {
                    let node = &mut out.nodes[corner as usize];
                    if let Some(slot) = node.ends.get_mut(usize::from(node.degree)) {
                        *slot = end;
                    }
                    node.degree = (node.degree + 1).min(3);
                }
            }
        }
    }
}

/// For every node with one free end, the node the walk jumps to: the other
/// one of its point, if there is exactly one.
fn partners(out: &mut Rings) {
    // Per root, in `through` (which the walks fill later): the first node
    // with one end found there.
    for node in 0..out.nodes.len() {
        if out.nodes[node].degree != 1 {
            continue;
        }
        let root = out.root[node] as usize;
        let first = out.through[root];
        if first == NONE {
            out.through[root] = small(node);
        } else if out.nodes[first as usize].partner == NONE {
            out.nodes[first as usize].partner = small(node);
            out.nodes[node].partner = first;
        } else {
            // A third end at one point: no telling which goes on into
            // which. Marked on the first, which is undone below.
            out.nodes[node].partner = CROWDED;
        }
    }
    for node in 0..out.nodes.len() {
        if out.nodes[node].partner == CROWDED {
            let first = out.through[out.root[node] as usize] as usize;
            let second = out.nodes[first].partner;
            out.nodes[node].partner = NONE;
            out.nodes[first].partner = NONE;
            if let Some(second) = out.nodes.get_mut(second as usize) {
                second.partner = NONE;
            }
        }
    }
    out.through.fill(NONE);
}

/// In [`Node::partner`] while [`partners`] runs: a third end at its point.
const CROWDED: u32 = u32::MAX - 1;

/// An index as `u32`: a garment has far fewer than four billion of anything.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
