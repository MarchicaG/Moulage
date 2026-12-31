//! CPU reference solver: the oracle the GPU shaders are checked against (M4-T05; D64, D65,
//! D66, D73). It lives in the tests and in the probes (D74): nothing here draws.
//!
//! Small-step XPBD (Macklin et al. 2019, "Small steps in physics simulation"): a fixed step of
//! 1/60 s is cut into substeps and every constraint is solved once per substep, with the
//! multiplier starting from zero. Everything is `f32` and written in the order the shaders
//! will compute it: one function here is one compute pass there.
//!
//! # Units and frame
//! mm, g, s (D65). A membrane stiffness is a force per width per unit strain: g/s² (1 N/m is
//! 1000 g/s²). A bending stiffness is g·mm²/s² (1 µN·m is 1000 g·mm²/s²). Y is up (D15).
//! Fabric coordinates of a piece: `u` along the weft (trama), `v` along the warp (ordito, the
//! grain line), mm on the paper.
//!
//! # Passes of one substep, in order
//! 1. [`predict`]: gravity into the velocity, the velocity into the displacement and the
//!    position.
//! 2. Stretch per triangle, [`strain_colored`] (one pass per colour, Gauss–Seidel) or
//!    [`strain_jacobi`] (one gather per vertex), as [`StrainScheme`] says.
//! 3. [`bend`]: one gather per vertex over the hinges (Jacobi); a hinge folded past 105° is
//!    pushed open besides ([`fold`]).
//! 4. [`links`]: seam pairs and cords, one pass per colour.
//! 5. [`bands`]: the tape along the closed loops of free border (D76, D85), one solve per
//!    loop, kept within what is stable. Nothing without loops.
//! 6. [`collide`]: the skin, with Coulomb friction, [`SKIN_PASSES`] times.
//! 7. [`velocity`]: the velocity from the displacement of the substep.
//!
//! # Buffers (what T06 packs and T13 binds)
//! Per vertex, 16 bytes each: `pos` (xyz, `w` = inverse nodal area, 1/mm², 0 = pinned), `vel`
//! (xyz), `disp` (xyz: the displacement accumulated in the substep, the `prev` of D66) and the
//! scratch `delta` of the gathers. Topology: [`Cloth`]. No pass binds more than six of them
//! (D66 allows eight); the count is in the doc of each pass.
//!
//! `pos.w` is the inverse of the **area** of the vertex, not of its mass: the mass is that
//! area times the areal density of the fabric, which is the same everywhere, so it cancels in
//! every solve except against the compliances, which [`Uniforms::new`] multiplies by the
//! density instead. A change of fabric is then a change of uniforms only (D69) and never has
//! to touch a buffer the GPU owns. The finished edge a tape stands for is in `pos.w` too, as
//! the area of cloth that weighs as much ([`BAND_CLOTH_MM`], [`band_areas`]): data, not a pass.
//!
//! # Numbers (D65)
//! Positions are large (up to a metre from the pelvis) and corrections small: every
//! constraint works on differences of positions (edges), and the velocity comes from `disp`,
//! which collects the corrections themselves, never from `pos − previous pos`.

use bytemuck::{Pod, Zeroable};
use glam::{DVec2, Vec3, Vec4};

use crate::mirror::FLIP;
use crate::pack::RestVertex;

/// The fixed step, s (D64).
pub const STEP_SECONDS: f32 = 1.0 / 60.0;

/// Standard gravity, mm/s².
pub const GRAVITY_MM_S2: f32 = 9806.65;

/// How far from the skin the cloth is kept, mm (D67).
pub const CLOTH_THICKNESS_MM: f32 = 2.0;

/// Under this length, mm, a segment has no direction: it is divided by this instead and the
/// correction along it vanishes with it.
pub const LENGTH_FLOOR_MM: f32 = 1e-6;

/// The same for a column of the deformation gradient, which is a pure number.
pub const STRETCH_FLOOR: f32 = 1e-9;

/// A denominator `Σ w |∇C|² + α̃` is never taken smaller than this. Real ones are above 1e-8
/// (`w` ≥ 1e-4 /mm², gradients ≥ 1e-2 /mm); it is zero only when every vertex of the
/// constraint is pinned, and then the corrections are `0 × finite`.
pub const DENOMINATOR_FLOOR: f32 = 1e-20;

/// A rest triangle under this area, mm², is inert: no stretch, no mass.
pub const REST_AREA_MIN_MM2: f64 = 1e-9;

/// `1 + cos θ` of a fold is not taken smaller than this (θ = 177.4°): the torque of [`fold`]
/// has a pole where the two triangles lie on each other, and the contact of cloth on cloth
/// keeps them from it long before (2 mm apart on a lattice of 15 mm is 172°).
pub const FOLD_OPEN_FLOOR: f32 = 1e-3;

/// Under this product of the doubled areas of its two triangles, mm⁴, a hinge has no fold
/// angle: one of the two is a line.
pub const FOLD_AREAS_FLOOR_MM4: f32 = 1e-12;

/// The cosine of the fold angle a fold is pushed open from: 105°. Up to it the quadratic
/// model is left alone ([`fold_torque`]).
pub const FOLD_FROM_COS: f32 = -0.258_819_05;

/// The cosine of the fold angle from which the push of [`fold`] is whole: 120°. From
/// [`FOLD_FROM_COS`] to there it fades in.
pub const FOLD_WHOLE_COS: f32 = -0.5;

/// From this growth of the rest metric on a fold is pushed open ([`fold`]): the cloth is
/// whole. Before, the triangles are those of the squeezed start (D61) and their folds are
/// the squeeze's, not the cloth's; the blunt breast tips wait for the same (D203).
pub const FOLD_GROWTH: f32 = 1.0;

/// m² in a mm²: areal densities are given in g/m².
const M2_PER_MM2: f32 = 1e-6;

/// The rest of a triangle, 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct TriRest {
    /// Inverse of the matrix of the two rest edges (columns `uv1 − uv0`, `uv2 − uv0`), as
    /// `[a, b, c, d]`: with `e1`, `e2` the same edges in space, the deformation gradient has
    /// the columns `F_weft = e1·a + e2·c` and `F_warp = e1·b + e2·d`.
    pub inv: [f32; 4],
    /// Metric the triangle starts from (D61), `(g_uu, g_uv, g_vv)` in fabric coordinates:
    /// `Jᵀ J` with `J` the map from the paper to the squashed start. `(1, 0, 1)` is no growth.
    /// The rest metric at growth `s` is `metric0 + s·(I − metric0)`.
    pub metric0: [f32; 3],
    /// One over the rest area on the paper, 1/mm² (0 for an inert triangle).
    pub inv_area: f32,
}

/// A hinge: two triangles on an edge, 32 bytes. Quadratic bending of Bergou et al. 2006 ("A
/// quadratic bending model for inextensible surfaces"), flat at rest.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Hinge {
    /// The two vertices of the edge, then the one opposite in each triangle.
    pub v: [u32; 4],
    /// Cotangent weights of the four vertices times `√(1 / (A0 + A1))`, 1/mm (see
    /// [`hinges_from_uv`] for the factor): `½·k_bend·|Σ k_i x_i|²` is the energy of the
    /// hinge. They sum to zero (`k[0]` is minus the sum of the others, in `f32`).
    pub k: [f32; 4],
}

/// A distance between two vertices, 16 bytes: a seam pair (D63) or a piece of cord.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Link {
    pub a: u32,
    pub b: u32,
    /// Rest distance when the ramp is 0, mm: for a seam pair the distance it starts from.
    pub rest0: f32,
    /// Rest distance when the ramp is 1, mm: 0 for a seam pair, `length / ratio` for a cord.
    pub rest1: f32,
}

/// In [`Cloth::band_vertices`]: the step from this vertex to the next of the loop is not a
/// side of a triangle but a seam, the two vertices being sewn together by a [`Link`].
pub const BAND_JUMP: u32 = 1 << 31;

/// A tape along a closed loop of free border of the sewn garment (D76), 16 bytes: the
/// finished edge of a real garment (waistband, tape, facing), which does not get longer
/// than it was cut. See [`bands`]; what the edge weighs is not here but in `pos.w`
/// ([`BAND_CLOTH_MM`]).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Band {
    /// The loop is `band_vertices[first..first + count]`, closed: the last goes back to the
    /// first.
    pub first: u32,
    pub count: u32,
    /// The longest the loop may be when the ramp is 0, mm, and when it is 1: as for a
    /// [`Link`], the length now is `rest0 + ramp·(rest1 − rest0)`. Both are the length of
    /// the border on the paper, but along a gathered edge, where the tape is as long as the
    /// cord: there `rest0` is the paper and `rest1` the paper over the ratio, the sums of
    /// those of its pieces of cord. The seams the loop crosses are in neither.
    pub rest0: f32,
    pub rest1: f32,
}

/// What the finished edge under a tape weighs (D83): mm of cloth per mm of rim, so mm² of
/// cloth per mm. A waistband of 30 mm folded double with its interfacing and its allowances
/// is 17 to 20 g/m; 133 mm of calico (150 g/m²) are 19.95 g/m. It is a width of cloth and
/// not a mass because `pos.w` is an inverse area: the load on a waist and the weight of its
/// edge then grow together with the fabric, and no uniform changes.
///
/// Why a tape needs it is in [`bands`], "What a tape carries". Only the tapes of the free
/// rims the garment hangs from have it (D83: which loops is M4-T06b's to say); the tape
/// along a cord has none.
pub const BAND_CLOTH_MM: f32 = 133.0;

/// The weight of the finished edge of a tape, as the area each vertex of its loop gains:
/// calls `add(vertex, mm²)` once for every entry of `ring`, in order. `length_mm` is the
/// length of the loop on the paper ([`Band::rest0`]) and `cloth_mm` the width of cloth that
/// weighs as much as the edge ([`BAND_CLOTH_MM`]).
///
/// The loop has as many points as entries less the seams it crosses ([`BAND_JUMP`]): the two
/// vertices of a seam are one point of the garment. Every point takes the same share of the
/// edge, `cloth_mm · length_mm / points`, and the two vertices of a seam half of it each.
/// The shares sum to `cloth_mm · length_mm` whatever the seams. Equal shares, and not each
/// vertex half of its two sides: it is the form M4-T07c measured, and a share that follows
/// the sides would make the lightest vertex the one between the two shortest, which is
/// the one that sets the limit of [`bands`].
///
/// Allocates nothing. A ring that is empty or all seams gets nothing.
///
/// ```
/// use mou_sim::cpu::{BAND_JUMP, band_areas, inv_area_with};
/// // Four points, one of them a seam between vertices 3 and 4: 100 mm of rim, 2 mm wide.
/// let ring = [0, 1, 2, 3 | BAND_JUMP, 4];
/// let mut inv_area = [0.01_f32; 5];
/// band_areas(&ring, 100.0, 2.0, |v, mm2| inv_area[v] = inv_area_with(inv_area[v], mm2));
/// assert_eq!(inv_area[0], 1.0 / (100.0 + 50.0));
/// assert_eq!(inv_area[3], 1.0 / (100.0 + 25.0));
/// assert_eq!(inv_area[4], inv_area[3]);
/// ```
#[allow(clippy::cast_precision_loss)] // a loop has hundreds of vertices
pub fn band_areas(ring: &[u32], length_mm: f32, cloth_mm: f32, mut add: impl FnMut(usize, f32)) {
    let n = ring.len();
    let jumps = ring.iter().filter(|v| **v & BAND_JUMP != 0).count();
    if jumps >= n {
        return;
    }
    let share = cloth_mm * length_mm / (n - jumps) as f32;
    for (k, &entry) in ring.iter().enumerate() {
        let sewn = entry & BAND_JUMP != 0 || ring[(k + n - 1) % n] & BAND_JUMP != 0;
        let part = if sewn { 0.5 * share } else { share };
        add((entry & !BAND_JUMP) as usize, part);
    }
}

