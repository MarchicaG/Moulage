//! Seam pairs and cords of a garment: D63 (M4-T02).
//!
//! Two steps, one before the pieces are meshed and one after:
//!
//! 1. [`edge_counts`]: how many segments each stretch of each outline is
//!    divided into ([`MeshInput::counts`](crate::mesh::MeshInput::counts)),
//!    the same on the two sides of every seam;
//! 2. [`sew`]: with the meshes made at those counts, the vertices of the
//!    garment numbered once ([`Sewing::piece_first`], [`Sewing::copy_first`])
//!    and the [`Link`]s between them: a **pair** for every two vertices a
//!    seam sews together, a piece of **cord** for every segment of a free
//!    edge that is gathered.
//!
//! # Counts
//!
//! A stretch on its own (hem, neckline, fold, open centre, a free edge that
//! is gathered) has [`segments`]`(length, step)` segments: the whole number
//! of steps nearest to its printed length.
//!
//! The two sides of a seam have the count of the **shorter** printed side.
//! A side opened to be gathered is the longer one: at ×1.6 its segments are
//! 16 mm long on the table, and the 10 mm of the other side under the
//! needle. Counting on the shorter side keeps the finest segment of the
//! garment at the step (a side counted on the longer one would have
//! segments of 6 mm at ×1.6 and of 2 mm at ×6, and the solver is stable for
//! the step it was tuned at); what it costs is that the gathered border is
//! coarser than the lattice behind it, and the refinement of the mesh has
//! to grade one into the other.
//!
//! Vertex `k` of a side is at the fraction `k / n` of its printed length,
//! and the sewn length of a side is its printed length over one ratio for
//! the whole stretch, so the vertex is at the same fraction of the sewn
//! length: the pairs are at the same fraction of the two sides exactly, as
//! the notches are (`mou_pattern::seams`, "Notches").
//!
//! # Vertices of the garment
//!
//! Piece `p` is the `p`-th of the slice given (the order of the pieces of
//! the seam table). Its vertices are those of its [`SimMesh`], both halves
//! if it is on the fold, from [`Sewing::piece_first`]`[p]`; if the piece is
//! cut twice ([`SewPiece::copy`]) the vertices of its mirrored copy
//! ([`SimMesh::write_mirrored`]: the same indices) follow at once, from
//! [`Sewing::copy_first`]`[p]`. Vertex `v` of the mesh is
//! `piece_first[p] + v`, its image on the copy `copy_first[p] + v`.
//!
//! # Pairs
//!
//! By index along [`SimMesh::edge`], never by position: vertex `k` of side
//! 0 with vertex `n − k` of side 1, which runs against the seam; with
//! vertex `k` where the two sides are the same edge (the centre).
//!
//! - **Two pieces** ([`SeamKind::Join`]). Each piece is there once, or as
//!   its two halves (on the fold), or twice (a mirrored pair). The halves
//!   and copies of the two sides are sewn like to like: what is on the
//!   traced side of the body together, what is on the mirrored side
//!   together. A side left without the other (a piece cut once and not on
//!   the fold, sewn to a mirrored pair) is counted in
//!   [`Sewing::unpaired`].
//! - **A piece with itself**, the lips of a dart, the legs of a dart drawn
//!   as a V ([`SeamKind::Dart`]): the two edges within each half and each
//!   copy. Where the two edges meet (the apex) they share a vertex, which
//!   is sewn to nothing. Where the outline welds two lips, the two vertices
//!   are two at one point: a pair that starts closed. The legs of a V are
//!   two lines of the body and differ by millimetres: with one count for
//!   both, the longer leg has longer segments and is eased onto the
//!   shorter, the difference spread evenly along the seam.
//! - **The centre sewn** ([`SeamSide::twin`](mou_pattern::seams::SeamSide)):
//!   the edge with the same edge of the mirrored copy, vertex `k` with
//!   vertex `k`. On a piece without a copy but on the fold, the edge of one
//!   half with that of the other.
//! - **The centre open** ([`CentreKind::Open`], in no seam of the table):
//!   closed in the simulation, exactly as a centre sewn ([`OPEN`]).
//!
//! A vertex inside a sewn edge is in one pair. A vertex at an end of it is
//! in one pair for each seam that ends there: at a corner where two seams
//! meet it is in two (the underarm: side seam and armhole), and three
//! vertices sewn two by two are three pairs. The same two vertices are
//! never paired twice: where two seams of a run follow each other, or a
//! seam reaches the fold, the pair is written once, with the seam of the
//! lower index.
//!
//! # What is sewn on (M8, the flounce)
//!
//! A piece that is no region of the body has no seam in the table: [`sew_attached`] takes it after
//! those that have, and an [`Attach`] for each of its edges that is sewn. The pairs are those of a
//! seam ([`ATTACHED`]), vertex for vertex, but for two things:
//!
//! - the edge may be sewn to **a part** of the other, which has a vertex for each of its own
//!   ([`Attach::first`]): a ring of a flounce ends where it ends, in the middle of a hem;
//! - it is sewn to **one side** of a seam only. The three layers of a flounce in a seam are then a
//!   chain, flounce to one side and that side to the other: with the third pair too the seam is
//!   held a little better and the flounce a little worse (probe T2), and it is one colour more.
//!
//! The other edge stays what it was. A hem a flounce is sewn to is **no less a border** for
//! [`loops`] and for the cords, which are asked of the pieces of the garment alone: a neckline
//! holds the garment up with a flounce on it as without, and a gathered one is gathered.
//!
//! # Cords
//!
//! A free edge with "Arriccia" on ([`SewPiece::gather`]) is in no seam:
//! what gathers it is a cord along it. Each segment of the border of the
//! mesh on that edge is a link between its two ends, which ends at its
//! length on the table over the ratio (`rest1`). It starts from that length
//! on the table (`rest0`: the chord, which is the rest length of that side
//! of its triangle) until [`Sewing::set_start`] is given the pose: then
//! from the distance its two ends start at, as a pair does (D93). A link is
//! a distance kept both ways, and an edge opened to be gathered starts on
//! the body as long as it was before it was opened: asked for its length
//! on the table at once, a gathered waist of 732 mm is pushed to 1081 in
//! the first substep, and slides down the hips. On both halves and on the
//! copy.
//!
//! # Output
//!
//! [`Sewing::links`]: first the pairs, sorted by their two vertices, then
//! the cords in the order of pieces, edges and vertices. Not coloured (T06
//! does it). A pair has `rest1 = 0` and `rest0 = 0` until
//! [`Sewing::set_start`] is given the positions the garment starts from;
//! a cord has its chord on the table until then.
//!
//! The same input gives the same bytes, whatever the buffers held before;
//! nothing is allocated once they have grown to the size of the garment.
//!
//! # Loops of free border
//!
//! Once the garment is sewn, what is left of its border is the **free
//! border**: the segments of the meshes on the stretches that are in no
//! seam and on no centre (hem, neckline, waist, armhole, the bottom of a
//! sleeve), on every half and on every copy. [`loops`] walks it
//! ([`Loops`], M4-T06b): a waist goes round the body through the side
//! seams, over the mouths of the darts, across the fold and through the
//! mirrored copies, and comes back to where it started.
//!
//! - **Along a piece** the walk goes from a vertex to the next along the
//!   free segments. A vertex of the border has two segments of the border;
//!   one that has two free ones is inside a chain (the vertices on the
//!   fold, which the two halves share, are of this kind: the walk passes
//!   the fold without knowing), one that has one is the **end of a chain**.
//! - **Across a seam.** The vertices the pairs sew together, directly or
//!   through others (the three of a corner where two seams meet, sewn two
//!   by two), are one point of the garment. Round a point of the border of
//!   a sewn garment the pieces are a fan, and only the first and the last
//!   have a free segment there: two ends of chains. The walk **jumps** from
//!   one to the other ([`BAND_JUMP`] on the first) straight, whatever lies
//!   between them, and goes on along the chain of the other. The two lips
//!   of a dart end on the border and are sewn: a jump. A centre left open
//!   is closed by pairs: a jump as any other.
//! - **What does not close.** A point with one end of chain only (the
//!   centre of a half garment whose mirror is off, an edge whose seam has
//!   no other side), or with more than two (borders that touch): the chains
//!   that end there are not loops. They are counted
//!   ([`Loops::open_chains`], [`Loops::open_edges`]), never dropped in
//!   silence, and get no tape.
//!
//! Every free segment of the garment is so in exactly one loop or in one
//! open chain, and no vertex is in two loops.
//!
//! The **length** of a loop is the sum of its segments on the table
//! ([`SimMesh::rest`]: the chords, as the triangles have them), the jumps
//! being no length at all: two vertices sewn together are one point.
//!
//! ## Which loops have a tape (D83)
//!
//! - [`LoopClass::Cord`]: a loop with a gathered segment (a piece of cord).
//!   A tape without weight, as long as the cord when the ramp of the seams
//!   ends (each gathered segment over its ratio). When it starts the tape
//!   is as long as the loop is in the pose: the packing measures it there
//!   (D93); here its `rest0` is the paper.
//! - [`LoopClass::High`]: a loop the garment hangs from, with the cloth
//!   under it (a waist, a neckline). A tape as long as the paper, with the
//!   weight of a finished edge ([`crate::cpu::BAND_CLOTH_MM`], added by the
//!   packing). Which loops they are is read from the pose
//!   ([`Loops::classify`]): for every segment, the direction that goes from
//!   the border into the cloth (in the plane of its triangle, square to the
//!   segment) against gravity; the loop is high if the mean of that cosine,
//!   weighted by the length of the segments on the paper, is at least
//!   [`HIGH_COSINE`]. A waist has it near 1, a hem near −1, an armhole near
//!   0: the cloth is beside it more than under it.
//! - [`LoopClass::Bare`]: every other loop (hem, armhole, the bottom of a
//!   sleeve that is not gathered). Neither tape nor weight.

