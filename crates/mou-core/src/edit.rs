//! Edits: the only way to change a [`Document`].
//!
//! Every effective edit returns its inverse, which is what the undo history stores.

use std::ops::{BitOr, BitOrAssign};

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::FabricPreset;
use crate::bands::{
    validate_band, validate_collar, validate_cuff, validate_elastic, validate_facing,
};
use crate::closures::{Closure, Pocket, Slit, validate_closure, validate_pocket, validate_slit};
use crate::doc::{self, Document, Measurement};
use crate::flounces::{FlounceSpec, validate_flounce, validate_line};
use crate::lines::{Anchor, CurveId, CurveKind, NodeId};
use crate::pieces::{
    CentreKind, Copies, EdgeKey, PieceId, validate_allowance, validate_drop, validate_fan,
    validate_spread,
};

/// A change to the source data.
///
/// Edits carry absolute values, not deltas: this is what lets the history merge a whole drag
/// into one entry by keeping the first inverse and the last forward edit.
///
/// Line edits carry the ids of what they create (D21): the engine allocates them, and
/// replaying the history recreates the same ids. Every effective edit has an exact inverse:
///
/// | Edit | Inverse |
/// | --- | --- |
/// | `SetMeasurement { key, .. }` | `SetMeasurement { key, value_mm: old }` |
/// | `SetForm { .. }` | `SetForm { amount: old }` |
/// | `SetEase { .. }` | `SetEase { mm: old }` |
/// | `SetFabric { .. }` | `SetFabric { fabric: old }` |
/// | `AddNode { id, .. }` | `RemoveNode { id }` |
/// | `RemoveNode { id }` | `AddNode { id, at: old }` |
/// | `MoveNode { id, .. }` | `MoveNode { id, at: old }` |
/// | `AddCurve { id, .. }` | `RemoveCurve { id }` |
/// | `RemoveCurve { id }` | `AddCurve { id, kind: old, nodes: old }` |
/// | `SetCurveNodes { id, .. }` | `SetCurveNodes { id, nodes: old }` |
/// | `SetCurveKind { id, .. }` | `SetCurveKind { id, kind: old }` |
/// | `AddPiece { id, .. }` | `RemovePiece { id }` |
/// | `RemovePiece { id }` | `AddPiece { id, seed: old, name: old }` |
/// | `SetPieceName { id, .. }` | `SetPieceName { id, name: old }` |
/// | `SetPieceCopies { id, .. }` | `SetPieceCopies { id, copies: old }` |
/// | `SetEdgeAllowance { edge, .. }` | `SetEdgeAllowance { edge, mm: old }` |
/// | `SetCurveDrop { curve, .. }` | `SetCurveDrop { curve, mm: old }` |
/// | `SetSymmetry { .. }` | `SetSymmetry { on: old }` |
/// | `SetEdgeCentre { edge, .. }` | `SetEdgeCentre { edge, kind: old }` |
/// | `SetEdgeSpread { edge, .. }` | `SetEdgeSpread { edge, ratio: Some(old) }` (1 without a setting) |
/// | `SetEdgeGathered { edge, on }` | `SetEdgeGathered { edge, on: !on }` |
/// | `SetHemFan { curve, .. }` | `SetHemFan { curve, deg: old }` (`None` without a setting) |
/// | `SetClosure { curve, .. }` | `SetClosure { curve, closure: old }` (`None` without one) |
/// | `SetSlit { curve, .. }` | `SetSlit { curve, slit: old }` (`None` without one) |
/// | `SetPocket { curve, .. }` | `SetPocket { curve, pocket: old }` (`None` without one) |
/// | `SetBand { curve, .. }` | `SetBand { curve, mm: old }` (`None` without one) |
/// | `SetFacing { curve, .. }` | `SetFacing { curve, mm: old }` (`None` without one) |
/// | `SetCollar { curve, .. }` | `SetCollar { curve, mm: old }` (`None` without one) |
/// | `SetCuff { curve, .. }` | `SetCuff { curve, mm: old }` (`None` without one) |
/// | `SetElastic { curve, .. }` | `SetElastic { curve, mm: old }` (`None` without one) |
/// | `SetFlounce { .. }` | `SetFlounce { curve: old, flounce: old }` (`None` without one) |
/// | `ReplaceDocument { doc }` | `ReplaceDocument { doc: old }` |
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum Edit {
    SetMeasurement {
        key: Measurement,
        value_mm: f64,
    },
    /// Sets [`AvatarSpec::form`](crate::AvatarSpec::form), in `[0, 1]` (D42): 0 the skin, 1
    /// the tailoring form. Merge key: the form, so a drag is one undo step.
    SetForm {
        amount: f32,
    },
    /// Sets the ease of the garment, [`Fit::ease_mm`](crate::Fit::ease_mm), mm in
    /// `[0, 20]` ([`validate_ease`](doc::validate_ease)): the working surface stands that far
    /// off the form. Merge key: the ease, so a drag of its slider is one undo step.
    SetEase {
        mm: f32,
    },
    /// Sets the fabric of the garment, [`Document::fabric`] (D72): a tap on one of its
    /// presets. No merge key: every tap is its own undo step.
    SetFabric {
        fabric: FabricPreset,
    },
    /// Creates a node that no curve uses yet.
    AddNode {
        id: NodeId,
        at: Anchor,
    },
    /// Removes a node; only if no curve uses it.
    RemoveNode {
        id: NodeId,
    },
    /// Moves a node, and with it every curve through it. Merge key: the node.
    MoveNode {
        id: NodeId,
        at: Anchor,
    },
    /// Creates a curve through existing nodes.
    AddCurve {
        id: CurveId,
        kind: CurveKind,
        nodes: Vec<NodeId>,
    },
    /// Removes a curve; its nodes stay.
    RemoveCurve {
        id: CurveId,
    },
    /// Replaces the node list of a curve (bend, join, split off). Merge key: the curve.
    SetCurveNodes {
        id: CurveId,
        nodes: Vec<NodeId>,
    },
    SetCurveKind {
        id: CurveId,
        kind: CurveKind,
    },
    /// Creates a piece: the region of the cut body that contains `seed` (D32). `name` is
    /// what a removal gives back, so that its inverse is exact; a new piece has `""`. Its
    /// copies are a setting that outlives it ([`Mirrored`](crate::pieces::Mirrored)).
    ///
    /// The name is boxed so that `Edit` stays at 32 bytes: the history stores two edits per
    /// entry and `core/edit_merged` is 7% slower at 40 (M2-T06). Same JSON and TypeScript as
    /// a `String`.
    AddPiece {
        id: PieceId,
        seed: Anchor,
        name: Box<String>,
    },
    /// Removes a piece. Its edge settings and copies stay, orphaned, until an undo finds them
    /// (D39).
    RemovePiece {
        id: PieceId,
    },
    /// Renames a piece ([`check_piece_name`](crate::pieces::check_piece_name)). Merge key:
    /// the piece, so typing a name is one undo step per gesture.
    SetPieceName {
        id: PieceId,
        name: String,
    },
    /// Cuts a piece once or as a mirrored pair (D38: "taglia 2, uno in specchio"). The piece
    /// must exist. A switch: no merge key.
    SetPieceCopies {
        id: PieceId,
        copies: Copies,
    },
    /// Sets the seam allowance of an edge, mm in `[0, 50]` (D37); `None` (`null`) gives it
    /// back the default of 10 mm. The piece and the line must exist. Merge key: the edge, so
    /// a drag of the margin is one undo step.
    SetEdgeAllowance {
        edge: EdgeKey,
        mm: Option<f64>,
    },
    /// Sets the hem drop of the free edges along a line, mm in `[0, 1500]`, 0 for none (D37):
    /// every piece along the line drops alike. The line must exist. Merge key: the line.
    SetCurveDrop {
        curve: CurveId,
        mm: f64,
    },
    /// Turns the mirror on or off (D48: the switch "Specchio" of the lines). While it is on
    /// the centres of the body are lines of the cut and the pieces cut as a mirrored pair
    /// are derived; [`Document::mirrored`] stays as it is, dormant. A switch: no merge key.
    SetSymmetry {
        on: bool,
    },
    /// Sets what the edge of a piece along a centre is (D49): fold, seam or open; `None`
    /// (`null`) gives it back its default ([`CentreKind::default_for`]). `edge.curve` is
    /// [`CurveId::CENTRE_FRONT`] or [`CurveId::CENTRE_BACK`]; the piece must exist and the
    /// mirror be on (the centres are lines only then). A tap: no merge key.
    SetEdgeCentre {
        edge: EdgeKey,
        kind: Option<CentreKind>,
    },
    /// Opens an edge (D51): its length times `ratio`, in `[1, 6]`, the other edges of the
    /// piece as they are; `None` (`null`) or 1 closes it again. The piece and the line must
    /// exist; a centre is never opened (a fold stays straight). Merge key: the edge, so a
    /// drag of the handles is one undo step (and a hem, whose gesture writes every piece of
    /// its line, too: one step per gesture).
    SetEdgeSpread {
        edge: EdgeKey,
        ratio: Option<f64>,
    },
    /// Gathers an opened free edge back to its length on the body ("Arriccia", D51), or
    /// leaves it flared (`false`, the default). The piece and the line must exist, not a
    /// centre. A switch: no merge key.
    SetEdgeGathered {
        edge: EdgeKey,
        on: bool,
    },
    /// Sets the fan of the opened hem along a line (D59): the whole hem opened until it spans
    /// `deg` degrees between its two sides, in `(0, 360]`; `None` (`null`) closes it. The
    /// ratio of each piece is derived. The line must exist; a centre has no hem. Produced by
    /// the core from the drag of a hem on the table, never sent by the UI. Merge key: the
    /// line, so a drag is one undo step.
    SetHemFan {
        curve: CurveId,
        deg: Option<f64>,
    },
    /// Sets the closure of the seam along a line (M8-T08): a zip from one end, so many
    /// millimetres above 0 or the whole line; `None` (`null`) takes it away. A fly in its place is
    /// from 100 to 200 mm, never the whole line. The line must
    /// exist, a centre being one while the mirror is on. Sent by the UI, its length goes to
    /// the nearest step ([`Closure::stepped`]). Merge key: the line, so a drag is one undo
    /// step.
    SetClosure {
        curve: CurveId,
        closure: Option<Closure>,
    },
    /// Sets the slit of the seam along a line (M8): open from the end of the line on the free
    /// border, so many millimetres above 0; `None` (`null`) takes it away. The rest as
    /// `SetClosure`. A line can have a slit and a zip.
    SetSlit {
        curve: CurveId,
        slit: Option<Slit>,
    },
    /// Sets the pocket in the seam along a line (M8): `mm` is the opening for the hand, from 120
    /// to 200; `None` (`null`) takes it away. The rest as `SetClosure`. A line can have a pocket
    /// and a zip or a slit: whether the garment has room for it is for the scene to say.
    SetPocket {
        curve: CurveId,
        pocket: Option<Pocket>,
    },
    /// Sets the waistband of the border along a line (M8-T14): a straight band this many
    /// millimetres high, folded, from 20 to 80; `None` (`null`) takes it away. The line must
    /// exist and be one of the user: a centre has no band. Sent by the UI, its height goes to
    /// the nearest step ([`stepped_band`](crate::bands::stepped_band)). Merge key: the line,
    /// so a drag is one undo step.
    SetBand {
        curve: CurveId,
        mm: Option<f64>,
    },
    /// Sets the facing of the border along a line (M8): a piece sewn to it and turned inside,
    /// this many millimetres wide, from 30 to 80; `None` (`null`) takes it away. The line as for
    /// `SetBand`; one with both has the waistband. Merge key: the line.
    SetFacing {
        curve: CurveId,
        mm: Option<f64>,
    },
    /// Sets the shirt collar of the neckline along a line (M10): `mm` is its fall at the centre
    /// back, from 40 to 60; `None` (`null`) takes it away. The line as for `SetBand`. Sent by the
    /// UI it is `malformed`: [`Command::SetCollar`](crate::Command::SetCollar) also opens the front
    /// it needs. Merge key: the line.
    SetCollar {
        curve: CurveId,
        mm: Option<f64>,
    },
    /// Sets the cuff of the end of a sleeve along a line (M10), this many millimetres high, folded,
    /// from 30 to 100; `None` (`null`) takes it away. The line, the steps and the merge key as for
    /// `SetBand`. Sent by the UI it is `malformed`: [`Command::SetCuff`](crate::Command::SetCuff) also
    /// moves the end of the sleeve.
    SetCuff {
        curve: CurveId,
        mm: Option<f64>,
    },
    /// Sets the elastic of the border along a line (M11): `mm` is its width, from 10 to 50; `None`
    /// (`null`) takes it away. How much the border opens for it is derived, never set. The line, the
    /// steps and the merge key as for `SetBand`. Sent by the UI it is `malformed`:
    /// [`Command::SetElastic`](crate::Command::SetElastic) also takes away what it makes needless.
    SetElastic {
        curve: CurveId,
        mm: Option<f64>,
    },
    /// Makes this the one flounce of the garment (M8), on the line `curve`, or takes away the one
    /// there is (`None`, whatever `curve` is). It checks the values but not that the line exists:
    /// a flounce whose line is gone gives way to a new one, and the undo has to put it back as it
    /// was. Sent by the UI it is `malformed`: [`Command::SetFlounce`](crate::Command::SetFlounce)
    /// checks the line, and that no other has one. One merge key for all the lines: a drag is one
    /// undo step.
    SetFlounce {
        curve: CurveId,
        flounce: Option<FlounceSpec>,
    },
    /// Replaces the whole document with one already validated (a garment opened, M2 "capi
    /// d'esempio"): one undo step that gives the previous document back. The engine produces
    /// it from [`Command::LoadDocument`](crate::Command::LoadDocument), which checks the
    /// document against the body; it never crosses the bridge (not in JSON, not in
    /// TypeScript). Boxed so that `Edit` stays at 32 bytes.
    #[serde(skip)]
    #[ts(skip)]
    ReplaceDocument {
        doc: Box<Document>,
    },
}

