//! The tailoring form: the surface a taut cloth rests on around the trunk
//! (decisions D42 and D43 of `docs/plans/M2-forma.md`; what was changed on
//! the way is in `docs/DECISIONS.md`, "M2-F01").
//!
//! The skin goes into hollows a cloth bridges: between the breasts, under
//! them, the navel, the groove of the spine, the folds in front of and
//! behind the armpit. The form is the body of a dress stand: the same
//! topology as the skin, every vertex of the trunk moved **outwards only**,
//! so that lines drawn on it and pieces flattened from it are those of the
//! cloth and not of the skin.
//!
//! **A tape measure across, a template of fixed radius down.**
//! - Every level section of the trunk becomes its convex hull: what a taut
//!   tape bridges disappears. It is the definition of the girths
//!   ([`MeasureDef::HullGirth`](super::refs::MeasureDef)).
//! - Along every meridian the profile is closed with a parabola of radius
//!   [`FORM_BRIDGE_RADIUS_MM`]: hollows sharper than that are filled (the
//!   fold under the breast, the fold under the belly, the rolls of the
//!   flank), wider ones stay (the hollow of the back).
//! - The template is **tied at the waist**, as a tape is tied round the
//!   waist of a dress stand: it bridges below the waist line and above it,
//!   never across it. On a heavy body the waist at the side is a crease
//!   sharper than the template, and a template rolled over it would make
//!   the waist of the form up to 7 mm longer than the measurement.
//!
//! # The lattice
//!
//! The form is a lattice of *rings* × *directions*, computed from the
//! positions of the body it is given.
//!
//! - The **rings** are level sections of the trunk, as many as the neutral
//!   body has every [`FORM_RING_STEP_MM`]: evenly spaced from just below
//!   the lowest vertex the form may move up to the waist line, and from
//!   there to just above the highest, so that the waist is a ring. A
//!   section is where the edges of the trunk cross the level.
//! - The **axis** is the vertical line `x = 0`, `z = ` the mean over the
//!   rings of the middle of their depth. The form moves a vertex level and
//!   radially from the axis (but see *Undercuts*): level sections stay
//!   level and the plane of symmetry stays a plane.
//! - The [`FORM_DIRECTIONS`] **directions** are evenly spaced on the diamond
//!   `|x| + |z| = 1` round the axis and not on the circle: a direction and
//!   the place of a point among the directions come from `+ − × ÷` alone,
//!   without sines or arc tangents, so native and WASM builds give the same
//!   bits.
//!
//! # The steps of [`apply_form`]
//!
//! 1. **Rows (the tape).** The convex hull of each section (Andrew's
//!    monotone chain, 1979, with the exact [`orient2d`]) is sampled where
//!    each direction leaves it.
//! 2. **Columns (the template).** In each direction the radii of the rings
//!    make a profile `r(y)`. Its closing by a parabola of curvature `1/R`
//!    is the lower envelope of the parabolas `c + (y − s)² / 2R` that lie
//!    above it (the grey-scale closing with a parabolic structuring
//!    function: van den Boomgaard, 1992). Subtracting `y² / 2R` turns every
//!    such parabola into a straight line, so the closing is the *upper
//!    convex hull* of the points `(y, r − y² / 2R)`, put back by adding
//!    `y² / 2R`: one monotone chain per column and side of the waist.
//!    Adding a straight line to a profile adds it to its closing, so a
//!    slanted profile is treated like an upright one.
//! 3. **Rows again.** Filling a column can leave a ring of the lattice with
//!    a dent between two filled columns, so the hull of each ring of the
//!    lattice is taken again (its nodes are already in order round the axis:
//!    one scan, Graham 1972), then the columns, [`FORM_CLOSING_ROUNDS`]
//!    times. Both steps only ever raise a node, so the rounds converge to
//!    the smallest lattice that is convex across and closed down.
//! 4. **Vertices.** A vertex of the trunk reads the lattice at its own
//!    height and in its own direction. It moves out to the lattice if it is
//!    inside it, and stays where it is otherwise, to the bit.
//!
//! **Reading the lattice.** Between two directions the *reciprocal* of the
//! radius, measured in units of the diamond, is interpolated. The reciprocal
//! radius is the gauge (Minkowski functional) of the hull, which is linear
//! along a side of the diamond wherever the hull is straight: the reading is
//! the chord between two nodes, exact on a bridge and never beyond the hull.
//! Between two rings the radius is interpolated: the straight segment
//! between the two chords. On a convex body both are inside the body, so a
//! convex body is its own form.
//!
//! # Undercuts
//!
//! Where a breast hangs below its own fold, a level section meets the skin
//! three times in the same direction: the front of the breast, its
//! underside and the chest behind. Moved out level, the three would land on
//! the same place of the form and the faces of the underside would be
//! turned over. So the skin under the lobe is **gathered below it**.
//!
//! This is the one place where points fixed on the topology are used,
//! because "under the lobe" is said of the cloth of the skin, not of space:
//! on the neutral body, level rings every [`FORM_RING_STEP_MM`] and, on
//! each, the point where each direction leaves its hull. The points of a
//! direction are a meridian of the skin. On another body their heights are
//! made increasing along each meridian by lowering: a point that is above
//! the next one up is brought [`FORM_MIN_RING_STEP_MM`] under it (and one
//! that is under it by less than half a millimetre starts to come down, so
//! that the heights stay continuous). Lowering, not averaging: the lowest
//! point of the lobe stays where it is and what is behind and under it
//! comes down to its height. A vertex takes the lowering of its place on
//! the neutral body, then reads the lattice at the height it comes down to:
//! the bridge from the lobe to the body below.
//!
//! The lowering is exactly zero wherever the meridians go up: everywhere on
//! the bodies of the sizes, but for 0.02 mm under the breast of size 54. It
//! unfolds a lobe that hangs by a few centimetres; under one that hangs
//! more (the ends of the bust and underbust sliders) faces are still turned
//! over where the gathered skin meets the rest: [`FormStats::folded_mm2`]
//! says how much.
//!
//! # Mirror images
//!
//! The form of a body that is its own mirror image through `x = 0` is its
//! own mirror image **to the bit**: a garment is cut on the fold of its
//! middle line, and a line mirrored onto the other half must be a line of
//! the same surface. The steps above are symmetric as mathematics and not
//! as arithmetic: an edge and its mirror image are cut from opposite ends,
//! a direction of the diamond and its mirror image are `a` and
//! `1 − (1 − a)`, the hull of a section is walked the other way round. The
//! two vertices of a pair then get lifts that differ in their last bits
//! (130 to 170 pairs on each of the sizes, of some 340 that move), which
//! the rounding to `f32` nearly always hides: nearly. So the stencil knows the pairs (the vertices at
//! mirror places on the neutral body), and where the skin of the two is a
//! mirror image to the bit both take one lift: the **larger** of the two,
//! so that neither comes inside its own reading of the lattice, and the
//! deeper of the two lowerings. A vertex of the plane moves in the plane.
//! A body that is not its own mirror image is not touched by this.
//!
//! # Where the form applies
//!
//! Each vertex has a weight in `[0, 1]`, from the neutral body: one on the
//! trunk, fading to zero from the hip line down to
//! [`FORM_CROTCH_CLEARANCE_MM`] above the crotch, from the middle of the
//! armhole up to the height of the shoulder points, and over
//! [`FORM_FADE_MM`] towards the faces that are not trunk (the arms). A
//! vertex with weight zero is the skin, to the bit: legs, arms, shoulders,
//! neck, head.
//!
//! [`apply_form`] is a pure function of the positions: no history, fixed
//! orders, no hash map, only `+ − × ÷ √` in `f64`. It allocates nothing once
//! the [`FormWorkspace`] has been used with the stencil (the points of the
//! sections have room for four times those of the neutral body).

// x and z are the level coordinates, a and b the ends of an edge, j a
// direction, t and s parameters along a segment.
#![allow(clippy::many_single_char_names)]

use std::collections::BinaryHeap;

use glam::{DVec2, Vec3A};
use mou_math::orient2d;

use super::asset::BodyAsset;
use super::mirror::pair_vertices;
use super::refs::{LandmarkKey, RefLineKey};
use super::zones::FaceZone;
use crate::ids::VertexId;
use crate::topology::Topology;

/// Distance between two rings of the lattice on the neutral body, mm.
pub const FORM_RING_STEP_MM: f64 = 10.0;

/// Directions of the lattice round the axis; a multiple of four.
pub const FORM_DIRECTIONS: usize = 96;

/// Radius of the template that closes the profiles, mm: a hollow of a
/// profile sharper than this is bridged, a wider one is kept. The hollow of
/// the back has a radius of about 450 mm.
pub const FORM_BRIDGE_RADIUS_MM: f64 = 120.0;

