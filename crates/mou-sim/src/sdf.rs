//! Signed distance field of the skin, on a grid: what the cloth collides with (M4-T14, D67).
//!
//! The input is the skin as positions and triangles; the output a box of half floats, one
//! per node of a lattice of [`STEP_MM`], laid out as a 3D `r16float` texture ([`SdfGrid`]):
//! the distance from the skin in mm, negative inside. [`SdfGrid::sample_slope`] reads it as
//! the shader will (trilinear, clamped at the faces of the box), and with it the grid is a
//! [`Collider`](crate::cpu::Collider).
//!
//! # The grid
//!
//! Node `(i, j, k)` is at `origin + STEP_MM · (i, j, k)`. The nodes are on one lattice
//! whatever the body: whole steps from zero along y and z, and half a step off along x
//! ([`HALF_STEP`]), so their coordinates are whole millimetres, exact in `f32` and in
//! `f64`. The box holds the skin and [`BAND_CELLS`] nodes more on every side. Texel
//! `i + nx · (j + ny · k)`: rows along x, then y, then the layers along z.
//!
//! Half a step off along x because the body is symmetric about `x = 0`, and the hollows on
//! that plane (the cleft of the buttocks, between the breasts and the thighs) have it as
//! their middle: the two walls push opposite ways across it. The slope of a trilinear
//! blend jumps across the faces of the cells it is normal to. With a plane of nodes on
//! `x = 0` the jump is there, as large as that of the exact distance (the walls of the
//! cleft push 40 to 140 degrees apart): a vertex of a centre seam is pushed left and right
//! in turn. With `x = 0` half way between two planes of nodes the slope across it is the
//! difference of two nodes that mirror each other: none, and the push is along the
//! middle of the hollow, weaker than one (0.4 to 1), from 3 mm on one side to 3 mm on the
//! other. What it costs: a slit on the plane narrower than a step has no node in it and is
//! closed (inside), where a plane of nodes would have kept it open, and a cloth rests 1
//! to 6 mm farther out of the cleft than the exact distance would leave it
//! (`mou-core/tests/sdf_body.rs`, `the_slope_in_the_cleft`).
//!
//! # The band
//!
//! A node within [`BAND_MM`] of the skin holds its distance; one farther holds `±BAND_MM`,
//! with the right sign. Between the nodes the field is exact only where the eight nodes
//! round the point are in the band: within [`TRUSTED_MM`] of the skin. Farther it is a
//! value between the true one and the band, and deep inside or far outside a constant with
//! no slope.
//!
//! # Distance
//!
//! Every triangle is written on the nodes within the band of it, and a node keeps the least
//! (a scan conversion without a tree: the triangles of a body are a couple of steps wide and
//! the band four). Two bounds from below skip most pairs before the exact distance: the
//! sphere round the triangle, and the disc round it in its plane. While it is built a node
//! holds its distance as a whole number of [`QUANT_MM`], rounded to the nearest (which keeps
//! the order: the least of the rounded is the rounded least).
//!
//! The distance from a triangle is computed in `f32`: exact to some millionths of the size
//! of the triangle, a ten-thousandth of a millimetre on a body, but for a node on a long
//! thin face. The nearest point of a face comes from its barycentric coordinates (Ericson
//! 5.1.5), differences of products of four lengths over the square of twice the area, and
//! lands on the plane but off along the face, by up to about `f32::EPSILON · L · (L / h)²`
//! on a face `L` long and `h` high. A node off the plane sees the square of that; a node
//! on the face, or as near to it, holds it as its distance, never less than the true one.
//! On the bodies of the nine sizes (the thinnest faces 21 times as long as high) that is
//! 0.0007 mm at most, two quanta; on a face of 100 mm that is 1 mm high, 0.1 mm
//! (`mou-sim/tests/sdf.rs`, `a_node_on_a_long_thin_face`).
//!
//! # Sign
//!
//! The sign of a node is not asked of the nearest face. The skin is closed but it is not
//! always the border of a solid: where two parts press on each other (the breasts across the
//! plane of symmetry, the walls of the armpit, the thighs) it can go through itself or lie
//! flat on itself, and there the normal of the nearest face, or the pseudo-normal of the
//! nearest edge or vertex (Bærentzen and Aanæs 2005), points anywhere: a point 39 mm in
//! front of two faces turned over was "29 mm inside" (`mou-mesh/tests/body_form.rs`).
//!
//! The sign is the **winding number** of the skin round the node, a whole number that does
//! not look at the nearest face: 0 outside, 1 inside, 2 where two parts of the body overlap.
//! It is counted along the row of the node: the triangles a half line from the node towards
//! +x goes through, +1 where it leaves through the front of one and −1 where it enters
//! through the back (the sum of the signed crossings of a closed surface along any half
//! line is its winding number). A node is inside when the number is positive: the union of
//! the parts. One pass over the triangles gives every node of the grid its number, far ones
//! too, for the price of a byte a node while building.
//!
//! The two questions of a crossing are answered exactly (`robust`, Shewchuk 1997): whether
//! the line of the row goes through the triangle seen along x (`orient2d` of its three
//! sides), and whether a node of the row is before or after the plane of the triangle
//! (`orient3d`). A line that goes exactly through a side or a corner is taken as moved by
//! `(ε, ε²)` in `(y, z)` (the simulation of simplicity of Edelsbrunner and Mücke 1990): it
//! goes through exactly one of the triangles that share the side, so the count is that of a
//! line in general position. A node exactly on a triangle is on the skin and its sign does
//! not matter: its distance is zero, or on a long thin face the few quanta above, of
//! either sign.
//!
//! What the sign cannot give: inside an overlap the distance is from the nearest face, and
//! that face is inside the body, so the depth is underestimated there (it goes to zero on
//! the face, from below on both sides). From outside the field is the distance from the
//! union.
//!
//! A surface that is not closed has rows whose count does not come back to zero
//! ([`SdfStats::open_rows`]): their sign means nothing. (None is no proof that it is
//! closed: a row can lose two crossings that cancel through a hole seen edge on.) An
//! inside-out part has a negative number and is outside ([`SdfStats::inverted_nodes`]).
//!
//! # Work in slices
//!
//! [`SdfBuilder::start`] lays the grid out and [`SdfBuilder::advance`] does a number of
//! units of work, each of at most [`UNIT_WORK`] steps plus one layer of one triangle (the
//! cursor stops between the layers of a triangle, so a triangle as large as the grid does
//! not make a unit long); [`SdfBuilder::advance_within`] does as many as fit in a slice of
//! time. The result does not depend on how the work is cut. Nothing is allocated once the
//! buffers have held a grid of the size.
//!
//! # Bad data
//!
//! A triangle with a vertex that is not finite, farther than [`MAX_COORD_MM`] from the
//! origin or not among the positions is left out ([`SdfStats::skipped_triangles`]; the
//! surface is then open). A triangle without area counts for the distance as its sides and
//! has no crossings. A body larger than [`MAX_DIM`] nodes a side or [`MAX_NODES`] in all
//! gets a grid of its middle ([`SdfStats::clipped`]). No texel is ever NaN.

