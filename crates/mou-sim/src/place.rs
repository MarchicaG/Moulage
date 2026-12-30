//! Initial pose of a piece on the body, and the metric it starts with: D60,
//! D61 (M4-T04), and D80 for the hems that were lengthened (M4-T20a).
//!
//! [`place_piece`] takes the simulation mesh of a piece ([`SimMesh`], made
//! from its final outline: after hem and opening) and says where each of
//! its vertices starts on the body, and which metric each of its triangles
//! starts with. The garment is born worn (D60): every vertex starts on a
//! point of the body the piece was cut from, [`OFFSET_MM`] outside it.
//!
//! # A piece that is what it was on the body
//!
//! If the final outline is the **base** outline (the one
//! `mou_pattern::outline::outline` wrote, before `drop_hem` and `spread`:
//! the same points, bit for bit), every point of the piece has its point
//! of the body:
//!
//! - an inner vertex is looked up in the triangles of the flattening and
//!   placed where its three corners are on the working surface, with
//!   their normals. The outline is the rim of the flattening in another
//!   frame (y down, moved to its box, turned to its grain by the scene):
//!   the frame is found again from the points of the outline, each of
//!   which is a vertex of the rim ([`PatternPiece::rim_at`]);
//! - **a vertex of the border does not go through the flattening.** It is
//!   placed at the fraction `k / n` of the length *on the body* of the
//!   line its stretch runs along. Two pieces that share a line have the
//!   same points of it, so the two sides of their seam start on each
//!   other (to the rounding), and so do the two lips of a dart; through
//!   the flattening they would be apart by what the two flattenings
//!   disagree along the line, and by the 0.2 mm the outline is simplified
//!   by. The price: the triangles on the border start with that much
//!   strain, along the border;
//! - every triangle starts with the metric `(1, 0, 1)`, to the bit: the
//!   piece is pulled where the pattern pulls, and nowhere else.
//!
//! # A piece with more paper than the body has (D61)
//!
//! A lengthened hem, an opening, a gathered edge have no point on the
//! body. The final piece is carried back onto the piece on the body by a
//! map φ, and grows from there in time.
//!
//! **On the border**, vertex `k` of `n` of a stretch goes to the fraction
//! `k / n` of the length on the body of the line of that stretch ("pari
//! frazione", as the notches; `drop_hem` and `spread` keep the stretches
//! one for one). The seams along shared lines start closed, as above.
//!
//! **Inside**, φ is made of two harmonic maps onto one convex polygon
//! (the way two surfaces are mapped onto each other through a common
//! domain: Praun, Sweldens & Schröder, "Consistent mesh
//! parameterizations", 2001; each map is the embedding of Tutte, "How to
//! draw a graph", 1963, with the cotangent weights of Pinkall & Polthier,
//! "Computing discrete minimal surfaces and their conjugates", 1993):
//!
//! - the polygon has a side for every run of stretches between two
//!   corners of the piece, its corners on a circle, each side with the
//!   share of the turn that its length on the body is of the whole rim.
//!   A stretch has its share of its side, and a point of it its fraction;
//! - the triangles of the **piece on the body** are laid into it with the
//!   weights of their shape on the body: where a point of the body is in
//!   the polygon;
//! - the triangles of the **mesh** are laid into it with the weights of
//!   their shape at rest: where a vertex of the mesh is in the polygon;
//! - each vertex of the mesh is looked up in the triangles of the piece as
//!   they lie in the polygon, and placed where the three corners of its
//!   triangle are on the body.
//!
//! A map onto a convex polygon does not fold (Tutte; Floater, "One-to-one
//! piecewise linear mappings over triangulations", 2003), whatever the
//! shapes of the two: the first version of this file solved one harmonic
//! map straight onto the flattening, which is not convex, and on a circle
//! skirt (a fan of 540 mm carried back onto a band of 40 under a curved
//! waist) it turned a hundred triangles over and took as many vertices
//! out of the piece. Where the final piece is the base, the two maps are
//! the same and φ is the identity; where one is the other squashed along
//! the grain (a hem that went straight down between two straight sides,
//! on a polygon that is then a rectangle), both are affine and φ is that
//! squash, even all over; a fan becomes the band with its radii upright.
//! What the polygon does to the piece is the same for the two maps and
//! cancels, as far as the coarser of the two meshes can follow: so the
//! polygon has corners only where the piece has (two stretches that meet
//! at more than 40 degrees, read on the flattening), not at every node
//! between two stretches.
//!
//! **Darts are sewn first.** The two lips of a dart are one line of the
//! body. Held to it, each to its fraction, they would stand still while
//! the piece around them is squashed, and the map would fold over them (a
//! skirt with a waist dart, lengthened to three times its length: 140
//! triangles turned over). So the lips are no border for φ: in both maps
//! the two vertices of the two lips at the same place along the dart are
//! **one unknown**, the mouth is one point of the polygon, and the dart
//! goes where the squash takes it, closed. The two vertices start at one
//! point of the body.
//!
//! **The metric a triangle starts with** ([`Placed::metric0`]) is the one
//! it has where it starts: with `J` the derivative of its place on the
//! body along weft and warp, `JᵀJ = (g_uu, g_uv, g_vv)`. The piece starts
//! without strain, and the solver takes the metric to the identity in
//! time (`metric0 + s (I − metric0)`, `cpu.rs`).
//!
//! Both maps are solved by conjugate gradients with the diagonal as
//! preconditioner, from the affine map that fits the border best.
//!
//! # A lengthened hem hangs (D80)
//!
//! Carried back onto the piece, a hem lengthened by 500 mm starts on the
//! 40 mm the body gave it and has to grow sixty times in area while the
//! garment falls. [`place_piece_on`], which is told where the skin is,
//! gives that paper a place of its own instead: **the piece on the body
//! is made longer by a strip that hangs from the hem line**, and φ is the
//! same two maps onto the piece so lengthened. What is left to grow is
//! what an opening adds (a fan, a sleeve head), not the length.
//!
//! - **Which hems.** `drop_hem` continues the stretch that arrives at a
//!   hem by one point, which keeps the rim vertex of the end it continues
//!   (`mou_pattern::hem::prolonged_mm`; `spread` keeps it). The stretches
//!   between one prolonged at its end and the next prolonged at its start
//!   are a hem that went down, by the length of those two prolongations
//!   (they differ only on a fold; in between the drop goes evenly from one
//!   to the other). Nothing but the final outline is read. A dart that
//!   opens on the hem divides it in two hems, each with a strip of its
//!   own: its lips are prolonged too, their mouth is one corner on the
//!   body, and the two strips meet down the same ruling, which the maps
//!   sew as they sew the dart. (Not hung, such a piece started with all
//!   its new length squashed above the old hem, and slid down for seconds
//!   before it was still.)
//! - **The strip** has a **ruling** about every [`HANG_STEP_MM`] of the hem
//!   line, on a vertex of the rim of the piece, and a **row** about every
//!   [`HANG_STEP_MM`] of the drop. Each ruling is walked down from its
//!   vertex a row at a time, in the upright plane through the level part
//!   of the normal of the body there: straight down where that is clear of
//!   the skin by [`HANG_CLEAR_MM`], else as little out of it as clears
//!   (the direction is found by halving between down and out). So the
//!   cloth lies on what sticks out under the hem line (hips under a
//!   waist), hangs straight from the last of it, never comes back in, and
//!   every step is as long as its share of the drop: the warp starts as
//!   long as the paper. A step that nothing clears (a hollow closed on
//!   every side) goes straight down and is counted
//!   ([`PlaceStats::blocked`]).
//! - **The rulings do not cross.** Where the body is hollow along the hem
//!   line its normals lean towards each other. The level directions are
//!   made to turn one way along the hem, or not at all (each takes the
//!   direction of the ruling that has turned furthest up to it, between
//!   those of the two ends): two rulings side by side are then parallel
//!   or lean apart, each in its own upright plane. The two ends keep the
//!   normal of their corner, so the piece across a seam, which has the
//!   same corner, hangs its own hem from it along the same line, and the
//!   seam starts closed; an end on the middle of the body (`x = 0`) hangs
//!   in that plane.
//! - **In the maps** the stretch that arrives at the hem goes on down the
//!   first ruling and the one that leaves it comes up the last, each one
//!   line with its prolongation; the hem is the last row. A vertex of the
//!   border is still at its fraction of the length of its line, now with
//!   the ruling in it.
//! - **Clear of the skin.** A vertex of the mesh is looked up between rows
//!   and rulings, and the skin between them is not flat: one that starts
//!   nearer than [`HANG_CLEAR_MM`] is moved up the slope of the collider,
//!   before its metric is taken, and one within [`HANG_NEAR_MM`] is set
//!   off along that slope. With a skin, no vertex of any piece starts
//!   under it: the working surface is the form with its ease, which at an
//!   armpit is under the skin by more than the offset, and such a vertex
//!   is moved out to the skin too (some vertices of a bodice at 54).
//!
//! What it does not do: the strip hangs down, whatever the grain of the
//! piece (a sleeve lengthened on an arm held out hangs from the arm, it
//! does not go on along it); a hem that flares on the paper (the sides of
//! an A-line go on as they lean) still hangs straight, so its width grows
//! in time by what it flares (×1.4 at the hem of the reference skirt
//! lengthened by 400 mm); and without a skin ([`place_piece`]) nothing
//! hangs: under a waist the hips stick out further than anything the
//! piece itself knows of (measured: straight down, up to 65 mm under the
//! skin; along the slope the body has at the hem line, up to 45).
//!
//! # The fold and the copies
//!
//! The mirrored half of a piece on the fold is the traced half with `x`
//! negated: the middle of the body is the plane `x = 0`. The vertices on
//! the fold are put on it. The metric of a mirrored triangle is that of
//! its original with `g_uv` negated. [`Placed::write_mirrored`] does the
//! same for a mirrored copy of the whole piece.
//!
//! **No vertex is set off across the middle of the body.** Between the
//! thighs the working surface of one leg comes within a millimetre or two
//! of the plane `x = 0`, and its normal points at the other leg: set off
//! by the whole of [`OFFSET_MM`] the cloth of a leg would start on the
//! side of the other, through its mirror image (measured on the reference
//! trousers at size 48, ease 10 mm: the surface 1.5 mm from the middle,
//! the two inseams 0.5 mm across it each for 40 mm under the crotch). The
//! two halves are then mirror images to the bit, so they meet edge on
//! edge and no pair of triangles is counted as crossing
//! ([`crate::cross`]) until the first step breaks the symmetry; from then
//! on the contact of cloth on cloth holds them across for good. Where the
//! offset would take a vertex nearer to the middle than [`MIDDLE_KEEP`] of
//! where its point of the surface is, it is shortened to leave it there:
//! each half stays in its own half of space, and the two cannot have a
//! point in common. The skin has the last word, as everywhere. Any other
//! vertex has the bytes it had.
//!
//! **A piece does not start across itself** ([`part_piece`], a pass of
//! its own after the pose: the count is a millisecond for a large piece,
//! and the scene gives it a unit of work of its own). In a fold of the
//! working surface tighter than the offset (the groin of the reference
//! trousers from size 50 up: 6 to 12 pairs of triangles of the front) the
//! two walls, each set off along its own normals, start through each
//! other. The contact of cloth on cloth then has to wait for the first
//! steps to undo it (D159), and in those steps nothing keeps the rest of
//! the garment apart: the two backs of the trousers went through each
//! other and stayed so. The pose is counted with the exact predicate of
//! [`crate::cross`]; if pairs of the piece cross, the vertices of those
//! triangles are set off by half as much, and so on [`APART_ROUNDS`]
//! times, the last one with no offset at all: on the working surface
//! itself the piece does not cross. The pose with the fewest pairs is
//! kept ([`Parted::left`] says how many). A piece that does not cross
//! itself, which is nearly every one, is counted once and keeps its
//! bytes. A vertex of a seam that is held starts up to the offset from
//! its pair, which a seam closes as any that starts open.
//!
//! # Guarantees
//!
//! The same input gives the same bytes; nothing is allocated once the
//! workspace and the output have grown to the size of the piece.