/// The inverse nodal area of a vertex whose area gains `added_mm2` ([`band_areas`]): what
/// goes in `pos.w`. A pinned vertex (0) stays pinned.
#[must_use]
pub fn inv_area_with(inv_area: f32, added_mm2: f32) -> f32 {
    if inv_area > 0.0 {
        1.0 / (1.0 / inv_area + added_mm2)
    } else {
        inv_area
    }
}

/// Compressed rows: the entries of row `i` are `entries[offsets[i]..offsets[i + 1]]`.
#[derive(Clone, Copy, Debug)]
pub struct Csr<'a> {
    pub offsets: &'a [u32],
    pub entries: &'a [u32],
}

impl Csr<'_> {
    #[inline]
    fn row(&self, i: usize) -> &[u32] {
        &self.entries[self.offsets[i] as usize..self.offsets[i + 1] as usize]
    }

    /// Number of entries of row `i`, as the float the mass splitting multiplies by.
    #[inline]
    #[allow(clippy::cast_precision_loss)] // a valence, far below 2^24
    fn count(&self, i: usize) -> f32 {
        (self.offsets[i + 1] - self.offsets[i]) as f32
    }
}

/// The topology of a garment, as plain slices: the buffers of D66 that never change in a
/// substep.
#[derive(Clone, Copy, Debug)]
pub struct Cloth<'a> {
    /// Three vertices per triangle (the index buffer).
    pub tris: &'a [u32],
    /// One per triangle.
    pub tri_rest: &'a [TriRest],
    /// Triangle indices grouped by colour: no two triangles of a colour share a vertex.
    pub tri_order: &'a [u32],
    /// Colour `c` is `tri_order[tri_colors[c]..tri_colors[c + 1]]`: on the GPU the range of
    /// one dispatch, not a buffer.
    pub tri_colors: &'a [u32],
    /// Vertex → corners of triangles, entry `3·triangle + corner`.
    pub vert_tris: Csr<'a>,
    pub hinges: &'a [Hinge],
    /// Vertex → corners of hinges, entry `4·hinge + corner`.
    pub vert_hinges: Csr<'a>,
    /// Already grouped by colour: no two links of a colour share a vertex.
    pub links: &'a [Link],
    /// Colour `c` is `links[link_colors[c]..link_colors[c + 1]]`.
    pub link_colors: &'a [u32],
    /// The tapes (D76); empty for none. No two share a vertex.
    pub bands: &'a [Band],
    /// The loops of the tapes, one after the other: vertex indices, with [`BAND_JUMP`] set
    /// where the step to the next vertex crosses a seam.
    pub band_vertices: &'a [u32],
}

/// Why a [`Cloth`] cannot be simulated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClothError {
    /// A buffer has the wrong length for the others.
    Length(&'static str),
    /// An index points past the end of what it indexes.
    Index(&'static str),
    /// Two constraints of a colour share a vertex, or a constraint is in no colour or in two.
    Colour(&'static str),
    /// A row of a vertex table is not the set of corners that touch the vertex.
    Rows(&'static str),
    /// A tape is not a loop the pass [`bands`] can solve.
    Band(&'static str),
}

impl Cloth<'_> {
    /// Checks everything the passes take for granted, for `vertex_count` vertices: lengths,
    /// indices, colours that really are independent, vertex tables that list every corner
    /// once. `seen` is scratch, resized here.
    ///
    /// # Errors
    /// The first thing found wrong.
    pub fn check(&self, vertex_count: usize, seen: &mut Vec<u32>) -> Result<(), ClothError> {
        let tri_count = self.tris.len() / 3;
        if !self.tris.len().is_multiple_of(3) || self.tri_rest.len() != tri_count {
            return Err(ClothError::Length("tris"));
        }
        if self.tris.iter().any(|&v| v as usize >= vertex_count) {
            return Err(ClothError::Index("tris"));
        }
        if self.tri_order.len() != tri_count {
            return Err(ClothError::Length("tri_order"));
        }
        if self.tri_order.iter().any(|&t| t as usize >= tri_count) {
            return Err(ClothError::Index("tri_order"));
        }
        let hinge_ok = |h: &Hinge| h.v.iter().all(|&v| (v as usize) < vertex_count);
        if !self.hinges.iter().all(hinge_ok) {
            return Err(ClothError::Index("hinges"));
        }
        let link_ok = |l: &Link| (l.a as usize) < vertex_count && (l.b as usize) < vertex_count;
        if !self.links.iter().all(link_ok) {
            return Err(ClothError::Index("links"));
        }

        // Colours: every triangle once, and inside a colour every vertex at most once.
        check_ranges(self.tri_colors, tri_count).map_err(ClothError::Colour)?;
        seen.clear();
        seen.resize(tri_count.max(vertex_count), u32::MAX);
        for &t in self.tri_order {
            if std::mem::replace(&mut seen[t as usize], 0) == 0 {
                return Err(ClothError::Colour("tri_order lists a triangle twice"));
            }
        }
        let stamp = |seen: &mut [u32], colour: usize, v: u32| {
            #[allow(clippy::cast_possible_truncation)] // colours are a handful
            let colour = colour as u32 + 1;
            std::mem::replace(&mut seen[v as usize], colour) == colour
        };
        seen.fill(u32::MAX);
        for (c, range) in self.tri_colors.windows(2).enumerate() {
            for &t in &self.tri_order[range[0] as usize..range[1] as usize] {
                let t = t as usize;
                for &v in &self.tris[3 * t..3 * t + 3] {
                    if stamp(seen, c, v) {
                        return Err(ClothError::Colour(
                            "two triangles of a colour share a vertex",
                        ));
                    }
                }
            }
        }
        check_ranges(self.link_colors, self.links.len()).map_err(ClothError::Colour)?;
        seen.fill(u32::MAX);
        for (c, range) in self.link_colors.windows(2).enumerate() {
            for l in &self.links[range[0] as usize..range[1] as usize] {
                if l.a == l.b || stamp(seen, c, l.a) || stamp(seen, c, l.b) {
                    return Err(ClothError::Colour("two links of a colour share a vertex"));
                }
            }
        }

        self.check_bands(vertex_count, seen)?;

        check_rows(self.vert_tris, vertex_count, 3, self.tris.len(), |e| {
            self.tris[e]
        })
        .map_err(ClothError::Rows)?;
        check_rows(
            self.vert_hinges,
            vertex_count,
            4,
            4 * self.hinges.len(),
            |e| self.hinges[e / 4].v[e % 4],
        )
        .map_err(ClothError::Rows)
    }
}

impl Cloth<'_> {
    /// What [`bands`] takes for granted: every loop inside the list and of three vertices at
    /// least, no vertex twice in a loop or in two loops (the loops are solved at once, each
    /// writing its own vertices), a seam crossed between two different vertices and never
    /// two in a row (a vertex with no side of the loop on either hand has no tangent).
    fn check_bands(&self, vertex_count: usize, seen: &mut [u32]) -> Result<(), ClothError> {
        seen.fill(u32::MAX);
        for band in self.bands {
            let (first, count) = (band.first as usize, band.count as usize);
            let Some(ring) = first
                .checked_add(count)
                .and_then(|end| self.band_vertices.get(first..end))
            else {
                return Err(ClothError::Length("bands"));
            };
            if count < 3 {
                return Err(ClothError::Band("a loop of fewer than three vertices"));
            }
            for (k, &entry) in ring.iter().enumerate() {
                let v = (entry & !BAND_JUMP) as usize;
                if v >= vertex_count {
                    return Err(ClothError::Index("bands"));
                }
                if std::mem::replace(&mut seen[v], 0) == 0 {
                    return Err(ClothError::Band("a vertex twice in the loops"));
                }
                let next = ring[(k + 1) % count];
                if entry & BAND_JUMP != 0 && next & BAND_JUMP != 0 {
                    return Err(ClothError::Band("two seams crossed in a row"));
                }
            }
        }
        Ok(())
    }
}

/// `offsets` are ranges that cover `0..len` in order.
fn check_ranges(offsets: &[u32], len: usize) -> Result<(), &'static str> {
    let ends = offsets.first() == Some(&0) && offsets.last().map(|&e| e as usize) == Some(len);
    if ends && offsets.windows(2).all(|w| w[0] <= w[1]) {
        Ok(())
    } else {
        Err("colour offsets do not cover the constraints in order")
    }
}

/// Row `v` of `csr` lists exactly the corners `e` with `vertex_of(e) == v`, each once.
fn check_rows(
    csr: Csr<'_>,
    vertex_count: usize,
    stride: usize,
    corner_count: usize,
    vertex_of: impl Fn(usize) -> u32,
) -> Result<(), &'static str> {
    debug_assert!(corner_count.is_multiple_of(stride));
    if csr.offsets.len() != vertex_count + 1 || csr.entries.len() != corner_count {
        return Err("a vertex table has the wrong length");
    }
    check_ranges(csr.offsets, corner_count)?;
    // Every entry is a corner of its row's vertex; with as many entries as corners, strictly
    // increasing inside a row, every corner is listed exactly once.
    for v in 0..vertex_count {
        let row = csr.row(v);
        let own = row
            .iter()
            .all(|&e| (e as usize) < corner_count && vertex_of(e as usize) as usize == v);
        if !own || !row.windows(2).all(|w| w[0] < w[1]) {
            return Err("a row of a vertex table is not the corners of its vertex, in order");
        }
    }
    Ok(())
}

/// What a fabric is to the solver (D72). The five presets are M4-T21, in `fabric.rs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fabric {
    /// Areal density, g/m².
    pub density: f32,
    /// Stiffness along the warp (ordito, the grain line, `v`), g/s².
    pub warp: f32,
    /// Stiffness along the weft (trama, `u`), g/s².
    pub weft: f32,
    /// Shear stiffness, g/s²: what gives on the bias (sbieco). Pulled at 45° the cloth
    /// answers with `4 / (1/warp + 1/weft + 1/bias)`.
    pub bias: f32,
    /// Bending stiffness, g·mm²/s².
    pub bend: f32,
    /// Coulomb friction on the skin (static = kinetic).
    pub friction: f32,
}

impl Fabric {
    /// Calico, the cloth of the fitting toile. **Not measured**: plausible orders of
    /// magnitude for a 150 g/m² plain cotton (1 kN/m along the threads, a tenth of it in
    /// shear), to be replaced by M4-T21.
    ///
    /// Its bending length `(B/w)^⅓` is 22 mm (D182): unbleached calico of this weight, as
    /// it comes off the bolt, is a crisp cloth. Until then it was 18 mm (`8.0e3`), and a
    /// flared skirt in it did what a limp cloth does: nine uneven waves, the deepest folded
    /// over at the side seams. At 22 mm the wheel skirt of the examples hangs in six round
    /// ones; 20 mm is not enough (`docs/plans/ruota-note.md`).
    pub const TELA: Self = Self {
        density: 150.0,
        warp: 1.2e6,
        weft: 1.0e6,
        bias: 1.0e5,
        bend: 1.6e4,
        friction: 0.4,
    };
}

/// How the stretch is solved (D64; the probe M4-T07 picks one).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrainScheme {
    /// Gauss–Seidel over the colours of [`Cloth::tri_order`]: one pass per colour.
    Colored,
    /// One gather per vertex with mass splitting: one pass, three solves per triangle.
    Jacobi,
}

