//! The implicit tool of the lines mode (D26): hover, selection, drawing a line, moving a node,
//! bending a line, joining and attaching nodes, deleting.
//!
//! The UI only says which device a pointer is and what the user means (tool, orbit, pan); the
//! core decides what is under the pointer ([`hit_test`]), where a point lands ([`snap`]) and
//! which edits a gesture produces. The engine drives the gesture with [`ToolDrag`]:
//!
//! | Gesture of the tool | Effect |
//! | --- | --- |
//! | Drag from the free body, or from a line or a node that is not selected | A new soft line from the start to the release point, both ends snapped; one undo step `DrawLine` |
//! | Drag from the node selected, or from a node of the line selected | Moves the node, snapped; one undo step `MoveNode` |
//! | Drag from the line selected | A new node there, in the right span of the curve, follows the pointer (bends the line); one undo step `BendLine` |
//! | Drag from the slider of a zip | The zip is longer or shorter along its seam (M8-T10); one undo step `SetClosure` |
//! | Two taps on the slider of a zip | Takes the zip away; one undo step |
//! | Drag from the background | Orbits |
//! | Tap on a node or a curve | Selects it |
//! | Tap on a centre that joins the halves of a piece | Selects it, to put a zip there |
//! | Tap on the free body or the background | Deselects |
//! | `DeleteSelection` | Deletes the selected curve (with the nodes left alone) or node; one undo step |
//!
//! A drag moves only what the user **selected with a tap**: a line begun near another, such as
//! a dart beside a side, starts there and leaves the other where it is. (A finger takes a node
//! from 22 px away: the dart used to pull the side off the armhole, and the front and the back
//! became one piece.) A line just drawn or traced is highlighted, but nobody tapped it: the next
//! one started at its end does not pull it. Beside the table no line is drawn, and a drag moves
//! any node or line.
//!
//! A drag starts once the pointer is farther from its `down` than the drag radius of the
//! device; a line released that close to its start is not drawn (its gesture is reverted).
//!
//! Points snap to the user's nodes and curves too. A dragged node (the end of a new line, a
//! moved node, the node of a bend) released on another node joins into it, which closes a
//! curve whose last node lands on its first; released on a curve it is attached to it (a
//! junction). The start of a new line snapped onto a curve is attached to it at once. A
//! join that would break the shape of a curve reverts the whole gesture and is reported
//! ([`edit_ops`]).
//!
//! The table of the pattern mode has its own tool, [`table`]: margins and hems are dragged.

pub mod consts;
pub(crate) mod edit_ops;
pub mod hit;
pub mod snap;
pub mod table;

use glam::Vec2;

pub use consts::{Radii, radii};
pub use hit::{Hit, hit_test};
pub use snap::{Exclude, Snap, snap};

use crate::command::PointerDevice;
use crate::edit::GestureId;
use crate::lines::{Anchor, NodeId};

/// The pointer gesture of the line tool, between its `down` and its `up` or `cancel`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum ToolDrag {
    /// No gesture of the tool.
    #[default]
    Idle,
    /// Pressed, not yet farther than the drag radius from `start`: still a tap.
    Pressed {
        gesture: GestureId,
        device: PointerDevice,
        start: Vec2,
        hit: Hit,
    },
    /// Drawing a new line: its end node follows the pointer.
    Drawing {
        gesture: GestureId,
        device: PointerDevice,
        start: Vec2,
        start_anchor: Anchor,
        /// The first node of the line.
        first: NodeId,
        end: NodeId,
    },
    /// Moving a node (also the new node of a bend): it follows the pointer, kept at the
    /// offset it was grabbed with.
    Moving {
        gesture: GestureId,
        device: PointerDevice,
        node: NodeId,
        /// Node on screen minus pointer at the `down`, CSS px.
        offset: Vec2,
    },
    /// On the slider of a zip (M8-T10): pressed, then dragged along its seam. The zip taken is
    /// in the engine (`engine::zip`).
    Slider {
        gesture: GestureId,
        device: PointerDevice,
        start: Vec2,
        /// Farther than the drag radius from `start`.
        moved: bool,
    },
    /// A gesture that only waits for its end: orbiting from the background, or a gesture
    /// whose edit failed.
    Passive { gesture: GestureId },
}

impl ToolDrag {
    /// The gesture of the drag; `None` when idle.
    pub(crate) fn gesture(&self) -> Option<GestureId> {
        match *self {
            Self::Idle => None,
            Self::Pressed { gesture, .. }
            | Self::Drawing { gesture, .. }
            | Self::Moving { gesture, .. }
            | Self::Slider { gesture, .. }
            | Self::Passive { gesture } => Some(gesture),
        }
    }
}
