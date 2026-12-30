//! Dart proposals cut from a flattened piece (D54).
//!
//! A proposal is tried for real: the piece is opened along a candidate
//! dart, flattened, and read (how much it still pulls, how wide the mouth
//! comes out: [`FlatPiece::darts`]). [`slit`] is the opening;
//! [`DartProposer`] chooses among the candidates.
//!
//! # The trial slit
//!
//! [`slit`] opens the mesh of a piece along a chain of its own edges, from
//! a vertex of the rim (the **mouth**) to a vertex inside (the **apex**),
//! and writes the opened piece into another [`PieceMesh`], which the
//! flattening takes as it takes any piece. No cut of the body is made and
//! nothing is searched on it: 0.15 ms for a piece of 4,000 triangles
//! (`pattern/dart_slit`), where cutting the body again is milliseconds.
//!
//! The result is **the piece the real cut would give** for a line drawn
//! along those edges from the mouth to the apex, not something like it
//! (`tests/darts_slit.rs` compares the two): the same triangles in the
//! same order with the same corners, the same vertices with the same
//! numbers, the same rim from the same place, the same stretches. So what
//! is measured on the trial is what the user gets by accepting. It follows
//! from how [`extract`](crate::piece::extract) is defined, which is
//! repeated here on the piece instead of on the cut mesh:
//!
//! - **Sectors.** Around a vertex the fan of faces is divided at the cut
//!   edges, and a sector is named by the half-edge that bounds it clockwise
//!   ([`piece`](crate::piece), "Sectors"). A vertex of the chain other than
//!   the apex has two: the one bounded by the half-edge that goes on along
//!   the chain towards the apex, on the left of the chain, and the one
//!   bounded by the half-edge that goes back towards the mouth (at the
//!   mouth: by the rim), on its right. The apex has one, all the way round.
//! - **Numbering.** Faces keep their order and their corners; vertices are
//!   numbered as the faces first use them. A vertex of the chain becomes
//!   two, each numbered when its sector is first met, so the vertices after
//!   it shift: [`SlitWorkspace::origin`] says which vertex of the piece
//!   each one was.
//! - **Rim.** The rim arrives at the mouth, goes down the left lip to the
//!   apex and comes back up the right one. The stretch the mouth is inside
//!   of is divided there in two; the lips are two stretches more, of kind
//!   [`RimKind::Dart`], the first along the curve and the second against
//!   it, as for a line drawn from the mouth to the apex. The rim starts, as
//!   every rim does, at the stretch whose first half-edge is the smallest.
//!
//! What the trial has not: an arc of a cut and a curve of the document for
//! its lips, which are given [`SLIT_CURVE`] and an arc number no other
//! stretch has; and the two halves of the divided stretch keep the arc of
//! the whole one. Nothing the flattening reads.
//!
//! # What cannot be slit
//!
//! - A chain that is not edges of the piece: a real dart is a geodesic and
//!   crosses the faces, the trial follows the edges nearest to it. The lips
//!   of the trial are longer than the line by the zigzag, a few percent.
//! - A chain that comes back to the rim, or touches it after the mouth: the
//!   piece would be divided, or left hanging by a vertex.
//! - A mouth on a lip of a dart, or at its apex: the two cuts would be one
//!   cut with a branch, and the lips of the first would no longer pair.
//!
//! A mouth where two stretches meet (a corner of the piece) is slit, with
//! no stretch divided. A piece with a line kept straight
//! ([`FlatShape`](crate::flatten::FlatShape)) is slit as any other, but the
//! indices of its stretches change: [`SlitWorkspace::arc_origin`] says
//! which stretch each one was.
//!
//! # The proposal (M3-T38)
//!
//! A piece that pulls ([`FlatPiece::tight`] beyond
//! [`TIGHT_NOTE`](crate::flatten::checks::TIGHT_NOTE)) is short of fabric
//! over a dome of the body: the pattern would have to be a cone there, and
//! a cone is a flat sheet with a wedge taken out, which is a dart. A
//! [`DartProposer`] looks for the dart that leaves the piece pulling
//! least. Never from fabric to spare ([`FlatPiece::loose`]): a dart takes
//! fabric out along its lips, it does not make any where the piece is
//! short.
//!
//! **Where it points.** At the middle of the fabric that pulls most: the
//! triangles the measure of the piece is the mean of (the worst
//! [`STRAIN_PATCH_MM2`], taken as [`FlatPiece::tight`] takes them), each
//! weighing as its area times how short it is; of those, the ones that
//! hang together with the most weight, if they are in several places; and
//! of their centre of weight, which is under the surface of a dome, the
//! nearest point of the piece. Not [`FlatPiece::tight_face`], which is the
//! triangle halfway down that list by area: a triangle *of* the patch
//! with its median strain, somewhere on a ring around its middle. On the
//! front of the reference bodice at size 44 it is 17 mm from the middle,
//! and a dart from the waist aimed at it left the front pulling by 13.4%
//! where one aimed at the middle left 9.8% (the dart drawn by hand at the
//! bust point: 10.2%).
//!
//! **Where it stops.** [`APEX_CLEARANCE_MM`] short of that middle, as a
//! tailor stops a dart short of the bust point: the tip of a dart is
//! pressed flat with the iron, and a dart sewn all the way makes a point.
//! The apex is a vertex of the piece: the one of the chain nearest to that
//! distance, and never nearer to the middle than [`APEX_NEAREST_MM`]. The
//! edges of a body are about 13 mm long, so the apex is 8 to 22 mm from
//! the middle, and what the dart leaves depends on it: 8.0% at 13 mm and
//! 9.8% at 18 on the same front.
//!
//! **Where it starts.** A vertex of the rim is the mouth of a candidate
//! unless:
//!
//! - its stretch is a lip of a dart, or is barred by the caller
//!   ([`DartInput::barred`]: the centres of the body, whatever they are,
//!   fold, seam or opening, and the legs of a dart drawn as a V), or is
//!   kept straight ([`DartInput::straight`]);
//! - it is nearer than [`MOUTH_CLEAR_MM`], along the rim, to an end of its
//!   stretch: a corner of the piece, or the mouth of another dart (the
//!   outline welds points two by two, and three in one place are not two);
//! - its apex would be nearer than [`APEX_APART_MM`] to the apex of a dart
//!   the piece has.
//!
//! Of those, the nearest to the middle first (by the shortest way along
//! the edges that touches the rim only where it ends: Dijkstra, with the
//! lengths of the edges on the body), each at least [`MOUTH_SPACING_MM`]
//! along the rim from the ones already taken on its stretch,
//! [`MAX_CANDIDATES`] at the most. How much a dart takes away depends
//! little on where along a stretch it starts (half a point along the
//! waist of that front): a few mouths per stretch are all it takes.
//!
//! **The chain.** The line that is drawn when a proposal is accepted is a
//! taut line between two points, a geodesic of the body; the trial is a
//! chain of edges. The shortest chain is one of many that are nearly as
//! short and strays from that line by up to 34 mm, and then the trial is
//! off by 0.8 points. So the chain of a candidate is the way from the
//! middle to its mouth that is short *and* stays by the straight line
//! between the two on the pattern, which is about where the geodesic runs
//! ([`CHAIN_STRAY_MM`]): 6 to 11 mm from the line that is drawn, a mouth
//! within 0.2 mm and a piece that pulls within 0.1 points of the trial.
//! The chain zigzags, and is a tenth to a fifth longer than the line.
//!
//! **How it is judged.** In two passes, because the preview of a
//! flattening and the pattern it settles to do not open a dart alike
//! (mouths of 24.0 against 17.2 mm, M3-T13b; on the candidates here the
//! preview is off by one or two points of [`FlatPiece::tight`], either
//! way):
//!
//! 1. every candidate is slit and flattened up to its preview, from the
//!    conformal map (from the flattening of the whole piece the rigid steps
//!    do not open the slit: 20% where the pattern has 9 to 14);
//! 2. the best of them, and the best on another stretch of the rim, are
//!    flattened again all the way to where they settle
//!    ([`CONFIRMED`]; if one turns out not to be a pattern, the next takes
//!    its place, up to [`CONFIRM_TRIES`]), and their outline is drawn.
//!
//! A candidate is out if it cannot be slit or flattened, if its flattening
//! is turned over, overlaps or has a rim that is off, or if its outline
//! crosses itself. What is proposed is the confirmed candidate that leaves
//! the piece pulling least, the shorter of two that are within
//! [`TIE_TIGHT`] of each other; and only if it takes away at least
//! [`MIN_RELIEF`] of what the piece pulled and its mouth is at least
//! [`MIN_MOUTH_MM`] wide. Otherwise nothing is proposed, and
//! [`DartRefusal`] says why.
//!
//! **What comes out.** [`DartProposal`]: mouth and apex as vertices of the
//! piece and as points of the body ([`PieceMesh::points`]), the stretch of
//! the rim and the line of the document the mouth is on, the chain of
//! vertices between them ([`DartProposer::path`]), and what was measured.
//! Accepted, it is two nodes at those two points and a taut line between
//! them, the mouth attached to the line of the rim: the points are on the
//! body, so the dart follows the sizes as one drawn by hand does. What is
//! shown before that should be the taut line between the two points too,
//! not the chain, which zigzags.
//!
//! **What it is worth** (`darts_golden.rs` of `mou-core`). On the front of
//! the reference bodice without its darts one dart is proposed, and takes
//! it from 18–21% to 8.0–10.4%: under the limit of the warning, and 1.0 to
//! 1.6 points above the same front with its two darts drawn by hand. A
//! second dart is not proposed: what is left is around the tip of the
//! first, nearer than [`APEX_APART_MM`]. The check of the plan (within 1.5
//! points of the darts drawn by hand at three sizes) is missed at size 54
//! by a tenth of a point.
//!
//! **Work in slices.** [`DartProposer::advance`] takes a number of units
//! of work as [`FlattenJob::advance`] counts them (a rigid step is one, a
//! unit of the settling [`SETTLE_UNIT_STEPS`]; slitting a candidate and
//! starting its flattening, [`START_STEPS`]). The result is the same
//! bytes however the units are split among the calls: every candidate is
//! flattened from its own conformal map, in an order that is fixed at the
//! start, by a job that gives the same bytes however it is advanced.
//!
//! **Memory.** Nothing here allocates once the proposer has seen a piece
//! as large: its buffers are reused, and the candidates are tried from the
//! longest chain down, so that the slit and the flattening grow once. What
//! is left is inside `faer`, which allocates to analyse the matrices of
//! every piece with new triangles (plan M2, deviation 8), and a slit piece
//! is one: 14 blocks per candidate, counted in
//! `tests/darts_proposal_no_alloc.rs`.
//!
//! [`FlatPiece::darts`]: crate::flatten::FlatPiece::darts
//! [`FlatPiece::tight`]: crate::flatten::FlatPiece::tight
//! [`FlatPiece::loose`]: crate::flatten::FlatPiece::loose
//! [`FlatPiece::tight_face`]: crate::flatten::FlatPiece::tight_face
//! [`STRAIN_PATCH_MM2`]: crate::flatten::checks::STRAIN_PATCH_MM2
//! [`FlattenJob::advance`]: crate::flatten::FlattenJob::advance
//! [`SETTLE_UNIT_STEPS`]: crate::flatten::SETTLE_UNIT_STEPS