/// Over how many millimetres the form fades into the skin towards the faces
/// that are not trunk.
pub const FORM_FADE_MM: f64 = 40.0;

/// How far above the crotch the form ends, mm. Under that the legs part and
/// the skin between them faces the axis: moving it away from the axis would
/// move it into the body.
pub const FORM_CROTCH_CLEARANCE_MM: f64 = 40.0;

/// Distance in height the form leaves between two points of a meridian
/// that an undercut has put in the wrong order, mm: what the skin under a
/// lobe is gathered into (see the [module docs](self)). With 1 or 2 mm the
/// faces of the gathered skin are so thin that some end up turned over.
pub const FORM_MIN_RING_STEP_MM: f64 = 3.0;

/// Two points of a meridian closer in height than this, mm, are where an
/// undercut begins: the lower one starts to come down. The steepest fold of
/// the bodies of the sizes (under the breast of size 54) leaves 0.9 mm.
const FORM_LOWERING_GAP_MM: f64 = 0.5;

/// How many times columns and rows are closed in turn. Measured on the
/// bodies of the sizes, against eight rounds: one round leaves the lattice
/// up to 0.67 mm short (size 54), two 0.23 mm, three 0.06 mm.
pub const FORM_CLOSING_ROUNDS: usize = 2;

/// A vertex counts as lifted when the form moves it by more than this, mm.
pub const FORM_LIFTED_MM: f32 = 0.01;

/// Directions per side of the diamond.
const QUADRANT: usize = FORM_DIRECTIONS / 4;

/// Reciprocal radius of a node no hull reaches: a radius of zero, which
/// lifts nothing. Finite, so that interpolating it never gives a NaN.
const NO_REACH: f64 = 1e30;

/// How far above and below the span, on the neutral body, an edge may be
/// and still be looked at for the sections, mm: on another size the levels
/// are elsewhere.
const EDGE_MARGIN_MM: f64 = 200.0;

/// Room for the points of the sections, in multiples of those of the
/// neutral body.
const SECTION_ROOM: usize = 4;

/// Why a [`FormStencil`] cannot be built.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FormError {
    #[error("positions or faces do not fit the topology, or a position is not finite")]
    NotABody,
    #[error("the body has no crotch, underarm or shoulder landmark, or no hip or waist line")]
    NoLandmarks,
    #[error("the span of the form is not finite or not in order")]
    Span,
    /// The points of the ring do not go round the axis: the trunk is open
    /// there, or the span reaches beyond it.
    #[error("ring {ring} of the form does not go round the axis of the trunk")]
    Ring { ring: usize },
}

/// Where the form applies along the height of the neutral body, mm:
/// nothing at `bottom_mm` and below, everything from `full_from_mm` to
/// `full_to_mm`, nothing at `top_mm` and above, with a smooth step between.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FormSpan {
    pub bottom_mm: f64,
    pub full_from_mm: f64,
    pub full_to_mm: f64,
    pub top_mm: f64,
    /// The height the template is tied at (the waist line), at least
    /// [`FORM_RING_STEP_MM`] inside the span; `None` for a shape without a
    /// waist.
    pub tie_mm: Option<f64>,
}

impl FormSpan {
    /// The weight of a vertex at height `y` of the neutral body.
    fn weight(&self, y: f64) -> f64 {
        if y <= self.bottom_mm || y >= self.top_mm {
            0.0
        } else if y < self.full_from_mm {
            smoothstep((y - self.bottom_mm) / (self.full_from_mm - self.bottom_mm))
        } else if y > self.full_to_mm {
            smoothstep((self.top_mm - y) / (self.top_mm - self.full_to_mm))
        } else {
            1.0
        }
    }

    fn is_valid(&self) -> bool {
        let all = [
            self.bottom_mm,
            self.full_from_mm,
            self.full_to_mm,
            self.top_mm,
        ];
        let tied = self.tie_mm.is_none_or(|tie| {
            tie >= self.bottom_mm + FORM_RING_STEP_MM && tie <= self.top_mm - FORM_RING_STEP_MM
        });
        all.iter().all(|y| y.is_finite())
            && self.bottom_mm < self.full_from_mm
            && self.full_from_mm <= self.full_to_mm
            && self.full_to_mm < self.top_mm
            && tied
    }
}

/// `3t² − 2t³` on `[0, 1]`: from 0 to 1 without slope at either end.
pub(super) fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What the form did to a body.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FormStats {
    /// The largest displacement of a vertex, mm.
    pub max_lift_mm: f32,
    /// How many vertices moved by more than [`FORM_LIFTED_MM`].
    pub lifted: u32,
    /// Area, on the form, of the faces the form has turned inside out, mm²:
    /// those that face the axis of the trunk and are more than a right
    /// angle away from where they faced on the skin. There the surface
    /// doubles back on itself: a hollow so narrow that its two walls end
    /// on the same bridge. (A face of an undercut that the form unfolds
    /// also turns by more than a right angle, but ends facing outwards.)
    pub folded_mm2: f32,
    /// How many pairs of mirror vertices had two lifts that were not the
    /// same number and were given one (see *Mirror images* in the
    /// [module docs](self)). The differences are in the last bits of an
    /// `f64`: a count for the tests, of no use to a caller.
    pub evened: u32,
}

/// A direction of the lattice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Direction {
    /// On the diamond: `|x| + |z| = 1`.
    x: f64,
    z: f64,
    /// Euclidean length of `(x, z)`: millimetres per unit of the diamond.
    pub(super) len: f64,
    /// The unit vector along `(x, z)`.
    unit_x: f64,
    unit_z: f64,
}

/// Direction `j` of [`FORM_DIRECTIONS`]: evenly spaced along the sides of
/// the diamond, starting on `+x` and turning towards `+z`.
#[allow(clippy::cast_precision_loss)]
pub(super) fn direction(j: usize) -> Direction {
    let a = (j % QUADRANT) as f64 / QUADRANT as f64;
    let (x, z) = match j / QUADRANT {
        0 => (1.0 - a, a),
        1 => (-a, 1.0 - a),
        2 => (a - 1.0, -a),
        _ => (a, a - 1.0),
    };
    let len = (x * x + z * z).sqrt();
    Direction {
        x,
        z,
        len,
        unit_x: x / len,
        unit_z: z / len,
    }
}

/// Where the direction of `(dx, dz)` is on the diamond, in `[0, 4)`: the
/// number of sides gone round from `+x` towards `+z`. Direction `j` is at
/// `j / QUADRANT`. A pseudo-angle: monotone in the angle, and linear along
/// each side. NaN for the null vector.
fn diamond(dx: f64, dz: f64) -> f64 {
    let s = dx.abs() + dz.abs();
    if dx > 0.0 && dz >= 0.0 {
        dz / s
    } else if dx <= 0.0 && dz > 0.0 {
        1.0 - dx / s
    } else if dx < 0.0 && dz <= 0.0 {
        2.0 - dz / s
    } else {
        3.0 + dx / s
    }
}

/// Between which two directions `(dx, dz)` is, and how far from the first
/// towards the second, in `[0, 1]`.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]
pub(super) fn between_directions(dx: f64, dz: f64) -> (usize, usize, f64) {
    let place = diamond(dx, dz) * QUADRANT as f64;
    // A NaN is direction zero.
    let j = (place as usize).min(FORM_DIRECTIONS - 1);
    let turn = (place - j as f64).clamp(0.0, 1.0);
    let next = if j + 1 == FORM_DIRECTIONS { 0 } else { j + 1 };
    (j, next, if turn.is_nan() { 0.0 } else { turn })
}

#[inline]
fn cross(a: DVec2, b: DVec2) -> f64 {
    a.x * b.y - a.y * b.x
}

/// [`orient2d`], with the same sign, faster: the plain determinant when it
/// is clear of its own rounding, the exact predicate otherwise. The error
/// of the determinant computed this way is at most `(3 + 16ε)ε` times the
/// sum of the two products in absolute value (Shewchuk, 1997), about
/// `3.4e-16` of it: a thousand times that is beyond doubt.
#[inline]
pub(super) fn turn(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    let (left, right) = ((b.x - a.x) * (c.y - a.y), (b.y - a.y) * (c.x - a.x));
    let det = left - right;
    if det.abs() > 1e-12 * (left.abs() + right.abs()) {
        det
    } else {
        orient2d(a, b, c)
    }
}

#[allow(clippy::cast_possible_truncation)]
pub(super) fn index_u32(i: usize) -> u32 {
    debug_assert!(u32::try_from(i).is_ok());
    i as u32
}

/// Points fixed on the topology, `a + t (b − a)`, in rings.
#[derive(Debug, Clone, PartialEq, Default)]
struct Rings {
    /// Ring `k` is the points `start[k]..start[k + 1]`.
    start: Vec<u32>,
    a: Vec<u32>,
    b: Vec<u32>,
    t: Vec<f64>,
}