/// What a step is run with, besides the fabric.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Substeps in a step of [`STEP_SECONDS`], at least 1.
    pub substeps: u32,
    pub scheme: StrainScheme,
    /// mm/s².
    pub gravity: Vec3,
    /// Fraction of the velocity lost per second, 1/s (air).
    pub damping: f32,
    /// Distance kept from the collider, mm.
    pub thickness: f32,
    /// Compliance of seam pairs and cords, s²/g (0 = rigid).
    pub link_compliance: f32,
    /// Growth of the rest metric, 0 = start metric, 1 = the paper (D61).
    pub growth: f32,
    /// Closing of the links, 0 = `rest0`, 1 = `rest1` (D63).
    pub ramp: f32,
    /// Stiffness of a thread pushed shorter than its rest over its stiffness when pulled,
    /// in `(0, 1]`; 1 is the same both ways (off: the solver of M4-T05, to the bit). Cloth
    /// does not resist compression: it buckles, at wavelengths the lattice cannot show.
    /// Under 1 a gathered edge can come near the length of its cord (D79 takes
    /// [`COMPRESSION_SOFT`]; measured in `tests/probe_weak.rs`), and a thread never gives way
    /// more easily than the cloth buckles ([`crushed`]).
    pub compression: f32,
    /// Whether a thread pushed shorter is asked for the load that buckles the cloth
    /// ([`BUCKLE_MM2`]), where the fabric folds ([`folds`]). Off, it is the soft thread of D79
    /// alone: what a garment with a flounce is solved with
    /// (`docs/plans/cuciture-e-tessuto-schiacciato-note.md`, "The flounce").
    pub buckle: bool,
}

/// What D79 sets [`Settings::compression`] to in the product.
pub const COMPRESSION_SOFT: f32 = 1e-3;

/// The shortest wave the cloth is let fold in on the lattice of the product, mm: five steps of
/// 15 mm (D77). A wave of four steps is a crest, a trough and the two nodes between: the
/// lattice draws it as a saw, and it buckles in it under `2·B/h²`, the load of Euler for 67 mm.
/// Under the load for 75 mm the cloth is crushed before it is sawn, and folds in every longer
/// wave before it is crushed.
pub const BUCKLE_WAVE_MM: f32 = 75.0;

/// `λ²/4π²` for [`BUCKLE_WAVE_MM`], mm²: what turns the compliance of the bending into that of
/// a thread pushed with the load that buckles it.
///
/// A sheet of bending stiffness `B` pushed in its plane buckles in waves of length `λ` under
/// the load of Euler, `N = 4π²·B/λ²` per unit of width, and that load does not grow as the
/// sheet is pushed further: the waves get deeper (their bending energy per unit of area is
/// `N·ε` for a strain `ε`). A thread of stiffness `k` shortened by `C` pushes back with `k·C`;
/// with the compliance `α̃_bend·C·λ²/4π²` in place of its own it pushes back with `N` whatever
/// `C` is ([`crushed`]).
///
/// Why: the soft thread of D79 pushes back with a thousandth of `k·C`, whatever the bending.
/// Crushing denim by a fifth of its width took a third of the load that folds it in waves of
/// 75 mm, wool two thirds, so they were crushed and did not fold; calico and silk, which bend
/// more easily for their threads, less so
/// (`docs/plans/cuciture-e-tessuto-schiacciato-note.md`). Now crushing costs what the shortest
/// fold costs, and a longer fold is cheaper than either.
pub const BUCKLE_MM2: f32 = 142.482;

/// A fabric whose soft thread is crushed by less than this before it pushes back with the load
/// that buckles it is left to the soft thread alone ([`folds`]): a twentieth of a step of the
/// lattice is 0.75 mm, and what is crushed by less shows nowhere. Silk, 3.5%; calico is at
/// 11%, wool 27%, jersey 42%, denim 56%.
pub const BUCKLE_LEAST: f32 = 0.05;

impl Default for Settings {
    fn default() -> Self {
        Self {
            substeps: 15,
            scheme: StrainScheme::Colored,
            gravity: Vec3::new(0.0, -GRAVITY_MM_S2, 0.0),
            damping: 1.0,
            thickness: CLOTH_THICKNESS_MM,
            link_compliance: 0.0,
            growth: 1.0,
            ramp: 1.0,
            compression: 1.0,
            buckle: true,
        }
    }
}

/// Variations of the passes that the probes of M4-T07 measure. **Not part of the solver as
/// specified**: [`Tuning::OFF`] is what [`step`] and [`substep`] run, to the bit, and what
/// the shaders are checked against. A variation enters the product only by a decision
/// written in `docs/plans/M4-note.md`, and then it moves to [`Settings`] and [`Uniforms`].
///
/// Every variation left here repeats or reorders passes that exist: none adds a branch
/// inside a pass the shaders copy (D85). The diagnoses of the tape that did not hold a
/// waist (the tape after the skin, on the skin, its grip, its solve cut short) are in the
/// history at `9e10605`, with their numbers in `docs/plans/M4-note.md`, "Da T07c".
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// The shear of a triangle solved after its two threads instead of before.
    pub shear_last: bool,
    /// How many times the bending pass runs in a substep; 1 is the solver as specified.
    pub bend_passes: u32,
    /// How many times the seams and the cords are solved in a substep; 1 is the solver as
    /// specified (2 is the fallback of rule 7 of D82, and what D86 pairs with 20 substeps:
    /// in the product a parameter of the encoder, `DRAPE_LINK_PASSES`).
    pub link_passes: u32,
}

impl Tuning {
    /// The solver as specified.
    pub const OFF: Self = Self {
        shear_last: false,
        bend_passes: 1,
        link_passes: 1,
    };
}

impl Default for Tuning {
    fn default() -> Self {
        Self::OFF
    }
}

/// The uniform block of the passes, 64 bytes, the same for every substep of a step.
///
/// The `alpha_*` are XPBD compliances already divided by `dt²` and multiplied by the areal
/// density `ρ` (g/mm²), because `pos.w` is an inverse area: `α̃ = ρ / (k·dt²)`. The stretch
/// ones are still to be multiplied by [`TriRest::inv_area`] (the energy of a triangle is
/// `½·k·A·C²`).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Uniforms {
    /// Gravity times `dt`, mm/s.
    pub gravity_dt: [f32; 3],
    /// The substep, s.
    pub dt: f32,
    pub alpha_weft: f32,
    pub alpha_warp: f32,
    pub alpha_bias: f32,
    pub alpha_bend: f32,
    pub alpha_link: f32,
    pub growth: f32,
    pub ramp: f32,
    pub friction: f32,
    pub thickness: f32,
    pub inv_dt: f32,
    /// What is left of the velocity after the damping of one substep.
    pub keep: f32,
    /// [`Settings::compression`]: 1 is off. Negative where the soft thread is left alone
    /// (a fabric that does not fold, [`folds`], or [`Settings::buckle`] off), as soft as its
    /// absolute value says.
    pub compression: f32,
}

impl Uniforms {
    #[allow(clippy::cast_precision_loss)] // substeps are tens
    pub fn new(fabric: &Fabric, settings: &Settings) -> Self {
        let dt = STEP_SECONDS / settings.substeps.max(1) as f32;
        let rho = fabric.density * M2_PER_MM2;
        // A stiffness of zero is no constraint: the compliance saturates instead of being inf,
        // so that `inv_area · α̃` is never `0 · inf`.
        let alpha = |k: f32| (rho / (k * dt * dt)).min(f32::MAX);
        Self {
            gravity_dt: (settings.gravity * dt).to_array(),
            dt,
            alpha_weft: alpha(fabric.weft),
            alpha_warp: alpha(fabric.warp),
            alpha_bias: alpha(fabric.bias),
            alpha_bend: alpha(fabric.bend),
            alpha_link: rho * settings.link_compliance / (dt * dt),
            growth: settings.growth,
            ramp: settings.ramp,
            friction: fabric.friction,
            thickness: settings.thickness,
            inv_dt: 1.0 / dt,
            keep: (1.0 - settings.damping * dt).max(0.0),
            compression: if settings.compression < 1.0
                && !(settings.buckle && folds(fabric, settings.compression))
            {
                -settings.compression
            } else {
                settings.compression
            },
        }
    }
}

/// Whether a thread of `fabric` pushed shorter is asked for the load that buckles the cloth
/// ([`BUCKLE_MM2`]): whether its softer thread, as soft as `compression` makes it, would be
/// crushed by [`BUCKLE_LEAST`] of its length before that load is reached.
#[must_use]
pub fn folds(fabric: &Fabric, compression: f32) -> bool {
    let thread = fabric.weft.min(fabric.warp);
    fabric.bend >= BUCKLE_LEAST * BUCKLE_MM2 * compression * thread
}

/// The buffers that change: one `Vec4` per vertex each. Allocated once; a step allocates
/// nothing.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// xyz mm; `w` the inverse nodal area, 1/mm² (0 = pinned).
    pub pos: Vec<Vec4>,
    /// xyz mm/s.
    pub vel: Vec<Vec4>,
    /// xyz mm: the displacement since the start of the substep.
    pub disp: Vec<Vec4>,
    /// Scratch of the gathers.
    pub delta: Vec<Vec4>,
}

impl State {
    /// At rest at `positions`, with the inverse nodal areas `inv_area` (0 = pinned).
    ///
    /// # Panics
    /// If the two slices differ in length.
    pub fn new(positions: &[Vec3], inv_area: &[f32]) -> Self {
        assert_eq!(positions.len(), inv_area.len());
        let n = positions.len();
        Self {
            pos: positions
                .iter()
                .zip(inv_area)
                .map(|(p, &w)| p.extend(w))
                .collect(),
            vel: vec![Vec4::ZERO; n],
            disp: vec![Vec4::ZERO; n],
            delta: vec![Vec4::ZERO; n],
        }
    }

    pub fn len(&self) -> usize {
        self.pos.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pos.is_empty()
    }

    /// Pins a vertex where it is.
    pub fn pin(&mut self, i: usize) {
        self.pos[i].w = 0.0;
        self.vel[i] = Vec4::ZERO;
    }

    /// Positions and velocities as bytes, for "the same bytes twice" (D73).
    pub fn bytes(&self) -> (&[u8], &[u8]) {
        (
            bytemuck::cast_slice(&self.pos),
            bytemuck::cast_slice(&self.vel),
        )
    }

    /// Whether every position and velocity is a number.
    pub fn is_finite(&self) -> bool {
        self.pos.iter().chain(&self.vel).all(|v| v.is_finite())
    }
}

/// The skin as the solver sees it: a signed distance and its gradient at a point. The probe
/// answers from the BVH, the product from the SDF grid (M4-T14).
pub trait Collider {
    /// Signed distance from the surface at `p`, mm (negative inside), and the unit vector
    /// along which it grows. Far from the surface any distance above the thickness will do.
    fn sample(&self, p: Vec3) -> (f32, Vec3);

    /// [`Collider::sample`], and how fast the distance grows along that vector, mm per mm:
    /// one for a true distance, less where a field blended between nodes turns from one wall
    /// of a crease to the other, zero where it has no slope.
    fn sample_steep(&self, p: Vec3) -> (f32, Vec3, f32) {
        let (distance, normal) = self.sample(p);
        (distance, normal, 1.0)
    }
}

/// Nothing to collide with.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoCollider;

impl Collider for NoCollider {
    fn sample(&self, _: Vec3) -> (f32, Vec3) {
        (f32::MAX, Vec3::Y)
    }
}

/// A ball, for the tests and the probes.
#[derive(Clone, Copy, Debug)]
pub struct SphereCollider {
    pub centre: Vec3,
    pub radius: f32,
}

impl Collider for SphereCollider {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        let d = p - self.centre;
        let len = d.length();
        // At the very centre every direction is as good: up.
        let n = if len > LENGTH_FLOOR_MM {
            d / len
        } else {
            Vec3::Y
        };
        (len - self.radius, n)
    }
}

/// A half-space, for the tests and the probes: solid where `(p − point)·normal < 0`.
#[derive(Clone, Copy, Debug)]
pub struct PlaneCollider {
    pub point: Vec3,
    /// Unit.
    pub normal: Vec3,
}

impl Collider for PlaneCollider {
    fn sample(&self, p: Vec3) -> (f32, Vec3) {
        ((p - self.point).dot(self.normal), self.normal)
    }
}

