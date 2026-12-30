//! Simulation mesh of a piece, from the sewing contour after hem and opening: D62 (M4-T01).
//!
//! [`mesh_piece`] turns the final outline of a piece (the sewing line of
//! `PatternScene::opened`, without margins) into the triangles the cloth is
//! simulated on: a lattice aligned with the grain inside, the outline
//! resampled at the number of vertices asked of each stretch on the border,
//! and a constrained Delaunay triangulation between the two.
//!
//! # Frames and winding
//!
//! - [`SimMesh::rest`] is in the frame of the outline ([`PatternPiece`]): mm
//!   on the table, x to the right, **y down**, right side of the fabric up.
//! - [`SimMesh::fabric`] is the same point in the frame of the cloth,
//!   `(weft, warp)` in mm: with the grain `g` (a unit vector on the table,
//!   towards the top of the body, `(0, −1)` for an outline of the scene)
//!   and `w = (−g.y, g.x)`, the point `p` is `(p·w, p·g)`. For the upright
//!   grain that is `(x, −y)`: the table with y up.
//! - Every triangle is **counter-clockwise as seen on the table from the
//!   right side of the fabric**, as the outline is: its signed area is
//!   negative in `rest` (y is down) and positive in `fabric`. That holds
//!   for the mirrored half of a piece on the fold and for a mirrored copy
//!   ([`SimMesh::write_mirrored`]) too.
//!
//! Everything is `f64`. Whoever packs the mesh for the GPU (T06) rounds to
//! `f32`: a piece is at most a few metres across, so a coordinate keeps
//! better than a micron.
//!
//! # Method
//!
//! 1. **Border.** Stretch `e` of the outline is divided into `counts[e]`
//!    segments of equal length *along its polyline* (not the chord): vertex
//!    `k` of the stretch is at the fraction `k / counts[e]` of its length.
//!    The ends of the stretches are always vertices. The points of the
//!    outline between them are not: a segment of the outline may be 0.05 mm
//!    long (`docs/plans/M4-note.md`), and nothing here depends on how the
//!    polyline is divided.
//!
//!    The two lips of a dart (two stretches of kind [`RimKind::Dart`] on
//!    the same arc of the cut, with nothing but lips between them along
//!    the outline) are the same line of the body, point for point, and the
//!    outline welds them where the flattening left the dart closed
//!    ([`PatternPiece::welds`]): there the two lips are the same points to
//!    the bit. They are sampled **together**: the second lip gets
//!    the points of the first carried over point for point (same segment,
//!    same share of it), so that vertex `k` of one lip and vertex `n − k`
//!    of the other are the same point of the body, and the same position to
//!    the bit wherever the lips are welded. Sampled each by its own length,
//!    the chords of two lips that run along each other would cross by the
//!    micron the lengths differ by. The fraction of a vertex of the second
//!    lip is therefore nominal: off by the difference between the two
//!    lengths at most.
//! 2. **Lattice.** Nodes at the multiples of the step along weft and warp,
//!    counted from the centre of the box of the border in the frame of the
//!    cloth. A node is kept if it is inside the border and no closer than
//!    [`CLEARANCE`] steps to it.
//! 3. **Triangulation.** Constrained Delaunay triangulation of border and
//!    nodes, the segments of the border as constraints (incremental
//!    insertion with Lawson flips; constraints by the edge flips of Sloan,
//!    "A fast algorithm for generating constrained Delaunay triangulations",
//!    1993). Orientation and in-circle tests are the exact ones of Shewchuk
//!    (`robust`). The triangles kept are those reached from the inner side
//!    of a border segment without crossing a constraint: no parity, so two
//!    lips that lie on each other (a dart closed along a stretch) bound the
//!    piece from both sides and the closed eye of the dart is simply never
//!    reached.
//! 4. **Refinement.** A triangle of the band between border and lattice
//!    with an angle under [`REFINE_MIN_ANGLE_DEG`] gets its circumcentre as
//!    a new inner vertex, if that is inside the piece and clear of the
//!    border (Chew, "Guaranteed-quality triangular meshes", 1989: the
//!    border is never split, so the counts hold). It is what grades the
//!    mesh towards a border sampled finer than the step: a short stretch
//!    between two corners, the short side of a gathered seam.
//! 5. **Lattice cells.** A cell of the lattice whose four nodes are kept
//!    and that the triangulation covers with two triangles is given the
//!    diagonal of [`Diagonals`] instead of the arbitrary one of four points
//!    on a circle.
//! 6. **Fold.** A piece with edges on the fold ([`CentreKind::Fold`]) is
//!    meshed as traced, half of it, and mirrored about its [`FoldLine`]:
//!    the vertices on the fold are shared, the others get a mirror image,
//!    the triangles of the other half are those of the first with their
//!    winding inverted.
//!
//! # Where the border touches itself
//!
//! Two vertices of the border with the same position (the mouth of a dart
//! closed there, the points of a dart closed along a stretch) stay **two
//! vertices**: the piece is cut there, and the seam of the dart sews them
//! (D63). Each gets the triangles of its own corner of the piece.
//!
//! Anything else is refused ([`MeshError::Crossing`]): a border that
//! crosses itself once resampled, a vertex of the border inside another
//! segment of it, two segments on each other the same way round, a piece
//! that covers a part of the table twice, a piece pinched to a point (the
//! border touches itself there with the piece going on on both sides: the
//! two vertices would each be half in one part and half in the other).
//! "Inside" is within [`FLAT_MM`]: a border that passes a micron from one
//! of its own vertices would leave a triangle with no area worth the name.
//!
//! # Where the border is uneven
//!
//! A segment of the resampled border shorter than [`MIN_SEGMENT_RATIO`] of
//! the one next to it is refused ([`MeshError::Uneven`]): the border is
//! never split, so the triangles there would be poor, and silently. The
//! reference garments are at 0.68 at least (their shortest stretch is
//! 45 mm, counted by the step). What the product would see refused: a
//! stretch of half a millimetre left by a cut that ends next to a corner,
//! or a side gathered so much that its segments are over ten times those
//! of the stretch beside it. Above the
//! ratio, a stretch much shorter than its neighbours still costs a few
//! angles under 20 degrees (12 degrees on a stretch of 1.4 mm between
//! sides counted at 10 mm), within the 1% of the plan.
//!
//! # Guarantees
//!
//! Checked by the tests of `tests/mesh.rs`:
//!
//! - the triangles cover the polygon of the resampled border exactly, once:
//!   no triangle is flipped or flat, and their areas add up to its area;
//! - stretch `e` has exactly `counts[e] + 1` vertices, in order, on its
//!   polyline, and no other vertex is on the border;
//! - the same input gives the same bytes, whatever the workspace and the
//!   mesh held before; nothing is hashed, nothing depends on a thread;
//! - nothing is allocated once the workspace and the mesh have grown to
//!   the size of the piece.
//!
//! The area of the mesh is that of the *resampled* border: it differs from
//! the area of the outline by the slivers between its chords and the line
//! (a chord of 10 mm on a line of radius 100 mm leaves a sagitta of
//! 0.125 mm).

use std::collections::VecDeque;

use glam::DVec2;
use mou_pattern::outline::{CentreKind, FoldError, FoldLine, PatternPiece, fold_line};
use mou_pattern::piece::RimKind;
use robust::Coord;

/// Side of the lattice, mm (D62, changed by D77).
pub const STEP_MM: f64 = 15.0;

/// A node of the lattice is kept only if it is at least this many steps from
/// the border. Above one half: a vertex of the border can then never sit
/// between two neighbouring nodes, on the line that joins them, and make a
/// flat triangle with them.
pub const CLEARANCE: f64 = 0.6;

/// A triangle of the piece lower than this, mm (twice its area over its
/// longest side), is flat: the border comes this close to itself, and the
/// piece is refused ([`MeshError::Crossing`]). Exactly, such a triangle may
/// well be counter-clockwise (a spike of the border a few femtometres
/// wide), but its area is lost in the rounding of whoever computes with it,
/// in `f64` and the more so in the `f32` of the GPU (at 2 m from the origin
/// an `f32` is good to 0.12 µm). The lowest triangle of the reference
/// garments is 5.4 mm high, that of the tests of `tests/mesh.rs` 0.04 mm.
pub const FLAT_MM: f64 = 1e-3;

/// A segment of the border shorter than this share of the one next to it
/// is refused ([`MeshError::Uneven`]). The refinement never splits the
/// border, so the triangles on a segment between two much longer ones
/// cannot be good (`docs/plans/M4-note.md`, "Mesher: due casi di
/// proptest"): measured on 20,000 smooth outlines, the share of the angles
/// under 20 degrees stays under 0.65% where every ratio is at least 0.1,
/// and goes over the 1% of the plan below 0.08. The reference garments
/// are at 0.68 at least: stretches of 45 mm and more, counted by the step.
pub const MIN_SEGMENT_RATIO: f64 = 0.1;

/// A triangle with an angle under this, degrees, is refined (step 4 of the
/// [module docs](self)). The criterion of the plan is 20 degrees for 99% of
/// the angles. Thirty is as far as it goes: the circumcentre of a triangle
/// whose smallest angle is `a` is `1 / (2 sin a)` shortest sides from its
/// corners, one at 30 degrees, and a new vertex closer to the others than
/// the shortest side there is would only make shorter sides (Chew 1989).
pub const REFINE_MIN_ANGLE_DEG: f64 = 30.0;

/// A circumcentre is not inserted where it would see a segment of the
/// border under an angle wider than this, degrees: the triangle of the two
/// would have its other two angles under 30 degrees between them, and the
/// segment cannot be split to mend it.
const REFINE_WIDEST_DEG: f64 = 120.0;