impl Rings {
    fn count(&self) -> usize {
        self.start.len().saturating_sub(1)
    }

    fn range(&self, ring: usize) -> (usize, usize) {
        (self.start[ring] as usize, self.start[ring + 1] as usize)
    }

    fn push_ring(&mut self, points: &[(u32, u32, f64)]) {
        if self.start.is_empty() {
            self.start.push(0);
        }
        for &(a, b, t) in points {
            self.a.push(a);
            self.b.push(b);
            self.t.push(t);
        }
        self.start.push(index_u32(self.a.len()));
    }

    /// One coordinate of the points on the body with vertex positions
    /// `pos`.
    fn coordinate(&self, pos: &[Vec3A], axis: usize, out: &mut [f64]) {
        let points = self.a.iter().zip(&self.b).zip(&self.t);
        for (out, ((&a, &b), &t)) in out.iter_mut().zip(points) {
            let a = f64::from(pos[a as usize][axis]);
            let b = f64::from(pos[b as usize][axis]);
            *out = a + (b - a) * t;
        }
    }
}

/// The middle of the depth of the points `z[start[k]..start[k + 1]]` of
/// each ring `k`, averaged over the rings that have points: the `z` of the
/// axis. Continuous in the positions.
#[allow(clippy::cast_precision_loss)]
fn axis_of(start: &[u32], z: &[f64]) -> f64 {
    let (mut sum, mut rings) = (0.0, 0_usize);
    for pair in start.windows(2) {
        let points = &z[pair[0] as usize..pair[1] as usize];
        if points.is_empty() {
            continue;
        }
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for &z in points {
            low = low.min(z);
            high = high.max(z);
        }
        sum += f64::midpoint(low, high);
        rings += 1;
    }
    if rings == 0 { 0.0 } else { sum / rings as f64 }
}

/// Convex hull of the points `first..end` of `(x, z)`, as indices into the
/// two slices, counter-clockwise seen with `x` to the right and `z` up,
/// without repeating the first. Andrew's monotone chain; a point is kept
/// only where the hull turns strictly left, so collinear and repeated
/// points drop out. Fewer than three indices: the points are on a line.
/// The coordinates must not be −0.0.
pub(super) fn ring_hull(
    x: &[f64],
    z: &[f64],
    first: usize,
    end: usize,
    order: &mut Vec<u32>,
    hull: &mut Vec<u32>,
) {
    let at = |i: u32| DVec2::new(x[i as usize], z[i as usize]);
    let push = |hull: &mut Vec<u32>, floor: usize, p: u32| {
        while hull.len() >= floor + 2 {
            let len = hull.len();
            if turn(at(hull[len - 2]), at(hull[len - 1]), at(p)) > 0.0 {
                break;
            }
            hull.pop();
        }
        hull.push(p);
    };
    order.clear();
    hull.clear();
    order.extend(index_u32(first)..index_u32(end));
    if order.is_empty() {
        return;
    }
    // By `x`, then by `z`. The points of a section come from edges stored
    // in this order on the neutral body, so few are out of place: an
    // insertion sort moves those few. Without −0.0, `<` and `==` are the
    // total order (a NaN stays where it is: the hull is then refused).
    #[allow(clippy::float_cmp)]
    let before = |a: u32, b: u32| {
        let (a, b) = (at(a), at(b));
        a.x < b.x || (a.x == b.x && a.y < b.y)
    };
    for i in 1..order.len() {
        let p = order[i];
        let mut slot = i;
        while slot > 0 && before(p, order[slot - 1]) {
            order[slot] = order[slot - 1];
            slot -= 1;
        }
        order[slot] = p;
    }
    for &p in order.iter() {
        push(hull, 0, p);
    }
    let floor = hull.len() - 1;
    for &p in order.iter().rev().skip(1) {
        push(hull, floor, p);
    }
    // The first point again.
    hull.pop();
}

/// Calls `emit(direction, i, reach)` for every direction of the lattice
/// with the edge `hull[i] → hull[i + 1]` it leaves the hull through and the
/// distance from the axis at which it does, in units of the diamond.
/// Returns false, without a call, if the axis is not strictly inside the
/// hull.
///
/// The corners of a convex polygon round an inner point are in order of
/// pseudo-angle, so each edge covers a run of directions and the runs
/// partition the directions: two neighbouring edges compute the place of
/// their common corner with the same operations.
pub(super) fn sample_hull(
    x: &[f64],
    z: &[f64],
    axis: f64,
    hull: &[u32],
    directions: &[Direction],
    mut emit: impl FnMut(usize, usize, f64),
) -> bool {
    let at = |i: u32| DVec2::new(x[i as usize], z[i as usize] - axis);
    let corners = hull.len();
    if corners < 3 {
        return false;
    }
    for i in 0..corners {
        let (a, b) = (at(hull[i]), at(hull[(i + 1) % corners]));
        // Not NaN either.
        if cross(a, b).is_nan() || cross(a, b) <= 0.0 {
            return false;
        }
    }
    #[allow(clippy::cast_precision_loss)]
    let scale = QUADRANT as f64;
    for i in 0..corners {
        let (a, b) = (at(hull[i]), at(hull[(i + 1) % corners]));
        let (from, to) = (diamond(a.x, a.y) * scale, diamond(b.x, b.y) * scale);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let (start, mut stop) = (from.ceil() as usize, to.ceil() as usize);
        // The one edge that crosses the direction zero.
        if to < from {
            stop += FORM_DIRECTIONS;
        }
        let edge = b - a;
        for j in start..stop.min(start + FORM_DIRECTIONS) {
            let j = j % FORM_DIRECTIONS;
            let d = directions[j];
            // axis + reach · d = a + s · edge, crossed with the edge.
            let reach = cross(a, edge) / cross(DVec2::new(d.x, d.z), edge);
            if reach.is_finite() && reach > 0.0 {
                emit(j, i, reach);
            }
        }
    }
    true
}

/// The levels of the rings of the lattice on a body: evenly spaced from
/// `low` to `tie` (ring `below`) and from `tie` up.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Levels {
    low: f64,
    tie: f64,
    step_below: f64,
    step_above: f64,
    below: usize,
    above: usize,
}

impl Levels {
    /// The levels of the body whose lowest and highest vertex the form may
    /// move are at `lowest` and `highest`, with the tie at `tie` if there is
    /// one: `below` steps up to the tie (or to the top) and `above` from it.
    #[allow(clippy::cast_precision_loss)]
    fn new(lowest: f64, highest: f64, tie: Option<f64>, below: usize, above: usize) -> Self {
        let (low, high) = (lowest - FORM_RING_STEP_MM, highest + FORM_RING_STEP_MM);
        let (below_mm, above_mm) = (below as f64, above as f64);
        // A tie that is not between the two ends is brought back: every
        // step is at least `FORM_MIN_RING_STEP_MM`.
        let least = FORM_MIN_RING_STEP_MM;
        let tie = match tie {
            Some(tie) if above > 0 => tie.min(high - least * above_mm).max(low + least * below_mm),
            _ => high.max(low + least * below_mm),
        };
        Self {
            low,
            tie,
            step_below: (tie - low) / below_mm,
            step_above: if above > 0 {
                (high - tie) / above_mm
            } else {
                1.0
            },
            below,
            above,
        }
    }

    fn count(&self) -> usize {
        self.below + self.above + 1
    }

    #[allow(clippy::cast_precision_loss)]
    fn height(&self, ring: usize) -> f64 {
        if ring < self.below {
            self.low + self.step_below * ring as f64
        } else {
            self.tie + self.step_above * (ring - self.below) as f64
        }
    }

    /// Where the height `y` is among the rings: the ring below it plus how
    /// far it is towards the next one. Never outside the rings.
    #[allow(clippy::cast_precision_loss)]
    fn place(&self, y: f64) -> f64 {
        let last = (self.below + self.above) as f64;
        let place = if y < self.tie {
            (y - self.low) / self.step_below
        } else {
            self.below as f64 + (y - self.tie) / self.step_above
        };
        // `max` first: a NaN becomes zero.
        place.max(0.0).min(last)
    }

    /// [`Levels::place`] as the ring below `y` (never the last one) and how
    /// far `y` is from it towards the next, in `[0, 1]`.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    fn ring_below(&self, y: f64) -> (usize, f64) {
        let place = self.place(y);
        let ring = (place as usize).min(self.count() - 2);
        (ring, (place - ring as f64).clamp(0.0, 1.0))
    }

    /// The rings whose level an edge from height `low` to height `high`
    /// crosses: a level is crossed if the low end is at it or below and the
    /// high end above (an end exactly on a level counts as below it, the
    /// convention of the sections of the recipes).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    fn crossed(&self, low: f64, high: f64) -> impl Iterator<Item = (usize, f64)> + '_ {
        // One ring more on either side than the place says, then the exact
        // comparison with the level: the same in every pass.
        let first = (self.place(low) as usize).saturating_sub(1);
        let last = (self.place(high) as usize + 1).min(self.count() - 1);
        (first..=last)
            .map(|ring| (ring, self.height(ring)))
            .filter(move |(_, level)| *level >= low && *level < high)
    }
}

