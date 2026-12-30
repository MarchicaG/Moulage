//! A tip of the skin too sharp for the mesh of the cloth, made blunt for the collision (D203).
//!
//! The solver keeps the *vertices* of the cloth [`CLOTH_THICKNESS_MM`] off the skin
//! ([`crate::cpu::collide`]); nothing keeps the triangles between them. On a skin that bends
//! gently that is enough: a triangle whose corners are at `t` off a ball of radius `r` comes
//! nearest to its centre at `√((r + t)² − a²)`, with `a` the radius of the circle through its
//! corners, so it stays out of the ball while
//!
//! ```text
//! a² ≤ (r + t)² − r² = 2·r·t + t²
//! ```
//!
//! With `t` = 2 mm and the triangles of the mesh ([`crate::mesh::STEP_MM`] = 15 mm of side,
//! `a = side / √3` = 8.7 mm) that asks for `r` ≥ 17.8 mm. The point of a breast is a cylinder
//! of 5 mm, and there the triangles went 2 to 4 mm under the skin in every fabric. The grid
//! of the field ([`crate::sdf::STEP_MM`] = 6 mm) also cuts a millimetre off such a tip.
//!
//! So the cloth collides with the union of the skin and a ball ([`tip_ball`],
//! [`SdfGrid::add_ball`](crate::sdf::SdfGrid::add_ball)) that holds the tip and is as round as
//! the mesh can follow. The cloth then goes from the breast to the tip in a gentle slope, as
//! a fabric does, and the solver has no pass, no buffer and no sample more: the ball is in
//! the field, once for every new body.
//!
//! [`CLOTH_THICKNESS_MM`]: crate::cpu::CLOTH_THICKNESS_MM

use glam::Vec3A;

/// Radius of the ball, mm. Triangles up to 17.7 mm of side stay out of it (see the
/// [module docs](self)): the 15 mm of the mesh and what its uneven sides add.
pub const TIP_RADIUS_MM: f32 = 25.0;

/// How far from the tip the skin is asked which way it faces, mm: well past the tip itself.
pub const TIP_AROUND_MM: f32 = 25.0;

/// The skin within this of the tip is in the ball, mm: the tip itself, not the breast.
pub const TIP_HELD_MM: f32 = 10.0;

/// How far the ball stands out over the farthest point of the tip, mm. The blend of the field
/// between its nodes puts the surface of a ball of radius `r` up to `STEP² / 8 · 2 / r` =
/// 0.36 mm too deep; the rest is for the triangles longer than 17.7 mm.
pub const TIP_CLEAR_MM: f32 = 1.0;

/// See [`tip_ball`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    /// mm.
    pub centre: Vec3A,
    /// mm.
    pub radius: f32,
}

/// The ball of [`TIP_RADIUS_MM`] that holds the tip of the skin at `tip`: every vertex within
/// [`TIP_HELD_MM`] of it, one of them [`TIP_CLEAR_MM`] deep along the axis and the others at
/// least as much.
///
/// Its axis goes through `tip` along the mean normal of the skin within [`TIP_AROUND_MM`],
/// weighted by area. That sum of vector areas depends only on the border of the patch (it is
/// the same for every surface with that border), so it is the way the breast faces, whatever
/// the shape of the tip on it.
///
/// `None` where there is no skin near `tip` or it faces no way. A triangle or a vertex that is
/// not finite is left out. Allocates nothing.
pub fn tip_ball(positions: &[Vec3A], triangles: &[[u32; 3]], tip: Vec3A) -> Option<Ball> {
    let near = |p: Vec3A, reach: f32| p.distance_squared(tip) < reach * reach;
    let mut area = Vec3A::ZERO;
    for corners in triangles {
        let [a, b, c] = corners.map(|v| positions.get(v as usize).copied().unwrap_or(Vec3A::NAN));
        if near((a + b + c) / 3.0, TIP_AROUND_MM) {
            area += (b - a).cross(c - a);
        }
    }
    let axis = area.try_normalize()?;
    // A point `up` along the axis and `off` it is in the ball when the centre is at least
    // `up − √(r² − off²)` along the axis.
    let centre = positions
        .iter()
        .filter(|&&p| near(p, TIP_HELD_MM))
        .map(|&p| {
            let up = (p - tip).dot(axis);
            let off_squared = (p - tip - axis * up).length_squared();
            up - (TIP_RADIUS_MM * TIP_RADIUS_MM - off_squared).sqrt()
        })
        .reduce(f32::max)?;
    Some(Ball {
        centre: tip + axis * (centre + TIP_CLEAR_MM),
        radius: TIP_RADIUS_MM,
    })
}