/// [`SimMesh::vertex_edge`] of a vertex that is not on the border.
pub const NO_EDGE: u32 = u32::MAX;

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

/// [`MeshWorkspace::owner`] of a point of the triangulation where several
/// vertices of the border are.
const SHARED: u32 = u32::MAX - 1;

/// A lattice of more nodes than this is refused ([`MeshError::TooFine`]).
const MAX_NODES: usize = 1 << 22;

/// States of a node of the lattice.
const NODE_OUT: u8 = 0;
const NODE_NEAR: u8 = 1;
const NODE_IN: u8 = 2;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Which diagonal divides the cells of the lattice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Diagonals {
    /// Alternating like a chessboard: no direction of the bias is favoured,
    /// and half of the nodes have eight neighbours, half four.
    #[default]
    Alternate,
    /// All the same way: every node has six neighbours (fewer colours for
    /// the solver), and the two directions of the bias are not alike.
    Same,
}

/// What [`mesh_piece`] meshes.
#[derive(Debug, Clone, Copy)]
pub struct MeshInput<'a> {
    /// The sewing line of the piece after hem and opening, as traced: half
    /// of the piece if it is on the fold.
    pub piece: &'a PatternPiece,
    /// Per stretch of the outline, the segments it is divided into: at
    /// least one. Stretch `e` gets `counts[e] + 1` vertices, its ends
    /// included. The two sides of a seam must be given the same count
    /// ([`segments`] is the count of a stretch on its own).
    pub counts: &'a [u32],
    /// What the stretches on the centre are, as for
    /// [`fold_line`]: one per stretch, or empty if none is on the fold.
    pub centre: &'a [Option<CentreKind>],
    /// The grain on the table, towards the top of the body; any length.
    /// [`GRAIN_UP`] for an outline of the scene.
    pub grain: DVec2,
    /// Side of the lattice, mm ([`STEP_MM`]).
    pub step_mm: f64,
    /// The diagonal of the cells of the lattice.
    pub diagonals: Diagonals,
}

/// The grain of an outline of the scene: upright, towards the top of the
/// table (y is down).
pub const GRAIN_UP: DVec2 = DVec2::new(0.0, -1.0);

/// The segments a stretch `len_mm` long is divided into when nothing else
/// decides: the nearest whole number of steps, at least one.
pub fn segments(len_mm: f64, step_mm: f64) -> u32 {
    let n = (len_mm / step_mm).round();
    if n.is_finite() && n >= 1.0 {
        // Saturating, and a stretch is never billions of steps long.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = n as u32;
        n
    } else {
        1
    }
}

/// Why a piece has no mesh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshError {
    /// The outline is not what `mou_pattern::outline::outline` writes (not
    /// closed, a point not finite, stretches that do not follow each other,
    /// a stretch without length, the wrong way round), there is not one
    /// count for each stretch or one is zero, the step is not positive or
    /// the grain has no direction.
    Malformed,
    /// The edges on the fold are not a fold.
    Fold(FoldError),
    /// The border touches or crosses itself once resampled, other than at
    /// vertices with the same position: see the [module docs](self). The
    /// two stretches involved (the same twice if it is one); `u32::MAX`
    /// where it is not known.
    Crossing {
        /// The stretches, the smaller first.
        edges: [u32; 2],
    },
    /// The lattice would have millions of nodes: the step is too small for
    /// the piece.
    TooFine,
    /// A segment of the resampled border is shorter than
    /// [`MIN_SEGMENT_RATIO`] of the one next to it: a stretch much shorter
    /// than the segments of its neighbours, or counted much finer. The two
    /// stretches of the two segments (the same twice if it is one).
    Uneven {
        /// The stretches, the smaller first.
        edges: [u32; 2],
    },
}

impl std::fmt::Display for MeshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed => write!(f, "the outline or the counts are malformed"),
            Self::Fold(e) => write!(f, "{e}"),
            Self::Crossing { edges } => write!(
                f,
                "the resampled border touches or crosses itself (stretches {} and {})",
                edges[0], edges[1]
            ),
            Self::TooFine => write!(f, "the step is too small for the piece"),
            Self::Uneven { edges } => write!(
                f,
                "a segment of the resampled border is too short beside the next \
                 (stretches {} and {})",
                edges[0], edges[1]
            ),
        }
    }
}

impl std::error::Error for MeshError {}

impl From<FoldError> for MeshError {
    fn from(e: FoldError) -> Self {
        Self::Fold(e)
    }
}

/// The simulation mesh of a piece. See the [module docs](self) for frames,
/// winding and guarantees. Structure of arrays, `u32` indices; reused from
/// one call of [`mesh_piece`] to the next.
///
/// # Vertices
///
/// First the vertices of the border, in the order of the outline: stretch
/// after stretch, each from its first vertex to the one before its last
/// (which is the first of the next). Then the nodes of the lattice, row by
/// row, then the vertices of the refinement. For a piece on the fold these
/// are the vertices of the half as traced, `0..mirrored_from`; the mirror
/// images follow in the same order, less the vertices on the fold, which
/// are their own image.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SimMesh {
    /// Rest position on the table, mm (y down).
    pub rest: Vec<DVec2>,
    /// Rest position in the cloth, `(weft, warp)`, mm.
    pub fabric: Vec<DVec2>,
    /// The triangles, counter-clockwise as seen from the right side.
    pub triangles: Vec<[u32; 3]>,
    /// Per vertex, the stretch of the outline it is on; [`NO_EDGE`] inside.
    /// A vertex where two stretches meet says the one that starts there
    /// (fraction 0); it is also the last vertex of the one before
    /// ([`SimMesh::edge`]). A mirror image says the stretch of its
    /// original. The vertices of a stretch on the fold say it too, though
    /// in the whole piece only the ends of the fold are on the border.
    pub vertex_edge: Vec<u32>,
    /// Per vertex, the fraction of the length of [`SimMesh::vertex_edge`]
    /// it is at, from the start of the stretch as the outline runs: `k / n`
    /// for vertex `k` of `n` segments. 0 inside.
    pub vertex_frac: Vec<f64>,
    /// Where the vertices of each stretch start in
    /// [`SimMesh::edge_vertices`]; one more at the end. Twice as many
    /// stretches for a piece on the fold: those of the mirrored half follow
    /// those of the traced one.
    pub edge_at: Vec<u32>,
    /// The vertices of each stretch, both ends included, from its start to
    /// its end as the outline of the traced half runs.
    pub edge_vertices: Vec<u32>,
    /// The stretches of the outline given.
    pub edges: u32,
    /// The first mirror image: the number of vertices of a piece that is
    /// not on the fold.
    pub mirrored_from: u32,
    /// For a piece on the fold, per vertex its image in the other half
    /// (itself on the fold); empty otherwise.
    pub mirror: Vec<u32>,
    /// The triangles of the traced half: all of them for a piece that is
    /// not on the fold. Triangle `first_half + t` is the image of `t`.
    pub first_half: u32,
    /// Triangle `image_from + t` is the mirror image of `t` in the same piece, for every `t`
    /// under it: `first_half` for a piece on the fold, half of the triangles for one meshed by
    /// halves ([`crate::even::mesh_even`]), 0 for one without images.
    pub image_from: u32,
}

impl SimMesh {
    /// An empty mesh.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the mesh, keeping its buffers.
    pub fn clear(&mut self) {
        self.rest.clear();
        self.fabric.clear();
        self.triangles.clear();
        self.vertex_edge.clear();
        self.vertex_frac.clear();
        self.edge_at.clear();
        self.edge_vertices.clear();
        self.edges = 0;
        self.mirrored_from = 0;
        self.mirror.clear();
        self.first_half = 0;
        self.image_from = 0;
    }

    /// Whether the piece was on the fold: the mesh is the two halves.
    pub fn is_unfolded(&self) -> bool {
        !self.mirror.is_empty()
    }

    /// The vertices of stretch `edge` of the outline, both ends included,
    /// from its start to its end: vertex `k` of `n + 1` is at the fraction
    /// `k / n` of its length. Empty if there is no such stretch.
    pub fn edge(&self, edge: usize) -> &[u32] {
        if edge >= self.edges as usize {
            return &[];
        }
        self.span(edge)
    }

    /// The images of the vertices of stretch `edge` in the mirrored half of
    /// a piece on the fold, in the same order as [`SimMesh::edge`] (so the
    /// border of that half runs through them backwards). Empty for a piece
    /// that is not on the fold.
    pub fn mirrored_edge(&self, edge: usize) -> &[u32] {
        if edge >= self.edges as usize || !self.is_unfolded() {
            return &[];
        }
        self.span(self.edges as usize + edge)
    }

    fn span(&self, at: usize) -> &[u32] {
        match (self.edge_at.get(at), self.edge_at.get(at + 1)) {
            (Some(&from), Some(&to)) => self
                .edge_vertices
                .get(from as usize..to as usize)
                .unwrap_or(&[]),
            _ => &[],
        }
    }

