//! What is under the pointer: hit test of the line tool (D26).
//!
//! Priority: a node, then a curve, then the body, then the background. The radius of a finger
//! around a node is wide: on a phone two nodes on the waist and the hips, some 40 px apart, cover
//! all there is between them. So past [`Radii::node_core_px`](super::consts::Radii) a node
//! gives way to a nearer curve, and a tap there to a nearer reference line to trace. Only what the user
//! can see counts: a node or a curve behind the body is not hit. Distances are measured on
//! screen in CSS px, against the radii of the device ([`consts`](super::consts)).
//!
//! With the mirror on (D48) the user sees the lines twice: where they are, on the left half
//! of the body, and reflected on the right. A [`Picker`] can look at either: one
//! [`Picker::reflected`] projects every point of the document where its reflection is drawn,
//! and casts the reflected ray, so that a node seen on the right is hit there and a point of
//! the free body on the right is its mirror image on the left. [`hit_with`] and
//! [`snap_with`](super::snap::snap_with) take one picker or both, and keep the nearest target
//! on screen; the body only from the first.
//!
//! Nothing here allocates: the polylines are walked in place, projecting each point once.

use glam::{Mat4, Vec2, Vec3, Vec3A};
use mou_math::Ray;
use mou_mesh::{RayHit, SurfacePoint};

use super::consts::{NEARER_SHARE, OCCLUSION_SLACK_MM, TRACED_PX, radii};
use crate::camera::{Camera, viewport_aspect};
use crate::command::PointerDevice;
use crate::lines::{CurveId, Lines, NodeId};
use crate::scene::{BodyScene, Scene};

/// What a pointer is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// Nothing: the background around the body.
    Background,
    /// The body away from every node and curve: the first point of the body along the
    /// pointer's ray.
    Body(SurfacePoint),
    /// A curve: the point at `s` (0 to 1) of segment `segment` of its polyline (the segment
    /// from point `segment` to the next one, the first for the closing segment).
    Curve {
        id: CurveId,
        segment: u32,
        s: f32,
    },
    Node(NodeId),
}

/// What is under the CSS pixel `px` of a canvas of `viewport` CSS px, seen through `camera`,
/// with the radii of `device`. See the [module docs](self).
pub fn hit_test(
    scene: &Scene,
    lines: &Lines,
    camera: &Camera,
    px: Vec2,
    viewport: Vec2,
    device: PointerDevice,
) -> Hit {
    let picker = Picker::new(&scene.body, camera, px, viewport);
    hit_with(&[picker], scene, lines, device, |_| {}).0
}

/// [`hit_test`] with the pickers already made: the nearest node or curve seen by any of them,
/// otherwise the body under the first. Also says whether the target was seen through a
/// reflected picker.
///
/// `beside` is called when the hit is a node a finger is only beside, with how near a reference
/// line must be to be what is under the finger, CSS px: a tap is then not for the node, a drag
/// still moves it.
pub(crate) fn hit_with(
    pickers: &[Picker<'_>],
    scene: &Scene,
    lines: &Lines,
    device: PointerDevice,
    beside: impl FnOnce(f32),
) -> (Hit, bool) {
    let radii = radii(device);
    let mut node: Option<(NodePick, bool)> = None;
    for picker in pickers {
        let radius = node.map_or(radii.node_px, |(b, _)| b.dist_px);
        if let Some(pick) = picker.nearest_node(lines, radius, None)
            && node.is_none_or(|(b, _)| pick.dist_px < b.dist_px)
        {
            node = Some((pick, picker.mirrored));
        }
    }
    if let Some((node, mirrored)) = node
        && node.dist_px <= radii.node_core_px
    {
        return (Hit::Node(node.id), mirrored);
    }
    let mut best: Option<(CurveId, PolylinePick, bool)> = None;
    for picker in pickers {
        for curve in scene.curves.curves() {
            let line = curve.polyline();
            let radius = best.map_or(radii.curve_px, |(_, b, _)| b.dist_px);
            let on = (line.points, curve.garment());
            if let Some(pick) = picker.nearest_on_polyline(on, line.closed, radius)
                && best.is_none_or(|(_, b, _)| pick.dist_px < b.dist_px)
            {
                best = Some((curve.id(), pick, picker.mirrored));
            }
        }
    }
    if let Some((node, mirrored)) = node {
        let curve = best.is_some_and(|(id, pick, _)| {
            let through = lines.curve(id).is_some_and(|c| c.nodes.contains(&node.id));
            let share = if through { NEARER_SHARE } else { 1.0 };
            pick.dist_px < share * node.dist_px
        });
        if !curve {
            let traced = best.map_or(f32::INFINITY, |(_, pick, _)| pick.dist_px - TRACED_PX);
            beside(traced.min(NEARER_SHARE * node.dist_px));
            return (Hit::Node(node.id), mirrored);
        }
    }
    if let Some((id, pick, mirrored)) = best {
        let hit = Hit::Curve {
            id,
            segment: pick.segment,
            s: pick.s,
        };
        return (hit, mirrored);
    }
    let Some(picker) = pickers.first() else {
        return (Hit::Background, false);
    };
    match picker.body_hit() {
        Some(hit) => (Hit::Body(hit.point), picker.mirrored),
        None => (Hit::Background, false),
    }
}

/// A node found near the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct NodePick {
    pub id: NodeId,
    pub at: SurfacePoint,
    /// Position on the current body, mm.
    pub position: Vec3A,
    pub dist_px: f32,
}

