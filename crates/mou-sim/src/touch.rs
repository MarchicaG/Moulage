//! Cloth against cloth on the CPU: the oracle of the self-collision of a garment of one
//! layer (AC-T02; AC-D1 … AC-D7). As [`crate::cpu`] is for the passes of today, this is the
//! specification the shaders `near.wgsl` and `touch.wgsl` are checked against: everything is
//! `f32`, in the order a shader computes it. It lives in the tests and in the probes.
//!
//! # The contact (AC-D1)
//!
//! Every vertex is a point against the triangles near it. For a point `p` and a triangle
//! `a b c`, `q` is the closest point of the triangle (Ericson 2005, "Real-time collision
//! detection", §5.1.5), `β` its barycentric coordinates, `n` the unit normal
//! `(b − a) × (c − a)`, and the constraint is that the point stays one thickness `h` away:
//!
//! - on its side of the triangle, `C = |p − q| − h ≥ 0`, pushed along `(p − q) / |p − q|`:
//!   the true distance, so the border of a triangle is round and two triangles side by
//!   side push as one surface;
//! - gone through it (see "The side"), `C = s·(p − a)·n − h ≥ 0`, pushed along `s·n`, with
//!   `s = ±1` the side it is remembered on: back to where it came from.
//!
//! One XPBD iteration from a zero multiplier, with no compliance, on the four vertices
//! (`∇_p C = m`, `∇_i C = −β_i·m`, `m` the direction above): the multiplier is
//! `−C / (w_p + Σ β_i²·w_i)`, and **only the point moves**, by its share
//! `w_p / (w_p + Σ β_i²·w_i)` of the depth `−C`. The triangle gets its part from its own
//! vertices, which are points against the triangles of the other sheet in their turn. When
//! they are, the two sheets together part by 1 to 1.5 times the depth (shares of ½ at a
//! corner to ¾ at the centroid, twice): more than the depth, never less. When they are
//! not (a lone corner on the middle of a triangle), only the corner gives way: the
//! momentum is not kept. That is variant V1 of the plan, and what [`touch`] does.
//!
//! **What V1 costs** (measured, `tests/cpu_touch.rs` and the note of AC-T02). A sheet that
//! gets no reaction is, for the other, a wall that moves and cannot be pushed: two sheets
//! that are both free and lean on each other (the two pages of the "book" of the tests,
//! hanging from their tops) keep each other moving for ever, 8 to 10 mm/s on average
//! after 20 s, where without the contact they are under 1 mm/s in 8 s. Against the floor,
//! or against a sheet that is held, V1 rests. Variant V2 ([`TouchTuning::reaction`]) gives
//! the triangle its part, `−β_i·w_i / (w_p + Σ β_j²·w_j)` of the same correction on each
//! corner: the book is at 1 mm/s in 5 s and stays there. It is a scatter (atomics on the
//! GPU). AC-T03 chooses on the garment.
//!
//! **Friction** (AC-D3) is Coulomb on positions, as in [`crate::cpu::collide`] (Macklin et
//! al. 2014, "Unified particle physics", eq. 24), on the displacement of the substep of the
//! point against that of the contact point, `disp_p − Σ β_i·disp_i`: of its part across
//! `m` the contact takes away at most `μ·depth`, and the point moves by its share of that
//! too. Against a pinned sheet the share is 1 and this is the friction of the skin: on a
//! slope the cloth holds exactly when `tan θ ≤ μ`.
//!
//! **Gather** (Jacobi). A pass reads the positions and the displacements of before it and
//! writes one correction per vertex into `delta`, which is then added as after any gather:
//! on the GPU `touch.wgsl`, then `apply.wgsl`. The correction of a vertex is the **mean**
//! of those of its contacts that are violated (constraint averaging, Macklin et al. 2014,
//! §4.2): a vertex over a lattice point of a flat sheet touches six triangles with the
//! same answer, and a sum would push it six times too far. Between two walls the mean
//! halves each push and the vertex gets there over the substeps.
//!
//! # The side (AC-D2, and what it had to become)
//!
//! Bit 31 of an entry of the list ([`TOUCH_BACK`]) says on which side of its triangle the
//! vertex is. It is the sign of `(p − a)·n` taken when the pair enters the list, from afar,
//! and the pass believes it against what it sees: a vertex found on the other side of a
//! triangle it is over has gone through, and is pushed back.
//!
//! The plane of a triangle is not the surface, though. A vertex lying on a triangle next to
//! a ridge is in front of the cloth and **behind the plane** of the triangle beyond the
//! ridge (at 2 mm of height, past `2 / tan φ` mm from a ridge that turns by `φ`: 11 mm for
//! 10°). Its bit for that triangle, taken from where it is, says "behind"; kept for ever, as
//! AC-D2 was written, it would push the vertex through the cloth the day it slides over the
//! ridge. So the side is remembered only where it means something:
//!
//! - while the vertex is **over** the triangle (the closest point is inside it, not on its
//!   border), or closer to its border than [`TOUCH_KEEP`] thicknesses, the bit is kept;
//! - while it is **beside** it, the bit follows the vertex: it is taken again in every
//!   substep, by [`touch`], which is why the pass writes the list. A vertex enters the prism
//!   over a triangle through its walls, and the sign it has there is the true one.
//!
//! This holds as long as a vertex moves much less than a thickness in a substep (2 mm in
//! 1/1800 s is 3.6 m/s). A vertex resting on a border stays `h` from it, well outside the
//! band of [`TOUCH_KEEP`]; one found inside that band on the wrong side has gone through
//! the cloth by an edge, and is treated as one that went through the triangle.
//!
//! **A vertex that has gone through is brought back first.** If any contact of a vertex is
//! on the wrong side, only those contacts push it (their mean) and no bit of the vertex is
//! taken again in that substep: next to the triangle it went through, it is behind the
//! planes of the neighbours too, and their borders would push it further in and learn the
//! wrong side.
//!
//! **No untangling** (AC-D2): a pair that enters the list already crossed is remembered
//! crossed, until the garment is put on again.
//!
//! # The list (AC-D5, AC-D6, AC-D7)
//!
//! [`Near`] has [`TOUCH_SLOTS`] entries per vertex: the triangles closer than
//! [`TouchUniforms::reach`], the nearest first, ties by index; [`TOUCH_NONE`] after the
//! last. [`refresh`] makes it again, keeping the bits as above. A pinned vertex has an
//! empty row (nothing moves it), a flat triangle ([`TOUCH_FLAT`]) is in no row, and the
//! triangles of [`skip_rows`] are never in the row of their vertex (AC-D4).
//!
//! **Broad phase.** Every triangle is in the cell of its centroid, cells of side
//! [`TouchUniforms::cell`]; a vertex looks in the 27 cells round its own. The cells are kept
//! in a hash table of `mask + 1` buckets (Teschner et al. 2003, "Optimized spatial hashing
//! for collision detection of deformable objects"), and an item of a bucket is taken only if
//! its own cell is the one looked for: two cells in one bucket then cost time and change
//! nothing, and no triangle is seen twice. So the rows do not depend on the table, nor on
//! the hash, nor on the order inside a bucket: the GPU may use any. They are **all** the
//! triangles within reach as long as no triangle is larger than the cell allows: the
//! distance from the centroid to a corner at most `cell − reach` (`cell` is `reach` plus
//! [`TOUCH_CELL_SLACK`] times the largest on the paper, [`TouchUniforms::new`]). A triangle
//! stretched beyond that can be missed.
//!
//! # Edge on edge (variant V3 of the plan, [`TouchTuning::edges`])
//!
//! Two sheets that meet at an angle can pass through each other with no vertex of one ever
//! within a thickness of a triangle of the other: an edge goes through an edge (risk R2 of
//! the plan; on the garments most of the pairs left crossed by V1 and V2 are of this kind,
//! AC-T03). The contact of a point and a triangle and that of two edges are the two ways
//! two triangles can touch (Bridson, Fedkiw and Anderson 2002, "Robust treatment of
//! collisions, contact and friction for cloth animation", §6), and V3 adds the second.
//!
//! For the edges `a b` and `c d`, with `u = b − a`, `v = d − c`, `r = a − c` and
//! `n = u × v`, the two lines are closest at `P = a + s·u` and `Q = c + t·v` with
//! `s = −(r × v)·n / |n|²`, `t = −(r × u)·n / |n|²` (cross `r + s·u − t·v ∥ n` with `v` and
//! with `u`), and `P − Q = (r·n̂)·n̂`. The pair is **across** when both points are inside
//! their edges, `0 < s, t < 1`, and the edges are not side by side (the sine of their
//! angle over [`EDGE_ACROSS`]). Only then is it a contact: `C = σ·(P − Q)·n̂ − h ≥ 0`, with
//! `σ = ±1` the side remembered, solved as above on the four ends with the gradients
//! `σ·n̂` times `1 − s`, `s`, `−(1 − t)`, `−t`: each end moves by its `gradient · w` over
//! `Σ gradient²·w` of the depth, the friction on `disp_P − disp_Q` the same way. A pair
//! that is not across is closest at an end of one of the edges, and that is a point
//! against a triangle: the contact above has it.
//!
//! **The side of an edge** is the sign of `r·n`, bit 31 of the entry as for a triangle, and
//! it is kept and followed by the same rule: kept while the pair is across (a pair found
//! across on the other side has gone through, and is pushed back along `σ·n̂`), taken
//! again in every substep while it is not. The sign of `r·n` turns also when the two edges
//! pass through parallel without touching, which is why edges side by side are never
//! across: the band of [`EDGE_ACROSS`] is wide against what an edge turns in a substep, so
//! the sign a pair leaves it with is the one of the side it leaves it on.
//!
//! **The list of an edge** is made by [`refresh`] once [`Near::watch_edges`] has been
//! called: [`TOUCH_SLOTS`] entries per edge, the nearest edges of a higher index closer
//! than the reach (segment to segment, Ericson §5.1.9), so that a pair is in one row. The
//! exclusions are those of AC-D4 read on the ends: never two edges with an end of one in
//! the welded class of an end of the other or within `rings` rings of it ([`ring_rows`]).
//! [`EDGE_RINGS`] is 0, the edges that share a vertex of the sewn garment (as in Bridson
//! et al.), and not the ring of the vertices: with one ring the edges of triangles two
//! apart are left out, which is where a flared skirt folds through itself next to a seam
//! (measured on the garments, AC-T03). Two edges that share a vertex are never across
//! anyway, but for the last bit. The broad phase is a table of its own on the middles of
//! the edges, with a cell of the reach plus [`TOUCH_CELL_SLACK`] times the longest edge on
//! the paper. The corrections of the four ends are summed per vertex with the reactions
//! of V2, in the order of the edges and of their rows, and enter the mean of the vertex:
//! a scatter, as V2.
//!
//! # Static friction ([`TouchTuning::stick`])
//!
//! As specified the friction takes away at most `μ·depth` of the sliding of a substep, and
//! two layers that only lean on each other have no depth: nothing holds them (risk R3 of
//! the plan: the contacts keep the garment awake). With the lever the bound is
//! `μ·(depth + stick·g·dt²)`: the contact holds as if the cloth were pressed by `stick`
//! times its own weight besides what presses it (Coulomb with adhesion), which stops a
//! sliding of `μ·stick·g·dt` mm/s in a substep (2.2 mm/s at 30 substeps for `μ` 0.4 and a
//! `stick` of 1), and holds a sheet on a slope up to `tan(θ/2) = μ` for a `stick` of 1. It
//! acts on every contact closer than the thickness plus [`TOUCH_STICK_BAND`] of it, pushed
//! or not: one that only touches gets the friction and no push. What pushes a vertex comes
//! first: the contacts that only touch hold it (their mean) where nothing pushes it, so
//! that they do not water down a push, nor the friction of a contact that is pressed.
//!
//! # The levers of AC-T03c
//!
//! Four more options of [`TouchTuning`], measured by the third probe (the note, "Da
//! AC-T03c"); off, nothing here runs.
//!
//! - **A welded class is one point** (L3, [`TouchTuning::welded`]). The exclusions treat
//!   the vertices sewn together as one point, but the contact pushes them one by one,
//!   after the seams have closed them. With the lever what the contact gives the vertices
//!   of a class ([`Near::weld`]) is summed on the class and each gets the mean of all of
//!   it: the contact moves the class as one and opens no seam.
//! - **Thickness by nearness at rest** (L1, [`TouchTuning::graded`]). A pair of edges
//!   with an end of one within [`EDGE_NEAR_RINGS`] of an end of the other on the sewn
//!   garment ([`TOUCH_NEAR`], bit 29 of its entry, set by [`refresh_tuned`]) is kept that
//!   many mm apart instead of the thickness: with 0 the two may touch and cannot pass.
//!   Cloth cannot be a thickness away from itself one mesh from where it is folded.
//! - **Fade** (L2, [`TouchTuning::fade`]). The push of a pair of edges is scaled by how
//!   far the two closest points are from the ends ([`EDGE_FADE`] of the length, or what
//!   the lever says) and by how far the pair
//!   is from side by side: it comes on gradually where a pair becomes across.
//! - **A pair on trial** (AC-D14, [`TouchTuning::trial`]). A pair of edges that comes
//!   into the list already across and under the thickness ([`TOUCH_TRIAL`], bit 30) was
//!   never seen from afar: its side means nothing, and it may be a pair that the pose
//!   left crossed. It does not push until a pass finds it not across, or across a whole
//!   thickness apart; from then on it is a pair like any other, on the side it is on.
//!
//! # The ends of the edges (the lever of AC-T03d, [`TouchTuning::ends`])
//!
//! A pair of edges that is across is closest at the points of the two lines, and there the
//! direction between the closest points **is** the common normal. Where the points of the
//! lines fall outside the edges the two segments are still some distance apart, between an
//! end of one and the other edge or between two ends, but the contact above drops the pair:
//! the vertices should have it, and next to a fold they do not (their exclusions are a ring
//! wider than those of the edges). Two vertices facing each other a thickness apart, as on
//! the two sides of a seam, are then pushed only by the few of their edges that happen to
//! be across by 2 or 3% of their length, each along a normal of its own.
//!
//! With the lever the contact is that of the two **segments**: `C = |P − Q| − h`, `P` and
//! `Q` their true closest points (Ericson §5.1.9, [`closest_on_edges`]), pushed along
//! `(P − Q) / |P − Q|`. All the edges at two facing vertices then push along the line
//! between the two. As `s` or `t` goes through 0 or 1 the two points, the direction and the
//! distance are continuous, so a pair that stops being across goes on pushing as it did:
//! there is no threshold on `s` and `t`. Edges side by side ([`EDGE_ACROSS`]) stay out, as
//! without the lever: their closest points jump from one end to the other at a rounding.
//!
//! **The side** has no meaning in a distance, which is never negative: a pair gone through
//! would be pushed further through. But `(P − Q)·n̂ = r·n̂` for any two points of the two
//! lines, so the height tells the side past the ends too, and the rule is the one of the
//! triangles: while the pair is across, or closer than [`TOUCH_KEEP`] thicknesses, the side
//! is kept, and on the wrong one `C = σ·r·n̂ − h`, pushed along `σ·n̂`; farther, it follows.
//!
//! # The contact on the GPU ([`TouchTuning::GPU`], AC-T02b)
//!
//! What the shaders run, and are checked against, is V3 with the ends of the edges: the
//! reaction of V2, the contact of edge on edge, and [`TouchTuning::ends`] (the note, "Da
//! AC-T03d": the only lever with which the four garments all come to rest, with no pair
//! crossed). The reactions and the corrections of the ends of the edges are a scatter: on
//! the GPU many invocations add to the same vertex, and a sum of `f32` depends on their
//! order. So with [`TouchTuning::fixed`] every correction that is scattered is first
//! rounded to [`PUSH_PER_MM`]ths of a millimetre (to the nearest, ties to even, at most
//! [`PUSH_MAX_MM`] a coordinate) and summed as an integer, as the atomics of
//! `touch.wgsl` and `touch_edges.wgsl` do ([`push_of`], [`pushed`]): the sum is the same
//! in any order, and the same bytes at every run. What a vertex gathers from its own row
//! stays `f32`, summed in the order of the row by its one invocation. A sixty-five
//! thousandth of a millimetre is 15 nm, and an `i32` holds 32 m of them.
//!
//! Two more things are in it, both found on the garments pulled with the mouse (the note,
//! "Il riposo dopo la presa"). The contact is **inelastic** ([`TouchTuning::inelastic`],
//! [`settled`]): the part of a repair that stops no approach ([`spare`]) moves the vertex
//! and is no speed. And the mean of a vertex is **weighted by depth**
//! ([`TouchTuning::deep`], [`deep_weight`]): a contact past half of the thickness counts
//! for up to sixteen, so that it is not watered down by the light ones beside it.
//!
//! # Off
//!
//! [`step`] with [`Contact::refresh`] 0 is [`crate::cpu::step`], to the bit: nothing here
//! is called. [`crate::cpu::substep`] is not touched.

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};