    /// The sum of the areas of the triangles, mm²: positive.
    pub fn area(&self) -> f64 {
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|v| self.fabric[v as usize]);
                0.5 * (b - a).perp_dot(c - a)
            })
            .sum()
    }

    /// Writes into `out` the mirrored copy of the piece (the one cut from
    /// the other layer of the fabric): the same vertices with `x` and the
    /// weft negated, the same triangles with their winding inverted, so
    /// that they are again counter-clockwise from the right side. Tables
    /// and indices are the same.
    ///
    /// Does not allocate once `out` has the capacity.
    pub fn write_mirrored(&self, out: &mut Self) {
        out.clear();
        out.rest
            .extend(self.rest.iter().map(|p| DVec2::new(-p.x, p.y)));
        out.fabric
            .extend(self.fabric.iter().map(|p| DVec2::new(-p.x, p.y)));
        out.triangles
            .extend(self.triangles.iter().map(|&[a, b, c]| [a, c, b]));
        out.vertex_edge.extend_from_slice(&self.vertex_edge);
        out.vertex_frac.extend_from_slice(&self.vertex_frac);
        out.edge_at.extend_from_slice(&self.edge_at);
        out.edge_vertices.extend_from_slice(&self.edge_vertices);
        out.edges = self.edges;
        out.mirrored_from = self.mirrored_from;
        out.mirror.extend_from_slice(&self.mirror);
        out.first_half = self.first_half;
        out.image_from = self.image_from;
    }
}

/// Buffers of [`mesh_piece`], reused from one piece to the next.
#[derive(Debug, Default)]
pub struct MeshWorkspace {
    /// Length of the stretch being sampled up to each of its points.
    cum: Vec<f64>,
    /// Per stretch: the other lip of its dart, or `NONE`.
    mate: Vec<u32>,
    /// Per stretch: its first vertex of the border; one more at the end.
    first: Vec<u32>,
    /// The vertices of the border on the table, and their stretch.
    border: Vec<DVec2>,
    border_edge: Vec<u32>,
    /// The same in the frame of the cloth.
    cloth: Vec<DVec2>,
    /// The lattice: per node, whether it is kept.
    nodes: Vec<u8>,
    /// Per node: its vertex of the mesh, or `NONE`.
    node_vertex: Vec<u32>,
    /// Per kept node, in the order of the vertices: its index in the lattice.
    node_at: Vec<u32>,
    /// Where the rows of the lattice cross the border: row and weft.
    crossings: Vec<(u32, f64)>,
    /// The triangulation.
    cdt: Cdt,
    /// Per vertex of the border: its point of the triangulation.
    point_of: Vec<u32>,
    /// Per point of the triangulation: its vertex of the mesh; [`SHARED`]
    /// where several vertices of the border are, `NONE` for the corners of
    /// the box.
    owner: Vec<u32>,
    /// Per triangle of the triangulation: inside the piece.
    inside: Vec<bool>,
    /// Triangles still to visit.
    todo: Vec<u32>,
    /// Per triangle: the cell of the lattice it is half of, or `NONE`.
    cell_of: Vec<u32>,
    /// Per cell of the lattice: the triangles that are half of it.
    cells: Vec<u8>,
    /// The vertices of the refinement, on the table.
    added: Vec<DVec2>,
    /// Per vertex of the half: on the fold.
    on_fold: Vec<bool>,
}

impl MeshWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }
}

/// The frame of the lattice.
#[derive(Debug, Clone, Copy)]
struct Lattice {
    /// Unit vectors of weft and warp on the table.
    weft: DVec2,
    warp: DVec2,
    /// Node `(0, 0)` in the frame of the cloth, and the step.
    origin: DVec2,
    step: f64,
    /// Nodes along weft and warp.
    cols: usize,
    rows: usize,
}

impl Lattice {
    /// Node `(i, j)` in the frame of the cloth.
    fn cloth(&self, i: usize, j: usize) -> DVec2 {
        DVec2::new(
            self.origin.x + index_f64(i) * self.step,
            self.origin.y + index_f64(j) * self.step,
        )
    }

    /// A point of the cloth on the table. For the upright grain, exactly
    /// `(weft, −warp)`: the products by zero vanish.
    fn table(&self, cloth: DVec2) -> DVec2 {
        self.weft * cloth.x + self.warp * cloth.y
    }

    /// A point of the table in the cloth.
    fn cloth_of(&self, p: DVec2) -> DVec2 {
        DVec2::new(p.dot(self.weft), p.dot(self.warp))
    }
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

/// Writes the simulation mesh of a piece into `out`. See the
/// [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `ws` and
/// `out` held before. Does not allocate once `ws` and `out` have grown to
/// the size of the piece.
///
/// The domain: a border whose neighbouring segments are within
/// [`MIN_SEGMENT_RATIO`] of each other and that never comes within
/// [`FLAT_MM`] of itself other than at vertices with the same position.
/// Anything else is refused: never a flat triangle, never the poor ones of
/// a segment far shorter than those beside it.
///
/// # Errors
///
/// See [`MeshError`]; `out` is then empty.
pub fn mesh_piece(
    input: &MeshInput<'_>,
    ws: &mut MeshWorkspace,
    out: &mut SimMesh,
) -> Result<(), MeshError> {
    out.clear();
    let done = ws.build(input, out);
    if done.is_err() {
        out.clear();
    }
    done
}

impl MeshWorkspace {
    fn build(&mut self, input: &MeshInput<'_>, out: &mut SimMesh) -> Result<(), MeshError> {
        let fold = self.sample(input)?;
        let lattice = self.lattice(input)?;
        self.triangulate(&lattice)?;
        self.classify()?;
        self.refine();
        self.check_flat()?;
        self.check_even()?;
        self.emit(input, &lattice, out);
        if let Some(fold) = fold {
            self.unfold(input, &fold, &lattice, out);
        }
        Ok(())
    }

    // -- 1. Border ----------------------------------------------------------