use std::borrow::Borrow;

use glam::Vec4;
use mou_pattern::outline::{CentreKind, PatternPiece};
use mou_pattern::rings::Place;
use mou_pattern::seams::{Seam, SeamKind};

use crate::cpu::{BAND_JUMP, Band, Link};
use crate::mesh::{SimMesh, segments};

/// [`Sewing::source`] of a pair that closes a centre left open.
pub const OPEN: u32 = u32::MAX - 1;

/// [`Sewing::source`] of a pair that sews on a piece with no seam in the table ([`Attach`]).
pub const ATTACHED: u32 = u32::MAX - 2;

/// [`Sewing::source`] of a piece of cord.
pub const CORD: u32 = u32::MAX;

/// [`Sewing::copy_first`] of a piece that is cut once.
pub const NO_COPY: u32 = u32::MAX;

/// A piece of the garment, as [`edge_counts`] and [`sew`] read it. The
/// pieces are given in the order of the seam table
/// ([`SeamSide::piece`](mou_pattern::seams::SeamSide::piece)).
#[derive(Debug, Clone, Copy)]
pub struct SewPiece<'a> {
    /// The outline that is meshed: the sewing line after hem and opening.
    pub outline: &'a PatternPiece,
    /// What the edges on the centre are, one per edge, or empty: as
    /// [`MeshInput::centre`](crate::mesh::MeshInput::centre).
    pub centre: &'a [Option<CentreKind>],
    /// Per edge, the ratio a **free** edge is gathered by ("Arriccia": its
    /// printed length over the length it is gathered to); 1 for every other
    /// edge, or empty if none is gathered. Not the ratio an edge is opened
    /// by: a hem opened to flare is not gathered, and the gathered side of
    /// a seam is gathered by the seam. A ratio that is not a number above 1
    /// is read as 1.
    pub gather: &'a [f64],
    /// Whether the piece is cut twice, the second mirrored.
    pub copy: bool,
}

/// An edge of a piece with no seam in the table, sewn to another edge or to a part of it. See "What
/// is sewn on" in the [module docs](self).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attach {
    /// The piece sewn on, by its place in the slice given to [`sew_attached`], and its edge: vertex
    /// `k` of it, as its outline runs.
    pub piece: u32,
    pub edge: u32,
    /// What it is sewn to, and which of the times that piece is in the garment. If `piece` is cut
    /// twice its copy is sewn to the image of that place across the body.
    pub to_piece: u32,
    pub to_edge: u32,
    pub to_place: Place,
    /// The vertex of `to_edge` that vertex 0 of `edge` is sewn to; vertex `k` to `first + k`, or to
    /// `first − k` if the two run against each other.
    pub first: u32,
    pub reversed: bool,
}