use crate::cpu::{
    self, Cloth, Collider, Csr, DENOMINATOR_FLOOR, Fabric, GRAVITY_MM_S2, LENGTH_FLOOR_MM,
    SKIN_PASSES, Settings, State, StrainScheme, Uniforms,
};

/// Entries of the list per vertex (AC-D5). 24 is a lever of AC-T03.
pub const TOUCH_SLOTS: usize = 16;

/// An empty entry of the list.
pub const TOUCH_NONE: u32 = u32::MAX;

/// Bit of an entry: the vertex is behind the triangle, where `(p − a)·n < 0`.
pub const TOUCH_BACK: u32 = 1 << 31;

/// Bits 29 to 31 of an entry of the list of the edges are flags ([`TOUCH_BACK`] and those
/// of the levers of AC-T03c); the rest is the index of the edge.
pub const TOUCH_EDGE_FLAGS: u32 = 0b111 << 29;

/// Bit 30 of an entry of the list of the edges: the pair is on trial (AC-D14,
/// [`TouchTuning::trial`]).
pub const TOUCH_TRIAL: u32 = 1 << 30;

/// Bit 29 of an entry of the list of the edges: the two edges are near each other on the
/// sewn garment (lever L1 of AC-T03c, [`TouchTuning::graded`]).
pub const TOUCH_NEAR: u32 = 1 << 29;

/// Rings of the welded class of an end of an edge within which another edge is near it
/// on the sewn garment ([`TOUCH_NEAR`]): the ring of the vertices, the pairs AC-D4 read
/// to the letter would leave out.
pub const EDGE_NEAR_RINGS: u32 = 1;

/// Lever L2 of AC-T03c as the plan has it ([`TouchTuning::fade`]): the push of a pair of
/// edges is whole only this far from the ends of the two edges, as a part of their
/// length, and fades to nothing at the ends.
pub const EDGE_FADE: f32 = 0.15;

/// The edge an entry of the list of the edges is about, without its flags.
#[inline]
#[must_use]
pub fn edge_of(entry: u32) -> u32 {
    entry & !TOUCH_EDGE_FLAGS
}

/// Distance kept between the middle surfaces of two layers, mm (AC-D3).
pub const TOUCH_THICKNESS_MM: f32 = 2.0;

/// A triangle enters the list of a vertex under this distance, mm (AC-D5): the thickness
/// and a margin of 10 mm, which is how far two layers may close in between two refreshes.
/// AC-T03 fixes it.
pub const TOUCH_REACH_MM: f32 = 12.0;

/// Substeps between two refreshes of the list in the product (AC-D5): once a step at 30
/// substeps. 10 is a lever of AC-T03.
pub const TOUCH_REFRESH: u32 = 30;

/// Rings of the welded class of a vertex whose triangles are never its contacts (AC-D4).
/// 2 is a lever of AC-T03.
pub const SKIP_RINGS: u32 = 1;

/// The cell of the broad phase is the reach plus this many times the largest distance
/// from the centroid of a triangle to a corner on the paper (AC-D5): cloth stretched by a
/// quarter is still seen whole.
pub const TOUCH_CELL_SLACK: f32 = 1.25;

/// The same for the triangles and the edges of a flounce, whose lattice may be coarser than that of
/// the garment ([`cell_of_garment`]): cloth stretched by a twentieth is still seen whole. The waves
/// carry nothing but themselves, and once the garment has grown no triangle of them stretches
/// (`flounce_rest.rs`). A pose may start a few larger than either slack allows.
pub const TOUCH_FLOUNCE_SLACK: f32 = 1.05;

/// The side of a cell for triangles, or edges, as large as `own` on the garment and `flounce` on its
/// flounce (0 without one), mm: the reach and the larger of the two with its slack.
///
/// The cell is one for the whole garment, and what a refresh of the lists reads grows with its cube.
/// With [`TOUCH_CELL_SLACK`] on the flounce too a few triangles of it made every cell of the dress half
/// as large again.
#[must_use]
pub fn cell_of_garment(own: f32, flounce: f32) -> f32 {
    TOUCH_REACH_MM + (TOUCH_CELL_SLACK * own).max(TOUCH_FLOUNCE_SLACK * flounce)
}

/// A triangle whose height is under this fraction of its longest side is flat: it has no
/// normal and no side, and is no contact. Above it the closest point is well conditioned
/// in `f32` at the sizes of a garment.
pub const TOUCH_FLAT: f32 = 1e-3;

/// Closer to the border of a triangle than this many thicknesses, a vertex beside it
/// keeps its side (see the module, "The side"). A vertex at rest on a border is one
/// thickness from it; half of it is reached only by going through.
pub const TOUCH_KEEP: f32 = 0.5;

/// Rings of the welded class of an end of an edge whose edges are never its contacts
/// (AC-D4 on the edges, [`Near::watch_edges`]): none, the edges that share a vertex of the
/// sewn garment. With 1, the ring of the vertices, the flared skirt at 38 still folds
/// through itself next to the centre back seam (28 pairs, AC-T03).
pub const EDGE_RINGS: u32 = 0;

/// Two edges whose angle has a sine under this are side by side, not across: they are no
/// contact of edge on edge, and their side follows them (see the module, "Edge on edge").
/// 14.5°: an edge of 15 mm at 1 m/s against another turns by 2° in a substep, and two
/// edges that cross under that angle have their ends within 2 mm of the other sheet,
/// where the contact of the vertices holds them.
pub const EDGE_ACROSS: f32 = 0.25;

/// With [`TouchTuning::stick`], a contact farther than the thickness by less than this
/// fraction of it still holds against sliding: two layers at rest on each other are at the
/// thickness to within the last push, a little under or a little over.
pub const TOUCH_STICK_BAND: f32 = 0.1;

/// With [`TouchTuning::fixed`], what is scattered is summed in units of one over this of a
/// millimetre (AC-D16): 15 nm.
pub const PUSH_PER_MM: f32 = 65_536.0;

/// With [`TouchTuning::fixed`], the most a coordinate of one scattered correction can be,
/// mm, times its weight if it is averaged: five hundred of them on one vertex still fit an
/// `i32`. A contact closes the thickness, 2 mm, with [`TOUCH_DEEP_WEIGHT`] at most: half
/// of this.
pub const PUSH_MAX_MM: f32 = 64.0;

/// With [`TouchTuning::deep`], a contact weighs more than the others in the mean of its
/// vertex from this share of the thickness on ([`deep_weight`]).
pub const TOUCH_DEEP: f32 = 0.5;

/// With [`TouchTuning::deep`], what a contact as deep as the thickness weighs in the mean
/// of its vertex against one that only touches: as many as the entries of a row, so that
/// one deep contact counts at least as much as all the light ones of a list together.
pub const TOUCH_DEEP_WEIGHT: f32 = 16.0;

/// The weight in the mean of a contact that is `depth` under a thickness of `thickness`
/// ([`TouchTuning::deep`]): 1 up to [`TOUCH_DEEP`] of it, then in a straight line up to
/// [`TOUCH_DEEP_WEIGHT`] at the whole of it, where the two layers meet.
///
/// The plain mean (Macklin et al. 2014, §4.2) divides what a contact repairs by how many
/// contacts its vertex has. A pull that brings two layers `x` closer in every substep is
/// then balanced at a depth of about `n·x`: with the 0.25 mm of the grab
/// ([`crate::grab::GRAB_STEP_MAX_MM`]) and eight contacts that is the whole thickness, and
/// the layers go through each other with their contacts in the list and on the right side
/// (measured, 2026-12-23: the hem of the dress pulled up). Any weights that are not
/// negative leave the correction a convex combination of those of the contacts, so it is
/// never larger than the largest of them: as stable as the mean. Under half of the
/// thickness, where cloth at rest is, nothing changes. With [`TouchTuning::split`] it is
/// the part of the mass of the vertex that the contact has.
#[inline]
#[must_use]
pub fn deep_weight(depth: f32, thickness: f32) -> f32 {
    let past = (depth / thickness - TOUCH_DEEP) / (1.0 - TOUCH_DEEP);
    1.0 + (TOUCH_DEEP_WEIGHT - 1.0) * past.clamp(0.0, 1.0)
}

/// With [`TouchTuning::split`], what the sum of the corrections of a vertex with more than
/// one contact is multiplied by. Splitting the mass closes a contact by less than the mean
/// did (the inverse masses of the parts are in the denominator on both sides); taken as it
/// is, the strip folded in a U came to 1.794 mm of itself, under the nine tenths of the
/// thickness the plan asks for. With 1.2 it is 1.86 mm (1.82 with the mean), and at 1.4 the
/// book does not rest. Over-relaxation: Macklin et al. 2014, §4.2, between 1 and 2. A
/// vertex with one contact is solved exactly and is not relaxed.
pub const TOUCH_SPLIT_RELAX: f32 = 1.2;

/// With [`TouchTuning::split`], what is left of the load of a vertex ([`parts_of`]) from one
/// substep to the next when it has fewer contacts: the load goes up at once and comes down
/// by a twentieth a substep, by a half in 13.5.
///
/// Two layers at rest are exactly a thickness apart, so a contact may come and go for ever
/// at the last push. Each time it does, the vertex goes from one contact, solved exactly, to
/// two, relaxed by [`TOUCH_SPLIT_RELAX`]: the *other* contact, which never left, closes by a
/// fifth more or less, that moves the first one across the thickness again, and the two
/// take turns, a relay. Measured on the CPU from the dress at 44 with its hem pulled up and
/// let go (D183): a fold under the side seam, two pairs of edges at 2.000 ± 0.02 mm, a cycle
/// of 13 substeps at 10 to 25 mm/s for 18 to 26 s. It is not the delay of the load (with the
/// load of the pass itself it goes on), it is the jump: without the relaxation it stops, and
/// so it does if the mass stays split until the contact is back. The memory has to outlast
/// the cycle: at 0.5 it goes on, at 0.9, 0.95 and 0.98 the garment rests at once.
///
/// What is kept is at most [`TOUCH_LOAD_KEPT_MOST`].
pub const TOUCH_LOAD_KEEP: f32 = 0.95;

/// The most that is remembered of a load ([`TOUCH_LOAD_KEEP`]): two contacts, the one that
/// stays and the one that comes and goes. A deep contact weighs up to [`TOUCH_DEEP_WEIGHT`],
/// and a vertex that remembered all of that would close its next contacts by a sixteenth
/// for tens of substeps, soft enough for a fold to go through itself: with no limit
/// `abito-monospalla` 52 never rests, at 0.9, 0.95 and 0.98 alike. From the hem pulled up
/// 1.2 and 1.5 are too few, 2 and 4 rest at once.
pub const TOUCH_LOAD_KEPT_MOST: f32 = 2.0;

/// With [`TouchTuning::split`], how many parts like that of this contact the mass of a
/// vertex is split into: `load` is the sum of the weights of the contacts it had in the
/// pass before, `weight` that of this one ([`deep_weight`]).
///
/// The mean divides what each side of a contact moves by how many contacts *that side*
/// has, after the contact was solved as if both were free. A vertex with one contact
/// against a corner that has ten does its half and the corner a tenth of its own: the
/// contact closes by a little more than a half, the two move by different momenta, and in
/// a crowded fold the difference drives the layers for ever (the skirt pulled up by the
/// hem never rested in 2 pulls of 24). Tonge, Benevolenski and Voroshilov 2012, "Mass
/// splitting for jitter-free parallel rigid body simulation": a body with `n` contacts is
/// `n` bodies of an `n`-th of the mass, one a contact, and then their mean. Here the parts
/// are as the weights: the part of this contact is `weight / load` of the mass, its inverse
/// mass `w·load / weight`; it moves by that times the multiplier, and the mean with weights
/// `weight / load` gives back `w` times the multiplier, the same on both sides.
///
/// The load is that of the pass before (and does not drop at once, [`TOUCH_LOAD_KEEP`]), since a contact does not know the others of its
/// pass; a vertex that has more than it had is held to the mean ([`move_by_mean`]).
#[inline]
#[must_use]
pub fn parts_of(load: f32, weight: f32) -> f32 {
    load.max(weight) / weight
}

/// Of a contact that is `depth` under the thickness, whose sides came `approach` closer
/// in this substep, the part of the repair that does not stop the approach: an error of
/// position from before, and no speed ([`settled`]).
#[inline]
#[must_use]
pub fn spare(depth: f32, approach: f32) -> f32 {
    depth - approach.clamp(0.0, depth)
}

/// One scattered correction in fixed point ([`TouchTuning::fixed`]): each coordinate
/// times [`PUSH_PER_MM`], held within [`PUSH_MAX_MM`], rounded to the nearest integer with
/// ties to even (the `round` of WGSL). What is not a number is 0.
#[inline]
#[must_use]
#[allow(clippy::cast_possible_truncation)] // held within 2²⁰ before the cast
pub fn push_of(correction: Vec3) -> [i32; 3] {
    let most = PUSH_MAX_MM * PUSH_PER_MM;
    correction
        .to_array()
        .map(|x| (x * PUSH_PER_MM).clamp(-most, most).round_ties_even() as i32)
}