use glam::{DVec2, DVec3};
use mou_pattern::flatten::FlatPiece;
use mou_pattern::hem::prolonged_mm;
use mou_pattern::outline::PatternPiece;
use mou_pattern::piece::{PieceMesh, RimKind};

use crate::cpu::Collider;
use crate::cross::{CrossWork, crossings_each};
use crate::mesh::SimMesh;

/// How far outside the working surface a vertex starts, mm, along the
/// normal (D60): the thickness the collision keeps (D67).
pub const OFFSET_MM: f64 = 2.0;

/// The harmonic map is solved until no vertex is further than about this,
/// mm, from the mean of its neighbours (the root mean square of the
/// residual in the norm of the preconditioner). The error of the map is
/// that times the condition of the mesh, some thousands: a micron at most.
pub const SOLVE_TOL_MM: f64 = 1e-10;

/// The points of the base outline are the rim of the flattening to within
/// this, mm, once the frame is found: the welds move a point by 0.0025.
/// Further off, outline and flattening do not belong together (the outline
/// of a preview, a flattening that has moved on).
pub const FRAME_TOL_MM: f64 = 0.02;

/// Two stretches that follow each other make a corner of the piece if
/// they turn by more than 40 degrees where they meet: this is the cosine.
/// The corners of a pattern are near a right angle; a line that runs on
/// through a node, or through the mouth of a dart, turns by 15 at most.
const CORNER_MAX_COS: f64 = 0.766_044_443_118_978;

/// The direction a stretch has where it ends is that of its last stretch
/// of this length in the flattening, mm (of all of it, if it is shorter).
const CORNER_SPAN_MM: f64 = 20.0;

/// A point is in a triangle of the flattening if none of its three
/// barycentric coordinates is below minus this.
const INSIDE_TOL: f64 = 1e-9;

/// The rows of a hung hem are this far apart down its length, mm, at the
/// most, and so are its rulings along the hem: the pitch of the simulation
/// mesh (D77), which is what looks the hung hem up.
pub const HANG_STEP_MM: f64 = 15.0;

/// A hung hem is walked down this far from the skin, mm, as the collider
/// says it, before [`PlaceInput::offset_mm`] is added: the field of the
/// product may say the skin up to 1.5 mm farther than it is (D91).
pub const HANG_CLEAR_MM: f64 = 0.5;

/// A vertex of a hung hem that starts nearer to the skin than this, mm,
/// is set off from it along the slope of the collider, not along the
/// normal of its strip: [`HANG_CLEAR_MM`] and [`OFFSET_MM`] together.
/// Farther, any direction leaves it clear.
pub const HANG_NEAR_MM: f64 = HANG_CLEAR_MM + OFFSET_MM;

/// Times a vertex is moved up the slope of the collider to come clear of
/// the skin: the slope of a field on a grid is under 1 in a crease, and
/// one step is then short.
const CLEAR_STEPS: u32 = 3;

/// A stretch prolonged by less than this, mm, is not prolonged: what
/// `drop_hem` takes for no drop at all.
pub const HANG_MIN_MM: f64 = 0.01;

/// A point of the body within this of the plane `x = 0`, mm, is on the
/// middle of the body: a hem that ends there hangs in that plane.
pub const MIDDLE_TOL_MM: f64 = 1e-6;

/// Times the offset of the vertices of a piece that starts across itself
/// is halved (see the module docs); the last time it is taken away.
pub const APART_ROUNDS: u32 = 6;

/// A vertex whose normal points at the middle of the body is set off no
/// nearer to the plane `x = 0` than this share of the distance of its
/// point of the surface from it (see the module docs): half way, so that
/// the two legs of a garment start as far from each other as each is from
/// its surface.
pub const MIDDLE_KEEP: f64 = 0.5;

/// The direction of a step of a hung hem that just clears the skin is
/// found by this many halvings between straight down and straight out:
/// 15 mm times a quarter turn over 2¹², some thousandths of a millimetre.
const HANG_HALVINGS: u32 = 12;

/// The most rows a hung hem has: more than `HEM_DROP_MAX_MM` needs at
/// [`HANG_STEP_MM`].
const HANG_ROWS_MAX: usize = 256;

/// "No value" in the `u32` tables.
const NONE: u32 = u32::MAX;

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// What [`place_piece`] places.
#[derive(Debug, Clone, Copy)]
pub struct PlaceInput<'a> {
    /// The simulation mesh of the piece.
    pub mesh: &'a SimMesh,
    /// The outline the mesh was made from: after hem and opening.
    pub outline: &'a PatternPiece,
    /// The outline of the flattening, before hem and opening: the same
    /// stretches, in the same frame. `outline` itself for a piece that is
    /// neither lengthened nor opened.
    pub base: &'a PatternPiece,
    /// The piece on the body.
    pub piece: &'a PieceMesh,
    /// Its flattening; only [`FlatPiece::uv`] is read.
    pub flat: &'a FlatPiece,
    /// Per vertex of `piece`, where it is on the working surface, mm
    /// ([`PieceMesh::positions`] with the positions of the surface).
    pub positions: &'a [DVec3],
    /// Per vertex of `piece`, the normal of the working surface there, of
    /// any length ([`PieceMesh::positions`] with the normals of the
    /// surface: it interpolates them as it does the positions).
    pub normals: &'a [DVec3],
    /// How far outside the surface the vertices start, mm ([`OFFSET_MM`]).
    pub offset_mm: f64,
}

/// Why a piece has no pose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceError {
    /// Mesh, outlines, piece, flattening, positions and normals do not
    /// belong together: not the same stretches, not one value per vertex.
    Mismatch,
    /// The base outline is not the rim of the flattening
    /// ([`FRAME_TOL_MM`]).
    Frame,
    /// A position or a normal is not finite, or a normal has no length.
    NotFinite,
    /// The harmonic map did not settle.
    NotSolved,
}

impl std::fmt::Display for PlaceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Mismatch => "mesh, outlines, piece and flattening do not belong together",
            Self::Frame => "the base outline is not the rim of the flattening",
            Self::NotFinite => "a position or a normal of the piece is not finite",
            Self::NotSolved => "the map of the piece onto its base did not settle",
        })
    }
}

impl std::error::Error for PlaceError {}

/// The pose of a piece. Reused from one call of [`place_piece`] to the
/// next.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Placed {
    /// Per vertex of the [`SimMesh`], where it starts, mm, in the frame of
    /// the body.
    pub positions: Vec<[f32; 3]>,
    /// Per triangle of the [`SimMesh`], the metric it starts with in the
    /// frame of the cloth: `(g_uu, g_uv, g_vv)`, `u` the weft and `v` the
    /// warp. `(1, 0, 1)` to the bit for a piece that is what its base is.
    pub metric0: Vec<[f32; 3]>,
}

impl Placed {
    /// An empty pose.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the pose, keeping its buffers.
    pub fn clear(&mut self) {
        self.positions.clear();
        self.metric0.clear();
    }

    /// Writes into `out` the pose of the mirrored copy of the piece
    /// ([`SimMesh::write_mirrored`]): `x` negated, `g_uv` negated (the
    /// weft of the copy runs the other way; a zero stays the zero it was).
    ///
    /// Does not allocate once `out` has the capacity.
    pub fn write_mirrored(&self, out: &mut Self) {
        out.clear();
        out.positions
            .extend(self.positions.iter().map(|&[x, y, z]| [-x, y, z]));
        out.metric0
            .extend(self.metric0.iter().map(|&[uu, uv, vv]| [uu, 0.0 - uv, vv]));
    }
}

/// What a pose measures.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlaceStats {
    /// The piece is what its base is: nothing was solved, every metric is
    /// the identity.
    pub identity: bool,
    /// Darts sewn for the map (pairs of lips).
    pub darts: u32,
    /// Steps of the conjugate gradients: for the plane with the darts
    /// closed, and for φ.
    pub plane_steps: u32,
    pub steps: u32,
    /// Vertices that φ takes outside the piece on the body: placed on the
    /// nearest point of its rim.
    pub outside: u32,
    /// Triangles that φ turns over, and triangles of the piece on the body
    /// that closing its darts turns over (slivers, as a rule).
    pub flipped: u32,
    pub plane_flipped: u32,
    /// The triangle that starts most squashed: the smallest ratio of its
    /// area where it starts to its area, and the smallest factor of a
    /// length. 1 for the identity.
    pub area_min: f64,
    pub side_min: f64,
    /// The largest factor of a length: above 1 where a triangle starts
    /// stretched.
    pub side_max: f64,
    /// How far from the middle plane of the body the vertices on the fold
    /// were before they were put on it, mm, at most.
    pub fold_off_mm: f64,
    /// Vertices set off by less than [`PlaceInput::offset_mm`] not to
    /// start across the middle of the body ([`MIDDLE_KEEP`]), in the
    /// traced half.
    pub middle_held: u32,
    /// Lengthened hems hung from the body ([`place_piece_on`]): runs of
    /// hem between two prolonged stretches. None without a skin.
    pub hems: u32,
    /// Steps of a hung hem that no direction between straight down and
    /// straight out takes clear of the skin: taken straight down.
    pub blocked: u32,
}

/// Buffers of [`place_piece`], reused from one piece to the next.
#[derive(Debug, Default)]
pub struct PlaceWorkspace {
    /// Length of a line up to each of its points.
    cum: Vec<f64>,
    /// Per stretch: the other lip of its dart, if the two are sewn for the
    /// map; `NONE` otherwise.
    mate: Vec<u32>,
    /// The piece on the body. Per vertex: the vertex it is sewn to (the
    /// smallest of those at its place; itself for nearly all), whether its
    /// place in the plane is given, and its place in the plane.
    body_slot: Vec<u32>,
    body_fixed: Vec<bool>,
    plane: Vec<DVec2>,
    /// The polygon of the common plane: per stretch, the fraction of the
    /// turn at which it starts, one more at the end; the fractions at
    /// which the polygon has a corner, increasing; the radius of the
    /// circle its corners are on, mm; and whether the piece goes round
    /// the circle itself.
    turn: Vec<f64>,
    corners: Vec<f64>,
    radius: f64,
    round: bool,
    /// The mesh, its traced half. Per vertex: the vertex it is sewn to,
    /// whether its place is given, and where φ takes it in the plane.
    slot: Vec<u32>,
    fixed: Vec<bool>,
    image: Vec<DVec2>,
    /// The conjugate gradients.
    solver: Solver,
    /// The triangles of the piece by the cells of a grid over the plane:
    /// per cell where its triangles start in `cell_faces`, one more at the
    /// end.
    cell_at: Vec<u32>,
    cell_faces: Vec<u32>,
    /// Per vertex of the half: where it is on the body, and the normal;
    /// and whether it is on a hung hem, not on the body.
    point: Vec<DVec3>,
    normal: Vec<DVec3>,
    hung: Vec<bool>,
    /// The piece on the body with its lengthened hems hung from it: per
    /// vertex where it is, the normal there and its place in the
    /// flattening (the vertices of the piece, then those of the hung
    /// hems); its triangles; its rim, closed, stretch after stretch; and
    /// per stretch where it starts in the rim, one more at the end.
    body_at: Vec<DVec3>,
    body_normal: Vec<DVec3>,
    body_uv: Vec<DVec2>,
    body_faces: Vec<[u32; 3]>,
    body_rim: Vec<u32>,
    body_arc: Vec<u32>,
    /// The hung hems; their rulings, as places along the rim of the piece
    /// (not wrapped), one strip after the other; and per hem of each
    /// strip its first ruling, one more at the end.
    strips: Vec<Strip>,
    ruling: Vec<u32>,
    ruling_edge: Vec<u32>,
    /// Per ruling of the strip being hung: how far along the hem it is,
    /// mm; the level direction it leans out along, and how far that has
    /// turned since the first.
    along: Vec<f64>,
    lean: Vec<DVec3>,
    turned: Vec<f64>,
    /// What takes the piece out of itself.
    apart: Apart,
}