/// The segments of every stretch of every piece. See the
/// [module docs](self).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EdgeCounts {
    /// Per piece, where its stretches start in `counts`; one more at the end.
    first: Vec<u32>,
    counts: Vec<u32>,
}

impl EdgeCounts {
    /// No piece.
    pub fn new() -> Self {
        Self::default()
    }

    /// The counts of the stretches of piece `piece`: what
    /// [`MeshInput::counts`](crate::mesh::MeshInput::counts) takes. Empty
    /// for a piece that is not there.
    pub fn of(&self, piece: usize) -> &[u32] {
        match (self.first.get(piece), self.first.get(piece + 1)) {
            (Some(&from), Some(&to)) => self.counts.get(from as usize..to as usize).unwrap_or(&[]),
            _ => &[],
        }
    }

    /// Where stretch `edge` of piece `piece` is in `counts`.
    fn at(&self, piece: u32, edge: u32) -> Option<usize> {
        let from = *self.first.get(piece as usize)? as usize;
        let to = *self.first.get(piece as usize + 1)? as usize;
        let at = from + edge as usize;
        (at < to).then_some(at)
    }
}

/// Writes into `out` the segments of every stretch of `pieces`, sewn as
/// `seams` say ([`SeamTable::seams`](mou_pattern::seams::SeamTable::seams)):
/// at least one each, the same on the two sides of a seam. See "Counts" in
/// the [module docs](self).
///
/// Never panics: a side of a seam that names a piece or an edge that is not
/// there is not read. Does not allocate once `out` has grown.
pub fn edge_counts(pieces: &[SewPiece<'_>], seams: &[Seam], step_mm: f64, out: &mut EdgeCounts) {
    out.first.clear();
    out.counts.clear();
    for piece in pieces {
        out.first.push(small(out.counts.len()));
        out.counts.extend(
            piece
                .outline
                .edges
                .iter()
                .map(|e| segments(e.len_mm, step_mm)),
        );
    }
    out.first.push(small(out.counts.len()));

    for seam in seams {
        let at = seam.sides.map(|side| out.at(side.piece, side.edge));
        // The lengths are read on the outlines that are meshed, not in the
        // table: the shorter of those that are numbers.
        let mut short = f64::INFINITY;
        for (side, at) in seam.sides.iter().zip(at) {
            let len = pieces
                .get(side.piece as usize)
                .and_then(|p| p.outline.edges.get(side.edge as usize))
                .map(|e| e.len_mm);
            if let (Some(_), Some(len)) = (at, len)
                && len.is_finite()
            {
                short = short.min(len);
            }
        }
        if !short.is_finite() {
            continue;
        }
        let n = segments(short, step_mm);
        for at in at.into_iter().flatten() {
            out.counts[at] = n;
        }
    }
}

/// The pairs and the cords of a garment, with the numbering of its
/// vertices. See the [module docs](self). Reused from one call of [`sew`]
/// to the next.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sewing {
    /// The pairs (`links[..pairs]`), then the cords.
    pub links: Vec<Link>,
    /// Per link, where it comes from: the index of its seam in the table,
    /// [`OPEN`], or [`CORD`].
    pub source: Vec<u32>,
    /// How many of `links` are pairs: the first ones.
    pub pairs: u32,
    /// Per piece, its first vertex in the garment.
    pub piece_first: Vec<u32>,
    /// Per piece, the first vertex of its mirrored copy, or [`NO_COPY`].
    pub copy_first: Vec<u32>,
    /// The vertices of the garment.
    pub vertices: u32,
    /// The seams that could not be sewn at all: a piece without mesh, or
    /// two sides whose meshes do not have the same count (they were not
    /// made with [`edge_counts`]). Indices into the table, increasing.
    pub unsewn: Vec<u32>,
    /// Edges of a half or of a copy that have nothing to be sewn to: a
    /// piece cut once and not on the fold, sewn to a mirrored pair or along
    /// its centre.
    pub unpaired: u32,
    /// Work: the pairs as `[a, b, source]`, `a < b`.
    found: Vec<[u32; 3]>,
    /// Work: per piece, where its edges start in `sewn`; one more at the end.
    edge_first: Vec<u32>,
    /// Work: per edge of every piece, whether a seam of the table has it.
    sewn: Vec<bool>,
}

impl Sewing {
    /// Nothing sewn.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties everything, keeping the buffers.
    pub fn clear(&mut self) {
        self.links.clear();
        self.source.clear();
        self.pairs = 0;
        self.piece_first.clear();
        self.copy_first.clear();
        self.vertices = 0;
        self.unsewn.clear();
        self.unpaired = 0;
        self.found.clear();
        self.edge_first.clear();
        self.sewn.clear();
    }

    /// The seam pairs.
    pub fn pair_links(&self) -> &[Link] {
        self.links.get(..self.pairs as usize).unwrap_or(&[])
    }

    /// The pieces of cord.
    pub fn cord_links(&self) -> &[Link] {
        self.links.get(self.pairs as usize..).unwrap_or(&[])
    }

    /// Sets `rest0` of every link to the distance between its two vertices
    /// at `positions` (xyz, one per vertex of the garment, as
    /// [`State::pos`](crate::cpu::State::pos)): where the ramp of the seams
    /// starts from. A seam born from a line two pieces share starts at
    /// zero, the legs of a V at the width of the wedge (D63); a piece of
    /// cord at the length its segment has in the pose (D93), `rest1`
    /// staying its length on the table over the ratio. A link with a
    /// vertex past the end of `positions` keeps what it had.
    pub fn set_start(&mut self, positions: &[Vec4]) {
        for link in &mut self.links {
            if let (Some(a), Some(b)) = (
                positions.get(link.a as usize),
                positions.get(link.b as usize),
            ) {
                link.rest0 = a.truncate().distance(b.truncate());
            }
        }
    }