/// The fixed data of the form of a body: where the form applies, the edges
/// of the trunk, the meridians that find the undercuts and the place of
/// every vertex of the trunk on them. Built once, when the body is loaded.
#[derive(Debug, Clone, PartialEq)]
pub struct FormStencil {
    vertex_count: usize,
    span: FormSpan,
    directions: Vec<Direction>,
    /// The edges of the trunk that make the sections, sorted by where their
    /// middle is on the neutral body: by `x`, then by `z`.
    edges: Vec<[u32; 2]>,
    /// Rings of the lattice up to the tie (or to the top), and from it.
    below: usize,
    above: usize,
    /// The points of the tie: their mean height is where the tie is.
    tie: Rings,
    /// How many points the sections of the neutral body have.
    section_points: usize,
    /// The level rings of the neutral body, every `FORM_RING_STEP_MM` from
    /// the bottom of the span, and for every node (ring × direction) the
    /// point of the meridian: `node_t` of the way between two points of the
    /// ring.
    rings: Rings,
    node_a: Vec<u32>,
    node_b: Vec<u32>,
    node_t: Vec<f64>,
    /// The vertices the form may move, in increasing order, each with its
    /// weight and its place among the meridians: the ring below it and how
    /// far it is towards the next, the direction before it and how far it
    /// is towards the next.
    vertex: Vec<u32>,
    vertex_weight: Vec<f32>,
    vertex_ring: Vec<u32>,
    vertex_up: Vec<f64>,
    vertex_direction: Vec<u32>,
    vertex_turn: Vec<f64>,
    /// For each of those vertices, the place in `vertex` of the one at its
    /// mirror image on the neutral body; its own place if it is on the
    /// plane of symmetry, or if the shape is not its own mirror image.
    vertex_twin: Vec<u32>,
    /// The faces with a vertex the form may move.
    faces: Vec<[u32; 3]>,
}

/// An entry of the queue of Dijkstra's algorithm, smallest distance first.
#[derive(PartialEq)]
struct Reached {
    distance: f64,
    vertex: u32,
}

impl Eq for Reached {}

impl Ord for Reached {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other
            .distance
            .total_cmp(&self.distance)
            .then(other.vertex.cmp(&self.vertex))
    }
}

impl PartialOrd for Reached {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// For every vertex, the length of the shortest path along the edges of the
/// faces of `inside` to a vertex of `limit`, mm, never more than `cap`;
/// `cap` where there is none that short.
fn distance_to(
    topo: &Topology,
    pos: &[Vec3A],
    inside: &[bool],
    limit: &[bool],
    cap: f64,
) -> Vec<f64> {
    let mut distance = vec![cap; pos.len()];
    let mut queue = BinaryHeap::new();
    for (vertex, _) in limit.iter().enumerate().filter(|(_, limit)| **limit) {
        distance[vertex] = 0.0;
        queue.push(Reached {
            distance: 0.0,
            vertex: index_u32(vertex),
        });
    }
    while let Some(Reached {
        distance: d,
        vertex,
    }) = queue.pop()
    {
        if d > distance[vertex as usize] {
            continue;
        }
        for h in topo.outgoing(VertexId(vertex)) {
            let open = inside[h.face().index()]
                || topo.twin(h).is_some_and(|twin| inside[twin.face().index()]);
            if !open {
                continue;
            }
            let next = topo.dest(h).index();
            let step = f64::from(pos[vertex as usize].distance(pos[next]));
            if d + step < distance[next] {
                distance[next] = d + step;
                queue.push(Reached {
                    distance: d + step,
                    vertex: index_u32(next),
                });
            }
        }
    }
    distance
}

/// The mean height of the line `key` on the neutral body of `asset`.
fn line_height(asset: &BodyAsset, key: RefLineKey) -> Result<f64, FormError> {
    let line = asset.refs.line(key).ok_or(FormError::NoLandmarks)?;
    let mut points = Vec::new();
    line.positions(&asset.topology, &asset.neutral, &mut points);
    if points.is_empty() {
        return Err(FormError::NoLandmarks);
    }
    #[allow(clippy::cast_precision_loss)]
    let count = points.len() as f64;
    Ok(points.iter().map(|p| f64::from(p.y)).sum::<f64>() / count)
}

impl FormStencil {
    /// The stencil of the form of `asset`: the trunk is the faces without a
    /// zone, from [`FORM_CROTCH_CLEARANCE_MM`] above the crotch to the
    /// height of the shoulder points; the form applies in full from the hip
    /// line to the middle of the armhole, and the template is tied at the
    /// waist line.
    ///
    /// # Errors
    /// [`FormError::NoLandmarks`] if the body has no references;
    /// [`FormError::NotABody`], [`FormError::Span`], [`FormError::Ring`] if
    /// its shape is not that of a body.
    pub fn new(asset: &BodyAsset) -> Result<Self, FormError> {
        let (topo, pos) = (&asset.topology, asset.neutral.as_slice());
        let faces = topo.face_count() as usize;
        if asset.zones.len() != faces || pos.len() != topo.vertex_count() as usize {
            return Err(FormError::NotABody);
        }
        let height = |key: LandmarkKey| {
            let at = asset.refs.landmark_position(key, topo, pos);
            at.map(|p| p.y).ok_or(FormError::NoLandmarks)
        };
        let crotch = height(LandmarkKey::Crotch)?;
        let underarm = f64::midpoint(
            height(LandmarkKey::UnderarmL)?,
            height(LandmarkKey::UnderarmR)?,
        );
        let shoulder = f64::midpoint(
            height(LandmarkKey::ShoulderL)?,
            height(LandmarkKey::ShoulderR)?,
        );
        // The hip line and the waist line are level on the neutral body.
        let span = FormSpan {
            bottom_mm: crotch + FORM_CROTCH_CLEARANCE_MM,
            full_from_mm: line_height(asset, RefLineKey::Hips)?,
            full_to_mm: f64::midpoint(underarm, shoulder),
            top_mm: shoulder,
            tie_mm: Some(line_height(asset, RefLineKey::Waist)?),
        };
        let inside: Vec<bool> = asset.zones.iter().map(|z| *z == FaceZone::NONE).collect();
        Self::with_span(topo, pos, &inside, span)
    }