// The casts go between node indices, quantised distances and coordinates in mm, all far
// inside their ranges (see `MAX_COORD_MM`, `MAX_DIM`); exact comparisons of coordinates
// break the ties of the crossings; the short names are the usual ones of the geometry.
#![allow(
    clippy::float_cmp,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::many_single_char_names,
    clippy::similar_names
)]

use glam::{Vec3, Vec3A};
use robust::{Coord, Coord3D, orient2d, orient3d};

use crate::cpu::Collider;

/// Distance between two nodes of the grid, mm (D67).
pub const STEP_MM: f32 = 6.0;

/// The axes along which the nodes are half a step off zero (at `(i + ½) · STEP_MM`): x, so
/// that the plane of symmetry of the body is half way between two planes of nodes. See the
/// [module docs](self).
pub const HALF_STEP: [bool; 3] = [true, false, false];

/// Nodes of the band on each side of the skin.
pub const BAND_CELLS: u32 = 4;

/// A node holds its distance from the skin up to this, mm, and `±BAND_MM` beyond.
pub const BAND_MM: f32 = STEP_MM * BAND_CELLS as f32;

/// Between the nodes the field is the trilinear blend of exact distances within this of the
/// skin, mm: the band less the diagonal of a cell (`BAND_MM − √3 · STEP_MM`, rounded down).
pub const TRUSTED_MM: f32 = 13.6;

/// While it is built a node holds its distance as a whole number of these, mm.
pub const QUANT_MM: f32 = BAND_MM / 65535.0;

/// A vertex farther than this from the origin on some axis, mm, is not used: a kilometre.
/// Under it every coordinate and every index below is exact.
pub const MAX_COORD_MM: f32 = 1.0e6;

/// Most nodes on a side of the grid.
pub const MAX_DIM: u32 = 1024;

/// Most nodes of the grid: 32 MB of texels.
pub const MAX_NODES: usize = 1 << 24;

/// Steps of work in a unit ([`SdfBuilder::advance`]): a pair of a node and a triangle looked
/// at, a row of a triangle tested, a node finished; an exact distance counts as
/// [`EXACT_WORK`]. A quarter of a millisecond at most on the machine of the baseline.
pub const UNIT_WORK: u32 = 60_000;

/// Steps of work an exact distance from a triangle counts as.
pub const EXACT_WORK: u32 = 8;

/// Steps of work a candidate crossing counts as: three exact orientations and, for a
/// crossing, two more.
const CROSS_WORK: u32 = 24;

/// Squared sine of the smallest corner under which a triangle is a segment for the
/// distance: as `mou_math::closest_point_on_triangle`.
const DEGENERATE_SIN2: f32 = 1e-10;

const STEP: f64 = STEP_MM as f64;
const INV_QUANT: f32 = 65535.0 / BAND_MM;
const FAR: u16 = u16::MAX;

// ---------------------------------------------------------------------------
// Half floats
// ---------------------------------------------------------------------------

/// The bits of the half float nearest to `x` (IEEE 754 binary16, ties to even): what a texel
/// of an `r16float` texture holds.
pub fn f32_to_half(x: f32) -> u16 {
    let bits = x.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let man = bits & 0x007f_ffff;
    if exp == 0xff {
        // Infinity, or a NaN that stays one.
        return sign | 0x7c00 | if man == 0 { 0 } else { 0x0200 };
    }
    // The exponent of the half: 1 to 30 for a normal number.
    let e = exp - 127 + 15;
    if e >= 31 {
        return sign | 0x7c00;
    }
    if e <= 0 {
        // A subnormal half, or zero: the 24 bits of the mantissa moved right by 14 − e.
        if e < -10 {
            return sign;
        }
        let m = man | 0x0080_0000;
        let shift = (14 - e) as u32;
        let half = m >> shift;
        let rest = m & ((1 << shift) - 1);
        let tie = 1 << (shift - 1);
        let up = rest > tie || (rest == tie && half & 1 == 1);
        return sign | (half + u32::from(up)) as u16;
    }
    let half = ((e as u32) << 10) | (man >> 13);
    let rest = man & 0x1fff;
    let up = rest > 0x1000 || (rest == 0x1000 && half & 1 == 1);
    // A carry out of the mantissa goes into the exponent, as it should, up to infinity.
    sign | (half + u32::from(up)) as u16
}