use std::cmp::Ordering;
use std::collections::BinaryHeap;
use std::ops::Range;

use glam::{DVec2, DVec3};
use mou_mesh::PathPoint;
use mou_mesh::{FaceId, HalfEdgeId, Topology, TopologyError, TopologyScratch, VertexId};

use crate::flatten::checks::{STRAIN_PATCH_MM2, TIGHT_NOTE, tight};
use crate::flatten::{
    FlatPiece, FlatShape, FlattenError, FlattenIssue, FlattenJob, FlattenStage, SETTLE_UNIT_STEPS,
};
use crate::outline::{Contact, OutlineWorkspace, PatternPiece, outline};
use crate::piece::{NO_ARC, NO_CURVE, PieceMesh, RimArc, RimKind};

/// [`RimArc::curve`] of the two lips of a trial slit: no line of the
/// document has this key.
pub const SLIT_CURVE: u32 = u32::MAX - 1;

/// "No value" in the `u32` tables, and in [`SlitWorkspace::arc_origin`].
pub const NO_ORIGIN: u32 = u32::MAX;

const NONE: u32 = u32::MAX;

/// Why a piece was not slit. The output mesh is then left empty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SlitError {
    /// The chain has fewer than two vertices: no edge to open.
    #[error("a slit needs a mouth and an apex")]
    TooShort,
    /// Vertex `index` of the chain is not a vertex of the piece.
    #[error("vertex {index} of the slit is not a vertex of the piece")]
    NoVertex { index: u32 },
    /// Vertex `index` of the chain is already in it.
    #[error("vertex {index} of the slit is in it twice")]
    Repeated { index: u32 },
    /// The first vertex of the chain is not on the rim.
    #[error("the slit does not start on the rim")]
    MouthInside,
    /// The first vertex of the chain is on a lip of a dart of the piece, or
    /// at its apex.
    #[error("the slit starts on a lip of a dart")]
    MouthOnLip,
    /// Vertex `index` of the chain, after the first, is on the rim.
    #[error("vertex {index} of the slit is on the rim")]
    TouchesRim { index: u32 },
    /// No edge of the piece joins vertex `index` of the chain to the next.
    #[error("no edge joins vertex {index} of the slit to the next")]
    NotAnEdge { index: u32 },
    /// The tables of the piece do not agree with each other. No mesh that
    /// [`extract`](crate::piece::extract) or [`slit`] returns gets here.
    #[error("the piece is not consistent")]
    Mismatch,
    /// The opened triangles are not an oriented manifold. No mesh that
    /// [`extract`](crate::piece::extract) or [`slit`] returns gets here.
    #[error("the slit piece is not a manifold: {0}")]
    Topology(#[from] TopologyError),
}

/// Where the slit is in the opened piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slit {
    /// The two lips, as rim arcs of the opened piece: the one that runs
    /// from the mouth to the apex, with the piece on its left, then the one
    /// that comes back. They follow each other on the rim.
    pub lips: [u32; 2],
    /// The two vertices the mouth has become: where the first lip starts
    /// and where the second ends.
    pub mouth: [u32; 2],
    /// The apex: the vertex the two lips share.
    pub apex: u32,
}

/// A stretch of the rim of the opened piece, before the rim is turned to
/// where it starts.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    /// Its first edge, along `cycle`, and how many it has.
    start: u32,
    len: u32,
    /// The rim arc of the piece it is, or a part of; [`NONE`] for a lip
    /// (and for the rim of a piece that has no arcs).
    from: u32,
    /// A lip: the first or the second.
    lip: Option<bool>,
}

/// Buffers of [`slit`], reused from one slit to the next: once they have
/// grown to the size of the piece and of the longest chain, nothing here
/// allocates. Any state left inside is overwritten by the next call, but
/// for what the accessors give, which is of the last slit that succeeded.
#[derive(Debug, Default)]
pub struct SlitWorkspace {
    /// Per vertex of the piece: its place in the chain, or [`NONE`].
    at: Vec<u32>,
    /// Per vertex of the piece that stays one: its vertex in the opened
    /// piece, or [`NONE`] until a face uses it.
    fresh: Vec<u32>,
    /// Per vertex of the chain but the apex: its two vertices in the
    /// opened piece, on the left and on the right of the chain.
    sides: Vec<[u32; 2]>,
    /// The triangles of the opened piece.
    tris: Vec<[u32; 3]>,
    /// Per vertex of the opened piece: the vertex of the piece it was.
    origin: Vec<u32>,
    /// The rim of the opened piece, from where the rim of the piece starts.
    cycle: Vec<u32>,
    stretches: Vec<Stretch>,
    /// Per rim arc of the opened piece: the rim arc of the piece.
    arc_origin: Vec<u32>,
    topology: TopologyScratch,
}

/// Counts are far below 2³¹; one that is not saturates instead of wrapping
/// (and the topology then refuses the mesh).
#[inline]
fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Opens `mesh` along the chain of edges `path`, vertices of `mesh` from
/// the mouth on the rim to the apex inside, into `out`. See the
/// [module docs](self).
///
/// Purely combinatorial: no positions, no tolerances. Face `i` of `out` is
/// face `i` of `mesh`, corner for corner, so everything that is per face
/// carries over as it is; what is per vertex goes through
/// [`SlitWorkspace::origin`] ([`SlitWorkspace::carry`]), and what names a
/// rim arc through [`SlitWorkspace::arc_origin`]. `out` can be slit again.
///
/// Never panics. Does not allocate once `ws` and `out` have grown to the
/// size of the piece and of the longest chain: a slit of `n` edges has `n`
/// vertices more than the piece, so the first slit should be the longest,
/// or as long as any that will follow.
///
/// Cost: linear in the faces of the piece, plus one sort of its half-edges
/// for the topology.
///
/// # Errors
/// See [`SlitError`]; `out` is then empty.
pub fn slit(
    mesh: &PieceMesh,
    path: &[u32],
    ws: &mut SlitWorkspace,
    out: &mut PieceMesh,
) -> Result<Slit, SlitError> {
    let _span = tracing::trace_span!("dart_slit").entered();
    let result = ws.build(mesh, path, out);
    if result.is_err() {
        out.clear();
        ws.origin.clear();
        ws.arc_origin.clear();
    }
    result
}

/// On which side of the chain the corner that `h` leaves is: 0 on the left
/// (the sector is bounded clockwise by the half-edge to `next`, the vertex
/// after this one in the chain), 1 on the right (by the half-edge to
/// `prev`, the vertex before; by the rim at the mouth, which has none).
///
/// Turning clockwise around the vertex (seen from outside, where the faces
/// are counter-clockwise), the half-edge that leaves it in the next face is
/// the one after the twin of `h`: as `sector_start` of
/// [`piece`](crate::piece) turns.
fn side_of(topo: &Topology, h: HalfEdgeId, next: u32, prev: Option<u32>) -> Option<usize> {
    let mut h = h;
    for _ in 0..=topo.face_count() {
        let to = topo.dest(h).0;
        if to == next {
            return Some(0);
        }
        if prev == Some(to) {
            return Some(1);
        }
        match topo.twin(h) {
            Some(twin) => h = twin.next(),
            // The rim: only the mouth is on it.
            None => return prev.is_none().then_some(1),
        }
    }
    None
}