// The history stores two edits per entry and the bus moves one per command: a bigger edit
// slowed down `core/edit_merged` in M1 and again in M2-T06 (the boxed name of `AddPiece`).
const _: () = assert!(size_of::<Edit>() <= 32);

impl Edit {
    /// Default label of the undo step this edit opens; the engine usually passes the label of
    /// the user action instead (D22).
    pub fn label(&self) -> EditLabel {
        match *self {
            Self::SetMeasurement { key, .. } => EditLabel::SetMeasurement { key },
            Self::SetForm { .. } => EditLabel::SetForm,
            Self::SetEase { .. } => EditLabel::SetEase,
            Self::SetFabric { .. } => EditLabel::SetFabric,
            Self::AddNode { .. } | Self::AddCurve { .. } => EditLabel::DrawLine,
            Self::MoveNode { .. } => EditLabel::MoveNode,
            Self::SetCurveNodes { .. } => EditLabel::BendLine,
            Self::RemoveCurve { .. } => EditLabel::DeleteLine,
            Self::RemoveNode { .. } => EditLabel::DeleteNode,
            Self::SetCurveKind { .. } => EditLabel::SetLineKind,
            Self::AddPiece { .. } => EditLabel::AddPiece,
            Self::RemovePiece { .. } => EditLabel::RemovePiece,
            Self::SetPieceName { .. } => EditLabel::RenamePiece,
            Self::SetPieceCopies { .. } => EditLabel::SetCopies,
            Self::SetEdgeAllowance { .. } => EditLabel::SetAllowance,
            Self::SetCurveDrop { .. } => EditLabel::SetHemDrop,
            Self::SetSymmetry { .. } => EditLabel::SetSymmetry,
            Self::SetEdgeCentre { .. } => EditLabel::SetCentre,
            // The fan of a hem is its opening too (D59).
            Self::SetEdgeSpread { .. } | Self::SetHemFan { .. } => EditLabel::SetSpread,
            Self::SetEdgeGathered { .. } => EditLabel::SetGathered,
            Self::SetClosure { .. } => EditLabel::SetClosure,
            Self::SetSlit { .. } => EditLabel::SetSlit,
            Self::SetPocket { .. } => EditLabel::SetPocket,
            Self::SetBand { .. } => EditLabel::SetBand,
            Self::SetFacing { .. } => EditLabel::SetFacing,
            Self::SetCollar { .. } => EditLabel::SetCollar,
            Self::SetCuff { .. } => EditLabel::SetCuff,
            Self::SetElastic { .. } => EditLabel::SetElastic,
            Self::SetFlounce { .. } => EditLabel::SetFlounce,
            Self::ReplaceDocument { .. } => EditLabel::LoadDocument,
        }
    }

    /// Two consecutive edits of the same gesture merge only if both have a key and the keys
    /// are equal. Edits that create or remove something never merge: keeping the first
    /// inverse and the last forward edit would be wrong for them.
    pub(crate) fn merge_key(&self) -> Option<MergeKey> {
        match *self {
            Self::SetMeasurement { key, .. } => Some(MergeKey::Measurement(key)),
            Self::SetForm { .. } => Some(MergeKey::Form),
            Self::SetEase { .. } => Some(MergeKey::Ease),
            Self::MoveNode { id, .. } => Some(MergeKey::NodeAnchor(id)),
            Self::SetCurveNodes { id, .. } => Some(MergeKey::CurveNodes(id)),
            Self::SetPieceName { id, .. } => Some(MergeKey::PieceName(id)),
            Self::SetEdgeAllowance { edge, .. } => Some(MergeKey::Allowance(edge)),
            Self::SetCurveDrop { curve, .. } => Some(MergeKey::Drop(curve)),
            Self::SetEdgeSpread { edge, .. } => Some(MergeKey::Spread(edge)),
            Self::SetHemFan { curve, .. } => Some(MergeKey::Fan(curve)),
            Self::SetClosure { curve, .. } => Some(MergeKey::Closure(curve)),
            Self::SetSlit { curve, .. } => Some(MergeKey::Slit(curve)),
            Self::SetPocket { curve, .. } => Some(MergeKey::Pocket(curve)),
            Self::SetBand { curve, .. } => Some(MergeKey::Band(curve)),
            Self::SetFacing { curve, .. } => Some(MergeKey::Facing(curve)),
            Self::SetCollar { curve, .. } => Some(MergeKey::Collar(curve)),
            Self::SetCuff { curve, .. } => Some(MergeKey::Cuff(curve)),
            Self::SetElastic { curve, .. } => Some(MergeKey::Elastic(curve)),
            Self::SetFlounce { .. } => Some(MergeKey::Flounce),
            Self::AddNode { .. }
            | Self::RemoveNode { .. }
            | Self::AddCurve { .. }
            | Self::RemoveCurve { .. }
            | Self::SetCurveKind { .. }
            | Self::AddPiece { .. }
            | Self::RemovePiece { .. }
            | Self::SetPieceCopies { .. }
            | Self::SetSymmetry { .. }
            | Self::SetFabric { .. }
            | Self::SetEdgeCentre { .. }
            | Self::SetEdgeGathered { .. }
            | Self::ReplaceDocument { .. } => None,
        }
    }
}

/// What an edit touches, for the purpose of merging edits of one gesture. Merging is correct
/// only if the inverse of an edit depends on nothing but the state under its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MergeKey {
    Measurement(Measurement),
    Form,
    Ease,
    NodeAnchor(NodeId),
    CurveNodes(CurveId),
    PieceName(PieceId),
    Allowance(EdgeKey),
    Drop(CurveId),
    Spread(EdgeKey),
    Fan(CurveId),
    Closure(CurveId),
    Slit(CurveId),
    Pocket(CurveId),
    Band(CurveId),
    Facing(CurveId),
    Collar(CurveId),
    Cuff(CurveId),
    Elastic(CurveId),
    Flounce,
}

/// Identifies one continuous user gesture (a drag). Chosen by the UI; a new gesture must use
/// a new id, otherwise it joins the previous one while that is still open. All the edits of
/// a gesture form one undo step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
pub struct GestureId(pub u32);

/// One bit of [`Dirty`] each. A new kind of derived data gets a variant here (before
/// `Count`) and a constant on [`Dirty`]; [`Dirty::ALL`] follows by itself.
#[derive(Clone, Copy)]
#[repr(u32)]
enum DirtyBit {
    Avatar,
    Lines,
    Pieces,
    Edges,
    Symmetry,
    Fabric,
    /// Number of bits; not a flag.
    Count,
}

/// Set of derived data invalidated by a change. Internal to the core.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Dirty(u32);

impl Dirty {
    /// Nothing changed.
    pub const NONE: Self = Self(0);
    /// Avatar source data changed.
    pub const AVATAR: Self = Self::bit(DirtyBit::Avatar);
    /// Line nodes or curves changed.
    pub const LINES: Self = Self::bit(DirtyBit::Lines);
    /// Pieces (seeds or names) changed.
    pub const PIECES: Self = Self::bit(DirtyBit::Pieces);
    /// Settings of the edges (seam allowances, hem drops) changed.
    pub const EDGES: Self = Self::bit(DirtyBit::Edges);
    /// The mirror was turned on or off (D48).
    pub const SYMMETRY: Self = Self::bit(DirtyBit::Symmetry);
    /// The fabric of the garment changed (D72): nothing but the garment on the body follows.
    pub const FABRIC: Self = Self::bit(DirtyBit::Fabric);
    /// Everything that depends on the document: every flag, derived from their count.
    pub const ALL: Self = Self((1 << DirtyBit::Count as u32) - 1);

