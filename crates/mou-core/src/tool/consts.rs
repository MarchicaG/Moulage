//! Radii of the line tool, in CSS px (D15, D26), one set per pointer device.
//!
//! The radii are on screen, not on the body: zooming in gives finer control, and the snap
//! never needs to be turned off (D26). A finger covers what it touches and is less precise
//! than a pen or a mouse, so its radii are the largest. Provisional: to be checked on a tablet
//! (T27).

use crate::command::PointerDevice;

/// The radii of one device, CSS px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Radii {
    /// A node within this distance of the pointer is hit.
    pub node_px: f32,
    /// Within this distance it wins over everything else; farther, only if nothing nearer is
    /// under the pointer (`hit_with`). For a mouse and a pen it is `node_px`.
    pub node_core_px: f32,
    /// The slider of a zip within this distance of the pointer is hit, unless a node is nearer
    /// (M8-T10). It is drawn larger than a node.
    pub slider_px: f32,
    /// A curve within this distance of the pointer is hit.
    pub curve_px: f32,
    /// A point snaps to a reference line or a curve within this distance.
    pub snap_px: f32,
    /// A point snaps to a landmark within this distance, and then the landmark wins over the
    /// lines. Half of `snap_px`: a landmark lies on reference lines, and with the whole body
    /// in view it can be a few px from where a line is aimed at (the side of the waist is
    /// 7.6 px from the waist under the bust point), so it must not take the snap from a line
    /// unless the pointer is really on it (decision "Aggancio a corpo intero").
    pub landmark_px: f32,
    /// A pointer that moved less than this since its `down` is a tap, not a drag; a line
    /// released this close to its start is not drawn.
    pub drag_px: f32,
}

pub const MOUSE: Radii = Radii {
    node_px: 8.0,
    node_core_px: 8.0,
    slider_px: 11.0,
    curve_px: 6.0,
    snap_px: 8.0,
    landmark_px: 4.0,
    drag_px: 3.0,
};

pub const PEN: Radii = Radii {
    node_px: 10.0,
    node_core_px: 10.0,
    slider_px: 14.0,
    curve_px: 8.0,
    snap_px: 10.0,
    landmark_px: 5.0,
    drag_px: 4.0,
};

pub const TOUCH: Radii = Radii {
    node_px: 22.0,
    node_core_px: 10.0,
    slider_px: 26.0,
    curve_px: 16.0,
    snap_px: 18.0,
    landmark_px: 9.0,
    drag_px: 8.0,
};

/// The radii of `device`.
pub const fn radii(device: PointerDevice) -> Radii {
    match device {
        PointerDevice::Mouse => MOUSE,
        PointerDevice::Pen => PEN,
        PointerDevice::Touch => TOUCH,
    }
}

/// A reference is traced already if a curve is as near to the pointer as it is, or farther by this
/// at most, CSS px: it is then not offered beside a node.
pub const TRACED_PX: f32 = 4.0;

/// Past [`Radii::node_core_px`] a node gives way to a line through it, or to a reference, that is
/// nearer than this share of its own distance. Nodes lie on lines and mostly on references, which
/// are then always as near as the node or nearer: with the whole distance a touch just beside the
/// end of a line would never take it.
pub const NEARER_SHARE: f32 = 0.5;

/// A point on the body closer to the eye than the body along its line of sight by less than
/// this is visible: the slack absorbs the rounding of the ray against the point's own face.
pub const OCCLUSION_SLACK_MM: f32 = 1.0;
