//! Least-squares conformal map of a piece (D35, step 1).
//!
//! # The method
//!
//! Lévy, Petitjean, Ray, Maillot, *Least Squares Conformal Maps for
//! Automatic Texture Atlas Generation*, SIGGRAPH 2002. A map from the
//! surface to the plane is conformal when it turns every small figure into
//! a similar one. On a triangle the map is linear; lay the triangle in its
//! own plane with corners `z_j = x_j + i y_j` (counter-clockwise seen from
//! outside) and write its image as `U_j = u_j + i v_j`. The map is a
//! similarity that keeps the orientation exactly when (Cauchy-Riemann)
//!
//! ```text
//! W_0 U_0 + W_1 U_1 + W_2 U_2 = 0,    W_j = z_{j+2} − z_{j+1}
//! ```
//!
//! with `W_j` the edge opposite corner `j`. A curved piece has no map that
//! satisfies this on every triangle, so the sum of
//! `|Σ W_j U_j|² / d_T`, with `d_T` twice the area of the triangle, is made
//! as small as possible: that is the conformal energy `∫ |∂U/∂z̄|²`, each
//! triangle weighing as its area (D35: "weighted by area"). It is a
//! quadratic form `Uᴴ M U` with, per triangle, `M_jk = conj(W_j) W_k / d_T`.
//!
//! In real numbers, with `conj(W_j) W_k = g + i q`, the block of `M` between
//! `(u_j, v_j)` and `(u_k, v_k)` is `[[g, −q], [q, g]] / d_T`, where
//! `g = W_j · W_k` and `q = W_j × W_k = ±d_T`. `g / d_T` is minus the
//! cotangent of the angle between the two edges, so `M` is the cotangent
//! Laplacian on `u` and on `v`, coupled by `±1` entries that cancel across
//! every inner edge and stay along the rim (the area of the image: the
//! conformal energy is the Dirichlet energy minus the area, Pinkall and
//! Polthier 1993; Desbrun, Meyer, Alliez 2002).
//!
//! `M` has the similarities of the plane in its kernel (four numbers:
//! translation, rotation, scale). Fixing two vertices removes them and
//! leaves a positive definite system, solved with a sparse Cholesky
//! factorisation.
//!
//! # Slivers
//!
//! A tenth of the triangles of a real piece are slivers (M2-T13): angles
//! down to thousandths of a degree, edges under a micron, and nothing rules
//! out a triangle with no area at all. Three things keep them harmless:
//!
//! - everything is in `f64`, from positions in `f64`, and the numbers of a
//!   triangle are all products of its three edges laid in its own plane
//!   (`opposite_edges`), so that they describe one triangle exactly;
//! - `d_T` is not allowed below [`MIN_SHAPE`] times the square of the
//!   longest edge. The entries of a triangle are then at most
//!   `1 / MIN_SHAPE` whatever its shape, and its block is still
//!   `conj(W_j) W_k` over a positive number: positive semidefinite, so the
//!   sum stays so. A triangle with no area still says what it must: its
//!   three images are in line, in the proportions of its corners;
//! - a triangle whose corners are all in one place says nothing about
//!   shape. It gets three unit springs instead, which keep its images
//!   together and the matrix definite.
//!
//! # Pins, scale, orientation
//!
//! The two fixed vertices are the two vertices of the rim farthest from
//! each other in space (D35), the first such pair in the order of the rim:
//! a choice that depends on the piece and not on where it is or how it is
//! numbered around. The first goes to the origin, the second on the
//! positive x axis. Then the map is scaled about the origin so that its
//! area is the area of the piece (D35).
//!
//! The energy is that of the maps that keep the orientation: the mirror
//! image of the minimum costs twice its area more. So the faces, which are
//! counter-clockwise seen from outside the body, come out counter-clockwise
//! on the table: the right side of the fabric faces up. The sign of the
//! area is checked all the same, and a map that fails is
//! [`FlattenError::Mirrored`].
//!
//! The result depends only on the lengths and angles of the piece, so it is
//! the same, to rounding, wherever the piece is in space. Turning it so that
//! the grain is vertical is for who knows where up is (D35, T15).

use glam::{DVec2, DVec3};

use super::{FlattenError, FlattenWorkspace};
use crate::piece::PieceMesh;