/// What a vertex was given in fixed point, as the sum of the corrections (xyz, mm) and the
/// sum of their weights (`w`): `sum` is the three sums of [`push_of`] and that of the
/// weights, in the same units.
#[inline]
#[must_use]
#[allow(clippy::cast_precision_loss)] // as `f32(i32)` in the shader
pub fn pushed(sum: [i32; 4]) -> glam::Vec4 {
    glam::Vec4::from_array(sum.map(|k| k as f32)) / PUSH_PER_MM
}

/// The uniform block of the contact, 32 bytes (AC-D6): written when the fabric changes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct TouchUniforms {
    /// Distance kept between two layers, mm.
    pub thickness: f32,
    /// Coulomb friction of cloth on cloth (static = kinetic).
    pub friction: f32,
    /// A triangle farther than this from a vertex is not in its row, mm.
    pub reach: f32,
    /// Side of a cell of the broad phase, mm.
    pub cell: f32,
    /// Buckets of the hash table less one; the table is a power of two.
    pub mask: u32,
    /// Entries of a row in use, at most [`TOUCH_SLOTS`].
    pub slots: u32,
    pub pad: [u32; 2],
}

impl TouchUniforms {
    /// The contact of `cloth` in `fabric`, as decided: [`TOUCH_THICKNESS_MM`], the friction
    /// of the fabric (AC-D3), [`TOUCH_REACH_MM`], the cell from the largest triangle on the
    /// paper ([`rest_radius_max`], [`TOUCH_CELL_SLACK`]) and a table of the first power of
    /// two that is at least twice the triangles (AC-D5).
    pub fn new(fabric: &Fabric, cloth: &Cloth<'_>) -> Self {
        let triangles = cloth.tris.len() / 3;
        let table = (2 * triangles).next_power_of_two();
        #[allow(clippy::cast_possible_truncation)] // slots are 16; a table past u32 is no garment
        Self {
            thickness: TOUCH_THICKNESS_MM,
            friction: fabric.friction,
            reach: TOUCH_REACH_MM,
            cell: TOUCH_REACH_MM + TOUCH_CELL_SLACK * rest_radius_max(cloth),
            mask: (table - 1) as u32,
            slots: TOUCH_SLOTS as u32,
            pad: [0; 2],
        }
    }
}

/// The largest distance from the centroid of a triangle to one of its corners, on the
/// paper, mm: what the cell of the broad phase is sized on. 0 for no triangle.
///
/// The two rest edges are the columns of the inverse of [`cpu::TriRest::inv`]:
/// `[[a, b], [c, d]]⁻¹ = [[d, −b], [−c, a]] / (a·d − b·c)`. An inert triangle (all zeros)
/// has none and does not count.
pub fn rest_radius_max(cloth: &Cloth<'_>) -> f32 {
    cloth
        .tri_rest
        .iter()
        .map(|rest| {
            let [a, b, c, d] = rest.inv;
            let det = a * d - b * c;
            if det == 0.0 || !det.is_finite() {
                return 0.0;
            }
            let e1 = Vec2::new(d, -c) / det;
            let e2 = Vec2::new(-b, a) / det;
            let centre = (e1 + e2) / 3.0;
            centre
                .length()
                .max((e1 - centre).length())
                .max((e2 - centre).length())
        })
        .fold(0.0, f32::max)
}

/// The longest side of a triangle on the paper, mm: what the cell of the broad phase of
/// the edges is sized on ([`Near::watch_edges`]). 0 for no triangle. The rest edges as in
/// [`rest_radius_max`].
pub fn rest_edge_max(cloth: &Cloth<'_>) -> f32 {
    cloth
        .tri_rest
        .iter()
        .map(|rest| {
            let [a, b, c, d] = rest.inv;
            let det = a * d - b * c;
            if det == 0.0 || !det.is_finite() {
                return 0.0;
            }
            let e1 = Vec2::new(d, -c) / det;
            let e2 = Vec2::new(-b, a) / det;
            e1.length().max(e2.length()).max((e2 - e1).length())
        })
        .fold(0.0, f32::max)
}

/// Where a point is against a triangle `a b c`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foot {
    /// Barycentric coordinates of the closest point of the triangle, on `a`, `b`, `c`.
    pub bary: [f32; 3],
    /// From the closest point to the point, mm.
    pub away: Vec3,
    /// Unit normal of the triangle, `(b − a) × (c − a)` normalised.
    pub normal: Vec3,
    /// Height of the point over the plane of the triangle along `normal`, mm.
    pub height: f32,
    /// The closest point is inside the triangle, not on its border: the point is over it.
    pub over: bool,
}

/// The closest point of the triangle with edges `ab = b − a`, `ac = c − a` to the point at
/// `ap = p − a`. `None` for a flat triangle ([`TOUCH_FLAT`]) and whenever a number is not
/// finite.
///
/// Ericson 2005, §5.1.5: the plane is cut by the edges into seven regions (three corners,
/// three sides, the inside), told apart by the signs of six dot products and of the three
/// areas `va`, `vb`, `vc` they give, with no square root and one division. Everything is
/// taken on differences from `a`: the positions of a garment are large and these are small.
/// On the line between two regions either answer is the same point.
#[allow(clippy::many_single_char_names, clippy::similar_names)]
#[must_use]
pub fn foot(ab: Vec3, ac: Vec3, ap: Vec3) -> Option<Foot> {
    let cross = ab.cross(ac);
    let area2 = cross.length_squared();
    let longest = ab
        .length_squared()
        .max(ac.length_squared())
        .max((ac - ab).length_squared());
    // `|cross|` is the longest side times the height on it at least. Not `<=` turned
    // round: a NaN must end here too.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(area2 > TOUCH_FLAT * TOUCH_FLAT * longest * longest) {
        return None;
    }
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    let bp = ap - ab;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    let cp = ap - ac;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    let vc = d1 * d4 - d3 * d2;
    let vb = d5 * d2 - d1 * d6;
    let va = d3 * d6 - d5 * d4;
    // `(v, w)`: the closest point is `a + v·ab + w·ac`.
    let (v, w, over) = if d1 <= 0.0 && d2 <= 0.0 {
        (0.0, 0.0, false)
    } else if d3 >= 0.0 && d4 <= d3 {
        (1.0, 0.0, false)
    } else if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        (d1 / (d1 - d3), 0.0, false)
    } else if d6 >= 0.0 && d5 <= d6 {
        (0.0, 1.0, false)
    } else if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        (0.0, d2 / (d2 - d6), false)
    } else if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        (1.0 - w, w, false)
    } else {
        let scale = 1.0 / (va + vb + vc);
        (vb * scale, vc * scale, true)
    };
    let away = ap - (ab * v + ac * w);
    let length = area2.sqrt();
    let height = ap.dot(cross) / length;
    if !(v.is_finite() && w.is_finite() && height.is_finite()) {
        return None;
    }
    Some(Foot {
        bary: [1.0 - v - w, v, w],
        away,
        normal: cross / length,
        height,
        over,
    })
}

/// [`foot`] of vertex `v` against triangle `tri` of `cloth`, as the passes take it.
#[inline]
fn foot_of(pos: &[glam::Vec4], tris: &[u32], v: usize, tri: usize) -> Option<(Foot, [usize; 3])> {
    let corners = [
        tris[3 * tri] as usize,
        tris[3 * tri + 1] as usize,
        tris[3 * tri + 2] as usize,
    ];
    let a = pos[corners[0]].truncate();
    let ab = pos[corners[1]].truncate() - a;
    let ac = pos[corners[2]].truncate() - a;
    let ap = pos[v].truncate() - a;
    foot(ab, ac, ap).map(|f| (f, corners))
}

/// Distance of vertex `v` from triangle `tri` of `cloth`, mm, for the tests and the probes
/// (the least distance between layers, AC-T03). `None` for a flat triangle.
#[must_use]
pub fn gap(state: &State, cloth: &Cloth<'_>, v: usize, tri: usize) -> Option<f32> {
    foot_of(&state.pos, cloth.tris, v, tri).map(|(f, _)| f.away.length())
}

/// The triangles that are never a contact of each vertex (AC-D4), as compressed rows:
/// row `v` is `entries[offsets[v]..offsets[v + 1]]`, triangle indices, increasing.
///
/// `weld` is what [`crate::cross::weld_classes`] gives: two vertices are welded (seam
/// pairs, lips and legs of darts, twins; not the cords) when their entries are equal. On
/// the sewn garment a welded class is one point, and the rings are counted there: the
/// classes at ring 0 of a vertex are its own; those at ring `k + 1` are those of ring `k`
/// and every class with a vertex in a triangle of theirs. The row of a vertex is every
/// triangle with a corner in a class within `rings` rings ([`SKIP_RINGS`]): at 1, the
/// triangles round the vertex and round its neighbours, on both sides of every seam they
/// are on. The vertices of a class have the same row, and the relation is symmetric: if
/// the triangles of `u` are in the row of `v`, those of `v` are in the row of `u`.
///
/// Static: made once for a garment. It allocates its scratch ([`skip_rows_in`] does
/// not); `offsets` and `entries` are cleared and refilled.
///
/// # Panics
/// If `weld` is not as long as the vertex table of `cloth`, or the rows have more
/// entries than a `u32` counts.
pub fn skip_rows(
    cloth: &Cloth<'_>,
    weld: &[u32],
    rings: u32,
    offsets: &mut Vec<u32>,
    entries: &mut Vec<u32>,
) {
    skip_rows_in(
        cloth,
        weld,
        rings,
        &mut SkipWork::default(),
        offsets,
        entries,
    )
    .expect("the rows of a garment are counted in u32");
}

/// The scratch of [`skip_rows_in`], reused from one garment to the next.
#[derive(Clone, Debug, Default)]
pub struct SkipWork {
    classes: ClassWork,
    /// The class a triangle was last put in a row for.
    seen_triangle: Vec<u32>,
    /// The rows, one per class, one after the other.
    rows_by_class: Vec<u32>,
    /// Where the row of the class of each vertex is in `rows_by_class`: start, length.
    row_of: Vec<(u32, u32)>,
}

/// The scratch of [`each_class`].
#[derive(Clone, Debug, Default)]
struct ClassWork {
    /// The vertices grouped by class: `order[first[v]..first[v] + count[v]]` is the class
    /// of `v`.
    order: Vec<u32>,
    first: Vec<u32>,
    count: Vec<u32>,
    /// The class a vertex was last reached from.
    seen_vertex: Vec<u32>,
    reached: Vec<u32>,
}

/// [`skip_rows`] with its scratch in `work`: once `work`, `offsets` and `entries` have held
/// a garment as large, nothing is allocated ([`crate::pack::pack_touch`]). `None`, with
/// the rows empty, if they have more entries than a `u32` counts.
///
/// # Panics
/// If `weld` is not as long as the vertex table of `cloth`.
#[allow(clippy::cast_possible_truncation)] // vertices, triangles and corners are u32 everywhere
pub fn skip_rows_in(
    cloth: &Cloth<'_>,
    weld: &[u32],
    rings: u32,
    work: &mut SkipWork,
    offsets: &mut Vec<u32>,
    entries: &mut Vec<u32>,
) -> Option<()> {
    let n = weld.len();
    let rows = cloth.vert_tris;
    let SkipWork {
        classes,
        seen_triangle,
        rows_by_class,
        row_of,
    } = work;
    // One row per class; `row_of[v]` is where the row of the class of `v` is in
    // `rows_by_class`.
    seen_triangle.clear();
    seen_triangle.resize(cloth.tris.len() / 3, u32::MAX);
    rows_by_class.clear();
    row_of.clear();
    row_of.resize(n, (0_u32, 0_u32));
    let mut stamp = 0_u32;
    each_class(cloth, weld, rings, classes, |class, reached| {
        let row_start = rows_by_class.len();
        for &v in reached {
            let v = v as usize;
            for &corner in &rows.entries[rows.offsets[v] as usize..rows.offsets[v + 1] as usize] {
                let t = corner / 3;
                if seen_triangle[t as usize] != stamp {
                    seen_triangle[t as usize] = stamp;
                    rows_by_class.push(t);
                }
            }
        }
        rows_by_class[row_start..].sort_unstable();
        let row = (row_start as u32, (rows_by_class.len() - row_start) as u32);
        for &v in class {
            row_of[v as usize] = row;
        }
        stamp += 1;
    });
    rows_by_vertex(rows_by_class, row_of, offsets, entries)
}

/// The vertices that are never against each vertex (AC-D4), as compressed rows: row `v` is
/// `entries[offsets[v]..offsets[v + 1]]`, the vertices of the welded classes within
/// `rings` rings of the class of `v` (its own class first of all), increasing. It is what
/// [`skip_rows`] is made of: the row of a vertex there is every triangle with a corner
/// here. Two edges are never a contact when an end of one is in the row of an end of the
/// other ([`Near::watch_edges`]). The relation is symmetric and the vertices of a class
/// have the same row.
///
/// Static: made once for a garment. It allocates its scratch; `offsets` and `entries`
/// are cleared and refilled.
///
/// # Panics
/// If `weld` is not as long as the vertex table of `cloth`.
#[allow(clippy::cast_possible_truncation)] // vertices are u32 everywhere
pub fn ring_rows(
    cloth: &Cloth<'_>,
    weld: &[u32],
    rings: u32,
    offsets: &mut Vec<u32>,
    entries: &mut Vec<u32>,
) {
    let mut rows_by_class: Vec<u32> = Vec::new();
    let mut row_of = vec![(0_u32, 0_u32); weld.len()];
    let mut classes = ClassWork::default();
    each_class(cloth, weld, rings, &mut classes, |class, reached| {
        let row_start = rows_by_class.len();
        rows_by_class.extend_from_slice(reached);
        rows_by_class[row_start..].sort_unstable();
        let row = (row_start as u32, reached.len() as u32);
        for &v in class {
            row_of[v as usize] = row;
        }
    });
    rows_by_vertex(&rows_by_class, &row_of, offsets, entries)
        .expect("the rows of a garment are counted in u32");
}

/// The rows of the classes handed out to their vertices: row `v` of `offsets`, `entries`
/// is `rows_by_class[start..start + len]` for `(start, len) = row_of[v]`. `None`, with
/// the rows empty, if they have more entries than a `u32` counts.
#[allow(clippy::cast_possible_truncation)] // checked first
fn rows_by_vertex(
    rows_by_class: &[u32],
    row_of: &[(u32, u32)],
    offsets: &mut Vec<u32>,
    entries: &mut Vec<u32>,
) -> Option<()> {
    offsets.clear();
    entries.clear();
    let total: u64 = row_of.iter().map(|&(_, len)| u64::from(len)).sum();
    u32::try_from(total).ok()?;
    offsets.push(0);
    for &(row_start, len) in row_of {
        let (row_start, len) = (row_start as usize, len as usize);
        entries.extend_from_slice(&rows_by_class[row_start..row_start + len]);
        offsets.push(entries.len() as u32);
    }
    Some(())
}

