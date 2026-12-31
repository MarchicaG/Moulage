//! The mirror in the engine (D48): which half the pointer looks at, the reflection of what it
//! touches, the stop at the centre, the switch and the copies of the pieces.
//!
//! - **What the pointer looks at.** Off: the document, as before. On: a pointer over the left
//!   half looks at the document, one over the right half at its reflection
//!   ([`Picker::reflected`]): a node, a curve, a landmark or a reference line is taken where
//!   the user sees it, and a point of the free body on the right is its mirror image on the
//!   left. Within the snap radius of the middle line or off the body both are looked at, the
//!   nearest target wins.
//!   Whatever lands on the right after that (a reference line that crosses the centre, a
//!   point on the faces astride the plane of the larger sizes) is reflected to the left: the
//!   document only ever gets points of the left half and of the middle line.
//! - **One side per gesture.** A gesture of the line tool keeps the half it started on (or the
//!   first it reaches away from the centre, if it started within the snap radius of it, where
//!   the face under the pointer is a matter of a hair): the end of a line, a moved node, the
//!   node of a bend all follow the pointer on that half. When the pointer crosses to the
//!   other half the point stops on the centre, at the point of the middle line nearest to the
//!   pointer on screen: a stroke past the centre stops there.
//! - **The switch.** `setSymmetry` on is refused while the document has a node, a line or the
//!   seed of a piece on the right half (a line that crosses the centre included): the mirror
//!   would draw over them. Nothing is lost: the user removes them, or keeps the mirror off.
//!   A document opened with the mirror on keeps what it has wherever it is.
//! - **Copies** (D49): with the mirror on, a piece is cut once if one of its centre edges is
//!   on the fold, otherwise twice (the second mirrored), whatever `Document::mirrored` says;
//!   that stays dormant.

use glam::Vec2;
use mou_mesh::SurfacePoint;
use mou_mesh::body::Side;

use super::{Engine, Sections};
use crate::command::PointerDevice;
use crate::edit::Dirty;
use crate::lines::CurveId;
use crate::pieces::{CentreKind, Copies, EdgeKey, Edges, Mirrored, PieceId};
use crate::refs::RefLineKey;
use crate::scene::pieces::{CENTRE_BACK_BIT, CENTRE_FRONT_BIT};
use crate::tool::edit_ops::traced_key;
use crate::tool::hit::{Picker, hit_with};
use crate::tool::snap::{centre_snap, nearest_reference, snap_with};
use crate::tool::{Exclude, Hit, Snap, radii};
use crate::update::SnapKey;

/// One picker or two (the document and its reflection).
pub(super) struct Pickers<'a> {
    list: [Picker<'a>; 2],
    first: usize,
    len: usize,
}

impl<'a> Pickers<'a> {
    pub(super) fn as_slice(&self) -> &[Picker<'a>] {
        &self.list[self.first..self.first + self.len]
    }
}

impl Engine {
    /// Whether the mirror reflects: on in the document, and the body has one. The frame
    /// loop draws the lines and the pieces reflected too while it does.
    pub fn mirror_on(&self) -> bool {
        self.doc.symmetry && self.scene.mirror.available()
    }

    /// The half of the body under `picker`, `None` on the middle line, off the body or with
    /// the mirror off.
    fn side_under(&self, picker: &Picker<'_>) -> Option<Side> {
        if !self.mirror_on() {
            return None;
        }
        let hit = picker.body_hit()?;
        self.scene
            .mirror
            .side_of(self.scene.body.topology(), hit.point)
    }

    /// The half the pointer of `device` is on, for what it looks at and for a gesture that
    /// starts there: the half under it, unless the middle line is within the snap radius of
    /// the pointer on screen, where a hair decides the face hit (then `None`: both halves).
    fn pointer_side(&self, real: &Picker<'_>, device: PointerDevice) -> Option<Side> {
        let side = self.side_under(real)?;
        let radius = radii(device).snap_px;
        let near = centre_snap(
            std::slice::from_ref(real),
            &self.scene,
            &self.scene.mirror,
            radius,
        );
        near.is_none().then_some(side)
    }

    /// The pickers of the pointer of `device` at `at` (CSS px) looking at `side`, or at the
    /// half it is on ([`Engine::pointer_side`]) if `None`; both near the middle line and off
    /// the body. Only the document with the mirror off. See the [module docs](self).
    pub(super) fn pickers(
        &self,
        at: Vec2,
        side: Option<Side>,
        device: PointerDevice,
    ) -> (Pickers<'_>, Option<Side>) {
        let viewport = self.view.viewport().size_css();
        let real = Picker::new(&self.scene.body, self.view.camera(), at, viewport);
        let reflected = real.reflected();
        if !self.mirror_on() {
            let list = [real, reflected];
            return (
                Pickers {
                    list,
                    first: 0,
                    len: 1,
                },
                None,
            );
        }
        let side = side.or_else(|| self.pointer_side(&real, device));
        let (first, len) = match side {
            Some(Side::Left) => (0, 1),
            Some(Side::Right) => (1, 1),
            None => (0, 2),
        };
        (
            Pickers {
                list: [real, reflected],
                first,
                len,
            },
            side,
        )
    }