    const fn bit(bit: DirtyBit) -> Self {
        Self(1 << bit as u32)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// `true` if every bit of `other` is set in `self`.
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOr for Dirty {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl BitOrAssign for Dirty {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = self.union(rhs);
    }
}

/// Result of an effective edit.
#[derive(Clone, Debug, PartialEq)]
pub struct Applied {
    /// Edit that restores the previous state.
    pub inverse: Edit,
    pub dirty: Dirty,
}

/// Why an edit was rejected. A rejected edit leaves the document untouched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("value outside the accepted range")]
    OutOfRange,
    #[error("value is not a finite number")]
    NotFinite,
    /// The edit names a node, curve or piece that does not exist (or a curve goes through
    /// one).
    #[error("unknown node, curve or piece id")]
    UnknownId,
    /// The id of a new node, curve or piece is taken, or a node to remove is still used by a
    /// curve.
    #[error("id already in use")]
    IdInUse,
    /// The node list breaks the curve rules ([`check_curve_shape`](crate::lines::check_curve_shape)),
    /// or one of its segments joins the same two nodes as a segment of another curve.
    #[error("invalid curve node list")]
    InvalidCurve,
    /// An anchor outside its triangle.
    #[error("anchor outside its triangle")]
    InvalidAnchor,
    /// A piece name too long or with control characters
    /// ([`check_piece_name`](crate::pieces::check_piece_name)).
    #[error("invalid piece name")]
    InvalidName,
}

/// Language-neutral description of an edit; the UI turns it into text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum EditLabel {
    SetMeasurement {
        key: Measurement,
    },
    /// The tailoring form was turned on or off (or changed, D42).
    SetForm,
    /// The ease of the garment was changed.
    SetEase,
    /// Another fabric was chosen for the garment.
    SetFabric,
    ApplySize {
        size: u32,
    },
    DrawLine,
    MoveNode,
    BendLine,
    JoinNodes,
    DeleteLine,
    DeleteNode,
    SetLineKind,
    AddPiece,
    RemovePiece,
    RenamePiece,
    /// A piece was set to be cut once or twice, mirrored.
    SetCopies,
    /// A seam allowance was dragged.
    SetAllowance,
    /// A hem was dropped (or raised).
    SetHemDrop,
    /// The mirror was turned on or off.
    SetSymmetry,
    /// A centre edge was made a fold, a seam or an opening.
    SetCentre,
    /// An edge was opened (or closed again): a flare or a gathering (D51).
    SetSpread,
    /// A free edge was set to be gathered, or left flared.
    SetGathered,
    /// The closure of a seam was set, changed or taken away.
    SetClosure,
    /// The slit of a seam was set, changed or taken away.
    SetSlit,
    /// The pocket in a seam was put or taken away.
    SetPocket,
    /// The waistband of a border was set, changed or taken away.
    SetBand,
    /// The facing of a border was set or taken away.
    SetFacing,
    /// The collar of a neckline was put, with the buttons it needs, or taken away.
    SetCollar,
    /// A neckline went back to a strip cut on the bias: what finished it was taken away.
    SetBias,
    /// The cuff of a sleeve was set, changed or taken away.
    SetCuff,
    /// The elastic of a border was set, changed or taken away.
    SetElastic,
    /// The flounce was set, changed or taken away.
    SetFlounce,
    /// A whole document was opened in place of the current one.
    LoadDocument,
    /// The garment of an accepted sketch took the place of the document (M6-T06): its lines,
    /// pieces and settings on the body of the user.
    DrawGarment,
}

impl Document {
    /// Applies `edit`. Validation happens before any change, so on error the document is
    /// untouched.
    ///
    /// Returns `Ok(None)` if the edit has no effect (the value is already set).
    ///
    /// # Errors
    /// [`EditError`] if the edit carries an invalid value or does not fit the document. For
    /// line edits the payload is checked before the ids:
    /// - `AddNode`: `OutOfRange` (id), `NotFinite` / `InvalidAnchor`, `IdInUse`;
    /// - `RemoveNode`: `UnknownId`, `IdInUse` (a curve uses the node);
    /// - `MoveNode`: `NotFinite` / `InvalidAnchor`, `UnknownId`;
    /// - `AddCurve`: `OutOfRange` (id), `InvalidCurve` (shape), `IdInUse`, `UnknownId` (a
    ///   node), `InvalidCurve` (a segment shared with another curve);
    /// - `RemoveCurve`, `SetCurveKind`: `UnknownId`;
    /// - `SetCurveNodes`: `InvalidCurve` (shape), `UnknownId` (the curve, then a node), no
    ///   effect if the list is unchanged, `InvalidCurve` (a segment shared with another curve);
    /// - `AddPiece`: `OutOfRange` (id), `NotFinite` / `InvalidAnchor`, `InvalidName`, `IdInUse`;
    /// - `RemovePiece`: `UnknownId`;
    /// - `SetPieceName`: `InvalidName`, `UnknownId`, no effect if the name is unchanged;
    /// - `SetForm`: `NotFinite`, `OutOfRange` ([`validate_form`](doc::validate_form));
    /// - `SetEase`: `NotFinite`, `OutOfRange` ([`validate_ease`](doc::validate_ease));
    /// - `SetFabric`: no effect if unchanged;
    /// - `SetPieceCopies`: `UnknownId`, no effect if unchanged;
    /// - `SetEdgeAllowance`: `NotFinite` / `OutOfRange`, `UnknownId` (the piece, then the
    ///   line; a centre is a line while the mirror is on), no effect if unchanged (`Some(10)`
    ///   is `None`);
    /// - `SetCurveDrop`: `NotFinite` / `OutOfRange`, `UnknownId`, no effect if unchanged;
    /// - `SetSymmetry`: no effect if unchanged;
    /// - `SetEdgeCentre`: `OutOfRange` (the line is not a centre), `UnknownId` (the piece, then
    ///   the mirror off: no centre), no effect if unchanged (the fold on the centre front is
    ///   `None`);
    /// - `SetEdgeSpread`: `NotFinite` / `OutOfRange` (outside `[1, 6]`), `UnknownId` (the
    ///   piece, then the line; a centre always), no effect if unchanged (`Some(1)` is `None`);
    /// - `SetEdgeGathered`: `UnknownId` (the piece, then the line; a centre always), no effect
    ///   if unchanged;
    /// - `SetHemFan`: `NotFinite` / `OutOfRange` (outside `(0, 360]`), `UnknownId` (the line; a
    ///   centre always), no effect if unchanged;
    /// - `SetClosure`: `NotFinite` / `OutOfRange` (0 or below), `UnknownId` (the line; a centre
    ///   is a line while the mirror is on), no effect if unchanged;
    /// - `SetSlit`: as `SetClosure`;
    /// - `SetPocket`: as `SetClosure`, outside `[120, 200]`;
    /// - `SetBand`: `NotFinite` / `OutOfRange` (outside `[20, 80]`), `UnknownId` (the line; a
    ///   centre always), no effect if unchanged;
    /// - `SetFacing`: as `SetBand`, outside `[30, 80]`;
    /// - `SetCollar`: as `SetBand`, outside `[40, 60]`;
    /// - `SetCuff`: as `SetBand`, outside `[30, 100]`;
    /// - `SetElastic`: as `SetBand`, outside `[10, 50]`;
    /// - `SetFlounce`: `NotFinite` / `OutOfRange` (a value outside its limits, or an id that is no
    ///   line), no effect if unchanged. Never `UnknownId`.
    #[inline]
    pub fn apply(&mut self, edit: &Edit) -> Result<Option<Applied>, EditError> {
        // Measurement drags are the hot path of the bus: they stay inline, line and piece
        // edits go through a separate function (benchmark `core/edit_merged`).
        match *edit {
            Edit::SetMeasurement { key, value_mm } => self.set_measurement(key, value_mm),
            _ => self.apply_source_edit(edit),
        }
    }

    /// The line and piece edits of [`Document::apply`].
    #[inline(never)]
    fn apply_source_edit(&mut self, edit: &Edit) -> Result<Option<Applied>, EditError> {
        let lines = &mut self.lines;
        let pieces = &mut self.pieces;
        let (inverse, dirty) = match *edit {
            Edit::SetMeasurement { key, value_mm } => return self.set_measurement(key, value_mm),
            Edit::SetForm { amount } => return self.set_form(amount),
            Edit::SetEase { mm } => return self.set_ease(mm),
            Edit::SetFabric { fabric } => return Ok(self.set_fabric(fabric)),
            Edit::AddNode { id, at } => (lines.add_node(id, at), Dirty::LINES),
            Edit::RemoveNode { id } => (lines.remove_node(id), Dirty::LINES),
            Edit::MoveNode { id, at } => (lines.move_node(id, at), Dirty::LINES),
            Edit::AddCurve {
                id,
                kind,
                ref nodes,
            } => (lines.add_curve(id, kind, nodes), Dirty::LINES),
            Edit::RemoveCurve { id } => (lines.remove_curve(id), Dirty::LINES),
            Edit::SetCurveNodes { id, ref nodes } => {
                (lines.set_curve_nodes(id, nodes), Dirty::LINES)
            }
            Edit::SetCurveKind { id, kind } => (lines.set_curve_kind(id, kind), Dirty::LINES),
            Edit::AddPiece { id, seed, ref name } => (pieces.add(id, seed, name), Dirty::PIECES),
            Edit::RemovePiece { id } => (pieces.remove(id), Dirty::PIECES),
            Edit::SetPieceName { id, ref name } => (pieces.set_name(id, name), Dirty::PIECES),
            Edit::SetPieceCopies { id, copies } => {
                if pieces.index(id).is_none() {
                    return Err(EditError::UnknownId);
                }
                (Ok(self.mirrored.set(id, copies)), Dirty::PIECES)
            }
            Edit::SetEdgeAllowance { edge, mm } => {
                (self.set_edge_allowance(edge, mm), Dirty::EDGES)
            }
            Edit::SetCurveDrop { curve, mm } => (self.set_curve_drop(curve, mm), Dirty::EDGES),
            Edit::SetSymmetry { on } => {
                let old = std::mem::replace(&mut self.symmetry, on);
                (
                    Ok((old != on).then_some(Edit::SetSymmetry { on: old })),
                    Dirty::SYMMETRY,
                )
            }
            Edit::SetEdgeCentre { edge, kind } => (self.set_edge_centre(edge, kind), Dirty::EDGES),
            Edit::SetEdgeSpread { edge, ratio } => {
                (self.set_edge_spread(edge, ratio), Dirty::EDGES)
            }
            Edit::SetEdgeGathered { edge, on } => (self.set_edge_gathered(edge, on), Dirty::EDGES),
            Edit::SetHemFan { curve, deg } => (self.set_hem_fan(curve, deg), Dirty::EDGES),
            Edit::SetClosure { curve, closure } => (self.set_closure(curve, closure), Dirty::EDGES),
            Edit::SetSlit { curve, slit } => (self.set_slit(curve, slit), Dirty::EDGES),
            Edit::SetPocket { curve, pocket } => (self.set_pocket(curve, pocket), Dirty::EDGES),
            Edit::SetBand { curve, mm } => (self.set_band(curve, mm), Dirty::EDGES),
            Edit::SetFacing { curve, mm } => (self.set_facing(curve, mm), Dirty::EDGES),
            Edit::SetCollar { curve, mm } => (self.set_collar(curve, mm), Dirty::EDGES),
            Edit::SetCuff { curve, mm } => (self.set_cuff(curve, mm), Dirty::EDGES),
            Edit::SetElastic { curve, mm } => (self.set_elastic(curve, mm), Dirty::EDGES),
            Edit::SetFlounce { curve, flounce } => (self.set_flounce(curve, flounce), Dirty::EDGES),
            Edit::ReplaceDocument { ref doc } => {
                if **doc == *self {
                    return Ok(None);
                }
                let old = std::mem::replace(self, Document::clone(doc));
                let inverse = Edit::ReplaceDocument { doc: Box::new(old) };
                return Ok(Some(Applied {
                    inverse,
                    dirty: Dirty::ALL,
                }));
            }
        };
        Ok(inverse?.map(|inverse| Applied { inverse, dirty }))
    }

    #[inline]
    fn set_measurement(
        &mut self,
        key: Measurement,
        value_mm: f64,
    ) -> Result<Option<Applied>, EditError> {
        doc::validate(key, value_mm)?;
        let measurements = &mut self.avatar.measurements;
        let old = measurements.get(key);
        #[expect(clippy::float_cmp, reason = "no effect means exactly the same value")]
        if old == value_mm {
            return Ok(None);
        }
        measurements.set_unchecked(key, value_mm);
        Ok(Some(Applied {
            inverse: Edit::SetMeasurement { key, value_mm: old },
            dirty: Dirty::AVATAR,
        }))
    }