/// Smallest value of `d_T / l²` used for a triangle, `d_T` twice its area
/// and `l` its longest edge: about the sine of its smallest angle. Thinner
/// triangles are treated as this thin, which bounds the entries of the
/// matrix by `1 / MIN_SHAPE` (a "bounded cotangent", D35).
///
/// Why a millionth. The slivers of the reference garments are all above
/// 10⁻⁴ (M2-T14), so real slivers keep their true weight; that matters,
/// because only the true weights put a vertex inside a flat triangle
/// exactly where the triangle goes (linear precision of the cotangents),
/// and a sliver survives a map that is not a similarity only if its apex is
/// placed that exactly. And it cannot be much smaller: a matrix with
/// entries of size `w` acting on coordinates of size `L` loses `ε w L` to
/// rounding, which with `w` = 10⁶ and a piece of half a metre is already a
/// ten-thousandth of a millimetre in the worst case; with no bound at all
/// (`w` = 10¹⁰) it was 0.05 mm, measured.
pub const MIN_SHAPE: f64 = 1e-6;

/// What a call of [`lscm`] did.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LscmStats {
    /// The two fixed vertices: at the origin and on the positive x axis.
    pub pins: [u32; 2],
    /// The structure of the matrix and of its factor was that of the call
    /// before: nothing was analysed, and `faer` did not allocate.
    pub reused_structure: bool,
    /// Triangles thinner than [`MIN_SHAPE`].
    pub thin: u32,
    /// Triangles with all their corners in one place.
    pub collapsed: u32,
    /// Area of the piece, mm².
    pub area_mm2: f64,
    /// Factor that brought the area of the map to the area of the piece.
    pub scale: f64,
}

/// The least-squares conformal map of `mesh` with its vertices at `pos`
/// ([`PieceMesh::positions`]): one point of the plane per vertex in `uv`
/// (cleared first), mm. See the [module docs](self).
///
/// The first pinned vertex is at the origin and the second on the positive
/// x axis; the area is that of the piece; the faces are counter-clockwise.
/// The same input gives the same bytes. Once `ws` and `uv` have grown to
/// the size of the piece, a call for the same triangles allocates nothing.
///
/// # Errors
/// See [`FlattenError`]. `uv` is empty after an error. Never panics.
pub fn lscm(
    mesh: &PieceMesh,
    pos: &[DVec3],
    ws: &mut FlattenWorkspace,
    uv: &mut Vec<DVec2>,
) -> Result<(), FlattenError> {
    let _span = tracing::trace_span!("flatten").entered();
    uv.clear();
    ws.stats = LscmStats::default();
    let result = solve(mesh, pos, ws, uv);
    if result.is_err() {
        uv.clear();
    }
    result
}

fn solve(
    mesh: &PieceMesh,
    pos: &[DVec3],
    ws: &mut FlattenWorkspace,
    uv: &mut Vec<DVec2>,
) -> Result<(), FlattenError> {
    let topo = &mesh.topo;
    let n = topo.vertex_count() as usize;
    if topo.face_count() == 0 || mesh.rim.len() < 3 {
        return Err(FlattenError::Empty);
    }
    if pos.len() != n || mesh.rim.iter().any(|&v| v as usize >= n) {
        return Err(FlattenError::Mismatch);
    }
    if !pos.iter().all(|p| p.is_finite()) {
        return Err(FlattenError::NonFinite);
    }
    let (pins, apart) = {
        let _span = tracing::trace_span!("lscm_pins").entered();
        farthest_pair(&mesh.rim, pos).ok_or(FlattenError::Degenerate)?
    };
    ws.stats.pins = pins;
    let pinned = [DVec2::ZERO, DVec2::new(apart, 0.0)];

    ws.stats.reused_structure = {
        let _span = tracing::trace_span!("lscm_analyse").entered();
        ws.prepare_conformal(topo)?
    };
    let area = {
        let _span = tracing::trace_span!("lscm_assemble").entered();
        assemble(topo.triangles(), pos, pins, pinned, ws)
    };
    ws.stats.area_mm2 = area;
    if !area.is_finite() || area <= 0.0 {
        return Err(FlattenError::Degenerate);
    }
    {
        let _span = tracing::trace_span!("lscm_factorize").entered();
        ws.conformal.factorize()?;
    }
    {
        let _span = tracing::trace_span!("lscm_solve").entered();
        ws.conformal.solve(&mut ws.rhs, 1)?;
    }
    uv.extend(
        ws.rhs
            .as_chunks::<2>()
            .0
            .iter()
            .map(|x| DVec2::from_array(*x)),
    );

    // To the area of the piece, about the first pin. The sign of the area
    // is the side of the fabric that faces up.
    let before = signed_area(topo.triangles(), uv);
    if !before.is_finite() {
        return Err(FlattenError::NotFinite);
    }
    if before <= 0.0 {
        return Err(FlattenError::Mirrored);
    }
    let scale = (area / before).sqrt();
    ws.stats.scale = scale;
    for p in uv.iter_mut() {
        *p *= scale;
    }
    // Measured again on what is returned: numbers so large or so small that
    // their products are lost are not a map.
    let after = signed_area(topo.triangles(), uv);
    if !(uv.iter().all(|p| p.is_finite()) && after.is_finite()) {
        return Err(FlattenError::NotFinite);
    }
    if after <= 0.0 {
        return Err(FlattenError::Mirrored);
    }
    Ok(())
}