/// One step of [`STEP_SECONDS`]: `settings.substeps` substeps. Allocates nothing.
///
/// `cloth` must have passed [`Cloth::check`] for `state.len()` vertices.
pub fn step<C: Collider + ?Sized>(
    state: &mut State,
    cloth: &Cloth<'_>,
    fabric: &Fabric,
    settings: &Settings,
    collider: &C,
) {
    let uniforms = Uniforms::new(fabric, settings);
    for _ in 0..settings.substeps.max(1) {
        substep(state, cloth, &uniforms, settings.scheme, collider);
    }
}

/// One substep: the passes in the order of the module doc.
pub fn substep<C: Collider + ?Sized>(
    state: &mut State,
    cloth: &Cloth<'_>,
    u: &Uniforms,
    scheme: StrainScheme,
    collider: &C,
) {
    substep_tuned(state, cloth, u, scheme, &Tuning::OFF, collider);
}

/// [`substep`] with the variations of `tuning`, for the probes of M4-T07. With
/// [`Tuning::OFF`] it is [`substep`], to the bit.
pub fn substep_tuned<C: Collider + ?Sized>(
    state: &mut State,
    cloth: &Cloth<'_>,
    u: &Uniforms,
    scheme: StrainScheme,
    tuning: &Tuning,
    collider: &C,
) {
    predict(state, u);
    match scheme {
        StrainScheme::Colored => strain_colored_tuned(state, cloth, u, tuning),
        StrainScheme::Jacobi => strain_jacobi_tuned(state, cloth, u, tuning),
    }
    for _ in 0..tuning.bend_passes {
        bend(state, cloth, u);
    }
    for _ in 0..tuning.link_passes {
        links(state, cloth, u);
    }
    bands(state, cloth, u);
    for _ in 0..SKIN_PASSES {
        collide(state, collider, u);
    }
    velocity(state, u);
}

/// Pass 1, per vertex (`pos`, `vel`, `disp`: 3 buffers). Gravity enters the velocity, the
/// velocity becomes the displacement of the substep, the displacement moves the position.
/// A pinned vertex stays.
pub fn predict(state: &mut State, u: &Uniforms) {
    let gravity_dt = Vec3::from_array(u.gravity_dt);
    for ((pos, vel), disp) in state
        .pos
        .iter_mut()
        .zip(&mut state.vel)
        .zip(&mut state.disp)
    {
        if pos.w > 0.0 {
            let v = vel.truncate() + gravity_dt;
            let d = v * u.dt;
            *vel = v.extend(0.0);
            *disp = d.extend(0.0);
            *pos = (pos.truncate() + d).extend(pos.w);
        } else {
            *vel = Vec4::ZERO;
            *disp = Vec4::ZERO;
        }
    }
}

/// The compliance a thread of compliance `alpha` is solved with when its constraint (how
/// much longer it is than at rest, as a share of its length on the paper) is `constraint`.
///
/// Pulled, its own. Pushed shorter it gives way more easily, its compliance divided by
/// [`Uniforms::compression`] (D79; at 1 it is as stiff pushed as pulled, and this is off),
/// but never more easily than the cloth buckles: at most the compliance that makes it push
/// back with the load of Euler for the shortest wave of the lattice ([`BUCKLE_MM2`]), and
/// never less than its own. Where the uniforms ask for the soft thread alone (a negative
/// [`Uniforms::compression`]: a fabric that does not fold, a garment with a flounce) that
/// load is not asked.
#[inline]
#[must_use]
pub fn crushed(alpha: f32, constraint: f32, u: &Uniforms) -> f32 {
    let give = u.compression.abs();
    if give < 1.0 && constraint < 0.0 {
        let held = if u.compression > 0.0 {
            alpha.max(-constraint * u.alpha_bend * BUCKLE_MM2)
        } else {
            f32::MAX
        };
        (alpha / give).min(f32::MAX).min(held)
    } else {
        alpha
    }
}

/// The three stretch constraints of one triangle, solved one after the other on its own
/// corners: shear, weft, warp (the last one solved is the best kept, and the warp is what
/// carries the weight). Returns the corrections of the three corners.
///
/// `e1`, `e2` are the edges `x1 − x0`, `x2 − x0`; `w` the inverse masses the solve sees.
/// With `F = [e1 e2]·inv` (Müller et al. 2014, "Strain based dynamics"; here on the columns
/// of `F`, as the threads do not see each other):
/// - weft: `C = |F_u| − √g_uu`, compliance `1 / (k_weft·A)`;
/// - warp: `C = |F_v| − √g_vv`, compliance `1 / (k_warp·A)`;
/// - shear: `C = F_u·F_v − g_uv`, compliance `1 / (k_bias·A)`.
///
/// Each is one XPBD iteration from a zero multiplier: `Δλ = −C / (Σ wᵢ|∇ᵢC|² + α̃)`,
/// `Δxᵢ = wᵢ ∇ᵢC Δλ`. Since `F_u = a·e1 + c·e2`, `∇₁F_u = a`, `∇₂F_u = c`, `∇₀F_u = −(a+c)`
/// (times the identity), and the same with `b`, `d` for `F_v`.
///
/// A thread shorter than its rest is solved with the compliance of [`crushed`]. `tuning` is
/// [`Tuning::OFF`] in the solver as specified: shear first.
#[inline]
#[allow(clippy::many_single_char_names, clippy::similar_names)]
fn solve_triangle(
    e1: Vec3,
    e2: Vec3,
    w: [f32; 3],
    rest: &TriRest,
    u: &Uniforms,
    tuning: &Tuning,
) -> [Vec3; 3] {
    let [a, b, c, d] = rest.inv;
    // The rest metric now. Written `m + s·(target − m)` so that a start metric equal to the
    // paper gives the paper exactly, whatever `s` (a `mix()` would not).
    let [m_uu, m_uv, m_vv] = rest.metric0;
    let g_uu = m_uu + u.growth * (1.0 - m_uu);
    let g_uv = m_uv + u.growth * (0.0 - m_uv);
    let g_vv = m_vv + u.growth * (1.0 - m_vv);
    let mut delta = [Vec3::ZERO; 3];

    // Shear, on the edges as they are when it is solved.
    let shear = |e1: Vec3, e2: Vec3, delta: &mut [Vec3; 3]| {
        let fu = e1 * a + e2 * c;
        let fv = e1 * b + e2 * d;
        let constraint = fu.dot(fv) - g_uv;
        let grad1 = fv * a + fu * b;
        let grad2 = fv * c + fu * d;
        let grad0 = -(grad1 + grad2);
        let denominator = w[0] * grad0.length_squared()
            + w[1] * grad1.length_squared()
            + w[2] * grad2.length_squared()
            + rest.inv_area * u.alpha_bias;
        let lambda = -constraint / denominator.max(DENOMINATOR_FLOOR);
        delta[0] += grad0 * (w[0] * lambda);
        delta[1] += grad1 * (w[1] * lambda);
        delta[2] += grad2 * (w[2] * lambda);
    };
    if !tuning.shear_last {
        shear(e1, e2, &mut delta);
    }
    // Weft, then warp: the same constraint on a column of F.
    for (p, q, target, alpha) in [(a, c, g_uu, u.alpha_weft), (b, d, g_vv, u.alpha_warp)] {
        let f = (e1 + (delta[1] - delta[0])) * p + (e2 + (delta[2] - delta[0])) * q;
        let len = f.length();
        let dir = f / len.max(STRETCH_FLOOR);
        let constraint = len - target.sqrt();
        // A thread pushed shorter gives way more easily (off at 1; a `select` in a shader).
        let alpha = crushed(alpha, constraint, u);
        let r = -(p + q);
        let denominator = w[0] * (r * r) + w[1] * (p * p) + w[2] * (q * q) + rest.inv_area * alpha;
        let lambda = -constraint / denominator.max(DENOMINATOR_FLOOR);
        delta[0] += dir * (w[0] * r * lambda);
        delta[1] += dir * (w[1] * p * lambda);
        delta[2] += dir * (w[2] * q * lambda);
    }
    if tuning.shear_last {
        let (d1, d2) = (delta[1] - delta[0], delta[2] - delta[0]);
        shear(e1 + d1, e2 + d2, &mut delta);
    }
    delta
}

/// The three vertices of triangle `t`.
#[inline]
fn corners(tris: &[u32], t: usize) -> [usize; 3] {
    [
        tris[3 * t] as usize,
        tris[3 * t + 1] as usize,
        tris[3 * t + 2] as usize,
    ]
}

/// Moves vertex `i` by `d`, in the position and in the displacement of the substep.
#[inline]
fn shift(pos: &mut [Vec4], disp: &mut [Vec4], i: usize, d: Vec3) {
    pos[i] = (pos[i].truncate() + d).extend(pos[i].w);
    disp[i] = (disp[i].truncate() + d).extend(0.0);
}

/// Pass 2, coloured: one pass per colour, per triangle of the colour (`pos`, `disp`, `tris`,
/// `tri_rest`, `tri_order`: 5 buffers). The triangles of a colour share no vertex, so the
/// order inside a colour does not matter and the pass is a parallel Gauss–Seidel sweep.
pub fn strain_colored(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms) {
    strain_colored_tuned(state, cloth, u, &Tuning::OFF);
}

/// [`strain_colored`] with the variations of `tuning` (the probes of M4-T07).
pub fn strain_colored_tuned(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms, tuning: &Tuning) {
    let (pos, disp) = (&mut state.pos, &mut state.disp);
    for range in cloth.tri_colors.windows(2) {
        for &t in &cloth.tri_order[range[0] as usize..range[1] as usize] {
            let t = t as usize;
            let [i0, i1, i2] = corners(cloth.tris, t);
            let p0 = pos[i0].truncate();
            let e1 = pos[i1].truncate() - p0;
            let e2 = pos[i2].truncate() - p0;
            let w = [pos[i0].w, pos[i1].w, pos[i2].w];
            let delta = solve_triangle(e1, e2, w, &cloth.tri_rest[t], u, tuning);
            shift(pos, disp, i0, delta[0]);
            shift(pos, disp, i1, delta[1]);
            shift(pos, disp, i2, delta[2]);
        }
    }
}

/// Pass 2, Jacobi: per vertex, a gather over its triangles into `delta` (`pos`, `delta`,
/// `tris`, `tri_rest`, the two arrays of `vert_tris`: 6 buffers), then [`apply_delta`].
///
/// Mass splitting (Tonge et al. 2012, "Mass splitting for jitter-free parallel rigid body
/// simulation"): a vertex in `n` triangles is `n` bodies of mass `m/n`, each solved in its
/// own triangle, and moves by the mean of the `n` answers. So every triangle is solved with
/// the inverse masses `nᵢ·wᵢ` and corner `i` takes `1/nᵢ` of its correction. Unlike a plain
/// sum this cannot overshoot, and unlike a plain mean it gives the true force when the
/// compliance dominates. `nᵢ` is the length of the vertex's row.
pub fn strain_jacobi(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms) {
    strain_jacobi_tuned(state, cloth, u, &Tuning::OFF);
}

/// [`strain_jacobi`] with the variations of `tuning` (the probes of M4-T07).
pub fn strain_jacobi_tuned(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms, tuning: &Tuning) {
    let pos = &state.pos;
    let rows = cloth.vert_tris;
    for (v, out) in state.delta.iter_mut().enumerate() {
        let mut sum = Vec3::ZERO;
        for &entry in rows.row(v) {
            let (t, corner) = ((entry / 3) as usize, (entry % 3) as usize);
            let [i0, i1, i2] = corners(cloth.tris, t);
            let p0 = pos[i0].truncate();
            let e1 = pos[i1].truncate() - p0;
            let e2 = pos[i2].truncate() - p0;
            let n = [rows.count(i0), rows.count(i1), rows.count(i2)];
            let w = [pos[i0].w * n[0], pos[i1].w * n[1], pos[i2].w * n[2]];
            let delta = solve_triangle(e1, e2, w, &cloth.tri_rest[t], u, tuning);
            sum += delta[corner] * (1.0 / n[corner]);
        }
        *out = sum.extend(0.0);
    }
    apply_delta(state);
}