    /// Whether edge `edge` of piece `piece` is a side of a seam.
    fn is_sewn(&self, piece: usize, edge: usize) -> bool {
        self.edge_first
            .get(piece)
            .and_then(|&from| self.sewn.get(from as usize + edge))
            .copied()
            .unwrap_or(false)
    }

    /// Pairs the vertices `a` (from `base_a`) with the vertices `b` (from
    /// `base_b`), index for index or `b` backwards.
    fn pair(
        &mut self,
        (base_a, a): (u32, &[u32]),
        (base_b, b): (u32, &[u32]),
        flip: bool,
        source: u32,
    ) {
        let n = a.len().min(b.len());
        for k in 0..n {
            let va = base_a + a[k];
            let vb = base_b + b[if flip { n - 1 - k } else { k }];
            // The apex of a dart, a vertex on the fold: sewn to itself.
            if va != vb {
                self.found.push([va.min(vb), va.max(vb), source]);
            }
        }
    }
}

/// One of the at most four times a piece is in the garment: the piece or
/// its copy, the traced half or the mirrored one.
#[derive(Clone, Copy)]
struct Instance<'a> {
    mesh: &'a SimMesh,
    /// The first vertex of the piece or of its copy.
    base: u32,
    /// The mirrored half of a piece on the fold.
    half: bool,
}

impl<'a> Instance<'a> {
    /// The vertices of edge `edge` there, in the order of [`SimMesh::edge`].
    fn edge(&self, edge: u32) -> &'a [u32] {
        if self.half {
            self.mesh.mirrored_edge(edge as usize)
        } else {
            self.mesh.edge(edge as usize)
        }
    }
}

/// Instance `i` of a piece: 0 the piece, 1 its mirrored half, 2 its copy, 3
/// the mirrored half of its copy. Instances 0 and 3 are on the traced side
/// of the body, 1 and 2 on the mirrored side.
fn instance(mesh: &SimMesh, first: u32, copy_first: u32, i: usize) -> Option<Instance<'_>> {
    let half = i % 2 == 1;
    let copy = i >= 2;
    if (half && !mesh.is_unfolded()) || (copy && copy_first == NO_COPY) {
        return None;
    }
    Some(Instance {
        mesh,
        base: if copy { copy_first } else { first },
        half,
    })
}

/// The instances on each side of the body: traced, mirrored.
const BY_SIDE: [[usize; 2]; 2] = [[0, 3], [1, 2]];