/// The buffers of the count of the pairs of a pose that cross, and of the
/// rounds that take them apart ([`write`]).
#[derive(Debug, Default)]
struct Apart {
    /// Per vertex of the traced half: how far it is set off, mm.
    reach: Vec<f64>,
    /// Per vertex of the traced half: a triangle of it, or of its mirror
    /// image, crosses another in the pose just counted.
    caught: Vec<bool>,
    /// The pose as [`crossings_each`] reads it, and its triangles.
    at: Vec<[f32; 4]>,
    indices: Vec<u32>,
    cross: CrossWork,
    /// The pose with the fewest pairs so far.
    best: Vec<[f32; 3]>,
    /// Per vertex of the traced half: set off by less than it was.
    held: Vec<bool>,
}

impl PlaceWorkspace {
    /// An empty workspace.
    pub fn new() -> Self {
        Self::default()
    }
}

/// A lengthened hem hung from the body: the stretches of hem between a
/// stretch prolonged at its end and the next one prolonged at its start.
#[derive(Debug, Clone, Copy)]
struct Strip {
    /// The stretch that arrives at the hem; the hems follow it.
    before: u32,
    hems: u32,
    /// How long the two prolongations are, mm: the stretch before and the
    /// one after.
    drop: [f64; 2],
    /// Rows under the hem line.
    rows: u32,
    /// Its rulings in [`PlaceWorkspace::ruling`], and where its hems start
    /// in [`PlaceWorkspace::ruling_edge`].
    ruling_at: u32,
    rulings: u32,
    edge_at: u32,
    /// Its first vertex: row `j ≥ 1` of ruling `r` is `first + r · rows +
    /// j − 1`; row 0 is the vertex of the rim.
    first: u32,
}

/// The frame of the base outline in that of the flattening: a point `q`
/// of the flattening is `turn · q + shift` on the outline, where `turn`
/// is the matrix `[[a, b], [b, −a]]`, a rotation and the flip of `y`. It
/// is its own inverse.
#[derive(Debug, Clone, Copy)]
struct Frame {
    a: f64,
    b: f64,
    shift: DVec2,
}

impl Frame {
    fn turn(&self, q: DVec2) -> DVec2 {
        DVec2::new(self.a * q.x + self.b * q.y, self.b * q.x - self.a * q.y)
    }

    /// A point of the outline in the flattening.
    fn flat_of(&self, p: DVec2) -> DVec2 {
        self.turn(p - self.shift)
    }
}

/// The triangles of the piece in a grid.
#[derive(Debug, Clone, Copy)]
struct Grid {
    low: DVec2,
    cell: f64,
    cols: usize,
    rows: usize,
}

impl Grid {
    fn cell_of(&self, q: DVec2) -> (usize, usize) {
        let at = ((q - self.low) / self.cell).floor();
        (
            float_index(at.x).min(self.cols - 1),
            float_index(at.y).min(self.rows - 1),
        )
    }
}

// ---------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------

/// Writes the pose of a piece into `out`. See the [module docs](self).
///
/// Never panics. The same input gives the same bytes, whatever `ws` and
/// `out` held before. Does not allocate once `ws` and `out` have grown to
/// the size of the piece.
///
/// # Errors
///
/// See [`PlaceError`]; `out` is then empty.
///
/// Without a skin a lengthened hem starts squashed onto the piece (D61):
/// [`place_piece_on`] hangs it.
pub fn place_piece(
    input: &PlaceInput<'_>,
    ws: &mut PlaceWorkspace,
    out: &mut Placed,
) -> Result<PlaceStats, PlaceError> {
    out.clear();
    let done = ws.place(input, None, out);
    if done.is_err() {
        out.clear();
    }
    done
}

/// [`place_piece`] on a body whose skin is known: the paper a lengthened
/// hem adds starts hung from the hem line, down and outside `skin`, and
/// not squashed onto the piece (D80); and no vertex starts under `skin`.
/// See "A lengthened hem hangs" in the [module docs](self). A piece
/// without a lengthened hem, none of whose vertices the body itself puts
/// within [`HANG_CLEAR_MM`] of the skin, gets the bytes of [`place_piece`].
///
/// `skin` is asked a few times for every 15 mm of every ruling: the field
/// of the product ([`crate::sdf::SdfGrid`]) answers in tens of
/// nanoseconds.
///
/// Never panics. The same input and the same skin give the same bytes.
/// Does not allocate once `ws` and `out` have grown to the size of the
/// piece.
///
/// # Errors
///
/// See [`PlaceError`]; `out` is then empty.
pub fn place_piece_on(
    input: &PlaceInput<'_>,
    skin: &dyn Collider,
    ws: &mut PlaceWorkspace,
    out: &mut Placed,
) -> Result<PlaceStats, PlaceError> {
    out.clear();
    let done = ws.place(input, Some(skin), out);
    if done.is_err() {
        out.clear();
    }
    done
}

impl PlaceWorkspace {
    fn place(
        &mut self,
        input: &PlaceInput<'_>,
        skin: Option<&dyn Collider>,
        out: &mut Placed,
    ) -> Result<PlaceStats, PlaceError> {
        // Nothing of the piece before is left for `part_piece`.
        self.apart.reach.clear();
        check(input)?;
        let mesh = input.mesh;
        let half = mesh.mirrored_from as usize;
        let edges = mesh.edges as usize;
        let identity =
            (0..edges).all(|e| input.outline.edge_points(e) == input.base.edge_points(e));
        let mut stats = PlaceStats {
            identity,
            area_min: 1.0,
            side_min: 1.0,
            side_max: 1.0,
            ..PlaceStats::default()
        };
        self.mate.clear();
        self.mate.resize(edges, NONE);
        self.hang(input, skin.filter(|_| !identity), &mut stats);
        self.plane.clear();
        self.plane.extend_from_slice(&self.body_uv);
        self.slot.clear();
        self.slot.extend((0..half).map(small));
        if identity {
            // Every vertex where it is, in the frame of the flattening.
            let frame = frame(input)?;
            self.image.clear();
            self.image
                .extend(mesh.rest[..half].iter().map(|&p| frame.flat_of(p)));
        } else {
            stats.darts = self.darts(input);
            stats.plane_steps = self.lay(&mut stats)?;
            self.image.clear();
            self.image.resize(half, DVec2::ZERO);
        }
        self.border(input, identity);
        if !identity {
            stats.steps = self.map(input)?;
        }
        let grid = self.grid();
        self.inner(input, &grid, &mut stats);
        if let Some(skin) = skin {
            self.clear(skin);
        }
        self.metric(input, out, &mut stats);
        write(
            input,
            skin,
            &self.point,
            &self.normal,
            &mut self.apart,
            out,
            &mut stats,
        )?;
        Ok(stats)
    }

    // -- Hems ---------------------------------------------------------------

    /// How many edges of the rim stretch `e` of the hung piece has.
    fn stretch_len(&self, e: usize) -> u32 {
        self.body_arc[e + 1] - self.body_arc[e]
    }

    /// Writes the piece on the body as the maps read it: the piece itself,
    /// and, where `skin` is given, its lengthened hems hung from it. See
    /// "A lengthened hem hangs" in the [module docs](self).
    fn hang(
        &mut self,
        input: &PlaceInput<'_>,
        skin: Option<&dyn Collider>,
        stats: &mut PlaceStats,
    ) {
        let piece = input.piece;
        self.body_at.clear();
        self.body_at.extend_from_slice(input.positions);
        self.body_normal.clear();
        self.body_normal.extend_from_slice(input.normals);
        self.body_uv.clear();
        self.body_uv.extend_from_slice(&input.flat.uv);
        self.body_faces.clear();
        self.body_faces.extend_from_slice(piece.topo.triangles());
        self.strips.clear();
        self.ruling.clear();
        self.ruling_edge.clear();
        if let Some(skin) = skin {
            self.find_hems(input);
            let mut blocked = 0;
            let hung =
                (0..self.strips.len()).all(|k| self.hang_strip(input, skin, k, &mut blocked));
            if hung {
                stats.hems = small(self.strips.len());
                stats.blocked = blocked;
            } else {
                // A hem that cannot be hung: the piece as it was, all of it.
                self.body_at.truncate(input.positions.len());
                self.body_normal.truncate(input.positions.len());
                self.body_uv.truncate(input.positions.len());
                self.body_faces.truncate(piece.topo.triangles().len());
                self.strips.clear();
            }
        }
        self.rim(input);
    }

    /// Finds the lengthened hems: `drop_hem` continues the stretch that
    /// arrives at a hem by one point, which has the vertex of the rim of
    /// the end it continues, and so does `spread` after it
    /// ([`prolonged_mm`]). The stretches between one prolonged at its end
    /// and the next prolonged at its start are a hem that went down.
    fn find_hems(&mut self, input: &PlaceInput<'_>) {
        let arcs = &input.piece.rim_arcs;
        let edges = arcs.len();
        let prolonged = |e: usize| prolonged_mm(input.outline, e).map(|mm| mm.max(0.0));
        let is = |mm: f64| mm.is_finite() && mm >= HANG_MIN_MM;
        for before in 0..edges {
            let first = prolonged(before)[1];
            if !is(first) {
                continue;
            }
            // The hems: up to the next stretch prolonged at its start.
            let mut hems = 0;
            let last = loop {
                let e = (before + 1 + hems) % edges;
                let [start, end] = prolonged(e);
                if is(start) {
                    break Some(start);
                }
                // A hem is prolonged at neither end, and is no lip.
                if is(end) || arcs[e].kind == RimKind::Dart || hems + 1 >= edges {
                    break None;
                }
                hems += 1;
            };
            if let (Some(last), true) = (last, hems > 0) {
                self.strips.push(Strip {
                    before: small(before),
                    hems: small(hems),
                    drop: [first, last],
                    rows: 0,
                    ruling_at: 0,
                    rulings: 0,
                    edge_at: 0,
                    first: 0,
                });
            }
        }
    }