/// The value of a half float given by its bits, exactly.
pub fn half_to_f32(half: u16) -> f32 {
    let sign = (u32::from(half) & 0x8000) << 16;
    let exp = u32::from(half >> 10) & 0x1f;
    let man = u32::from(half) & 0x03ff;
    match exp {
        0 => {
            // Zero or a subnormal: man · 2⁻²⁴.
            let value = man as f32 * (1.0 / 16_777_216.0);
            f32::from_bits(sign | value.to_bits())
        }
        31 => f32::from_bits(sign | 0x7f80_0000 | (man << 13)),
        _ => f32::from_bits(sign | ((exp + 112) << 23) | (man << 13)),
    }
}

// ---------------------------------------------------------------------------
// The grid
// ---------------------------------------------------------------------------

/// The field: a box of half floats. See the [module docs](self).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SdfGrid {
    /// Node `(0, 0, 0)`, mm.
    origin: Vec3,
    /// Nodes along x, y and z.
    dims: [u32; 3],
    /// One half float per node, rows along x, then y, then z.
    texels: Vec<u16>,
}

impl SdfGrid {
    /// A grid without nodes: everywhere far outside.
    pub fn new() -> Self {
        Self::default()
    }

    /// The field of a surface, built in one go in buffers of its own (tests, probes).
    pub fn build(positions: &[Vec3A], triangles: &[[u32; 3]]) -> Self {
        let mut builder = SdfBuilder::new();
        builder.start(positions, triangles);
        builder.advance(positions, triangles, u32::MAX);
        let mut grid = Self::new();
        builder.take(&mut grid);
        grid
    }

    /// Where node `(0, 0, 0)` is, mm: a whole number of [`STEP_MM`] on every axis, and half
    /// one more on those of [`HALF_STEP`].
    pub fn origin(&self) -> Vec3 {
        self.origin
    }

    /// Nodes along x, y and z: the size of the texture.
    pub fn dims(&self) -> [u32; 3] {
        self.dims
    }

    /// Nodes in all.
    pub fn len(&self) -> usize {
        self.texels.len()
    }

    /// Whether the grid has no node.
    pub fn is_empty(&self) -> bool {
        self.texels.is_empty()
    }

    /// The half floats, texel `i + nx · (j + ny · k)`.
    pub fn texels(&self) -> &[u16] {
        &self.texels
    }

    /// The texels as the bytes of an `r16float` 3D texture: `2 · nx` bytes a row, `ny` rows
    /// a layer, `nz` layers.
    pub fn bytes(&self) -> &[u8] {
        bytemuck::cast_slice(&self.texels)
    }

    /// The distance held by node `(i, j, k)`, mm; `BAND_MM` for a node that is not there.
    pub fn node(&self, i: u32, j: u32, k: u32) -> f32 {
        let [nx, ny, nz] = self.dims;
        if i >= nx || j >= ny || k >= nz {
            return BAND_MM;
        }
        half_to_f32(self.texels[i as usize + nx as usize * (j as usize + ny as usize * k as usize)])
    }

    /// Where node `(i, j, k)` is, mm.
    pub fn node_position(&self, i: u32, j: u32, k: u32) -> Vec3 {
        self.origin + STEP_MM * Vec3::new(i as f32, j as f32, k as f32)
    }

    /// The field of the union of what the grid holds and a ball: every node in reach holds
    /// the lesser of its distance and that from the ball. Exact outside the two; inside, the
    /// lesser of two depths, as where two parts of a body overlap (see the
    /// [module docs](self), "Sign"). A ball out of the grid, or not finite, changes nothing;
    /// nothing is allocated.
    pub fn add_ball(&mut self, centre: Vec3, radius: f32) {
        let reach = radius + BAND_MM;
        if self.texels.is_empty() || !centre.is_finite() || !reach.is_finite() {
            return;
        }
        // The nodes of an axis within reach: `[first, end)`, empty for a ball out of the grid.
        let span = |axis: usize| {
            let at = centre[axis] - self.origin[axis];
            let nodes = self.dims[axis] as f32;
            let first = ((at - reach) / STEP_MM).ceil().clamp(0.0, nodes);
            let end = ((at + reach) / STEP_MM).floor() + 1.0;
            first as u32..end.clamp(0.0, nodes) as u32
        };
        let (along, rows, layers) = (span(0), span(1), span(2));
        let [nx, ny, _] = self.dims.map(|n| n as usize);
        for k in layers {
            for j in rows.clone() {
                let row = nx * (j as usize + ny * k as usize);
                for i in along.clone() {
                    let distance = self.node_position(i, j, k).distance(centre) - radius;
                    let texel = &mut self.texels[row + i as usize];
                    if distance < half_to_f32(*texel) {
                        *texel = f32_to_half(distance.max(-BAND_MM));
                    }
                }
            }
        }
    }

    /// The field at `p`, mm, and its slope there, mm per mm: the trilinear blend of the
    /// eight nodes round `p` and the derivative of that blend (so the slope jumps from a
    /// cell to the next, across the faces it is normal to). Outside the box `p` is moved to
    /// the nearest point of it, as a sampler that clamps does, and the slope has no part
    /// along the axes it was moved on. Far from the skin the value is `±BAND_MM` and the
    /// slope zero.
    ///
    /// On the GPU the same value is `textureSampleLevel` with a linear sampler that clamps,
    /// at `((p − origin) / STEP_MM + 0.5) / dims`, up to the precision of its weights.
    pub fn sample_slope(&self, p: Vec3) -> (f32, Vec3) {
        let [nx, ny, nz] = self.dims;
        if self.texels.is_empty() || !p.is_finite() {
            return (BAND_MM, Vec3::ZERO);
        }
        let g = (p - self.origin) * (1.0 / STEP_MM);
        let (i0, i1, fx, in_x) = cell(g.x, nx);
        let (j0, j1, fy, in_y) = cell(g.y, ny);
        let (k0, k1, fz, in_z) = cell(g.z, nz);
        let (nx, ny) = (nx as usize, ny as usize);
        let at = |i: usize, j: usize, k: usize| half_to_f32(self.texels[i + nx * (j + ny * k)]);
        let (v000, v100) = (at(i0, j0, k0), at(i1, j0, k0));
        let (v010, v110) = (at(i0, j1, k0), at(i1, j1, k0));
        let (v001, v101) = (at(i0, j0, k1), at(i1, j0, k1));
        let (v011, v111) = (at(i0, j1, k1), at(i1, j1, k1));
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        // Along x on the four edges, then y, then z.
        let (x00, x10) = (mix(v000, v100, fx), mix(v010, v110, fx));
        let (x01, x11) = (mix(v001, v101, fx), mix(v011, v111, fx));
        let (y0, y1) = (mix(x00, x10, fy), mix(x01, x11, fy));
        let value = mix(y0, y1, fz);
        // The derivative on an axis: the differences along it, blended on the other two.
        let dx = mix(
            mix(v100 - v000, v110 - v010, fy),
            mix(v101 - v001, v111 - v011, fy),
            fz,
        );
        let dy = mix(x10 - x00, x11 - x01, fz);
        let dz = y1 - y0;
        let slope = Vec3::new(
            if in_x { dx } else { 0.0 },
            if in_y { dy } else { 0.0 },
            if in_z { dz } else { 0.0 },
        ) * (1.0 / STEP_MM);
        (value, slope)
    }
}