/// Writes into `out` the numbering of the vertices of the garment and its
/// links: the pairs of `seams` and of the open centres, the cords of the
/// gathered free edges. `meshes[p]` is the mesh of `pieces[p]`, made with
/// the counts of [`edge_counts`]; an empty mesh (a piece that could not be
/// meshed) has no vertices and its seams are in [`Sewing::unsewn`]. See the
/// [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `out` held
/// before. Does not allocate once `out` has grown to the size of the
/// garment.
pub fn sew<M: Borrow<SimMesh>>(
    pieces: &[SewPiece<'_>],
    meshes: &[M],
    seams: &[Seam],
    out: &mut Sewing,
) {
    sew_attached(pieces, meshes, seams, &[], out);
}

/// [`sew`], and the pairs of `attached`: see "What is sewn on" in the [module docs](self). The
/// pieces that are sewn on are in `pieces` after those of the seam table. An [`Attach`] that names
/// a piece, an edge or a vertex that is not there is counted in [`Sewing::unpaired`].
///
/// With nothing attached, the bytes are those of [`sew`]. As it, never panics and does not allocate
/// once `out` has grown.
pub fn sew_attached<M: Borrow<SimMesh>>(
    pieces: &[SewPiece<'_>],
    meshes: &[M],
    seams: &[Seam],
    attached: &[Attach],
    out: &mut Sewing,
) {
    out.clear();

    // The vertices: each piece, then its copy.
    let mut at = 0_u32;
    for (p, piece) in pieces.iter().enumerate() {
        let n = meshes.get(p).map_or(0, |m| small(m.borrow().rest.len()));
        out.piece_first.push(at);
        at = at.saturating_add(n);
        if piece.copy {
            out.copy_first.push(at);
            at = at.saturating_add(n);
        } else {
            out.copy_first.push(NO_COPY);
        }
        out.edge_first.push(small(out.sewn.len()));
        out.sewn
            .resize(out.sewn.len() + piece.outline.edges.len(), false);
    }
    out.edge_first.push(small(out.sewn.len()));
    out.vertices = at;

    for (index, seam) in seams.iter().enumerate() {
        for side in seam.sides {
            let at = out
                .edge_first
                .get(side.piece as usize)
                .map(|&from| from as usize + side.edge as usize);
            if let Some(sewn) = at.and_then(|at| out.sewn.get_mut(at)) {
                *sewn = true;
            }
        }
        if !sew_seam(out, meshes, seam, small(index)) {
            out.unsewn.push(small(index));
        }
    }

    // The centres left open: closed as the sewn ones are.
    for (p, piece) in pieces.iter().enumerate() {
        let all = instances(out, meshes, p);
        for (e, kind) in piece.centre.iter().enumerate() {
            if *kind == Some(CentreKind::Open) && !out.is_sewn(p, e) && all[0].is_some() {
                across(out, &all, small(e), OPEN);
            }
        }
    }

    for attach in attached {
        if !sew_on(out, meshes, attach) {
            out.unpaired += 1;
        }
    }

    // Each two vertices once, with the lowest of the seams that sew them.
    out.found.sort_unstable();
    out.found
        .dedup_by(|next, kept| next[0] == kept[0] && next[1] == kept[1]);
    for &[a, b, source] in &out.found {
        out.links.push(Link {
            a,
            b,
            rest0: 0.0,
            rest1: 0.0,
        });
        out.source.push(source);
    }
    out.pairs = small(out.links.len());

    for (p, piece) in pieces.iter().enumerate() {
        cords(out, meshes, p, piece);
    }
}

/// The times piece `piece` is in the garment: see [`instance`]. None for a
/// piece that is not there.
fn instances<'a, M: Borrow<SimMesh>>(
    out: &Sewing,
    meshes: &'a [M],
    piece: usize,
) -> [Option<Instance<'a>>; 4] {
    let mut all = [None; 4];
    if let (Some(mesh), Some(&first), Some(&copy)) = (
        meshes.get(piece),
        out.piece_first.get(piece),
        out.copy_first.get(piece),
    ) {
        for (i, slot) in all.iter_mut().enumerate() {
            *slot = instance(mesh.borrow(), first, copy, i);
        }
    }
    all
}

/// The pairs of seam `index`; `false` if it cannot be sewn at all.
fn sew_seam<M: Borrow<SimMesh>>(out: &mut Sewing, meshes: &[M], seam: &Seam, index: u32) -> bool {
    let [left, right] = seam.sides;
    let of_left = instances(out, meshes, left.piece as usize);
    let of_right = instances(out, meshes, right.piece as usize);
    let (Some(first_left), Some(first_right)) = (of_left[0], of_right[0]) else {
        return false;
    };
    let vertices = first_left.edge(left.edge).len();
    if vertices == 0 || vertices != first_right.edge(right.edge).len() {
        return false;
    }
    if right.twin {
        return across(out, &of_left, left.edge, index);
    }
    if left.piece == right.piece {
        // The piece with itself: within each half and each copy.
        let flip = seam.kind == SeamKind::Dart || left.reversed != right.reversed;
        for i in of_left.into_iter().flatten() {
            out.pair(
                (i.base, i.edge(left.edge)),
                (i.base, i.edge(right.edge)),
                flip,
                index,
            );
        }
        return true;
    }
    // Two pieces: like to like on each side of the body.
    let flip = left.reversed != right.reversed;
    for side in BY_SIDE {
        let mut lefts = side.into_iter().filter_map(|i| of_left[i]);
        let mut rights = side.into_iter().filter_map(|i| of_right[i]);
        loop {
            match (lefts.next(), rights.next()) {
                (Some(i), Some(j)) => out.pair(
                    (i.base, i.edge(left.edge)),
                    (j.base, j.edge(right.edge)),
                    flip,
                    index,
                ),
                (None, None) => break,
                _ => out.unpaired += 1,
            }
        }
    }
    true
}

/// The pairs of `attach`, on the piece and on its copy; `false` if one of the two has nothing to
/// be sewn to.
fn sew_on<M: Borrow<SimMesh>>(out: &mut Sewing, meshes: &[M], attach: &Attach) -> bool {
    let own = instances(out, meshes, attach.piece as usize);
    let to = instances(out, meshes, attach.to_piece as usize);
    let at = usize::from(attach.to_place.half) + 2 * usize::from(attach.to_place.copy);
    // Across the body from an instance: the copy of a piece that has one, else its other half.
    let across = if to[2].is_some() { at ^ 2 } else { at ^ 1 };
    let mut done = false;
    for (own, to) in [(own[0], to[at]), (own[2], to[across])] {
        // Cut once: there is no copy to sew.
        let Some(own) = own else { continue };
        let edge = own.edge(attach.edge);
        let Some(part) = to.and_then(|to| {
            let all = to.edge(attach.to_edge);
            let (first, more) = (attach.first as usize, edge.len().checked_sub(1)?);
            let part = if attach.reversed {
                all.get(first.checked_sub(more)?..=first)
            } else {
                all.get(first..=first.checked_add(more)?)
            };
            Some((to.base, part?))
        }) else {
            return false;
        };
        out.pair((own.base, edge), part, attach.reversed, ATTACHED);
        done = true;
    }
    done
}

/// The cords of the gathered free edges of piece `p`.
fn cords<M: Borrow<SimMesh>>(out: &mut Sewing, meshes: &[M], p: usize, piece: &SewPiece<'_>) {
    let all = instances(out, meshes, p);
    for (e, &ratio) in piece.gather.iter().enumerate() {
        let free = piece.centre.get(e).copied().flatten().is_none() && !out.is_sewn(p, e);
        if !(free && ratio.is_finite() && ratio > 1.0) {
            continue;
        }
        for i in all.into_iter().flatten() {
            for w in i.edge(small(e)).windows(2) {
                let (Some(from), Some(to)) = (
                    i.mesh.rest.get(w[0] as usize),
                    i.mesh.rest.get(w[1] as usize),
                ) else {
                    continue;
                };
                let chord = from.distance(*to);
                let (a, b) = (i.base + w[0], i.base + w[1]);
                // Rounded to what the solver computes in.
                #[allow(clippy::cast_possible_truncation)]
                out.links.push(Link {
                    a: a.min(b),
                    b: a.max(b),
                    rest0: chord as f32,
                    rest1: (chord / ratio) as f32,
                });
                out.source.push(CORD);
            }
        }
    }
}

/// Sews edge `edge` of a piece to the same edge across the centre, vertex
/// for vertex: on the copy if the piece has one (each half to its own),
/// else on the other half if it is on the fold. `false`, and one more in
/// [`Sewing::unpaired`], if the piece has neither.
fn across(out: &mut Sewing, all: &[Option<Instance<'_>>; 4], edge: u32, source: u32) -> bool {
    let mut any = false;
    if all[2].is_some() {
        for (i, j) in [(0, 2), (1, 3)] {
            if let (Some(i), Some(j)) = (all[i], all[j]) {
                out.pair(
                    (i.base, i.edge(edge)),
                    (j.base, j.edge(edge)),
                    false,
                    source,
                );
                any = true;
            }
        }
    } else if let (Some(i), Some(j)) = (all[0], all[1]) {
        out.pair(
            (i.base, i.edge(edge)),
            (j.base, j.edge(edge)),
            false,
            source,
        );
        any = true;
    }
    if !any {
        out.unpaired += 1;
    }
    any
}

/// The least mean cosine, between the direction from the border into the
/// cloth and gravity, of a loop the garment hangs from (D83):
/// [`LoopClass::High`]. Half way between a rim with the cloth under it (1)
/// and one with the cloth beside it (0).
pub const HIGH_COSINE: f64 = 0.5;

/// In the pose, a segment of the border shorter than this, or a triangle on
/// it lower than this, mm, has no direction: it is left out of the mean of
/// [`Loops::classify`].
pub const DIRECTION_FLOOR_MM: f64 = 1e-6;

/// In [`Loops::inside`]: no vertex (the entry is a jump).
pub const NO_VERTEX: u32 = u32::MAX;

/// What the tape of a loop of free border is (D83). See "Which loops have a
/// tape" in the [module docs](self).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LoopClass {
    /// Neither tape nor weight: a hem, an armhole, the bottom of a sleeve
    /// that is not gathered.
    #[default]
    Bare,
    /// The garment hangs from it (a waist, a neckline): a tape as long as
    /// the paper, with the weight of a finished edge.
    High,
    /// It is gathered: a tape as long as its cord, without weight.
    Cord,
}

impl LoopClass {
    /// Whether the loop has a tape: it is packed as a [`Band`].
    pub fn taped(self) -> bool {
        self != Self::Bare
    }
}

/// A free segment of the border of the garment.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct FreeEdge {
    /// Its two vertices, as the outline of its piece runs.
    a: u32,
    b: u32,
    /// Its length on the table, mm, and that over the ratio it is gathered
    /// by (the same if it is not).
    mm: f64,
    tape_mm: f64,
    /// The third vertex of its triangle, or [`NO_VERTEX`].
    inside: u32,
}