impl SlitWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }

    /// Per vertex of the piece the last slit made: the vertex it was in the
    /// piece that was slit. A vertex of the chain other than the apex is
    /// there twice. Empty after a slit that failed.
    pub fn origin(&self) -> &[u32] {
        &self.origin
    }

    /// Per rim arc of the piece the last slit made: the rim arc it was, or
    /// was a part of, in the piece that was slit; [`NO_ORIGIN`] for the two
    /// lips (and for the rim of a piece that had no arcs). Empty after a
    /// slit that failed.
    pub fn arc_origin(&self) -> &[u32] {
        &self.arc_origin
    }

    /// Writes into `to` (cleared first), per vertex of the piece the last
    /// slit made, the value `from` has for the vertex it was: positions,
    /// or a flattening to start from. A vertex `from` has nothing for gets
    /// the default. Does not allocate once `to` has the capacity.
    pub fn carry<T: Copy + Default>(&self, from: &[T], to: &mut Vec<T>) {
        to.clear();
        to.extend(
            self.origin
                .iter()
                .map(|&v| from.get(v as usize).copied().unwrap_or_default()),
        );
    }

    fn build(
        &mut self,
        mesh: &PieceMesh,
        path: &[u32],
        out: &mut PieceMesh,
    ) -> Result<Slit, SlitError> {
        out.reset();
        self.origin.clear();
        self.arc_origin.clear();
        let topo = &mesh.topo;
        let n = topo.vertex_count() as usize;
        let count = mesh.rim.len();
        check_piece(mesh)?;
        let mouth_at = self.check_path(mesh, path)?;
        let edges = path.len() - 1;

        // The vertices, numbered as the faces first use them: one per
        // sector.
        self.fresh.clear();
        self.fresh.resize(n, NONE);
        self.sides.clear();
        self.sides.resize(edges, [NONE; 2]);
        self.tris.clear();
        // What is per vertex is carried if the piece has it: a mesh made
        // by hand may have no points on a body.
        let (has_source, has_points) = (mesh.source.len() == n, mesh.points.len() == n);
        for (face, tri) in (0_u32..).zip(topo.triangles()) {
            let mut opened = [NONE; 3];
            for (corner, &v) in (0_u8..).zip(tri) {
                let k = self.at[v as usize] as usize;
                let slot = if k < edges {
                    let h = topo.halfedge(FaceId(face), corner);
                    let prev = k.checked_sub(1).map(|before| path[before]);
                    let side = side_of(topo, h, path[k + 1], prev).ok_or(SlitError::Mismatch)?;
                    &mut self.sides[k][side]
                } else {
                    // Not on the chain (`NONE` is no place in it), or the
                    // apex.
                    &mut self.fresh[v as usize]
                };
                if *slot == NONE {
                    *slot = to_u32(self.origin.len());
                    self.origin.push(v);
                    if has_source {
                        out.source.push(mesh.source[v as usize]);
                    }
                    if has_points {
                        out.points.push(mesh.points[v as usize]);
                    }
                }
                opened[usize::from(corner)] = *slot;
            }
            self.tris.push(opened);
        }
        out.parent.extend_from_slice(&mesh.parent);
        out.topo
            .rebuild(to_u32(self.origin.len()), &self.tris, &mut self.topology)?;
        // A disk opened from its rim to a point inside is a disk.
        if out.topo.boundary_loops() != 1 || out.topo.euler_characteristic() != 1 {
            return Err(SlitError::Mismatch);
        }

        // The rim, from where the rim of the piece starts: up to the mouth,
        // down the left lip, the apex, up the right lip, and on.
        let cycle = &mut self.cycle;
        cycle.clear();
        cycle.extend(mesh.rim[..mouth_at].iter().map(|&v| self.fresh[v as usize]));
        cycle.extend(self.sides.iter().map(|side| side[0]));
        cycle.push(self.fresh[path[edges] as usize]);
        cycle.extend(self.sides.iter().rev().map(|side| side[1]));
        cycle.extend(
            mesh.rim[mouth_at + 1..]
                .iter()
                .map(|&v| self.fresh[v as usize]),
        );
        if cycle.contains(&NONE) {
            return Err(SlitError::Mismatch);
        }
        self.lay_stretches(mesh, mouth_at, edges);
        self.write_rim(mesh, count + 2 * edges, out)
    }

    /// The chain is edges of the piece from its rim to its inside. Returns
    /// where the mouth is on the rim.
    fn check_path(&mut self, mesh: &PieceMesh, path: &[u32]) -> Result<usize, SlitError> {
        let topo = &mesh.topo;
        let n = topo.vertex_count() as usize;
        if path.len() < 2 {
            return Err(SlitError::TooShort);
        }
        self.at.clear();
        self.at.resize(n, NONE);
        for (index, &v) in (0_u32..).zip(path) {
            let place = self
                .at
                .get_mut(v as usize)
                .ok_or(SlitError::NoVertex { index })?;
            if *place != NONE {
                return Err(SlitError::Repeated { index });
            }
            *place = index;
            match (index, topo.is_boundary_vertex(VertexId(v))) {
                (0, false) => return Err(SlitError::MouthInside),
                (1.., true) => return Err(SlitError::TouchesRim { index }),
                _ => {}
            }
        }
        for (index, pair) in (0_u32..).zip(path.windows(2)) {
            let joined = topo
                .outgoing(VertexId(pair[0]))
                .any(|h| topo.dest(h).0 == pair[1]);
            if !joined {
                return Err(SlitError::NotAnEdge { index });
            }
        }
        let mouth_at = mesh
            .rim
            .iter()
            .position(|&v| v == path[0])
            .ok_or(SlitError::Mismatch)?;
        // The stretches the mouth is in, or between.
        let on_lip = mesh.rim_arcs.iter().any(|arc| {
            arc.kind == RimKind::Dart
                && (arc.rim.start as usize..=arc.rim.end as usize)
                    .any(|k| k % mesh.rim.len() == mouth_at)
        });
        if on_lip {
            return Err(SlitError::MouthOnLip);
        }
        Ok(mouth_at)
    }

    /// The stretches of the opened rim along `cycle`, in its order from
    /// one of them: those of the piece, the one the mouth is inside of in
    /// two halves, and the two lips where the mouth is.
    fn lay_stretches(&mut self, mesh: &PieceMesh, mouth_at: usize, edges: usize) {
        let (m, lip, count) = (to_u32(mouth_at), to_u32(edges), to_u32(mesh.rim.len()));
        let stretches = &mut self.stretches;
        stretches.clear();
        let lips = [
            Stretch {
                start: m,
                len: lip,
                from: NONE,
                lip: Some(false),
            },
            Stretch {
                start: m + lip,
                len: lip,
                from: NONE,
                lip: Some(true),
            },
        ];
        // A rim that is one stretch (a closed line, or all boundary of the
        // surface) starts wherever it does for want of a place where a
        // stretch ends. The mouth is such a place: the stretch now runs
        // from the mouth all the way round to the mouth.
        if mesh.rim_arcs.len() < 2 {
            stretches.extend(lips);
            stretches.push(Stretch {
                start: m + 2 * lip,
                len: count,
                from: if mesh.rim_arcs.is_empty() { NONE } else { 0 },
                lip: None,
            });
            return;
        }
        for (from, arc) in (0_u32..).zip(&mesh.rim_arcs) {
            let (start, end) = (arc.rim.start, arc.rim.end);
            let whole = |start: u32, len: u32| Stretch {
                start,
                len,
                from,
                lip: None,
            };
            if end <= m {
                stretches.push(whole(start, end - start));
            } else if start == m {
                stretches.extend(lips);
                stretches.push(whole(start + 2 * lip, end - start));
            } else if start > m {
                stretches.push(whole(start + 2 * lip, end - start));
            } else {
                stretches.push(whole(start, m - start));
                stretches.extend(lips);
                stretches.push(whole(m + 2 * lip, end - m));
            }
        }
    }

    /// The rim of the opened piece and its stretches, from the stretch
    /// whose first half-edge is the smallest; `total` edges in all.
    fn write_rim(
        &mut self,
        mesh: &PieceMesh,
        total: usize,
        out: &mut PieceMesh,
    ) -> Result<Slit, SlitError> {
        let (cycle, stretches) = (&self.cycle, &self.stretches);
        // The rim half-edge that leaves a vertex of the rim is the one the
        // topology keeps for it.
        let leaves = |s: &Stretch| {
            out.topo
                .vertex_halfedge(VertexId(cycle[s.start as usize % total]))
                .0
        };
        let first = (0..stretches.len())
            .min_by_key(|&i| leaves(&stretches[i]))
            .ok_or(SlitError::Mismatch)?;
        let base = stretches[first].start as usize;
        out.rim
            .extend((0..total).map(|k| cycle[(base + k) % total]));

        // An arc number for the lips that no stretch of the piece has.
        let mut lip_arc = NO_ARC - 1;
        while mesh.rim_arcs.iter().any(|arc| arc.arc == lip_arc) {
            lip_arc -= 1;
        }
        let mut lips = [NONE; 2];
        let mut from = 0;
        for i in 0..stretches.len() {
            let stretch = stretches[(first + i) % stretches.len()];
            let rim = from..from + stretch.len;
            from = rim.end;
            let sharers_from = to_u32(out.sharers.len());
            let index = to_u32(out.rim_arcs.len());
            let arc = if let Some(second) = stretch.lip {
                lips[usize::from(second)] = index;
                RimArc {
                    arc: lip_arc,
                    curve: SLIT_CURVE,
                    reversed: second,
                    rim,
                    kind: RimKind::Dart,
                    sharers: sharers_from..sharers_from,
                }
            } else if let Some(old) = mesh.rim_arcs.get(stretch.from as usize) {
                let sharers = old.sharers.start as usize..old.sharers.end as usize;
                out.sharers
                    .extend_from_slice(mesh.sharers.get(sharers).unwrap_or(&[]));
                RimArc {
                    arc: old.arc,
                    curve: old.curve,
                    reversed: old.reversed,
                    rim,
                    kind: old.kind,
                    sharers: sharers_from..to_u32(out.sharers.len()),
                }
            } else {
                RimArc {
                    arc: NO_ARC,
                    curve: NO_CURVE,
                    reversed: false,
                    rim,
                    kind: RimKind::Free,
                    sharers: sharers_from..sharers_from,
                }
            };
            out.rim_arcs.push(arc);
            self.arc_origin.push(stretch.from);
        }
        let end_of = |arc: u32| {
            let arc = &out.rim_arcs[arc as usize];
            [
                out.rim[arc.rim.start as usize % total],
                out.rim[arc.rim.end as usize % total],
            ]
        };
        let ([mouth_left, apex], [_, mouth_right]) = (end_of(lips[0]), end_of(lips[1]));
        Ok(Slit {
            lips,
            mouth: [mouth_left, mouth_right],
            apex,
        })
    }
}