    /// `p` on the left half, with the mirror on (see [`MirrorScene::to_left`]).
    ///
    /// [`MirrorScene::to_left`]: crate::scene::MirrorScene::to_left
    pub(super) fn to_left(&self, p: SurfacePoint) -> SurfacePoint {
        if self.mirror_on() {
            self.scene.mirror.to_left(self.scene.body.topology(), p)
        } else {
            p
        }
    }

    fn snap_to_left(&self, snap: Option<Snap>) -> Option<Snap> {
        snap.map(|s| Snap {
            at: self.to_left(s.at),
            ..s
        })
    }

    /// Hit test at `at` and, on the free body, where a line drawn from there starts; the half
    /// a gesture starting there keeps (`None`: not known yet); if `reference`, the reference
    /// the chip "Ricalca" offers there when the snap is a reference line, the middle line or a
    /// landmark ([`nearest_reference`], with the same pickers), or when it is nearer than the node a
    /// finger is beside ([`hit_with`]).
    pub(super) fn probe_sided(
        &mut self,
        at: Vec2,
        device: PointerDevice,
        reference: bool,
    ) -> (Hit, Option<Snap>, Option<Side>, Option<RefLineKey>) {
        self.sync_scene();
        let (pickers, side) = self.pickers(at, None, device);
        let lines = &self.doc.lines;
        let centre = self.mirror_on().then_some(&self.scene.mirror);
        let mirror_on = self.mirror_on();
        let nearest = || {
            nearest_reference(pickers.as_slice(), &self.scene, device, |key| {
                traced_key(key, mirror_on)
            })
        };
        let mut beside = None;
        let (hit, mirrored) = hit_with(pickers.as_slice(), &self.scene, lines, device, |px| {
            beside = Some(px);
        });
        let snap = match hit {
            Hit::Body(_) => snap_with(
                pickers.as_slice(),
                &self.scene,
                lines,
                device,
                super::tool_exclude(None),
                centre,
            ),
            Hit::Background | Hit::Curve { .. } | Hit::Node(_) => None,
        };
        let on_reference = matches!(
            snap.and_then(|s| s.key),
            Some(SnapKey::RefLine { .. } | SnapKey::Landmark { .. })
        );
        let within = if on_reference {
            Some(f32::INFINITY)
        } else {
            beside
        };
        let reference = within.filter(|_| reference).and_then(|within| {
            let (key, px) = nearest()?;
            (px < within).then_some(key)
        });
        // Off the body a node or a curve was taken on the half it is seen on; near the
        // centre the half is the first one the gesture reaches away from it.
        let off_body = || {
            pickers
                .as_slice()
                .first()
                .is_none_or(|p| p.body_hit().is_none())
        };
        let side = match (side, hit, self.mirror_on()) {
            (None, Hit::Node(_) | Hit::Curve { .. }, true) if off_body() => {
                Some(if mirrored { Side::Right } else { Side::Left })
            }
            _ => side,
        };
        let hit = match hit {
            Hit::Body(p) => Hit::Body(self.to_left(p)),
            other => other,
        };
        (hit, self.snap_to_left(snap), side, reference)
    }

    /// [`Engine::probe_sided`] for a hover: the hit, the snap and the reference to offer.
    pub(super) fn probe_hover(
        &mut self,
        at: Vec2,
        device: PointerDevice,
    ) -> (Hit, Option<Snap>, Option<RefLineKey>) {
        let (hit, snap, _, reference) = self.probe_sided(at, device, true);
        (hit, snap, reference)
    }

    /// Where `at` snaps for the gesture of the line tool, on its half
    /// ([`Engine::tool_side`]); on the centre if the pointer is over the other half. The first
    /// half the pointer reaches becomes the gesture's if it had none.
    pub(super) fn snap_sided(
        &mut self,
        at: Vec2,
        device: PointerDevice,
        exclude: Exclude,
    ) -> Option<Snap> {
        self.sync_scene();
        if self.mirror_on() {
            let viewport = self.view.viewport().size_css();
            let real = Picker::new(&self.scene.body, self.view.camera(), at, viewport);
            match (self.tool_side, self.side_under(&real)) {
                (Some(own), Some(now)) if own != now => {
                    let mirror = &self.scene.mirror;
                    return centre_snap(&[real], &self.scene, mirror, f32::INFINITY);
                }
                // The first half the pointer reaches away from the centre.
                (None, Some(_)) => self.tool_side = self.pointer_side(&real, device),
                _ => {}
            }
        }
        let (pickers, _) = self.pickers(at, self.tool_side, device);
        let centre = self.mirror_on().then_some(&self.scene.mirror);
        let snap = snap_with(
            pickers.as_slice(),
            &self.scene,
            &self.doc.lines,
            device,
            exclude,
            centre,
        );
        self.snap_to_left(snap)
    }