    /// The stencil of the form of any shape: `inside` says, face by face,
    /// what is trunk, and `span` where the form applies along the height.
    /// Every level of the neutral shape from `span.bottom_mm` to the first
    /// at or above `span.top_mm`, [`FORM_RING_STEP_MM`] apart, must go round
    /// the axis.
    ///
    /// # Errors
    /// See [`FormError`].
    #[allow(clippy::too_many_lines)]
    pub fn with_span(
        topo: &Topology,
        neutral: &[Vec3A],
        inside: &[bool],
        span: FormSpan,
    ) -> Result<Self, FormError> {
        let vertex_count = topo.vertex_count() as usize;
        if neutral.len() != vertex_count
            || inside.len() != topo.face_count() as usize
            || neutral.iter().any(|p| !p.is_finite())
        {
            return Err(FormError::NotABody);
        }
        if !span.is_valid() {
            return Err(FormError::Span);
        }
        // A vertex of the limit also belongs to a face that is not trunk:
        // moving it would deform that face.
        let mut limit = vec![false; vertex_count];
        let mut trunk = vec![false; vertex_count];
        for (tri, inside) in topo.triangles().iter().zip(inside) {
            let mark = if *inside { &mut trunk } else { &mut limit };
            for &v in tri {
                mark[v as usize] = true;
            }
        }

        // The edges of the trunk. Those that end on the limit stay out: the
        // hull closes the armhole across the ring of the armhole and not
        // across the root of the arm.
        let height = |v: u32| f64::from(neutral[v as usize].y);
        let mut edges: Vec<[u32; 2]> = topo
            .edges()
            .filter(|edge| {
                let h = edge.halfedge();
                inside[h.face().index()]
                    || topo.twin(h).is_some_and(|twin| inside[twin.face().index()])
            })
            .map(|edge| topo.edge_vertices(edge).map(|v| v.0))
            .filter(|[a, b]| !limit[*a as usize] && !limit[*b as usize])
            .collect();
        let middle = |[a, b]: &[u32; 2]| {
            let p = neutral[*a as usize].as_dvec3() + neutral[*b as usize].as_dvec3();
            (p.x + 0.0, p.z + 0.0)
        };
        edges.sort_by(|p, q| {
            let (p, q) = (middle(p), middle(q));
            p.0.total_cmp(&q.0).then(p.1.total_cmp(&q.1))
        });
        // The points of the level `y` of the neutral shape.
        let level = |y: f64| -> Vec<(u32, u32, f64)> {
            let crossing = edges.iter().filter_map(|&[a, b]| {
                let (ya, yb) = (height(a), height(b));
                (y >= ya.min(yb) && y < ya.max(yb)).then(|| (a, b, (y - ya) / (yb - ya)))
            });
            crossing.collect()
        };

        // The meridians: level rings of the neutral shape and, on each, the
        // point where each direction leaves its hull.
        let levels = ((span.top_mm - span.bottom_mm) / FORM_RING_STEP_MM).ceil();
        if !(1.0..=10_000.0).contains(&levels) {
            return Err(FormError::Span);
        }
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let ring_count = levels as usize + 1;
        let mut rings = Rings::default();
        for ring in 0..ring_count {
            #[allow(clippy::cast_precision_loss)]
            rings.push_ring(&level(span.bottom_mm + FORM_RING_STEP_MM * ring as f64));
        }
        let directions: Vec<Direction> = (0..FORM_DIRECTIONS).map(direction).collect();
        let points = rings.a.len();
        let (mut x, mut z) = (vec![0.0; points], vec![0.0; points]);
        rings.coordinate(neutral, 0, &mut x);
        rings.coordinate(neutral, 2, &mut z);
        for coordinate in x.iter_mut().chain(&mut z) {
            *coordinate += 0.0;
        }
        let axis = axis_of(&rings.start, &z);
        let nodes = ring_count * FORM_DIRECTIONS;
        let (mut node_a, mut node_b) = (vec![u32::MAX; nodes], vec![u32::MAX; nodes]);
        let mut node_t = vec![0.0; nodes];
        let (mut order, mut hull) = (Vec::new(), Vec::new());
        for ring in 0..ring_count {
            let (first, end) = rings.range(ring);
            ring_hull(&x, &z, first, end, &mut order, &mut hull);
            let row = ring * FORM_DIRECTIONS;
            let round = sample_hull(&x, &z, axis, &hull, &directions, |j, i, reach| {
                let (a, b) = (hull[i], hull[(i + 1) % hull.len()]);
                let at = |i: u32| DVec2::new(x[i as usize], z[i as usize] - axis);
                let d = DVec2::new(directions[j].x, directions[j].z);
                let (edge, hit) = (at(b) - at(a), d * reach - at(a));
                let t = hit.dot(edge) / edge.length_squared();
                node_a[row + j] = a;
                node_b[row + j] = b;
                node_t[row + j] = if t.is_finite() {
                    t.clamp(0.0, 1.0)
                } else {
                    0.0
                };
            });
            if !round || node_a[row..row + FORM_DIRECTIONS].contains(&u32::MAX) {
                return Err(FormError::Ring { ring });
            }
        }

        // The vertices the form may move.
        let from_limit = distance_to(topo, neutral, inside, &limit, FORM_FADE_MM);
        let mut weights = vec![0.0_f32; vertex_count];
        let mut vertex = Vec::new();
        let (mut vertex_weight, mut vertex_ring) = (Vec::new(), Vec::new());
        let (mut vertex_up, mut vertex_direction) = (Vec::new(), Vec::new());
        let mut vertex_turn = Vec::new();
        let (mut lowest, mut highest) = (f64::INFINITY, f64::NEG_INFINITY);
        for v in 0..vertex_count {
            if !trunk[v] || limit[v] {
                continue;
            }
            let p = neutral[v].as_dvec3();
            let weight = span.weight(p.y) * smoothstep(from_limit[v] / FORM_FADE_MM);
            #[allow(clippy::cast_possible_truncation)]
            let weight = weight as f32;
            if weight <= 0.0 {
                continue;
            }
            let place = (p.y - span.bottom_mm) / FORM_RING_STEP_MM;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let ring = (place.floor().max(0.0) as usize).min(ring_count - 2);
            #[allow(clippy::cast_precision_loss)]
            let up = (place - ring as f64).clamp(0.0, 1.0);
            let (direction, _, turn) = between_directions(p.x, p.z - axis);
            weights[v] = weight;
            vertex.push(index_u32(v));
            vertex_weight.push(weight);
            vertex_ring.push(index_u32(ring));
            vertex_up.push(up);
            vertex_direction.push(index_u32(direction));
            vertex_turn.push(turn);
            lowest = lowest.min(p.y);
            highest = highest.max(p.y);
        }

        // The pairs of mirror vertices, and one weight for the two of a
        // pair: the distance from the limit is a sum along a path, added up
        // in the order the path was found. (On the body the two weights
        // are already the same number.)
        let mut vertex_twin: Vec<u32> = (0..index_u32(vertex.len())).collect();
        if let Ok(twins) = pair_vertices(topo, neutral) {
            for i in 0..vertex.len() {
                let twin = twins[vertex[i] as usize];
                let Ok(k) = vertex.binary_search(&twin) else {
                    continue;
                };
                vertex_twin[i] = index_u32(k);
                let weight = vertex_weight[i].min(vertex_weight[k]);
                (vertex_weight[i], vertex_weight[k]) = (weight, weight);
                (weights[vertex[i] as usize], weights[twin as usize]) = (weight, weight);
            }
        }

        // The rings of the lattice: as many as there are steps on the
        // neutral shape, below the tie and above it.
        let steps = |from: f64, to: f64| {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let steps = ((to - from) / FORM_RING_STEP_MM).ceil().max(1.0) as usize;
            steps
        };
        let (low, high) = if vertex.is_empty() {
            (span.bottom_mm, span.top_mm)
        } else {
            (lowest - FORM_RING_STEP_MM, highest + FORM_RING_STEP_MM)
        };
        let mut tie = Rings::default();
        let (below, above) = match span.tie_mm {
            Some(at) => {
                tie.push_ring(&level(at));
                if tie.a.is_empty() {
                    return Err(FormError::Span);
                }
                (steps(low, at), steps(at, high))
            }
            None => (steps(low, high), 0),
        };

        // Only the edges a level can reach on another size.
        let from = span.bottom_mm - EDGE_MARGIN_MM;
        let to = span.top_mm + EDGE_MARGIN_MM;
        edges.retain(|[a, b]| height(*a).max(height(*b)) > from && height(*a).min(height(*b)) < to);

        let moved = |tri: &&[u32; 3]| tri.iter().any(|&v| weights[v as usize] > 0.0);
        let faces: Vec<[u32; 3]> = topo.triangles().iter().filter(moved).copied().collect();

        let mut stencil = Self {
            vertex_count,
            span,
            directions,
            edges,
            below,
            above,
            tie,
            section_points: 0,
            rings,
            node_a,
            node_b,
            node_t,
            vertex,
            vertex_weight,
            vertex_ring,
            vertex_up,
            vertex_direction,
            vertex_turn,
            vertex_twin,
            faces,
        };
        if let Some(levels) = stencil.levels(neutral) {
            let crossings = stencil.edges.iter().map(|[a, b]| {
                let (ya, yb) = (height(*a), height(*b));
                levels.crossed(ya.min(yb), ya.max(yb)).count()
            });
            stencil.section_points = crossings.sum();
        }
        Ok(stencil)
    }

    /// The levels of the lattice on the body with vertex positions `pos`;
    /// `None` if the form moves no vertex or the heights are not finite.
    fn levels(&self, pos: &[Vec3A]) -> Option<Levels> {
        let (mut lowest, mut highest) = (f32::INFINITY, f32::NEG_INFINITY);
        for &v in &self.vertex {
            let y = pos[v as usize].y;
            lowest = lowest.min(y);
            highest = highest.max(y);
        }
        let tie = if self.tie.a.is_empty() {
            None
        } else {
            let points = self.tie.a.iter().zip(&self.tie.b).zip(&self.tie.t);
            let sum: f64 = points
                .map(|((&a, &b), &t)| {
                    let (a, b) = (f64::from(pos[a as usize].y), f64::from(pos[b as usize].y));
                    a + (b - a) * t
                })
                .sum();
            #[allow(clippy::cast_precision_loss)]
            let mean = sum / self.tie.a.len() as f64;
            Some(mean)
        };
        let finite = lowest.is_finite() && highest.is_finite() && tie.is_none_or(f64::is_finite);
        finite.then(|| {
            Levels::new(
                f64::from(lowest),
                f64::from(highest),
                tie,
                self.below,
                self.above,
            )
        })
    }