/// The point of the triangle `a b c` nearest to `p`, as the weights of its
/// three corners: the region of the triangle `p` is in front of (a corner,
/// an edge, the inside) is found from the signs of six dot products, with
/// no square root and no division but the last (Ericson, "Real-Time
/// Collision Detection", 2005, 5.1.5). A triangle with no area gives its
/// middle.
fn nearest_on_triangle(p: DVec3, [a, b, c]: [DVec3; 3]) -> [f64; 3] {
    let (ab, ac) = (b - a, c - a);
    let (d1, d2) = (ab.dot(p - a), ac.dot(p - a));
    if d1 <= 0.0 && d2 <= 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let (d3, d4) = (ab.dot(p - b), ac.dot(p - b));
    if d3 >= 0.0 && d4 <= d3 {
        return [0.0, 1.0, 0.0];
    }
    let (d5, d6) = (ab.dot(p - c), ac.dot(p - c));
    if d6 >= 0.0 && d5 <= d6 {
        return [0.0, 0.0, 1.0];
    }
    // Twice the areas of the three triangles `p` makes with the edges,
    // projected: opposite `a`, `b`, `c`.
    let facing = [d3 * d6 - d5 * d4, d5 * d2 - d1 * d6, d1 * d4 - d3 * d2];
    let weights = if facing[2] <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let along = d1 / (d1 - d3);
        [1.0 - along, along, 0.0]
    } else if facing[1] <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let along = d2 / (d2 - d6);
        [1.0 - along, 0.0, along]
    } else if facing[0] <= 0.0 && d4 >= d3 && d5 >= d6 {
        let along = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        [0.0, 1.0 - along, along]
    } else {
        let sum: f64 = facing.iter().sum();
        facing.map(|part| part / sum)
    };
    if weights.iter().all(|weight| weight.is_finite()) {
        weights
    } else {
        [1.0 / 3.0; 3]
    }
}

/// The tables of `mesh` belong together: a rim of vertices of the mesh,
/// stretches that follow each other and cover it (or none at all), and
/// what is per vertex and per face either there for all or not at all.
fn check_piece(mesh: &PieceMesh) -> Result<(), SlitError> {
    let n = mesh.topo.vertex_count() as usize;
    let faces = mesh.topo.face_count() as usize;
    let count = mesh.rim.len();
    let per_vertex = |len: usize| len == n || len == 0;
    let mut at = 0;
    let tiled = mesh.rim_arcs.iter().all(|arc| {
        let follows = arc.rim.start == at && arc.rim.start < arc.rim.end;
        at = arc.rim.end;
        follows && arc.sharers.start <= arc.sharers.end
    });
    let covered = mesh.rim_arcs.is_empty() || at as usize == count;
    if count < 3
        || mesh.rim.iter().any(|&v| v as usize >= n)
        || !tiled
        || !covered
        || !per_vertex(mesh.source.len())
        || !per_vertex(mesh.points.len())
        || !(mesh.parent.len() == faces || mesh.parent.is_empty())
        || mesh.topo.boundary_loops() != 1
    {
        return Err(SlitError::Mismatch);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// The proposal
// ---------------------------------------------------------------------------

/// A proposed dart stops this far from the middle of the fabric that pulls
/// most, mm: the clearance a tailor leaves between the tip of a dart and
/// the bust point, and the one of the darts of the reference garments.
pub const APEX_CLEARANCE_MM: f64 = 15.0;

/// The apex is a vertex of the piece, so it is only about
/// [`APEX_CLEARANCE_MM`] from the middle: never nearer than this, mm. Half
/// of the clearance: under it the tip of the dart is on the dome itself.
pub const APEX_NEAREST_MM: f64 = 8.0;

/// No mouth is nearer than this, along the rim, to an end of its stretch,
/// mm: a corner of the piece, or the mouth of another dart. The outline
/// welds the points of a closed dart two by two.
pub const MOUTH_CLEAR_MM: f64 = 30.0;

/// No apex is nearer than this to the apex of a dart the piece has, mm:
/// the value of the plan (`docs/plans/M3-e.md`, section 3). It is what
/// keeps a second dart from being proposed towards a dome that has one:
/// what the first leaves is around its tip. The two darts of the front of
/// the reference bodice, drawn by hand, end 14 to 19 mm from each other
/// (`darts_golden.rs` of `mou-core`).
pub const APEX_APART_MM: f64 = 40.0;

/// Two mouths tried on one stretch of the rim are at least this far apart
/// along it, mm.
pub const MOUTH_SPACING_MM: f64 = 30.0;

/// The most candidates tried for one proposal: what bounds its time.
pub const MAX_CANDIDATES: usize = 24;

/// The most chains traced to find them: a mouth whose chain ends too near
/// another dart is passed over, and there may be many.
const MAX_TRACES: usize = 2 * MAX_CANDIDATES;

/// How many candidates are flattened all the way to where they settle: the
/// best of the previews, and the best on another stretch of the rim.
pub const CONFIRMED: u32 = 2;

/// The most candidates the second pass starts on: one that is not a pattern
/// once settled (turned over, overlapping, an outline that crosses) gives
/// its place to the next.
pub const CONFIRM_TRIES: u32 = 4;

/// A dart is proposed only if it takes away at least this fraction of how
/// much the piece pulls ([`FlatPiece::tight`]): a quarter.
pub const MIN_RELIEF: f32 = 0.25;

/// And only if its mouth is at least this wide on the table, mm: narrower,
/// it is a seam, not a dart.
pub const MIN_MOUTH_MM: f64 = 4.0;

/// Two confirmed candidates that leave the piece pulling within this of
/// each other (a fraction: half a point of percent) are as good as each
/// other, and the shorter is proposed. What the measure of a piece changes
/// by between two bodies that are nearly the same is 0.2 points (M2-F06b).
pub const TIE_TIGHT: f32 = 0.005;

/// How hard the chain of a candidate is held to the straight line, on the
/// pattern, from the middle of the fabric that pulls to its mouth: an edge
/// this far from the line, mm, counts as twice its length, one twice as far
/// as five times. See the [module docs](self), "The chain". Between 5 and
/// 12 mm the trials say the same to a tenth of a point; at 20 they are as
/// far off as with the plain shortest way.
pub const CHAIN_STRAY_MM: f64 = 8.0;

/// What slitting a candidate and starting its flattening counts as, in
/// units of [`DartProposer::advance`]: about what it costs, in rigid steps
/// of the same piece (the conformal map and the analysis of two matrices).
pub const START_STEPS: u32 = 24;

/// What a proposal is asked of. Everything is read by
/// [`DartProposer::start`] and copied: the proposer keeps no reference.
#[derive(Debug, Clone, Copy)]
pub struct DartInput<'a> {
    /// The piece.
    pub mesh: &'a PieceMesh,
    /// Where its vertices are, on the surface the garment is made on (with
    /// its ease): what the piece was flattened from.
    pub pos: &'a [DVec3],
    /// Its pattern: the flattening of `mesh` at `pos`, done.
    pub flat: &'a FlatPiece,
    /// The rim arcs the flattening keeps straight
    /// ([`FlatShape::straight`]): the fold. No dart starts there, and the
    /// trials keep them straight.
    pub straight: &'a [u32],
    /// The other rim arcs no dart may start from: those along a centre of
    /// the body that is sewn or left open, and the legs of a dart drawn as
    /// a V, which the mesh takes for seams.
    pub barred: &'a [u32],
    /// An edge of the piece is opened, or its hem is fanned: a dart would
    /// bar the slits of the opening. Nothing is proposed.
    pub opened: bool,
}

/// Why no dart is proposed.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum DartRefusal {
    /// Mesh, positions and flattening are not of one piece, or the
    /// flattening is not done, or a rim arc named is not there.
    #[error("piece, positions and flattening do not belong together")]
    Mismatch,
    /// An edge of the piece is opened ([`DartInput::opened`]): close it
    /// first.
    #[error("an edge of the piece is opened")]
    Opened,
    /// The piece does not pull: `tight` ([`FlatPiece::tight`]) is not
    /// beyond [`TIGHT_NOTE`]. Fabric to spare is not a reason for a dart.
    #[error("the piece does not pull")]
    NotTight { tight: f32 },
    /// No vertex of the rim can be the mouth of a dart towards where the
    /// piece pulls: its stretches are centres or lips, or too short to
    /// leave the corners clear, or cannot be reached.
    #[error("no edge of the piece a dart can start from")]
    NoMouth,
    /// Where the piece pulls a dart of the piece already ends: another
    /// would have its apex within [`APEX_APART_MM`] of that one. What is
    /// left there is what a dart leaves beyond its tip.
    #[error("a dart of the piece already ends where it pulls")]
    Darted,
    /// Darts were tried and none takes away enough: the best of them leaves
    /// the piece pulling by `tight`, with a mouth `mouth_mm` wide (the
    /// piece as it is and 0, if none could be flattened at all). A dart is
    /// not what the piece wants here: a line that cuts it in two is.
    #[error("no dart takes away enough")]
    NotEnough { tight: f32, mouth_mm: f64 },
}