/// What [`Loops::walk`] found along a chain.
#[derive(Debug, Clone, Copy, Default)]
struct Walked {
    closed: bool,
    /// The sum of its segments on the table, mm, and of each over its ratio.
    paper_mm: f64,
    tape_mm: f64,
}

/// No segment, in [`Loops::at`]; no vertex, in [`Loops::partner`] and in
/// [`Loops::first_end`].
const NONE: u32 = u32::MAX;

/// In [`Loops::first_end`]: more than two ends of chains at this point.
const CROWDED: u32 = u32::MAX - 1;

/// The closed loops of free border of a sewn garment, and which of them
/// have a tape (M4-T06b, D83). See "Loops of free border" in the
/// [module docs](self). Reused from one call of [`loops`] to the next.
///
/// The loops are in the order of their first segment: pieces, then the
/// piece, its mirrored half, its copy and the mirrored half of its copy,
/// then stretches, then vertices. Each starts at the first vertex of that
/// segment and runs the way the outline does there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loops {
    /// One per loop, bare ones too: `vertices[first..first + count]` is the
    /// loop, `rest0` its length on the paper, mm, and `rest1` the length of
    /// its tape when the ramp of the seams is 1: the paper again, or the
    /// cord (each gathered segment over its ratio). The loops follow each
    /// other in `vertices` without gaps.
    pub bands: Vec<Band>,
    /// The loops one after the other: vertices of the garment, with
    /// [`BAND_JUMP`] set on the one from which the step to the next is a
    /// seam. The last of a loop steps to its first. What
    /// [`Cloth::band_vertices`](crate::cpu::Cloth::band_vertices) takes.
    pub vertices: Vec<u32>,
    /// Per entry of `vertices`: the length on the paper of the segment from
    /// it to the next of its loop, mm; 0 on a jump.
    pub edge_mm: Vec<f64>,
    /// Per entry of `vertices`: the third vertex of the triangle on the
    /// segment from it to the next (the cloth side of the border);
    /// [`NO_VERTEX`] on a jump.
    pub inside: Vec<u32>,
    /// Per loop: what its tape is. [`loops`] says [`LoopClass::Cord`] or
    /// [`LoopClass::Bare`]; [`Loops::classify`] makes the bare ones that
    /// are high [`LoopClass::High`].
    pub class: Vec<LoopClass>,
    /// Per loop: the mean cosine [`Loops::classify`] measured (D83); 0
    /// before it is called.
    pub cosine: Vec<f64>,
    /// Chains of free border that are not a loop, and the segments on them.
    pub open_chains: u32,
    pub open_edges: u32,
    /// Work: the free segments, in the order of the module docs.
    edges: Vec<FreeEdge>,
    /// Work: per vertex, its free segments (at most two are kept).
    at: Vec<[u32; 2]>,
    /// Work: per vertex, how many free segments it has; 3 for more.
    degree: Vec<u8>,
    /// Work: per vertex, another vertex of the point it is sewn into; the
    /// root of the point says itself (a union-find over the pairs).
    root: Vec<u32>,
    /// Work: per root, the first end of a chain found there, or [`CROWDED`].
    first_end: Vec<u32>,
    /// Work: per end of a chain, the end the walk jumps to.
    partner: Vec<u32>,
    /// Work: per free segment, whether a walk has passed it.
    used: Vec<bool>,
}

impl Loops {
    /// No loop.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties everything, keeping the buffers.
    pub fn clear(&mut self) {
        self.bands.clear();
        self.vertices.clear();
        self.edge_mm.clear();
        self.inside.clear();
        self.class.clear();
        self.cosine.clear();
        self.open_chains = 0;
        self.open_edges = 0;
        self.edges.clear();
        self.at.clear();
        self.degree.clear();
        self.root.clear();
        self.first_end.clear();
        self.partner.clear();
        self.used.clear();
    }

    /// The vertices of loop `k`, with their marks; empty if there is none.
    pub fn ring(&self, k: usize) -> &[u32] {
        self.span(k)
            .and_then(|span| self.vertices.get(span))
            .unwrap_or(&[])
    }

    /// The seams loop `k` crosses.
    pub fn jumps(&self, k: usize) -> usize {
        self.ring(k).iter().filter(|v| **v & BAND_JUMP != 0).count()
    }

    /// Free segments of the garment that are on a loop.
    pub fn closed_edges(&self) -> usize {
        self.vertices
            .iter()
            .filter(|v| **v & BAND_JUMP == 0)
            .count()
    }

    /// How many loops have a tape.
    pub fn taped(&self) -> usize {
        self.class.iter().filter(|c| c.taped()).count()
    }

    fn span(&self, k: usize) -> Option<std::ops::Range<usize>> {
        let band = self.bands.get(k)?;
        let first = band.first as usize;
        Some(first..first.checked_add(band.count as usize)?)
    }