    /// Number of vertices of the body the stencil was built for.
    pub fn vertex_count(&self) -> usize {
        self.vertex_count
    }

    /// Where the form applies along the height of the neutral body.
    pub fn span(&self) -> FormSpan {
        self.span
    }

    /// Number of rings of the lattice.
    pub fn ring_count(&self) -> usize {
        self.below + self.above + 1
    }

    /// Number of edges of the trunk the sections are made of.
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// The vertices the form may move, in increasing order.
    pub fn vertices(&self) -> &[u32] {
        &self.vertex
    }

    /// How much of the form applies to `vertex`, in `[0, 1]`: zero for the
    /// vertices the form never moves.
    pub fn weight(&self, vertex: VertexId) -> f32 {
        self.vertex
            .binary_search(&vertex.0)
            .map_or(0.0, |i| self.vertex_weight[i])
    }
}

/// The working memory of [`apply_form`]. One per stencil: it is sized on
/// the first call and reused, without allocating, by the following ones.
#[derive(Debug, Clone, Default)]
pub struct FormWorkspace {
    /// The points of the sections as they are found, edge by edge, each
    /// with its ring.
    found_ring: Vec<u32>,
    found_x: Vec<f64>,
    found_z: Vec<f64>,
    /// The points of the sections, ring by ring: ring `k` is the points
    /// `start[k]..start[k + 1]`. `cursor` is where the next point of each
    /// ring goes while they are put in order.
    x: Vec<f64>,
    z: Vec<f64>,
    start: Vec<u32>,
    cursor: Vec<u32>,
    /// The rings the last closing of the columns raised a node of.
    raised: Vec<bool>,
    /// The height of each ring.
    level: Vec<f64>,
    /// Scratch of the hull of a ring.
    order: Vec<u32>,
    hull: Vec<u32>,
    /// The lattice, ring by ring: radius of each node, mm, and its
    /// reciprocal in units of the diamond.
    radius: Vec<f64>,
    gauge: Vec<f64>,
    /// Scratch of a column or of a row of the lattice.
    line: Vec<DVec2>,
    chain: Vec<u32>,
    /// The meridians: height of the points of the neutral rings, of each
    /// node once in order, and by how much it was lowered to be so (zero or
    /// less).
    ring_height: Vec<f64>,
    height: Vec<f64>,
    drop: Vec<f64>,
    /// What each vertex of the stencil asks for: how far out, as a fraction
    /// of its distance from the axis, and how far down, mm.
    out_by: Vec<f64>,
    down: Vec<f64>,
}

impl FormWorkspace {
    /// Sizes the buffers for `stencil`. Allocates only when the sizes
    /// change: on the first call.
    fn fit(&mut self, stencil: &FormStencil) {
        let rings = stencil.ring_count();
        let nodes = rings * FORM_DIRECTIONS;
        let line = rings.max(FORM_DIRECTIONS) + 1;
        let room = SECTION_ROOM * stencil.section_points;
        for list in [
            &mut self.x,
            &mut self.z,
            &mut self.found_x,
            &mut self.found_z,
        ] {
            list.reserve(room.saturating_sub(list.len()));
        }
        self.found_ring
            .reserve(room.saturating_sub(self.found_ring.len()));
        self.raised.resize(rings, false);
        self.start.resize(rings + 1, 0);
        self.cursor.resize(rings, 0);
        self.level.resize(rings, 0.0);
        self.radius.resize(nodes, 0.0);
        self.gauge.resize(nodes, 0.0);
        self.line.resize(line, DVec2::ZERO);
        let reserve = |list: &mut Vec<u32>, len: usize| {
            list.clear();
            list.reserve(len);
        };
        reserve(&mut self.order, room);
        reserve(&mut self.hull, 2 * room + 2);
        reserve(&mut self.chain, line + 1);
        let meridians = stencil.rings.count() * FORM_DIRECTIONS;
        self.ring_height.resize(stencil.rings.a.len(), 0.0);
        self.height.resize(meridians, 0.0);
        self.drop.resize(meridians, 0.0);
        self.out_by.resize(stencil.vertex.len(), 0.0);
        self.down.resize(stencil.vertex.len(), 0.0);
    }

    /// The sections of the body `skin` at `levels`: where the edges of the
    /// trunk cross each level, ring by ring. The points are found edge by
    /// edge, then put in the order of the rings (a counting sort, which
    /// keeps the order of the edges inside each ring).
    fn sections(&mut self, stencil: &FormStencil, skin: &[Vec3A], levels: &Levels) {
        let rings = levels.count();
        for (ring, level) in self.level.iter_mut().enumerate() {
            *level = levels.height(ring);
        }
        self.found_ring.clear();
        self.found_x.clear();
        self.found_z.clear();
        self.start.fill(0);
        for &[a, b] in &stencil.edges {
            let (a, b) = (skin[a as usize], skin[b as usize]);
            let (ya, yb) = (f64::from(a.y), f64::from(b.y));
            let (low, high) = (ya.min(yb), ya.max(yb));
            // A level is crossed if the low end is at it or below and the
            // high end above: an end exactly on a level counts as below it
            // (the convention of the sections of the recipes). From one
            // ring before the place of the low end, to be clear of the
            // rounding of the place.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let first = (levels.place(low) as usize).saturating_sub(1);
            for ring in first..rings {
                let level = self.level[ring];
                if level >= high {
                    break;
                }
                if level < low {
                    continue;
                }
                let t = (level - ya) / (yb - ya);
                let lerp = |a: f32, b: f32| f64::from(a) + (f64::from(b) - f64::from(a)) * t;
                self.found_ring.push(index_u32(ring));
                // `+ 0.0`: a −0.0 would break the order the hull relies on.
                self.found_x.push(lerp(a.x, b.x) + 0.0);
                self.found_z.push(lerp(a.z, b.z) + 0.0);
                self.start[ring + 1] += 1;
            }
        }
        for ring in 0..rings {
            self.start[ring + 1] += self.start[ring];
            self.cursor[ring] = self.start[ring];
        }
        let points = self.found_ring.len();
        self.x.resize(points, 0.0);
        self.z.resize(points, 0.0);
        let found = self.found_x.iter().zip(&self.found_z);
        for (&ring, (&x, &z)) in self.found_ring.iter().zip(found) {
            let slot = self.cursor[ring as usize] as usize;
            self.cursor[ring as usize] += 1;
            self.x[slot] = x;
            self.z[slot] = z;
        }
    }

    /// Step 1: the hull of every section, sampled in every direction. A
    /// section that does not go round the axis reaches nowhere.
    fn rows(&mut self, stencil: &FormStencil, axis: f64) {
        self.radius.fill(0.0);
        let (rows, _) = self.radius.as_chunks_mut::<FORM_DIRECTIONS>();
        for (row, ends) in rows.iter_mut().zip(self.start.windows(2)) {
            let (first, end) = (ends[0] as usize, ends[1] as usize);
            ring_hull(
                &self.x,
                &self.z,
                first,
                end,
                &mut self.order,
                &mut self.hull,
            );
            let directions = &stencil.directions;
            let reach = |j: usize, _, reach: f64| row[j] = reach * directions[j].len;
            sample_hull(&self.x, &self.z, axis, &self.hull, directions, reach);
        }
    }

    /// Step 2: closes every column with a parabola of radius `radius_mm`
    /// (see the [module docs](self)): the upper hull of the points
    /// `(y, r − y² / 2R)`, below the tie and above it. Only raises.
    fn columns(&mut self, levels: &Levels, radius_mm: f64) {
        self.raised.fill(false);
        let bend = 0.5 / radius_mm;
        let last = levels.count() - 1;
        let runs = [(0, levels.below), (levels.below, last)];
        for j in 0..FORM_DIRECTIONS {
            for ring in 0..=last {
                let y = self.level[ring] - levels.low;
                let radius = self.radius[ring * FORM_DIRECTIONS + j];
                self.line[ring] = DVec2::new(y, radius - y * y * bend);
            }
            for (first, end) in runs {
                self.chain.clear();
                for ring in first..=end {
                    let p = self.line[ring];
                    while let [.., a, b] = self.chain[..] {
                        // Kept only where the chain turns strictly right.
                        let (a, b) = (self.line[a as usize], self.line[b as usize]);
                        if cross(b - a, p - a) < 0.0 {
                            break;
                        }
                        self.chain.pop();
                    }
                    self.chain.push(index_u32(ring));
                }
                for pair in self.chain.windows(2) {
                    let (a, b) = (pair[0] as usize, pair[1] as usize);
                    let (pa, pb) = (self.line[a], self.line[b]);
                    for ring in a + 1..b {
                        let y = self.line[ring].x;
                        let chord = pa.y + (pb.y - pa.y) * ((y - pa.x) / (pb.x - pa.x));
                        let node = &mut self.radius[ring * FORM_DIRECTIONS + j];
                        let closed = chord + y * y * bend;
                        if closed > *node {
                            *node = closed;
                            self.raised[ring] = true;
                        }
                    }
                }
            }
        }
    }