    /// Hangs strip `index`: its rulings, where each goes down, its
    /// vertices and its triangles. `false` if it has no shape (a hem
    /// without length, a normal without a level part anywhere).
    #[allow(clippy::too_many_lines, clippy::many_single_char_names)]
    fn hang_strip(
        &mut self,
        input: &PlaceInput<'_>,
        skin: &dyn Collider,
        index: usize,
        blocked: &mut u32,
    ) -> bool {
        let (piece, uv) = (input.piece, &input.flat.uv);
        let (rim, arcs) = (&piece.rim, &piece.rim_arcs);
        let edges = arcs.len();
        let at = |k: u32| rim[k as usize % rim.len()] as usize;
        let mut strip = self.strips[index];
        let before = strip.before as usize;
        let hem = move |i: u32| (before + 1 + i as usize) % edges;

        // The rulings: about one every `HANG_STEP_MM` of each hem, each on
        // a vertex of the rim, the two ends of every hem among them.
        strip.ruling_at = small(self.ruling.len());
        strip.edge_at = small(self.ruling_edge.len());
        self.along.clear();
        let (mut place, mut gone) = (arcs[hem(0)].rim.start, 0.0);
        for i in 0..strip.hems {
            let steps = small(arcs[hem(i)].len());
            let len = lengths(
                (0..=steps).map(|k| input.positions[at(place + k)]),
                &mut self.cum,
            );
            self.ruling_edge
                .push(small(self.ruling.len()) - strip.ruling_at);
            let parts = float_index((len / HANG_STEP_MM).round()).clamp(1, steps as usize);
            let mut last = 0;
            for part in 0..parts {
                // The vertex nearest to the share, after the one before
                // and with room for those to come.
                let target = len * (index_f64(part) / index_f64(parts));
                let after = self
                    .cum
                    .partition_point(|&c| c < target)
                    .min(steps as usize);
                let near = if after > 0 && target - self.cum[after - 1] < self.cum[after] - target {
                    after - 1
                } else {
                    after
                };
                let k = if part == 0 {
                    0
                } else {
                    near.clamp(last + 1, steps as usize - (parts - part))
                };
                self.ruling.push(place + small(k));
                self.along.push(gone + self.cum[k]);
                last = k;
            }
            place += steps;
            gone += len;
        }
        self.ruling_edge
            .push(small(self.ruling.len()) - strip.ruling_at);
        self.ruling.push(place);
        self.along.push(gone);
        strip.rulings = small(self.ruling.len()) - strip.ruling_at;
        let rulings = strip.rulings as usize;
        let ruling = &self.ruling[strip.ruling_at as usize..];
        let longest = strip.drop[0].max(strip.drop[1]);
        if !(gone > 0.0 && gone.is_finite() && longest.is_finite()) {
            return false;
        }
        let rows = float_index((longest / HANG_STEP_MM).ceil()).clamp(1, HANG_ROWS_MAX);
        strip.rows = small(rows);
        strip.first = small(self.body_at.len());

        // The level direction each ruling leans out along: that of the
        // normal of the body there. A hem that ends on the middle of the
        // body hangs in that plane.
        self.lean.clear();
        for (r, &k) in ruling.iter().enumerate() {
            let (p, n) = (input.positions[at(k)], input.normals[at(k)]);
            let end = r == 0 || r + 1 == rulings;
            let x = if end && p.x.abs() <= MIDDLE_TOL_MM {
                0.0
            } else {
                n.x
            };
            self.lean.push(DVec3::new(x, 0.0, n.z).normalize_or_zero());
        }
        // A normal that is upright has no level part: that of the ruling
        // before, or of the first that has one.
        let Some(some) = self.lean.iter().copied().find(|h| *h != DVec3::ZERO) else {
            return false;
        };
        let mut last = some;
        for h in &mut self.lean {
            if *h == DVec3::ZERO {
                *h = last;
            }
            last = *h;
        }
        // The directions turn one way along the hem, or not at all: where
        // the body is hollow along the hem line the normals lean towards
        // each other, and two rulings that did would cross once they are
        // pushed out further than the hollow is deep. How far each has
        // turned since the first is the sum of the sines of the turns (no
        // angle is taken: the same bits on every target), counted in the
        // sense the whole hem turns in; a ruling takes the direction of
        // the one that has turned furthest up to it, never less than the
        // first nor more than the last. The two ends keep their own: the
        // piece across a seam hangs its own hem from the same corner.
        self.turned.clear();
        self.turned.push(0.0);
        for r in 1..rulings {
            let (a, b) = (self.lean[r - 1], self.lean[r]);
            self.turned
                .push(self.turned[r - 1] + (a.z * b.x - a.x * b.z));
        }
        if self.turned[rulings - 1] < 0.0 {
            for t in &mut self.turned {
                *t = -*t;
            }
        }
        let most = self.turned[rulings - 1];
        let mut furthest = 0;
        for r in 0..rulings {
            if self.turned[r] > self.turned[furthest] {
                furthest = r;
            }
            let from = if r + 1 == rulings {
                r
            } else if r == 0 || self.turned[furthest] <= 0.0 {
                0
            } else if self.turned[furthest] >= most {
                rulings - 1
            } else {
                furthest
            };
            // The directions chosen go to the end of the buffer.
            let h = self.lean[from];
            self.lean.push(h);
        }

        // In the flattening the hung hem goes on in the directions the
        // two prolonged stretches have where they arrive: a first guess
        // for the map, and what tells the corners of the piece.
        let stretch = |e: usize| arcs[e].rim.clone();
        let after = hem(strip.hems);
        let down = [
            reach(rim, uv, stretch(before), true).normalize_or_zero(),
            (-reach(rim, uv, stretch(after), false)).normalize_or_zero(),
        ];
        let down = match (down[0] == DVec2::ZERO, down[1] == DVec2::ZERO) {
            (true, true) => return false,
            (true, false) => [down[1]; 2],
            (false, true) => [down[0]; 2],
            (false, false) => down,
        };

        // Each ruling walked down from the hem line, a row at a time.
        let clear = |p: DVec3| f64::from(skin.sample(p.as_vec3()).0) >= HANG_CLEAR_MM;
        for (r, &k) in ruling.iter().enumerate() {
            let v = at(k);
            let share = self.along[r] / gone;
            let step = (strip.drop[0] + (strip.drop[1] - strip.drop[0]) * share) / index_f64(rows);
            let out = self.lean[rulings + r];
            let flat = {
                let d = down[0].lerp(down[1], share).normalize_or_zero();
                if d == DVec2::ZERO { down[0] } else { d }
            };
            let mut q = input.positions[v];
            for row in 1..=rows {
                // Straight down if that is clear of the skin; else as
                // little out of it as clears: the cloth lies on what is in
                // its way and hangs from the last of it. The direction is
                // `(1 − t)·down + t·out` made a unit, `t` found by halving.
                let (mut a, mut b) = (1.0, 0.0);
                if !clear(q - DVec3::Y * step) {
                    if clear(q + out * step) {
                        let (mut low, mut high) = (0.0_f64, 1.0_f64);
                        for _ in 0..HANG_HALVINGS {
                            let t = f64::midpoint(low, high);
                            let len = ((1.0 - t) * (1.0 - t) + t * t).sqrt();
                            if clear(q + (out * t - DVec3::Y * (1.0 - t)) * (step / len)) {
                                high = t;
                            } else {
                                low = t;
                            }
                        }
                        let len = ((1.0 - high) * (1.0 - high) + high * high).sqrt();
                        (a, b) = ((1.0 - high) / len, high / len);
                    } else {
                        *blocked += 1;
                    }
                }
                q += (out * b - DVec3::Y * a) * step;
                self.body_at.push(q);
                // Square to the step, in the upright plane of the ruling.
                self.body_normal.push(out * a + DVec3::Y * b);
                self.body_uv.push(uv[v] + flat * (step * index_f64(row)));
            }
        }

        // The triangles, counter-clockwise from outside as those of the
        // piece: the rim runs with the piece on its left, so the strip is
        // on its right. Under the hem line, whose vertices are more than
        // the rulings, a fan from each of the two rulings to the half of
        // the vertices between them that is nearer to it.
        let below = |r: usize, row: usize| strip.first + small(r * rows + row - 1);
        for r in 0..rulings - 1 {
            let (from, to) = (ruling[r], ruling[r + 1]);
            let (left, right) = (below(r, 1), below(r + 1, 1));
            let middle = from + (to - from) / 2;
            for k in from..to {
                let (a, b) = (small(at(k)), small(at(k + 1)));
                if k == middle {
                    self.body_faces.push([a, left, right]);
                }
                self.body_faces
                    .push([a, if k < middle { left } else { right }, b]);
            }
            for row in 1..rows {
                let (a, b) = (below(r, row), below(r + 1, row));
                let (d, c) = (below(r, row + 1), below(r + 1, row + 1));
                self.body_faces.push([a, d, b]);
                self.body_faces.push([b, d, c]);
            }
        }
        self.strips[index] = strip;
        true
    }

    /// Writes the rim of the hung piece, stretch after stretch: that of
    /// the piece, but a hem that went down is the last row of its strip,
    /// and the stretch that arrives at it goes on down the first ruling
    /// (the one that leaves it comes up the last).
    fn rim(&mut self, input: &PlaceInput<'_>) {
        let piece = input.piece;
        let (rim, arcs) = (&piece.rim, &piece.rim_arcs);
        let edges = arcs.len();
        let at = |k: u32| rim[k as usize % rim.len()];
        self.body_rim.clear();
        self.body_arc.clear();
        for (e, arc) in arcs.iter().enumerate() {
            self.body_arc.push(small(self.body_rim.len()));
            let of = |strip: &Strip| (e + edges - strip.before as usize - 1) % edges;
            // Every stretch without its last vertex, which starts the next.
            if let Some(strip) = self.strips.iter().find(|s| of(s) < s.hems as usize) {
                let first = strip.edge_at as usize + of(strip);
                let (from, to) = (self.ruling_edge[first], self.ruling_edge[first + 1]);
                self.body_rim
                    .extend((from..to).map(|r| strip.first + (r + 1) * strip.rows - 1));
                continue;
            }
            if let Some(strip) = self.strips.iter().find(|s| of(s) == s.hems as usize) {
                let last = strip.first + (strip.rulings - 1) * strip.rows;
                self.body_rim
                    .extend((0..strip.rows).rev().map(|j| last + j));
            }
            self.body_rim.extend(arc.rim.clone().map(at));
            if let Some(strip) = self.strips.iter().find(|s| s.before as usize == e) {
                self.body_rim.push(at(arc.rim.end));
                self.body_rim
                    .extend((0..strip.rows - 1).map(|j| strip.first + j));
            }
        }
        self.body_arc.push(small(self.body_rim.len()));
    }

    // -- Darts --------------------------------------------------------------

    /// Finds the darts whose lips are sewn for the map: two stretches on
    /// the same arc of the cut with nothing but lips between them along
    /// the rim (as `PieceMesh::is_dart_lip`), with as many vertices on the
    /// body and as many in the mesh. How many.
    fn darts(&mut self, input: &PlaceInput<'_>) -> u32 {
        let (mesh, arcs) = (input.mesh, &input.piece.rim_arcs);
        let lip = |e: usize| arcs[e].kind == RimKind::Dart;
        let lips_between = |from: usize, to: usize| {
            let mut at = (from + 1) % arcs.len();
            while at != to && lip(at) {
                at = (at + 1) % arcs.len();
            }
            at == to
        };
        let mut darts = 0;
        for e in (0..arcs.len()).filter(|&e| lip(e)) {
            let same = |o: &usize| *o != e && lip(*o) && arcs[*o].arc == arcs[e].arc;
            let mut others = (0..arcs.len()).filter(same);
            let (Some(other), None) = (others.next(), others.next()) else {
                continue;
            };
            if (lips_between(e, other) || lips_between(other, e))
                && self.stretch_len(other) == self.stretch_len(e)
                && mesh.edge(other).len() == mesh.edge(e).len()
            {
                self.mate[e] = small(other);
                darts += u32::from(e < other);
            }
        }
        // A piece that is all lips has no rim to hold: nothing is sewn.
        if self.mate.iter().all(|&m| m != NONE) {
            self.mate.fill(NONE);
            darts = 0;
        }
        darts
    }