/// Why a candidate is out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DartExclusion {
    /// It could not be slit.
    Slit(SlitError),
    /// It could not be flattened.
    Flatten(FlattenError),
    /// Its flattening has triangles turned over.
    Flipped,
    /// Its flattening covers a part of the table twice.
    Overlap,
    /// A stretch of its rim is not as long flat as on the body.
    RimOff,
    /// Its outline crosses itself.
    Crossing,
}

/// How far a candidate was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DartStage {
    /// Not tried yet.
    Waiting,
    /// Flattened up to its preview: `tight` and `mouth_mm` are about right.
    Preview,
    /// Flattened all the way: `tight` and `mouth_mm` are those of the
    /// pattern.
    Pattern,
}

/// A dart that was tried, or is to be.
#[derive(Debug, Clone, PartialEq)]
pub struct DartCandidate {
    /// The mouth and the apex: vertices of the piece.
    pub mouth: u32,
    pub apex: u32,
    /// The rim arc of the piece the mouth is on, inside it.
    pub arc: u32,
    /// Length of the chain of edges from the mouth to the apex, on the
    /// body, mm.
    pub length_mm: f64,
    /// How far it was taken, and what came out: how much the piece pulls
    /// with this dart ([`FlatPiece::tight`]) and how wide its mouth is, mm
    /// ([`DartWidth::mouth_mm`](crate::flatten::DartWidth::mouth_mm)).
    /// Zeros while it waits.
    pub stage: DartStage,
    pub tight: f32,
    pub mouth_mm: f64,
    /// Why it is out, if it is.
    pub excluded: Option<DartExclusion>,
    /// Its chain in the buffer of the proposer.
    path: Range<u32>,
}

/// The dart that is proposed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DartProposal {
    /// Which of [`DartProposer::candidates`] it is; its chain of vertices
    /// is [`DartProposer::path`] of it.
    pub candidate: u32,
    /// The mouth and the apex: vertices of the piece.
    pub mouth: u32,
    pub apex: u32,
    /// The same two as points of the body ([`PieceMesh::points`]), mouth
    /// then apex: where the two nodes of the accepted line go. `None` for a
    /// piece made by hand, which has no body.
    pub on_body: Option<[PathPoint; 2]>,
    /// The rim arc of the piece the mouth is on, and the line of the
    /// document that arc runs along ([`RimArc::curve`]): the line the mouth
    /// is to be attached to.
    pub arc: u32,
    pub curve: u32,
    /// How much the piece pulls as it is, and with the dart.
    pub tight_before: f32,
    pub tight: f32,
    /// How wide the mouth of the dart comes out, mm.
    pub mouth_mm: f64,
    /// Length of the dart along the edges of the piece, on the body, mm.
    pub length_mm: f64,
}

/// A vertex of the rim a dart could start from.
#[derive(Debug, Clone, Copy)]
struct Mouth {
    /// How far it is from the middle of the fabric that pulls, along the
    /// edges, mm.
    dist: f64,
    vertex: u32,
    arc: u32,
    /// Where it is along its arc, mm.
    along: f64,
}

/// A vertex in the queue of the shortest paths: the nearest first, equal
/// distances by index.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Near {
    dist: f64,
    vertex: u32,
}

impl Eq for Near {}

impl Ord for Near {
    fn cmp(&self, other: &Self) -> Ordering {
        // `BinaryHeap` gives the largest: the nearest.
        other
            .dist
            .total_cmp(&self.dist)
            .then(other.vertex.cmp(&self.vertex))
    }
}

impl PartialOrd for Near {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    /// Never started, or refused at the start.
    #[default]
    Idle,
    /// First pass: candidate `order[at]` is next, or is being flattened.
    Preview {
        at: u32,
        running: bool,
    },
    /// Second pass: candidate `ranked[at]` is next, or is being flattened;
    /// `valid` of those before it settled into a pattern.
    Confirm {
        at: u32,
        running: bool,
        valid: u32,
    },
    Done,
}

/// The search for a dart that makes a piece pull less. See the
/// [module docs](self), "The proposal".
///
/// ```text
/// start     the piece is copied, the candidates are chosen; or a refusal
/// advance   a few units of work: candidates slit and flattened
/// best      once done: the dart, or `refusal` says why there is none
/// ```
///
/// Reused from one piece to the next.
#[derive(Debug, Default)]
pub struct DartProposer {
    /// The piece, copied at the start, with its pattern.
    mesh: PieceMesh,
    pos: Vec<DVec3>,
    uv: Vec<DVec2>,
    straight: Vec<u32>,
    tight_before: f32,
    topology: TopologyScratch,

    /// The fabric that pulls most: `(how short, face)` from the worst down,
    /// and per face its weight in the patch (0 outside it) and the group of
    /// faces it hangs together with.
    worst: Vec<(f64, u32)>,
    weight: Vec<f64>,
    group: Vec<u32>,
    stack: Vec<u32>,
    /// Its middle, on the body and on the pattern, and the triangle it is
    /// in or next to.
    centre: DVec3,
    centre_uv: DVec2,
    centre_face: u32,
    /// Shortest paths from that middle along the edges: per vertex, how
    /// far, and the vertex before it on the way.
    dist: Vec<f64>,
    before: Vec<u32>,
    queue: BinaryHeap<Near>,
    /// The same held to a straight line, for the chain of one candidate:
    /// per vertex, what the way costs, how long it is, the vertex before.
    cost: Vec<f64>,
    run: Vec<f64>,
    back: Vec<u32>,
    /// Where the darts of the piece end.
    apexes: Vec<DVec3>,
    mouths: Vec<Mouth>,

    candidates: Vec<DartCandidate>,
    /// The chains of the candidates, mouth first, one after the other.
    paths: Vec<u32>,
    /// The candidates in the order they are tried (the longest chain
    /// first), and in the order they are confirmed.
    order: Vec<u32>,
    ranked: Vec<u32>,

    /// The trial at hand.
    slit: SlitWorkspace,
    opened: PieceMesh,
    opened_pos: Vec<DVec3>,
    opened_straight: Vec<u32>,
    lips: [u32; 2],
    job: FlattenJob,
    outline: OutlineWorkspace,
    drawn: PatternPiece,

    /// How far apart two apexes must be, if not [`APEX_APART_MM`]:
    /// [`DartProposer::set_apex_apart`].
    apex_apart: Option<f64>,
    phase: Phase,
    best: Option<DartProposal>,
    refusal: Option<DartRefusal>,
}

impl DartProposer {
    /// A proposer with nothing to do. Allocates nothing.
    pub fn new() -> Self {
        Self::default()
    }

    /// For the probe that says how far apart the apexes of two darts must
    /// be (M3-T38, `darts_golden.rs` of `mou-core`): from the next start on
    /// no apex is nearer than `mm` to the apex of a dart the piece has,
    /// instead of [`APEX_APART_MM`]. `None`: back to that. Nothing that
    /// proposes darts to the user calls this.
    pub fn set_apex_apart(&mut self, mm: Option<f64>) {
        self.apex_apart = mm;
    }

    /// Starts the search for a dart of the piece of `input`. What the
    /// proposer was doing is dropped.
    ///
    /// # Errors
    /// The reasons for which nothing is even tried: [`DartRefusal::Mismatch`],
    /// [`DartRefusal::Opened`], [`DartRefusal::NotTight`],
    /// [`DartRefusal::NoMouth`], [`DartRefusal::Darted`]. The proposer is
    /// then done, with that refusal. Never panics.
    pub fn start(&mut self, input: &DartInput<'_>) -> Result<(), DartRefusal> {
        let _span = tracing::trace_span!("propose_start").entered();
        self.phase = Phase::Idle;
        self.best = None;
        self.refusal = None;
        self.candidates.clear();
        self.paths.clear();
        self.order.clear();
        self.ranked.clear();
        let result = self.prepare(input);
        match result {
            Ok(()) => {
                self.phase = Phase::Preview {
                    at: 0,
                    running: false,
                };
            }
            Err(refusal) => self.refusal = Some(refusal),
        }
        result
    }

