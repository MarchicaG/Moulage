//! Where a point of the line tool lands on the body: snapping (D20, D26).
//!
//! Priority: the mark where a piece pulls too much, if the pointer is nearer to it than to any
//! node and no node is really under it (a dart is drawn from there, and beside it an armhole would
//! take a finger); an existing node, then a landmark, then the nearest of the reference lines and
//! the curves, then the free surface under the pointer. Every target must be visible and
//! within a radius of the device, on screen; the surface needs the pointer on the body. A
//! landmark has a radius of its own, half the snap radius ([`Radii::landmark_px`]): it wins
//! over the lines only when the pointer is really on it, so along a reference line the snap
//! stays on the line up to a few px from the landmarks on it, at any zoom (decision
//! "Aggancio a corpo intero"). Only the anchor of the result is saved: a point snapped onto a segment of a
//! reference line stays on it at every size, because the segment lies in one face and
//! barycentric coordinates follow the face (D20).
//!
//! With the mirror on (D48) the middle line is a target of its own, right after the nodes and
//! the landmarks, before every other line: a point within the snap radius of the centre lands
//! on it to the bit ([`MirrorScene::centre_point`]), and the chip says "Centro davanti" or
//! "Centro dietro" ([`SnapKey::RefLine`] of the centre front or back). That is what closes a
//! zone at the centre: a node beside the centre, even by a micron, leaves it open. The targets
//! are those of every picker given (the lines where they are, or reflected, or both); the
//! surface is the one under the first.
//!
//! Nothing here allocates.

use glam::Vec2;
use mou_mesh::SurfacePoint;

use super::consts::{Radii, radii};
use super::hit::{NodePick, Picker, PolylinePick};
use crate::camera::Camera;
use crate::command::PointerDevice;
use crate::lines::{CurveId, Lines, NodeId};
use crate::refs::{LandmarkKey, RefLineKey};
use crate::scene::Scene;
use crate::scene::mirror::MirrorScene;
use crate::update::SnapKey;

/// Where a point snaps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Snap {
    /// The point on the body.
    pub at: SurfacePoint,
    /// What it snapped to, for the snap chip; `None` on the free surface.
    pub key: Option<SnapKey>,
    /// The node it snapped to.
    pub node: Option<NodeId>,
    /// The curve it snapped to.
    pub curve: Option<CurveId>,
    /// With `curve`: the segment of the curve's path the point lies on, which says between
    /// which nodes it falls (`mou_geodesic::span_of_segment`). 0 otherwise.
    pub segment: u32,
}

/// Targets a snap must not land on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Exclude {
    /// The node being dragged, and every curve through it (they move with it).
    pub node: Option<NodeId>,
    /// Every node and curve of the user: only the references and the surface count.
    pub lines: bool,
}

impl Exclude {
    /// Nothing excluded.
    pub const NONE: Self = Self {
        node: None,
        lines: false,
    };
}

/// Where the CSS pixel `px` of a canvas of `viewport` CSS px, seen through `camera`, snaps
/// with the radius of `device`; `None` if it is off the body and near nothing. See the
/// [module docs](self).
pub fn snap(
    scene: &Scene,
    lines: &Lines,
    camera: &Camera,
    px: Vec2,
    viewport: Vec2,
    device: PointerDevice,
    exclude: Exclude,
) -> Option<Snap> {
    let picker = Picker::new(&scene.body, camera, px, viewport);
    snap_with(&[picker], scene, lines, device, exclude, None)
}