    /// Lays the piece on the body into the common plane, its sewn darts
    /// closed: [`PlaceWorkspace::plane`], per vertex of the piece. The
    /// steps of the solver.
    fn lay(&mut self, stats: &mut PlaceStats) -> Result<u32, PlaceError> {
        let (count, edges) = (self.body_uv.len(), self.mate.len());
        let (rim, arc, positions) = (&self.body_rim, &self.body_arc, &self.body_at);
        let at = |k: u32| rim[k as usize % rim.len()] as usize;

        // The lips sewn: the vertices of the two lips at the same place
        // along the dart are one, the smallest of them.
        self.body_slot.clear();
        self.body_slot.extend((0..count).map(small));
        for e in 0..edges {
            let mate = self.mate[e] as usize;
            if self.mate[e] == NONE || mate < e {
                continue;
            }
            let len = arc[e + 1] - arc[e];
            for i in 0..=len {
                let a = at(arc[e] + i);
                let b = at(arc[mate] + len - i);
                sew(&mut self.body_slot, a, b);
            }
        }
        settle(&mut self.body_slot);

        // The rim that is left goes round the polygon: each stretch has
        // the share of the turn that its length on the body is of the
        // whole, and a sewn dart none (its mouth is one corner).
        let length = |e: usize| -> f64 {
            (arc[e]..arc[e + 1])
                .map(|k| positions[at(k)].distance(positions[at(k + 1)]))
                .sum()
        };
        let whole: f64 = (0..edges)
            .filter(|&e| self.mate[e] == NONE)
            .map(length)
            .sum();
        if !(whole > 0.0 && whole.is_finite()) {
            return Err(PlaceError::Mismatch);
        }
        self.turn.clear();
        self.turn.push(0.0);
        let mut along = 0.0;
        for e in 0..edges {
            if self.mate[e] == NONE {
                along += length(e);
            }
            self.turn.push(along / whole);
        }
        // The line closes on its start, to the bit.
        self.turn[edges] = 1.0;
        self.radius = whole / std::f64::consts::TAU;

        self.corners();

        let (rim, arc, positions) = (&self.body_rim, &self.body_arc, &self.body_at);
        let at = |k: u32| rim[k as usize % rim.len()] as usize;
        self.body_fixed.clear();
        self.body_fixed.resize(count, false);
        for e in (0..edges).filter(|&e| self.mate[e] == NONE) {
            let len: f64 = (arc[e]..arc[e + 1])
                .map(|k| positions[at(k)].distance(positions[at(k + 1)]))
                .sum();
            let mut along = 0.0;
            for k in arc[e]..arc[e + 1] {
                let v = at(k);
                let f = if len > 0.0 { along / len } else { 0.0 };
                self.plane[v] = rim_point(&self.turn, &self.corners, self.round, self.radius, e, f);
                self.body_fixed[v] = true;
                along += positions[v].distance(positions[at(k + 1)]);
            }
        }
        // What is given of a vertex is given of the one it is sewn to.
        for v in 0..count {
            let to = self.body_slot[v] as usize;
            if self.body_fixed[v] && to != v {
                self.plane[to] = self.plane[v];
                self.body_fixed[to] = true;
            }
        }

        // Inside, the harmonic map of the piece as it is on the body.
        let faces = &self.body_faces;
        self.solver.weigh(faces, &self.body_at);
        let steps = self.solver.solve(
            faces,
            &self.body_slot,
            &self.body_fixed,
            &self.body_uv,
            &mut self.plane,
        )?;
        for v in 0..count {
            self.plane[v] = self.plane[self.body_slot[v] as usize];
        }
        stats.plane_flipped = small(
            faces
                .iter()
                .filter(|tri| {
                    let [a, b, c] = tri.map(|v| self.plane[v as usize]);
                    (b - a).perp_dot(c - a) < 0.0
                })
                .count(),
        );
        Ok(steps)
    }

    /// Finds the corners of the polygon: the corners of the piece, where a
    /// stretch that is left ends and the next starts in another direction.
    /// Two stretches that run on (a waist divided by a node, or by the
    /// mouth of a sewn dart) are one side: a corner of the polygon where
    /// the piece has none is a place where both maps are singular, and the
    /// coarser of the two meshes does not follow (on the skirt of the
    /// dress, whose waist the darts of the bodice divide, triangles
    /// squashed to a thousandth).
    fn corners(&mut self) {
        let (rim, arc, uv) = (&self.body_rim, &self.body_arc, &self.body_uv);
        let stretches = self.mate.len();
        // A stretch that is left, and has a length (its share of the turn).
        let left = |e: usize| self.mate[e] == NONE && self.turn[e + 1] > self.turn[e];
        // The direction a stretch has over its last, or first,
        // `CORNER_SPAN_MM` of the flattening.
        let reach = |e: usize, back: bool| reach(rim, uv, arc[e]..arc[e + 1], back);
        self.corners.clear();
        for e in (0..stretches).filter(|&e| left(e)) {
            let mut before = (e + stretches - 1) % stretches;
            while !left(before) {
                before = (before + stretches - 1) % stretches;
            }
            let (arrives, leaves) = (reach(before, true), reach(e, false));
            let cos = arrives.dot(leaves) / (arrives.length() * leaves.length());
            // No direction (NaN) is a corner.
            if cos.is_nan() || cos <= CORNER_MAX_COS {
                self.corners.push(self.turn[e]);
            }
        }
        self.round = self.corners.len() < 3;
    }

    // -- The border ---------------------------------------------------------

    /// The vertices of the border: each at its fraction of the line of its
    /// stretch on the body. Those that are not on a sewn lip are given:
    /// their image is that fraction of the side of the polygon.
    #[allow(clippy::many_single_char_names)]
    fn border(&mut self, input: &PlaceInput<'_>, identity: bool) {
        let mesh = input.mesh;
        let half = mesh.mirrored_from as usize;
        let edges = mesh.edges as usize;
        let (rim, positions, normals) = (&self.body_rim, &self.body_at, &self.body_normal);
        self.point.clear();
        self.point.resize(half, DVec3::ZERO);
        self.normal.clear();
        self.normal.resize(half, DVec3::ZERO);
        self.fixed.clear();
        self.fixed.resize(half, false);
        self.hung.clear();
        self.hung.resize(half, false);
        let born = input.positions.len();
        for e in 0..edges {
            let (start, count) = (
                self.body_arc[e] as usize,
                (self.body_arc[e + 1] - self.body_arc[e]) as usize,
            );
            let vertex = |k: usize| rim[(start + k) % rim.len()] as usize;
            let len = lengths((0..=count).map(|k| positions[vertex(k)]), &mut self.cum);
            let sewn = self.mate[e] != NONE;
            let after_sewn = self.mate[(e + edges - 1) % edges] != NONE;
            let line = mesh.edge(e);
            let n = line.len() - 1;
            for (k, &v) in line[..n].iter().enumerate() {
                let v = v as usize;
                let (seg, t) = share(&self.cum, len, k, n);
                let (a, b) = (vertex(seg), vertex(seg + 1));
                self.point[v] = positions[a].lerp(positions[b], t);
                self.normal[v] = normals[a].lerp(normals[b], t);
                self.hung[v] = a >= born || b >= born;
                // The lips of a sewn dart are inside, and so is the corner
                // between two of them; its mouth is on the border.
                if !sewn || (k == 0 && !after_sewn) {
                    self.fixed[v] = true;
                    if !identity {
                        // The start of a lip is the mouth: the corner the
                        // dart has on the polygon.
                        let f = if sewn {
                            0.0
                        } else {
                            index_f64(k) / index_f64(n)
                        };
                        self.image[v] =
                            rim_point(&self.turn, &self.corners, self.round, self.radius, e, f);
                    }
                }
            }
        }
    }

    // -- φ ------------------------------------------------------------------

    /// The harmonic map of the mesh into the plane, the lips of the sewn
    /// darts one line of vertices. The steps of the solver.
    fn map(&mut self, input: &PlaceInput<'_>) -> Result<u32, PlaceError> {
        let mesh = input.mesh;
        let half = mesh.mirrored_from as usize;
        let triangles = &mesh.triangles[..mesh.first_half as usize];
        for e in 0..mesh.edges as usize {
            let mate = self.mate[e] as usize;
            if self.mate[e] == NONE || mate < e {
                continue;
            }
            let (one, other) = (mesh.edge(e), mesh.edge(mate));
            for (&a, &b) in one.iter().zip(other.iter().rev()) {
                sew(&mut self.slot, a as usize, b as usize);
            }
        }
        settle(&mut self.slot);
        for v in 0..half {
            let to = self.slot[v] as usize;
            if self.fixed[v] && to != v {
                self.image[to] = self.image[v];
                self.fixed[to] = true;
            }
        }
        self.solver.weigh(triangles, &mesh.rest[..half]);
        let steps = self.solver.solve(
            triangles,
            &self.slot,
            &self.fixed,
            &mesh.rest[..half],
            &mut self.image,
        )?;
        for v in 0..half {
            self.image[v] = self.image[self.slot[v] as usize];
        }
        Ok(steps)
    }

    // -- From the plane to the body -----------------------------------------

    /// Sorts the triangles of the piece, as they lie in the plane, into the
    /// cells of a grid.
    fn grid(&mut self) -> Grid {
        let plane = &self.plane;
        let faces = &self.body_faces;
        let (mut low, mut high) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for &q in plane {
            low = low.min(q);
            high = high.max(q);
        }
        // About one triangle to a cell, a few million cells at most.
        let size = (high - low).max(DVec2::splat(1e-9));
        let cell = (size.x * size.y / index_f64(faces.len().max(1)))
            .sqrt()
            .max(1e-6);
        let cols = float_index((size.x / cell).ceil()).clamp(1, 2048);
        let rows = float_index((size.y / cell).ceil()).clamp(1, 2048);
        let cell = (size.x / index_f64(cols)).max(size.y / index_f64(rows));
        let grid = Grid {
            low,
            cell,
            cols,
            rows,
        };
        let span = |tri: &[u32; 3]| {
            let p = tri.map(|v| plane[v as usize]);
            let (i0, j0) = grid.cell_of(p[0].min(p[1]).min(p[2]));
            let (i1, j1) = grid.cell_of(p[0].max(p[1]).max(p[2]));
            (i0..=i1, j0..=j1)
        };
        self.cell_at.clear();
        self.cell_at.resize(cols * rows + 1, 0);
        for tri in faces {
            let (is, js) = span(tri);
            for j in js {
                for i in is.clone() {
                    self.cell_at[j * cols + i + 1] += 1;
                }
            }
        }
        for c in 0..cols * rows {
            self.cell_at[c + 1] += self.cell_at[c];
        }
        // Filled from the end of each cell backwards, the faces in reverse:
        // each cell ends up with its faces in increasing order, and
        // `cell_at[c + 1]` with the start of cell `c`.
        self.cell_faces.clear();
        self.cell_faces
            .resize(self.cell_at[cols * rows] as usize, NONE);
        for (f, tri) in faces.iter().enumerate().rev() {
            let (is, js) = span(tri);
            for j in js {
                for i in is.clone() {
                    let end = &mut self.cell_at[j * cols + i + 1];
                    *end -= 1;
                    self.cell_faces[*end as usize] = small(f);
                }
            }
        }
        for c in 0..cols * rows {
            self.cell_at[c] = self.cell_at[c + 1];
        }
        self.cell_at[cols * rows] = small(self.cell_faces.len());
        grid
    }