/// The visible point of a polyline nearest to the pointer on screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PolylinePick {
    pub segment: u32,
    /// Parameter along the segment in space (0 to 1).
    pub s: f32,
    pub dist_px: f32,
}

/// The camera and the pointer of one hit test or snap: the projection, the pixel's ray and
/// the visibility test, computed once.
pub(crate) struct Picker<'a> {
    pub body: &'a BodyScene,
    view_proj: Mat4,
    eye: Vec3,
    viewport: Vec2,
    /// The pointer, CSS px.
    pub px: Vec2,
    /// The ray from the eye through the pointer.
    pub ray: Ray,
    /// Looks at the reflection of the document ([`Picker::reflected`]).
    pub mirrored: bool,
}

impl<'a> Picker<'a> {
    pub(crate) fn new(body: &'a BodyScene, camera: &Camera, px: Vec2, viewport: Vec2) -> Self {
        let view_proj = camera.proj(viewport_aspect(viewport)) * camera.view();
        let eye = camera.eye();
        Self {
            body,
            view_proj,
            eye,
            viewport,
            px,
            ray: mou_math::pixel_ray(view_proj.inverse(), eye, px, viewport),
            mirrored: false,
        }
    }

    /// The same pointer looking at the reflection of the document through `x = 0` (D48):
    /// a point `p` projects where the renderer draws its mirror image, the visibility of `p`
    /// is that of its image (the body is symmetric), and the body under the pointer is the
    /// mirror image of the point under it, found by casting the reflected ray.
    pub(crate) fn reflected(&self) -> Self {
        let flip = Vec3A::new(-1.0, 1.0, 1.0);
        Self {
            body: self.body,
            view_proj: self.view_proj * Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0)),
            eye: Vec3::new(-self.eye.x, self.eye.y, self.eye.z),
            viewport: self.viewport,
            px: self.px,
            ray: Ray {
                origin: self.ray.origin * flip,
                dir: self.ray.dir * flip,
            },
            mirrored: !self.mirrored,
        }
    }

    /// `p` on screen, CSS px; `None` behind the camera or not finite.
    pub(crate) fn project(&self, p: Vec3A) -> Option<Vec2> {
        mou_math::project_to_px(self.view_proj, Vec3::from(p), self.viewport)
            .map(|(px, _)| px)
            .filter(|px| px.is_finite())
    }

    /// `true` if no part of the body hides `p`, a point on the surface of `garment`
    /// ([`BodyScene::surface_of`]; 0 for the working surface), from the eye. That surface is the
    /// one asked: another may lie some mm over it.
    pub(crate) fn visible(&self, p: Vec3A, garment: u32) -> bool {
        let to = p - Vec3A::from(self.eye);
        let distance = to.length();
        if !distance.is_finite() || distance <= OCCLUSION_SLACK_MM {
            return distance.is_finite();
        }
        let ray = Ray::new(Vec3A::from(self.eye), to);
        self.body
            .raycast_on(garment, &ray, distance - OCCLUSION_SLACK_MM)
            .is_none()
    }

    /// The first point of the body along the pointer's ray.
    pub(crate) fn body_hit(&self) -> Option<RayHit> {
        self.body.raycast(&self.ray, f32::INFINITY)
    }

    /// The visible node nearest to the pointer within `radius_px`, other than `exclude`.
    pub(crate) fn nearest_node(
        &self,
        lines: &Lines,
        radius_px: f32,
        exclude: Option<NodeId>,
    ) -> Option<NodePick> {
        let mut best: Option<NodePick> = None;
        for (&id, &at) in lines.node_ids().iter().zip(lines.node_anchors()) {
            if Some(id) == exclude {
                continue;
            }
            let Some(point) = self.body.surface_point(at) else {
                continue;
            };
            // Where it is drawn: on the surface of its garment.
            let garment = self.body.garment_of_node(id, at);
            let position = point.position(self.body.topology(), self.body.positions_of(garment));
            let Some(q) = self.project(position) else {
                continue;
            };
            let dist_px = q.distance(self.px);
            let better = dist_px <= radius_px && best.is_none_or(|b| dist_px < b.dist_px);
            if better && self.visible(position, garment) {
                best = Some(NodePick {
                    id,
                    at: point,
                    position,
                    dist_px,
                });
            }
        }
        best
    }

    /// The visible point of the polyline `points` (closed: the last point joins the first)
    /// nearest to the pointer on screen, within `radius_px`. They are on the surface of
    /// `garment`.
    pub(crate) fn nearest_on_polyline(
        &self,
        (points, garment): (&[Vec3A], u32),
        closed: bool,
        radius_px: f32,
    ) -> Option<PolylinePick> {
        let count = points.len();
        if count < 2 {
            return None;
        }
        let segments = if closed && count > 2 {
            count
        } else {
            count - 1
        };
        let first = self.project(points[0]);
        let mut from_px = first;
        let mut best: Option<PolylinePick> = None;
        for i in 0..segments {
            let next = if i + 1 == count { 0 } else { i + 1 };
            let to_px = if next == 0 {
                first
            } else {
                self.project(points[next])
            };
            if let (Some(from), Some(to)) = (from_px, to_px) {
                let (dist_px, along) = segment_distance(self.px, from, to);
                let better = dist_px <= radius_px && best.is_none_or(|b| dist_px < b.dist_px);
                if better {
                    let (start, end) = (points[i], points[next]);
                    // The parameter in space, not on screen: perspective bends the two apart.
                    let s = mou_geodesic::nearest_to_ray(&[start, end], false, &self.ray)
                        .map_or(along, |hit| hit.s);
                    if self.visible(start.lerp(end, s), garment) {
                        best = Some(PolylinePick {
                            // A polyline of the body has far fewer than 2^32 points.
                            segment: u32::try_from(i).unwrap_or(u32::MAX),
                            s,
                            dist_px,
                        });
                    }
                }
            }
            from_px = to_px;
        }
        best
    }
}

/// Distance from `p` to the segment `a`–`b` and the parameter of the nearest point.
fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> (f32, f32) {
    let ab = b - a;
    let len2 = ab.length_squared();
    let t = if len2 > 0.0 {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ((a + ab * t).distance(p), t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_to_a_segment() {
        let (a, b) = (Vec2::new(0.0, 0.0), Vec2::new(10.0, 0.0));
        assert_eq!(segment_distance(Vec2::new(5.0, 3.0), a, b), (3.0, 0.5));
        assert_eq!(segment_distance(Vec2::new(-4.0, 3.0), a, b), (5.0, 0.0));
        assert_eq!(segment_distance(Vec2::new(14.0, 3.0), a, b), (5.0, 1.0));
        assert_eq!(segment_distance(Vec2::new(3.0, 4.0), a, a), (5.0, 0.0));
    }
}