/// The welded classes of a garment, each with what is within `rings` rings of it on the
/// sewn garment (see [`skip_rows`]): `visit(class, reached)` is called once per class, with
/// its vertices and with every vertex of the classes within the rings, the class itself
/// first; neither is in any order.
///
/// # Panics
/// If `weld` is not as long as the vertex table of `cloth`.
#[allow(clippy::cast_possible_truncation)] // vertices, triangles and corners are u32 everywhere
fn each_class(
    cloth: &Cloth<'_>,
    weld: &[u32],
    rings: u32,
    work: &mut ClassWork,
    mut visit: impl FnMut(&[u32], &[u32]),
) {
    let n = weld.len();
    let rows = cloth.vert_tris;
    assert_eq!(rows.offsets.len(), n + 1, "one weld class per vertex");
    let corners_of =
        |v: usize| &rows.entries[rows.offsets[v] as usize..rows.offsets[v + 1] as usize];
    let ClassWork {
        order,
        first,
        count,
        seen_vertex,
        reached,
    } = work;

    // The vertices grouped by class.
    order.clear();
    order.extend(0..n as u32);
    order.sort_unstable_by_key(|&v| (weld[v as usize], v));
    first.clear();
    first.resize(n, 0);
    count.clear();
    count.resize(n, 0);
    let mut start = 0;
    while start < n {
        let class = weld[order[start] as usize];
        let mut end = start + 1;
        while end < n && weld[order[end] as usize] == class {
            end += 1;
        }
        for &v in &order[start..end] {
            first[v as usize] = start as u32;
            count[v as usize] = (end - start) as u32;
        }
        start = end;
    }

    seen_vertex.clear();
    seen_vertex.resize(n, u32::MAX);
    let mut start = 0;
    while start < n {
        let end = start + count[order[start] as usize] as usize;
        let stamp = start as u32;
        // Ring 0: the class. `reached[ring_from..]` is the last ring found.
        reached.clear();
        for &v in &order[start..end] {
            seen_vertex[v as usize] = stamp;
            reached.push(v);
        }
        let mut ring_from = 0;
        for _ in 0..rings {
            let ring_to = reached.len();
            for k in ring_from..ring_to {
                for &corner in corners_of(reached[k] as usize) {
                    let t = (corner / 3) as usize;
                    for &x in &cloth.tris[3 * t..3 * t + 3] {
                        if seen_vertex[x as usize] == stamp {
                            continue;
                        }
                        // A vertex brings its whole class: they are one point.
                        let (f, c) = (first[x as usize] as usize, count[x as usize] as usize);
                        for &y in &order[f..f + c] {
                            seen_vertex[y as usize] = stamp;
                            reached.push(y);
                        }
                    }
                }
            }
            ring_from = ring_to;
        }
        visit(&order[start..end], reached);
        start = end;
    }
}

/// The list of the triangles near every vertex (AC-D6): [`TOUCH_SLOTS`] entries per
/// vertex, a triangle index with [`TOUCH_BACK`] for the side, [`TOUCH_NONE`] after the
/// last. With it, the scratch of the broad phase of [`refresh`], so that a refresh
/// allocates nothing once the garment has been seen.
#[derive(Clone, Debug)]
pub struct Near {
    rows: Vec<u32>,
    /// Bucket `k` of the hash table is `items[cells[k]..cells[k + 1]]`.
    cells: Vec<u32>,
    /// Triangle indices, grouped by bucket, increasing inside one.
    items: Vec<u32>,
    /// The cell of the centroid of every triangle.
    tri_cell: Vec<[i32; 3]>,
    /// The bucket of every triangle; [`TOUCH_NONE`] for one that is in no bucket.
    tri_bucket: Vec<u32>,
    /// Substeps of [`step`] since the last refresh; `u32::MAX` before the first.
    age: u32,
    /// Scratch of [`TouchTuning::reaction`] and of [`TouchTuning::edges`]: per vertex, the
    /// sum of the reactions it got (xyz) and how many (`w`). Empty unless one is on.
    reaction: Vec<glam::Vec4>,
    /// Scratch of [`TouchTuning::stick`]: per vertex, the sum of what holds it against
    /// sliding where nothing pushes it (xyz) and how many (`w`). Empty unless it is on.
    held: Vec<glam::Vec4>,
    /// The edges and their list, once [`Near::watch_edges`] has been called.
    edges: Option<Edges>,
    /// What the last pass of the contact summed, once [`Near::watch_parts`] has been
    /// called.
    parts: Option<Parts>,
    /// The welded class of every vertex, once [`Near::weld`] has been called.
    class: Vec<u32>,
    /// Scratch of [`TouchTuning::fixed`]: per vertex, what `reaction` holds without it, in
    /// fixed point ([`push_of`]) and the count. Empty unless it is on.
    push: Vec<[i32; 4]>,
    /// Per vertex, the sum of the parts of the corrections that are no speed ([`spare`]):
    /// in `f32`, or in fixed point.
    spares: Vec<glam::Vec4>,
    spare_push: Vec<[i32; 4]>,
    /// Per vertex, the sum of the weights of the contacts of the last pass
    /// ([`parts_of`]); zero after [`Near::clear`]. Empty without [`TouchTuning::split`].
    load: Vec<f32>,
}

/// For the probes ([`Near::watch_parts`]): what the last pass of the contact summed on
/// every vertex before the mean, each as the sum of the corrections (xyz) and how many
/// they are (`w`). The correction of a vertex is the sum of the three over the sum of
/// their counts.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    /// Its own contacts with the triangles of its row.
    pub own: Vec<glam::Vec4>,
    /// The reactions it got as a corner of a triangle (V2).
    pub reaction: Vec<glam::Vec4>,
    /// What it got as an end of an edge (V3).
    pub edges: Vec<glam::Vec4>,
}

/// The edges of a garment, the list of the edges near each (see the module, "Edge on
/// edge") and the scratch of its broad phase.
#[derive(Clone, Debug)]
struct Edges {
    /// The two ends of every edge, the lower first; the edges in increasing order of
    /// their ends. Static.
    ends: Vec<[u32; 2]>,
    /// [`ring_rows`]: the vertices never against each vertex. Static.
    ring_offsets: Vec<u32>,
    ring_entries: Vec<u32>,
    /// [`ring_rows`] of [`EDGE_NEAR_RINGS`]: the vertices near each vertex on the sewn
    /// garment, for [`TOUCH_NEAR`]. Static.
    near_offsets: Vec<u32>,
    near_entries: Vec<u32>,
    /// [`rest_edge_max`], mm. Static.
    longest: f32,
    /// Buckets of the table of the edges less one: the first power of two that is at
    /// least twice the edges. Static.
    mask: u32,
    /// [`TOUCH_SLOTS`] entries per edge: an edge of a higher index, with [`TOUCH_BACK`]
    /// for the side; [`TOUCH_NONE`] after the last.
    rows: Vec<u32>,
    /// Bucket `k` of the hash table is `items[cells[k]..cells[k + 1]]`.
    cells: Vec<u32>,
    /// Edge indices, grouped by bucket, increasing inside one.
    items: Vec<u32>,
    /// The middle of every edge (xyz) and half its length (`w`), at the last refresh.
    middle: Vec<glam::Vec4>,
    /// The cell of the middle of every edge.
    edge_cell: Vec<[i32; 3]>,
    /// The bucket of every edge; [`TOUCH_NONE`] for one that is in no bucket.
    edge_bucket: Vec<u32>,
    /// Rows that were full at the last refresh with an edge within reach left out.
    crowded: u32,
    /// The nearest edge left out of a full row at the last refresh, mm; `f32::MAX` for none.
    left_out: f32,
}

impl Near {
    /// An empty list for `vertex_count` vertices.
    #[must_use]
    pub fn new(vertex_count: usize) -> Self {
        Self {
            rows: vec![TOUCH_NONE; vertex_count * TOUCH_SLOTS],
            cells: Vec::new(),
            items: Vec::new(),
            tri_cell: Vec::new(),
            tri_bucket: Vec::new(),
            age: u32::MAX,
            reaction: Vec::new(),
            held: Vec::new(),
            edges: None,
            parts: None,
            class: Vec::new(),
            push: Vec::new(),
            spares: Vec::new(),
            spare_push: Vec::new(),
            load: Vec::new(),
        }
    }

    /// Empties what a pass of the contact sums into, for `n` vertices, as `tuning` sums.
    /// The load stays: it is that of the pass before.
    fn empty_sums(&mut self, n: usize, tuning: &TouchTuning) {
        let scatter = tuning.reaction || tuning.edges;
        let fixed = scatter && tuning.fixed;
        if scatter {
            self.reaction.clear();
            self.reaction.resize(n, glam::Vec4::ZERO);
        }
        if fixed {
            self.push.clear();
            self.push.resize(n, [0; 4]);
        }
        self.spares.clear();
        self.spares.resize(n, glam::Vec4::ZERO);
        self.spare_push.clear();
        self.spare_push.resize(if fixed { n } else { 0 }, [0; 4]);
        self.load.resize(if tuning.split { n } else { 0 }, 0.0);
        // With the static friction, what holds each vertex where nothing pushes it.
        self.held.clear();
        if tuning.stick > 0.0 {
            self.held.resize(n, glam::Vec4::ZERO);
        }
    }

    /// The welded classes of the garment, `weld` as [`skip_rows`] takes it: what
    /// [`TouchTuning::welded`] reads. Static: called once for a garment, it allocates.
    pub fn weld(&mut self, weld: &[u32]) {
        self.class = weld.to_vec();
    }

    /// For the probes: from now on every pass of the contact keeps what it summed on each
    /// vertex ([`Near::parts`]). It changes nothing of what the pass does.
    pub fn watch_parts(&mut self) {
        self.parts = Some(Parts::default());
    }

    /// What the last pass of the contact summed, after [`Near::watch_parts`].
    #[must_use]
    pub fn parts(&self) -> Option<&Parts> {
        self.parts.as_ref()
    }

    /// Empties every row and forgets every side: a garment put on again (AC-D2). The next
    /// substep of [`step`] refreshes.
    pub fn clear(&mut self) {
        self.rows.fill(TOUCH_NONE);
        self.load.fill(0.0);
        self.age = u32::MAX;
        if let Some(edges) = &mut self.edges {
            edges.rows.fill(TOUCH_NONE);
        }
    }

    /// From now on [`refresh`] makes the list of the edges too, which is what
    /// [`TouchTuning::edges`] reads (see the module, "Edge on edge"): the edges of `cloth`,
    /// and the exclusions of AC-D4 on their ends, from `weld` as [`skip_rows`] takes it and
    /// `rings` ([`EDGE_RINGS`]). Static: called once for a garment, it allocates; the rows are empty
    /// until the next refresh.
    ///
    /// # Panics
    /// If `weld` is not as long as the vertex table of `cloth`.
    #[allow(clippy::cast_possible_truncation)] // edges are u32 as everything else
    pub fn watch_edges(&mut self, cloth: &Cloth<'_>, weld: &[u32], rings: u32) {
        let mut ends: Vec<[u32; 2]> = Vec::with_capacity(cloth.tris.len());
        for t in cloth.tris.as_chunks::<3>().0 {
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                ends.push([a.min(b), a.max(b)]);
            }
        }
        ends.sort_unstable();
        ends.dedup();
        let (mut ring_offsets, mut ring_entries) = (Vec::new(), Vec::new());
        ring_rows(cloth, weld, rings, &mut ring_offsets, &mut ring_entries);
        let (mut near_offsets, mut near_entries) = (Vec::new(), Vec::new());
        ring_rows(
            cloth,
            weld,
            EDGE_NEAR_RINGS,
            &mut near_offsets,
            &mut near_entries,
        );
        let table = (2 * ends.len()).next_power_of_two();
        self.edges = Some(Edges {
            rows: vec![TOUCH_NONE; ends.len() * TOUCH_SLOTS],
            ends,
            ring_offsets,
            ring_entries,
            near_offsets,
            near_entries,
            longest: rest_edge_max(cloth),
            mask: (table - 1) as u32,
            cells: Vec::new(),
            items: Vec::new(),
            middle: Vec::new(),
            edge_cell: Vec::new(),
            edge_bucket: Vec::new(),
            crowded: 0,
            left_out: f32::MAX,
        });
    }

    /// How many edges are watched: 0 before [`Near::watch_edges`].
    #[must_use]
    pub fn edges(&self) -> usize {
        self.edges.as_ref().map_or(0, |edges| edges.ends.len())
    }

    /// The two ends of edge `e`, the lower first.
    ///
    /// # Panics
    /// If the edges are not watched or `e` is not one.
    #[must_use]
    pub fn edge_ends(&self, e: usize) -> [u32; 2] {
        self.edges.as_ref().expect("the edges are watched").ends[e]
    }

    /// The entries of edge `e`: edges of a higher index.
    ///
    /// # Panics
    /// If the edges are not watched or `e` is not one.
    #[must_use]
    pub fn edge_row(&self, e: usize) -> &[u32] {
        let edges = self.edges.as_ref().expect("the edges are watched");
        &edges.rows[e * TOUCH_SLOTS..(e + 1) * TOUCH_SLOTS]
    }

    /// Overwrites entry `slot` of edge `e`: for the tests that start from a list written
    /// by hand.
    ///
    /// # Panics
    /// If the edges are not watched or `e` is not one.
    pub fn set_edge(&mut self, e: usize, slot: usize, entry: u32) {
        let edges = self.edges.as_mut().expect("the edges are watched");
        edges.rows[e * TOUCH_SLOTS + slot] = entry;
    }

    /// For the probes: how many rows of edges were full at the last refresh with an edge
    /// within reach left out, and how far the nearest left out was, mm (`f32::MAX` for
    /// none).
    #[must_use]
    pub fn edges_left_out(&self) -> (u32, f32) {
        self.edges
            .as_ref()
            .map_or((0, f32::MAX), |edges| (edges.crowded, edges.left_out))
    }

    /// The entries of every vertex, [`TOUCH_SLOTS`] each: what the GPU keeps in `near`.
    #[must_use]
    pub fn rows(&self) -> &[u32] {
        &self.rows
    }

    /// The entries of vertex `v`.
    #[must_use]
    pub fn row(&self, v: usize) -> &[u32] {
        &self.rows[v * TOUCH_SLOTS..(v + 1) * TOUCH_SLOTS]
    }

    /// Per vertex, the sum of the weights of the contacts of the last pass
    /// ([`parts_of`]); empty before the first and without [`TouchTuning::split`].
    #[must_use]
    pub fn loads(&self) -> &[f32] {
        &self.load
    }

    /// Forgets the contacts of the last pass and nothing else, for the tests that start
    /// from a list and no pass.
    pub fn forget_loads(&mut self) {
        self.load.fill(0.0);
    }

    /// Overwrites entry `slot` of vertex `v`: for the tests that start from a list written
    /// by hand.
    pub fn set(&mut self, v: usize, slot: usize, entry: u32) {
        self.rows[v * TOUCH_SLOTS + slot] = entry;
    }
}

/// The cell of side `cell` a point is in. A coordinate that is not a number is in cell 0
/// and one too large in the last: no panic, and nothing is near them.
#[inline]
#[allow(clippy::cast_possible_truncation)] // saturating, as said
fn cell_of(p: Vec3, cell: f32) -> [i32; 3] {
    let c = (p / cell).floor();
    [c.x as i32, c.y as i32, c.z as i32]
}