/// [`snap`] with the pickers already made (see the [module docs](self)); `centre`, the
/// middle line, while the mirror is on.
pub(crate) fn snap_with(
    pickers: &[Picker<'_>],
    scene: &Scene,
    lines: &Lines,
    device: PointerDevice,
    exclude: Exclude,
    centre: Option<&MirrorScene>,
) -> Option<Snap> {
    let Radii {
        snap_px: radius,
        landmark_px,
        ..
    } = radii(device);
    let body = &scene.body;

    let node = if exclude.lines {
        None
    } else {
        node_snap(pickers, lines, radius, exclude.node)
    };
    let beside = node.map_or(radius, |(_, px)| if px <= landmark_px { 0.0 } else { px });
    if let Some(snap) = tight_snap(pickers, scene, beside) {
        return Some(snap);
    }
    if let Some((snap, _)) = node {
        return Some(snap);
    }
    if let Some(snap) = landmark_snap(pickers, scene, landmark_px) {
        return Some(snap);
    }

    if let Some(mirror) = centre
        && let Some(snap) = centre_snap(pickers, scene, mirror, radius)
    {
        return Some(snap);
    }

    // Reference lines and curves: the nearest on screen.
    let mut best: Option<(LineTarget, PolylinePick)> = None;
    for picker in pickers {
        for key in RefLineKey::ALL {
            let line = body.ref_line(key);
            let within = best.map_or(radius, |(_, b)| b.dist_px);
            keep_nearest(
                &mut best,
                LineTarget::Reference(key),
                picker.nearest_on_polyline((line.points, 0), line.closed, within),
            );
        }
        if exclude.lines {
            continue;
        }
        for curve in scene.curves.curves() {
            let moving = exclude.node.is_some_and(|node| {
                lines
                    .curve(curve.id())
                    .is_some_and(|c| c.nodes.contains(&node))
            });
            if moving {
                continue;
            }
            let line = curve.polyline();
            let within = best.map_or(radius, |(_, b)| b.dist_px);
            keep_nearest(
                &mut best,
                LineTarget::Curve(curve.id()),
                picker.nearest_on_polyline((line.points, curve.garment()), line.closed, within),
            );
        }
    }
    if let Some((target, pick)) = best {
        let topo = body.topology();
        let snapped = match target {
            LineTarget::Reference(key) => body.ref_path(key).map(|path| Snap {
                at: mou_geodesic::point_on_path(path, topo, pick.segment, pick.s),
                key: Some(SnapKey::RefLine { key }),
                node: None,
                curve: None,
                segment: 0,
            }),
            LineTarget::Curve(id) => scene.curves.get(id).map(|curve| Snap {
                at: mou_geodesic::point_on_path(&curve.path().path, topo, pick.segment, pick.s),
                key: Some(SnapKey::Curve {}),
                node: None,
                curve: Some(id),
                segment: pick.segment,
            }),
        };
        if snapped.is_some() {
            return snapped;
        }
    }

    pickers.first()?.body_hit().map(|hit| Snap {
        at: hit.point,
        key: None,
        node: None,
        curve: None,
        segment: 0,
    })
}

/// The node of `lines` nearest to the pointer within `radius_px` seen by any of `pickers`,
/// other than `exclude`, and how far it is, CSS px.
fn node_snap(
    pickers: &[Picker<'_>],
    lines: &Lines,
    radius_px: f32,
    exclude: Option<NodeId>,
) -> Option<(Snap, f32)> {
    let mut node: Option<NodePick> = None;
    for picker in pickers {
        let within = node.map_or(radius_px, |b| b.dist_px);
        if let Some(pick) = picker.nearest_node(lines, within, exclude)
            && node.is_none_or(|b| pick.dist_px < b.dist_px)
        {
            node = Some(pick);
        }
    }
    node.map(|node| {
        let snap = Snap {
            at: node.at,
            key: Some(SnapKey::Node {}),
            node: Some(node.id),
            curve: None,
            segment: 0,
        };
        (snap, node.dist_px)
    })
}

/// The visible mark of a piece that pulls too much ([`PatternScene::tight_points`]) nearest to the
/// pointer, nearer than `within_px`, seen by any of `pickers`.
///
/// [`PatternScene::tight_points`]: crate::scene::PatternScene::tight_points
fn tight_snap(pickers: &[Picker<'_>], scene: &Scene, within_px: f32) -> Option<Snap> {
    let body = &scene.body;
    let (points, _) = scene.pattern.tight_points();
    let mut best: Option<(SurfacePoint, f32)> = None;
    for picker in pickers {
        for &at in points {
            let garment = body.garment_of_point(at);
            let p = at.position(body.topology(), body.positions_of(garment));
            let Some(q) = picker.project(p) else {
                continue;
            };
            let dist_px = q.distance(picker.px);
            if dist_px < best.map_or(within_px, |(_, d)| d) && picker.visible(p, garment) {
                best = Some((at, dist_px));
            }
        }
    }
    best.map(|(at, _)| Snap {
        at,
        key: Some(SnapKey::Tight {}),
        node: None,
        curve: None,
        segment: 0,
    })
}

/// The visible landmark nearest to the pointer within `radius_px` seen by any of `pickers`.
fn landmark_snap(pickers: &[Picker<'_>], scene: &Scene, radius_px: f32) -> Option<Snap> {
    let body = &scene.body;
    let mut landmark: Option<(LandmarkKey, f32)> = None;
    for picker in pickers {
        for key in LandmarkKey::ALL {
            let p = body.landmark(key);
            let Some(q) = picker.project(p) else {
                continue;
            };
            let dist_px = q.distance(picker.px);
            let better = dist_px <= radius_px && landmark.is_none_or(|(_, d)| dist_px < d);
            if better && picker.visible(p, 0) {
                landmark = Some((key, dist_px));
            }
        }
    }
    let (key, _) = landmark?;
    let at = body.asset().refs.landmark(key.to_mesh())?;
    Some(Snap {
        at,
        key: Some(SnapKey::Landmark { key }),
        node: None,
        curve: None,
        segment: 0,
    })
}

/// The point of the middle line nearest to the pointer on screen within `radius_px` (any
/// distance for `f32::INFINITY`) seen by any of `pickers`, on the centre to the bit, named
/// as the centre front or back. See [`MirrorScene::centre_point`].
pub(crate) fn centre_snap(
    pickers: &[Picker<'_>],
    scene: &Scene,
    mirror: &MirrorScene,
    radius_px: f32,
) -> Option<Snap> {
    let mut best: Option<(usize, PolylinePick)> = None;
    for picker in pickers {
        for i in 0..2 {
            let line = mirror.polyline(i);
            let within = best.map_or(radius_px, |(_, b)| b.dist_px);
            if let Some(pick) = picker.nearest_on_polyline((line.points, 0), line.closed, within)
                && best.is_none_or(|(_, b)| pick.dist_px < b.dist_px)
            {
                best = Some((i, pick));
            }
        }
    }
    let (i, pick) = best?;
    let at = mirror.centre_point(scene.body.topology(), i, pick.segment, pick.s)?;
    Some(Snap {
        at,
        key: Some(SnapKey::RefLine {
            key: MirrorScene::key(i),
        }),
        node: None,
        curve: None,
        segment: 0,
    })
}

/// The reference line the chip "Ricalca" offers under the pointer (review M3-d-1, m4): the
/// nearest on screen within the snap radius of `device`, seen by any of `pickers`, of those
/// `traceable` names (its result is the one offered). Not the snap: a landmark on the line,
/// or the middle line, wins the snap within a few px of it, while the line it lies on can
/// still be traced. On a phone at full body the half waist is some 30 px, nearly all of it
/// within reach of the centre or of a landmark. With it, how far it is, CSS px.
pub(crate) fn nearest_reference(
    pickers: &[Picker<'_>],
    scene: &Scene,
    device: PointerDevice,
    traceable: impl Fn(RefLineKey) -> Option<RefLineKey>,
) -> Option<(RefLineKey, f32)> {
    let radius = radii(device).snap_px;
    let mut best: Option<(RefLineKey, f32)> = None;
    for picker in pickers {
        for key in RefLineKey::ALL {
            let Some(offered) = traceable(key) else {
                continue;
            };
            let line = scene.body.ref_line(key);
            let within = best.map_or(radius, |(_, d)| d);
            if let Some(pick) = picker.nearest_on_polyline((line.points, 0), line.closed, within)
                && best.is_none_or(|(_, d)| pick.dist_px < d)
            {
                best = Some((offered, pick.dist_px));
            }
        }
    }
    best
}

/// Keeps `pick` in `best` if it is nearer on screen.
fn keep_nearest(
    best: &mut Option<(LineTarget, PolylinePick)>,
    target: LineTarget,
    pick: Option<PolylinePick>,
) {
    if let Some(pick) = pick
        && best.is_none_or(|(_, b)| pick.dist_px < b.dist_px)
    {
        *best = Some((target, pick));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineTarget {
    Reference(RefLineKey),
    Curve(CurveId),
}