    /// Step 3: the hull of every ring of the lattice the columns have
    /// raised (the others are still the hull of their section). The nodes
    /// of a ring are in order round the axis, so one scan from a node that
    /// is certainly on the hull (the one farthest along `+x`) finds it
    /// (Graham, 1972). Only raises.
    fn lattice_rows(&mut self, stencil: &FormStencil) {
        let directions = &stencil.directions;
        let (rows, _) = self.radius.as_chunks_mut::<FORM_DIRECTIONS>();
        for (row, raised) in rows.iter_mut().zip(&self.raised) {
            if !raised || row.iter().any(|r| !(*r > 0.0 && r.is_finite())) {
                continue;
            }
            let mut start = 0;
            for (j, (radius, d)) in row.iter().zip(directions).enumerate() {
                self.line[j] = DVec2::new(d.unit_x * radius, d.unit_z * radius);
                if self.line[j].x > self.line[start].x {
                    start = j;
                }
            }
            self.chain.clear();
            self.chain.push(index_u32(start));
            for step in 1..=FORM_DIRECTIONS {
                let j = (start + step) % FORM_DIRECTIONS;
                let p = self.line[j];
                while let [.., a, b] = self.chain[..] {
                    let (a, b) = (self.line[a as usize], self.line[b as usize]);
                    if cross(b - a, p - a) > 0.0 {
                        break;
                    }
                    self.chain.pop();
                }
                self.chain.push(index_u32(j));
            }
            for pair in self.chain.windows(2) {
                let (a, b) = (pair[0] as usize, pair[1] as usize);
                let (pa, edge) = (self.line[a], self.line[b] - self.line[a]);
                let stop = if b > a { b } else { b + FORM_DIRECTIONS };
                for j in a + 1..stop {
                    let j = j % FORM_DIRECTIONS;
                    let d = directions[j];
                    let reach = cross(pa, edge) / cross(DVec2::new(d.x, d.z), edge);
                    if reach.is_finite() {
                        row[j] = row[j].max(reach * d.len);
                    }
                }
            }
        }
    }

    /// The lattice as the vertices read it.
    fn gauges(&mut self, stencil: &FormStencil) {
        let (rows, _) = self.gauge.as_chunks_mut::<FORM_DIRECTIONS>();
        let (lattice, _) = self.radius.as_chunks::<FORM_DIRECTIONS>();
        for (row, radii) in rows.iter_mut().zip(lattice) {
            for ((gauge, radius), d) in row.iter_mut().zip(radii).zip(&stencil.directions) {
                let reciprocal = d.len / radius;
                *gauge = if reciprocal.is_finite() && reciprocal > 0.0 {
                    reciprocal.min(NO_REACH)
                } else {
                    NO_REACH
                };
            }
        }
    }

    /// The heights of the points of the meridians on the body `skin`, put
    /// in order along each meridian from the top down (see *Undercuts* in
    /// the [module docs](self)). True if a point had to be lowered.
    fn meridians(&mut self, stencil: &FormStencil, skin: &[Vec3A]) -> bool {
        stencil.rings.coordinate(skin, 1, &mut self.ring_height);
        let nodes = stencil.node_a.iter().zip(&stencil.node_b);
        for (height, ((&a, &b), &t)) in self.height.iter_mut().zip(nodes.zip(&stencil.node_t)) {
            let (ya, yb) = (self.ring_height[a as usize], self.ring_height[b as usize]);
            *height = ya + (yb - ya) * t;
        }
        let rings = stencil.rings.count();
        let mut lowered = false;
        for ring in (0..rings - 1).rev() {
            let (below, above) = self.height.split_at_mut((ring + 1) * FORM_DIRECTIONS);
            let below = &mut below[ring * FORM_DIRECTIONS..];
            let drop = &mut self.drop[ring * FORM_DIRECTIONS..][..FORM_DIRECTIONS];
            for ((height, above), drop) in below.iter_mut().zip(above.iter()).zip(drop) {
                // How far below the next point up this one is: left alone
                // if it is far enough, brought to the full step if it is
                // above it, and in between by as much as keeps the height
                // continuous.
                let gap = above - *height;
                if gap >= FORM_LOWERING_GAP_MM {
                    *drop = 0.0;
                    continue;
                }
                let full = FORM_MIN_RING_STEP_MM;
                let short = gap.max(0.0) / FORM_LOWERING_GAP_MM;
                let most = above - (full - (full - FORM_LOWERING_GAP_MM) * short);
                *drop = most - *height;
                *height = most;
                lowered = true;
            }
        }
        self.drop[(rings - 1) * FORM_DIRECTIONS..].fill(0.0);
        lowered
    }

    /// What each vertex of the stencil asks for, on its own: how far out
    /// to the lattice (zero if it is not inside it) and how far down.
    fn lifts(
        &mut self,
        stencil: &FormStencil,
        skin: &[Vec3A],
        levels: &Levels,
        axis: f64,
        lowered: bool,
    ) {
        for (i, &vertex) in stencil.vertex.iter().enumerate() {
            (self.out_by[i], self.down[i]) = (0.0, 0.0);
            let p = skin[vertex as usize];
            let (dx, dz) = (f64::from(p.x), f64::from(p.z) - axis);
            let reach = dx.abs() + dz.abs();
            if reach.is_nan() || reach <= 0.0 {
                continue;
            }
            // How far the skin above the vertex comes down, on its meridians.
            let down = if lowered {
                let row = stencil.vertex_ring[i] as usize * FORM_DIRECTIONS;
                let j = stencil.vertex_direction[i] as usize;
                let next = if j + 1 == FORM_DIRECTIONS { 0 } else { j + 1 };
                let (up, turn) = (stencil.vertex_up[i], stencil.vertex_turn[i]);
                let read = |row: usize| {
                    let (before, after) = (self.drop[row + j], self.drop[row + next]);
                    before + (after - before) * turn
                };
                let below = read(row);
                below + (read(row + FORM_DIRECTIONS) - below) * up
            } else {
                0.0
            };
            // The lattice at the height the vertex ends at, in its direction.
            let (ring, up) = levels.ring_below(f64::from(p.y) + down);
            let (j, next, turn) = between_directions(dx, dz);
            let row = ring * FORM_DIRECTIONS;
            let read = |row: usize| {
                let (before, after) = (self.gauge[row + j], self.gauge[row + next]);
                before + (after - before) * turn
            };
            let lattice = (1.0 - up) / read(row) + up / read(row + FORM_DIRECTIONS);
            if lattice > reach {
                self.out_by[i] = lattice / reach - 1.0;
            }
            self.down[i] = down;
        }
    }