/// The bucket of a cell (Teschner et al. 2003: three large primes, exclusive or). Any
/// other hash gives the same rows.
#[inline]
fn bucket_of(cell: [i32; 3], mask: u32) -> u32 {
    let hash = cell[0].cast_unsigned().wrapping_mul(73_856_093)
        ^ cell[1].cast_unsigned().wrapping_mul(19_349_663)
        ^ cell[2].cast_unsigned().wrapping_mul(83_492_791);
    hash & mask
}

/// The hash table of [`refresh`]: every triangle that is not flat in the bucket of the cell
/// of its centroid (on the GPU `cells.count` and `cells.fill`).
#[allow(clippy::cast_possible_truncation)] // triangle indices are u32 everywhere
fn fill_table(near: &mut Near, pos: &[glam::Vec4], tris: &[u32], u: &TouchUniforms) {
    let triangles = tris.len() / 3;
    // The table: count the triangles of every bucket, sum, then fill from the last
    // triangle down so that a bucket lists its triangles in increasing order.
    let table = u.mask as usize + 1;
    near.cells.clear();
    near.cells.resize(table + 1, 0);
    near.tri_cell.clear();
    near.tri_cell.resize(triangles, [0; 3]);
    near.tri_bucket.clear();
    near.tri_bucket.resize(triangles, TOUCH_NONE);
    near.items.clear();
    for t in 0..triangles {
        let [a, b, c] = [0, 1, 2].map(|k| pos[tris[3 * t + k] as usize].truncate());
        // A flat triangle is no contact: it is in no bucket.
        if foot(b - a, c - a, Vec3::ZERO).is_none() {
            continue;
        }
        let cell = cell_of((a + b + c) / 3.0, u.cell);
        let bucket = bucket_of(cell, u.mask);
        near.tri_cell[t] = cell;
        near.tri_bucket[t] = bucket;
        near.cells[bucket as usize + 1] += 1;
        near.items.push(0);
    }
    group_by_bucket(&mut near.cells, &mut near.items, &near.tri_bucket);
}

/// The second half of a table: `cells[k + 1]` holds how many things are in bucket `k`,
/// `items` has one place for each, `bucket_of_thing[i]` is the bucket of thing `i`
/// ([`TOUCH_NONE`] for none). On return bucket `k` is `items[cells[k]..cells[k + 1]]`,
/// its things in increasing order.
#[allow(clippy::cast_possible_truncation)] // the things of a garment are u32 everywhere
fn group_by_bucket(cells: &mut [u32], items: &mut [u32], bucket_of_thing: &[u32]) {
    let table = cells.len() - 1;
    for k in 0..table {
        cells[k + 1] += cells[k];
    }
    // `cells[k + 1]` is the end of bucket `k`; filling backwards leaves it at its start,
    // which is where `cells[k]` has to point once every bucket is one place down.
    for (thing, &bucket) in bucket_of_thing.iter().enumerate().rev() {
        if bucket == TOUCH_NONE {
            continue;
        }
        let at = &mut cells[bucket as usize + 1];
        *at -= 1;
        items[*at as usize] = thing as u32;
    }
    // Now `cells[k + 1]` is the start of bucket `k`: shift down by one.
    for k in 0..table {
        cells[k] = cells[k + 1];
    }
    cells[table] = items.len() as u32;
}

/// Where two edges are against each other: `a b` and `c d`, given as `u = b − a`,
/// `v = d − c`, `r = a − c` (see the module, "Edge on edge").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Across {
    /// Where the line of `a b` is closest to the line of `c d`: at `a + s·u`.
    pub s: f32,
    /// Where the line of `c d` is closest to the line of `a b`: at `c + t·v`.
    pub t: f32,
    /// Unit normal of the two edges, `u × v` normalised.
    pub normal: Vec3,
    /// Height of the line of `a b` over the line of `c d` along `normal`, mm.
    pub height: f32,
    /// The two edges are across: not side by side ([`EDGE_ACROSS`]) and the two closest
    /// points inside them. Only then do `s`, `t`, `normal` and `height` mean something.
    pub over: bool,
    /// `r·(u × v) < 0`: the side of the pair, whatever it is worth where it is not across.
    pub back: bool,
}

/// [`Across`] of two edges. An edge of no length, two edges side by side and whatever is
/// not a number are not across.
///
/// The closest points of two lines (Ericson 2005, §5.1.8, written with the common normal
/// as in Goldman 1990, "Intersection of two lines in three-space", Graphics Gems I):
/// `r + s·u − t·v` is along `n = u × v`; crossed with `v` and with `u` and dotted with
/// `n` that gives `s = −(r × v)·n / |n|²` and `t = −(r × u)·n / |n|²`. Everything is taken
/// on differences of positions, as in [`foot`].
#[allow(clippy::many_single_char_names)] // the names of the module
#[must_use]
pub fn across(u: Vec3, v: Vec3, r: Vec3) -> Across {
    let n = u.cross(v);
    let nn = n.length_squared();
    let back = r.dot(n) < 0.0;
    // `|n|` is the two lengths times the sine of the angle. Not `<=` turned round: a NaN
    // must end here too.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(nn > EDGE_ACROSS * EDGE_ACROSS * u.length_squared() * v.length_squared()) {
        return Across {
            s: 0.0,
            t: 0.0,
            normal: Vec3::ZERO,
            height: 0.0,
            over: false,
            back,
        };
    }
    let s = -r.cross(v).dot(n) / nn;
    let t = -r.cross(u).dot(n) / nn;
    let length = nn.sqrt();
    let height = r.dot(n) / length;
    Across {
        s,
        t,
        normal: n / length,
        height,
        over: s > 0.0 && s < 1.0 && t > 0.0 && t < 1.0 && height.is_finite(),
        back,
    }
}

/// The square of the distance between the edges `a b` and `c d`, mm², given as
/// `u = b − a`, `v = d − c`, `r = a − c`, neither of no length.
///
/// Ericson 2005, §5.1.9: the closest point of the first line to the second, clamped to
/// the edge; the closest point of the second edge to that; and, where this one had to be
/// clamped too, the closest point of the first edge to it. For two parallel edges any
/// point of the first does for a start.
#[must_use]
pub fn apart2(u: Vec3, v: Vec3, r: Vec3) -> f32 {
    closest_on_edges(u, v, r).2.length_squared()
}

/// The closest points of two edges as [`apart2`] takes them: `s`, `t` and `P − Q`, with
/// `P = a + s·u` and `Q = c + t·v`, `s` and `t` from 0 to 1.
#[allow(clippy::many_single_char_names)] // the names of the book
#[must_use]
pub fn closest_on_edges(u: Vec3, v: Vec3, r: Vec3) -> (f32, f32, Vec3) {
    let a = u.length_squared();
    let e = v.length_squared();
    let f = v.dot(r);
    let c = u.dot(r);
    let b = u.dot(v);
    let denominator = a * e - b * b;
    let mut s = if denominator > 0.0 {
        ((b * f - c * e) / denominator).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut t = (b * s + f) / e;
    if t < 0.0 {
        t = 0.0;
        s = (-c / a).clamp(0.0, 1.0);
    } else if t > 1.0 {
        t = 1.0;
        s = ((b - c) / a).clamp(0.0, 1.0);
    }
    (s, t, r + u * s - v * t)
}

/// The table of the broad phase of the edges: every edge that has a length in the bucket
/// of the cell of its middle, cells of side `cell_side`.
fn fill_edge_table(edges: &mut Edges, pos: &[glam::Vec4], cell_side: f32) {
    let count = edges.ends.len();
    let table = edges.mask as usize + 1;
    edges.cells.clear();
    edges.cells.resize(table + 1, 0);
    edges.middle.clear();
    edges.middle.resize(count, glam::Vec4::ZERO);
    edges.edge_cell.clear();
    edges.edge_cell.resize(count, [0; 3]);
    edges.edge_bucket.clear();
    edges.edge_bucket.resize(count, TOUCH_NONE);
    edges.items.clear();
    for (e, &[a, b]) in edges.ends.iter().enumerate() {
        let (pa, pb) = (pos[a as usize].truncate(), pos[b as usize].truncate());
        let half = 0.5 * (pb - pa).length();
        // An edge of no length is across nothing: it is in no bucket. Not `<=` turned
        // round: a NaN must end here too.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(half > LENGTH_FLOOR_MM && half.is_finite()) {
            continue;
        }
        let middle = pa + (pb - pa) * 0.5;
        let cell = cell_of(middle, cell_side);
        let bucket = bucket_of(cell, edges.mask);
        edges.middle[e] = middle.extend(half);
        edges.edge_cell[e] = cell;
        edges.edge_bucket[e] = bucket;
        edges.cells[bucket as usize + 1] += 1;
        edges.items.push(0);
    }
    group_by_bucket(&mut edges.cells, &mut edges.items, &edges.edge_bucket);
}

/// The row of edge `e` from the table of [`fill_edge_table`]: the entries, the nearest
/// first, how many they are, and the square of the distance of the nearest edge that
/// found no place (`f32::MAX` for none). `old` is the row before, for the sides that are
/// kept.
#[allow(clippy::cast_possible_truncation)] // edge indices are u32 everywhere
#[allow(clippy::many_single_char_names)] // the names of the module: `a b` against `c d`
fn edge_row(
    edges: &Edges,
    pos: &[glam::Vec4],
    u: &TouchUniforms,
    cell_side: f32,
    e: usize,
    (old, tuning): (&[u32; TOUCH_SLOTS], &TouchTuning),
) -> ([(f32, u32); TOUCH_SLOTS], usize, f32) {
    let slots = (u.slots as usize).min(TOUCH_SLOTS);
    let reach2 = u.reach * u.reach;
    let ring = |v: u32| {
        let v = v as usize;
        &edges.ring_entries[edges.ring_offsets[v] as usize..edges.ring_offsets[v + 1] as usize]
    };
    let near_ring = |v: u32| {
        let v = v as usize;
        &edges.near_entries[edges.near_offsets[v] as usize..edges.near_offsets[v + 1] as usize]
    };
    let [a, b] = edges.ends[e];
    let (pa, pb) = (pos[a as usize], pos[b as usize]);
    let held = pa.w <= 0.0 && pb.w <= 0.0;
    let (ring_a, ring_b) = (ring(a), ring(b));
    let middle = edges.middle[e];
    let home = cell_of(middle.truncate(), cell_side);
    // The nearest so far, ordered: (squared distance, entry).
    let mut best = [(0.0_f32, TOUCH_NONE); TOUCH_SLOTS];
    let mut found = 0;
    let mut dropped = f32::MAX;
    for offset in 0..27_i32 {
        let cell = [
            home[0].wrapping_add(offset % 3 - 1),
            home[1].wrapping_add(offset / 3 % 3 - 1),
            home[2].wrapping_add(offset / 9 - 1),
        ];
        let bucket = bucket_of(cell, edges.mask) as usize;
        for &f in &edges.items[edges.cells[bucket] as usize..edges.cells[bucket + 1] as usize] {
            // A pair is in the row of its lower edge.
            if f as usize <= e || edges.edge_cell[f as usize] != cell {
                continue;
            }
            // Two edges are no closer than their middles less half of each.
            let other = edges.middle[f as usize];
            let far = u.reach + middle.w + other.w;
            // Not `>=` turned round: a NaN is not near.
            #[allow(clippy::neg_cmp_op_on_partial_ord)]
            if !((other.truncate() - middle.truncate()).length_squared() < far * far) {
                continue;
            }
            let [c, d] = edges.ends[f as usize];
            let (pc, pd) = (pos[c as usize], pos[d as usize]);
            if held && pc.w <= 0.0 && pd.w <= 0.0 {
                continue;
            }
            // AC-D4 on the edges: an end of one within the rings of an end of the other
            // (the relation of the rings is symmetric).
            let skipped =
                |row: &[u32]| row.binary_search(&c).is_ok() || row.binary_search(&d).is_ok();
            if skipped(ring_a) || skipped(ring_b) {
                continue;
            }
            let (along_e, along_f, from) = (
                pb.truncate() - pa.truncate(),
                pd.truncate() - pc.truncate(),
                pa.truncate() - pc.truncate(),
            );
            let distance2 = apart2(along_e, along_f, from);
            #[allow(clippy::neg_cmp_op_on_partial_ord)]
            if !(distance2 < reach2) {
                continue;
            }
            // (distance, index), compared exactly, as for the triangles.
            #[allow(clippy::float_cmp)]
            let before = |other: (f32, u32)| {
                distance2 < other.0 || (distance2 == other.0 && f < edge_of(other.1))
            };
            if found == slots {
                if slots == 0 || !before(best[slots - 1]) {
                    dropped = dropped.min(distance2);
                    continue;
                }
                dropped = dropped.min(best[slots - 1].0);
            } else {
                found += 1;
            }
            let now = across(along_e, along_f, from);
            let was = old
                .iter()
                .find(|&&entry| entry != TOUCH_NONE && edge_of(entry) == f);
            let back = match was {
                Some(&entry) if now.over || (tuning.ends && kept_at_ends(&now, distance2, u)) => {
                    entry & TOUCH_BACK != 0
                }
                _ => now.back,
            };
            let mut entry = if back { f | TOUCH_BACK } else { f };
            if tuning.graded.is_some() {
                // Level 1: an end of one within the ring of an end of the other.
                let close =
                    |row: &[u32]| row.binary_search(&c).is_ok() || row.binary_search(&d).is_ok();
                if close(near_ring(a)) || close(near_ring(b)) {
                    entry |= TOUCH_NEAR;
                }
            }
            if tuning.trial && on_trial(was.copied(), &now, u.thickness) {
                entry |= TOUCH_TRIAL;
            }
            let mut at = found - 1;
            while at > 0 && before(best[at - 1]) {
                best[at] = best[at - 1];
                at -= 1;
            }
            best[at] = (distance2, entry);
        }
    }
    (best, found, dropped)
}

/// Whether a pair of edges that is not across keeps its side with [`TouchTuning::ends`]:
/// not side by side, and closer than [`TOUCH_KEEP`] thicknesses.
#[inline]
fn kept_at_ends(now: &Across, distance2: f32, u: &TouchUniforms) -> bool {
    let keep = TOUCH_KEEP * u.thickness;
    now.normal != Vec3::ZERO && distance2 < keep * keep
}

/// AC-D14: whether a pair of edges is on trial after a refresh. One that comes into the
/// list already across and under the thickness is; one that was in it (`was`, its entry)
/// stays what it was.
#[inline]
fn on_trial(was: Option<u32>, now: &Across, thickness: f32) -> bool {
    match was {
        Some(entry) => entry & TOUCH_TRIAL != 0,
        None => now.over && now.height.abs() < thickness,
    }
}