    /// Value, then the piece, then the line (the order of [`Document::apply`]).
    fn set_edge_allowance(
        &mut self,
        edge: EdgeKey,
        mm: Option<f64>,
    ) -> Result<Option<Edit>, EditError> {
        if let Some(mm) = mm {
            validate_allowance(mm)?;
        }
        if self.pieces.index(edge.piece).is_none() || !self.has_line(edge.curve) {
            return Err(EditError::UnknownId);
        }
        self.edges.set_allowance(edge, mm)
    }

    /// The line, then the piece, then the centre (the order of [`Document::apply`]).
    fn set_edge_centre(
        &mut self,
        edge: EdgeKey,
        kind: Option<CentreKind>,
    ) -> Result<Option<Edit>, EditError> {
        if !edge.curve.is_centre() {
            return Err(EditError::OutOfRange);
        }
        let kind = kind.map(CentreKind::validated).transpose()?;
        if self.pieces.index(edge.piece).is_none() || !self.symmetry {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_centre(edge, kind))
    }

    /// Value, then the piece, then the line: a line of the user, never a centre (D51).
    fn set_edge_spread(
        &mut self,
        edge: EdgeKey,
        ratio: Option<f64>,
    ) -> Result<Option<Edit>, EditError> {
        if let Some(ratio) = ratio {
            validate_spread(ratio)?;
        }
        self.check_user_edge(edge)?;
        self.edges.set_spread(edge, ratio)
    }

    /// The piece, then the line: a line of the user, never a centre (D51).
    fn set_edge_gathered(&mut self, edge: EdgeKey, on: bool) -> Result<Option<Edit>, EditError> {
        self.check_user_edge(edge)?;
        Ok(self.edges.set_gathered(edge, on))
    }

    /// `UnknownId` unless the piece of `edge` exists and its line is a line of the user.
    fn check_user_edge(&self, edge: EdgeKey) -> Result<(), EditError> {
        if self.pieces.index(edge.piece).is_none() || self.lines.curve(edge.curve).is_none() {
            return Err(EditError::UnknownId);
        }
        Ok(())
    }

    /// `true` if `curve` is a line of the document: one of the user, or a centre of the body
    /// while the mirror is on (D48).
    pub(crate) fn has_line(&self, curve: CurveId) -> bool {
        if curve.is_centre() {
            self.symmetry
        } else {
            self.lines.curve(curve).is_some()
        }
    }

    fn set_curve_drop(&mut self, curve: CurveId, mm: f64) -> Result<Option<Edit>, EditError> {
        validate_drop(mm)?;
        if self.lines.curve(curve).is_none() {
            return Err(EditError::UnknownId);
        }
        self.edges.set_drop(curve, mm)
    }

    /// Value, then the line: a line of the user, never a centre (D59).
    fn set_hem_fan(&mut self, curve: CurveId, deg: Option<f64>) -> Result<Option<Edit>, EditError> {
        if let Some(deg) = deg {
            validate_fan(deg)?;
        }
        if self.lines.curve(curve).is_none() {
            return Err(EditError::UnknownId);
        }
        self.edges.set_fan(curve, deg)
    }

    /// Value, then the line: one of the user, or a centre while the mirror is on.
    fn set_closure(
        &mut self,
        curve: CurveId,
        closure: Option<Closure>,
    ) -> Result<Option<Edit>, EditError> {
        if let Some(closure) = closure {
            validate_closure(closure)?;
        }
        if !self.has_line(curve) {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_closure(curve, closure))
    }

    /// As [`Document::set_closure`].
    fn set_slit(&mut self, curve: CurveId, slit: Option<Slit>) -> Result<Option<Edit>, EditError> {
        if let Some(slit) = slit {
            validate_slit(slit)?;
        }
        if !self.has_line(curve) {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_slit(curve, slit))
    }

    /// As [`Document::set_closure`].
    fn set_pocket(
        &mut self,
        curve: CurveId,
        pocket: Option<Pocket>,
    ) -> Result<Option<Edit>, EditError> {
        if let Some(pocket) = pocket {
            validate_pocket(pocket)?;
        }
        if !self.has_line(curve) {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_pocket(curve, pocket))
    }

    /// Value, then the line, one of the user.
    fn set_band(&mut self, curve: CurveId, mm: Option<f64>) -> Result<Option<Edit>, EditError> {
        if let Some(mm) = mm {
            validate_band(mm)?;
        }
        if self.lines.curve(curve).is_none() {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_band(curve, mm))
    }

    /// As [`Document::set_band`].
    fn set_facing(&mut self, curve: CurveId, mm: Option<f64>) -> Result<Option<Edit>, EditError> {
        if let Some(mm) = mm {
            validate_facing(mm)?;
        }
        if self.lines.curve(curve).is_none() {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_facing(curve, mm))
    }

    /// As [`Document::set_band`].
    fn set_collar(&mut self, curve: CurveId, mm: Option<f64>) -> Result<Option<Edit>, EditError> {
        if let Some(mm) = mm {
            validate_collar(mm)?;
        }
        if self.lines.curve(curve).is_none() {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_collar(curve, mm))
    }

    /// As [`Document::set_band`].
    fn set_cuff(&mut self, curve: CurveId, mm: Option<f64>) -> Result<Option<Edit>, EditError> {
        if let Some(mm) = mm {
            validate_cuff(mm)?;
        }
        if self.lines.curve(curve).is_none() {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_cuff(curve, mm))
    }

    /// As [`Document::set_band`].
    fn set_elastic(&mut self, curve: CurveId, mm: Option<f64>) -> Result<Option<Edit>, EditError> {
        if let Some(mm) = mm {
            validate_elastic(mm)?;
        }
        if self.lines.curve(curve).is_none() {
            return Err(EditError::UnknownId);
        }
        Ok(self.edges.set_elastic(curve, mm))
    }

    /// The value, then the id: see [`Edit::SetFlounce`] for why the line may be gone.
    fn set_flounce(
        &mut self,
        curve: CurveId,
        flounce: Option<FlounceSpec>,
    ) -> Result<Option<Edit>, EditError> {
        if let Some(spec) = flounce {
            validate_flounce(spec)?;
            validate_line(curve)?;
        }
        Ok(self.edges.set_flounce(curve, flounce))
    }

    /// The ease is a property of the body's working surface: it marks the avatar, as the form
    /// does, and everything on the body follows its revision.
    fn set_ease(&mut self, mm: f32) -> Result<Option<Applied>, EditError> {
        let mm = doc::validate_ease(mm)?;
        let old = self.fit.ease_mm;
        if old.to_bits() == mm.to_bits() {
            return Ok(None);
        }
        self.fit.ease_mm = mm;
        Ok(Some(Applied {
            inverse: Edit::SetEase { mm: old },
            dirty: Dirty::AVATAR,
        }))
    }

    /// The fabric is a property of the garment on the body alone: the cut, the pattern and
    /// the body do not depend on it.
    fn set_fabric(&mut self, fabric: FabricPreset) -> Option<Applied> {
        let old = self.fabric;
        if old == fabric {
            return None;
        }
        self.fabric = fabric;
        Some(Applied {
            inverse: Edit::SetFabric { fabric: old },
            dirty: Dirty::FABRIC,
        })
    }