/// The two nodes round the grid coordinate `g` on an axis of `n` nodes, the weight of the
/// second, and whether `g` is within the box on that axis.
fn cell(g: f32, n: u32) -> (usize, usize, f32, bool) {
    let top = (n - 1) as f32;
    let inside = (0.0..=top).contains(&g);
    let g = g.clamp(0.0, top);
    let low = (g as u32).min(n.saturating_sub(2));
    let high = (low + 1).min(n - 1);
    (low as usize, high as usize, g - low as f32, inside)
}

impl Collider for SdfGrid {
    /// [`SdfGrid::sample_slope`] with the slope made a unit vector: up where there is no slope
    /// (far from the skin, or on a ridge deep inside).
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let (value, normal, _) = self.sample_steep(p);
        (value, normal)
    }

    fn sample_steep(&self, p: Vec3) -> (f32, Vec3, f32) {
        let (value, slope) = self.sample_slope(p);
        match slope.try_normalize() {
            Some(normal) => (value, normal, slope.length()),
            None => (value, Vec3::Y, 0.0),
        }
    }
}

// ---------------------------------------------------------------------------
// The builder
// ---------------------------------------------------------------------------

/// What a build found. Complete when the build is done.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SdfStats {
    /// Nodes along x, y and z.
    pub dims: [u32; 3],
    /// Nodes that hold a distance (within the band).
    pub band_nodes: u32,
    /// Nodes inside the skin.
    pub inside_nodes: u32,
    /// Nodes the skin winds round twice or more: two parts of the body overlap there.
    pub overlap_nodes: u32,
    /// Nodes the skin winds round backwards: inside a part turned inside out. Outside.
    pub inverted_nodes: u32,
    /// Rows whose count of crossings does not come back to zero: the surface is not closed
    /// and the sign of those rows means nothing, or the grid is clipped and its first node
    /// is inside.
    pub open_rows: u32,
    /// Triangles left out: a vertex not finite, too far or missing.
    pub skipped_triangles: u32,
    /// Whether the surface is larger than the largest grid.
    pub clipped: bool,
    /// Units of work done.
    pub units: u32,
    /// Steps of work in the longest unit: [`UNIT_WORK`] and what one layer of one triangle
    /// adds past it.
    pub longest_unit: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// Nothing started, or the grid taken.
    Idle,
    /// The signed crossings of each row: `cursor` is a triangle, `layer` a layer of it.
    Cross,
    /// The distances: the same cursors.
    Splat,
    /// Sign and distance into half floats: `cursor` is a row.
    Finish,
    /// The grid is ready.
    Done,
}

/// Builds an [`SdfGrid`] in slices, in buffers it keeps. See the [module docs](self).
#[derive(Clone, Debug)]
pub struct SdfBuilder {
    phase: Phase,
    cursor: usize,
    layer: u32,
    /// Node `(0, 0, 0)` in whole steps, less the half step of its axis.
    low: [i64; 3],
    /// Half a step, mm, on the axes that have one.
    off: [f64; 3],
    /// The grid being built; while building its texels are distances in [`QUANT_MM`].
    grid: SdfGrid,
    /// Per node while building: the crossings that end at it, then its winding number.
    wind: Vec<i8>,
    stats: SdfStats,
}

impl Default for SdfBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl SdfBuilder {
    pub fn new() -> Self {
        Self::with_half_steps(HALF_STEP)
    }

    /// A builder whose nodes are half a step off zero along the axes given, instead of
    /// [`HALF_STEP`]: for the measures that compare the two.
    pub fn with_half_steps(half: [bool; 3]) -> Self {
        Self {
            phase: Phase::Idle,
            cursor: 0,
            layer: 0,
            low: [0; 3],
            off: half.map(|h| if h { 0.5 * STEP } else { 0.0 }),
            grid: SdfGrid::new(),
            wind: Vec::new(),
            stats: SdfStats::default(),
        }
    }