    /// The vertices that are not given: each looked up in the triangles of
    /// the piece as they lie in the plane, and placed where the three
    /// corners of its triangle are on the body.
    #[allow(clippy::many_single_char_names)]
    fn inner(&mut self, input: &PlaceInput<'_>, grid: &Grid, stats: &mut PlaceStats) {
        let half = input.mesh.mirrored_from as usize;
        let plane = &self.plane;
        let faces = &self.body_faces;
        let (positions, normals) = (&self.body_at, &self.body_normal);
        let born = input.positions.len();
        for v in (0..half).filter(|&v| !self.fixed[self.slot[v] as usize]) {
            let q = self.image[v];
            let (i, j) = grid.cell_of(q);
            let cell = j * grid.cols + i;
            let found = self.cell_faces
                [self.cell_at[cell] as usize..self.cell_at[cell + 1] as usize]
                .iter()
                .find_map(|&f| {
                    let tri = faces[f as usize];
                    let [a, b, c] = tri.map(|w| plane[w as usize]);
                    let area = (b - a).perp_dot(c - a);
                    let (wb, wc) = (
                        (q - a).perp_dot(c - a) / area,
                        (b - a).perp_dot(q - a) / area,
                    );
                    let wa = 1.0 - wb - wc;
                    // A triangle without area gives NaN: never inside.
                    (wa >= -INSIDE_TOL && wb >= -INSIDE_TOL && wc >= -INSIDE_TOL)
                        .then_some((tri, [wa, wb, wc]))
                });
            let blend = |of: &[DVec3], tri: [u32; 3], w: [f64; 3]| {
                of[tri[0] as usize] * w[0] + of[tri[1] as usize] * w[1] + of[tri[2] as usize] * w[2]
            };
            if let Some((tri, w)) = found {
                self.point[v] = blend(positions, tri, w);
                self.normal[v] = blend(normals, tri, w);
                self.hung[v] = tri.iter().any(|&w| w as usize >= born);
            } else {
                // Outside the piece: the nearest point of its rim.
                stats.outside += 1;
                let rim = &self.body_rim;
                let mut best = (f64::INFINITY, 0, 0.0);
                for k in 0..rim.len() {
                    let (a, b) = (
                        plane[rim[k] as usize],
                        plane[rim[(k + 1) % rim.len()] as usize],
                    );
                    let along = b - a;
                    let len = along.length_squared();
                    let t = if len > 0.0 {
                        ((q - a).dot(along) / len).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let apart = q.distance_squared(a + along * t);
                    if apart < best.0 {
                        best = (apart, k, t);
                    }
                }
                let (a, b) = (rim[best.1] as usize, rim[(best.1 + 1) % rim.len()] as usize);
                self.point[v] = positions[a].lerp(positions[b], best.2);
                self.normal[v] = normals[a].lerp(normals[b], best.2);
                self.hung[v] = a >= born || b >= born;
            }
        }
    }

    /// The vertices on a hung hem, clear of the skin: a vertex is looked
    /// up between the rows and the rulings of its strip, which are clear,
    /// and the skin between them is not flat (the front of a thigh under
    /// a hem that hangs from the belly: up to 3 mm). One nearer than
    /// [`HANG_CLEAR_MM`] is moved up the slope of the collider to that;
    /// one that is then within [`HANG_NEAR_MM`] is set off along that
    /// slope. Before the metric is taken: the piece starts without strain
    /// where it ends up.
    fn clear(&mut self, skin: &dyn Collider) {
        for v in (0..self.point.len()).filter(|&v| self.hung[v]) {
            let mut near = None;
            for _ in 0..CLEAR_STEPS {
                let (far, slope) = skin.sample(self.point[v].as_vec3());
                let far = f64::from(far);
                if !(far < HANG_NEAR_MM && slope.is_finite()) {
                    near = None;
                    break;
                }
                near = Some(slope.as_dvec3());
                if far >= HANG_CLEAR_MM {
                    break;
                }
                self.point[v] += slope.as_dvec3() * (HANG_CLEAR_MM - far);
            }
            if let Some(slope) = near {
                self.normal[v] = slope;
            }
        }
    }

    /// The metric each triangle starts with, and how squashed the worst
    /// starts.
    #[allow(clippy::many_single_char_names)]
    fn metric(&self, input: &PlaceInput<'_>, out: &mut Placed, stats: &mut PlaceStats) {
        let mesh = input.mesh;
        let half = mesh.first_half as usize;
        for tri in &mesh.triangles[..half] {
            if stats.identity {
                out.metric0.push([1.0, 0.0, 1.0]);
                continue;
            }
            let [a, b, c] = tri.map(|v| v as usize);
            // The sides of the triangle in the cloth and on the body; the
            // derivative of its place along weft and warp is the latter
            // times the inverse of the former.
            let (e1, e2) = (
                mesh.fabric[b] - mesh.fabric[a],
                mesh.fabric[c] - mesh.fabric[a],
            );
            let (d1, d2) = (self.point[b] - self.point[a], self.point[c] - self.point[a]);
            let det = e1.perp_dot(e2);
            let along_u = (d1 * e2.y - d2 * e1.y) / det;
            let along_v = (d2 * e1.x - d1 * e2.x) / det;
            let (uu, uv, vv) = (
                along_u.length_squared(),
                along_u.dot(along_v),
                along_v.length_squared(),
            );
            // The factors of a length are the roots of the eigenvalues of
            // the metric, (tr ± √(tr² − 4 det)) / 2; that of an area the
            // root of its determinant.
            let (trace, gap) = (uu + vv, ((uu - vv) * (uu - vv) + 4.0 * uv * uv).sqrt());
            stats.area_min = stats.area_min.min((uu * vv - uv * uv).max(0.0).sqrt());
            stats.side_min = stats.side_min.min((0.5 * (trace - gap)).max(0.0).sqrt());
            stats.side_max = stats.side_max.max(f64::midpoint(trace, gap).sqrt());
            // The plane and the cloth are seen from the same side: a
            // triangle is turned over if it runs the other way round there.
            let [p, q, r] = [a, b, c].map(|v| self.image[v]);
            let area = (q - p).perp_dot(r - p);
            stats.flipped += u32::from(area.is_nan() || area <= 0.0);
            #[allow(clippy::cast_possible_truncation)]
            out.metric0.push([uu as f32, uv as f32, vv as f32]);
        }
        // The other half of a piece on the fold: the weft runs the other way.
        for t in 0..mesh.triangles.len() - half {
            let [uu, uv, vv] = out.metric0[t];
            // Taken from zero, not negated: the identity stays `(1, 0, 1)`
            // to the bit, with no minus before its zero.
            out.metric0.push([uu, 0.0 - uv, vv]);
        }
    }
}

// ---------------------------------------------------------------------------
// The harmonic map
// ---------------------------------------------------------------------------

/// Buffers of the conjugate gradients.
#[derive(Debug, Default)]
struct Solver {
    /// Per triangle: half the cotangent of each corner, the weight of the
    /// side across.
    cot: Vec<[f64; 3]>,
    /// Per unknown: the diagonal, the residual, the direction and the
    /// matrix times the direction.
    diagonal: Vec<f64>,
    residual: Vec<DVec2>,
    direction: Vec<DVec2>,
    product: Vec<DVec2>,
}

impl Solver {
    /// The weights of the triangles with their corners at `at`.
    fn weigh<P: Point>(&mut self, triangles: &[[u32; 3]], at: &[P]) {
        self.cot.clear();
        self.cot.extend(triangles.iter().map(|tri| {
            let p = tri.map(|v| at[v as usize]);
            let mut cot = [0.0; 3];
            for k in 0..3 {
                let (dot, cross) = p[k].corner(p[(k + 1) % 3], p[(k + 2) % 3]);
                // A triangle without area has no say.
                cot[k] = if cross > 0.0 { 0.5 * dot / cross } else { 0.0 };
            }
            if cot.iter().all(|c| c.is_finite()) {
                cot
            } else {
                [0.0; 3]
            }
        }));
    }