/// The list of the edges made again (see the module, "Edge on edge"): row `e` becomes the
/// edges of a higher index closer to edge `e` than `u.reach`, with no end in the rows of
/// [`ring_rows`] of the ends of `e`, the `u.slots` nearest, ordered by (distance, index).
/// A pair of four pinned ends is in no row, nor is an edge of no length. The bit of an
/// edge that was in the row already is kept if the pair is across; every other gets the
/// side of now.
fn refresh_edges(edges: &mut Edges, pos: &[glam::Vec4], u: &TouchUniforms, tuning: &TouchTuning) {
    // Two edges within reach have their middles within the reach and half of each:
    // inside the cells round that of either while no edge is longer than the slack allows.
    let cell_side = u.reach + TOUCH_CELL_SLACK * edges.longest;
    fill_edge_table(edges, pos, cell_side);
    edges.crowded = 0;
    edges.left_out = f32::MAX;
    for e in 0..edges.ends.len() {
        let row = e * TOUCH_SLOTS..(e + 1) * TOUCH_SLOTS;
        let mut old = [TOUCH_NONE; TOUCH_SLOTS];
        old.copy_from_slice(&edges.rows[row.clone()]);
        edges.rows[row.clone()].fill(TOUCH_NONE);
        if edges.edge_bucket[e] == TOUCH_NONE {
            continue;
        }
        let (best, found, dropped) = edge_row(edges, pos, u, cell_side, e, (&old, tuning));
        for (slot, &(_, entry)) in edges.rows[row].iter_mut().zip(&best[..found]) {
            *slot = entry;
        }
        if dropped < f32::MAX {
            edges.crowded += 1;
            edges.left_out = edges.left_out.min(dropped.sqrt());
        }
    }
}

/// Makes the list again from the positions of now (AC-D5, AC-D7): on the GPU the passes
/// `cells.count`, `cells.fill` and `near`.
///
/// Row `v` becomes the triangles closer to vertex `v` than `u.reach`, not in row `v` of
/// `skip` ([`skip_rows`]) and not flat, the `u.slots` nearest, ordered by (distance,
/// index): the squared distance as [`foot`] gives it in `f32`, compared exactly. The bit of
/// a triangle that was in the row already is kept if the vertex is over the triangle or
/// within [`TOUCH_KEEP`] thicknesses of its border; every other gets the side the vertex
/// is on now (`(p − a)·n < 0` is behind). A pinned vertex gets an empty row.
///
/// After [`Near::watch_edges`] the list of the edges is made again too (see the module,
/// "Edge on edge").
///
/// `near` grows to the garment the first time and allocates nothing after.
pub fn refresh(
    near: &mut Near,
    state: &State,
    cloth: &Cloth<'_>,
    skip: Csr<'_>,
    u: &TouchUniforms,
) {
    refresh_tuned(near, state, cloth, skip, u, &TouchTuning::OFF);
}

/// [`refresh`] with the variations of `tuning` that the list has a part in
/// ([`TouchTuning::graded`], [`TouchTuning::trial`]), for the probe AC-T03c. With
/// [`TouchTuning::OFF`] it is [`refresh`], to the bit.
#[allow(clippy::cast_possible_truncation)] // triangle indices are u32 everywhere
pub fn refresh_tuned(
    near: &mut Near,
    state: &State,
    cloth: &Cloth<'_>,
    skip: Csr<'_>,
    u: &TouchUniforms,
    tuning: &TouchTuning,
) {
    debug_assert!(u.cell > 0.0, "the cell of the broad phase has a size");
    let pos = &state.pos;
    let tris = cloth.tris;
    let slots = (u.slots as usize).min(TOUCH_SLOTS);
    near.rows.resize(pos.len() * TOUCH_SLOTS, TOUCH_NONE);
    fill_table(near, pos, tris, u);
    if let Some(edges) = &mut near.edges {
        refresh_edges(edges, pos, u, tuning);
    }

    let reach2 = u.reach * u.reach;
    let keep = TOUCH_KEEP * u.thickness;
    for v in 0..pos.len() {
        let row = v * TOUCH_SLOTS..(v + 1) * TOUCH_SLOTS;
        let mut old = [TOUCH_NONE; TOUCH_SLOTS];
        old.copy_from_slice(&near.rows[row.clone()]);
        near.rows[row.clone()].fill(TOUCH_NONE);
        if pos[v].w <= 0.0 {
            continue;
        }
        let skipped = &skip.entries[skip.offsets[v] as usize..skip.offsets[v + 1] as usize];
        let home = cell_of(pos[v].truncate(), u.cell);
        // The nearest so far, ordered: (squared distance, entry).
        let mut best = [(0.0_f32, TOUCH_NONE); TOUCH_SLOTS];
        let mut found = 0;
        for offset in 0..27_i32 {
            let cell = [
                home[0].wrapping_add(offset % 3 - 1),
                home[1].wrapping_add(offset / 3 % 3 - 1),
                home[2].wrapping_add(offset / 9 - 1),
            ];
            let bucket = bucket_of(cell, u.mask) as usize;
            for &t in &near.items[near.cells[bucket] as usize..near.cells[bucket + 1] as usize] {
                if near.tri_cell[t as usize] != cell || skipped.binary_search(&t).is_ok() {
                    continue;
                }
                let Some((foot, _)) = foot_of(pos, tris, v, t as usize) else {
                    continue;
                };
                let distance2 = foot.away.length_squared();
                // Not `>=` turned round: a NaN is not near.
                #[allow(clippy::neg_cmp_op_on_partial_ord)]
                if !(distance2 < reach2) {
                    continue;
                }
                // (distance, index): the order does not depend on how the cells were
                // visited. The distances are compared exactly: a tie is a tie.
                #[allow(clippy::float_cmp)]
                let before = |other: (f32, u32)| {
                    distance2 < other.0 || (distance2 == other.0 && t < (other.1 & !TOUCH_BACK))
                };
                if found == slots {
                    if slots == 0 || !before(best[slots - 1]) {
                        continue;
                    }
                } else {
                    found += 1;
                }
                let kept = foot.over || distance2 < keep * keep;
                let was = old
                    .iter()
                    .find(|&&e| e != TOUCH_NONE && e & !TOUCH_BACK == t);
                let back = match was {
                    Some(&entry) if kept => entry & TOUCH_BACK != 0,
                    _ => foot.height < 0.0,
                };
                let entry = if back { t | TOUCH_BACK } else { t };
                let mut at = found - 1;
                while at > 0 && before(best[at - 1]) {
                    best[at] = best[at - 1];
                    at -= 1;
                }
                best[at] = (distance2, entry);
            }
        }
        for (slot, &(_, entry)) in near.rows[row].iter_mut().zip(&best[..found]) {
            *slot = entry;
        }
    }
}

/// Variations of the contact that the probe AC-T03 measures. **Not part of the contact as
/// specified**: [`TouchTuning::OFF`] is what [`touch`] and [`substep`] run, to the bit, and
/// what the shaders are checked against. A variation enters the product only by a decision
/// written in `docs/plans/autocollisione-note.md`.
#[allow(clippy::struct_excessive_bools)] // the levers of the probes, each on or off
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TouchTuning {
    /// Variant V2 of the plan: the triangle of a contact gets its reaction, `−β_i·w_i` of
    /// the multiplier on each corner, instead of waiting for its own vertices to touch
    /// something. A scatter: on the GPU it needs atomics, on the CPU a second sum per
    /// vertex. The correction of a vertex is then the mean over its own contacts and the
    /// reactions it got.
    pub reaction: bool,
    /// A lever of AC-T03: the thickness is [`TouchUniforms::thickness`] times the growth of
    /// the substep ([`Uniforms::growth`]), so that cloth that starts squashed under the
    /// thickness (D61) is not pushed apart before it has grown.
    pub thickness_grows: bool,
    /// Variant V3 of the plan: the contact of edge on edge besides that of the vertices
    /// (see the module, "Edge on edge"). It reads the list of the edges, which is there
    /// only after [`Near::watch_edges`]; without it nothing changes. The four ends of a
    /// pair get their corrections as the corners get the reactions of V2, a scatter.
    pub edges: bool,
    /// Static friction, the lever of the plan against contacts that keep the garment
    /// awake (R3): a contact holds against sliding as if the cloth were pressed by this
    /// many times its own weight besides what presses it (see the module, "Static
    /// friction"). 0 is off.
    pub stick: f32,
    /// Lever L3 of AC-T03c: a welded class is one point for the contact. See the module,
    /// "The levers of AC-T03c". It reads the classes of [`Near::weld`].
    pub welded: bool,
    /// Lever L1 of AC-T03c: the thickness, mm, of the pairs of edges that are near each
    /// other on the sewn garment, instead of the whole thickness. `None` is off.
    pub graded: Option<f32>,
    /// Lever L2 of AC-T03c: the push of a pair of edges fades towards the ends of the
    /// edges and towards edges side by side. It is whole from this far from the ends, as
    /// a part of the length of an edge ([`EDGE_FADE`] in the plan); 0 is off.
    pub fade: f32,
    /// AC-D14: a pair of edges that enters the list already across and under the
    /// thickness is on trial, and does not push until it has come apart.
    pub trial: bool,
    /// The lever of AC-T03d: the contact of two edges is that of the two segments, past
    /// their ends too. See the module, "The ends of the edges".
    pub ends: bool,
    /// AC-T02b: what is scattered (the reactions of [`TouchTuning::reaction`], the ends of
    /// the edges of [`TouchTuning::edges`]) is summed in fixed point, as the atomics of
    /// the shaders do. See the module, "The contact on the GPU". The static friction is
    /// not part of it: what only holds is summed as without it.
    pub fixed: bool,
    /// The contact gives back no speed ([`settled`]): what a contact repairs past stopping
    /// the approach of its two sides ([`spare`]) is a repair of the position and not a
    /// displacement of the substep.
    pub inelastic: bool,
    /// A deep contact weighs more in the mean of its vertex ([`deep_weight`]), so that a
    /// pull does not take one layer through another that many contacts hold.
    pub deep: bool,
    /// The mass of a vertex is split among its contacts ([`parts_of`]) instead of each
    /// contact being solved with the whole of it and the corrections averaged.
    pub split: bool,
}

impl TouchTuning {
    /// The contact as specified (V1: only the point moves; the thickness does not grow;
    /// no contact of edge on edge; the friction of the depth alone).
    pub const OFF: Self = Self {
        reaction: false,
        thickness_grows: false,
        edges: false,
        stick: 0.0,
        welded: false,
        graded: None,
        fade: 0.0,
        trial: false,
        ends: false,
        fixed: false,
        inelastic: false,
        deep: false,
        split: false,
    };

    /// The contact as it goes on the GPU (AC-T02b, AC-D12 as the fourth probe left it):
    /// V3, that is the reaction of V2 and the contact of edge on edge, with the ends of
    /// the edges, summed in fixed point. What `touch.wgsl` and `touch_edges.wgsl` are
    /// checked against, with the list made again every [`TOUCH_REFRESH_GPU`] substeps and
    /// the edges left out at [`EDGE_RINGS`].
    pub const GPU: Self = Self {
        reaction: true,
        edges: true,
        ends: true,
        fixed: true,
        inelastic: true,
        deep: true,
        split: true,
        ..Self::OFF
    };
}

/// What a vertex has moved in the substep, for the velocity, when it has moved `moved`
/// in all and `d` of that was a repair that stopped no approach: the mean of the
/// [`spare`] parts of its contacts. The contact is perfectly inelastic.
///
/// The velocity is read from the displacement of the substep (D65), so a correction added
/// to it whole becomes speed. That is right for the part that stops the two sides
/// approaching, and wrong for the rest: a pair that entered the list already under the
/// thickness, the mean of several contacts or a side that another constraint moved are
/// repaired by more than the approach of the substep, and the difference would leave as
/// a separating speed that nothing put in. The two sides part, fall back and are pushed
/// again: the folds of a skirt never rest (measured on the GPU, 2026-12-23:
/// abito-monospalla 38 at 137 mm/s after ten seconds). Macklin et al. 2014, "Unified
/// particle physics", on stabilization: an error of position repaired through the
/// velocity adds energy.
///
/// The two are told apart contact by contact, where the approach is known: of a depth
/// `δ` along `n̂`, with the sides `a = −(disp_P − disp_Q)·n̂` closer in this substep,
/// `clamp(a, 0, δ)` stops them and `δ − clamp(a, 0, δ)` is spare, along `n̂` alone. The
/// friction has no part in it. (The first form took `d` as the whole correction of the
/// vertex, friction included: what it cut along that slanted direction had a part across
/// the contact, and gave back some of the sliding the friction had just stopped. The seam
/// of gonna-ruota 38 at the waist then slipped at 20 to 40 mm/s for ever.)
///
/// Along the repair, `ŵ = d / |d|`, the vertex ends the substep having moved
/// `c = moved · ŵ`, of which the contact gave `|d|` for no approach. What is kept is
/// `c − clamp(c, 0, |d|)`: a vertex that something else moved back has no speed to lose,
/// and one that was leaving by itself keeps the speed it had. Across `ŵ` nothing changes.
///
/// It is taken at the end of the substep, after the skin, and not where the contact
/// moves the vertex: a vertex the contact presses into the skin is pushed back by the
/// skin, and the two must be counted together or the skin's half alone would be a speed.
/// The position keeps `d` whole.
#[must_use]
pub fn settled(moved: Vec3, d: Vec3) -> Vec3 {
    let size = d.length();
    // Written so that what is not a number is left as it would be without.
    let pushed = size > 0.0;
    if !pushed {
        return moved;
    }
    let way = d / size;
    moved - way * moved.dot(way).clamp(0.0, size)
}

/// The end of a substep with the inelastic contact ([`settled`]): after the skin, before
/// the velocity. `delta` holds, for every vertex, the mean of the parts of its corrections
/// that are no speed ([`touch_tuned`]).
pub fn settle(state: &mut State) {
    for (disp, delta) in state.disp.iter_mut().zip(&state.delta) {
        *disp = settled(disp.truncate(), delta.truncate()).extend(0.0);
    }
}

/// Substeps between two refreshes of the lists with the contact of [`TouchTuning::GPU`]
/// (AC-D12): the refresh every probe on the garments was measured at.
pub const TOUCH_REFRESH_GPU: u32 = 10;

impl Default for TouchTuning {
    fn default() -> Self {
        Self::OFF
    }
}

/// The pass of the contact, per vertex (`pos`, `disp`, `tris`, `near`, `delta`: 5
/// buffers), then the gathered correction is added as after any gather (`apply.wgsl`). See
/// the module for the constraint, the friction, the mean and the side.
///
/// It writes `near`: the bit of a triangle the vertex is beside follows the vertex. That is
/// the row of the vertex of the invocation, so the pass has no race.
///
/// `u` is the block of the substep, bound as in every pass; the contact as specified reads
/// nothing of it (the lever [`TouchTuning::thickness_grows`] reads its growth).
pub fn touch(
    state: &mut State,
    cloth: &Cloth<'_>,
    near: &mut Near,
    u: &Uniforms,
    t: &TouchUniforms,
) {
    touch_tuned(state, cloth, near, u, t, &TouchTuning::OFF);
}

/// What a contact does to its vertices.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// On the wrong side: it pushes back, alone.
    Through,
    /// Under the thickness: it pushes, with its friction.
    Push,
    /// Only touching, inside the band of the static friction: it holds against sliding
    /// where nothing pushes.
    Hold,
}

/// One contact of a vertex that touches.
#[derive(Clone, Copy)]
struct Press {
    /// What closes the contact, friction included, before it is shared out, mm.
    whole: Vec3,
    /// The part of it that is no speed ([`spare`]), mm.
    spare: Vec3,
    /// What it counts for in the mean of a vertex ([`deep_weight`]).
    weight: f32,
    /// What its corrections are summed by: `weight` for the mean, 1 with the split mass,
    /// where the part is in the denominator already.
    times: f32,
    /// `w_p + Σ β_i²·w_i`, each `w` times its [`parts_of`] if the mass is split: the point
    /// moves by `w_p` over this of `whole`, corner `i` by `−β_i·w_i` over this.
    denominator: f32,
    kind: Kind,
}