    /// One lift for the two vertices of a pair whose skin is a mirror image
    /// to the bit (module docs, "Mirror images"): the larger way out, the
    /// deeper way down (a lowering is zero or less). Returns how many pairs
    /// had two.
    fn even_pairs(&mut self, stencil: &FormStencil, skin: &[Vec3A]) -> u32 {
        let mut evened = 0;
        for (i, &k) in stencil.vertex_twin.iter().enumerate() {
            let k = k as usize;
            if k <= i {
                continue;
            }
            let (p, q) = (
                skin[stencil.vertex[i] as usize],
                skin[stencil.vertex[k] as usize],
            );
            // Exact comparisons: the point. False for NaN.
            #[allow(clippy::float_cmp)]
            let mirrored = p.x == -q.x && p.y == q.y && p.z == q.z;
            #[allow(clippy::float_cmp)]
            if mirrored && (self.out_by[i] != self.out_by[k] || self.down[i] != self.down[k]) {
                let out_by = self.out_by[i].max(self.out_by[k]);
                let down = self.down[i].min(self.down[k]);
                (self.out_by[i], self.out_by[k]) = (out_by, out_by);
                (self.down[i], self.down[k]) = (down, down);
                evened += 1;
            }
        }
        evened
    }
}

/// Writes into `out` the form of the body with vertex positions `skin`:
/// `skin + amount × displacement`, with the template of
/// [`FORM_BRIDGE_RADIUS_MM`]. See the [module docs](self).
///
/// - With `amount == 0.0` (or less, or NaN) `out` is `skin`, bit for bit;
///   an amount above one counts as one.
/// - A vertex outside the trunk, and one the form does not move, is `skin`
///   bit for bit for every amount.
/// - The result depends only on `stencil`, `skin` and `amount`.
/// - Allocates nothing once `ws` has been used with `stencil`.
///
/// # Panics
/// If `skin` or `out` do not have one entry per vertex of the body of the
/// stencil.
pub fn apply_form(
    stencil: &FormStencil,
    skin: &[Vec3A],
    amount: f32,
    ws: &mut FormWorkspace,
    out: &mut [Vec3A],
) -> FormStats {
    apply_form_with_radius(stencil, skin, amount, FORM_BRIDGE_RADIUS_MM, ws, out)
}

/// [`apply_form`] with a template of radius `bridge_radius_mm` instead of
/// [`FORM_BRIDGE_RADIUS_MM`]; zero (or less, or NaN) closes no profile: the
/// form is then the hull of the level sections alone. For the tests and for
/// tuning the constant: the document has no such parameter.
///
/// # Panics
/// As [`apply_form`].
pub fn apply_form_with_radius(
    stencil: &FormStencil,
    skin: &[Vec3A],
    amount: f32,
    bridge_radius_mm: f64,
    ws: &mut FormWorkspace,
    out: &mut [Vec3A],
) -> FormStats {
    assert_eq!(skin.len(), stencil.vertex_count, "one position per vertex");
    assert_eq!(out.len(), stencil.vertex_count, "one position per vertex");
    out.copy_from_slice(skin);
    if amount.is_nan() || amount <= 0.0 {
        return FormStats::default();
    }
    let amount = amount.min(1.0);
    let Some(levels) = stencil.levels(skin) else {
        return FormStats::default();
    };

    ws.fit(stencil);
    ws.sections(stencil, skin, &levels);
    let axis = axis_of(&ws.start, &ws.z);
    ws.rows(stencil, axis);
    if bridge_radius_mm > 0.0 && bridge_radius_mm.is_finite() {
        for _ in 0..FORM_CLOSING_ROUNDS {
            ws.columns(&levels, bridge_radius_mm);
            ws.lattice_rows(stencil);
        }
    }
    ws.gauges(stencil);
    let lowered = ws.meridians(stencil, skin);

    ws.lifts(stencil, skin, &levels, axis, lowered);
    let mut stats = FormStats {
        evened: ws.even_pairs(stencil, skin),
        ..FormStats::default()
    };
    for (i, &vertex) in stencil.vertex.iter().enumerate() {
        let (out_by, down) = (ws.out_by[i], ws.down[i]);
        if out_by == 0.0 && down == 0.0 {
            continue;
        }
        let p = skin[vertex as usize];
        let (dx, dz) = (f64::from(p.x), f64::from(p.z) - axis);
        let share = f64::from(stencil.vertex_weight[i]) * f64::from(amount);
        #[allow(clippy::cast_possible_truncation)]
        let shift = Vec3A::new(
            (dx * out_by * share) as f32,
            (down * share) as f32,
            (dz * out_by * share) as f32,
        );
        out[vertex as usize] = p + shift;
        let lift = shift.length();
        stats.max_lift_mm = stats.max_lift_mm.max(lift);
        stats.lifted += u32::from(lift > FORM_LIFTED_MM);
    }

    #[allow(clippy::cast_possible_truncation)]
    let axis = Vec3A::new(0.0, 0.0, axis as f32);
    let mut folded = 0.0_f32;
    for tri in &stencil.faces {
        let [a, b, c] = tri.map(|v| out[v as usize]);
        let normal = (b - a).cross(c - a);
        // From the axis to the face, level.
        let outwards = (a + b + c - 3.0 * axis) * Vec3A::new(1.0, 0.0, 1.0);
        if normal.dot(outwards) >= 0.0 {
            continue;
        }
        let [a, b, c] = tri.map(|v| skin[v as usize]);
        if normal.dot((b - a).cross(c - a)) < 0.0 {
            folded += 0.5 * normal.length();
        }
    }
    stats.folded_mm2 = folded;
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_directions_go_round_the_diamond_in_order() {
        #[allow(clippy::cast_precision_loss)]
        for j in 0..FORM_DIRECTIONS {
            let d = direction(j);
            assert!((d.x.abs() + d.z.abs() - 1.0).abs() < 1e-15, "{j}");
            let place = diamond(d.x, d.z) * QUADRANT as f64;
            assert!((place - j as f64).abs() < 1e-12, "{j}: {place}");
            // The mirror image of a direction is a direction.
            let mirror = diamond(-d.x, d.z) * QUADRANT as f64;
            assert!((mirror - mirror.round()).abs() < 1e-12, "{j}: {mirror}");
            let (before, next, turn) = between_directions(3.0 * d.x, 3.0 * d.z);
            assert!((before == j && turn < 1e-12) || (next == j && turn > 1.0 - 1e-12));
        }
        assert_eq!(between_directions(0.0, 0.0), (0, 1, 0.0));
    }

    #[test]
    fn the_hull_of_a_ring_drops_what_is_inside_or_on_a_side() {
        // A square with a point inside, one on a side and a repeated
        // corner, not in order.
        let x = [10.0, 0.0, 10.0, 5.0, 0.0, 5.0, 10.0];
        let z = [10.0, 0.0, 0.0, 5.0, 10.0, 0.0, 10.0];
        let (mut order, mut hull) = (Vec::new(), Vec::new());
        ring_hull(&x, &z, 0, x.len(), &mut order, &mut hull);
        let corner = |i: &u32| (x[*i as usize], z[*i as usize]);
        let corners: Vec<(f64, f64)> = hull.iter().map(corner).collect();
        assert_eq!(
            corners,
            [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
        );
        // Fewer than three points that are not on a line: no polygon.
        ring_hull(&x, &z, 1, 3, &mut order, &mut hull);
        assert!(hull.len() < 3);
        ring_hull(&x, &z, 2, 2, &mut order, &mut hull);
        assert_eq!(hull.len(), 0);
    }

    #[test]
    fn every_direction_leaves_a_square_where_it_should() {
        let x = [-10.0, 10.0, 10.0, -10.0];
        let z = [-10.0, -10.0, 10.0, 10.0];
        let (mut order, mut hull) = (Vec::new(), Vec::new());
        ring_hull(&x, &z, 0, 4, &mut order, &mut hull);
        let directions: Vec<Direction> = (0..FORM_DIRECTIONS).map(direction).collect();
        let mut seen = vec![0; FORM_DIRECTIONS];
        let round = sample_hull(&x, &z, 0.0, &hull, &directions, |j, _, reach| {
            seen[j] += 1;
            let d = directions[j];
            let (px, pz) = (d.x * reach, d.z * reach);
            assert!((px.abs().max(pz.abs()) - 10.0).abs() < 1e-12, "{j}");
        });
        assert!(round);
        assert!(seen.iter().all(|n| *n == 1), "{seen:?}");
        // An axis outside the hull is refused.
        assert!(!sample_hull(&x, &z, 20.0, &hull, &directions, |_, _, _| {}));
    }

    #[test]
    fn the_levels_are_even_on_either_side_of_the_tie() {
        let levels = Levels::new(110.0, 390.0, Some(210.0), 11, 19);
        assert_eq!(levels.count(), 31);
        assert!((levels.height(0) - 100.0).abs() < 1e-12);
        assert!((levels.height(11) - 210.0).abs() < 1e-12);
        assert!((levels.height(30) - 400.0).abs() < 1e-9);
        #[allow(clippy::cast_precision_loss)]
        for ring in 0..levels.count() {
            let y = levels.height(ring);
            assert!((levels.place(y) - ring as f64).abs() < 1e-9, "{ring}");
            assert!(ring == 0 || y > levels.height(ring - 1));
        }
        assert!(levels.place(50.0).abs() < 1e-12);
        assert!((levels.place(500.0) - 30.0).abs() < 1e-12);
        assert!(levels.place(f64::NAN).abs() < 1e-12);
        assert_eq!(levels.ring_below(500.0).0, 29);
        // An edge crosses the levels from its low end, included, to its
        // high end, excluded.
        let crossed = |low: f64, high: f64| -> Vec<usize> {
            levels.crossed(low, high).map(|(ring, _)| ring).collect()
        };
        assert_eq!(crossed(100.0, 120.0), [0, 1]);
        assert_eq!(crossed(205.0, 220.0), [11]);
        assert_eq!(crossed(205.0, 220.5), [11, 12]);
        assert_eq!(crossed(101.0, 109.0), []);
        assert_eq!(crossed(390.5, 800.0), [30]);
        // No tie: one run; a tie out of place is brought back inside.
        let plain = Levels::new(110.0, 390.0, None, 30, 0);
        assert_eq!(plain.count(), 31);
        assert!((plain.height(30) - 400.0).abs() < 1e-12);
        let odd = Levels::new(110.0, 390.0, Some(1000.0), 11, 19);
        assert!(odd.tie < 400.0 && odd.step_above >= FORM_MIN_RING_STEP_MM - 1e-9);
        assert!((0..30).all(|ring| odd.height(ring + 1) > odd.height(ring)));
    }
}