    /// Starts the field of a surface: lays the grid out round it and clears the buffers
    /// (one pass over the triangles and one over the nodes). Whatever was being built is
    /// dropped. [`SdfBuilder::advance`] must then be given the same surface.
    pub fn start(&mut self, positions: &[Vec3A], triangles: &[[u32; 3]]) {
        let (mut min, mut max) = (Vec3A::INFINITY, Vec3A::NEG_INFINITY);
        let mut skipped = 0_u32;
        for &tri in triangles {
            if let Some(corners) = corners(positions, tri) {
                for p in corners {
                    min = min.min(p);
                    max = max.max(p);
                }
            } else {
                skipped = skipped.saturating_add(1);
            }
        }
        let mut clipped = false;
        let (mut low, mut dims) = ([0_i64; 3], [1_u32; 3]);
        if min.cmple(max).all() {
            for axis in 0..3 {
                // The last node at or before the least coordinate, the first at or after
                // the greatest, and the band beyond.
                let off = self.off[axis];
                let first = floor_step(f64::from(min[axis]) - off) - i64::from(BAND_CELLS);
                let last = -floor_step(off - f64::from(max[axis])) + i64::from(BAND_CELLS);
                let mut n = last - first + 1;
                if n > i64::from(MAX_DIM) {
                    clipped = true;
                    n = i64::from(MAX_DIM);
                }
                // A grid too small holds the middle of the surface.
                low[axis] = first + (last - first + 1 - n) / 2;
                dims[axis] = n as u32;
            }
            // Too many nodes in all: the longest side is halved until they fit.
            while dims.iter().map(|&n| n as usize).product::<usize>() > MAX_NODES {
                clipped = true;
                let axis = (0..3).max_by_key(|&a| dims[a]).unwrap_or(0);
                low[axis] += i64::from(dims[axis] / 4);
                dims[axis] -= dims[axis] / 2;
            }
        }
        let nodes = dims.iter().map(|&n| n as usize).product::<usize>();
        self.low = low;
        let node = |axis: usize| (low[axis] as f64 * STEP + self.off[axis]) as f32;
        self.grid.origin = Vec3::new(node(0), node(1), node(2));
        self.grid.dims = dims;
        self.grid.texels.clear();
        self.grid.texels.resize(nodes, FAR);
        self.wind.clear();
        self.wind.resize(nodes, 0);
        self.stats = SdfStats {
            dims,
            skipped_triangles: skipped,
            clipped,
            ..SdfStats::default()
        };
        self.phase = Phase::Cross;
        self.cursor = 0;
        self.layer = 0;
    }

    /// Does up to `max_units` units of the work started and returns whether the grid is
    /// ready. `positions` and `triangles` are those given to [`SdfBuilder::start`]. Nothing
    /// to do before a start or once done.
    pub fn advance(&mut self, positions: &[Vec3A], triangles: &[[u32; 3]], max_units: u32) -> bool {
        for _ in 0..max_units {
            let work = match self.phase {
                Phase::Idle | Phase::Done => break,
                Phase::Cross => self.cross_unit(positions, triangles),
                Phase::Splat => self.splat_unit(positions, triangles),
                Phase::Finish => self.finish_unit(),
            };
            self.stats.units += 1;
            self.stats.longest_unit = self.stats.longest_unit.max(work);
        }
        self.is_done()
    }

    /// [`SdfBuilder::advance`] by the clock: units one after the other until the grid is
    /// ready or the next would not fit in what is left of `slice_ms`, twice over, as long as
    /// the last took (the rule of the garment scene). At least one unit. `now` is a clock
    /// in milliseconds. Returns whether the grid is ready.
    pub fn advance_within(
        &mut self,
        positions: &[Vec3A],
        triangles: &[[u32; 3]],
        slice_ms: f64,
        now: impl Fn() -> f64,
    ) -> bool {
        let start = now();
        let mut before = start;
        loop {
            if self.advance(positions, triangles, 1) || !self.is_building() {
                return self.is_done();
            }
            let after = now();
            let unit = after - before;
            before = after;
            // A clock that is not a number ends the slice.
            let fits = after - start + 2.0 * unit <= slice_ms;
            if !fits {
                return false;
            }
        }
    }

    /// Whether the grid started is ready (and not taken yet).
    pub fn is_done(&self) -> bool {
        self.phase == Phase::Done
    }

    /// Whether a build is under way.
    pub fn is_building(&self) -> bool {
        matches!(self.phase, Phase::Cross | Phase::Splat | Phase::Finish)
    }

    /// What the build found: complete once [`SdfBuilder::is_done`].
    pub fn stats(&self) -> &SdfStats {
        &self.stats
    }

    /// The grid, once ready and until the next start: for an upload that keeps no copy.
    pub fn grid(&self) -> Option<&SdfGrid> {
        self.is_done().then_some(&self.grid)
    }

    /// Swaps the grid that is ready with `out` and returns true; `out` is left alone if
    /// none is. The buffer of the old `out` is the one the next build fills.
    pub fn take(&mut self, out: &mut SdfGrid) -> bool {
        if !self.is_done() {
            return false;
        }
        std::mem::swap(&mut self.grid, out);
        self.phase = Phase::Idle;
        true
    }

    fn next_triangle(&mut self) {
        self.cursor += 1;
        self.layer = 0;
    }

    /// Coordinate of node `i` of an axis, mm: exact.
    fn coord(&self, axis: usize, i: u32) -> f64 {
        (self.low[axis] + i64::from(i)) as f64 * STEP + self.off[axis]
    }

    /// The nodes of an axis within `[min, max]` mm, if any: exactly.
    fn span(&self, axis: usize, min: f64, max: f64) -> Option<(u32, u32)> {
        let n = i64::from(self.grid.dims[axis]);
        let off = self.off[axis];
        let first = (-floor_step(off - min) - self.low[axis]).max(0);
        let last = (floor_step(max - off) - self.low[axis]).min(n - 1);
        (first <= last).then_some((first as u32, last as u32))
    }