    /// Checks the input and writes the vertices of the border. The fold of
    /// the piece, if it has one.
    #[allow(clippy::too_many_lines)]
    fn sample(&mut self, input: &MeshInput<'_>) -> Result<Option<FoldLine>, MeshError> {
        let piece = input.piece;
        let (points, edges) = (&piece.points, &piece.edges);
        let grain_ok = input.grain.is_finite() && input.grain.length_squared() > 0.0;
        let step_ok = input.step_mm.is_finite() && input.step_mm > 0.0;
        if !grain_ok
            || !step_ok
            || points.len() < 4
            || u32::try_from(points.len()).is_err()
            || points.first() != points.last()
            || !points.iter().all(|p| p.is_finite())
            || edges.is_empty()
            || input.counts.len() != edges.len()
            || input.counts.contains(&0)
        {
            return Err(MeshError::Malformed);
        }
        // The stretches follow each other and cover the outline.
        let mut at = 0;
        for edge in edges {
            let (from, to) = (edge.line.start as usize, edge.line.end as usize);
            if from != at || to < from + 2 || to > points.len() {
                return Err(MeshError::Malformed);
            }
            at = to - 1;
        }
        if at + 1 != points.len() {
            return Err(MeshError::Malformed);
        }
        let total: u64 = input.counts.iter().map(|&n| u64::from(n)).sum();
        if total > MAX_NODES as u64 {
            return Err(MeshError::TooFine);
        }
        let fold = fold_line(piece, input.centre)?;

        // The other lip of each lip of a dart: the other stretch on the
        // same arc of the cut, reached along the outline over nothing but
        // lips (as `PieceMesh::is_dart_lip`: the two sides of a line that
        // opens a piece going round something are not a dart, and the
        // outline does not keep them point for point), if it has as many
        // points and the same count.
        self.mate.clear();
        self.mate.resize(edges.len(), NONE);
        let lip = |e: usize| edges[e].kind == RimKind::Dart;
        let lips_between = |from: usize, to: usize| {
            let mut at = (from + 1) % edges.len();
            while at != to && lip(at) {
                at = (at + 1) % edges.len();
            }
            at == to
        };
        for e in (0..edges.len()).filter(|&e| lip(e)) {
            let same = |o: &usize| *o != e && lip(*o) && edges[*o].arc == edges[e].arc;
            let mut others = (0..edges.len()).filter(same);
            let (Some(other), None) = (others.next(), others.next()) else {
                continue;
            };
            if (lips_between(e, other) || lips_between(other, e))
                && edges[other].line.len() == edges[e].line.len()
                && input.counts[other] == input.counts[e]
            {
                self.mate[e] = small(other);
            }
        }

        self.first.clear();
        self.border.clear();
        self.border_edge.clear();
        for (e, edge) in edges.iter().enumerate() {
            self.first.push(small(self.border.len()));
            let own = &points[edge.line.start as usize..edge.line.end as usize];
            let n = input.counts[e];
            // A lip after its mate takes the points of the mate, carried
            // over point for point: the mate runs the other way.
            let master = match self.mate[e] {
                m if m != NONE && (m as usize) < e => {
                    let line = &edges[m as usize].line;
                    Some(&points[line.start as usize..line.end as usize])
                }
                _ => None,
            };
            let measured = master.unwrap_or(own);
            self.cum.clear();
            self.cum.push(0.0);
            let mut len = 0.0;
            for w in measured.windows(2) {
                len += w[0].distance(w[1]);
                self.cum.push(len);
            }
            if !(len > 0.0 && len.is_finite()) {
                return Err(MeshError::Malformed);
            }
            self.border.push(own[0]);
            self.border_edge.push(small(e));
            let last = own.len() - 1;
            let mut seg = 0;
            for k in 1..n {
                // On the measured line, the vertex is `k` of `n` from its
                // start; for a lip after its mate that is `n − k` of the
                // mate, which starts where the lip ends.
                let share = if master.is_some() { n - k } else { k };
                let target = len * (f64::from(share) / f64::from(n));
                if master.is_some() {
                    seg = 0;
                }
                while seg + 2 < self.cum.len() && self.cum[seg + 1] <= target {
                    seg += 1;
                }
                let span = self.cum[seg + 1] - self.cum[seg];
                let t = if span > 0.0 {
                    ((target - self.cum[seg]) / span).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                // The same expression on both lips, from the same end of
                // the segment: the same bits where the ends are the same.
                let (a, b) = if master.is_some() {
                    (own[last - seg], own[last - seg - 1])
                } else {
                    (own[seg], own[seg + 1])
                };
                self.border.push(a + (b - a) * t);
                self.border_edge.push(small(e));
            }
        }
        self.first.push(small(self.border.len()));

        // Counter-clockwise as seen on the table: negative with y down.
        let count = self.border.len();
        let area: f64 = (0..count)
            .map(|k| self.border[k].perp_dot(self.border[(k + 1) % count]))
            .sum();
        if count < 3 || area.is_nan() || area >= 0.0 {
            return Err(MeshError::Malformed);
        }
        Ok(fold)
    }

    // -- 2. Lattice ---------------------------------------------------------

    /// Lays the lattice over the border and decides which nodes are kept.
    fn lattice(&mut self, input: &MeshInput<'_>) -> Result<Lattice, MeshError> {
        // Divided, not multiplied by the reciprocal: the upright grain
        // stays `(0, −1)` to the bit.
        let warp = input.grain / input.grain.length();
        let weft = DVec2::new(-warp.y, warp.x);
        let step = input.step_mm;
        let mut lattice = Lattice {
            weft,
            warp,
            origin: DVec2::ZERO,
            step,
            cols: 0,
            rows: 0,
        };
        self.cloth.clear();
        self.cloth
            .extend(self.border.iter().map(|&p| lattice.cloth_of(p)));
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for &p in &self.cloth {
            low = low.min(p);
            high = high.max(p);
        }
        // Nodes at whole steps from the centre of the box: a piece that is
        // its own mirror image gets a lattice that is too.
        let centre = (low + high) * 0.5;
        let reach = ((high - low) * 0.5 / step).floor();
        if !reach.is_finite() || reach.x > 1e6 || reach.y > 1e6 {
            return Err(MeshError::TooFine);
        }
        lattice.origin = centre - reach * step;
        lattice.cols = float_index(reach.x) * 2 + 1;
        lattice.rows = float_index(reach.y) * 2 + 1;
        let (cols, rows) = (lattice.cols, lattice.rows);
        if cols.saturating_mul(rows) > MAX_NODES {
            return Err(MeshError::TooFine);
        }
        self.nodes.clear();
        self.nodes.resize(cols * rows, NODE_OUT);

        // Which nodes are inside: along each row, between an odd crossing
        // of the border and the next. A segment crosses the row at `y` if
        // one end is at or below it and the other above, a rule that counts
        // a row through a vertex once; the crossings of a closed line are
        // then even in number, whatever the rounding of where they are.
        self.crossings.clear();
        let count = self.cloth.len();
        for k in 0..count {
            let (a, b) = (self.cloth[k], self.cloth[(k + 1) % count]);
            for j in lattice.range(a.y.min(b.y), a.y.max(b.y), false) {
                let y = lattice.cloth(0, j).y;
                if (a.y <= y) != (b.y <= y) {
                    let x = a.x + (y - a.y) * ((b.x - a.x) / (b.y - a.y));
                    self.crossings.push((small(j), x));
                }
            }
        }
        self.crossings
            .sort_unstable_by(|p, q| p.0.cmp(&q.0).then(p.1.total_cmp(&q.1)));
        for &[(j, from), (other, to)] in self.crossings.as_chunks::<2>().0 {
            if j != other {
                // Never: the crossings of a row are even in number.
                continue;
            }
            for i in lattice.range(from, to, true) {
                let x = lattice.cloth(i, 0).x;
                if x > from && x < to {
                    self.nodes[j as usize * cols + i] = NODE_IN;
                }
            }
        }

        // Which are too near the border. A node kept is then farther from
        // every segment than any rounding of the crossings above: its side
        // of the border is not in doubt.
        let reach = CLEARANCE * step;
        for k in 0..count {
            let (a, b) = (self.cloth[k], self.cloth[(k + 1) % count]);
            for j in lattice.range(a.y.min(b.y) - reach, a.y.max(b.y) + reach, false) {
                for i in lattice.range(a.x.min(b.x) - reach, a.x.max(b.x) + reach, true) {
                    let node = &mut self.nodes[j * cols + i];
                    if *node == NODE_IN
                        && distance_squared(lattice.cloth(i, j), a, b) < reach * reach
                    {
                        *node = NODE_NEAR;
                    }
                }
            }
        }
        Ok(lattice)
    }

    // -- 3. Triangulation ---------------------------------------------------

    /// Triangulates border and lattice, the border as constraints.
    fn triangulate(&mut self, lattice: &Lattice) -> Result<(), MeshError> {
        let count = self.border.len();
        // The box of the triangulation: well clear of the piece, so that no
        // point is ever on its hull.
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for &p in &self.border {
            low = low.min(p);
            high = high.max(p);
        }
        let margin = (high - low).max_element() + lattice.step;
        // The triangulation works with y up, so that the border runs
        // counter-clockwise in its numbers; negating is exact.
        self.cdt.reset(
            [low.x - margin, -high.y - margin],
            [high.x + margin, -low.y + margin],
        );

        self.point_of.clear();
        for &p in &self.border {
            let point = self.cdt.insert(work(p));
            if point == NONE {
                return Err(MeshError::Malformed);
            }
            self.point_of.push(point);
        }
        // The nodes kept, numbered row by row and inserted back and forth
        // along the rows: each next to the one before.
        self.node_vertex.clear();
        self.node_vertex.resize(self.nodes.len(), NONE);
        self.node_at.clear();
        for (at, &node) in self.nodes.iter().enumerate() {
            if node == NODE_IN {
                self.node_vertex[at] = small(count + self.node_at.len());
                self.node_at.push(small(at));
            }
        }
        self.owner.clear();
        self.owner.resize(self.cdt.points.len(), NONE);
        for (vertex, &point) in self.point_of.iter().enumerate() {
            let owner = &mut self.owner[point as usize];
            *owner = if *owner == NONE {
                small(vertex)
            } else {
                SHARED
            };
        }
        for j in 0..lattice.rows {
            for step in 0..lattice.cols {
                let i = if j.is_multiple_of(2) {
                    step
                } else {
                    lattice.cols - 1 - step
                };
                let at = j * lattice.cols + i;
                if self.nodes[at] != NODE_IN {
                    continue;
                }
                let point = self.cdt.insert(work(lattice.table(lattice.cloth(i, j))));
                if point == NONE || (point as usize) < self.owner.len() {
                    // Never: a node kept is clear of the border and of the
                    // other nodes.
                    return Err(MeshError::Malformed);
                }
                self.owner.push(self.node_vertex[at]);
            }
        }

        // The segments of the border.
        for vertex in 0..count {
            let next = (vertex + 1) % count;
            let (a, b) = (self.point_of[vertex], self.point_of[next]);
            let clash = if a == b {
                Err(Clash::Twice(small(next)))
            } else {
                self.cdt.constrain(a, b, small(vertex))
            };
            if let Err(clash) = clash {
                let other = match clash {
                    Clash::Cross(with) | Clash::Twice(with) if with != NONE => {
                        self.border_edge[with as usize]
                    }
                    _ => NONE,
                };
                let own = self.border_edge[vertex];
                return Err(MeshError::Crossing {
                    edges: [own.min(other), own.max(other)],
                });
            }
        }
        Ok(())
    }

    /// Decides which triangles are the piece: those reached from the inner
    /// side of a segment of the border without crossing a constraint.
    fn classify(&mut self) -> Result<(), MeshError> {
        let cdt = &self.cdt;
        let lost = MeshError::Crossing {
            edges: [NONE, NONE],
        };
        self.inside.clear();
        self.inside.resize(cdt.vertices.len(), false);
        self.todo.clear();
        for t in 0..cdt.vertices.len() {
            if cdt.ring[t] != [NONE; 3] {
                self.inside[t] = true;
                self.todo.push(small(t));
            }
        }
        while let Some(t) = self.todo.pop() {
            let t = t as usize;
            // The piece never reaches the box: the border would be open,
            // or run the wrong way round.
            if cdt.vertices[t].iter().any(|&v| v < BOX_POINTS) {
                return Err(lost);
            }
            for k in 0..3 {
                let next = cdt.neighbours[t][k];
                if cdt.fixed[t] & (1 << k) == 0 && next != NONE && !self.inside[next as usize] {
                    self.inside[next as usize] = true;
                    self.todo.push(next);
                }
            }
        }
        // Beyond a segment of the border the piece is only where another
        // segment lies on it the other way round (two lips on each other):
        // anywhere else the piece would cover the table twice.
        for t in 0..cdt.vertices.len() {
            for k in 0..3 {
                let vertex = cdt.ring[t][k];
                if vertex == NONE {
                    continue;
                }
                let next = cdt.neighbours[t][k];
                if next == NONE || !self.inside[next as usize] {
                    continue;
                }
                let back = cdt.index_of(next, cdt.vertices[t][(k + 1) % 3]);
                let other = cdt.ring[next as usize][back];
                if other == NONE {
                    let own = self.border_edge[vertex as usize];
                    return Err(MeshError::Crossing { edges: [own, own] });
                }
            }
        }
        // Where several vertices of the border are at one point, each corner
        // of the piece there is the corner of one of them: between the
        // segment that arrives at it and the one that leaves it. A corner
        // between the segments of two of them is a piece pinched to a point,
        // which goes on beyond it: no vertex is its own there.
        let count = small(self.border.len());
        for t in 0..cdt.vertices.len() {
            if !self.inside[t] {
                continue;
            }
            for k in 0..3 {
                if self.owner[cdt.vertices[t][k] as usize] != SHARED {
                    continue;
                }
                let leaves = cdt.corner_vertex(small(t), k);
                let arrives = cdt.corner_arrival(small(t), k);
                if leaves == NONE || arrives == NONE || (arrives + 1) % count != leaves {
                    let edge = |vertex: u32| {
                        self.border_edge
                            .get(vertex as usize)
                            .copied()
                            .unwrap_or(NONE)
                    };
                    let (a, b) = (edge(leaves), edge(arrives));
                    return Err(MeshError::Crossing {
                        edges: [a.min(b), a.max(b)],
                    });
                }
            }
        }
        Ok(())
    }

    // -- 4. Refinement ------------------------------------------------------

    /// Gives the triangles with a small angle their circumcentre, where
    /// that is inside the piece and clear of the border and of the other
    /// vertices.
    fn refine(&mut self) {
        self.added.clear();
        let limit = REFINE_MIN_ANGLE_DEG.to_radians().cos();
        let first = small(self.border.len() + self.node_at.len());
        // Every triangle of the piece, the first on top; then those around
        // each new point. A triangle may have changed since it was listed:
        // it is looked at as it is.
        self.todo.clear();
        self.todo.extend(
            (0..self.cdt.vertices.len())
                .rev()
                .filter(|&t| self.inside[t])
                .map(small),
        );
        // A circumcentre is no closer to any vertex than the shortest side
        // of its triangle, so the vertices cannot crowd and this ends; the
        // bound is for the cases the argument does not cover.
        let mut budget = self.todo.len() + 64;
        while let Some(t) = self.todo.pop() {
            if budget == 0 {
                break;
            }
            let Some((centre, shortest)) = self.cdt.poor(t, limit) else {
                continue;
            };
            let Some(home) = self.cdt.walk(t, centre) else {
                continue;
            };
            if !self.cdt.has_room(home, centre, shortest) {
                continue;
            }
            let point = self.cdt.insert_at(home, centre);
            if point == NONE || (point as usize) < self.owner.len() {
                continue;
            }
            budget -= 1;
            self.owner.push(first + small(self.added.len()));
            self.added.push(DVec2::new(centre[0], -centre[1]));
            // The new triangles are in the piece: the point is, and no flip
            // crosses a constraint.
            self.inside.resize(self.cdt.vertices.len(), true);
            self.cdt.around(point, &mut self.todo);
        }
    }

    /// Refuses a piece with a triangle lower than [`FLAT_MM`]. The exact
    /// predicates never make a triangle without area, but one a few
    /// femtometres high is there exactly where the border passes that
    /// close to one of its own vertices (a spike that folds back on
    /// itself): for the mesh it is the border touching itself. Triangles
    /// with a node of the lattice or a point of the refinement are clear of
    /// the border by construction; the check runs on all of them anyway,
    /// one pass, no square root.
    fn check_flat(&self) -> Result<(), MeshError> {
        let cdt = &self.cdt;
        let count = self.border.len();
        for t in 0..cdt.vertices.len() {
            if !self.inside[t] {
                continue;
            }
            let [a, b, c] = cdt.vertices[t].map(|v| cdt.point(v));
            // Height `h` = |cross| / longest side: `h < FLAT_MM` without
            // dividing.
            let cross = (b - a).perp_dot(c - a);
            let sides = [
                b.distance_squared(c),
                c.distance_squared(a),
                a.distance_squared(b),
            ];
            let longest = sides[0].max(sides[1]).max(sides[2]);
            if cross * cross >= FLAT_MM * FLAT_MM * longest {
                continue;
            }
            // The stretches of the vertex opposite the longest side and of
            // the side, where they are vertices of the border.
            let k = if sides[0] >= sides[1] && sides[0] >= sides[2] {
                0
            } else if sides[1] >= sides[2] {
                1
            } else {
                2
            };
            let edge = |k: usize| {
                let owner = match self.owner[cdt.vertices[t][k] as usize] {
                    SHARED => cdt.corner_vertex(small(t), k),
                    owner => owner,
                };
                if (owner as usize) < count {
                    self.border_edge[owner as usize]
                } else {
                    NONE
                }
            };
            let (apex, side) = (edge(k), edge((k + 1) % 3));
            return Err(MeshError::Crossing {
                edges: [apex.min(side), apex.max(side)],
            });
        }
        Ok(())
    }

    /// Refuses a border with a segment shorter than [`MIN_SEGMENT_RATIO`]
    /// of the one after or before it.
    fn check_even(&self) -> Result<(), MeshError> {
        let count = self.border.len();
        let length = |k: usize| self.border[k].distance_squared(self.border[(k + 1) % count]);
        let ratio = MIN_SEGMENT_RATIO * MIN_SEGMENT_RATIO;
        for k in 0..count {
            let next = (k + 1) % count;
            let (a, b) = (length(k), length(next));
            if a.min(b) < ratio * a.max(b) {
                // Segment `k` is on the stretch of its first vertex.
                let (e, f) = (self.border_edge[k], self.border_edge[next]);
                return Err(MeshError::Uneven {
                    edges: [e.min(f), e.max(f)],
                });
            }
        }
        Ok(())
    }

    // -- 5. Output ----------------------------------------------------------

    /// Writes the mesh of the piece as traced.
    fn emit(&mut self, input: &MeshInput<'_>, lattice: &Lattice, out: &mut SimMesh) {
        let count = self.border.len();
        let nodes = self.node_at.len();
        let cols = lattice.cols;

        // Vertices: border, lattice, refinement.
        for (vertex, &p) in self.border.iter().enumerate() {
            let e = self.border_edge[vertex] as usize;
            let k = vertex - self.first[e] as usize;
            out.rest.push(p);
            out.vertex_edge.push(small(e));
            out.vertex_frac
                .push(index_f64(k) / f64::from(input.counts[e]));
        }
        for &at in &self.node_at {
            let (i, j) = (at as usize % cols, at as usize / cols);
            out.rest.push(lattice.table(lattice.cloth(i, j)));
        }
        out.rest.extend_from_slice(&self.added);
        out.vertex_edge.resize(out.rest.len(), NO_EDGE);
        out.vertex_frac.resize(out.rest.len(), 0.0);
        // The cells of the lattice covered by two triangles.
        let cdt = &self.cdt;
        self.cells.clear();
        self.cells.resize(self.nodes.len(), 0);
        self.cell_of.clear();
        self.cell_of.resize(cdt.vertices.len(), NONE);
        let node_range = small(count)..small(count + nodes);
        for t in 0..cdt.vertices.len() {
            if !self.inside[t] {
                continue;
            }
            let owners = cdt.vertices[t].map(|v| self.owner[v as usize]);
            if !owners.iter().all(|o| node_range.contains(o)) {
                continue;
            }
            let at = owners.map(|o| self.node_at[o as usize - count] as usize);
            let (i, j) = (at.map(|a| a % cols), at.map(|a| a / cols));
            let (i0, j0) = (i[0].min(i[1]).min(i[2]), j[0].min(j[1]).min(j[2]));
            let (i1, j1) = (i[0].max(i[1]).max(i[2]), j[0].max(j[1]).max(j[2]));
            if i1 - i0 == 1 && j1 - j0 == 1 {
                let cell = j0 * cols + i0;
                self.cell_of[t] = small(cell);
                self.cells[cell] += 1;
            }
        }

        // Triangles: those of the triangulation, then the cells.
        for t in 0..cdt.vertices.len() {
            if !self.inside[t] {
                continue;
            }
            let cell = self.cell_of[t];
            if cell != NONE && self.cells[cell as usize] == 2 {
                continue;
            }
            let mut corners = [0; 3];
            for (k, corner) in corners.iter_mut().enumerate() {
                let point = cdt.vertices[t][k];
                let owner = self.owner[point as usize];
                *corner = if owner == SHARED {
                    cdt.corner_vertex(small(t), k)
                } else {
                    owner
                };
            }
            out.triangles.push(corners);
        }
        for (cell, &halves) in self.cells.iter().enumerate() {
            if halves != 2 {
                continue;
            }
            // With weft to the right and warp up the cell is
            // counter-clockwise as `a b c d`.
            let a = self.node_vertex[cell];
            let b = self.node_vertex[cell + 1];
            let c = self.node_vertex[cell + cols + 1];
            let d = self.node_vertex[cell + cols];
            let even = (cell % cols + cell / cols).is_multiple_of(2);
            if input.diagonals == Diagonals::Same || even {
                out.triangles.push([a, b, c]);
                out.triangles.push([a, c, d]);
            } else {
                out.triangles.push([a, b, d]);
                out.triangles.push([b, c, d]);
            }
        }

        // The stretches.
        let edges = input.piece.edges.len();
        for e in 0..edges {
            out.edge_at.push(small(out.edge_vertices.len()));
            let (from, to) = (self.first[e], self.first[e + 1]);
            out.edge_vertices.extend(from..to);
            out.edge_vertices.push(to % small(count));
        }
        out.edge_at.push(small(out.edge_vertices.len()));
        out.edges = small(edges);
        out.mirrored_from = small(out.rest.len());
        out.first_half = small(out.triangles.len());
        out.fabric
            .extend(out.rest.iter().map(|&p| lattice.cloth_of(p)));
    }

    /// Adds the other half of a piece on the fold.
    fn unfold(
        &mut self,
        input: &MeshInput<'_>,
        fold: &FoldLine,
        lattice: &Lattice,
        out: &mut SimMesh,
    ) {
        let half = out.rest.len();
        self.on_fold.clear();
        self.on_fold.resize(half, false);
        for (e, kind) in input.centre.iter().enumerate() {
            if *kind == Some(CentreKind::Fold) {
                for &v in out.edge(e) {
                    self.on_fold[v as usize] = true;
                }
            }
        }
        for v in 0..half {
            if self.on_fold[v] {
                out.mirror.push(small(v));
            } else {
                out.mirror.push(small(out.rest.len()));
                let image = fold.mirror(out.rest[v]);
                out.rest.push(image);
                out.fabric.push(lattice.cloth_of(image));
                out.vertex_edge.push(out.vertex_edge[v]);
                out.vertex_frac.push(out.vertex_frac[v]);
            }
        }
        out.mirror.resize(out.rest.len(), NONE);
        for v in 0..half {
            let image = out.mirror[v] as usize;
            out.mirror[image] = small(v);
        }
        out.image_from = out.first_half;
        for t in 0..out.first_half as usize {
            let [a, b, c] = out.triangles[t].map(|v| out.mirror[v as usize]);
            out.triangles.push([a, c, b]);
        }
        // The stretches of the other half: the last offset of the first
        // half is the first of the second.
        let edges = out.edges as usize;
        for e in 0..edges {
            let (from, to) = (out.edge_at[e] as usize, out.edge_at[e + 1] as usize);
            for k in from..to {
                let image = out.mirror[out.edge_vertices[k] as usize];
                out.edge_vertices.push(image);
            }
            out.edge_at.push(small(out.edge_vertices.len()));
        }
    }
}

impl Lattice {
    /// The columns (`along_weft`) or the rows whose coordinate is between
    /// `low` and `high`, and one more on either side: never short, for a
    /// caller that checks each.
    fn range(&self, low: f64, high: f64, along_weft: bool) -> std::ops::Range<usize> {
        let (origin, len) = if along_weft {
            (self.origin.x, self.cols)
        } else {
            (self.origin.y, self.rows)
        };
        let clamp = |x: f64| float_index(x.clamp(0.0, index_f64(len)));
        let from = clamp(((low - origin) / self.step).floor() - 1.0);
        let to = clamp(((high - origin) / self.step).ceil() + 2.0);
        from..to.max(from)
    }
}

// ---------------------------------------------------------------------------
// Small things
// ---------------------------------------------------------------------------

/// An index, `usize` to `u32`: the sizes are checked when the piece is
/// loaded.
#[allow(clippy::cast_possible_truncation)]
fn small(k: usize) -> u32 {
    k as u32
}

/// An index as a coordinate: exact, an index is far below 2⁵³.
#[allow(clippy::cast_precision_loss)]
fn index_f64(k: usize) -> f64 {
    k as f64
}

/// A whole, non-negative coordinate as an index.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn float_index(x: f64) -> usize {
    x.max(0.0) as usize
}

/// A point of the table in the frame of the triangulation: y up.
fn work(p: DVec2) -> [f64; 2] {
    [p.x, -p.y]
}

/// Squared distance of `p` from the segment `a b`.
fn distance_squared(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let ab = b - a;
    let len = ab.length_squared();
    let t = if len > 0.0 {
        ((p - a).dot(ab) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance_squared(a + ab * t)
}

/// Whether `a` and `b` are on opposite sides: both non-zero, of opposite
/// sign.
fn opposite(a: f64, b: f64) -> bool {
    (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0)
}

// ---------------------------------------------------------------------------
// The constrained Delaunay triangulation
// ---------------------------------------------------------------------------

/// The corners of the box are the first points.
const BOX_POINTS: u32 = 4;

/// Why a constraint cannot be inserted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clash {
    /// A point is inside the segment.
    Touch,
    /// It crosses the constraint of this vertex of the border.
    Cross(u32),
    /// The constraint of this vertex of the border is the same segment, the
    /// same way round.
    Twice(u32),
}

/// A triangulation of points inside a box, as triangles with their
/// neighbours. Triangle `t` has the corners `vertices[t]`,
/// counter-clockwise; its side `k` runs from corner `k` to corner `k + 1`,
/// and `neighbours[t][k]` is the triangle across it.
#[derive(Debug, Default)]
struct Cdt {
    points: Vec<[f64; 2]>,
    vertices: Vec<[u32; 3]>,
    neighbours: Vec<[u32; 3]>,
    /// Per side: the vertex of the border whose segment it is, the same way
    /// round (the piece is on this triangle's side); `NONE` otherwise.
    ring: Vec<[u32; 3]>,
    /// Per triangle, bit `k`: side `k` is a constraint, either way round.
    fixed: Vec<u8>,
    /// Per point: a triangle it is a corner of.
    triangle_of: Vec<u32>,
    /// Triangles whose side opposite the new point is to be checked.
    stack: Vec<u32>,
    /// The edges a constraint crosses, and those made removing them.
    crossed: VecDeque<[u32; 2]>,
    made: Vec<[u32; 2]>,
    /// Where the last point went.
    last: u32,
}

impl Cdt {
    /// Two triangles over the box `low`–`high`.
    fn reset(&mut self, low: [f64; 2], high: [f64; 2]) {
        self.points.clear();
        self.vertices.clear();
        self.neighbours.clear();
        self.ring.clear();
        self.fixed.clear();
        self.triangle_of.clear();
        self.stack.clear();
        self.crossed.clear();
        self.made.clear();
        self.points
            .extend_from_slice(&[low, [high[0], low[1]], high, [low[0], high[1]]]);
        self.triangle_of.resize(4, 0);
        self.grow();
        self.grow();
        self.put(0, [0, 1, 2], [NONE, NONE, 1], [NONE; 3], 0);
        self.put(1, [0, 2, 3], [0, NONE, NONE], [NONE; 3], 0);
        self.last = 0;
    }

    fn point(&self, v: u32) -> DVec2 {
        let [x, y] = self.points[v as usize];
        DVec2::new(x, y)
    }

    /// Twice the signed area of `a b c`, with the exact sign.
    fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
        robust::orient2d(
            Coord { x: a[0], y: a[1] },
            Coord { x: b[0], y: b[1] },
            Coord { x: c[0], y: c[1] },
        )
    }

    fn orient_points(&self, a: u32, b: u32, c: u32) -> f64 {
        Self::orient(
            self.points[a as usize],
            self.points[b as usize],
            self.points[c as usize],
        )
    }

    /// Positive if `d` is inside the circle through `a b c`
    /// (counter-clockwise), with the exact sign.
    #[allow(clippy::many_single_char_names)]
    fn in_circle(&self, a: u32, b: u32, c: u32, d: u32) -> f64 {
        let coord = |v: u32| {
            let [x, y] = self.points[v as usize];
            Coord { x, y }
        };
        robust::incircle(coord(a), coord(b), coord(c), coord(d))
    }

    /// A new triangle, to be filled.
    fn grow(&mut self) -> u32 {
        self.vertices.push([NONE; 3]);
        self.neighbours.push([NONE; 3]);
        self.ring.push([NONE; 3]);
        self.fixed.push(0);
        small(self.vertices.len() - 1)
    }

    fn put(&mut self, t: u32, vertices: [u32; 3], neighbours: [u32; 3], ring: [u32; 3], fixed: u8) {
        let at = t as usize;
        self.vertices[at] = vertices;
        self.neighbours[at] = neighbours;
        self.ring[at] = ring;
        self.fixed[at] = fixed;
        for v in vertices {
            self.triangle_of[v as usize] = t;
        }
    }

    /// Tells `t` that its neighbour `old` is now `new`.
    fn relink(&mut self, t: u32, old: u32, new: u32) {
        if t == NONE {
            return;
        }
        for next in &mut self.neighbours[t as usize] {
            if *next == old {
                *next = new;
                return;
            }
        }
    }

    /// Which corner of `t` is the point `v`.
    fn index_of(&self, t: u32, v: u32) -> usize {
        let corners = self.vertices[t as usize];
        usize::from(corners[1] == v) + 2 * usize::from(corners[2] == v)
    }

    fn is_fixed(&self, t: u32, k: usize) -> bool {
        self.fixed[t as usize] & (1 << k) != 0
    }

    /// Inserts `p` and returns its point: a new one, or the one that is
    /// already there. `NONE` if `p` is outside the box.
    ///
    /// Only while there are no constraints: the walk to the triangle of
    /// `p` ends in a Delaunay triangulation, whatever the order the sides
    /// are tried in (De Floriani et al. 1991), not in any triangulation.
    fn insert(&mut self, p: [f64; 2]) -> u32 {
        let mut t = self.last;
        let mut steps = 0;
        let limit = 4 * self.vertices.len() + 16;
        'walk: loop {
            let corners = self.vertices[t as usize];
            for k in 0..3 {
                let (a, b) = (corners[k], corners[(k + 1) % 3]);
                if Self::orient(self.points[a as usize], self.points[b as usize], p) < 0.0 {
                    t = self.neighbours[t as usize][k];
                    if t == NONE {
                        return NONE;
                    }
                    steps += 1;
                    if steps > limit {
                        // Never, in a Delaunay triangulation.
                        return NONE;
                    }
                    continue 'walk;
                }
            }
            break;
        }
        self.insert_at(t, p)
    }