    /// Solves for the unknowns that are not given: each the mean of its
    /// neighbours with the weights of [`Solver::weigh`]. Vertex `v` is the
    /// unknown `slot[v]` (itself unless it is sewn to another); `fixed`
    /// says which are given, `x` holds their values and takes the others.
    /// Conjugate gradients with the diagonal as preconditioner, the two
    /// coordinates at once, from the affine map of `rest` that fits the
    /// given ones best. The steps taken.
    fn solve(
        &mut self,
        triangles: &[[u32; 3]],
        slot: &[u32],
        fixed: &[bool],
        rest: &[DVec2],
        x: &mut [DVec2],
    ) -> Result<u32, PlaceError> {
        let count = x.len();
        let free = |v: usize| slot[v] as usize == v && !fixed[v];
        self.diagonal.clear();
        self.diagonal.resize(count, 0.0);
        for (tri, cot) in triangles.iter().zip(&self.cot) {
            let [a, b, c] = tri.map(|v| slot[v as usize] as usize);
            self.diagonal[a] += cot[1] + cot[2];
            self.diagonal[b] += cot[2] + cot[0];
            self.diagonal[c] += cot[0] + cot[1];
        }
        let unknowns = (0..count).filter(|&v| free(v)).count();
        if unknowns == 0 {
            return Ok(0);
        }
        // A vertex with no weight at all (all its triangles without area)
        // stays where the first guess puts it.
        let free = |v: usize| free(v) && self.diagonal[v] > 0.0;

        let (linear, from, to) = affine(rest, x, slot, fixed);
        for v in (0..count).filter(|&v| slot[v] as usize == v && !fixed[v]) {
            let p = rest[v] - from;
            x[v] = to + linear[0] * p.x + linear[1] * p.y;
        }

        // r = −L x on the unknowns, and nothing elsewhere.
        apply(triangles, &self.cot, slot, x, &mut self.residual);
        let mut rz = DVec2::ZERO;
        self.direction.clear();
        for v in 0..count {
            let (r, z) = if free(v) {
                (-self.residual[v], -self.residual[v] / self.diagonal[v])
            } else {
                (DVec2::ZERO, DVec2::ZERO)
            };
            self.residual[v] = r;
            self.direction.push(z);
            rz += r * z;
        }
        let enough = SOLVE_TOL_MM * SOLVE_TOL_MM * index_f64(unknowns);
        // The steps grow as the square root of the unknowns on a mesh of
        // good triangles, and with the slivers of the piece on the body.
        let limit = 2000 + 40 * float_index(index_f64(unknowns).sqrt());
        let mut steps = 0;
        while rz.max_element() > enough {
            if steps == limit {
                return Err(PlaceError::NotSolved);
            }
            steps += 1;
            apply(
                triangles,
                &self.cot,
                slot,
                &self.direction,
                &mut self.product,
            );
            let mut pq = DVec2::ZERO;
            for v in 0..count {
                if !free(v) {
                    self.product[v] = DVec2::ZERO;
                }
                pq += self.direction[v] * self.product[v];
            }
            // A coordinate that has settled stays: its step is nothing.
            let alpha = ratio(rz, pq);
            let mut next = DVec2::ZERO;
            for (v, x) in x.iter_mut().enumerate() {
                if free(v) {
                    *x += alpha * self.direction[v];
                    let r = self.residual[v] - alpha * self.product[v];
                    self.residual[v] = r;
                    next += r * r / self.diagonal[v];
                }
            }
            let beta = ratio(next, rz);
            for v in 0..count {
                if free(v) {
                    self.direction[v] =
                        self.residual[v] / self.diagonal[v] + beta * self.direction[v];
                }
            }
            rz = next;
        }
        if x.iter().all(|p| p.is_finite()) {
            Ok(small(steps))
        } else {
            Err(PlaceError::NotSolved)
        }
    }
}

/// The matrix of the cotangents times `x`: per unknown, the sum over its
/// neighbours of the weight of the side times the difference.
fn apply(
    triangles: &[[u32; 3]],
    cot: &[[f64; 3]],
    slot: &[u32],
    x: &[DVec2],
    out: &mut Vec<DVec2>,
) {
    out.clear();
    out.resize(x.len(), DVec2::ZERO);
    for (tri, cot) in triangles.iter().zip(cot) {
        let [a, b, c] = tri.map(|v| slot[v as usize] as usize);
        let (bc, ca, ab) = (
            cot[0] * (x[b] - x[c]),
            cot[1] * (x[c] - x[a]),
            cot[2] * (x[a] - x[b]),
        );
        out[a] += ab - ca;
        out[b] += bc - ab;
        out[c] += ca - bc;
    }
}

/// The affine map that takes the given unknowns from where they are in
/// `rest` to their values, by least squares: its two columns, and a point
/// with its image.
fn affine(rest: &[DVec2], x: &[DVec2], slot: &[u32], fixed: &[bool]) -> ([DVec2; 2], DVec2, DVec2) {
    let given = || (0..rest.len()).filter(|&v| slot[v] as usize == v && fixed[v]);
    let (mut from, mut to, mut count) = (DVec2::ZERO, DVec2::ZERO, 0.0);
    for v in given() {
        from += rest[v];
        to += x[v];
        count += 1.0;
    }
    if count == 0.0 {
        return ([DVec2::X, DVec2::Y], DVec2::ZERO, DVec2::ZERO);
    }
    from /= count;
    to /= count;
    // Normal equations: (Σ p pᵀ) Aᵀ = Σ p qᵀ.
    let (mut xx, mut xy, mut yy) = (0.0, 0.0, 0.0);
    let (mut qx, mut qy) = (DVec2::ZERO, DVec2::ZERO);
    for v in given() {
        let (p, q) = (rest[v] - from, x[v] - to);
        xx += p.x * p.x;
        xy += p.x * p.y;
        yy += p.y * p.y;
        qx += q * p.x;
        qy += q * p.y;
    }
    let det = xx * yy - xy * xy;
    let columns = [(qx * yy - qy * xy) / det, (qy * xx - qx * xy) / det];
    if columns.iter().all(|c| c.is_finite()) {
        (columns, from, to)
    } else {
        ([DVec2::X, DVec2::Y], from, to)
    }
}

/// Sews `a` and `b`: both become the smallest of the vertices either is
/// sewn to.
fn sew(slot: &mut [u32], a: usize, b: usize) {
    let root = |slot: &[u32], mut v: usize| {
        while slot[v] as usize != v {
            v = slot[v] as usize;
        }
        v
    };
    let (a, b) = (root(slot, a), root(slot, b));
    slot[a.max(b)] = small(a.min(b));
}

/// After [`sew`]: every vertex names the smallest it is sewn to.
fn settle(slot: &mut [u32]) {
    for v in 0..slot.len() {
        // The smaller vertices are settled already.
        slot[v] = slot[slot[v] as usize];
    }
}

// ---------------------------------------------------------------------------
// The steps that need no buffer
// ---------------------------------------------------------------------------

/// Whether the parts of the input belong together.
fn check(input: &PlaceInput<'_>) -> Result<(), PlaceError> {
    let (mesh, piece) = (input.mesh, input.piece);
    let vertices = piece.points.len();
    let edges = mesh.edges as usize;
    let half = mesh.mirrored_from as usize;
    let folded = mesh.is_unfolded();
    let sizes = edges > 0
        && input.outline.edges.len() == edges
        && input.base.edges.len() == edges
        && piece.rim_arcs.len() == edges
        && input.flat.uv.len() == vertices
        && input.positions.len() == vertices
        && input.normals.len() == vertices
        && half > 0
        && half <= mesh.rest.len()
        && mesh.fabric.len() == mesh.rest.len()
        && mesh.first_half as usize <= mesh.triangles.len()
        && (!folded || mesh.mirror.len() == mesh.rest.len())
        && (folded || half == mesh.rest.len())
        && !piece.rim.is_empty()
        && input.base.rim_at.len() == input.base.points.len();
    if !sizes {
        return Err(PlaceError::Mismatch);
    }
    let in_mesh = mesh.triangles[..mesh.first_half as usize]
        .iter()
        .flatten()
        .all(|&v| (v as usize) < half)
        && (0..edges).all(|e| {
            let line = mesh.edge(e);
            line.len() >= 2 && line.iter().all(|&v| (v as usize) < half)
        });
    let in_piece = piece.rim.iter().all(|&v| (v as usize) < vertices)
        && piece
            .topo
            .triangles()
            .iter()
            .flatten()
            .all(|&v| (v as usize) < vertices)
        && piece
            .rim_arcs
            .iter()
            .all(|arc| arc.rim.start < arc.rim.end && arc.rim.end as usize <= piece.rim.len());
    let stretches = (0..edges)
        .all(|e| input.outline.edge_points(e).len() >= 2 && input.base.edge_points(e).len() >= 2);
    // The image of a vertex of the other half is in the traced one.
    let halves = !folded
        || (mesh.mirror[..half]
            .iter()
            .all(|&v| (v as usize) < mesh.rest.len())
            && mesh.mirror[half..].iter().all(|&v| (v as usize) < half));
    if !(in_mesh && in_piece && stretches && halves) {
        return Err(PlaceError::Mismatch);
    }
    let finite = input.flat.uv.iter().all(|q| q.is_finite())
        && input.positions.iter().all(|p| p.is_finite())
        && input.normals.iter().all(|n| n.is_finite())
        && input.base.points.iter().all(|p| p.is_finite())
        && mesh.rest.iter().all(|p| p.is_finite())
        && input.offset_mm.is_finite();
    if !finite {
        return Err(PlaceError::NotFinite);
    }
    Ok(())
}

/// Finds the frame of the base outline in the flattening: the rotation
/// with a flip and the shift that take the vertices of the rim onto the
/// points of the outline, by least squares.
fn frame(input: &PlaceInput<'_>) -> Result<Frame, PlaceError> {
    let (base, piece, uv) = (input.base, input.piece, &input.flat.uv);
    let count = base.points.len().saturating_sub(1);
    if count < 2 {
        return Err(PlaceError::Mismatch);
    }
    let on_rim = |k: usize| uv[piece.rim[base.rim_at[k] as usize % piece.rim.len()] as usize];
    let (mut mean_q, mut mean_p) = (DVec2::ZERO, DVec2::ZERO);
    for k in 0..count {
        mean_q += on_rim(k);
        mean_p += base.points[k];
    }
    mean_q /= index_f64(count);
    mean_p /= index_f64(count);
    // p = (a x + b y, b x − a y): linear in a and b.
    let (mut a, mut b, mut spread) = (0.0, 0.0, 0.0);
    for k in 0..count {
        let (q, p) = (on_rim(k) - mean_q, base.points[k] - mean_p);
        a += q.x * p.x - q.y * p.y;
        b += q.y * p.x + q.x * p.y;
        spread += q.length_squared();
    }
    let scale = a.hypot(b);
    if !(spread > 0.0 && scale > 0.0) || (scale / spread - 1.0).abs() > 1e-3 {
        return Err(PlaceError::Frame);
    }
    let mut frame = Frame {
        a: a / scale,
        b: b / scale,
        shift: DVec2::ZERO,
    };
    frame.shift = mean_p - frame.turn(mean_q);
    let off = (0..count)
        .map(|k| (frame.turn(on_rim(k)) + frame.shift).distance(base.points[k]))
        .fold(0.0, f64::max);
    if off.is_nan() || off > FRAME_TOL_MM {
        return Err(PlaceError::Frame);
    }
    Ok(frame)
}

/// Writes the positions: each vertex of the half on the surface and
/// [`PlaceInput::offset_mm`] outside it (less where that would take it
/// across the middle of the body: see the module docs), the vertices on
/// the fold on the middle plane, the other half mirrored. `apart` is left
/// with how far each vertex was set off, for [`part_piece`].
fn write(
    input: &PlaceInput<'_>,
    skin: Option<&dyn Collider>,
    point: &[DVec3],
    normal: &[DVec3],
    apart: &mut Apart,
    out: &mut Placed,
    stats: &mut PlaceStats,
) -> Result<(), PlaceError> {
    let mesh = input.mesh;
    let half = mesh.mirrored_from as usize;
    let folded = mesh.is_unfolded();
    let on_fold = |v: usize| folded && mesh.mirror[v] as usize == v;
    apart.reach.clear();
    for v in 0..half {
        let unit = normal[v] / normal[v].length();
        // Not across the middle of the body: see the module docs. `towards` is how fast
        // the offset takes the vertex to the plane `x = 0`; a vertex on the plane, or one
        // that moves away from it, keeps the whole offset, to the bit.
        let (side, towards) = (point[v].x.abs(), -unit.x * point[v].x.signum());
        let mut reach = input.offset_mm;
        if side > MIDDLE_TOL_MM && towards > 0.0 {
            let most = (1.0 - MIDDLE_KEEP) * side / towards;
            if most < reach {
                reach = most;
                stats.middle_held += 1;
            }
        }
        let mut at = set_off(input, skin, point[v], unit, reach);
        if !at.is_finite() {
            return Err(PlaceError::NotFinite);
        }
        if on_fold(v) {
            stats.fold_off_mm = stats.fold_off_mm.max(at.x.abs());
            at.x = 0.0;
        }
        apart.reach.push(reach);
        out.positions.push(at.as_vec3().to_array());
    }
    mirror_half(mesh, out);
    Ok(())
}

/// The other half of a piece on the fold: the mirror image of the traced one.
fn mirror_half(mesh: &SimMesh, out: &mut Placed) {
    let half = mesh.mirrored_from as usize;
    out.positions.truncate(half);
    for v in half..mesh.rest.len() {
        let [x, y, z] = out.positions[mesh.mirror[v] as usize];
        out.positions.push([-x, y, z]);
    }
}

/// What [`part_piece`] found and left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Parted {
    /// Pairs of triangles of the piece that crossed in the pose it was given.
    pub before: u32,
    /// Pairs that cross in the pose it leaves.
    pub left: u32,
    /// Vertices of the traced half set off by less than they were.
    pub moved: u32,
    /// Whether the pose it leaves was counted and no two triangles of the piece without a
    /// vertex in common cross in it: `left` is zero, and nothing was left out of it for
    /// having two corners at the same place either. A garment of such pieces crosses
    /// itself only between two pieces ([`crate::cross::crossings_apart`]).
    pub clear: bool,
}