    /// A unit of the crossings. For each triangle seen along x, the rows whose line goes
    /// through it get the crossing at the last node before the plane of the triangle.
    fn cross_unit(&mut self, positions: &[Vec3A], triangles: &[[u32; 3]]) -> u32 {
        let [nx, ny, _] = self.grid.dims.map(|n| n as usize);
        let mut work = 0_u32;
        while work < UNIT_WORK {
            let Some(&tri) = triangles.get(self.cursor) else {
                self.phase = Phase::Splat;
                self.cursor = 0;
                self.layer = 0;
                break;
            };
            let Some(p) = corners(positions, tri) else {
                self.next_triangle();
                continue;
            };
            let p = p.map(|v| [f64::from(v.x), f64::from(v.y), f64::from(v.z)]);
            let [a, b, c] = p;
            // Which way the triangle faces along x: the sign of the x of its normal, exact.
            // Edge on, the line of a row (moved off its sides) never goes through it.
            let facing = orient2d(yz(a), yz(b), yz(c));
            let (min, max) = bounds(&p);
            let (Some((j0, j1)), Some((k0, k1)), true) = (
                self.span(1, min[1], max[1]),
                self.span(2, min[2], max[2]),
                facing != 0.0,
            ) else {
                work += 1;
                self.next_triangle();
                continue;
            };
            let k = k0.max(self.layer);
            if k > k1 {
                self.next_triangle();
                continue;
            }
            let front = facing > 0.0;
            let z = self.coord(2, k);
            for j in j0..=j1 {
                work += CROSS_WORK;
                let q = [self.coord(1, j), z];
                if side(a, b, q) != front || side(b, c, q) != front || side(c, a, q) != front {
                    continue;
                }
                // Nodes of the row strictly before the plane: those the crossing counts for.
                let before = self.nodes_before(&p, front, q);
                if before > 0 {
                    let row = nx * (j as usize + ny * k as usize);
                    let at = &mut self.wind[row + before as usize - 1];
                    *at = at.wrapping_add(if front { 1 } else { -1 });
                }
            }
            self.layer = k + 1;
        }
        work
    }