    /// Inserts `p`, which is in the triangle `t` or on its border. `NONE`
    /// if it is on a constraint.
    fn insert_at(&mut self, t: u32, p: [f64; 2]) -> u32 {
        let corners = self.vertices[t as usize];
        let mut on = [false; 3];
        for k in 0..3 {
            let (a, b) = (corners[k], corners[(k + 1) % 3]);
            on[k] = Self::orient(self.points[a as usize], self.points[b as usize], p) == 0.0;
        }
        let point = match on {
            // On two sides: their common corner.
            [true, true, _] => return corners[1],
            [_, true, true] => return corners[2],
            [true, _, true] => return corners[0],
            [false, false, false] => {
                let point = self.new_point(p);
                self.split(t, point);
                point
            }
            _ => {
                let k = usize::from(on[1]) + 2 * usize::from(on[2]);
                if self.is_fixed(t, k) || self.neighbours[t as usize][k] == NONE {
                    return NONE;
                }
                let point = self.new_point(p);
                self.split_side(t, k, point);
                point
            }
        };
        self.legalize();
        self.last = self.triangle_of[point as usize];
        point
    }

    fn new_point(&mut self, p: [f64; 2]) -> u32 {
        self.points.push(p);
        self.triangle_of.push(NONE);
        small(self.points.len() - 1)
    }