    /// Takes up to `max_steps` units of work (see the [module docs](self),
    /// "Work in slices") and returns whether the search is over: then
    /// [`DartProposer::best`] is the dart, or [`DartProposer::refusal`]
    /// says why there is none. A call that has work to do always does some:
    /// one whole unit at the least, whatever it counts as. `advance(0)`
    /// does nothing.
    ///
    /// The largest unit is the start of a candidate (the slit, the
    /// conformal map, the analysis of its matrices): 0.9 ms on the front of
    /// the reference bodice, and 2.6 ms for 64 units at a time
    /// (`pattern/dart_proposal`).
    pub fn advance(&mut self, max_steps: u32) -> bool {
        if max_steps == 0 || self.is_done() {
            return self.is_done();
        }
        let _span = tracing::trace_span!("propose").entered();
        let mut left = max_steps;
        while left > 0 && !self.is_done() {
            left = left.saturating_sub(self.unit(left));
        }
        self.is_done()
    }

    /// Whether there is nothing left to do: never started, refused, or
    /// arrived.
    pub fn is_done(&self) -> bool {
        matches!(self.phase, Phase::Idle | Phase::Done)
    }

    /// The dart that is proposed: `None` until the search is over, and if
    /// it ended in a refusal.
    pub fn best(&self) -> Option<&DartProposal> {
        self.best.as_ref()
    }

    /// Why no dart is proposed: `None` while the search runs, and if it
    /// ended in a proposal.
    pub fn refusal(&self) -> Option<DartRefusal> {
        self.refusal
    }

    /// The darts that are tried, the nearest mouth first, each as far as it
    /// was taken: what there is to show while the search runs, and the
    /// other edges a dart could start from once it is over.
    pub fn candidates(&self) -> &[DartCandidate] {
        &self.candidates
    }

    /// The chain of vertices of the piece of candidate `candidate`, from
    /// its mouth to its apex. Empty if there is no such candidate.
    pub fn path(&self, candidate: usize) -> &[u32] {
        self.candidates
            .get(candidate)
            .and_then(|c| self.paths.get(c.path.start as usize..c.path.end as usize))
            .unwrap_or(&[])
    }

    /// The checks of the start, the copy of the piece and the choice of the
    /// candidates.
    fn prepare(&mut self, input: &DartInput<'_>) -> Result<(), DartRefusal> {
        let DartInput {
            mesh,
            pos,
            flat,
            straight,
            barred,
            opened,
        } = *input;
        let n = mesh.topo.vertex_count() as usize;
        let faces = mesh.topo.face_count() as usize;
        let arcs = mesh.rim_arcs.len();
        let named = |list: &[u32]| list.iter().all(|&arc| (arc as usize) < arcs);
        if check_piece(mesh).is_err()
            || arcs == 0
            || pos.len() != n
            || flat.sigma.len() != faces
            || flat.uv.len() != n
            || !pos.iter().all(|p| p.is_finite())
            || !flat.uv.iter().all(|p| p.is_finite())
            || !named(straight)
            || !named(barred)
        {
            return Err(DartRefusal::Mismatch);
        }
        if opened {
            return Err(DartRefusal::Opened);
        }
        // Not a number is not beyond the note either.
        if f64::from(flat.tight).partial_cmp(&TIGHT_NOTE) != Some(Ordering::Greater) {
            return Err(DartRefusal::NotTight { tight: flat.tight });
        }
        self.copy(mesh, pos, straight)?;
        self.uv.clear();
        self.uv.extend_from_slice(&flat.uv);
        self.tight_before = flat.tight;
        if !self.aim(flat) {
            return Err(DartRefusal::NotTight { tight: flat.tight });
        }
        self.reach();
        self.find_apexes();
        self.find_mouths(barred);
        let darted = self.choose();
        match (self.candidates.is_empty(), darted) {
            (false, _) => Ok(()),
            (true, true) => Err(DartRefusal::Darted),
            (true, false) => Err(DartRefusal::NoMouth),
        }
    }

    /// The piece, copied: the proposer works on it for many frames.
    fn copy(
        &mut self,
        mesh: &PieceMesh,
        pos: &[DVec3],
        straight: &[u32],
    ) -> Result<(), DartRefusal> {
        let own = &mut self.mesh;
        own.reset();
        own.topo
            .rebuild(
                mesh.topo.vertex_count(),
                mesh.topo.triangles(),
                &mut self.topology,
            )
            .map_err(|_| DartRefusal::Mismatch)?;
        own.source.extend_from_slice(&mesh.source);
        own.points.extend_from_slice(&mesh.points);
        own.parent.extend_from_slice(&mesh.parent);
        own.rim.extend_from_slice(&mesh.rim);
        own.rim_arcs.extend(mesh.rim_arcs.iter().cloned());
        own.sharers.extend_from_slice(&mesh.sharers);
        self.pos.clear();
        self.pos.extend_from_slice(pos);
        self.straight.clear();
        self.straight.extend_from_slice(straight);
        Ok(())
    }

    /// Finds the middle of the fabric that pulls most. `false` if no
    /// triangle pulls.
    fn aim(&mut self, flat: &FlatPiece) -> bool {
        let topo = &self.mesh.topo;
        let (pos, uv) = (&self.pos, &self.uv);
        let corners = |face: u32| topo.triangles()[face as usize].map(|v| pos[v as usize]);
        let area = |face: u32| {
            let [a, b, c] = corners(face);
            0.5 * (b - a).cross(c - a).length()
        };
        let middle = |face: u32| {
            let [a, b, c] = corners(face);
            (a + b + c) / 3.0
        };

        // The patch, as `FlatPiece::tight` takes it: the triangles from the
        // one that is shortest down, until they add up to its area. A
        // sliver is `1, 1` in `sigma`: it is not short.
        self.worst.clear();
        for (face, sigma) in (0u32..).zip(&flat.sigma) {
            let short = tight(sigma.map(f64::from));
            if short > 0.0 && area(face) > 0.0 {
                self.worst.push((short, face));
            }
        }
        self.worst
            .sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        self.weight.clear();
        self.weight.resize(flat.sigma.len(), 0.0);
        let mut covered = 0.0;
        let mut taken = 0;
        for &(short, face) in &self.worst {
            let part = area(face).min(STRAIN_PATCH_MM2 - covered);
            covered += part;
            self.weight[face as usize] = short * part;
            taken += 1;
            if covered >= STRAIN_PATCH_MM2 {
                break;
            }
        }
        self.worst.truncate(taken);

        // Its triangles that hang together, edge to edge, with the most
        // weight: the first such group from the worst triangle down.
        self.group.clear();
        self.group.resize(flat.sigma.len(), NONE);
        let mut heaviest: Option<(f64, u32)> = None;
        for &(_, seed) in &self.worst {
            if self.group[seed as usize] != NONE {
                continue;
            }
            let mut total = 0.0;
            self.group[seed as usize] = seed;
            self.stack.clear();
            self.stack.push(seed);
            while let Some(face) = self.stack.pop() {
                total += self.weight[face as usize];
                for corner in 0..3 {
                    let Some(twin) = topo.twin(topo.halfedge(FaceId(face), corner)) else {
                        continue;
                    };
                    let next = topo.face_of(twin).0;
                    if self.weight[next as usize] > 0.0 && self.group[next as usize] == NONE {
                        self.group[next as usize] = seed;
                        self.stack.push(next);
                    }
                }
            }
            if heaviest.is_none_or(|(most, _)| total > most) {
                heaviest = Some((total, seed));
            }
        }
        let Some((total, group)) = heaviest.filter(|&(total, _)| total > 0.0) else {
            return false;
        };
        let of_group = |&&(_, face): &&(f64, u32)| self.group[face as usize] == group;
        let centre = self
            .worst
            .iter()
            .filter(of_group)
            .map(|&(_, face)| self.weight[face as usize] * middle(face))
            .sum::<DVec3>()
            / total;
        // That is a point inside the dome, under its surface. The triangle
        // of the group nearest to it is where the paths start, and the
        // point of that triangle nearest to it is the middle: a point of
        // the piece, on the body and on the pattern.
        let Some(&(_, start)) = self.worst.iter().filter(of_group).min_by(|a, b| {
            let far = |face: u32| middle(face).distance_squared(centre);
            far(a.1).total_cmp(&far(b.1)).then(a.1.cmp(&b.1))
        }) else {
            return false;
        };
        let weights = nearest_on_triangle(centre, corners(start));
        let on_face = topo.triangles()[start as usize];
        self.centre = (0..3).map(|k| weights[k] * pos[on_face[k] as usize]).sum();
        self.centre_uv = (0..3).map(|k| weights[k] * uv[on_face[k] as usize]).sum();
        self.centre_face = start;
        self.centre.is_finite() && self.centre_uv.is_finite()
    }