/// Area of the triangles `tris` at `uv`, positive where they are
/// counter-clockwise.
pub(super) fn signed_area(tris: &[[u32; 3]], uv: &[DVec2]) -> f64 {
    let twice: f64 = tris
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|v| uv[v as usize]);
            (b - a).perp_dot(c - a)
        })
        .sum();
    0.5 * twice
}

/// The two vertices of `rim` farthest from each other, the first such pair
/// in the order of the rim, and their distance. `None` if the rim is all in
/// one place.
///
/// Every pair is tried: a rim has a few hundred vertices (the square of
/// that is tens of microseconds), and any shortcut would make the choice
/// depend on where the rim starts.
fn farthest_pair(rim: &[u32], pos: &[DVec3]) -> Option<([u32; 2], f64)> {
    let mut best = 0.0;
    let mut pair = None;
    for (i, &a) in rim.iter().enumerate() {
        let pa = pos[a as usize];
        for &b in &rim[i + 1..] {
            let d = pa.distance_squared(pos[b as usize]);
            if d > best {
                best = d;
                pair = Some([a, b]);
            }
        }
    }
    let apart = best.sqrt();
    pair.filter(|_| apart > 0.0 && apart.is_finite())
        .map(|pair| (pair, apart))
}

/// Writes the values of the conformal matrix and the right-hand side for
/// the triangles `tris` at `pos`, with the vertices `pins` held at
/// `pinned`. Returns the area of the piece.
///
/// A pinned vertex keeps its two unknowns, so that the pattern does not
/// depend on which vertices are pinned: its rows and columns are those of
/// the identity, and what it contributes to the equations of its neighbours
/// goes to the right-hand side.
// The letters are those of the module docs.
#[allow(clippy::many_single_char_names)]
fn assemble(
    tris: &[[u32; 3]],
    pos: &[DVec3],
    pins: [u32; 2],
    pinned: [DVec2; 2],
    ws: &mut FlattenWorkspace,
) -> f64 {
    let n = pos.len();
    ws.rhs.clear();
    ws.rhs.resize(2 * n, 0.0);
    let (system, slots, rhs, stats) = (
        &mut ws.conformal,
        &ws.conformal_slots,
        &mut ws.rhs,
        &mut ws.stats,
    );
    // Where the two diagonal entries of a vertex are, and how far the
    // second column of a vertex is from the first.
    let diag = |system: &super::SpdSystem, v: u32| {
        let first = system.column_start(2 * v as usize).unwrap_or(0);
        let second = system.column_start(2 * v as usize + 1).unwrap_or(0);
        (first, second)
    };
    let pin_of = |v: u32| pins.iter().position(|&p| p == v).map(|i| pinned[i]);
    let mut twice_area = 0.0;
    system.values_mut().fill(0.0);
    for (tri, slots) in tris.iter().zip(slots) {
        let (w, d) = opposite_edges(tri.map(|v| pos[v as usize]));
        twice_area += d;
        let longest = w.iter().map(|w| w.length_squared()).fold(0.0, f64::max);
        let floor = MIN_SHAPE * longest;
        let denom = d.max(floor);
        if d < floor {
            stats.thin += 1;
        }
        // g[j][k] = W_j · W_k / d and, for k = j + 1, s[j] = W_j × W_k / d
        // (1 unless the triangle is thin).
        let (g, s) = if denom > 0.0 {
            let inv = 1.0 / denom;
            (
                [0, 1, 2].map(|j| [0, 1, 2].map(|k: usize| w[j].dot(w[k]) * inv)),
                [0, 1, 2].map(|j: usize| w[j].perp_dot(w[(j + 1) % 3]) * inv),
            )
        } else {
            // All in one place: three unit springs.
            stats.collapsed += 1;
            (
                [[2.0, -1.0, -1.0], [-1.0, 2.0, -1.0], [-1.0, -1.0, 2.0]],
                [0.0; 3],
            )
        };
        for corner in 0..3 {
            let v = tri[corner];
            if pin_of(v).is_none() {
                let (first, second) = diag(system, v);
                let values = system.values_mut();
                values[first] += g[corner][corner];
                values[second] += g[corner][corner];
            }
            // The edge opposite `corner`, from j to k = j + 1: the block
            // of row j and column k is [[g, −s], [s, g]] (W_j × W_k = +d for
            // consecutive edges of a counter-clockwise triangle), that of
            // row k and column j its transpose.
            let (j, k) = ((corner + 1) % 3, (corner + 2) % 3);
            let (vj, vk) = (tri[j], tri[k]);
            let (g, s) = (g[j][k], s[j]);
            match (pin_of(vj), pin_of(vk)) {
                (Some(_), Some(_)) => {}
                (None, Some(at)) => {
                    rhs[2 * vj as usize] -= g * at.x - s * at.y;
                    rhs[2 * vj as usize + 1] -= s * at.x + g * at.y;
                }
                (Some(at), None) => {
                    rhs[2 * vk as usize] -= g * at.x + s * at.y;
                    rhs[2 * vk as usize + 1] -= -s * at.x + g * at.y;
                }
                (None, None) => {
                    // Stored: row of the larger vertex, column of the
                    // smaller, the two columns one after the other.
                    let lo = vj.min(vk);
                    let (first, second) = diag(system, lo);
                    let at = slots[corner] as usize;
                    let over = at + (second - first);
                    let s = if vj > vk { s } else { -s };
                    let values = system.values_mut();
                    values[at] += g;
                    values[at + 1] += s;
                    values[over] -= s;
                    values[over + 1] += g;
                }
            }
        }
    }
    for (pin, at) in pins.iter().zip(pinned) {
        let (first, second) = diag(system, *pin);
        let values = system.values_mut();
        values[first] = 1.0;
        values[second] = 1.0;
        rhs[2 * *pin as usize] = at.x;
        rhs[2 * *pin as usize + 1] = at.y;
    }
    0.5 * twice_area
}