    /// Reads the classes from the pose (D83): `positions` are the vertices
    /// of the garment where it starts (xyz mm, Y up: gravity is −Y), as
    /// `place::Placed::positions` gives them, piece after piece and copy
    /// after piece.
    ///
    /// For every segment `a → b` of a loop, with `c` the third vertex of its
    /// triangle, the direction from the border into the cloth is the part of
    /// `c − a` square to `b − a`, normalised: it lies in the plane of the
    /// triangle, so on a waist it runs down the skirt whatever the slope of
    /// the hips. Its cosine with gravity is minus its `y`. The cosine of the
    /// loop ([`Loops::cosine`]) is the mean over its segments weighted by
    /// their lengths on the paper; a segment whose vertices are past the end
    /// of `positions`, or that has no direction there
    /// ([`DIRECTION_FLOOR_MM`]), is left out of the mean. A loop with none
    /// left has cosine 0.
    ///
    /// A loop that is not gathered is [`LoopClass::High`] if its cosine is
    /// at least [`HIGH_COSINE`], else [`LoopClass::Bare`]; a gathered one
    /// stays [`LoopClass::Cord`] (its cosine is still written). Calling it
    /// again with another pose classifies again. Allocates nothing.
    pub fn classify(&mut self, positions: &[[f32; 3]]) {
        let at = |v: u32| {
            positions
                .get((v & !BAND_JUMP) as usize)
                .map(|p| glam::DVec3::new(f64::from(p[0]), f64::from(p[1]), f64::from(p[2])))
        };
        for k in 0..self.bands.len() {
            let Some(span) = self.span(k).filter(|s| s.end <= self.vertices.len()) else {
                continue;
            };
            let (mut sum, mut weight) = (0.0_f64, 0.0_f64);
            for i in span.clone() {
                let next = if i + 1 < span.end { i + 1 } else { span.start };
                let (Some(&mm), Some(&inside)) = (self.edge_mm.get(i), self.inside.get(i)) else {
                    continue;
                };
                if self.vertices[i] & BAND_JUMP != 0 || inside == NO_VERTEX {
                    continue;
                }
                let (Some(a), Some(b), Some(c)) =
                    (at(self.vertices[i]), at(self.vertices[next]), at(inside))
                else {
                    continue;
                };
                let along = b - a;
                let len2 = along.length_squared();
                if len2 < DIRECTION_FLOOR_MM * DIRECTION_FLOOR_MM {
                    continue;
                }
                // Gram–Schmidt: what is left of `c − a` once its part along
                // the segment is taken away is the height of the triangle.
                let into = (c - a) - along * ((c - a).dot(along) / len2);
                let height = into.length();
                if height < DIRECTION_FLOOR_MM {
                    continue;
                }
                sum += mm * (-into.y / height);
                weight += mm;
            }
            let cosine = if weight > 0.0 { sum / weight } else { 0.0 };
            if let Some(slot) = self.cosine.get_mut(k) {
                *slot = cosine;
            }
            if let Some(class) = self.class.get_mut(k)
                && *class != LoopClass::Cord
            {
                *class = if cosine >= HIGH_COSINE {
                    LoopClass::High
                } else {
                    LoopClass::Bare
                };
            }
        }
    }

    /// The root of the point vertex `v` is sewn into, halving the path.
    fn find(&mut self, mut v: u32) -> u32 {
        loop {
            let parent = self.root[v as usize];
            if parent == v {
                return v;
            }
            let grand = self.root[parent as usize];
            self.root[v as usize] = grand;
            v = grand;
        }
    }

    /// Whether a chain that arrives at `v` ends there for good: a point
    /// with no other end to jump to, or one where more than two free
    /// segments meet.
    fn is_terminal(&self, v: u32) -> bool {
        match self.degree[v as usize] {
            1 => self.partner[v as usize] == NONE,
            2 => false,
            _ => true,
        }
    }

    /// Where the walk goes after reaching `to` along a segment: the next
    /// segment and the vertex it is left from, and whether a seam was
    /// crossed to get there. `None` at the end of an open chain.
    fn onward(&self, segment: u32, to: u32) -> Option<(u32, u32, bool)> {
        match self.degree[to as usize] {
            2 => {
                let [first, second] = self.at[to as usize];
                Some((if first == segment { second } else { first }, to, false))
            }
            1 => {
                let other = self.partner[to as usize];
                (other != NONE).then(|| (self.at[other as usize][0], other, true))
            }
            _ => None,
        }
    }

    /// Walks the chain that leaves `from` along `segment`, writing its
    /// vertices after the loops there are; says whether it came back to its
    /// start (the entries written are then those of a loop) and how long it
    /// is, on the paper and as a tape.
    fn walk(&mut self, segment: u32, from: u32) -> Walked {
        let (first, start) = (segment, from);
        let (mut segment, mut from) = (segment, from);
        let mut walked = Walked::default();
        loop {
            self.used[segment as usize] = true;
            let edge = self.edges[segment as usize];
            self.vertices.push(from);
            self.edge_mm.push(edge.mm);
            self.inside.push(edge.inside);
            walked.paper_mm += edge.mm;
            walked.tape_mm += edge.tape_mm;
            let to = if edge.a == from { edge.b } else { edge.a };
            let Some((next, leaves, jumped)) = self.onward(segment, to) else {
                return walked;
            };
            if jumped {
                self.vertices.push(to | BAND_JUMP);
                self.edge_mm.push(0.0);
                self.inside.push(NO_VERTEX);
            }
            if next == first && leaves == start {
                walked.closed = true;
                return walked;
            }
            if self.used[next as usize] {
                // Cannot be, on a border that is a line: stop rather than
                // turn for ever.
                return walked;
            }
            (segment, from) = (next, leaves);
        }
    }

    /// Takes back what [`Loops::walk`] wrote from entry `first` on, and
    /// counts it as an open chain.
    fn leave_open(&mut self, first: usize) {
        let segments = self.vertices[first..]
            .iter()
            .filter(|v| **v & BAND_JUMP == 0)
            .count();
        self.open_chains += 1;
        self.open_edges += small(segments);
        self.vertices.truncate(first);
        self.edge_mm.truncate(first);
        self.inside.truncate(first);
    }
}