    /// The shortest ways from the middle of the fabric that pulls to every
    /// vertex, along the edges, with their lengths on the body (Dijkstra).
    /// A vertex of the rim is reached and goes nowhere: a chain touches the
    /// rim at its mouth and nowhere else.
    fn reach(&mut self) {
        let topo = &self.mesh.topo;
        let pos = &self.pos;
        let n = pos.len();
        self.dist.clear();
        self.dist.resize(n, f64::INFINITY);
        self.before.clear();
        self.before.resize(n, NONE);
        self.queue.clear();
        for vertex in topo.triangles()[self.centre_face as usize] {
            let dist = pos[vertex as usize].distance(self.centre);
            self.dist[vertex as usize] = dist;
            self.queue.push(Near { dist, vertex });
        }
        while let Some(Near { dist, vertex }) = self.queue.pop() {
            if dist > self.dist[vertex as usize] || topo.is_boundary_vertex(VertexId(vertex)) {
                continue;
            }
            for next in topo.neighbors(VertexId(vertex)) {
                let reach = dist + pos[vertex as usize].distance(pos[next.index()]);
                if reach < self.dist[next.index()] {
                    self.dist[next.index()] = reach;
                    self.before[next.index()] = vertex;
                    self.queue.push(Near {
                        dist: reach,
                        vertex: next.0,
                    });
                }
            }
        }
    }

    /// The chain of candidate mouth `mouth`, into `paths`: the way along
    /// the edges from the middle of the fabric that pulls to the mouth
    /// that is short and stays by the straight line between the two on the
    /// pattern, which is about where the taut line of the accepted dart
    /// runs (a geodesic of the body is a straight line of a pattern that
    /// neither pulls nor has to spare). Dijkstra again, each edge counting
    /// as its length on the body times `1 + (d / CHAIN_STRAY_MM)²`, `d`
    /// how far its middle is from that line.
    ///
    /// The chain is cut at its apex: the vertex nearest to
    /// [`APEX_CLEARANCE_MM`] from the middle, along the chain. Returns the
    /// apex and the length of the chain from the mouth to it, mm; `None`,
    /// with `paths` as it was, if the mouth cannot be reached or is nearer
    /// to the middle than an apex may be.
    fn trace(&mut self, mouth: u32) -> Option<(u32, f64)> {
        let topo = &self.mesh.topo;
        let (pos, uv) = (&self.pos, &self.uv);
        let (from, to) = (self.centre_uv, uv[mouth as usize]);
        let line = to - from;
        let stray = |p: DVec2| {
            let along = ((p - from).dot(line) / line.length_squared()).clamp(0.0, 1.0);
            let off = if along.is_finite() { along } else { 0.0 };
            p.distance(from + off * line) / CHAIN_STRAY_MM
        };
        let n = pos.len();
        self.cost.clear();
        self.cost.resize(n, f64::INFINITY);
        self.run.clear();
        self.run.resize(n, 0.0);
        self.back.clear();
        self.back.resize(n, NONE);
        self.queue.clear();
        for vertex in topo.triangles()[self.centre_face as usize] {
            let run = pos[vertex as usize].distance(self.centre);
            let off = stray(0.5 * (from + uv[vertex as usize]));
            let dist = run * (1.0 + off * off);
            self.cost[vertex as usize] = dist;
            self.run[vertex as usize] = run;
            self.queue.push(Near { dist, vertex });
        }
        while let Some(Near { dist, vertex }) = self.queue.pop() {
            if vertex == mouth {
                break;
            }
            if dist > self.cost[vertex as usize] || topo.is_boundary_vertex(VertexId(vertex)) {
                continue;
            }
            for next in topo.neighbors(VertexId(vertex)) {
                let edge = pos[vertex as usize].distance(pos[next.index()]);
                let off = stray(0.5 * (uv[vertex as usize] + uv[next.index()]));
                let reach = dist + edge * (1.0 + off * off);
                if reach < self.cost[next.index()] {
                    self.cost[next.index()] = reach;
                    self.run[next.index()] = self.run[vertex as usize] + edge;
                    self.back[next.index()] = vertex;
                    self.queue.push(Near {
                        dist: reach,
                        vertex: next.0,
                    });
                }
            }
        }

        // Back from the mouth: the apex is the vertex of the chain nearest
        // to the clearance, and never nearer to the middle than it may be.
        let mut best: Option<(f64, u32, u32)> = None;
        let mut at = mouth;
        for edges in 1..=to_u32(n) {
            at = self.back[at as usize];
            let Some(&run) = self.run.get(at as usize) else {
                break;
            };
            if run < APEX_NEAREST_MM {
                break;
            }
            let off = (run - APEX_CLEARANCE_MM).abs();
            if best.is_none_or(|(least, ..)| off < least) {
                best = Some((off, at, edges));
            }
            // From here on the chain only gets nearer to the middle.
            if run <= APEX_CLEARANCE_MM {
                break;
            }
        }
        let (_, apex, edges) = best?;
        let mut at = mouth;
        self.paths.push(at);
        for _ in 0..edges {
            at = self.back[at as usize];
            self.paths.push(at);
        }
        Some((apex, self.run[mouth as usize] - self.run[apex as usize]))
    }

    /// Where the darts the piece has end: the vertex their two lips share.
    fn find_apexes(&mut self) {
        self.apexes.clear();
        let mesh = &self.mesh;
        let count = mesh.rim.len();
        for (i, lip) in mesh.rim_arcs.iter().enumerate() {
            if lip.kind != RimKind::Dart || lip.reversed || !mesh.is_dart_lip(i) {
                continue;
            }
            let Some(other) = mesh.dart_mate(i).map(|mate| &mesh.rim_arcs[mate]) else {
                continue;
            };
            let (lip_end, other_end) =
                (lip.rim.end as usize % count, other.rim.end as usize % count);
            let apex = if lip_end == other.rim.start as usize % count {
                mesh.rim[lip_end]
            } else if other_end == lip.rim.start as usize % count {
                mesh.rim[other_end]
            } else {
                continue;
            };
            self.apexes.push(self.pos[apex as usize]);
        }
    }

    /// The vertices of the rim a dart may start from.
    fn find_mouths(&mut self, barred: &[u32]) {
        self.mouths.clear();
        let count = self.mesh.rim.len();
        for (i, arc) in (0u32..).zip(&self.mesh.rim_arcs) {
            if arc.kind == RimKind::Dart || barred.contains(&i) || self.straight.contains(&i) {
                continue;
            }
            let at = |k: u32| self.pos[self.mesh.rim[k as usize % count] as usize];
            let edge = |k: u32| at(k).distance(at(k + 1));
            let whole: f64 = arc.rim.clone().map(edge).sum();
            let mut along = 0.0;
            for k in arc.rim.start + 1..arc.rim.end {
                along += edge(k - 1);
                if along < MOUTH_CLEAR_MM || whole - along < MOUTH_CLEAR_MM {
                    continue;
                }
                let vertex = self.mesh.rim[k as usize % count];
                let dist = self.dist[vertex as usize];
                if dist.is_finite() {
                    self.mouths.push(Mouth {
                        dist,
                        vertex,
                        arc: i,
                        along,
                    });
                }
            }
        }
    }

    /// The candidates: the mouths from the nearest on, each clear of those
    /// already taken on its stretch, with its chain; and the order they
    /// are tried in. Returns whether a mouth was passed over because its
    /// dart would end too near one the piece has.
    fn choose(&mut self) -> bool {
        let apart = self.apex_apart.unwrap_or(APEX_APART_MM);
        // An apex is about the clearance from the middle, whichever way the
        // dart comes: if the middle is too near a dart the piece has, so
        // is every apex.
        let reach = APEX_CLEARANCE_MM + APEX_NEAREST_MM;
        let centre = self.centre;
        if self
            .apexes
            .iter()
            .any(|a| a.distance(centre) + reach < apart)
        {
            return true;
        }
        let mut darted = false;
        self.mouths
            .sort_unstable_by(|a, b| a.dist.total_cmp(&b.dist).then(a.vertex.cmp(&b.vertex)));
        let mut traced = 0;
        for at in 0..self.mouths.len() {
            if self.candidates.len() == MAX_CANDIDATES || traced == MAX_TRACES {
                break;
            }
            let mouth = self.mouths[at];
            let crowded = self.candidates.iter().any(|taken| {
                taken.arc == mouth.arc
                    && (self.along_of(taken) - mouth.along).abs() < MOUTH_SPACING_MM
            });
            if crowded {
                continue;
            }
            traced += 1;
            let from = self.paths.len();
            let Some((apex, length_mm)) = self.trace(mouth.vertex) else {
                continue;
            };
            let tip = self.pos[apex as usize];
            if self.apexes.iter().any(|a| a.distance(tip) < apart) {
                self.paths.truncate(from);
                darted = true;
                continue;
            }
            self.candidates.push(DartCandidate {
                mouth: mouth.vertex,
                apex,
                arc: mouth.arc,
                length_mm,
                stage: DartStage::Waiting,
                tight: 0.0,
                mouth_mm: 0.0,
                excluded: None,
                path: to_u32(from)..to_u32(self.paths.len()),
            });
        }
        // The longest chain first: the slit and the flattening grow once.
        self.order.extend(0..to_u32(self.candidates.len()));
        let candidates = &self.candidates;
        self.order.sort_unstable_by(|&a, &b| {
            let len = |c: u32| candidates[c as usize].path.len();
            len(b).cmp(&len(a)).then(a.cmp(&b))
        });
        darted
    }