    /// Divides `t` in three around the point `p` inside it. The new
    /// triangles have `p` as their last corner.
    #[allow(clippy::many_single_char_names)]
    fn split(&mut self, t: u32, p: u32) {
        let at = t as usize;
        let [a, b, c] = self.vertices[at];
        let [n0, n1, n2] = self.neighbours[at];
        let [r0, r1, r2] = self.ring[at];
        let fixed = self.fixed[at];
        let (t1, t2) = (self.grow(), self.grow());
        self.put(t, [a, b, p], [n0, t1, t2], [r0, NONE, NONE], fixed & 1);
        self.put(
            t1,
            [b, c, p],
            [n1, t2, t],
            [r1, NONE, NONE],
            (fixed >> 1) & 1,
        );
        self.put(
            t2,
            [c, a, p],
            [n2, t, t1],
            [r2, NONE, NONE],
            (fixed >> 2) & 1,
        );
        self.relink(n1, t, t1);
        self.relink(n2, t, t2);
        self.stack.extend_from_slice(&[t, t1, t2]);
    }

    /// Divides `t` and the triangle across its side `k` in two each, at
    /// the point `p` inside that side (which is not a constraint).
    #[allow(clippy::many_single_char_names)]
    fn split_side(&mut self, t: u32, k: usize, p: u32) {
        let at = t as usize;
        let (a, b, c) = (
            self.vertices[at][k],
            self.vertices[at][(k + 1) % 3],
            self.vertices[at][(k + 2) % 3],
        );
        let u = self.neighbours[at][k];
        let m = self.index_of(u, b);
        let other = u as usize;
        let d = self.vertices[other][(m + 2) % 3];
        let (n_bc, n_ca) = (
            self.neighbours[at][(k + 1) % 3],
            self.neighbours[at][(k + 2) % 3],
        );
        let (r_bc, r_ca) = (self.ring[at][(k + 1) % 3], self.ring[at][(k + 2) % 3]);
        let f_bc = (self.fixed[at] >> ((k + 1) % 3)) & 1;
        let f_ca = (self.fixed[at] >> ((k + 2) % 3)) & 1;
        let (n_ad, n_db) = (
            self.neighbours[other][(m + 1) % 3],
            self.neighbours[other][(m + 2) % 3],
        );
        let (r_ad, r_db) = (self.ring[other][(m + 1) % 3], self.ring[other][(m + 2) % 3]);
        let f_ad = (self.fixed[other] >> ((m + 1) % 3)) & 1;
        let f_db = (self.fixed[other] >> ((m + 2) % 3)) & 1;
        let (t2, t4) = (self.grow(), self.grow());
        self.put(t, [c, a, p], [n_ca, u, t2], [r_ca, NONE, NONE], f_ca);
        self.put(t2, [b, c, p], [n_bc, t, t4], [r_bc, NONE, NONE], f_bc);
        self.put(u, [a, d, p], [n_ad, t4, t], [r_ad, NONE, NONE], f_ad);
        self.put(t4, [d, b, p], [n_db, t2, u], [r_db, NONE, NONE], f_db);
        self.relink(n_bc, t, t2);
        self.relink(n_db, u, t4);
        self.stack.extend_from_slice(&[t, t2, u, t4]);
    }