/// Writes into `out` the loops of free border of the garment `sewing`
/// describes: `pieces` and `meshes` are those [`sew`] was given, `sewing`
/// what it wrote. See "Loops of free border" in the [module docs](self).
///
/// The classes are [`LoopClass::Cord`] for the gathered loops and
/// [`LoopClass::Bare`] for the others: which of these are
/// [`LoopClass::High`] is read from the pose by [`Loops::classify`].
///
/// Never panics. The same input gives the same bytes, whatever `out` held
/// before. Does not allocate once `out` has grown to the size of the
/// garment.
pub fn loops<M: Borrow<SimMesh>>(
    pieces: &[SewPiece<'_>],
    meshes: &[M],
    sewing: &Sewing,
    out: &mut Loops,
) {
    out.clear();
    let vertices = sewing.vertices as usize;
    out.at.resize(vertices, [NONE; 2]);
    out.degree.resize(vertices, 0);

    // The free segments.
    for (p, piece) in pieces.iter().enumerate() {
        let all = instances(sewing, meshes, p);
        for e in 0..piece.outline.edges.len() {
            let free = piece.centre.get(e).copied().flatten().is_none() && !sewing.is_sewn(p, e);
            if !free {
                continue;
            }
            let ratio = piece
                .gather
                .get(e)
                .copied()
                .filter(|r| r.is_finite() && *r > 1.0)
                .unwrap_or(1.0);
            for i in all.into_iter().flatten() {
                for w in i.edge(small(e)).windows(2) {
                    let (Some(from), Some(to)) = (
                        i.mesh.rest.get(w[0] as usize),
                        i.mesh.rest.get(w[1] as usize),
                    ) else {
                        continue;
                    };
                    let (a, b) = (i.base.saturating_add(w[0]), i.base.saturating_add(w[1]));
                    if a as usize >= vertices || b as usize >= vertices || a == b {
                        continue;
                    }
                    let mm = from.distance(*to);
                    let index = small(out.edges.len());
                    out.edges.push(FreeEdge {
                        a,
                        b,
                        mm,
                        tape_mm: mm / ratio,
                        inside: NO_VERTEX,
                    });
                    for v in [a, b] {
                        let degree = &mut out.degree[v as usize];
                        if let Some(slot) = out.at[v as usize].get_mut(usize::from(*degree)) {
                            *slot = index;
                        }
                        *degree = (*degree + 1).min(3);
                    }
                }
            }
        }
    }
    out.used.resize(out.edges.len(), false);
    cloth_side(out, meshes, sewing);
    partners(out, sewing);

    // The chains that do not close: each from one of its ends.
    for s in 0..out.edges.len() {
        let edge = out.edges[s];
        for end in [edge.a, edge.b] {
            if !out.used[s] && out.is_terminal(end) {
                let first = out.vertices.len();
                out.walk(small(s), end);
                out.leave_open(first);
            }
        }
    }
    // What is left is loops.
    for s in 0..out.edges.len() {
        if out.used[s] {
            continue;
        }
        let first = out.vertices.len();
        let walked = out.walk(small(s), out.edges[s].a);
        let count = out.vertices.len() - first;
        // A loop the solver can take has three vertices (`Cloth::check`): a
        // segment sewn end to end with itself is not one.
        if !walked.closed || count < 3 {
            out.leave_open(first);
            continue;
        }
        // Rounded to what the solver computes in.
        #[allow(clippy::cast_possible_truncation)]
        out.bands.push(Band {
            first: small(first),
            count: small(count),
            rest0: walked.paper_mm as f32,
            rest1: walked.tape_mm as f32,
        });
        out.class.push(if walked.tape_mm < walked.paper_mm {
            LoopClass::Cord
        } else {
            LoopClass::Bare
        });
        out.cosine.push(0.0);
    }
}

/// For every free segment, the third vertex of the triangle it is a side
/// of: a segment of the border has one triangle.
fn cloth_side<M: Borrow<SimMesh>>(out: &mut Loops, meshes: &[M], sewing: &Sewing) {
    for (p, mesh) in meshes.iter().enumerate() {
        let mesh = mesh.borrow();
        let (Some(&first), Some(&copy)) = (sewing.piece_first.get(p), sewing.copy_first.get(p))
        else {
            continue;
        };
        // The copy has the triangles of the piece turned over: the same
        // sides, the same third vertex.
        for base in [first, copy] {
            if base == NO_COPY {
                continue;
            }
            for tri in &mesh.triangles {
                let [a, b, c] = tri.map(|v| base.saturating_add(v));
                for (from, to, third) in [(a, b, c), (b, c, a), (c, a, b)] {
                    let Some(&slots) = out.at.get(from as usize) else {
                        continue;
                    };
                    for slot in slots {
                        if let Some(edge) = out.edges.get_mut(slot as usize)
                            && ((edge.a == from && edge.b == to)
                                || (edge.a == to && edge.b == from))
                        {
                            edge.inside = third;
                        }
                    }
                }
            }
        }
    }
}

/// For every end of a chain, the end the walk jumps to: the other one of
/// the point it is sewn into, if there is exactly one.
fn partners(out: &mut Loops, sewing: &Sewing) {
    let vertices = out.at.len();
    out.root.extend((0..vertices).map(small));
    out.first_end.resize(vertices, NONE);
    out.partner.resize(vertices, NONE);
    for link in sewing.pair_links() {
        if (link.a as usize) < vertices && (link.b as usize) < vertices {
            let (a, b) = (out.find(link.a), out.find(link.b));
            // The lower vertex is the root: the same points whatever the
            // order of the pairs.
            out.root[a.max(b) as usize] = a.min(b);
        }
    }
    for v in 0..vertices {
        if out.degree[v] != 1 {
            continue;
        }
        let v = small(v);
        let root = out.find(v) as usize;
        match out.first_end[root] {
            NONE => out.first_end[root] = v,
            CROWDED => {}
            first => {
                let second = out.partner[first as usize];
                if second == NONE {
                    out.partner[first as usize] = v;
                    out.partner[v as usize] = first;
                } else {
                    // A third end at one point: no telling which chain goes
                    // on into which.
                    out.partner[first as usize] = NONE;
                    out.partner[second as usize] = NONE;
                    out.first_end[root] = CROWDED;
                }
            }
        }
    }
}

/// An index as `u32`: a garment has far fewer than four billion of anything.
fn small(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}