    fn set_form(&mut self, amount: f32) -> Result<Option<Applied>, EditError> {
        let amount = doc::validate_form(amount)?;
        let old = self.avatar.form;
        if old.to_bits() == amount.to_bits() {
            return Ok(None);
        }
        self.avatar.form = amount;
        Ok(Some(Applied {
            inverse: Edit::SetForm { amount: old },
            dirty: Dirty::AVATAR,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(key: Measurement, value_mm: f64) -> Edit {
        Edit::SetMeasurement { key, value_mm }
    }

    #[test]
    fn apply_returns_inverse_that_restores() {
        let mut doc = Document::default();
        let before = doc.clone();
        let applied = doc.apply(&set(Measurement::Waist, 750.0)).unwrap().unwrap();
        assert_eq!(doc.avatar.measurements.get(Measurement::Waist), 750.0);
        assert_eq!(applied.dirty, Dirty::AVATAR);
        let initial = Measurement::Waist.spec().initial_mm;
        assert_eq!(applied.inverse, set(Measurement::Waist, initial));
        doc.apply(&applied.inverse).unwrap().unwrap();
        assert_eq!(doc, before);
    }

    #[test]
    fn apply_without_effect_returns_none() {
        let mut doc = Document::default();
        let initial = Measurement::Hips.spec().initial_mm;
        assert_eq!(doc.apply(&set(Measurement::Hips, initial)), Ok(None));
        assert_eq!(doc, Document::default());
    }

    #[test]
    fn apply_rejects_invalid_values_without_changes() {
        let mut doc = Document::default();
        let spec = Measurement::Bust.spec();
        let cases = [
            (spec.max_mm + 1.0, EditError::OutOfRange),
            (spec.min_mm - 0.001, EditError::OutOfRange),
            (f64::NAN, EditError::NotFinite),
            (f64::INFINITY, EditError::NotFinite),
            (f64::NEG_INFINITY, EditError::NotFinite),
        ];
        for (value, err) in cases {
            assert_eq!(doc.apply(&set(Measurement::Bust, value)), Err(err));
            assert_eq!(doc, Document::default());
        }
        // Bounds are inclusive.
        assert!(doc.apply(&set(Measurement::Bust, spec.max_mm)).is_ok());
        assert!(doc.apply(&set(Measurement::Bust, spec.min_mm)).is_ok());
    }

    /// `SetForm` gives back the exact previous form, marks the avatar, does nothing on the
    /// same value, and rejects a value outside `[0, 1]` without touching the document.
    #[test]
    fn set_form_returns_its_exact_inverse() {
        let mut doc = Document::default();
        let before = doc.clone();
        let applied = doc.apply(&Edit::SetForm { amount: 0.0 }).unwrap().unwrap();
        assert_eq!(doc.avatar.form.to_bits(), 0.0_f32.to_bits());
        assert_eq!(applied.dirty, Dirty::AVATAR);
        assert_eq!(applied.inverse, Edit::SetForm { amount: 1.0 });
        assert_eq!(applied.inverse.label(), EditLabel::SetForm);
        // `-0.0` is the same form as `0.0`: no effect.
        assert_eq!(doc.apply(&Edit::SetForm { amount: -0.0 }), Ok(None));
        doc.apply(&applied.inverse).unwrap().unwrap();
        assert_eq!(doc, before);
        assert_eq!(doc.apply(&Edit::SetForm { amount: 1.0 }), Ok(None));
        let cases = [
            (1.000_001, EditError::OutOfRange),
            (-0.001, EditError::OutOfRange),
            (f32::NAN, EditError::NotFinite),
            (f32::INFINITY, EditError::NotFinite),
            (f32::NEG_INFINITY, EditError::NotFinite),
        ];
        for (amount, err) in cases {
            assert_eq!(doc.apply(&Edit::SetForm { amount }), Err(err));
            assert_eq!(doc, before);
        }
    }

    /// `SetEase` gives back the exact previous ease, marks the avatar (the working surface is
    /// the body's), merges by its own key, does nothing on the same value, and rejects a
    /// value outside `[0, 20]` without touching the document.
    #[test]
    fn set_ease_returns_its_exact_inverse() {
        let mut doc = Document::default();
        let before = doc.clone();
        let applied = doc.apply(&Edit::SetEase { mm: 12.5 }).unwrap().unwrap();
        assert_eq!(doc.fit.ease_mm, 12.5);
        assert_eq!(applied.dirty, Dirty::AVATAR);
        assert_eq!(applied.inverse, Edit::SetEase { mm: 0.0 });
        assert_eq!(applied.inverse.label(), EditLabel::SetEase);
        assert_eq!(applied.inverse.merge_key(), Some(MergeKey::Ease));
        assert_ne!(
            Edit::SetEase { mm: 1.0 }.merge_key(),
            Edit::SetForm { amount: 1.0 }.merge_key()
        );
        assert_eq!(doc.apply(&Edit::SetEase { mm: 12.5 }), Ok(None));
        doc.apply(&applied.inverse).unwrap().unwrap();
        assert_eq!(doc, before);
        // `-0.0` is no ease, as `0.0`: no effect, and one bit pattern in the document.
        assert_eq!(doc.apply(&Edit::SetEase { mm: -0.0 }), Ok(None));
        assert_eq!(doc.fit.ease_mm.to_bits(), 0);
        assert!(doc.apply(&Edit::SetEase { mm: 20.0 }).unwrap().is_some());
        let cases = [
            (20.001, EditError::OutOfRange),
            (35.0, EditError::OutOfRange),
            (-0.001, EditError::OutOfRange),
            (f32::NAN, EditError::NotFinite),
            (f32::INFINITY, EditError::NotFinite),
            (f32::NEG_INFINITY, EditError::NotFinite),
        ];
        for (mm, err) in cases {
            assert_eq!(doc.apply(&Edit::SetEase { mm }), Err(err));
            assert_eq!(doc.fit.ease_mm, 20.0);
        }
    }

    #[test]
    fn set_ease_json_shape() {
        let edit = Edit::SetEase { mm: 10.0 };
        let json = serde_json::to_string(&edit).unwrap();
        assert_eq!(json, r#"{"type":"setEase","mm":10.0}"#);
        assert_eq!(serde_json::from_str::<Edit>(&json).unwrap(), edit);
        assert_eq!(
            serde_json::to_string(&edit.label()).unwrap(),
            r#"{"type":"setEase"}"#
        );
        for bad in [
            r#"{"type":"setEase"}"#,
            r#"{"type":"setEase","mm":null}"#,
            r#"{"type":"setEase","mm":"10"}"#,
            r#"{"type":"setEase","mm":10,"extra":0}"#,
            r#"{"type":"setEase","easeMm":10}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
    }

    /// `SetFabric` (M4-T22) gives back the exact previous fabric, marks the fabric alone
    /// (not the avatar: the body does not depend on it), never merges, and has no effect on
    /// the fabric there is.
    #[test]
    fn set_fabric_returns_its_exact_inverse() {
        let mut doc = Document::default();
        assert_eq!(doc.fabric, FabricPreset::Tela);
        let applied = doc
            .apply(&Edit::SetFabric {
                fabric: FabricPreset::Seta,
            })
            .unwrap()
            .unwrap();
        assert_eq!(doc.fabric, FabricPreset::Seta);
        assert_eq!(applied.dirty, Dirty::FABRIC);
        assert!(!Dirty::FABRIC.contains(Dirty::AVATAR) && Dirty::ALL.contains(Dirty::FABRIC));
        assert_eq!(
            applied.inverse,
            Edit::SetFabric {
                fabric: FabricPreset::Tela
            }
        );
        assert_eq!(applied.inverse.label(), EditLabel::SetFabric);
        assert_eq!(applied.inverse.merge_key(), None);
        assert_eq!(
            doc.apply(&Edit::SetFabric {
                fabric: FabricPreset::Seta
            }),
            Ok(None)
        );
        doc.apply(&applied.inverse).unwrap().unwrap();
        assert_eq!(doc, Document::default());
    }

    #[test]
    fn set_fabric_json_shape() {
        let edit = Edit::SetFabric {
            fabric: FabricPreset::Jersey,
        };
        let json = serde_json::to_string(&edit).unwrap();
        assert_eq!(json, r#"{"type":"setFabric","fabric":"jersey"}"#);
        assert_eq!(serde_json::from_str::<Edit>(&json).unwrap(), edit);
        assert_eq!(
            serde_json::to_string(&edit.label()).unwrap(),
            r#"{"type":"setFabric"}"#
        );
        for bad in [
            r#"{"type":"setFabric"}"#,
            r#"{"type":"setFabric","fabric":null}"#,
            r#"{"type":"setFabric","fabric":"Jersey"}"#,
            r#"{"type":"setFabric","fabric":"cotone"}"#,
            r#"{"type":"setFabric","fabric":2}"#,
            r#"{"type":"setFabric","fabric":"seta","extra":0}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn dirty_bit_ops() {
        assert!(Dirty::NONE.is_empty());
        assert!(!Dirty::AVATAR.is_empty());
        let mut d = Dirty::NONE;
        d |= Dirty::AVATAR;
        assert!(d.contains(Dirty::AVATAR));
        assert!(Dirty::ALL.contains(Dirty::AVATAR));
        assert_eq!(Dirty::ALL.bits().count_ones(), DirtyBit::Count as u32);
        assert_eq!(Dirty::NONE | Dirty::AVATAR, Dirty::AVATAR);
    }

    #[test]
    fn edit_json_shape() {
        let json = serde_json::to_string(&set(Measurement::ArmLength, 610.5)).unwrap();
        assert_eq!(
            json,
            r#"{"type":"setMeasurement","key":"armLength","valueMm":610.5}"#
        );
        let back: Edit = serde_json::from_str(&json).unwrap();
        assert_eq!(back, set(Measurement::ArmLength, 610.5));
    }

    #[test]
    fn set_form_json_shape() {
        let edit = Edit::SetForm { amount: 0.5 };
        let json = serde_json::to_string(&edit).unwrap();
        assert_eq!(json, r#"{"type":"setForm","amount":0.5}"#);
        assert_eq!(serde_json::from_str::<Edit>(&json).unwrap(), edit);
        assert_eq!(
            serde_json::to_string(&edit.label()).unwrap(),
            r#"{"type":"setForm"}"#
        );
        for bad in [
            r#"{"type":"setForm"}"#,
            r#"{"type":"setForm","amount":null}"#,
            r#"{"type":"setForm","amount":"1"}"#,
            r#"{"type":"setForm","amount":1,"extra":0}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn edit_json_rejects_unknown_fields_and_null() {
        let unknown = r#"{"type":"setMeasurement","key":"waist","valueMm":700,"extra":1}"#;
        assert!(serde_json::from_str::<Edit>(unknown).is_err());
        let null = r#"{"type":"setMeasurement","key":"waist","valueMm":null}"#;
        assert!(serde_json::from_str::<Edit>(null).is_err());
        let snake = r#"{"type":"setMeasurement","key":"waist","value_mm":700}"#;
        assert!(serde_json::from_str::<Edit>(snake).is_err());
    }

    #[test]
    fn label_json_shape() {
        let label = set(Measurement::Rise, 300.0).label();
        assert_eq!(
            serde_json::to_string(&label).unwrap(),
            r#"{"type":"setMeasurement","key":"rise"}"#
        );
    }

    #[test]
    fn gesture_id_is_a_plain_number() {
        assert_eq!(serde_json::to_string(&GestureId(7)).unwrap(), "7");
    }

    fn anchor(face: u32) -> Anchor {
        Anchor {
            face,
            u: 0.25,
            v: 0.5,
        }
    }

    #[test]
    fn line_edits_json_shape() {
        let cases = [
            (
                Edit::AddNode {
                    id: NodeId(1),
                    at: anchor(7),
                },
                r#"{"type":"addNode","id":1,"at":{"face":7,"u":0.25,"v":0.5}}"#,
            ),
            (
                Edit::RemoveNode { id: NodeId(1) },
                r#"{"type":"removeNode","id":1}"#,
            ),
            (
                Edit::MoveNode {
                    id: NodeId(2),
                    at: anchor(0),
                },
                r#"{"type":"moveNode","id":2,"at":{"face":0,"u":0.25,"v":0.5}}"#,
            ),
            (
                Edit::AddCurve {
                    id: CurveId(3),
                    kind: CurveKind::Spline,
                    nodes: vec![NodeId(1), NodeId(2)],
                },
                r#"{"type":"addCurve","id":3,"kind":"spline","nodes":[1,2]}"#,
            ),
            (
                Edit::RemoveCurve { id: CurveId(3) },
                r#"{"type":"removeCurve","id":3}"#,
            ),
            (
                Edit::SetCurveNodes {
                    id: CurveId(3),
                    nodes: vec![NodeId(2), NodeId(1)],
                },
                r#"{"type":"setCurveNodes","id":3,"nodes":[2,1]}"#,
            ),
            (
                Edit::SetCurveKind {
                    id: CurveId(3),
                    kind: CurveKind::Geodesic,
                },
                r#"{"type":"setCurveKind","id":3,"kind":"geodesic"}"#,
            ),
        ];
        for (edit, json) in cases {
            assert_eq!(serde_json::to_string(&edit).unwrap(), json);
            assert_eq!(serde_json::from_str::<Edit>(json).unwrap(), edit);
        }
        for bad in [
            r#"{"type":"addNode","id":1,"at":{"face":7,"u":0.25,"v":0.5,"w":0}}"#,
            r#"{"type":"addNode","id":-1,"at":{"face":7,"u":0.25,"v":0.5}}"#,
            r#"{"type":"addNode","id":1,"at":{"face":7,"u":null,"v":0.5}}"#,
            r#"{"type":"removeNode","id":1,"extra":0}"#,
            r#"{"type":"addCurve","id":3,"kind":"straight","nodes":[1,2]}"#,
            r#"{"type":"setCurveNodes","id":3,"nodes":[2,1.5]}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn piece_edits_json_shape() {
        let cases = [
            (
                Edit::AddPiece {
                    id: PieceId(2),
                    seed: anchor(7),
                    name: "Davanti".to_owned().into(),
                },
                r#"{"type":"addPiece","id":2,"seed":{"face":7,"u":0.25,"v":0.5},"name":"Davanti"}"#,
            ),
            (
                Edit::RemovePiece { id: PieceId(2) },
                r#"{"type":"removePiece","id":2}"#,
            ),
            (
                Edit::SetPieceName {
                    id: PieceId(2),
                    name: "Dietro".into(),
                },
                r#"{"type":"setPieceName","id":2,"name":"Dietro"}"#,
            ),
        ];
        for (edit, json) in &cases {
            assert_eq!(serde_json::to_string(edit).unwrap(), *json);
            assert_eq!(serde_json::from_str::<Edit>(json).unwrap(), *edit);
        }
        for bad in [
            r#"{"type":"addPiece","id":2,"seed":{"face":7,"u":0.25,"v":0.5}}"#,
            r#"{"type":"addPiece","id":2,"at":{"face":7,"u":0.25,"v":0.5},"name":""}"#,
            r#"{"type":"removePiece","id":2,"name":""}"#,
            r#"{"type":"setPieceName","id":2,"name":null}"#,
            r#"{"type":"setPieceName","id":2}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
        for (label, json) in [
            (EditLabel::AddPiece, r#"{"type":"addPiece"}"#),
            (EditLabel::RemovePiece, r#"{"type":"removePiece"}"#),
            (EditLabel::RenamePiece, r#"{"type":"renamePiece"}"#),
        ] {
            assert_eq!(serde_json::to_string(&label).unwrap(), json);
        }
        assert_eq!(cases[0].0.label(), EditLabel::AddPiece);
        assert_eq!(cases[1].0.label(), EditLabel::RemovePiece);
        assert_eq!(cases[2].0.label(), EditLabel::RenamePiece);
    }

    #[test]
    fn piece_edits_mark_pieces_dirty() {
        let mut doc = Document::default();
        let applied = doc
            .apply(&Edit::AddPiece {
                id: PieceId(1),
                seed: anchor(3),
                name: String::new().into(),
            })
            .unwrap()
            .unwrap();
        assert_eq!(applied.dirty, Dirty::PIECES);
        assert_eq!(applied.inverse, Edit::RemovePiece { id: PieceId(1) });
        assert!(Dirty::ALL.contains(Dirty::PIECES | Dirty::LINES | Dirty::AVATAR));
        assert!(doc.lines.is_empty(), "pieces do not touch the lines");
        let rename = Edit::SetPieceName {
            id: PieceId(1),
            name: String::new(),
        };
        assert_eq!(doc.apply(&rename), Ok(None));
    }

    #[test]
    fn line_labels_json_shape() {
        assert_eq!(
            serde_json::to_string(&EditLabel::DrawLine).unwrap(),
            r#"{"type":"drawLine"}"#
        );
        assert_eq!(
            serde_json::to_string(&EditLabel::ApplySize { size: 44 }).unwrap(),
            r#"{"type":"applySize","size":44}"#
        );
    }

    #[test]
    fn line_edits_mark_lines_dirty_and_return_inverses() {
        let mut doc = Document::default();
        let applied = doc
            .apply(&Edit::AddNode {
                id: NodeId(4),
                at: anchor(1),
            })
            .unwrap()
            .unwrap();
        assert_eq!(applied.dirty, Dirty::LINES);
        assert_eq!(applied.inverse, Edit::RemoveNode { id: NodeId(4) });
        assert!(Dirty::ALL.contains(Dirty::LINES | Dirty::AVATAR));
        let moved = Edit::MoveNode {
            id: NodeId(4),
            at: anchor(1),
        };
        assert_eq!(doc.apply(&moved), Ok(None));
    }

    #[test]
    fn only_in_place_edits_have_merge_keys() {
        let node = NodeId(1);
        let curve = CurveId(1);
        assert_eq!(
            Edit::MoveNode {
                id: node,
                at: anchor(0)
            }
            .merge_key(),
            Some(MergeKey::NodeAnchor(node))
        );
        assert_eq!(
            Edit::SetCurveNodes {
                id: curve,
                nodes: vec![]
            }
            .merge_key(),
            Some(MergeKey::CurveNodes(curve))
        );
        assert_eq!(
            Edit::SetPieceName {
                id: PieceId(1),
                name: String::new()
            }
            .merge_key(),
            Some(MergeKey::PieceName(PieceId(1)))
        );
        assert_eq!(
            Edit::SetForm { amount: 0.0 }.merge_key(),
            Some(MergeKey::Form)
        );
        let edge = EdgeKey {
            piece: PieceId(1),
            curve,
        };
        assert_eq!(
            Edit::SetEdgeAllowance { edge, mm: None }.merge_key(),
            Some(MergeKey::Allowance(edge))
        );
        assert_eq!(
            Edit::SetCurveDrop { curve, mm: 0.0 }.merge_key(),
            Some(MergeKey::Drop(curve))
        );
        for edit in [
            Edit::AddNode {
                id: node,
                at: anchor(0),
            },
            Edit::RemoveNode { id: node },
            Edit::AddCurve {
                id: curve,
                kind: CurveKind::Spline,
                nodes: vec![],
            },
            Edit::RemoveCurve { id: curve },
            Edit::SetCurveKind {
                id: curve,
                kind: CurveKind::Spline,
            },
            Edit::AddPiece {
                id: PieceId(1),
                seed: anchor(0),
                name: String::new().into(),
            },
            Edit::RemovePiece { id: PieceId(1) },
            Edit::SetPieceCopies {
                id: PieceId(1),
                copies: Copies::One,
            },
        ] {
            assert_eq!(edit.merge_key(), None, "{edit:?}");
        }
    }

    /// A document with lines 1 and 2 and pieces 1 and 2.
    fn edges_doc() -> Document {
        let mut doc = Document::default();
        for (id, face) in [(0, 1), (1, 2), (2, 3)] {
            doc.apply(&Edit::AddNode {
                id: NodeId(id),
                at: anchor(face),
            })
            .unwrap();
        }
        for (id, nodes) in [
            (1, vec![NodeId(0), NodeId(1)]),
            (2, vec![NodeId(1), NodeId(2)]),
        ] {
            doc.apply(&Edit::AddCurve {
                id: CurveId(id),
                kind: CurveKind::Geodesic,
                nodes,
            })
            .unwrap();
        }
        for id in [1, 2] {
            doc.apply(&Edit::AddPiece {
                id: PieceId(id),
                seed: anchor(id),
                name: String::new().into(),
            })
            .unwrap();
        }
        doc
    }

    fn edge(piece: u32, curve: u32) -> EdgeKey {
        EdgeKey {
            piece: PieceId(piece),
            curve: CurveId(curve),
        }
    }

    /// Allowances and drops: exact inverses, the default stored as nothing, values checked
    /// before ids, ids checked against the pieces and the lines.
    #[test]
    fn edge_edits_return_their_exact_inverses() {
        let mut doc = edges_doc();
        let before = doc.clone();
        let set = |e, mm| Edit::SetEdgeAllowance { edge: e, mm };
        let applied = doc.apply(&set(edge(1, 2), Some(15.0))).unwrap().unwrap();
        assert_eq!(applied.dirty, Dirty::EDGES);
        assert_eq!(applied.inverse, set(edge(1, 2), None));
        assert_eq!(applied.inverse.label(), EditLabel::SetAllowance);
        assert_eq!(doc.edges.allowance(edge(1, 2)), 15.0);
        assert_eq!(doc.edges.allowance(edge(2, 2)), 10.0);
        let again = doc.apply(&set(edge(1, 2), Some(0.0))).unwrap().unwrap();
        assert_eq!(again.inverse, set(edge(1, 2), Some(15.0)));
        assert_eq!(doc.apply(&set(edge(1, 2), Some(-0.0))), Ok(None));
        assert_eq!(
            doc.edges.allowance_setting(edge(1, 2)).map(f64::to_bits),
            Some(0)
        );
        doc.apply(&again.inverse).unwrap().unwrap();
        doc.apply(&applied.inverse).unwrap().unwrap();
        assert_eq!(doc, before);
        // The default is no setting: no effect.
        assert_eq!(doc.apply(&set(edge(1, 2), Some(10.0))), Ok(None));
        assert_eq!(doc.apply(&set(edge(1, 2), None)), Ok(None));
        assert!(doc.edges.is_empty());
        for (mm, err) in [
            (Some(50.5), EditError::OutOfRange),
            (Some(-1.0), EditError::OutOfRange),
            (Some(f64::NAN), EditError::NotFinite),
            (Some(f64::INFINITY), EditError::NotFinite),
        ] {
            assert_eq!(doc.apply(&set(edge(9, 9), mm)), Err(err), "{mm:?}");
        }
        assert_eq!(
            doc.apply(&set(edge(3, 1), Some(5.0))),
            Err(EditError::UnknownId)
        );
        assert_eq!(doc.apply(&set(edge(1, 3), None)), Err(EditError::UnknownId));
        assert_eq!(doc, before);

        let drop = |curve, mm| Edit::SetCurveDrop {
            curve: CurveId(curve),
            mm,
        };
        let applied = doc.apply(&drop(2, 400.0)).unwrap().unwrap();
        assert_eq!(applied.dirty, Dirty::EDGES);
        assert_eq!(applied.inverse, drop(2, 0.0));
        assert_eq!(applied.inverse.label(), EditLabel::SetHemDrop);
        assert_eq!(doc.edges.drop(CurveId(2)), 400.0);
        assert_eq!(doc.apply(&drop(2, 400.0)), Ok(None));
        doc.apply(&applied.inverse).unwrap().unwrap();
        assert_eq!(doc, before);
        assert_eq!(doc.apply(&drop(2, 0.0)), Ok(None));
        assert_eq!(doc.apply(&drop(9, 1500.5)), Err(EditError::OutOfRange));
        assert_eq!(doc.apply(&drop(9, f64::NAN)), Err(EditError::NotFinite));
        assert_eq!(doc.apply(&drop(9, 5.0)), Err(EditError::UnknownId));

        let copies = Edit::SetPieceCopies {
            id: PieceId(2),
            copies: Copies::MirroredPair,
        };
        let applied = doc.apply(&copies).unwrap().unwrap();
        assert_eq!(applied.dirty, Dirty::PIECES);
        assert_eq!(applied.inverse.label(), EditLabel::SetCopies);
        assert_eq!(doc.apply(&copies), Ok(None));
        assert_eq!(doc.mirrored.copies(PieceId(2)), Copies::MirroredPair);
        doc.apply(&applied.inverse).unwrap().unwrap();
        assert_eq!(doc, before);
        let unknown = Edit::SetPieceCopies {
            id: PieceId(3),
            copies: Copies::One,
        };
        assert_eq!(doc.apply(&unknown), Err(EditError::UnknownId));
    }

    /// Removing a piece or a line leaves its settings, ignored; the undo finds them.
    #[test]
    fn orphaned_settings_stay_and_come_back() {
        let mut doc = edges_doc();
        doc.apply(&Edit::SetEdgeAllowance {
            edge: edge(2, 1),
            mm: Some(25.0),
        })
        .unwrap();
        doc.apply(&Edit::SetCurveDrop {
            curve: CurveId(1),
            mm: 300.0,
        })
        .unwrap();
        doc.apply(&Edit::SetPieceCopies {
            id: PieceId(2),
            copies: Copies::MirroredPair,
        })
        .unwrap();
        let with = doc.clone();
        let piece = doc
            .apply(&Edit::RemovePiece { id: PieceId(2) })
            .unwrap()
            .unwrap();
        let curve = doc
            .apply(&Edit::RemoveCurve { id: CurveId(1) })
            .unwrap()
            .unwrap();
        assert_eq!(doc.edges, with.edges, "orphans stay");
        assert_eq!(doc.mirrored, with.mirrored, "orphans stay");
        assert_eq!(doc.edges.max_piece_id(), Some(PieceId(2)));
        assert_eq!(doc.edges.max_curve_id(), Some(CurveId(1)));
        // An orphan cannot be set again until its piece and line are back.
        assert_eq!(
            doc.apply(&Edit::SetEdgeAllowance {
                edge: edge(2, 1),
                mm: None
            }),
            Err(EditError::UnknownId)
        );
        doc.apply(&curve.inverse).unwrap().unwrap();
        doc.apply(&piece.inverse).unwrap().unwrap();
        assert_eq!(doc, with);
    }

    fn centre(piece: u32, curve: CurveId) -> EdgeKey {
        EdgeKey {
            piece: PieceId(piece),
            curve,
        }
    }

    /// A centre is a line only while the mirror is on; for a centre kind the line, then the
    /// piece, then the mirror are checked; switched off, the settings of the centres stay,
    /// dormant, and come back with the mirror (M3-T11).
    #[test]
    fn the_centres_are_lines_while_the_mirror_is_on() {
        let mut doc = edges_doc();
        let back = centre(1, CurveId::CENTRE_BACK);
        let kind = |edge, kind| Edit::SetEdgeCentre { edge, kind };
        let margin = Edit::SetEdgeAllowance {
            edge: back,
            mm: Some(15.0),
        };
        for edit in [
            kind(centre(1, CurveId::CENTRE_FRONT), Some(CentreKind::Seam)),
            kind(back, None),
            margin.clone(),
        ] {
            assert_eq!(doc.apply(&edit), Err(EditError::UnknownId), "{edit:?}");
        }
        doc.apply(&Edit::SetSymmetry { on: true }).unwrap().unwrap();
        for (edit, err) in [
            (
                kind(edge(9, 1), Some(CentreKind::Seam)),
                EditError::OutOfRange,
            ),
            (kind(edge(1, CurveId::MAX.0), None), EditError::OutOfRange),
            (
                kind(centre(9, CurveId::CENTRE_BACK), None),
                EditError::UnknownId,
            ),
        ] {
            assert_eq!(doc.apply(&edit), Err(err), "{edit:?}");
        }
        doc.apply(&kind(back, Some(CentreKind::Open)))
            .unwrap()
            .unwrap();
        doc.apply(&margin).unwrap().unwrap();
        let with = doc.clone();
        let off = doc
            .apply(&Edit::SetSymmetry { on: false })
            .unwrap()
            .unwrap();
        assert_eq!(doc.edges, with.edges);
        assert_eq!(doc.apply(&kind(back, None)), Err(EditError::UnknownId));
        doc.apply(&off.inverse).unwrap().unwrap();
        assert_eq!(doc, with);
    }

    /// The mirror and the centre edges (M3-T11): exact inverses; the fold on the centre front
    /// is no setting; the copies stay as they are, dormant.
    #[test]
    fn symmetry_and_centre_edits_return_their_exact_inverses() {
        let mut doc = edges_doc();
        doc.apply(&Edit::SetPieceCopies {
            id: PieceId(1),
            copies: Copies::MirroredPair,
        })
        .unwrap();
        let before = doc.clone();
        let front = |piece| EdgeKey {
            piece: PieceId(piece),
            curve: CurveId::CENTRE_FRONT,
        };
        let back = |piece| EdgeKey {
            piece: PieceId(piece),
            curve: CurveId::CENTRE_BACK,
        };
        let centre = |edge, kind| Edit::SetEdgeCentre { edge, kind };
        assert_eq!(doc.apply(&Edit::SetSymmetry { on: false }), Ok(None));
        let on = doc.apply(&Edit::SetSymmetry { on: true }).unwrap().unwrap();
        assert_eq!(on.dirty, Dirty::SYMMETRY);
        assert_eq!(on.inverse, Edit::SetSymmetry { on: false });
        assert_eq!(on.inverse.label(), EditLabel::SetSymmetry);
        assert!(doc.symmetry);
        assert_eq!(doc.mirrored, before.mirrored, "dormant, not dropped");
        assert_eq!(doc.apply(&Edit::SetSymmetry { on: true }), Ok(None));
        let mid = doc.clone();

        let seam = doc
            .apply(&centre(back(2), Some(CentreKind::Seam)))
            .unwrap()
            .unwrap();
        assert_eq!(seam.dirty, Dirty::EDGES);
        assert_eq!(seam.inverse, centre(back(2), None));
        assert_eq!(seam.inverse.label(), EditLabel::SetCentre);
        assert_eq!(doc.edges.centre(back(2)), Some(CentreKind::Seam));
        assert_eq!(doc.edges.centre_kind(back(2), false), CentreKind::Seam);
        assert_eq!(doc.edges.centre_kind(back(1), true), CentreKind::Seam);
        assert_eq!(doc.edges.centre_kind(back(1), false), CentreKind::Fold);
        assert_eq!(doc.edges.centre_kind(front(1), true), CentreKind::Fold);
        assert_eq!(
            doc.apply(&centre(back(2), Some(CentreKind::Seam))),
            Ok(None)
        );
        let open = doc
            .apply(&centre(back(2), Some(CentreKind::Open)))
            .unwrap()
            .unwrap();
        assert_eq!(open.inverse, centre(back(2), Some(CentreKind::Seam)));
        // The fold on the centre back is a setting (the default there depends on the cut); on
        // the centre front it is the default, no setting.
        let fold = doc
            .apply(&centre(back(1), Some(CentreKind::Fold)))
            .unwrap()
            .unwrap();
        assert_eq!(doc.edges.centre(back(1)), Some(CentreKind::Fold));
        assert_eq!(
            doc.apply(&centre(front(1), Some(CentreKind::Fold))),
            Ok(None)
        );
        assert_eq!(doc.apply(&centre(front(1), None)), Ok(None));
        let front_open = doc
            .apply(&centre(front(1), Some(CentreKind::Open)))
            .unwrap()
            .unwrap();
        assert_eq!(front_open.inverse, centre(front(1), None));
        let front_fold = doc
            .apply(&centre(front(1), Some(CentreKind::Fold)))
            .unwrap()
            .unwrap();
        assert_eq!(front_fold.inverse, centre(front(1), Some(CentreKind::Open)));
        assert_eq!(doc.edges.centre(front(1)), None);
        // A margin on a centre: a line like the others while the mirror is on.
        let margin = doc
            .apply(&Edit::SetEdgeAllowance {
                edge: back(2),
                mm: Some(15.0),
            })
            .unwrap()
            .unwrap();
        assert_eq!(doc.edges.allowance(back(2)), 15.0);
        for inverse in [
            margin.inverse,
            front_fold.inverse,
            front_open.inverse,
            fold.inverse,
            open.inverse,
            seam.inverse,
        ] {
            doc.apply(&inverse).unwrap().unwrap();
        }
        assert_eq!(doc, mid);
        doc.apply(&on.inverse).unwrap().unwrap();
        assert_eq!(doc, before);
    }

    #[test]
    fn symmetry_and_centre_edits_json_shape() {
        let cases = [
            (
                Edit::SetSymmetry { on: true },
                r#"{"type":"setSymmetry","on":true}"#,
            ),
            (
                Edit::SetEdgeCentre {
                    edge: EdgeKey {
                        piece: PieceId(2),
                        curve: CurveId::CENTRE_BACK,
                    },
                    kind: Some(CentreKind::Seam),
                },
                r#"{"type":"setEdgeCentre","edge":{"piece":2,"curve":4294967294},"kind":"seam"}"#,
            ),
            (
                Edit::SetEdgeCentre {
                    edge: EdgeKey {
                        piece: PieceId(2),
                        curve: CurveId::CENTRE_FRONT,
                    },
                    kind: None,
                },
                r#"{"type":"setEdgeCentre","edge":{"piece":2,"curve":4294967293},"kind":null}"#,
            ),
        ];
        for (edit, json) in &cases {
            assert_eq!(serde_json::to_string(edit).unwrap(), *json);
            assert_eq!(serde_json::from_str::<Edit>(json).unwrap(), *edit);
            assert_eq!(edit.merge_key(), None, "a tap");
        }
        for kind in ["fold", "seam", "open"] {
            let json = format!(
                r#"{{"type":"setEdgeCentre","edge":{{"piece":2,"curve":4294967293}},"kind":"{kind}"}}"#
            );
            assert!(serde_json::from_str::<Edit>(&json).is_ok(), "{json}");
        }
        for bad in [
            r#"{"type":"setSymmetry"}"#,
            r#"{"type":"setSymmetry","on":1}"#,
            r#"{"type":"setSymmetry","on":null}"#,
            r#"{"type":"setSymmetry","on":true,"x":0}"#,
            r#"{"type":"setEdgeCentre","edge":{"piece":2,"curve":4294967293},"kind":"Fold"}"#,
            r#"{"type":"setEdgeCentre","edge":{"piece":2,"curve":4294967293},"kind":"cut"}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
        for (label, json) in [
            (EditLabel::SetSymmetry, r#"{"type":"setSymmetry"}"#),
            (EditLabel::SetCentre, r#"{"type":"setCentre"}"#),
        ] {
            assert_eq!(serde_json::to_string(&label).unwrap(), json);
        }
    }

    #[test]
    fn spread_and_gather_edits_json_shape() {
        let edge = EdgeKey {
            piece: PieceId(2),
            curve: CurveId(5),
        };
        let cases = [
            (
                Edit::SetEdgeSpread {
                    edge,
                    ratio: Some(1.5),
                },
                r#"{"type":"setEdgeSpread","edge":{"piece":2,"curve":5},"ratio":1.5}"#,
            ),
            (
                Edit::SetEdgeSpread { edge, ratio: None },
                r#"{"type":"setEdgeSpread","edge":{"piece":2,"curve":5},"ratio":null}"#,
            ),
            (
                Edit::SetEdgeGathered { edge, on: true },
                r#"{"type":"setEdgeGathered","edge":{"piece":2,"curve":5},"on":true}"#,
            ),
        ];
        for (edit, json) in &cases {
            assert_eq!(serde_json::to_string(edit).unwrap(), *json);
            assert_eq!(serde_json::from_str::<Edit>(json).unwrap(), *edit);
        }
        assert_eq!(cases[0].0.merge_key(), Some(MergeKey::Spread(edge)));
        assert_eq!(cases[2].0.merge_key(), None, "a switch");
        assert_eq!(cases[0].0.label(), EditLabel::SetSpread);
        assert_eq!(cases[2].0.label(), EditLabel::SetGathered);
        for bad in [
            r#"{"type":"setEdgeSpread","edge":{"piece":2,"curve":5},"ratio":"1.5"}"#,
            r#"{"type":"setEdgeSpread","edge":{"piece":2},"ratio":1.5}"#,
            r#"{"type":"setEdgeSpread","edge":{"piece":2,"curve":5},"ratio":1.5,"end":0}"#,
            r#"{"type":"setEdgeGathered","edge":{"piece":2,"curve":5}}"#,
            r#"{"type":"setEdgeGathered","edge":{"piece":2,"curve":5},"on":null}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
        for (label, json) in [
            (EditLabel::SetSpread, r#"{"type":"setSpread"}"#),
            (EditLabel::SetGathered, r#"{"type":"setGathered"}"#),
        ] {
            assert_eq!(serde_json::to_string(&label).unwrap(), json);
        }
    }

    /// Opening and gathering return their exact inverses, mark the edges, and do nothing on
    /// the same value; the inverse of an opening from ×1 is `Some(1.0)`.
    #[test]
    fn spread_and_gather_edits_invert_exactly() {
        let mut doc = Document::default();
        doc.apply(&Edit::AddPiece {
            id: PieceId(1),
            seed: anchor(3),
            name: String::new().into(),
        })
        .unwrap();
        doc.apply(&Edit::AddNode {
            id: NodeId(0),
            at: anchor(0),
        })
        .unwrap();
        doc.apply(&Edit::AddNode {
            id: NodeId(1),
            at: anchor(1),
        })
        .unwrap();
        doc.apply(&Edit::AddCurve {
            id: CurveId(4),
            kind: CurveKind::Geodesic,
            nodes: vec![NodeId(0), NodeId(1)],
        })
        .unwrap();
        let before = doc.clone();
        let edge = EdgeKey {
            piece: PieceId(1),
            curve: CurveId(4),
        };
        let open = doc
            .apply(&Edit::SetEdgeSpread {
                edge,
                ratio: Some(2.0),
            })
            .unwrap()
            .unwrap();
        assert_eq!(open.dirty, Dirty::EDGES);
        assert_eq!(
            open.inverse,
            Edit::SetEdgeSpread {
                edge,
                ratio: Some(1.0)
            }
        );
        assert_eq!(doc.edges.spread(edge), 2.0);
        let more = doc
            .apply(&Edit::SetEdgeSpread {
                edge,
                ratio: Some(3.0),
            })
            .unwrap()
            .unwrap();
        assert_eq!(
            more.inverse,
            Edit::SetEdgeSpread {
                edge,
                ratio: Some(2.0)
            }
        );
        let gather = doc
            .apply(&Edit::SetEdgeGathered { edge, on: true })
            .unwrap()
            .unwrap();
        assert_eq!(gather.dirty, Dirty::EDGES);
        assert_eq!(gather.inverse, Edit::SetEdgeGathered { edge, on: false });
        assert_eq!(
            doc.apply(&Edit::SetEdgeGathered { edge, on: true }),
            Ok(None)
        );
        doc.apply(&gather.inverse).unwrap().unwrap();
        doc.apply(&Edit::SetEdgeSpread { edge, ratio: None })
            .unwrap()
            .unwrap();
        assert_eq!(doc, before);
        assert_eq!(
            doc.apply(&Edit::SetEdgeSpread { edge, ratio: None }),
            Ok(None)
        );
    }

    /// The fan of a hem (D59): its JSON, its label (that of an opening), its key, and still
    /// 32 bytes.
    #[test]
    fn hem_fan_edit_json_shape() {
        assert_eq!(size_of::<Edit>(), 32);
        let curve = CurveId(5);
        let cases = [
            (
                Edit::SetHemFan {
                    curve,
                    deg: Some(90.0),
                },
                r#"{"type":"setHemFan","curve":5,"deg":90.0}"#,
            ),
            (
                Edit::SetHemFan { curve, deg: None },
                r#"{"type":"setHemFan","curve":5,"deg":null}"#,
            ),
        ];
        for (edit, json) in &cases {
            assert_eq!(serde_json::to_string(edit).unwrap(), *json);
            assert_eq!(serde_json::from_str::<Edit>(json).unwrap(), *edit);
            assert_eq!(edit.merge_key(), Some(MergeKey::Fan(curve)));
            assert_eq!(edit.label(), EditLabel::SetSpread);
        }
        for bad in [
            r#"{"type":"setHemFan","curve":5,"deg":"90"}"#,
            r#"{"type":"setHemFan","deg":90.0}"#,
            r#"{"type":"setHemFan","curve":5,"deg":90.0,"piece":1}"#,
            r#"{"type":"setHemFan","curve":{"piece":1,"curve":5},"deg":90.0}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
    }

    /// A fan returns its exact inverse (`None` from a closed hem), marks the edges, does
    /// nothing on the same value, and refuses a centre.
    #[test]
    fn hem_fan_edit_inverts_exactly() {
        let mut doc = Document::default();
        for n in 0..2 {
            doc.apply(&Edit::AddNode {
                id: NodeId(n),
                at: anchor(n),
            })
            .unwrap();
        }
        doc.apply(&Edit::AddCurve {
            id: CurveId(4),
            kind: CurveKind::Geodesic,
            nodes: vec![NodeId(0), NodeId(1)],
        })
        .unwrap();
        doc.apply(&Edit::SetSymmetry { on: true }).unwrap();
        let before = doc.clone();
        let curve = CurveId(4);
        let fan = |deg| Edit::SetHemFan { curve, deg };
        let open = doc.apply(&fan(Some(45.0))).unwrap().unwrap();
        assert_eq!(open.dirty, Dirty::EDGES);
        assert_eq!(open.inverse, fan(None));
        assert_eq!(doc.edges.fan(curve), Some(45.0));
        let more = doc.apply(&fan(Some(90.0))).unwrap().unwrap();
        assert_eq!(more.inverse, fan(Some(45.0)));
        assert_eq!(doc.apply(&fan(Some(90.0))), Ok(None));
        doc.apply(&more.inverse).unwrap().unwrap();
        doc.apply(&open.inverse).unwrap().unwrap();
        assert_eq!(doc, before);
        assert_eq!(doc.apply(&fan(None)), Ok(None));
        for centre in [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK] {
            let edit = Edit::SetHemFan {
                curve: centre,
                deg: Some(90.0),
            };
            assert_eq!(doc.apply(&edit), Err(EditError::UnknownId));
        }
        assert_eq!(doc, before);
    }

    /// A closure (M8-T08): its JSON, its label, its key; a centre takes one only while the
    /// mirror is on.
    #[test]
    fn closure_edit_json_shape_and_centres() {
        use crate::closures::{ClosureFrom, ClosureKind};
        let curve = CurveId::CENTRE_BACK;
        let set = |mm| Edit::SetClosure {
            curve,
            closure: Some(Closure {
                from: ClosureFrom::Start,
                mm,
                kind: ClosureKind::Zip,
            }),
        };
        let none = Edit::SetClosure {
            curve,
            closure: None,
        };
        for (edit, json) in [
            (
                set(Some(220.0)),
                r#"{"type":"setClosure","curve":4294967294,"closure":{"from":"start","mm":220.0,"kind":"zip"}}"#,
            ),
            (
                set(None),
                r#"{"type":"setClosure","curve":4294967294,"closure":{"from":"start","mm":null,"kind":"zip"}}"#,
            ),
            (
                none.clone(),
                r#"{"type":"setClosure","curve":4294967294,"closure":null}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&edit).unwrap(), json);
            assert_eq!(serde_json::from_str::<Edit>(json).unwrap(), edit);
            assert_eq!(edit.merge_key(), Some(MergeKey::Closure(curve)));
            assert_eq!(edit.label(), EditLabel::SetClosure);
        }
        let mut doc = Document::default();
        assert_eq!(doc.apply(&set(None)), Err(EditError::UnknownId));
        doc.apply(&Edit::SetSymmetry { on: true }).unwrap();
        let applied = doc.apply(&set(Some(220.0))).unwrap().unwrap();
        assert_eq!((applied.inverse, applied.dirty), (none, Dirty::EDGES));
        assert_eq!(doc.edges.max_curve_id(), None, "a centre is no user line");
        assert_eq!(doc.apply(&set(Some(-1.0))), Err(EditError::OutOfRange));
    }

    /// A waistband (M8-T14): its JSON, its label, its key; never on a centre.
    #[test]
    fn band_edit_json_shape_and_centres() {
        let curve = CurveId(4);
        for (mm, json) in [
            (Some(40.0), r#"{"type":"setBand","curve":4,"mm":40.0}"#),
            (None, r#"{"type":"setBand","curve":4,"mm":null}"#),
        ] {
            let edit = Edit::SetBand { curve, mm };
            assert_eq!(serde_json::to_string(&edit).unwrap(), json);
            assert_eq!(serde_json::from_str::<Edit>(json).unwrap(), edit);
            assert_eq!(edit.merge_key(), Some(MergeKey::Band(curve)));
            assert_eq!(edit.label(), EditLabel::SetBand);
        }
        let mut doc = Document {
            symmetry: true,
            ..Document::default()
        };
        for curve in [curve, CurveId::CENTRE_FRONT] {
            let edit = Edit::SetBand {
                curve,
                mm: Some(40.0),
            };
            assert_eq!(doc.apply(&edit), Err(EditError::UnknownId));
        }
        for (mm, err) in [
            (19.0, EditError::OutOfRange),
            (81.0, EditError::OutOfRange),
            (f64::NAN, EditError::NotFinite),
        ] {
            let mm = Some(mm);
            assert_eq!(doc.apply(&Edit::SetBand { curve, mm }), Err(err));
        }
    }

    #[test]
    fn edge_edits_json_shape() {
        let cases = [
            (
                Edit::SetEdgeAllowance {
                    edge: edge(2, 5),
                    mm: Some(15.0),
                },
                r#"{"type":"setEdgeAllowance","edge":{"piece":2,"curve":5},"mm":15.0}"#,
            ),
            (
                Edit::SetEdgeAllowance {
                    edge: edge(2, 5),
                    mm: None,
                },
                r#"{"type":"setEdgeAllowance","edge":{"piece":2,"curve":5},"mm":null}"#,
            ),
            (
                Edit::SetCurveDrop {
                    curve: CurveId(5),
                    mm: 400.0,
                },
                r#"{"type":"setCurveDrop","curve":5,"mm":400.0}"#,
            ),
            (
                Edit::SetPieceCopies {
                    id: PieceId(2),
                    copies: Copies::MirroredPair,
                },
                r#"{"type":"setPieceCopies","id":2,"copies":"mirroredPair"}"#,
            ),
        ];
        for (edit, json) in &cases {
            assert_eq!(serde_json::to_string(edit).unwrap(), *json);
            assert_eq!(serde_json::from_str::<Edit>(json).unwrap(), *edit);
        }
        for bad in [
            r#"{"type":"setEdgeAllowance","edge":{"piece":2},"mm":15}"#,
            r#"{"type":"setEdgeAllowance","edge":{"piece":2,"curve":5,"x":1},"mm":15}"#,
            r#"{"type":"setEdgeAllowance","edge":{"piece":2,"curve":5},"mm":"15"}"#,
            r#"{"type":"setCurveDrop","curve":5,"mm":null}"#,
            r#"{"type":"setCurveDrop","curve":5}"#,
            r#"{"type":"setPieceCopies","id":2,"copies":"two"}"#,
            r#"{"type":"setPieceCopies","id":2}"#,
        ] {
            assert!(serde_json::from_str::<Edit>(bad).is_err(), "{bad}");
        }
        for (label, json) in [
            (EditLabel::SetAllowance, r#"{"type":"setAllowance"}"#),
            (EditLabel::SetHemDrop, r#"{"type":"setHemDrop"}"#),
            (EditLabel::SetCopies, r#"{"type":"setCopies"}"#),
        ] {
            assert_eq!(serde_json::to_string(&label).unwrap(), json);
        }
    }

    #[test]
    fn ts_declarations_match_json() {
        let cfg = ts_rs::Config::new();
        let edit = Edit::decl(&cfg);
        assert!(edit.contains("\"type\": \"setMeasurement\""), "{edit}");
        assert!(edit.contains("valueMm: number"), "{edit}");
        assert!(edit.contains("\"type\": \"addCurve\""), "{edit}");
        assert!(edit.contains("\"type\": \"addPiece\""), "{edit}");
        assert!(edit.contains("name: string"), "{edit}");
        assert!(
            edit.contains("\"type\": \"setForm\", amount: number"),
            "{edit}"
        );
        assert!(edit.contains("\"type\": \"setEase\", mm: number"), "{edit}");
        assert_eq!(PieceId::inline(&cfg), "number");
        let key = Measurement::decl(&cfg);
        assert!(key.contains("\"armLength\""), "{key}");
        assert_eq!(GestureId::inline(&cfg), "number");
        assert_eq!(NodeId::inline(&cfg), "number");
        assert_eq!(CurveId::inline(&cfg), "number");
        let kind = CurveKind::decl(&cfg);
        assert!(kind.contains("\"spline\" | \"geodesic\""), "{kind}");
        for decl in [edit, key, kind, Anchor::decl(&cfg), EditLabel::decl(&cfg)] {
            assert!(!decl.contains("bigint"), "{decl}");
        }
    }
}