    /// Replaces side `k` of `t`, shared with the triangle across it, by the
    /// other diagonal of the two. Afterwards both triangles have the corner
    /// of `t` opposite the side as their last, and the new diagonal as
    /// sides 1 of `t` and 2 of the other. The two points of the new
    /// diagonal: the corner of `t` and the one across.
    #[allow(clippy::many_single_char_names)]
    fn flip(&mut self, t: u32, k: usize) -> [u32; 2] {
        let at = t as usize;
        let (a, b, p) = (
            self.vertices[at][k],
            self.vertices[at][(k + 1) % 3],
            self.vertices[at][(k + 2) % 3],
        );
        let u = self.neighbours[at][k];
        let m = self.index_of(u, b);
        let other = u as usize;
        let d = self.vertices[other][(m + 2) % 3];
        let (n_bp, n_pa) = (
            self.neighbours[at][(k + 1) % 3],
            self.neighbours[at][(k + 2) % 3],
        );
        let (r_bp, r_pa) = (self.ring[at][(k + 1) % 3], self.ring[at][(k + 2) % 3]);
        let f_bp = (self.fixed[at] >> ((k + 1) % 3)) & 1;
        let f_pa = (self.fixed[at] >> ((k + 2) % 3)) & 1;
        let (n_ad, n_db) = (
            self.neighbours[other][(m + 1) % 3],
            self.neighbours[other][(m + 2) % 3],
        );
        let (r_ad, r_db) = (self.ring[other][(m + 1) % 3], self.ring[other][(m + 2) % 3]);
        let f_ad = (self.fixed[other] >> ((m + 1) % 3)) & 1;
        let f_db = (self.fixed[other] >> ((m + 2) % 3)) & 1;
        self.put(
            t,
            [a, d, p],
            [n_ad, u, n_pa],
            [r_ad, NONE, r_pa],
            f_ad | (f_pa << 2),
        );
        self.put(
            u,
            [d, b, p],
            [n_db, n_bp, t],
            [r_db, r_bp, NONE],
            f_db | (f_bp << 1),
        );
        self.relink(n_ad, u, t);
        self.relink(n_bp, t, u);
        [p, d]
    }

    /// Makes the triangulation Delaunay again around the point just
    /// inserted (Lawson 1977): each triangle of the stack has it as its
    /// last corner, and its side 0, opposite, is flipped if the triangle
    /// across has its far corner inside the circle. Constraints stay.
    #[allow(clippy::many_single_char_names)]
    fn legalize(&mut self) {
        while let Some(t) = self.stack.pop() {
            let u = self.neighbours[t as usize][0];
            if u == NONE || self.is_fixed(t, 0) {
                continue;
            }
            let [a, b, p] = self.vertices[t as usize];
            let m = self.index_of(u, b);
            let d = self.vertices[u as usize][(m + 2) % 3];
            if self.in_circle(a, b, p, d) > 0.0 {
                self.flip(t, 0);
                self.stack.push(t);
                self.stack.push(u);
            }
        }
    }

    /// The triangle with the side from `x` to `y`, and which side it is.
    fn find_side(&self, x: u32, y: u32) -> Option<(u32, usize)> {
        let start = self.triangle_of[x as usize];
        // Counter-clockwise around `x`; a corner of the box has no triangle
        // beyond the box, and the turn goes on clockwise from the start.
        let mut t = start;
        loop {
            let i = self.index_of(t, x);
            if self.vertices[t as usize][(i + 1) % 3] == y {
                return Some((t, i));
            }
            t = self.neighbours[t as usize][(i + 2) % 3];
            if t == start {
                return None;
            }
            if t == NONE {
                break;
            }
        }
        t = start;
        loop {
            let i = self.index_of(t, x);
            t = self.neighbours[t as usize][i];
            if t == NONE {
                return None;
            }
            let i = self.index_of(t, x);
            if self.vertices[t as usize][(i + 1) % 3] == y {
                return Some((t, i));
            }
        }
    }