/// The contact of a vertex as its triangle has it: the corners, the share of the correction
/// each gets, and the contact.
type Reaction = ([usize; 3], [f32; 3], Press);

/// What a contact is solved with: the same for every contact of a pass.
#[derive(Clone, Copy)]
struct Law {
    /// Distance kept between two layers, mm.
    thickness: f32,
    /// Coulomb friction.
    friction: f32,
    /// A contact farther than the thickness by less than this still holds against
    /// sliding, mm ([`TOUCH_STICK_BAND`]); 0 as specified.
    band: f32,
    /// What the friction holds besides `μ` times the depth, as a depth, mm
    /// ([`TouchTuning::stick`]); 0 as specified.
    stuck: f32,
    /// [`TouchTuning::deep`].
    deep: bool,
    /// [`TouchTuning::split`].
    split: bool,
}

/// What closes a contact ([`Law::close`]).
struct Closing {
    whole: Vec3,
    spare: Vec3,
    weight: f32,
    kind: Kind,
}

/// The weights and the loads of the vertices, as a contact reads them.
#[derive(Clone, Copy)]
struct Masses<'a> {
    pos: &'a [glam::Vec4],
    /// Empty without [`TouchTuning::split`].
    load: &'a [f32],
}

impl Masses<'_> {
    /// The inverse mass of the part of vertex `i` that a contact of weight `weight` has.
    #[inline]
    fn part(&self, i: usize, weight: f32) -> f32 {
        let w = self.pos[i].w;
        self.load.get(i).map_or(w, |&n| w * parts_of(n, weight))
    }
}

impl Law {
    /// The law of a pass with the levers of `tuning`. With [`TouchTuning::OFF`] the band
    /// and the adhesion are 0, and adding them changes no bit.
    fn new(u: &Uniforms, t: &TouchUniforms, tuning: TouchTuning) -> Self {
        let thickness = if tuning.thickness_grows {
            t.thickness * u.growth
        } else {
            t.thickness
        };
        let on = tuning.stick > 0.0;
        Self {
            thickness,
            deep: tuning.deep,
            split: tuning.split,
            friction: t.friction,
            band: if on {
                TOUCH_STICK_BAND * thickness
            } else {
                0.0
            },
            // What a free fall of one substep under `stick` times the standard gravity
            // would press the contact by.
            stuck: if on {
                tuning.stick * GRAVITY_MM_S2 * u.dt * u.dt
            } else {
                0.0
            },
        }
    }

    /// What closes a contact that is `depth` under the thickness along the unit vector
    /// `direction`, when one side of it moved by `moved` against the other in this
    /// substep: the push, and Coulomb on what was moved across it (at most `μ` times the
    /// depth and the adhesion is taken away); and whether it pushes or only holds. `None`
    /// if the contact does not touch.
    #[inline]
    fn close(&self, direction: Vec3, depth: f32, moved: Vec3) -> Option<Closing> {
        // Not `<=` turned round: a NaN is no contact.
        #[allow(clippy::neg_cmp_op_on_partial_ord)]
        if !(depth > -self.band) {
            return None;
        }
        // Inside the band of the static friction there is nothing to push.
        let pushed = depth.max(0.0);
        let parting = moved.dot(direction);
        let along = moved - direction * parting;
        let taken =
            (self.friction * (pushed + self.stuck) / along.length().max(LENGTH_FLOOR_MM)).min(1.0);
        let kind = if depth > 0.0 { Kind::Push } else { Kind::Hold };
        Some(Closing {
            whole: direction * pushed - along * taken,
            spare: direction * spare(pushed, -parting),
            weight: if self.deep {
                deep_weight(pushed, self.thickness)
            } else {
                1.0
            },
            kind,
        })
    }
}

/// The contact of vertex `v` with the triangle of corners `corners` it is at `foot` of,
/// remembered behind it or in front; `None` if the two do not touch. See the module, "The
/// contact".
#[allow(clippy::similar_names)]
#[inline]
fn press(
    masses: Masses<'_>,
    disp: &[glam::Vec4],
    v: usize,
    corners: [usize; 3],
    foot: &Foot,
    back: bool,
    law: &Law,
) -> Option<Press> {
    let side = if back { -1.0 } else { 1.0 };
    let height = side * foot.height;
    let through = height < 0.0;
    let distance = foot.away.length();
    // Along which way the point is pushed, and how far it is along it. Over the triangle
    // on its side, the two answers are the same.
    let (direction, gap) = if through || foot.over || distance <= LENGTH_FLOOR_MM {
        (foot.normal * side, height)
    } else {
        (foot.away / distance, distance)
    };
    let depth = law.thickness - gap;
    let [beta_a, beta_b, beta_c] = foot.bary;
    let [ia, ib, ic] = corners;
    // Coulomb: of what the point moved across the contact in this substep, against the
    // point of the triangle it touches, at most `μ·depth` is taken away.
    let moved = disp[v].truncate()
        - (disp[ia].truncate() * beta_a
            + disp[ib].truncate() * beta_b
            + disp[ic].truncate() * beta_c);
    let closing = law.close(direction, depth, moved)?;
    let part = |i| masses.part(i, closing.weight);
    let denominator = (part(v)
        + beta_a * beta_a * part(ia)
        + beta_b * beta_b * part(ib)
        + beta_c * beta_c * part(ic))
    .max(DENOMINATOR_FLOOR);
    Some(Press {
        whole: closing.whole,
        spare: closing.spare,
        weight: closing.weight,
        times: if law.split { 1.0 } else { closing.weight },
        denominator,
        kind: if through { Kind::Through } else { closing.kind },
    })
}