/// Pass 3: per vertex, a gather over its hinges into `delta` (`pos`, `delta`, `hinges`, the
/// two arrays of `vert_hinges`: 5 buffers), then [`apply_delta`].
///
/// Bergou et al. 2006: for a hinge flat at rest the bending energy is `½·k_bend·|Σ kᵢxᵢ|²`
/// (the weights of [`Hinge::k`]). As an XPBD constraint `C = |q|`, `q = Σ kᵢxᵢ`, with
/// compliance `1/k_bend`: `∇ᵢC = kᵢ·q/|q|`, so the correction is
/// `Δxᵢ = −wᵢ kᵢ q / (Σ wⱼkⱼ² + α̃)`: no angle, no normal, no square root, and nothing to
/// divide by when the hinge is flat. `q` is taken on the edges from vertex 0 (the weights
/// sum to zero), never on the positions. Mass splitting as in [`strain_jacobi`].
///
/// Then, once the cloth is whole ([`FOLD_GROWTH`]), a second gather over the same hinges for
/// those folded past 105°: [`fold`]. It is a loop of its own, after the first, and leaves
/// `delta` as the first wrote it wherever no hinge of the vertex is folded: a cloth that folds
/// nowhere past 105° is bent by the same operations as before, to the bit.
pub fn bend(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms) {
    let pos = &state.pos;
    let rows = cloth.vert_hinges;
    for (v, out) in state.delta.iter_mut().enumerate() {
        let mut sum = Vec3::ZERO;
        for &entry in rows.row(v) {
            let hinge = &cloth.hinges[(entry / 4) as usize];
            let [i0, i1, i2, i3] = hinge.v.map(|i| i as usize);
            let k = hinge.k;
            let p0 = pos[i0].truncate();
            let q = (pos[i1].truncate() - p0) * k[1]
                + (pos[i2].truncate() - p0) * k[2]
                + (pos[i3].truncate() - p0) * k[3];
            let denominator = rows.count(i0) * pos[i0].w * (k[0] * k[0])
                + rows.count(i1) * pos[i1].w * (k[1] * k[1])
                + rows.count(i2) * pos[i2].w * (k[2] * k[2])
                + rows.count(i3) * pos[i3].w * (k[3] * k[3])
                + u.alpha_bend;
            let scale = -(pos[v].w * k[(entry % 4) as usize]) / denominator.max(DENOMINATOR_FLOOR);
            sum += q * scale;
        }
        *out = sum.extend(0.0);
        if u.growth < FOLD_GROWTH {
            continue;
        }
        let mut open = Vec3::ZERO;
        let mut folded = false;
        for &entry in rows.row(v) {
            let hinge = &cloth.hinges[(entry / 4) as usize];
            let at = hinge.v.map(|i| pos[i as usize]);
            let shares = [0, 1, 2, 3].map(|c| rows.count(hinge.v[c] as usize) * at[c].w);
            if let Some(fold) = fold(at.map(Vec4::truncate), shares, hinge.k, u.alpha_bend) {
                open -= fold.gradient[(entry % 4) as usize] * (pos[v].w * fold.step);
                folded = true;
            }
        }
        if folded {
            *out = (sum + open).extend(0.0);
        }
    }
    apply_delta(state);
}

/// What [`fold`] adds to the torque of the quadratic model on a hinge, over `k_bend·c²`
/// (`c² = |e|²/(A0 + A1)`, what the weights of [`Hinge::k`] make of an edge `e` between two
/// triangles of areas `A0`, `A1`), and how fast that grows with the fold angle θ (0 flat, π
/// folded back), as the cosine of the angle gives them. Both are 0 up to 105°
/// ([`FOLD_FROM_COS`]).
///
/// **What fails.** The energy of the quadratic model is `½·|q|² = 2·sin²(θ/2) = 1 − cos θ` and
/// its torque `sin θ`: it grows to the right angle and then falls, to nothing where the two
/// triangles lie on each other, because the model measures the curvature by the sum of the two
/// conormals, which cannot be longer than 2. A compressed fold that passes the right angle
/// therefore snaps shut, and stays shut: on a lattice of 15 mm it stood at 172°, held open by
/// the thickness of the contact alone, a crease as sharp as a pressed one
/// (`docs/plans/seta-pieghe-note.md`).
///
/// **The loop.** A fold of real cloth is a loop. Between two layers `g` apart there is room
/// for a loop of radius `g/2` at most, and a strip bent to the radius `r` through a half turn
/// holds `½·B·π/r` per unit length: the energy of a fold goes as **one over the distance
/// between its two layers**. One step of the lattice from the edge the two triangles of a
/// hinge are `2·h·cos(θ/2)` apart, and `cos(θ/2) = √((1 + cos θ)/2)`, so the energy of the
/// loop is `a/√(1 + cos θ)`. With `a = 2` its torque,
///
/// `sin θ·(1 + cos θ)^(−3/2)`,
///
/// is that of the quadratic model at the right angle, 1; for a square lattice the loop
/// itself gives `a = π/√2`, a tenth more.
///
/// **The fade.** What is added is the loop's torque less the quadratic model's,
/// `sin θ·((1 + cos θ)^(−3/2) − 1)`, times a fade `s` that goes from 0 at 105° to 1 at 120°
/// ([`FOLD_WHOLE_COS`]): `s = t²·(3 − 2t)`, with `t` the share of the way from the one cosine
/// to the other. The torque of a hinge is then 1 at 90°, 0.966 at 105°, 1.17 at 110°, 1.78 at
/// 115°, 2.45 at 120°, 10.2 at 150°: where it fell to nothing it now sags by a thirtieth and
/// then rises without end.
///
/// Why from 105° and not from the right angle, where the two torques meet: up to there the
/// quadratic model has lost a thirtieth of its torque and nothing snaps, and the cloth that
/// stops short of it is most of what is worn. Calico and wool hanging free fold to 90° to
/// 104° at rest or for a few steps of the fall (`seta-pieghe-note.md`), and the tests that
/// hold how they hang stand within a thousandth of their limits: pushed by as little as a
/// hundredth of the torque from 90° on, the hem of the wheel skirt in calico closed 0.4 cm²
/// less and its two sides at 54 came 0.2 mm further from each other's image. A hinge that
/// does not pass 105° gets nothing, so a cloth that folds nowhere past it is bent by the same
/// operations as before, to the bit.
///
/// The second number is the derivative of the first by the angle: with `τ` the loop's torque
/// less the quadratic's and `τ′ = ½·(3 − cos θ)·(1 + cos θ)^(−3/2) − cos θ` its own,
/// `s·τ′ + s′·τ`, `s′ = 6t·(1 − t)·sin θ/(cos 105° − cos 120°)`. `1 + cos θ` is not taken
/// under [`FOLD_OPEN_FLOOR`].
///
/// The curvature that grows without bound as an edge folds back is that of discrete elastic
/// rods, `2·tan(θ/2)` (Bergou et al. 2008, "Discrete elastic rods"), which Tamstorf and
/// Grinspun 2013 ("Discrete bending forces and their Jacobians") take to hinges; here it is
/// the energy that is matched to a loop, not the curvature, and only where the quadratic
/// model fails.
#[must_use]
pub fn fold_torque(cos: f32) -> [f32; 2] {
    if cos >= FOLD_FROM_COS {
        return [0.0, 0.0];
    }
    let cos = cos.max(FOLD_OPEN_FLOOR - 1.0);
    let open = 1.0 + cos;
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    let tight = 1.0 / (open * open.sqrt());
    let (torque, slope) = (sin * (tight - 1.0), 0.5 * (3.0 - cos) * tight - cos);
    let span = FOLD_FROM_COS - FOLD_WHOLE_COS;
    let t = ((FOLD_FROM_COS - cos) / span).min(1.0);
    let fade = t * t * (3.0 - 2.0 * t);
    let fade_slope = 6.0 * t * (1.0 - t) * sin / span;
    [fade * torque, fade * slope + fade_slope * torque]
}

/// What opens a hinge folded past 105°: see [`fold`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fold {
    /// The gradient of the fold angle at the four vertices of the hinge, 1/mm: along the
    /// normals of the two triangles at the opposite vertices, and what balances them at the two
    /// ends of the edge. They sum to zero and turn nothing.
    pub gradient: [Vec3; 4],
    /// A vertex of inverse area `w` moves by `−w·step·gradient`: mm³.
    pub step: f32,
}

/// The second term of [`bend`], for one hinge: `x` its four vertices (the two of the edge,
/// then the opposite one of each triangle), `shares` the inverse area of each times the
/// hinges it is in (the mass splitting of [`bend`]), `k` its weights. `None` up to 105°
/// ([`FOLD_FROM_COS`]), and for a hinge with a triangle or an edge of no size.
///
/// **Why a term of its own.** Past a right angle the force of the quadratic model is the
/// wrong one twice over. Its size falls ([`fold_torque`]); and its direction is that of the
/// mean curvature normal, the sum of the two conormals, which for a fold nearly closed lies
/// *in* the two triangles: it pulls the opposite vertices towards the edge and turns nothing.
/// Making it larger (a gain `θ/sin θ` was tried, `docs/plans/ruota-note.md`) only squeezes the
/// cloth beside the fold, which gives way: pushed, a thread is a thousand times softer than
/// pulled ([`COMPRESSION_SOFT`]). So the extra torque is applied as a torque: along the
/// gradient of the fold angle (Grinspun et al. 2003, "Discrete shells"; the four directions of
/// Bridson et al. 2003, "Simulation of clothing with folds and wrinkles"), `n0·|e|/|n0|²` and
/// `n1·|e|/|n1|²` at the two opposite vertices, towards the other triangle, and at the ends of
/// the edge what makes the four sum to zero and turn nothing: each opposite vertex shared
/// between the two ends as the foot of its height divides the edge.
///
/// **How much.** The force on vertex `i` is `−k_bend·c²·τ(θ)·∇ᵢθ` with `τ` the first of
/// [`fold_torque`]. As for the first term the step is implicit, so that a fold pressed nearly
/// shut, where `τ` is huge, is not thrown open: one Newton step of the hinge alone,
/// `Δxᵢ = −wᵢ·c²τ·∇ᵢθ / (c²τ′·Σⱼ wⱼ|∇ⱼθ|² + α̃)`, with `τ′` the second of [`fold_torque`]
/// (Baraff and Witkin 1998, "Large steps in cloth simulation", linearise the force the same
/// way). While `α̃` leads it is the force itself; where the fold is stiff the angle goes at
/// most the Newton step `τ/τ′` back, which from 120° is to 103° and from anywhere else stops
/// short of that.
/// `c²` is read from the hinge as it is, `k₂k₃·|n0||n1|/|e|²`: on the paper that is
/// `|e|²/(A0 + A1)` times the layers of [`Hinge::k`], with no number more in the hinge.
#[must_use]
pub fn fold(x: [Vec3; 4], shares: [f32; 4], k: [f32; 4], alpha_bend: f32) -> Option<Fold> {
    let edge = x[1] - x[0];
    let (to2, to3) = (x[2] - x[0], x[3] - x[0]);
    let (n0, n1) = (edge.cross(to2), to3.cross(edge));
    let across = n0.dot(n1);
    if across >= 0.0 {
        return None;
    }
    let (l0, l1, e2) = (n0.dot(n0), n1.dot(n1), edge.dot(edge));
    let areas = (l0 * l1).sqrt();
    if areas <= FOLD_AREAS_FLOOR_MM4 || e2 <= LENGTH_FLOOR_MM * LENGTH_FLOOR_MM {
        return None;
    }
    let cos = across / areas;
    if cos >= FOLD_FROM_COS {
        return None;
    }
    let [torque, slope] = fold_torque(cos);
    // The side of the first triangle the second is on: the angle grows as the opposite
    // vertices come towards each other. Folded flat there is no side, and nothing is added.
    let over = to3.dot(n0);
    let side = if over > 0.0 {
        1.0
    } else if over < 0.0 {
        -1.0
    } else {
        0.0
    };
    let length = e2.sqrt();
    let g2 = n0 * (side * length / l0);
    let g3 = n1 * (side * length / l1);
    let (f0, f1) = (to2.dot(edge) / e2, to3.dot(edge) / e2);
    let g0 = -(1.0 - f0) * g2 - (1.0 - f1) * g3;
    let g1 = -f0 * g2 - f1 * g3;
    let c2 = k[2] * k[3] * areas / e2;
    let spread = shares[0] * g0.dot(g0)
        + shares[1] * g1.dot(g1)
        + shares[2] * g2.dot(g2)
        + shares[3] * g3.dot(g3);
    let step = c2 * torque / (c2 * slope * spread + alpha_bend).max(DENOMINATOR_FLOOR);
    Some(Fold {
        gradient: [g0, g1, g2, g3],
        step,
    })
}