    /// Makes the segment from the point `a` to the point `b` a side, and
    /// the constraint of the vertex `vertex` of the border (Sloan 1993).
    #[allow(clippy::many_single_char_names, clippy::too_many_lines)]
    fn constrain(&mut self, a: u32, b: u32, vertex: u32) -> Result<(), Clash> {
        self.crossed.clear();
        self.made.clear();
        // The triangle around `a` the segment leaves through.
        let start = self.triangle_of[a as usize];
        let mut t = start;
        let (mut right, mut left, mut side);
        loop {
            let i = self.index_of(t, a);
            let (x, y) = (
                self.vertices[t as usize][(i + 1) % 3],
                self.vertices[t as usize][(i + 2) % 3],
            );
            if x == b {
                return self.fix(t, i, vertex);
            }
            if y != b {
                let (ox, oy) = (self.orient_points(a, b, x), self.orient_points(a, b, y));
                if ox < 0.0 && oy > 0.0 {
                    (right, left, side) = (x, y, (i + 1) % 3);
                    break;
                }
                let ahead = (self.point(x) - self.point(a)).dot(self.point(b) - self.point(a));
                if ox == 0.0 && ahead > 0.0 {
                    return Err(Clash::Touch);
                }
            }
            t = self.neighbours[t as usize][(i + 2) % 3];
            if t == NONE || t == start {
                // Never: `b` is somewhere around `a`.
                return Err(Clash::Touch);
            }
        }
        // The edges it crosses, from `a` to `b`.
        loop {
            if self.is_fixed(t, side) {
                let across = self.neighbours[t as usize][side];
                let back = self.index_of(across, left);
                let own = self.ring[t as usize][side];
                let with = if own == NONE {
                    self.ring[across as usize][back]
                } else {
                    own
                };
                return Err(Clash::Cross(with));
            }
            self.crossed.push_back([right, left]);
            let u = self.neighbours[t as usize][side];
            let m = self.index_of(u, left);
            let d = self.vertices[u as usize][(m + 2) % 3];
            if d == b {
                break;
            }
            let od = self.orient_points(a, b, d);
            if od == 0.0 {
                return Err(Clash::Touch);
            }
            if od > 0.0 {
                left = d;
                side = (m + 1) % 3;
            } else {
                right = d;
                side = (m + 2) % 3;
            }
            t = u;
        }
        // Flip them away. An edge whose two triangles are not a convex
        // quadrilateral waits for the others.
        let mut budget = 64 + 16 * self.crossed.len() * self.crossed.len();
        while let Some([x, y]) = self.crossed.pop_front() {
            budget -= 1;
            let Some((t, i)) = self.find_side(x, y).filter(|_| budget > 0) else {
                // Never: the flips of Sloan end.
                return Err(Clash::Touch);
            };
            let p = self.vertices[t as usize][(i + 2) % 3];
            let u = self.neighbours[t as usize][i];
            let m = self.index_of(u, y);
            let d = self.vertices[u as usize][(m + 2) % 3];
            if !opposite(self.orient_points(p, d, x), self.orient_points(p, d, y)) {
                self.crossed.push_back([x, y]);
                continue;
            }
            self.flip(t, i);
            let ends = [a, b];
            if !ends.contains(&p)
                && !ends.contains(&d)
                && opposite(self.orient_points(a, b, p), self.orient_points(a, b, d))
            {
                self.crossed.push_back([p, d]);
            } else if !(ends.contains(&p) && ends.contains(&d)) {
                self.made.push([p, d]);
            }
        }
        let Some((t, i)) = self.find_side(a, b) else {
            return Err(Clash::Touch);
        };
        self.fix(t, i, vertex)?;
        // The new edges that are not Delaunay are flipped until all are.
        loop {
            let mut any = false;
            for k in 0..self.made.len() {
                let [x, y] = self.made[k];
                let Some((t, i)) = self.find_side(x, y) else {
                    continue;
                };
                if self.is_fixed(t, i) {
                    continue;
                }
                let p = self.vertices[t as usize][(i + 2) % 3];
                let u = self.neighbours[t as usize][i];
                let m = self.index_of(u, y);
                let d = self.vertices[u as usize][(m + 2) % 3];
                if self.in_circle(x, y, p, d) > 0.0 {
                    self.made[k] = self.flip(t, i);
                    any = true;
                }
            }
            if !any {
                break;
            }
        }
        Ok(())
    }

    /// Makes side `i` of `t` the constraint of `vertex`.
    fn fix(&mut self, t: u32, i: usize, vertex: u32) -> Result<(), Clash> {
        let at = t as usize;
        if self.ring[at][i] != NONE {
            return Err(Clash::Twice(self.ring[at][i]));
        }
        self.ring[at][i] = vertex;
        self.fixed[at] |= 1 << i;
        let u = self.neighbours[at][i];
        if u != NONE {
            let m = self.index_of(u, self.vertices[at][(i + 1) % 3]);
            self.fixed[u as usize] |= 1 << m;
        }
        Ok(())
    }

    /// The vertex of the border that corner `k` of the triangle `t` of the
    /// piece is, where several are at that point: the one whose segment
    /// bounds the corner. Turning clockwise around the point from `t`, the
    /// first side that leaves it along the border, the piece on its left.
    fn corner_vertex(&self, t: u32, k: usize) -> u32 {
        let point = self.vertices[t as usize][k];
        let (mut t, mut k) = (t, k);
        let start = t;
        loop {
            let vertex = self.ring[t as usize][k];
            if vertex != NONE {
                return vertex;
            }
            t = self.neighbours[t as usize][k];
            if t == NONE || t == start {
                // Never: the corner of a triangle of the piece at a point
                // of the border is bounded by the border.
                return NONE;
            }
            k = self.index_of(t, point);
        }
    }

    /// The vertex of the border whose segment arrives at corner `k` of the
    /// triangle `t` of the piece and bounds it: turning counter-clockwise
    /// around the point from `t`, the first side that arrives along the
    /// border, the piece on its left.
    fn corner_arrival(&self, t: u32, k: usize) -> u32 {
        let point = self.vertices[t as usize][k];
        let (mut t, mut k) = (t, k);
        let start = t;
        loop {
            let side = (k + 2) % 3;
            let vertex = self.ring[t as usize][side];
            if vertex != NONE {
                return vertex;
            }
            t = self.neighbours[t as usize][side];
            if t == NONE || t == start {
                return NONE;
            }
            k = self.index_of(t, point);
        }
    }

    /// The triangle that holds `p`, walking straight to it from inside the
    /// triangle `from` (from the middle of it); `None` if a constraint is
    /// in the way: `p` is not in the same part of the piece.
    fn walk(&self, from: u32, p: [f64; 2]) -> Option<u32> {
        let corners = self.vertices[from as usize].map(|v| self.point(v));
        let start = (corners[0] + corners[1] + corners[2]) / 3.0;
        let start = [start.x, start.y];
        let mut t = from;
        let mut entered = NONE;
        let mut steps = 0;
        loop {
            let corners = self.vertices[t as usize];
            let mut out = None;
            for k in 0..3 {
                let (a, b) = (corners[k], corners[(k + 1) % 3]);
                let (pa, pb) = (self.points[a as usize], self.points[b as usize]);
                if self.neighbours[t as usize][k] == entered && entered != NONE {
                    continue;
                }
                // `p` is beyond the side, and the way to it leaves through
                // it: its ends are on either side of the line from the
                // start to `p` (or on it).
                if Self::orient(pa, pb, p) < 0.0
                    && Self::orient(start, p, pa) <= 0.0
                    && Self::orient(start, p, pb) >= 0.0
                {
                    out = Some(k);
                    break;
                }
            }
            let Some(k) = out else {
                // No side to leave through: `p` is here, if it is not
                // beyond a side the line does not cross (rounding of the
                // start: give up).
                let here = (0..3).all(|k| {
                    let (a, b) = (corners[k], corners[(k + 1) % 3]);
                    Self::orient(self.points[a as usize], self.points[b as usize], p) >= 0.0
                });
                return here.then_some(t);
            };
            if self.is_fixed(t, k) {
                return None;
            }
            let next = self.neighbours[t as usize][k];
            steps += 1;
            if next == NONE || steps > self.vertices.len() {
                return None;
            }
            entered = t;
            t = next;
        }
    }

    /// The circumcentre and the shortest side of the triangle `t`, if its
    /// smallest angle is under the one whose cosine is `limit` and is not
    /// a corner of the border (both its sides constraints: nothing inside
    /// the piece can open it).
    #[allow(clippy::many_single_char_names)]
    fn poor(&self, t: u32, limit: f64) -> Option<([f64; 2], f64)> {
        let corners = self.vertices[t as usize];
        let [a, b, c] = corners.map(|v| self.point(v));
        let cos = |u: DVec2, v: DVec2| u.dot(v) / (u.length() * v.length());
        let at = [cos(b - a, c - a), cos(c - b, a - b), cos(a - c, b - c)];
        let k = if at[0] >= at[1] && at[0] >= at[2] {
            0
        } else if at[1] >= at[2] {
            1
        } else {
            2
        };
        // NaN (a triangle without area) is not poor: it cannot be helped.
        if at[k].is_nan()
            || at[k] <= limit
            || (self.is_fixed(t, k) && self.is_fixed(t, (k + 2) % 3))
        {
            return None;
        }
        // Relative to `a`, for the precision: with B = b − a and C = c − a,
        // (|C|² B⊥ − |B|² C⊥) / (2 B × C), where ⊥ is a quarter turn
        // counter-clockwise.
        let (ab, ac) = (b - a, c - a);
        let cross = 2.0 * ab.perp_dot(ac);
        let centre =
            a + (ac.length_squared() * ab.perp() - ab.length_squared() * ac.perp()) / cross;
        let shortest = ab
            .length_squared()
            .min(ac.length_squared())
            .min(b.distance_squared(c))
            .sqrt();
        centre
            .is_finite()
            .then_some(([centre.x, centre.y], shortest))
    }

    /// Whether a new point at `p`, in the triangle `t`, would have room:
    /// no corner of `t` or of the triangles around it closer than
    /// `shortest`, and no constraint among their sides seen from `p` under
    /// an angle wider than [`REFINE_WIDEST_DEG`] (the triangle of `p` and
    /// that segment, which cannot be split, would be flat).
    #[allow(clippy::many_single_char_names)]
    fn has_room(&self, t: u32, p: [f64; 2], shortest: f64) -> bool {
        let p = DVec2::new(p[0], p[1]);
        let widest = REFINE_WIDEST_DEG.to_radians().cos();
        let roomy = |t: u32| {
            (0..3).all(|k| {
                let corners = self.vertices[t as usize];
                let (a, b) = (self.point(corners[k]), self.point(corners[(k + 1) % 3]));
                if p.distance_squared(a) < shortest * shortest {
                    return false;
                }
                if !self.is_fixed(t, k) {
                    return true;
                }
                let (u, v) = (a - p, b - p);
                u.dot(v) >= widest * u.length() * v.length()
            })
        };
        roomy(t)
            && self.neighbours[t as usize]
                .iter()
                .all(|&next| next == NONE || roomy(next))
    }

    /// Adds the triangles around the point `v` to `list`.
    fn around(&self, v: u32, list: &mut Vec<u32>) {
        let start = self.triangle_of[v as usize];
        let mut t = start;
        loop {
            list.push(t);
            let i = self.index_of(t, v);
            t = self.neighbours[t as usize][(i + 2) % 3];
            if t == NONE || t == start {
                return;
            }
        }
    }
}