    /// What the line tool hits at `at` on the half of its gesture.
    pub(super) fn hit_sided(&self, at: Vec2, device: PointerDevice) -> Hit {
        let (pickers, _) = self.pickers(at, self.tool_side, device);
        hit_with(
            pickers.as_slice(),
            &self.scene,
            &self.doc.lines,
            device,
            |_| {},
        )
        .0
    }

    /// The point of the body under `at` for the piece tool: reflected to the left with the
    /// mirror on.
    pub(super) fn body_point(&self, at: Vec2, device: PointerDevice) -> Option<SurfacePoint> {
        let (pickers, _) = self.pickers(at, None, device);
        let hit = pickers.as_slice().first()?.body_hit()?;
        Some(self.to_left(hit.point))
    }

    /// The node `id` on screen, CSS px, where the gesture of the line tool sees it: reflected
    /// on the right half.
    pub(super) fn node_px_sided(&self, id: crate::lines::NodeId) -> Option<Vec2> {
        let body = &self.scene.body;
        let at = self.doc.lines.node(id)?;
        let point = body.surface_point(at)?;
        // Where it is drawn: on the surface of its garment.
        let on = body.positions_of(body.garment_of_node(id, at));
        let viewport = self.view.viewport().size_css();
        let picker = Picker::new(body, self.view.camera(), Vec2::ZERO, viewport);
        let picker = if self.mirror_on() && self.tool_side == Some(Side::Right) {
            picker.reflected()
        } else {
            picker
        };
        picker.project(point.position(body.topology(), on))
    }

    /// Says with the lines whether the mirror could be turned on.
    pub(super) fn refresh_right_half(&mut self) {
        let on = !self.doc.symmetry && self.right_side().is_some();
        if self.lines.right_half != on {
            self.lines.right_half = on;
            self.to_send.insert(Sections::LINES);
        }
    }

    /// `None` if the mirror can be turned on; otherwise what lies on the right half, for the log. For
    /// curves that are up to date: their paths count.
    pub(super) fn right_side(&self) -> Option<(&'static str, u32)> {
        let mirror = &self.scene.mirror;
        if !mirror.available() {
            return None;
        }
        let topo = self.scene.body.topology();
        let lines = &self.doc.lines;
        for (&id, &at) in lines.node_ids().iter().zip(lines.node_anchors()) {
            if mirror.anchor_on_right(topo, at) {
                return Some(("node", id.0));
            }
        }
        for curve in self.scene.curves.curves() {
            let crosses = curve
                .path()
                .path
                .points
                .iter()
                .any(|p| mirror.path_side(topo, p) == Some(Side::Right));
            if crosses {
                return Some(("curve", curve.id().0));
            }
        }
        for piece in self.doc.pieces.iter() {
            if mirror.anchor_on_right(topo, piece.seed) {
                return Some(("piece", piece.id.0));
            }
        }
        None
    }

    /// The copies of the pieces as the cut says with the mirror on: brought up to date when
    /// the pieces, their centres, the settings or the switch may have changed. Returns
    /// `true` if they changed.
    pub(super) fn refresh_copies(&mut self, dirty: Dirty) -> bool {
        let revision = self.scene.pieces.revision();
        let settings = dirty.contains(Dirty::PIECES)
            || dirty.contains(Dirty::EDGES)
            || dirty.contains(Dirty::SYMMETRY);
        if !self.mirror_on() || (self.copies_for == Some(revision) && !settings) {
            return false;
        }
        self.copies_for = Some(revision);
        let mut changed = false;
        // Pieces that are gone.
        while let Some(&gone) = self
            .copies
            .ids()
            .iter()
            .find(|&&id| self.doc.pieces.get(id).is_none())
        {
            self.copies.set(gone, Copies::One);
            changed = true;
        }
        for &id in self.doc.pieces.ids() {
            let copies = self.derived_copies(id, &self.doc.edges, None);
            changed |= self.copies.set(id, copies).is_some();
        }
        changed
    }

    /// With the mirror on, a piece on the fold is cut once, any other twice (D49), its centres as
    /// `edges` have them. `buttoned`: a centre taken to have buttons, so no fold.
    pub(super) fn derived_copies(
        &self,
        id: PieceId,
        edges: &Edges,
        buttoned: Option<CurveId>,
    ) -> Copies {
        let bits = self.scene.pieces.centres(id);
        let both = bits == CENTRE_FRONT_BIT | CENTRE_BACK_BIT;
        let fold = [
            (CENTRE_FRONT_BIT, CurveId::CENTRE_FRONT),
            (CENTRE_BACK_BIT, CurveId::CENTRE_BACK),
        ]
        .into_iter()
        .any(|(bit, curve)| {
            bits & bit != 0
                && buttoned != Some(curve)
                && edges.centre_kind(EdgeKey { piece: id, curve }, both) == CentreKind::Fold
        });
        if fold {
            Copies::One
        } else {
            Copies::MirroredPair
        }
    }

    /// The copies of the pieces: derived from the cut with the mirror on, those of the
    /// document otherwise.
    pub fn copies(&self) -> &Mirrored {
        if self.mirror_on() {
            &self.copies
        } else {
            &self.doc.mirrored
        }
    }
}