/// Where the corrections that are scattered are summed, with how many they are: in `f32`
/// in the order they come, or in fixed point ([`TouchTuning::fixed`]).
enum Scatter<'a> {
    Float(&'a mut [glam::Vec4]),
    Fixed(&'a mut [[i32; 4]]),
}

/// The sums in fixed point as vectors and counts ([`pushed`]), vertex by vertex.
fn read_pushes(reaction: &mut [glam::Vec4], push: &[[i32; 4]]) {
    for (got, sum) in reaction.iter_mut().zip(push) {
        *got = pushed(*sum);
    }
}

impl<'a> Scatter<'a> {
    /// The sums of a pass: those in fixed point if `fixed`, else those in `f32`.
    fn into(fixed: bool, float: &'a mut [glam::Vec4], push: &'a mut [[i32; 4]]) -> Self {
        if fixed {
            Self::Fixed(push)
        } else {
            Self::Float(float)
        }
    }

    /// One more correction for vertex `i`, times its weight already if it is averaged, that
    /// counts for `weight`.
    #[inline]
    #[allow(clippy::cast_possible_truncation)] // a weight is at most `TOUCH_DEEP_WEIGHT`
    fn add(&mut self, i: usize, correction: Vec3, weight: f32) {
        match self {
            Self::Float(sums) => sums[i] += correction.extend(weight),
            Self::Fixed(sums) => {
                let [x, y, z] = push_of(correction);
                let sum = &mut sums[i];
                // Wrapping, as an atomic add.
                *sum = [
                    sum[0].wrapping_add(x),
                    sum[1].wrapping_add(y),
                    sum[2].wrapping_add(z),
                    sum[3].wrapping_add((weight * PUSH_PER_MM).round_ties_even() as i32),
                ];
            }
        }
    }
}

/// The pass of the contact of edge on edge (see the module, "Edge on edge"): every pair
/// of the list that is across and touches gives its four ends their part, summed with how
/// many they are (`w`) into `pushes`, or into `holds` if it only holds against sliding,
/// in the order of the edges and of their rows. The side of a pair that is not across
/// follows it. The levers of AC-T03c on the edges are here (see the module).
#[allow(clippy::many_single_char_names)] // the names of the module: `a b` against `c d`
fn touch_edges(
    edges: &mut Edges,
    masses: Masses<'_>,
    disp: &[glam::Vec4],
    pushes: &mut Scatter<'_>,
    spares: &mut Scatter<'_>,
    holds: &mut [glam::Vec4],
    (law, tuning): (&Law, &TouchTuning),
) {
    let pos = masses.pos;
    let rows = edges.rows.as_chunks_mut::<TOUCH_SLOTS>().0;
    for (row, ends) in rows.iter_mut().zip(&edges.ends) {
        let [a, b] = ends.map(|v| v as usize);
        for slot in row {
            let entry = *slot;
            if entry == TOUCH_NONE {
                break;
            }
            let f = edge_of(entry);
            // The level of the pair is static; the trial ends below.
            let level = entry & TOUCH_NEAR;
            let [c, d] = edges.ends[f as usize].map(|v| v as usize);
            let (pa, pc) = (pos[a].truncate(), pos[c].truncate());
            let (u, v) = (pos[b].truncate() - pa, pos[d].truncate() - pc);
            let now = across(u, v, pa - pc);
            if tuning.ends
                && !now.over
                && let Some((at, back)) = beyond_ends(&now, (u, v, pa - pc), entry, law)
            {
                *slot = level | if back { f | TOUCH_BACK } else { f };
                push_edges(
                    [a, b, c, d],
                    &at,
                    (masses, disp),
                    (pushes, spares, holds),
                    law,
                    1.0,
                );
                continue;
            }
            if !now.over {
                // Closest at an end, or side by side: the vertices have it, and the
                // side follows. A pair on trial has come apart: it is a pair like any.
                *slot = level | if now.back { f | TOUCH_BACK } else { f };
                continue;
            }
            let thickness = match tuning.graded {
                Some(graded) if level != 0 => graded,
                _ => law.thickness,
            };
            let mut back = entry & TOUCH_BACK != 0;
            if entry & TOUCH_TRIAL != 0 {
                // Not `<` turned round: a NaN stays on trial.
                #[allow(clippy::neg_cmp_op_on_partial_ord)]
                if !(now.height.abs() >= thickness) {
                    // Still across under the thickness: it does not push (AC-D14).
                    continue;
                }
                // A whole thickness apart: from here it is a pair like any, on the side
                // it is on now.
                back = now.back;
                *slot = level | if back { f | TOUCH_BACK } else { f };
            }
            let side = if back { -1.0 } else { 1.0 };
            let at = Meeting {
                s: now.s,
                t: now.t,
                direction: now.normal * side,
                depth: thickness - side * now.height,
            };
            let part = if tuning.fade > 0.0 {
                edge_fade(now.s, now.t, u, v, tuning.fade)
            } else {
                1.0
            };
            push_edges(
                [a, b, c, d],
                &at,
                (masses, disp),
                (pushes, spares, holds),
                law,
                part,
            );
        }
    }
}

/// Where and how two edges meet.
struct Meeting {
    /// The closest points are `a + s·u` and `c + t·v`.
    s: f32,
    t: f32,
    /// The unit vector the first edge is pushed along.
    direction: Vec3,
    /// How far the two are under the thickness along it, mm.
    depth: f32,
}

/// With [`TouchTuning::ends`], how two edges that are not across meet, and whether the
/// first is behind after the pass (see the module, "The ends of the edges"). `None` for
/// edges side by side and for what is not a number.
#[allow(clippy::many_single_char_names)] // the names of the module
#[inline]
fn beyond_ends(
    now: &Across,
    (u, v, r): (Vec3, Vec3, Vec3),
    entry: u32,
    law: &Law,
) -> Option<(Meeting, bool)> {
    if now.normal == Vec3::ZERO {
        return None;
    }
    let (s, t, away) = closest_on_edges(u, v, r);
    let distance = away.length();
    if !distance.is_finite() {
        return None;
    }
    let was = entry & TOUCH_BACK != 0;
    let kept = distance < TOUCH_KEEP * law.thickness;
    let back = if kept { was } else { now.back };
    let side = if back { -1.0 } else { 1.0 };
    let height = side * now.height;
    // Gone through past an end, or the two touch: the distance has no side, the normal has.
    let (direction, gap) = if height < 0.0 || distance <= LENGTH_FLOOR_MM {
        (now.normal * side, height)
    } else {
        (away / distance, distance)
    };
    let depth = law.thickness - gap;
    Some((
        Meeting {
            s,
            t,
            direction,
            depth,
        },
        back,
    ))
}

/// Gives the four ends `a b`, `c d` of two edges that meet at `at` their part of the
/// contact, times `part`.
#[inline]
fn push_edges(
    ends: [usize; 4],
    at: &Meeting,
    (masses, disp): (Masses<'_>, &[glam::Vec4]),
    (pushes, spares, holds): (&mut Scatter<'_>, &mut Scatter<'_>, &mut [glam::Vec4]),
    law: &Law,
    part: f32,
) {
    // `C = σ·(P − Q)·n̂ − h`: its gradients on `a`, `b`, `c`, `d` are `σ·n̂` times these, and
    // what `P` moved against `Q` is the same sum of the displacements.
    let gradients = [1.0 - at.s, at.s, at.t - 1.0, -at.t];
    let moved = ends
        .into_iter()
        .zip(gradients)
        .map(|(i, g)| disp[i].truncate() * g)
        .sum::<Vec3>();
    let Some(closing) = law.close(at.direction, at.depth, moved) else {
        return;
    };
    let whole = closing.whole * part;
    let still = closing.spare * part;
    let times = if law.split { 1.0 } else { closing.weight };
    let denominator = ends
        .into_iter()
        .zip(gradients)
        .map(|(i, g)| g * g * masses.part(i, closing.weight))
        .sum::<f32>()
        .max(DENOMINATOR_FLOOR);
    for (i, g) in ends.into_iter().zip(gradients) {
        let share = g * masses.pos[i].w / denominator;
        if closing.kind == Kind::Hold {
            holds[i] += (whole * share).extend(1.0);
        } else {
            pushes.add(i, whole * share * times, closing.weight);
            spares.add(i, still * share * times, closing.weight);
        }
    }
}

/// Lever L2 of AC-T03c: how much of its push a pair of edges gives, from 0 to 1, when the
/// two are closest at `s` and `t` of the edges `u` and `v`. It rises from 0 at an end of
/// either edge to 1 at `within` of its length from it ([`EDGE_FADE`]), and from 0 where the sine of
/// the two edges is [`EDGE_ACROSS`] to 1 at twice that: the contact of two edges does not
/// switch on at once where the pair becomes across, which is where the contact of the
/// vertices takes over.
#[inline]
#[must_use]
pub fn edge_fade(s: f32, t: f32, u: Vec3, v: Vec3, within: f32) -> f32 {
    let ramp = |x: f32| x.clamp(0.0, 1.0);
    let sine = (u.cross(v).length_squared() / (u.length_squared() * v.length_squared())).sqrt();
    ramp(s.min(1.0 - s) / within)
        * ramp(t.min(1.0 - t) / within)
        * ramp((sine - EDGE_ACROSS) / EDGE_ACROSS)
}

/// What the contacts of a pass are summed into besides `delta`.
struct Sums<'a> {
    /// Per vertex, the reactions of the triangles (V2); `None` as specified.
    reaction: Option<Scatter<'a>>,
    /// Per vertex, the parts of its corrections that are no speed ([`spare`]).
    spares: Scatter<'a>,
    /// Per vertex, what holds it where nothing pushes it; empty without the static
    /// friction.
    held: &'a mut [glam::Vec4],
}

/// The contacts of vertex `v`, of weight `w_point`, with the triangles of its `row`: the
/// sum of the corrections of those that push it (xyz) and how many they are (`w`). The
/// sides of the row follow the vertex as the module says, and `sums` get the reactions
/// and what only holds.
fn touch_vertex(
    masses: Masses<'_>,
    disp: &[glam::Vec4],
    tris: &[u32],
    v: usize,
    row: &mut [u32],
    law: &Law,
    sums: &mut Sums<'_>,
) -> glam::Vec4 {
    let pos = masses.pos;
    let w_point = pos[v].w;
    let keep = TOUCH_KEEP * law.thickness;
    // The contacts that push on the side they should be, those gone through and those
    // that only hold: the sum of the corrections (xyz) and their number (`w`).
    let (mut on_side, mut gone_through, mut holding) =
        (glam::Vec4::ZERO, glam::Vec4::ZERO, glam::Vec4::ZERO);
    // The row with the sides of now, written only if nothing went through.
    let mut fresh = [TOUCH_NONE; TOUCH_SLOTS];
    fresh.copy_from_slice(row);
    // The contacts of the row, for the reactions (V2).
    let mut presses: [Option<Reaction>; TOUCH_SLOTS] = [None; TOUCH_SLOTS];
    let mut count = 0;
    for (slot, &entry) in row.iter().enumerate() {
        if entry == TOUCH_NONE {
            break;
        }
        let tri = (entry & !TOUCH_BACK) as usize;
        let Some((foot, corners)) = foot_of(pos, tris, v, tri) else {
            continue;
        };
        let mut back = entry & TOUCH_BACK != 0;
        if !(foot.over || foot.away.length() < keep) {
            // Beside the triangle and clear of its border: the side follows.
            back = foot.height < 0.0;
            fresh[slot] = if back {
                entry | TOUCH_BACK
            } else {
                entry & !TOUCH_BACK
            };
        }
        let Some(press) = press(masses, disp, v, corners, &foot, back, law) else {
            continue;
        };
        let correction =
            (press.whole * (w_point / press.denominator) * press.times).extend(press.weight);
        match press.kind {
            Kind::Through => gone_through += correction,
            Kind::Push => on_side += correction,
            Kind::Hold => holding += correction,
        }
        let shares = [0, 1, 2].map(|k| -foot.bary[k] * pos[corners[k]].w / press.denominator);
        presses[count] = Some((corners, shares, press));
        count += 1;
    }
    // Gone through something: back first, and no side is taken again meanwhile. Else
    // what pushes; and only where nothing pushes, what holds.
    let kind = if gone_through.w > 0.0 {
        Kind::Through
    } else if on_side.w > 0.0 {
        Kind::Push
    } else {
        Kind::Hold
    };
    if kind != Kind::Through {
        row.copy_from_slice(&fresh);
    }
    if kind == Kind::Hold && holding.w > 0.0 {
        sums.held[v] += holding;
    }
    for (corners, shares, press) in presses[..count].iter().flatten() {
        if press.kind != kind {
            continue;
        }
        if kind != Kind::Hold {
            let own = press.spare * (w_point / press.denominator);
            sums.spares.add(v, own * press.times, press.weight);
        }
        let Some(reaction) = &mut sums.reaction else {
            continue;
        };
        for (&i, &share) in corners.iter().zip(shares) {
            if kind == Kind::Hold {
                sums.held[i] += (press.whole * share).extend(1.0);
            } else {
                reaction.add(i, press.whole * share * press.times, press.weight);
                sums.spares
                    .add(i, press.spare * share * press.times, press.weight);
            }
        }
    }
    if kind == Kind::Through {
        gone_through
    } else {
        on_side
    }
}

/// Lever L3: a welded class is one point. What its vertices got in `delta` is summed on
/// the class (at its first vertex, in `scratch`) and each gets the whole: the mean is then
/// that of every contact of the class, the same for all of them.
fn weld_sums(
    pos: &[glam::Vec4],
    delta: &mut [glam::Vec4],
    class: &[u32],
    scratch: &mut Vec<glam::Vec4>,
) {
    scratch.clear();
    scratch.resize(pos.len(), glam::Vec4::ZERO);
    for ((out, &class), pos) in delta.iter().zip(class).zip(pos.iter()) {
        if pos.w > 0.0 {
            scratch[class as usize] += *out;
        }
    }
    for ((out, &class), pos) in delta.iter_mut().zip(class).zip(pos.iter()) {
        if pos.w > 0.0 {
            *out = scratch[class as usize];
        }
    }
}

/// The end of a pass of the contact: every vertex moves by the mean of its corrections,
/// whose weighted sum is in `delta`. What is left in `delta` is the mean of the parts that
/// are no speed (their sum is in `spares`), for [`settle`].
///
/// With the mass split (`load` not empty) the parts are in the corrections already and
/// their sum moves the vertex ([`TOUCH_SPLIT_RELAX`]), unless it has more contacts than the load they were split
/// by: then the sum is scaled back by the one over the other, which for a vertex that had
/// none is the mean. `load` becomes that of this pass, or what is left of the one before
/// ([`TOUCH_LOAD_KEEP`]), in the units of the shader.
fn move_by_mean(state: &mut State, spares: &[glam::Vec4], load: &mut [f32]) {
    let State {
        pos, disp, delta, ..
    } = state;
    let moving = pos.iter_mut().zip(disp.iter_mut());
    for (i, (((pos, disp), delta), spare)) in moving.zip(delta.iter_mut()).zip(spares).enumerate() {
        let (d, spare) = if let Some(load) = load.get_mut(i) {
            let scale = if delta.w > 0.0 {
                delta.w.min(TOUCH_SPLIT_RELAX) * (load.max(1.0) / delta.w).min(1.0)
            } else {
                0.0
            };
            let kept = delta
                .w
                .max((*load * TOUCH_LOAD_KEEP).min(TOUCH_LOAD_KEPT_MOST));
            *load = (kept * PUSH_PER_MM).round_ties_even() / PUSH_PER_MM;
            (delta.truncate() * scale, spare.truncate() * scale)
        } else if delta.w > 0.0 {
            (delta.truncate() / delta.w, spare.truncate() / delta.w)
        } else {
            (Vec3::ZERO, Vec3::ZERO)
        };
        *delta = spare.extend(0.0);
        *pos = (pos.truncate() + d).extend(pos.w);
        *disp = (disp.truncate() + d).extend(0.0);
    }
}

/// [`touch`] with the variations of `tuning`, for the probe AC-T03. With
/// [`TouchTuning::OFF`] it is [`touch`], to the bit.
pub fn touch_tuned(
    state: &mut State,
    cloth: &Cloth<'_>,
    near: &mut Near,
    u: &Uniforms,
    t: &TouchUniforms,
    tuning: &TouchTuning,
) {
    let State {
        pos, disp, delta, ..
    } = state;
    let law = Law::new(u, t, *tuning);
    debug_assert_eq!(near.rows.len(), pos.len() * TOUCH_SLOTS, "a row per vertex");
    // What is scattered: the reactions of V2 and the ends of the edges of V3.
    let scatter = tuning.reaction || tuning.edges;
    let fixed = scatter && tuning.fixed;
    near.empty_sums(pos.len(), tuning);
    let masses = Masses {
        pos,
        load: &near.load,
    };
    // First half: per vertex, the sum of the corrections of its contacts (xyz) and how
    // many they are (`w`).
    let mut sums = Sums {
        reaction: tuning
            .reaction
            .then(|| Scatter::into(fixed, &mut near.reaction, &mut near.push)),
        spares: Scatter::into(fixed, &mut near.spares, &mut near.spare_push),
        held: &mut near.held,
    };
    for (v, (out, row)) in delta
        .iter_mut()
        .zip(near.rows.as_chunks_mut::<TOUCH_SLOTS>().0)
        .enumerate()
    {
        *out = if pos[v].w > 0.0 {
            touch_vertex(masses, disp, cloth.tris, v, row, &law, &mut sums)
        } else {
            glam::Vec4::ZERO
        };
    }
    if fixed {
        // What the probes look at, and what is added below, is the sum as a vector.
        read_pushes(&mut near.reaction, &near.push);
    }
    if let Some(parts) = &mut near.parts {
        parts.own.clear();
        parts.own.extend_from_slice(delta);
        parts.reaction.clear();
        parts.reaction.extend_from_slice(&near.reaction);
        parts.reaction.resize(pos.len(), glam::Vec4::ZERO);
    }
    if tuning.edges
        && let Some(edges) = &mut near.edges
    {
        let mut pushes = Scatter::into(fixed, &mut near.reaction, &mut near.push);
        let mut spares = Scatter::into(fixed, &mut near.spares, &mut near.spare_push);
        touch_edges(
            edges,
            masses,
            disp,
            &mut pushes,
            &mut spares,
            &mut near.held,
            (&law, tuning),
        );
        if fixed {
            read_pushes(&mut near.reaction, &near.push);
        }
    }
    if let Some(parts) = &mut near.parts {
        // What the edges added to the sums of the reactions.
        parts.edges.clear();
        parts
            .edges
            .extend(parts.reaction.iter().enumerate().map(|(v, before)| {
                near.reaction
                    .get(v)
                    .map_or(glam::Vec4::ZERO, |after| *after - *before)
            }));
    }
    if scatter {
        for ((out, got), pos) in delta.iter_mut().zip(&near.reaction).zip(pos.iter()) {
            // A pinned corner takes no reaction (its weight is 0) and is not moved.
            if pos.w > 0.0 {
                *out += *got;
            }
        }
    }
    // Where nothing pushes a vertex, what holds it.
    for ((out, held), pos) in delta.iter_mut().zip(&near.held).zip(pos.iter()) {
        if out.w <= 0.0 && pos.w > 0.0 {
            *out = *held;
        }
    }
    if tuning.welded && near.class.len() == pos.len() {
        weld_sums(pos, delta, &near.class, &mut near.reaction);
    }
    if fixed {
        read_pushes(&mut near.spares, &near.spare_push);
    }
    move_by_mean(state, &near.spares, &mut near.load);
}

/// One substep with the contact: [`cpu::substep`] with [`touch`] between the tapes and the
/// skin, which keeps the last word (AC-D1). The list is the one of the last [`refresh`].
pub fn substep<C: Collider + ?Sized>(
    state: &mut State,
    cloth: &Cloth<'_>,
    u: &Uniforms,
    scheme: StrainScheme,
    collider: &C,
    near: &mut Near,
    t: &TouchUniforms,
) {
    substep_tuned(
        state,
        cloth,
        u,
        scheme,
        collider,
        near,
        (t, &TouchTuning::OFF),
    );
}

/// [`substep`] with the variations of the contact `touch.1`, for the probe AC-T03. With
/// [`TouchTuning::OFF`] it is [`substep`], to the bit.
pub fn substep_tuned<C: Collider + ?Sized>(
    state: &mut State,
    cloth: &Cloth<'_>,
    u: &Uniforms,
    scheme: StrainScheme,
    collider: &C,
    near: &mut Near,
    touch: (&TouchUniforms, &TouchTuning),
) {
    substep_seen(
        state,
        cloth,
        u,
        scheme,
        collider,
        near,
        touch,
        &mut |_, _, _| {},
    );
}

/// The passes of a substep with the contact, as [`substep_seen`] shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pass {
    Predict,
    Strain,
    Bend,
    Links,
    Bands,
    /// The contact: [`touch_tuned`].
    Touch,
    /// The skin, after the last of its passes.
    Skin,
    Velocity,
}

/// [`substep_tuned`], showing the state to `seen` after every pass: for the probes that
/// ask which pass moves a vertex (AC-T03c). The substep is the same to the bit.
#[allow(clippy::too_many_arguments)] // a substep and who looks at it
pub fn substep_seen<C: Collider + ?Sized>(
    state: &mut State,
    cloth: &Cloth<'_>,
    u: &Uniforms,
    scheme: StrainScheme,
    collider: &C,
    near: &mut Near,
    touch: (&TouchUniforms, &TouchTuning),
    seen: &mut impl FnMut(Pass, &State, &Near),
) {
    cpu::predict(state, u);
    seen(Pass::Predict, state, near);
    match scheme {
        StrainScheme::Colored => cpu::strain_colored(state, cloth, u),
        StrainScheme::Jacobi => cpu::strain_jacobi(state, cloth, u),
    }
    seen(Pass::Strain, state, near);
    cpu::bend(state, cloth, u);
    seen(Pass::Bend, state, near);
    cpu::links(state, cloth, u);
    seen(Pass::Links, state, near);
    cpu::bands(state, cloth, u);
    seen(Pass::Bands, state, near);
    touch_tuned(state, cloth, near, u, touch.0, touch.1);
    seen(Pass::Touch, state, near);
    for _ in 0..SKIN_PASSES {
        cpu::collide(state, collider, u);
    }
    seen(Pass::Skin, state, near);
    if touch.1.inelastic {
        settle(state);
    }
    cpu::velocity(state, u);
    seen(Pass::Velocity, state, near);
}

/// What a step with the contact needs besides what [`cpu::step`] takes.
#[derive(Debug)]
pub struct Contact<'a> {
    pub near: &'a mut Near,
    /// The triangles each vertex never touches ([`skip_rows`]).
    pub skip: Csr<'a>,
    pub uniforms: TouchUniforms,
    /// Substeps between two refreshes of the list ([`TOUCH_REFRESH`]); 0 is off.
    pub refresh: u32,
    /// [`TouchTuning::OFF`] but in the probes.
    pub tuning: TouchTuning,
}

/// One step of [`cpu::STEP_SECONDS`] with the contact: the list is made again every
/// `contact.refresh` substeps, counted across the steps, and first of all before the first
/// substep after [`Near::new`] or [`Near::clear`]. With `contact.refresh` 0 it is
/// [`cpu::step`], to the bit. Allocates nothing once the list has seen the garment.
pub fn step<C: Collider + ?Sized>(
    state: &mut State,
    cloth: &Cloth<'_>,
    fabric: &Fabric,
    settings: &Settings,
    collider: &C,
    contact: &mut Contact<'_>,
) {
    if contact.refresh == 0 {
        cpu::step(state, cloth, fabric, settings, collider);
        return;
    }
    let uniforms = Uniforms::new(fabric, settings);
    for _ in 0..settings.substeps.max(1) {
        if contact.near.age >= contact.refresh {
            refresh_tuned(
                contact.near,
                state,
                cloth,
                contact.skip,
                &contact.uniforms,
                &contact.tuning,
            );
            contact.near.age = 0;
        }
        substep_tuned(
            state,
            cloth,
            &uniforms,
            settings.scheme,
            collider,
            contact.near,
            (&contact.uniforms, &contact.tuning),
        );
        contact.near.age = contact.near.age.saturating_add(1);
    }
}