/// Second half of a gather, per vertex (`pos`, `disp`, `delta`: 3 buffers): the gathered
/// correction moves the vertex. A shader may fold it into the gather by writing a second
/// position buffer; the numbers are the same.
fn apply_delta(state: &mut State) {
    for ((pos, disp), delta) in state.pos.iter_mut().zip(&mut state.disp).zip(&state.delta) {
        let d = delta.truncate();
        *pos = (pos.truncate() + d).extend(pos.w);
        *disp = (disp.truncate() + d).extend(0.0);
    }
}

/// Pass 4: seam pairs and cords, one pass per colour, per link (`pos`, `disp`, `links`: 3
/// buffers).
///
/// A distance constraint `C = |xa − xb| − r`, with `r = rest0 + ramp·(rest1 − rest0)`:
/// `Δxa = −wa·(C / (wa + wb + α̃))·n`, `n = (xa − xb)/|xa − xb|`. Written as
/// `(1 − r/|d|)·d` it needs no direction when `r = 0`, which is a closed seam: two vertices
/// already together are left alone instead of being pushed along a direction of noise.
pub fn links(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms) {
    let (pos, disp) = (&mut state.pos, &mut state.disp);
    for range in cloth.link_colors.windows(2) {
        for link in &cloth.links[range[0] as usize..range[1] as usize] {
            let (a, b) = (link.a as usize, link.b as usize);
            let (wa, wb) = (pos[a].w, pos[b].w);
            let d = pos[a].truncate() - pos[b].truncate();
            let len = d.length();
            let rest = link.rest0 + u.ramp * (link.rest1 - link.rest0);
            let stretch = (len - rest) / len.max(LENGTH_FLOOR_MM);
            let correction = d * (stretch / (wa + wb + u.alpha_link).max(DENOMINATOR_FLOOR));
            shift(pos, disp, a, correction * -wa);
            shift(pos, disp, b, correction * wb);
        }
    }
}

/// Side `k` of the loop `ring`, from its vertex `k` to the next: the unit vector along it and
/// its length, mm. A side shorter than [`LENGTH_FLOOR_MM`] has no direction (zero).
#[inline]
fn band_side(pos: &[Vec4], ring: &[u32], k: usize) -> (Vec3, f32) {
    let a = (ring[k] & !BAND_JUMP) as usize;
    let b = (ring[(k + 1) % ring.len()] & !BAND_JUMP) as usize;
    let d = pos[b].truncate() - pos[a].truncate();
    let len = d.length();
    (d / len.max(LENGTH_FLOOR_MM), len)
}

/// Pass 5: the tapes (D76, D85), one solve per loop (`pos`, `disp`, `delta`, `bands`,
/// `band_vertices`: 5 buffers). On the GPU one invocation is one loop: it walks its vertices
/// twice and writes only them, so the loops, which share no vertex, are solved at once. Of
/// the uniform block it reads `ramp` and `alpha_link`, which are there for the links: the
/// pass has no uniform of its own, and it never looks at the skin.
///
/// One constraint for the whole loop, and one-sided: with `x_0 … x_{n−1}` its vertices,
/// `C = Σ_k |x_{k+1} − x_k| − L ≤ 0`, `L = rest0 + ramp·(rest1 − rest0)`. The local
/// constraints cannot hold a waist: what a constraint carries in a substep is about
/// `displacement / dt²`, and every triangle of a rim that is 2% too long is within its own
/// tolerance while the rim is 2% too long all round and slides down the hips (M4-T07). Here
/// the whole excess of the loop is one number.
///
/// With `t_k` the unit vector along side `k`, `∇_k C = t_{k−1} − t_k`: the turning of the
/// loop at the vertex, which points to the inside of the bend and is zero where the loop is
/// straight. One XPBD iteration from a zero multiplier, as everywhere here:
/// `Δλ = −C / (Σ_k w_k |∇_k C|² + α̃)`, `Δx_k = w_k ∇_k C Δλ`, only if `C > 0`. The gradient
/// of the length of a polygon is its discrete curvature vector, so this is one explicit
/// step of the curve-shortening flow of the loop, scaled so that to first order the loop is
/// exactly `L` long after it. The tape is as rigid as the seams (`alpha_link`).
///
/// **Within what is stable** (D85; measured by M4-T07c). The size of that step grows with
/// the excess, and an explicit step of a flow that smooths is stable only up to a size. A
/// zigzag of amplitude `a` on sides of length `s` has `|∇_k C| = 4a/s`, so the step
/// multiplies it by `1 − 4·w·|Δλ| / s`: flattened while `|Δλ| ≤ s / (4w)`, turned over
/// beyond, and growing beyond twice that. So the multiplier is cut there:
/// `|Δλ| ≤ min_k s_k / (4·w_k)`, `s_k` the shorter of the two sides of vertex `k` and `w_k`
/// the inverse mass it moves with. One `min` per vertex in the first walk and one `max` on
/// the multiplier. On a round loop of `n` equal sides and masses the limit is an excess of
/// `π²·s/n` (3 mm for a waist of 720 mm at 15 mm): under it the solve is the whole one, to
/// the bit. No vertex ever moves farther than half its shorter side
/// (`|Δx_k| ≤ |∇_k C|·s_k/4` and `|∇_k C| ≤ 2`). A tape that cannot carry its load within
/// the limit slides instead of shaking; a loop far too long comes to its tape over several
/// substeps instead of one. A pinned vertex sets no limit (`w = 0`), and a side of no length
/// sets it to zero: the tape waits for the cloth, whose triangles own that side, to open it.
///
/// **What a tape carries** (M4-T07c). A constraint solved once per substep from a
/// multiplier of zero holds a force only as what is left of its violation: a loop of `n`
/// vertices of mass `m` under a tension `T` stays longer than its tape by
/// `C* = T·dt²·Σ w|∇C|² = 4π²·T·dt² / (n·m)`, whatever the pitch (`n·m` is the mass of the
/// rim). It is the Courant condition of the tape as a string, wave speed `√(T·s/m)`:
/// `C* ≤ π²·s/n` is `dt ≤ ½·s·√(m / (T·s))`. The waist of a wheel skirt of 127 g of calico
/// on the hips of a 44 takes about 1 N; with the vertices of bare cloth (0.018 g at 15 mm)
/// that is 60 mm of excess at 15 substeps, twenty times the limit above, and then the tape
/// only slides. So the tape has the weight of the finished edge it stands for
/// ([`BAND_CLOTH_MM`], D83): the packing adds it to the nodal areas of its vertices, in
/// `pos.w`, and nothing changes here. With it `C*` is about 3 mm at 15 substeps and under
/// 1 mm at 30.
///
/// **And the skin.** The correction lies in the plane of the loop: for a waist, horizontal
/// and inwards, which is into the skin. [`collide`], which comes after, takes the part into
/// the skin back, and its friction the part along it whenever the slope of the skin is
/// under the friction angle: on hips the vertex is where it was (a test), and what is left
/// of the tape is its pressure, which is friction. That is why the weight is what holds a
/// waist, and why this pass does not need to know where the skin is.
///
/// **Seams.** Where the loop crosses a seam ([`BAND_JUMP`]) the two vertices are one point
/// of the garment held by a [`Link`], and the step between them counts as long as the rest
/// of that link: it is in neither the sum nor `L`. Its direction is never taken (two
/// vertices sewn together are at a distance of noise). The two are solved as the one body
/// they are: both get the turning between the side that comes into the first and the side
/// that leaves the second, and both move by it with the inverse mass of the two together,
/// `w_a·w_b / (w_a + w_b)`, counted once in the sum; their limit is that inverse mass
/// against the shorter of those two sides. So the tape pulls across the seam as it does
/// along the cloth, does not open it, and the corrections of a loop still sum to no
/// momentum (`Σ Δx_k / w_k = Δλ·Σ ∇_k C = 0`: the sides telescope).
///
/// The first walk writes to `delta` the gradient of each vertex (xyz) and the inverse mass
/// it moves with (`w`), and sums the length, the denominator and the limit; the second
/// reads `delta` back and moves. So every gradient is taken from the positions before the
/// solve, a loop within its length costs one walk, and `delta` is left dirty, as after any
/// gather.
pub fn bands(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms) {
    let (pos, disp, delta) = (&mut state.pos, &mut state.disp, &mut state.delta);
    for band in cloth.bands {
        let ring = &cloth.band_vertices[band.first as usize..(band.first + band.count) as usize];
        let n = ring.len();
        let rest = band.rest0 + u.ramp * (band.rest1 - band.rest0);
        let (mut length, mut denominator) = (0.0_f32, u.alpha_link);
        // The largest multiplier that turns no zigzag over.
        let mut stable = f32::MAX;
        for k in 0..n {
            let previous = (k + n - 1) % n;
            let next = (k + 1) % n;
            let (jump_before, jump_after) =
                (ring[previous] & BAND_JUMP != 0, ring[k] & BAND_JUMP != 0);
            // The side that comes into the vertex and the one that leaves it, each taken
            // beyond the seam if the step next to the vertex is one.
            let before = if jump_before {
                (previous + n - 1) % n
            } else {
                previous
            };
            let after = if jump_after { next } else { k };
            let (t_in, len_in) = band_side(pos, ring, before);
            let (t_out, len) = band_side(pos, ring, after);
            let v = (ring[k] & !BAND_JUMP) as usize;
            let gradient = t_in - t_out;
            let mut w = pos[v].w;
            if jump_before || jump_after {
                // Sewn to the vertex on the other side of the seam: the two as one body.
                let other = if jump_after { next } else { previous };
                let w_other = pos[(ring[other] & !BAND_JUMP) as usize].w;
                w = w * w_other / (w + w_other).max(DENOMINATOR_FLOOR);
            }
            if !jump_after {
                length += len;
            }
            // The vertex between its two sides (the two of a seam between theirs).
            stable = stable.min(len_in.min(len) / (4.0 * w).max(DENOMINATOR_FLOOR));
            if !jump_before {
                denominator += w * gradient.length_squared();
            }
            delta[v] = gradient.extend(w);
        }
        let constraint = length - rest;
        if constraint <= 0.0 {
            continue;
        }
        let lambda = (-constraint / denominator.max(DENOMINATOR_FLOOR)).max(-stable);
        for &entry in ring {
            let v = (entry & !BAND_JUMP) as usize;
            let correction = delta[v].truncate() * (delta[v].w * lambda);
            shift(pos, disp, v, correction);
        }
    }
}

/// How many times the pass of the skin runs in a substep, one after the other: see
/// [`collide`], "A crease narrower than the cloth". A repeat of a pass that exists, as the
/// seams solved twice are (D85): on the GPU one more dispatch of the same shader.
pub const SKIN_PASSES: u32 = 2;

/// Two walls whose normals have a cosine under this (26 degrees apart) are the two walls of a
/// crease, and not one wall read a little turned ([`collide`]). The threshold of D134.
pub const WEDGE_COS: f32 = 0.9;

/// The least `1 − (n₁·n₂)²` for which two walls are solved together ([`collide`]): under it
/// (18 degrees from parallel) their intersection is too far to be a push of the skin.
pub const WEDGE_DET_MIN: f32 = 0.1;