    /// Where the mouth of `candidate` is along its stretch of the rim, mm.
    fn along_of(&self, candidate: &DartCandidate) -> f64 {
        self.mouths
            .iter()
            .find(|mouth| mouth.vertex == candidate.mouth)
            .map_or(f64::NAN, |mouth| mouth.along)
    }

    /// One unit of work. Returns what it counts as.
    fn unit(&mut self, left: u32) -> u32 {
        match self.phase {
            Phase::Idle | Phase::Done => 0,
            Phase::Preview { at, running: false } => {
                let Some(&candidate) = self.order.get(at as usize) else {
                    self.rank();
                    self.phase = Phase::Confirm {
                        at: 0,
                        running: false,
                        valid: 0,
                    };
                    return 0;
                };
                let running = self.begin(candidate);
                self.phase = Phase::Preview {
                    at: at + u32::from(!running),
                    running,
                };
                START_STEPS
            }
            Phase::Preview { at, running: true } => {
                let steps = self.job.stats().iterations;
                let there = self.job.preview(left);
                if there {
                    self.read(self.order[at as usize], DartStage::Preview);
                    self.phase = Phase::Preview {
                        at: at + 1,
                        running: false,
                    };
                }
                (self.job.stats().iterations - steps + u32::from(there)).max(1)
            }
            Phase::Confirm {
                at,
                running: false,
                valid,
            } => {
                let next = self.ranked.get(at as usize).copied();
                let (Some(candidate), true) = (next, valid < CONFIRMED && at < CONFIRM_TRIES)
                else {
                    self.conclude();
                    return 0;
                };
                let running = self.begin(candidate);
                self.phase = Phase::Confirm {
                    at: at + u32::from(!running),
                    running,
                    valid,
                };
                START_STEPS
            }
            Phase::Confirm {
                at,
                running: true,
                valid,
            } => {
                let stats = *self.job.stats();
                let done = self.job.advance(left);
                let mut valid = valid;
                if done {
                    let candidate = self.ranked[at as usize];
                    self.read(candidate, DartStage::Pattern);
                    self.draw(candidate);
                    valid += u32::from(self.candidates[candidate as usize].excluded.is_none());
                }
                self.phase = Phase::Confirm {
                    at: at + u32::from(done),
                    running: !done,
                    valid,
                };
                let now = self.job.stats();
                let settled = (now.settle_units - stats.settle_units) * SETTLE_UNIT_STEPS;
                (now.iterations - stats.iterations + settled + u32::from(done)).max(1)
            }
        }
    }

    /// Slits candidate `candidate` and starts its flattening, from the
    /// conformal map. Returns whether there is a flattening to advance; if
    /// not, the candidate is out.
    fn begin(&mut self, candidate: u32) -> bool {
        let range = self.candidates[candidate as usize].path.clone();
        let path = &self.paths[range.start as usize..range.end as usize];
        let found = match slit(&self.mesh, path, &mut self.slit, &mut self.opened) {
            Ok(found) => found,
            Err(error) => {
                self.candidates[candidate as usize].excluded = Some(DartExclusion::Slit(error));
                return false;
            }
        };
        self.lips = found.lips;
        self.slit.carry(&self.pos, &mut self.opened_pos);
        // The stretches kept straight, as the opened piece numbers them:
        // in the order of its rim, from the one the run starts with.
        self.opened_straight.clear();
        if !self.straight.is_empty() {
            let origin = self.slit.arc_origin();
            let count = origin.len();
            let on = |arc: usize| self.straight.contains(&origin[arc]);
            if let Some(first) = (0..count).find(|&arc| on(arc) && !on((arc + count - 1) % count)) {
                self.opened_straight.extend(
                    (0..count)
                        .map(|k| (first + k) % count)
                        .take_while(|&arc| on(arc))
                        .map(to_u32),
                );
            }
        }
        let shape = FlatShape {
            straight: &self.opened_straight,
        };
        match self
            .job
            .start_shaped(&self.opened, &self.opened_pos, None, shape)
        {
            Ok(()) => true,
            Err(error) => {
                self.candidates[candidate as usize].excluded = Some(DartExclusion::Flatten(error));
                false
            }
        }
    }

    /// Reads what the flattening of candidate `candidate` came to.
    fn read(&mut self, candidate: u32, stage: DartStage) {
        let flat = self.job.flat();
        let lip = self.lips[0];
        let mouth_mm = flat
            .darts
            .iter()
            .find(|dart| dart.arc == lip || dart.mate == lip)
            .map_or(0.0, |dart| dart.mouth_mm);
        let excluded = match flat.issue {
            Some(FlattenIssue::Flipped { .. }) => Some(DartExclusion::Flipped),
            Some(FlattenIssue::Overlap) => Some(DartExclusion::Overlap),
            Some(FlattenIssue::EdgeOff { .. }) => Some(DartExclusion::RimOff),
            // A flattening that did not get to its checks has no numbers.
            _ if self.job.stage() == FlattenStage::Stepping || flat.sigma.is_empty() => {
                Some(DartExclusion::Flatten(FlattenError::NotFinite))
            }
            _ => None,
        };
        let entry = &mut self.candidates[candidate as usize];
        entry.stage = stage;
        entry.tight = flat.tight;
        entry.mouth_mm = mouth_mm;
        entry.excluded = excluded;
    }

    /// Draws the outline of the pattern of candidate `candidate`, which the
    /// job has just settled: one that crosses itself is out.
    fn draw(&mut self, candidate: u32) {
        let entry = &mut self.candidates[candidate as usize];
        if entry.excluded.is_some() {
            return;
        }
        outline(
            &self.opened,
            self.job.flat(),
            &mut self.outline,
            &mut self.drawn,
        );
        if self.drawn.is_empty() || self.drawn.contact == Contact::Crossing {
            entry.excluded = Some(DartExclusion::Crossing);
        }
    }

    /// The order of the second pass: the previews from the one that pulls
    /// least (of two alike, the shorter), with the best on another stretch
    /// of the rim moved up to second.
    fn rank(&mut self) {
        let candidates = &self.candidates;
        self.ranked.clear();
        self.ranked.extend(
            (0u32..)
                .zip(candidates)
                .filter(|(_, c)| c.stage == DartStage::Preview && c.excluded.is_none())
                .map(|(i, _)| i),
        );
        self.ranked.sort_unstable_by(|&a, &b| {
            let (a, b) = (&candidates[a as usize], &candidates[b as usize]);
            a.tight
                .total_cmp(&b.tight)
                .then(a.length_mm.total_cmp(&b.length_mm))
                .then(a.mouth.cmp(&b.mouth))
        });
        let Some(&first) = self.ranked.first() else {
            return;
        };
        let arc = candidates[first as usize].arc;
        if let Some(other) = self
            .ranked
            .iter()
            .position(|&c| candidates[c as usize].arc != arc)
        {
            self.ranked[1..=other].rotate_right(1);
        }
    }

    /// The end: the proposal, or the refusal.
    fn conclude(&mut self) {
        self.phase = Phase::Done;
        let before = self.tight_before;
        let settled = || {
            (0u32..)
                .zip(&self.candidates)
                .filter(|(_, c)| c.stage == DartStage::Pattern && c.excluded.is_none())
        };
        let enough = |c: &DartCandidate| {
            c.tight <= (1.0 - MIN_RELIEF) * before && c.mouth_mm >= MIN_MOUTH_MM
        };
        let least = settled()
            .filter(|(_, c)| enough(c))
            .map(|(_, c)| c.tight)
            .min_by(f32::total_cmp);
        let chosen = least.and_then(|least| {
            settled()
                .filter(|(_, c)| enough(c) && c.tight <= least + TIE_TIGHT)
                .min_by(|(_, a), (_, b)| {
                    a.length_mm
                        .total_cmp(&b.length_mm)
                        .then(a.tight.total_cmp(&b.tight))
                        .then(a.mouth.cmp(&b.mouth))
                })
        });
        if let Some((index, c)) = chosen {
            let point = |v: u32| self.mesh.points.get(v as usize).copied();
            let rim_arc = &self.mesh.rim_arcs[c.arc as usize];
            self.best = Some(DartProposal {
                candidate: index,
                mouth: c.mouth,
                apex: c.apex,
                on_body: point(c.mouth).zip(point(c.apex)).map(|(m, a)| [m, a]),
                arc: c.arc,
                curve: rim_arc.curve,
                tight_before: before,
                tight: c.tight,
                mouth_mm: c.mouth_mm,
                length_mm: c.length_mm,
            });
            return;
        }
        // The best that was found, for who says why: of the patterns, or
        // failing those of the previews.
        let tried = |stage: DartStage| {
            self.candidates
                .iter()
                .filter(move |c| c.stage == stage && c.excluded.is_none())
                .min_by(|a, b| a.tight.total_cmp(&b.tight))
        };
        let found = tried(DartStage::Pattern).or_else(|| tried(DartStage::Preview));
        self.refusal = Some(DartRefusal::NotEnough {
            tight: found.map_or(before, |c| c.tight),
            mouth_mm: found.map_or(0.0, |c| c.mouth_mm),
        });
    }
}