/// The triangle `p` laid in its own plane, counter-clockwise: the edge
/// opposite each corner as a vector of that plane (`W_j` of the
/// [module docs](self)), and twice its area.
///
/// The longest edge goes along x. The numbers of the matrix are then
/// products of these three vectors and of nothing else, so the triangle
/// they describe is one triangle, exactly: its three constraints agree, and
/// a map that is a similarity on it costs nothing, to the last bit of the
/// products. Taking the dot products from the edges in space and the area
/// from their cross product describes two triangles that differ, for a
/// sliver a micron tall, by a part in 10⁹ of the height: enough to move
/// its apex by more than that height.
// The letters are those of the module docs.
#[allow(clippy::many_single_char_names)]
pub(super) fn opposite_edges(p: [DVec3; 3]) -> ([DVec2; 3], f64) {
    let e = [p[2] - p[1], p[0] - p[2], p[1] - p[0]];
    let len2 = e.map(DVec3::length_squared);
    // `first`: the corner the longest edge leaves from (the edge opposite
    // corner j goes from j + 1 to j + 2).
    let longest = if len2[0] >= len2[1] && len2[0] >= len2[2] {
        0
    } else if len2[1] >= len2[2] {
        1
    } else {
        2
    };
    let (a, b, c) = ((longest + 1) % 3, (longest + 2) % 3, longest);
    let base = len2[longest].sqrt();
    if base.is_nan() || base <= 0.0 {
        return ([DVec2::ZERO; 3], 0.0);
    }
    // Corner a at the origin, b at (base, 0), c at (x, y) with y ≥ 0.
    let ab = p[b] - p[a];
    let ac = p[c] - p[a];
    let x = ab.dot(ac) / base;
    let y = ab.cross(ac).length() / base;
    let mut w = [DVec2::ZERO; 3];
    w[a] = DVec2::new(x - base, y);
    w[b] = DVec2::new(-x, -y);
    w[c] = DVec2::new(base, 0.0);
    (w, base * y)
}