/// Takes the pose of a piece out of itself: see "A piece does not start across itself" in
/// the [module docs](self). `out` is the pose [`place_piece`] or [`place_piece_on`] has
/// **just** written for this `input` with this `ws` and this `skin`: the workspace still
/// has where each vertex is on the body. Anything else (another piece placed since, a pose
/// of another size) is left as it is, with `before` and `left` both zero.
///
/// A pose that does not cross itself costs one count ([`crate::cross`]) and keeps its
/// bytes. Never panics; does not allocate once `ws` has grown to the size of the piece.
/// The same pose gives the same bytes.
pub fn part_piece(
    input: &PlaceInput<'_>,
    skin: Option<&dyn Collider>,
    ws: &mut PlaceWorkspace,
    out: &mut Placed,
) -> Parted {
    let mesh = input.mesh;
    let half = mesh.mirrored_from as usize;
    let (point, normal, apart) = (&ws.point, &ws.normal, &mut ws.apart);
    let fits = out.positions.len() == mesh.rest.len()
        && apart.reach.len() == half
        && point.len() >= half
        && normal.len() >= half
        && half <= mesh.rest.len()
        && (half == mesh.rest.len() || mesh.mirror.len() == mesh.rest.len());
    if !fits {
        return Parted::default();
    }
    let folded = mesh.is_unfolded();
    let on_fold = |v: usize| folded && mesh.mirror[v] as usize == v;
    let (mut least, met) = apart.count(mesh, &out.positions);
    let mut parted = Parted {
        before: least,
        left: least,
        moved: 0,
        clear: met == 0,
    };
    if least == 0 {
        return parted;
    }
    apart.best.clear();
    apart.best.extend_from_slice(&out.positions);
    apart.held.clear();
    apart.held.resize(half, false);
    let mut now = least;
    for round in 1..=APART_ROUNDS {
        for v in 0..half {
            if !apart.caught[v] {
                continue;
            }
            let less = if round == APART_ROUNDS {
                0.0
            } else {
                apart.reach[v] * 0.5
            };
            apart.reach[v] = less;
            apart.held[v] = true;
            let unit = normal[v] / normal[v].length();
            let mut at = set_off(input, skin, point[v], unit, less);
            if on_fold(v) {
                at.x = 0.0;
            }
            if at.is_finite() {
                out.positions[v] = at.as_vec3().to_array();
            }
        }
        mirror_half(mesh, out);
        let met;
        (now, met) = apart.count(mesh, &out.positions);
        if now < least {
            least = now;
            parted.clear = met == 0;
            apart.best.clear();
            apart.best.extend_from_slice(&out.positions);
            parted.moved =
                u32::try_from(apart.held.iter().filter(|&&h| h).count()).unwrap_or(u32::MAX);
        }
        if now == 0 {
            break;
        }
    }
    if now != least {
        out.positions.clear();
        out.positions.extend_from_slice(&apart.best);
    }
    // What is in the workspace is no longer the pose of `out` for another call.
    apart.reach.clear();
    parted.left = least;
    parted
}

/// Where the vertex of the traced half at `point` of the surface starts,
/// set off by `reach` mm along `unit` and then clear of the skin.
fn set_off(
    input: &PlaceInput<'_>,
    skin: Option<&dyn Collider>,
    point: DVec3,
    unit: DVec3,
    reach: f64,
) -> DVec3 {
    // No vertex starts under the skin, nor nearer to it than the offset
    // leaves it or than a hung hem keeps.
    let clear = input.offset_mm.clamp(0.0, HANG_CLEAR_MM);
    let mut at = point + unit * reach;
    if !at.is_finite() {
        return at;
    }
    if let Some(skin) = skin {
        // The working surface is the form with its ease, and at the
        // armpit that is under the skin by more than the offset.
        for _ in 0..CLEAR_STEPS {
            let (far, slope) = skin.sample(at.as_vec3());
            let far = f64::from(far);
            if !(far < clear && slope.is_finite()) {
                break;
            }
            at += slope.as_dvec3() * (clear - far);
        }
    }
    at
}

impl Apart {
    /// The pairs of triangles of `mesh` that cross at `positions`, not
    /// counting two with a corner at the same place (the two lips of a
    /// dart start on each other); `caught` says the vertices of the
    /// traced half whose triangles, or their mirror images, are among them.
    /// And the pairs met, those left out too.
    fn count(&mut self, mesh: &SimMesh, positions: &[[f32; 3]]) -> (u32, u32) {
        let half = mesh.mirrored_from as usize;
        self.caught.clear();
        self.caught.resize(half, false);
        self.at.clear();
        self.at
            .extend(positions.iter().map(|&[x, y, z]| [x, y, z, 0.0]));
        self.indices.clear();
        self.indices
            .extend_from_slice(mesh.triangles.as_flattened());
        let (at, indices, caught) = (&self.at, &self.indices, &mut self.caught);
        let corners = |t: u32| [0, 1, 2].map(|k| indices[3 * t as usize + k]);
        let place = |v: u32| at[v as usize].map(f32::to_bits);
        let (mut pairs, mut met) = (0, 0_u32);
        crossings_each(at, indices, &[], &mut self.cross, |t, u| {
            met += 1;
            let (a, b) = (corners(t), corners(u));
            if a.iter().any(|&i| b.iter().any(|&j| place(i) == place(j))) {
                return;
            }
            pairs += 1;
            for v in a.into_iter().chain(b) {
                let v = v as usize;
                caught[if v < half { v } else { mesh.mirror[v] as usize }] = true;
            }
        });
        (pairs, met)
    }
}

/// The point of the common plane at the fraction `f` of the stretch `e`:
/// on the side of the polygon the stretch is part of, at its share of it
/// (on the circle itself, for a piece with fewer than three corners: its
/// polygon would have no inside). `turn` has the fraction of the turn at
/// which every stretch starts, `corners` those at which the polygon has a
/// corner.
fn rim_point(turn: &[f64], corners: &[f64], round: bool, radius: f64, e: usize, f: f64) -> DVec2 {
    let at = turn[e] + f * (turn[e + 1] - turn[e]);
    if round {
        return on_circle(at) * radius;
    }
    // The side of the polygon the stretch is on: from the last corner at
    // or before its start to the first at or after its end, round the
    // turn.
    let after = corners.partition_point(|&c| c <= turn[e]);
    let from = if after == 0 {
        corners[corners.len() - 1] - 1.0
    } else {
        corners[after - 1]
    };
    let next = corners.partition_point(|&c| c < turn[e + 1]);
    let to = if next == corners.len() {
        corners[0] + 1.0
    } else {
        corners[next]
    };
    let share = if to > from {
        (at - from) / (to - from)
    } else {
        0.0
    };
    (on_circle(from) * radius).lerp(on_circle(to) * radius, share)
}

/// The direction a stretch of a rim has in the flattening over its last
/// (`back`) or first [`CORNER_SPAN_MM`]: the stretch is the edges `edges`
/// of `rim`, edge `k` from vertex `k` to the next, round the rim.
fn reach(rim: &[u32], uv: &[DVec2], edges: std::ops::Range<u32>, back: bool) -> DVec2 {
    let at = |k: u32| rim[k as usize % rim.len()] as usize;
    let corner = if back { at(edges.end) } else { at(edges.start) };
    let mut far = corner;
    for step in 0..edges.end - edges.start {
        far = if back {
            at(edges.end - 1 - step)
        } else {
            at(edges.start + 1 + step)
        };
        if uv[far].distance(uv[corner]) >= CORNER_SPAN_MM {
            break;
        }
    }
    if back {
        uv[corner] - uv[far]
    } else {
        uv[far] - uv[corner]
    }
}

/// The point of the unit circle at the fraction `t` of the turn,
/// counter-clockwise from `(1, 0)`: in each quarter, the point of the
/// chord of the quarter at that share of it, pushed out to the circle. No
/// trigonometry (the same bits on every target), not even in angle, and
/// the same at `t` and half a turn later, negated: four stretches that
/// are equal two by two get the corners of a rectangle.
#[allow(clippy::many_single_char_names)]
fn on_circle(t: f64) -> DVec2 {
    let quarters = (t - t.floor()) * 4.0;
    let quarter = quarters.floor();
    let b = quarters - quarter;
    let a = 1.0 - b;
    let out = (a * a + b * b).sqrt();
    let (x, y) = (a / out, b / out);
    match float_index(quarter) % 4 {
        0 => DVec2::new(x, y),
        1 => DVec2::new(-y, x),
        2 => DVec2::new(-x, -y),
        _ => DVec2::new(y, -x),
    }
}

/// `a / b` coordinate by coordinate; nothing where `b` is nothing.
fn ratio(a: DVec2, b: DVec2) -> DVec2 {
    let one = |a: f64, b: f64| if b > 0.0 { a / b } else { 0.0 };
    DVec2::new(one(a.x, b.x), one(a.y, b.y))
}

/// Writes into `cum` the length of the line through `points` up to each
/// of them, and returns the whole.
fn lengths<P: Point>(points: impl Iterator<Item = P>, cum: &mut Vec<f64>) -> f64 {
    cum.clear();
    let mut len = 0.0;
    let mut last: Option<P> = None;
    for p in points {
        if let Some(q) = last {
            len += q.to(p);
        }
        cum.push(len);
        last = Some(p);
    }
    len
}

/// Where the fraction `k / n` of a line of length `len` is, given the
/// lengths up to its points (at least two): the segment and the share of
/// it.
fn share(cum: &[f64], len: f64, k: usize, n: usize) -> (usize, f64) {
    let target = len * (index_f64(k) / index_f64(n));
    let mut seg = cum.partition_point(|&c| c <= target).saturating_sub(1);
    seg = seg.min(cum.len() - 2);
    let span = cum[seg + 1] - cum[seg];
    let t = if span > 0.0 {
        ((target - cum[seg]) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (seg, t)
}

/// A point of the table or of the body.
trait Point: Copy {
    /// The distance to `other`.
    fn to(self, other: Self) -> f64;
    /// Of the corner at this point between the sides to `a` and to `b`:
    /// the dot product of the two sides and the length of their cross
    /// product (the cosine and the sine of the corner, times the same).
    fn corner(self, a: Self, b: Self) -> (f64, f64);
}

impl Point for DVec2 {
    fn to(self, other: Self) -> f64 {
        self.distance(other)
    }

    fn corner(self, a: Self, b: Self) -> (f64, f64) {
        (
            (a - self).dot(b - self),
            (a - self).perp_dot(b - self).abs(),
        )
    }
}

impl Point for DVec3 {
    fn to(self, other: Self) -> f64 {
        self.distance(other)
    }

    fn corner(self, a: Self, b: Self) -> (f64, f64) {
        (
            (a - self).dot(b - self),
            (a - self).cross(b - self).length(),
        )
    }
}

/// An index, `usize` to `u32`: the sizes are those of a mesh.
#[allow(clippy::cast_possible_truncation)]
fn small(k: usize) -> u32 {
    k as u32
}

/// An index as a number: exact, an index is far below 2⁵³.
#[allow(clippy::cast_precision_loss)]
fn index_f64(k: usize) -> f64 {
    k as f64
}

/// A whole, non-negative number as an index.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn float_index(x: f64) -> usize {
    x.max(0.0) as usize
}