/// The least slope of the field, mm per mm, by which a depth is divided ([`collide`]).
pub const WEDGE_STEEP_MIN: f32 = 0.2;

/// Two walls push together by this many times the thickness at most ([`collide`]): 8 mm, what
/// a pull of a millimetre a substep needs between walls 15 degrees apart. What needs more is a
/// vertex deep in the skin, which comes out one wall at a time.
pub const WEDGE_PUSH_MAX: f32 = 4.0;

/// Pass 6: the skin, per vertex (`pos`, `disp` and the distance field: 2 buffers). A
/// substep runs it [`SKIN_PASSES`] times.
///
/// A vertex closer than the thickness is pushed out along the gradient by the depth `h`.
/// Then Coulomb friction on positions (Macklin et al. 2014, "Unified particle physics",
/// eq. 24): of the displacement of the substep along the surface, `Δt`, the contact takes
/// away at most `μ·h`: all of it if `|Δt| ≤ μ·h` (the vertex sticks), else that much (it
/// slides). At rest on a slope gravity gives `h = g·dt²·cos θ` and `|Δt| = g·dt²·sin θ`: it
/// sticks exactly when `tan θ ≤ μ`. The skin does not move during a step.
///
/// **A crease narrower than the cloth** (an armpit, the fold of a groin; measured on
/// `corpetto-piega` at size 54, `docs/plans/M4-note.md`, "Corpetto 54: perché non si
/// ferma"). Where two walls of skin are closer than twice the thickness, the field has a
/// ridge between them that is under the thickness, and its gradient turns from one wall to
/// the other across it: there is no room for the cloth, and a vertex the cloth pulls in is
/// under the thickness on both sides. One push along the gradient of the nearer wall
/// carries it across the ridge, into the other wall, by about as much; the next substep
/// finds it there and pushes it back. Each push is a displacement of the substep, so a
/// speed (`h / dt`: 0.5 mm are 900 mm/s at 30 substeps), turned over by the next: the
/// vertex never rests, however long it is left.
///
/// So the pass runs twice: the second finds the vertex where the first left it, against
/// the other wall, and pushes it out of that one too, with the friction of that contact.
/// These are two steps of the alternating projections onto the two half-spaces (von
/// Neumann 1950; Bregman 1965 for convex sets), which end on their intersection: at once
/// if the walls are at a right angle, and short of it by `|cos|` of their angle each
/// further pair otherwise. What makes the vertex rest is that it ends every substep on the
/// same side, pushed last by the same wall: its displacement over the substep is then zero
/// and so is its speed. That holds for walls at a right angle or closer (normals with
/// `n₁·n₂ ≤ 0`, as in the armpit: −0.08): the second push takes the vertex back under the
/// first wall by `|n₁·n₂|` of itself, so the first wall is again the nearer at the next
/// substep. On a smooth skin the second pass finds the vertex at the thickness and does
/// nothing, but for what the first left because the slope of a blended field is a little
/// shorter than one (the depth is never divided by it).
///
/// **Both walls at once** (D134, D203). Taking turns is not enough where the crease is wider
/// than a right angle (`n₁·n₂ > 0`: the second push leaves the vertex clear of the first
/// wall), nor in the field of the product, whose slope across a crease is shorter than one
/// (0.57 and 0.78 mm per mm in the armpits of the bodice at 46 and 52): there a push by the
/// depth falls short of the wall by a different part on each side, and the vertex went on at
/// 18 to 140 mm/s for ever. So a vertex a wall pushes looks for another where the exact step
/// off the first lands, `d₁·n₁` with `d = h / |∇|`; if one is there, turned by more than
/// [`WEDGE_COS`], the push is the shortest that leaves both, `λ₁n₁ + λ₂n₂` with
///
/// ```text
/// λ₁ + c·λ₂ = d₁,   c·λ₁ + λ₂ = d₂,   c = n₁·n₂
/// ```
///
/// (`d₁`, `d₂` how far each wall is along its normal from where the vertex was), and friction
/// takes away what the vertex moved along the crease, by the two pushes. The vertex ends every
/// substep on the line where the walls meet, whichever wall it met first: its displacement is
/// zero, and so is its speed. A negative `λ` (one wall is enough), walls nearly parallel or a
/// field nearly flat ([`WEDGE_DET_MIN`], [`WEDGE_STEEP_MIN`]) and a push too long to be that
/// of a crease ([`WEDGE_PUSH_MAX`]) are left to the push of one wall.
///
/// Only once the cloth has its size (`growth` at 1). What it is for is rest, and while the
/// garment is put on nothing rests: the armholes come out of the skin where they were laid,
/// and held in the armpit in those first steps a free edge folded on itself and stayed folded
/// (`abito-monospalla` at 48 and 52: three fabrics of ten never came to rest).
pub fn collide<C: Collider + ?Sized>(state: &mut State, collider: &C, u: &Uniforms) {
    let grown = u.growth >= 1.0;
    for (pos, disp) in state.pos.iter_mut().zip(&mut state.disp) {
        if pos.w <= 0.0 {
            continue;
        }
        let p = pos.truncate();
        let (distance, normal, steep) = collider.sample_steep(p);
        let depth = u.thickness - distance;
        if depth <= 0.0 {
            continue;
        }
        let d = disp.truncate();
        let both = if grown {
            wedge(collider, u.thickness, p, normal, depth, steep)
        } else {
            None
        };
        let correction = if let Some(both) = both {
            let along = both.line * (d + both.push).dot(both.line);
            let taken = (u.friction * both.load / along.length().max(LENGTH_FLOOR_MM)).min(1.0);
            both.push - along * taken
        } else {
            let moved = d + normal * depth;
            let along = moved - normal * moved.dot(normal);
            let taken = (u.friction * depth / along.length().max(LENGTH_FLOOR_MM)).min(1.0);
            normal * depth - along * taken
        };
        *pos = (p + correction).extend(pos.w);
        *disp = (d + correction).extend(0.0);
    }
}

/// The push of two walls together.
struct Wedge {
    /// `λ₁n₁ + λ₂n₂`.
    push: Vec3,
    /// `λ₁ + λ₂`: what friction is a part of.
    load: f32,
    /// The direction of the crease, unit.
    line: Vec3,
}

/// The push that takes `p`, `depth` deep under a wall of normal `normal` and slope `steep`,
/// out of that wall and of the one it lands on, if the two make a crease: see [`collide`].
fn wedge<C: Collider + ?Sized>(
    collider: &C,
    thickness: f32,
    p: Vec3,
    normal: Vec3,
    depth: f32,
    steep: f32,
) -> Option<Wedge> {
    if steep < WEDGE_STEEP_MIN {
        return None;
    }
    let first = depth / steep;
    let (distance, other, other_steep) = collider.sample_steep(p + normal * first);
    let cos = normal.dot(other);
    let det = 1.0 - cos * cos;
    if distance >= thickness
        || other_steep < WEDGE_STEEP_MIN
        || cos >= WEDGE_COS
        || det < WEDGE_DET_MIN
    {
        return None;
    }
    let second = cos * first + (thickness - distance) / other_steep;
    let one = (first - cos * second) / det;
    let two = (second - cos * first) / det;
    let load = one + two;
    if one <= 0.0 || two <= 0.0 || load > WEDGE_PUSH_MAX * thickness {
        return None;
    }
    Some(Wedge {
        push: normal * one + other * two,
        load,
        line: normal.cross(other) * (1.0 / det.sqrt()),
    })
}

/// Pass 7, per vertex (`disp`, `vel`: 2 buffers): the velocity is the displacement of the
/// substep over its duration, less the damping.
pub fn velocity(state: &mut State, u: &Uniforms) {
    let scale = u.inv_dt * u.keep;
    for (vel, disp) in state.vel.iter_mut().zip(&state.disp) {
        *vel = (disp.truncate() * scale).extend(0.0);
    }
}

/// One speed for what is sewn together, per link (`pos`, `vel`, `links`: 3 buffers), one pass per
/// colour, at the end of a step and only of a garment that asks for it
/// ([`Garment::shared_speed`](crate::pack::Garment::shared_speed)). Nothing before the seams are
/// closed (`ramp` 1), nothing on a cord, whose ends stay two points.
///
/// The ends of a closed seam are one point of the garment, and it has one speed: that of the two
/// masses together, `v = (ma·va + mb·vb)/(ma + mb)` with `m = 1/w`. That is a perfectly plastic
/// impact: the momentum is kept and the energy of the motion of one against the other is lost, never
/// gained. The solver says nothing of it by itself: [`links`] holds the two **places** together,
/// and what then pushes one of them only, the contact of three layers in one seam, gives it a speed
/// the others do not have. Pushed and pulled back at every substep they went on for ever, 0.007 mm
/// and 12 mm/s one against the other, on a garment that did not move.
///
/// In a chain of three the two last joined end with the same speed, and the first within a part of
/// what they differed by.
pub fn weld_speeds(state: &mut State, cloth: &Cloth<'_>, u: &Uniforms) {
    if u.ramp < 1.0 {
        return;
    }
    // By colour, as `links`.
    for range in cloth.link_colors.windows(2) {
        for link in &cloth.links[range[0] as usize..range[1] as usize] {
            #[allow(clippy::float_cmp)] // a weld ends at exactly 0
            if link.rest1 != 0.0 {
                continue;
            }
            let (a, b) = (link.a as usize, link.b as usize);
            let (wa, wb) = (state.pos[a].w, state.pos[b].w);
            // `ma/(ma + mb) = wb/(wa + wb)`: a pinned end (`w` 0) has all the mass.
            let apart = state.vel[b].truncate() - state.vel[a].truncate();
            let share = apart / (wa + wb).max(DENOMINATOR_FLOOR);
            state.vel[a] = (state.vel[a].truncate() + share * wa).extend(0.0);
            state.vel[b] = (state.vel[b].truncate() - share * wb).extend(0.0);
        }
    }
}

/// The two halves of a garment as one, per vertex (`pos`, `vel`, `rest`: 3 buffers), once at the
/// end of a step and only of a garment whose vertices have twins
/// ([`Garment::mirrored`](crate::pack::Garment::mirrored)): the projection `(1 + M)/2` of
/// [`crate::mirror`] on the states that are their own mirror image.
///
/// A vertex and its twin go where the mean of one and of the image of the other is, and take the
/// mean of their speeds the same way; a vertex on the fold, its own twin, goes on the middle. The
/// lower of the two writes both, so no vertex is written twice. A pinned vertex (`w` 0) stays
/// where it is, and its twin with it.
pub fn mirror(state: &mut State, rest: &[RestVertex]) {
    for (i, vertex) in rest.iter().enumerate().take(state.pos.len()) {
        let Some(j) = (vertex.twin as usize).checked_sub(1) else {
            continue;
        };
        if j < i || j >= state.pos.len() {
            continue;
        }
        let (a, b) = (state.pos[i], state.pos[j]);
        #[allow(clippy::float_cmp)] // a pin is exactly 0
        if a.w == 0.0 || b.w == 0.0 {
            continue;
        }
        let place = 0.5 * (a.truncate() + b.truncate() * FLIP);
        let speed = 0.5 * (state.vel[i].truncate() + state.vel[j].truncate() * FLIP);
        state.pos[i] = place.extend(a.w);
        state.vel[i] = speed.extend(0.0);
        if j != i {
            state.pos[j] = (place * FLIP).extend(b.w);
            state.vel[j] = (speed * FLIP).extend(0.0);
        }
    }
}

/// What triangle `t` is stretched to: `(|F_weft|, |F_warp|, F_weft·F_warp)`, which on the
/// paper is `(1, 1, 0)`. For the tests and the probes (elongation along the warp, D61's 20%).
#[allow(clippy::many_single_char_names)]
pub fn stretch_of(state: &State, cloth: &Cloth<'_>, t: usize) -> [f32; 3] {
    let [i0, i1, i2] = corners(cloth.tris, t);
    let p0 = state.pos[i0].truncate();
    let e1 = state.pos[i1].truncate() - p0;
    let e2 = state.pos[i2].truncate() - p0;
    let [a, b, c, d] = cloth.tri_rest[t].inv;
    let fu = e1 * a + e2 * c;
    let fv = e1 * b + e2 * d;
    [fu.length(), fv.length(), fu.dot(fv)]
}