    /// How many nodes of the row at `q = (y, z)` are strictly before the plane of the
    /// triangle `p`, which the line of the row crosses: a guess from the plane in floating
    /// point, then the exact answer by `orient3d`, which is monotone along the row.
    fn nodes_before(&self, p: &[[f64; 3]; 3], front: bool, q: [f64; 2]) -> u32 {
        let [a, b, c] = *p;
        let nx = self.grid.dims[0];
        // `orient3d` is positive for a point under the plane, seen from where a, b, c turn
        // anticlockwise: behind a triangle that faces +x, before it along the row.
        let before = |i: u32| {
            let node = Coord3D {
                x: self.coord(0, i),
                y: q[0],
                z: q[1],
            };
            let under = orient3d(xyz(a), xyz(b), xyz(c), node);
            if front { under > 0.0 } else { under < 0.0 }
        };
        // Where the plane meets the line, from the normal: n · (x − a.x, q − a.yz) = 0.
        let (u, v) = (sub(b, a), sub(c, a));
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let x = a[0] - (n[1] * (q[0] - a[1]) + n[2] * (q[1] - a[2])) / n[0];
        let guess = if x.is_finite() {
            (((x - self.off[0]) / STEP).ceil() as i64 - self.low[0]).clamp(0, i64::from(nx)) as u32
        } else {
            0
        };
        // `guess` nodes are before the plane if node `guess − 1` is and node `guess` is not.
        let (mut low, mut high) = (0, nx);
        if guess > 0 {
            if before(guess - 1) {
                low = guess;
            } else {
                high = guess - 1;
            }
        }
        if low == guess && guess < nx {
            if before(guess) {
                low = guess + 1;
            } else {
                high = guess;
            }
        }
        // The guess was off (a triangle nearly edge on): bisection.
        while low < high {
            let mid = low + (high - low) / 2;
            if before(mid) {
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        low
    }

    /// A unit of the distances: each triangle on the nodes within the band of it.
    fn splat_unit(&mut self, positions: &[Vec3A], triangles: &[[u32; 3]]) -> u32 {
        let mut work = 0_u32;
        while work < UNIT_WORK {
            let Some(&tri) = triangles.get(self.cursor) else {
                self.phase = Phase::Finish;
                self.cursor = 0;
                self.layer = 0;
                break;
            };
            let Some(corners) = corners(positions, tri) else {
                self.next_triangle();
                continue;
            };
            work += 1;
            let splat = Splat::new(corners);
            let low = splat.centre - Vec3A::splat(splat.reach);
            let high = splat.centre + Vec3A::splat(splat.reach);
            let (Some(along), Some(across), Some((k0, k1))) = (
                self.span(0, f64::from(low.x), f64::from(high.x)),
                self.span(1, f64::from(low.y), f64::from(high.y)),
                self.span(2, f64::from(low.z), f64::from(high.z)),
            ) else {
                self.next_triangle();
                continue;
            };
            let k = k0.max(self.layer);
            if k > k1 {
                self.next_triangle();
                continue;
            }
            work += self.splat_layer(&splat, along, across, k);
            self.layer = k + 1;
        }
        work
    }

    /// A triangle on the nodes of layer `k` within the band of it, among those of the rows
    /// `across` and of the columns `along`. Returns the steps of work.
    fn splat_layer(&mut self, splat: &Splat, along: (u32, u32), across: (u32, u32), k: u32) -> u32 {
        let [nx, ny, _] = self.grid.dims.map(|n| n as usize);
        let origin = Vec3A::from(self.grid.origin);
        let (r, r2, normal) = (splat.r, splat.r2, splat.normal);
        // The triangle seen from node (0, 0, 0).
        let from = splat.centre - origin;
        let dz = k as f32 * STEP_MM - from.z;
        let mut work = 0_u32;
        for j in across.0..=across.1 {
            let dy = j as f32 * STEP_MM - from.y;
            // The nodes of the row inside the sphere of the band round the triangle.
            let across2 = dy * dy + dz * dz;
            let half2 = splat.reach * splat.reach - across2;
            work += 1;
            // Not `<=` the other way: a NaN skips the row.
            if half2.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
                continue;
            }
            let half = half2.sqrt();
            let first = (((from.x - half) / STEP_MM).ceil().max(along.0 as f32)) as u32;
            let last = (((from.x + half) / STEP_MM).floor().min(along.1 as f32)) as u32;
            if first > last {
                continue;
            }
            let row = nx * (j as usize + ny * k as usize);
            let lift = dy * normal.y + dz * normal.z;
            let texels = &mut self.grid.texels[row + first as usize..=row + last as usize];
            work += last - first + 1;
            for (i, texel) in (first..).zip(texels) {
                let dx = i as f32 * STEP_MM - from.x;
                let best = f32::from(*texel) * QUANT_MM;
                // Bound from below, the sphere: |p − centre| − r.
                let far2 = dx * dx + across2;
                let out = best + r;
                if far2 >= out * out {
                    continue;
                }
                // Bound from below, the disc: the height over the plane and how far past
                // the rim.
                let height = dx * normal.x + lift;
                let height2 = height * height;
                let flat2 = far2 - height2;
                let best2 = best * best;
                let bound2 = if flat2 > r2 {
                    let past = flat2.sqrt() - r;
                    height2 + past * past
                } else {
                    height2
                };
                if bound2 >= best2 {
                    continue;
                }
                work += EXACT_WORK;
                let p = origin + Vec3A::new(i as f32, j as f32, k as f32) * STEP_MM;
                let d2 = splat.distance2(p);
                // Not `>=`: a NaN changes nothing.
                if d2 < best2 {
                    // Rounded to the nearest quantum, which keeps the order: the least of
                    // the rounded distances is the rounded least distance.
                    let q = (d2.sqrt() * INV_QUANT + 0.5) as u32;
                    *texel = (*texel).min(q.min(u32::from(FAR)) as u16);
                }
            }
        }
        work
    }

    /// A unit of the end: row by row from the last node to the first, the crossings summed
    /// into winding numbers and each node written as a half float.
    fn finish_unit(&mut self) -> u32 {
        let [nx, ny, nz] = self.grid.dims.map(|n| n as usize);
        let rows = ny * nz;
        let (far_out, far_in) = (f32_to_half(BAND_MM), f32_to_half(-BAND_MM));
        let mut work = 0_u32;
        while work < UNIT_WORK {
            if self.cursor >= rows {
                self.phase = Phase::Done;
                break;
            }
            let row = self.cursor * nx;
            let texels = &mut self.grid.texels[row..row + nx];
            let wind = &mut self.wind[row..row + nx];
            let stats = &mut self.stats;
            let mut winding = 0_i8;
            for (texel, crossings) in texels.iter_mut().zip(wind.iter_mut()).rev() {
                winding = winding.wrapping_add(*crossings);
                *crossings = winding;
                let inside = winding > 0;
                stats.inside_nodes += u32::from(inside);
                stats.overlap_nodes += u32::from(winding > 1);
                stats.inverted_nodes += u32::from(winding < 0);
                *texel = if *texel == FAR {
                    if inside { far_in } else { far_out }
                } else {
                    stats.band_nodes += 1;
                    let distance = f32::from(*texel) * QUANT_MM;
                    // A node at no distance is +0 whatever its side.
                    f32_to_half(if inside && *texel != 0 {
                        -distance
                    } else {
                        distance
                    })
                };
            }
            // The first node of a row is outside the box of a closed surface.
            stats.open_rows += u32::from(winding != 0);
            work += nx as u32;
            self.cursor += 1;
        }
        work
    }
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

/// A triangle as the distances see it.
struct Splat {
    a: Vec3A,
    b: Vec3A,
    c: Vec3A,
    ab: Vec3A,
    ac: Vec3A,
    /// The triangle is in the disc of radius `r` round `centre` in its plane.
    centre: Vec3A,
    r: f32,
    r2: f32,
    /// The unit normal of the plane; zero for a triangle without area, whose disc is then
    /// the sphere.
    normal: Vec3A,
    /// Whether the triangle has area: if not it is its three sides.
    sound: bool,
    /// The nodes within the band are within this of the centre.
    reach: f32,
}

impl Splat {
    fn new([a, b, c]: [Vec3A; 3]) -> Self {
        let centre = (a + b + c) * (1.0 / 3.0);
        let r2 = (a - centre)
            .length_squared()
            .max((b - centre).length_squared())
            .max((c - centre).length_squared());
        let r = r2.sqrt();
        let (ab, ac, bc) = (b - a, c - a, c - b);
        let cross = ab.cross(ac);
        let n2 = cross.length_squared();
        let (ab2, ac2, bc2) = (
            ab.length_squared(),
            ac.length_squared(),
            bc.length_squared(),
        );
        let sound = n2 > DEGENERATE_SIN2 * ab2 * ac2 && n2 > DEGENERATE_SIN2 * ab2 * bc2;
        let normal = if sound {
            cross * n2.sqrt().recip()
        } else {
            Vec3A::ZERO
        };
        Self {
            a,
            b,
            c,
            ab,
            ac,
            centre,
            r,
            r2,
            normal,
            sound,
            reach: BAND_MM + r,
        }
    }

    /// Squared distance of `p` from the triangle.
    fn distance2(&self, p: Vec3A) -> f32 {
        if self.sound {
            triangle_distance2(p, self.a, self.b, self.ab, self.ac, self.c)
        } else {
            segment_distance2(p, self.a, self.b)
                .min(segment_distance2(p, self.b, self.c))
                .min(segment_distance2(p, self.c, self.a))
        }
    }
}

/// The corners of a triangle, if all three can be used.
fn corners(positions: &[Vec3A], tri: [u32; 3]) -> Option<[Vec3A; 3]> {
    let at = |v: u32| {
        let p = *positions.get(v as usize)?;
        (p.is_finite() && p.abs().max_element() <= MAX_COORD_MM).then_some(p)
    };
    Some([at(tri[0])?, at(tri[1])?, at(tri[2])?])
}

/// The greatest whole `i` with `i · STEP ≤ v`, exactly (`v` a coordinate within
/// [`MAX_COORD_MM`], less half a step or not: the difference and the products are exact).
fn floor_step(v: f64) -> i64 {
    let mut i = (v / STEP).floor() as i64;
    while i as f64 * STEP > v {
        i -= 1;
    }
    while (i + 1) as f64 * STEP <= v {
        i += 1;
    }
    i
}

fn bounds(p: &[[f64; 3]; 3]) -> ([f64; 3], [f64; 3]) {
    let [a, b, c] = *p;
    let min = std::array::from_fn(|i| a[i].min(b[i]).min(c[i]));
    let max = std::array::from_fn(|i| a[i].max(b[i]).max(c[i]));
    (min, max)
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn yz(p: [f64; 3]) -> Coord<f64> {
    Coord { x: p[1], y: p[2] }
}

fn xyz(p: [f64; 3]) -> Coord3D<f64> {
    Coord3D {
        x: p[0],
        y: p[1],
        z: p[2],
    }
}

/// Whether `q = (y, z)` is on the left of the side from `a` to `b` of a triangle seen
/// along x, exactly. On the line of the side, `q` is taken as `q + (ε, ε²)`: the sign of
/// the derivative of `orient2d(a, b, q)` along y, `a.z − b.z`, and where that is zero
/// along z, `b.y − a.y`. The same side walked from `b` to `a` answers the opposite, so of
/// two triangles that share it exactly one has `q` on its inner side.
fn side(a: [f64; 3], b: [f64; 3], q: [f64; 2]) -> bool {
    let turn = orient2d(yz(a), yz(b), Coord { x: q[0], y: q[1] });
    if turn != 0.0 {
        return turn > 0.0;
    }
    // Comparisons, not differences: exact. A side without length (both false) is of a
    // triangle without area seen along x, which is never asked.
    if a[2] == b[2] {
        b[1] > a[1]
    } else {
        a[2] > b[2]
    }
}

/// Squared distance of `p` from the triangle `a`, `b`, `c` (`ab = b − a`, `ac = c − a`),
/// which has area: the regions of Ericson, "Real-Time Collision Detection" 5.1.5 (corner,
/// side or face, told apart by dot products).
fn triangle_distance2(p: Vec3A, a: Vec3A, b: Vec3A, ab: Vec3A, ac: Vec3A, c: Vec3A) -> f32 {
    let ap = p - a;
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.length_squared();
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 {
        return bp.length_squared();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return (ap - ab * (d1 / (d1 - d3))).length_squared();
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 {
        return cp.length_squared();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return (ap - ac * (d2 / (d2 - d6))).length_squared();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return (bp - (c - b) * w).length_squared();
    }
    let scale = (va + vb + vc).recip();
    (ap - ab * (vb * scale) - ac * (vc * scale)).length_squared()
}

/// Squared distance of `p` from the segment `a`, `b`, which may be a point.
fn segment_distance2(p: Vec3A, a: Vec3A, b: Vec3A) -> f32 {
    let (ab, ap) = (b - a, p - a);
    let len2 = ab.length_squared();
    let t = if len2 > 0.0 {
        (ap.dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (ap - ab * t).length_squared()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The half nearest to `x` by looking: the neighbours of a candidate.
    fn nearest_half(x: f32) -> u16 {
        let guess = f32_to_half(x);
        let mut best = guess;
        for bits in [guess.wrapping_sub(1), guess.wrapping_add(1)] {
            if bits & 0x7c00 == 0x7c00 || (bits ^ guess) & 0x8000 != 0 {
                continue;
            }
            let (new, old) = (
                (f64::from(half_to_f32(bits)) - f64::from(x)).abs(),
                (f64::from(half_to_f32(best)) - f64::from(x)).abs(),
            );
            if new < old || (new == old && bits & 1 == 0 && best & 1 == 1) {
                best = bits;
            }
        }
        best
    }

    #[test]
    fn every_half_comes_back() {
        for bits in 0..=u16::MAX {
            let value = half_to_f32(bits);
            if value.is_nan() {
                assert!(half_to_f32(f32_to_half(value)).is_nan());
            } else {
                assert_eq!(f32_to_half(value), bits, "{bits:#06x} = {value}");
            }
        }
    }

    #[test]
    fn halves_are_the_known_ones() {
        for (value, bits) in [
            (0.0_f32, 0x0000_u16),
            (-0.0, 0x8000),
            (1.0, 0x3c00),
            (-2.0, 0xc000),
            (24.0, 0x4e00),
            (-24.0, 0xce00),
            (65504.0, 0x7bff),
            (65520.0, 0x7c00),
            (f32::INFINITY, 0x7c00),
            (5.960_464_5e-8, 0x0001),
            (2.980_232_2e-8, 0x0000),
            (2.980_232_6e-8, 0x0001),
            (6.103_515_6e-5, 0x0400),
        ] {
            assert_eq!(f32_to_half(value), bits, "{value}");
        }
    }

    #[test]
    fn a_half_is_the_nearest() {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        for _ in 0..200_000 {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            // Mostly the distances of a band, some anywhere.
            let x = if state & 1 == 0 {
                ((state >> 11) as f64 / (1_u64 << 53) as f64 * 60.0 - 30.0) as f32
            } else {
                f32::from_bits((state >> 32) as u32)
            };
            if x.is_finite() && x.abs() < 65000.0 {
                assert_eq!(f32_to_half(x), nearest_half(x), "{x}");
            }
        }
    }

    #[test]
    fn floors_of_steps_are_exact() {
        for (v, i) in [
            (0.0, 0),
            (5.999_999, 0),
            (6.0, 1),
            (-0.000_001, -1),
            (-6.0, -1),
            (-6.000_001, -2),
            (999_996.0, 166_666),
        ] {
            assert_eq!(floor_step(v), i, "{v}");
        }
    }
}