// ---------------------------------------------------------------------------------------
// Builders. What follows makes the buffers above from a triangle mesh on the paper. It is
// what the tests and the probes of this solver use; M4-T06 (`color.rs`, `pack.rs`) packs
// the real garment in the same format and may replace any of it.
// ---------------------------------------------------------------------------------------

/// The buffers of a [`Cloth`], owned.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClothBuffers {
    pub tris: Vec<u32>,
    pub tri_rest: Vec<TriRest>,
    pub tri_order: Vec<u32>,
    pub tri_colors: Vec<u32>,
    pub vert_tri_offsets: Vec<u32>,
    pub vert_tri_entries: Vec<u32>,
    pub hinges: Vec<Hinge>,
    pub vert_hinge_offsets: Vec<u32>,
    pub vert_hinge_entries: Vec<u32>,
    pub links: Vec<Link>,
    pub link_colors: Vec<u32>,
    /// Inverse nodal area per vertex, 1/mm²: the `w` of the positions.
    pub inv_area: Vec<f32>,
}

impl ClothBuffers {
    /// From the triangles `tris` over the paper points `uv` (mm; `u` weft, `v` warp) and
    /// the links `links`, in any order. No growth: the start metric is the paper.
    ///
    /// `None` if the greedy colouring needs more than 64 colours (a vertex in dozens of
    /// triangles or links).
    pub fn build(uv: &[DVec2], tris: &[u32], links: &[Link]) -> Option<Self> {
        let n = uv.len();
        let tri_rest = tri_rest_from_uv(uv, tris);
        let (tri_order, tri_colors) = greedy_colors(n, 3, tris)?;
        let (vert_tri_offsets, vert_tri_entries) = vertex_rows(n, 3, tris);
        let hinges = hinges_from_uv(uv, tris);
        let hinge_vertices: Vec<u32> = hinges.iter().flat_map(|h| h.v).collect();
        let (vert_hinge_offsets, vert_hinge_entries) = vertex_rows(n, 4, &hinge_vertices);
        let link_vertices: Vec<u32> = links.iter().flat_map(|l| [l.a, l.b]).collect();
        let (link_order, link_colors) = greedy_colors(n, 2, &link_vertices)?;
        let links = link_order.iter().map(|&i| links[i as usize]).collect();
        let inv_area = inverse_nodal_areas(n, tris, &tri_rest);
        Some(Self {
            tris: tris.to_vec(),
            tri_rest,
            tri_order,
            tri_colors,
            vert_tri_offsets,
            vert_tri_entries,
            hinges,
            vert_hinge_offsets,
            vert_hinge_entries,
            links,
            link_colors,
            inv_area,
        })
    }

    pub fn view(&self) -> Cloth<'_> {
        Cloth {
            tris: &self.tris,
            tri_rest: &self.tri_rest,
            tri_order: &self.tri_order,
            tri_colors: &self.tri_colors,
            vert_tris: Csr {
                offsets: &self.vert_tri_offsets,
                entries: &self.vert_tri_entries,
            },
            hinges: &self.hinges,
            vert_hinges: Csr {
                offsets: &self.vert_hinge_offsets,
                entries: &self.vert_hinge_entries,
            },
            links: &self.links,
            link_colors: &self.link_colors,
            bands: &[],
            band_vertices: &[],
        }
    }
}

/// The rest of every triangle from the paper, computed in `f64`. A triangle under
/// [`REST_AREA_MIN_MM2`] is inert (all zeros but the metric).
#[allow(clippy::cast_possible_truncation)] // f64 → f32 is the point
pub fn tri_rest_from_uv(uv: &[DVec2], tris: &[u32]) -> Vec<TriRest> {
    tris.as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let p0 = uv[t[0] as usize];
            let e1 = uv[t[1] as usize] - p0;
            let e2 = uv[t[2] as usize] - p0;
            // [e1 e2]⁻¹ = 1/det · [[e2.v, −e2.u], [−e1.v, e1.u]]; the area is |det| / 2.
            let det = e1.perp_dot(e2);
            let metric0 = [1.0, 0.0, 1.0];
            if det.abs() < 2.0 * REST_AREA_MIN_MM2 {
                return TriRest {
                    inv: [0.0; 4],
                    metric0,
                    inv_area: 0.0,
                };
            }
            let inv = [e2.y / det, -e2.x / det, -e1.y / det, e1.x / det];
            TriRest {
                inv: inv.map(|x| x as f32),
                metric0,
                inv_area: (2.0 / det.abs()) as f32,
            }
        })
        .collect()
}

/// Inverse nodal areas: a vertex has a third of the area of each of its triangles (lumped
/// mass). A vertex with no area is pinned (0).
#[allow(clippy::cast_possible_truncation)]
pub fn inverse_nodal_areas(vertex_count: usize, tris: &[u32], tri_rest: &[TriRest]) -> Vec<f32> {
    let mut area = vec![0.0_f64; vertex_count];
    for (t, rest) in tris.as_chunks::<3>().0.iter().zip(tri_rest) {
        if rest.inv_area > 0.0 {
            let third = 1.0 / (3.0 * f64::from(rest.inv_area));
            for &v in t {
                area[v as usize] += third;
            }
        }
    }
    area.iter()
        .map(|&a| if a > 0.0 { (1.0 / a) as f32 } else { 0.0 })
        .collect()
}

/// The hinges of a mesh on the paper: one per edge with a triangle on each side, in the
/// order of the edges (smaller vertex, larger vertex). An edge with more than two triangles
/// gives the hinge of its first two.
///
/// Weights (Bergou et al. 2006, eq. 4; Wardetzky et al. 2007): with the edge `x0 x1`, `x2`
/// opposite in one triangle and `x3` in the other, and `c_jk` the cotangent of the angle at
/// `x_j` in the triangle of `x_k`,
/// `K = (c_12 + c_13, c_02 + c_03, −c_02 − c_12, −c_03 − c_13)`, and `Σ K_i x_i` is the
/// integral of the mean curvature normal over the third of the two triangles that belongs
/// to the edge. The paper sums `½ · 3/(A0 + A1) · |Σ K_i x_i|²` over the hinges.
///
/// **The factor here is `1/(A0 + A1)`, a third of the paper's.** On a lattice the curvature
/// does not spread evenly over the three edges of a square: bent along a thread, only the
/// edges across the bend fold (by `h²/R` each, the other two kinds stay flat), and the sum
/// of squares is three times the square of the mean. With the paper's factor a strip bent
/// along the warp or the weft would be three times as stiff as its `k_bend`; with this one
/// its energy is the plate's, `½·k_bend·A/R²`, and a clamped strip sags as a beam (both
/// are tests). What no factor mends is the direction: along the diagonals of the squares
/// the same hinges are up to three times as stiff again. The square root of the factor goes
/// into the weights.
#[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
pub fn hinges_from_uv(uv: &[DVec2], tris: &[u32]) -> Vec<Hinge> {
    // (smaller vertex, larger vertex, opposite vertex) of every side of every triangle.
    let mut sides: Vec<[u32; 3]> = Vec::with_capacity(tris.len());
    for t in tris.as_chunks::<3>().0 {
        for c in 0..3 {
            let (i, j, k) = (t[c], t[(c + 1) % 3], t[(c + 2) % 3]);
            sides.push([i.min(j), i.max(j), k]);
        }
    }
    sides.sort_unstable();
    let cot = |at: DVec2, p: DVec2, q: DVec2| {
        let (a, b) = (p - at, q - at);
        a.dot(b) / a.perp_dot(b).abs()
    };
    let mut hinges = Vec::new();
    let mut s = 0;
    while s + 1 < sides.len() {
        let ([i, j, k], [i2, j2, l]) = (sides[s], sides[s + 1]);
        if (i, j) != (i2, j2) {
            s += 1;
            continue;
        }
        // Skip every further triangle on this edge.
        s += 2;
        while s < sides.len() && (sides[s][0], sides[s][1]) == (i, j) {
            s += 1;
        }
        let [x0, x1, x2, x3] = [i, j, k, l].map(|v| uv[v as usize]);
        let edge = x1 - x0;
        let (area0, area1) = (
            0.5 * edge.perp_dot(x2 - x0).abs(),
            0.5 * edge.perp_dot(x3 - x0).abs(),
        );
        if area0 < REST_AREA_MIN_MM2 || area1 < REST_AREA_MIN_MM2 {
            continue;
        }
        let area = area0 + area1;
        let (c02, c03) = (cot(x0, x1, x2), cot(x0, x1, x3));
        let (c12, c13) = (cot(x1, x0, x2), cot(x1, x0, x3));
        let scale = (1.0 / area).sqrt();
        let k1 = ((c02 + c03) * scale) as f32;
        let k2 = (-(c02 + c12) * scale) as f32;
        let k3 = (-(c03 + c13) * scale) as f32;
        hinges.push(Hinge {
            v: [i, j, k, l],
            k: [-(k1 + k2 + k3), k1, k2, k3],
        });
    }
    hinges
}

/// The vertex table of constraints of `stride` vertices each, listed flat in `vertices`:
/// offsets and entries, entry `stride·constraint + corner`, increasing inside a row.
#[allow(clippy::cast_possible_truncation)] // corners are counted in u32 everywhere
pub fn vertex_rows(vertex_count: usize, stride: usize, vertices: &[u32]) -> (Vec<u32>, Vec<u32>) {
    debug_assert!(vertices.len().is_multiple_of(stride));
    let mut offsets = vec![0_u32; vertex_count + 1];
    for &v in vertices {
        offsets[v as usize + 1] += 1;
    }
    for i in 0..vertex_count {
        offsets[i + 1] += offsets[i];
    }
    let mut next = offsets.clone();
    let mut entries = vec![0_u32; vertices.len()];
    for (corner, &v) in vertices.iter().enumerate() {
        entries[next[v as usize] as usize] = corner as u32;
        next[v as usize] += 1;
    }
    (offsets, entries)
}

/// Greedy colouring of constraints of `stride` vertices each, listed flat in `vertices`:
/// each takes, in order, the first colour none of its vertices has yet. Returns the
/// constraints grouped by colour (in order inside a colour) and the offsets of the colours.
///
/// `None` past 64 colours. A stand-in for M4-T06.
#[allow(clippy::cast_possible_truncation)]
pub fn greedy_colors(
    vertex_count: usize,
    stride: usize,
    vertices: &[u32],
) -> Option<(Vec<u32>, Vec<u32>)> {
    debug_assert!(vertices.len().is_multiple_of(stride));
    let mut used = vec![0_u64; vertex_count];
    let mut colour_of = Vec::with_capacity(vertices.len() / stride);
    let mut counts: Vec<u32> = Vec::new();
    for constraint in vertices.chunks_exact(stride) {
        let taken = constraint.iter().fold(0_u64, |m, &v| m | used[v as usize]);
        let colour = (!taken).trailing_zeros();
        if colour >= u64::BITS {
            return None;
        }
        for &v in constraint {
            used[v as usize] |= 1 << colour;
        }
        if colour as usize >= counts.len() {
            counts.resize(colour as usize + 1, 0);
        }
        counts[colour as usize] += 1;
        colour_of.push(colour);
    }
    let mut offsets = Vec::with_capacity(counts.len() + 1);
    offsets.push(0_u32);
    for &c in &counts {
        offsets.push(offsets[offsets.len() - 1] + c);
    }
    let mut next = offsets.clone();
    let mut order = vec![0_u32; colour_of.len()];
    for (constraint, &colour) in colour_of.iter().enumerate() {
        order[next[colour as usize] as usize] = constraint as u32;
        next[colour as usize] += 1;
    }
    Some((order, offsets))
}
