//! Lines drawn on the body: nodes anchored to the surface and curves through them (D20, D21).
//!
//! This is source data: it is saved, edited only through [`Edit`](crate::Edit)s and undone.
//! The surface paths of the curves are derived and never stored here.
//!
//! Layout: structure of arrays sorted by id. Nodes are `(id, anchor)` pairs; curves are
//! `(id, kind, end)` triples whose node lists sit back to back in one array, the list of curve
//! `i` being `curve_nodes[end(i-1)..end(i)]`. Removing an element and putting it back with the
//! same id restores the arrays exactly, so two documents with the same content compare equal.
//!
//! Invariants, checked by [`Lines::check_invariants`] and enforced by every edit and by
//! deserialization:
//! - node ids and curve ids are strictly increasing and at most [`NodeId::MAX`] /
//!   [`CurveId::MAX`];
//! - every anchor is valid and canonical ([`Anchor::validated`]);
//! - every curve has a valid shape ([`check_curve_shape`]) and only references existing nodes;
//! - no two segments, of one curve or of two, join the same two nodes, in either direction
//!   (two lines drawn over each other would become two cuts on one path). Within one curve
//!   the shape rules already exclude it; across curves the edits that set a node list check it.

use serde::ser::{SerializeSeq, SerializeStruct};
use serde::{Deserialize, Serialize, Serializer};
use ts_rs::TS;

use crate::edit::{Edit, EditError};

/// Id of a line node. Assigned by the engine, monotonic and never reused in a session (D21).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct NodeId(pub u32);

impl NodeId {
    /// Largest accepted id: `MAX + 1` never overflows, so an allocator that restarts from the
    /// largest id plus one always has room.
    pub const MAX: Self = Self(u32::MAX - 1);
}

/// Id of a curve. Assigned by the engine, monotonic and never reused in a session (D21).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
pub struct CurveId(pub u32);

impl CurveId {
    /// Largest id of a line of the user. `MAX + 1` never overflows, as for [`NodeId::MAX`];
    /// the two ids above it, below `u32::MAX` (a "none" in some scene tables), are the
    /// centres of the body ([`CurveId::CENTRE_FRONT`], [`CurveId::CENTRE_BACK`]).
    pub const MAX: Self = Self(u32::MAX - 3);
    /// The centre front of the body (D49): the part of the middle line in front, an implicit
    /// line of the cut while the mirror is on (D48). Reserved: never the id of a line of the
    /// user (`AddCurve` and the reading of a document refuse it, the engine never hands it
    /// out); the settings of the edges name it as any line, `EdgeKey { piece, curve:
    /// CENTRE_FRONT }`.
    pub const CENTRE_FRONT: Self = Self(u32::MAX - 2);
    /// The centre back of the body (D49), as [`CurveId::CENTRE_FRONT`].
    pub const CENTRE_BACK: Self = Self(u32::MAX - 1);

    /// `true` for [`CurveId::CENTRE_FRONT`] and [`CurveId::CENTRE_BACK`].
    pub const fn is_centre(self) -> bool {
        self.0 == Self::CENTRE_FRONT.0 || self.0 == Self::CENTRE_BACK.0
    }
}

/// A point on the body: face of the base topology and barycentric coordinates
/// `p = (1 − u − v)·v0 + u·v1 + v·v2` (D16). The same for every size, because barycentric
/// coordinates are invariant under affine deformations of the face.
///
/// Valid: `u` and `v` finite, `u, v ≥ 0`, `u + v ≤ 1` (in `f32`). Canonical: no negative
/// zero. Whether `face` exists is checked by the engine, which knows the body (T20).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub face: u32,
    pub u: f32,
    pub v: f32,
}

impl Anchor {
    /// The canonical form of a valid anchor (`-0.0` becomes `0.0`).
    ///
    /// # Errors
    /// [`EditError::NotFinite`] if `u` or `v` is NaN or infinite, [`EditError::InvalidAnchor`]
    /// if the point is outside the triangle.
    pub fn validated(self) -> Result<Self, EditError> {
        let Self { face, u, v } = self;
        if !u.is_finite() || !v.is_finite() {
            return Err(EditError::NotFinite);
        }
        if u < 0.0 || v < 0.0 || u + v > 1.0 {
            return Err(EditError::InvalidAnchor);
        }
        // Both are `>= 0` here, so `abs` only turns `-0.0` into `0.0`.
        Ok(Self {
            face,
            u: u.abs(),
            v: v.abs(),
        })
    }

    /// `true` if the two anchors have the same bits.
    fn same_bits(self, other: Self) -> bool {
        self.face == other.face
            && self.u.to_bits() == other.u.to_bits()
            && self.v.to_bits() == other.v.to_bits()
    }
}

/// How a curve runs between its nodes (D20). Every new line starts as [`CurveKind::Spline`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum CurveKind {
    /// Soft: a smooth curve through the nodes ("Morbida").
    Spline,
    /// Taut: the shortest path on the body between consecutive nodes ("Tesa").
    Geodesic,
}

/// A curve borrowed from [`Lines`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CurveRef<'a> {
    pub id: CurveId,
    pub kind: CurveKind,
    /// At least two nodes; a closed curve repeats its first node at the end.
    pub nodes: &'a [NodeId],
}

impl CurveRef<'_> {
    /// `true` if the first and last node are the same.
    pub fn is_closed(&self) -> bool {
        is_closed(self.nodes)
    }

    /// Number of distinct nodes (the closing repetition counts once).
    pub fn distinct_nodes(&self) -> usize {
        self.nodes.len() - usize::from(self.is_closed())
    }

    /// Number of segments between consecutive nodes.
    pub fn segment_count(&self) -> usize {
        self.nodes.len() - 1
    }
}

/// Why a [`Lines`] value breaks an invariant. Reported by [`Lines::check_invariants`] and by
/// deserialization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LinesError {
    #[error("node ids must be strictly increasing; node {id} breaks the order")]
    NodeOrder { id: u32 },
    #[error("curve ids must be strictly increasing; curve {id} breaks the order")]
    CurveOrder { id: u32 },
    #[error("node {id}: {error}")]
    Node { id: u32, error: EditError },
    #[error("curve {id}: {error}")]
    Curve { id: u32, error: EditError },
    #[error("inconsistent internal layout")]
    Layout,
}

/// Nodes and curves of a document. See the module documentation for layout and invariants.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(try_from = "LinesRepr")]
pub struct Lines {
    node_ids: Vec<NodeId>,
    node_anchors: Vec<Anchor>,
    curve_ids: Vec<CurveId>,
    curve_kinds: Vec<CurveKind>,
    /// Exclusive end in `curve_nodes` of the node list of each curve.
    curve_ends: Vec<u32>,
    curve_nodes: Vec<NodeId>,
}

/// `true` if the list starts and ends with the same node.
fn is_closed(nodes: &[NodeId]) -> bool {
    nodes.len() >= 2 && nodes.first() == nodes.last()
}

/// Up to this many distinct nodes, duplicates are found by comparing pairs, without allocating.
const PAIRWISE_LIMIT: usize = 64;

/// Checks the shape of a node list, without looking at which nodes exist.
///
/// A valid list has at least two nodes, and no node appears twice, except that a closed curve
/// ends with its first node and then has at least three distinct nodes (D20). This also rules
/// out a node repeated consecutively.
///
/// # Errors
/// [`EditError::InvalidCurve`] if the shape is not valid.
pub fn check_curve_shape(nodes: &[NodeId]) -> Result<(), EditError> {
    if nodes.len() < 2 {
        return Err(EditError::InvalidCurve);
    }
    let distinct = if is_closed(nodes) {
        &nodes[..nodes.len() - 1]
    } else {
        nodes
    };
    if is_closed(nodes) && distinct.len() < 3 {
        return Err(EditError::InvalidCurve);
    }
    let repeated = if distinct.len() <= PAIRWISE_LIMIT {
        distinct
            .iter()
            .enumerate()
            .any(|(i, a)| distinct[i + 1..].contains(a))
    } else {
        let mut sorted = distinct.to_vec();
        sorted.sort_unstable();
        sorted.windows(2).any(|w| w[0] == w[1])
    };
    if repeated {
        return Err(EditError::InvalidCurve);
    }
    Ok(())
}

impl Lines {
    /// `true` if there are no nodes and no curves.
    pub fn is_empty(&self) -> bool {
        self.node_ids.is_empty() && self.curve_ids.is_empty()
    }

    /// Number of nodes.
    pub fn node_count(&self) -> usize {
        self.node_ids.len()
    }

    /// Node ids, strictly increasing.
    pub fn node_ids(&self) -> &[NodeId] {
        &self.node_ids
    }

    /// Node anchors, parallel to [`Lines::node_ids`].
    pub fn node_anchors(&self) -> &[Anchor] {
        &self.node_anchors
    }

    /// Position of node `id` in [`Lines::node_ids`].
    pub fn node_index(&self, id: NodeId) -> Option<usize> {
        self.node_ids.binary_search(&id).ok()
    }

    /// Anchor of node `id`.
    pub fn node(&self, id: NodeId) -> Option<Anchor> {
        self.node_index(id).map(|i| self.node_anchors[i])
    }

    /// Largest node id, if any. An id allocator restarts from here plus one (D21).
    pub fn max_node_id(&self) -> Option<NodeId> {
        self.node_ids.last().copied()
    }

    /// `true` if some curve goes through node `id` (it is then a junction if more than one does).
    pub fn node_in_use(&self, id: NodeId) -> bool {
        self.curve_nodes.contains(&id)
    }

    /// Number of curves.
    pub fn curve_count(&self) -> usize {
        self.curve_ids.len()
    }

    /// Curve ids, strictly increasing.
    pub fn curve_ids(&self) -> &[CurveId] {
        &self.curve_ids
    }

    /// Curve kinds, parallel to [`Lines::curve_ids`].
    pub fn curve_kinds(&self) -> &[CurveKind] {
        &self.curve_kinds
    }

    /// Position of curve `id` in [`Lines::curve_ids`].
    pub fn curve_index(&self, id: CurveId) -> Option<usize> {
        self.curve_ids.binary_search(&id).ok()
    }

    /// Curve `id`.
    pub fn curve(&self, id: CurveId) -> Option<CurveRef<'_>> {
        self.curve_index(id).map(|i| self.curve_at(i))
    }

    /// Curve at position `index` of [`Lines::curve_ids`].
    ///
    /// # Panics
    /// If `index >= curve_count()`.
    pub fn curve_at(&self, index: usize) -> CurveRef<'_> {
        CurveRef {
            id: self.curve_ids[index],
            kind: self.curve_kinds[index],
            nodes: &self.curve_nodes[self.node_range(index)],
        }
    }

    /// All curves, by increasing id.
    pub fn curves(&self) -> impl ExactSizeIterator<Item = CurveRef<'_>> + '_ {
        (0..self.curve_count()).map(|i| self.curve_at(i))
    }

    /// Curves that go through node `id`, by increasing id.
    pub fn curves_using(&self, id: NodeId) -> impl Iterator<Item = CurveRef<'_>> + '_ {
        self.curves().filter(move |c| c.nodes.contains(&id))
    }

    /// Largest curve id, if any. An id allocator restarts from here plus one (D21).
    pub fn max_curve_id(&self) -> Option<CurveId> {
        self.curve_ids.last().copied()
    }

    /// Checks every invariant listed in the module documentation.
    ///
    /// # Errors
    /// The first broken invariant: node order, node anchors, curve order, then each curve.
    pub fn check_invariants(&self) -> Result<(), LinesError> {
        let curves = self.curve_ids.len();
        if self.node_anchors.len() != self.node_ids.len()
            || self.curve_kinds.len() != curves
            || self.curve_ends.len() != curves
            || self.curve_ends.last().map_or(0, |&e| e as usize) != self.curve_nodes.len()
            || self.curve_ends.windows(2).any(|w| w[0] > w[1])
        {
            return Err(LinesError::Layout);
        }
        for (i, (&id, &at)) in self.node_ids.iter().zip(&self.node_anchors).enumerate() {
            if i > 0 && self.node_ids[i - 1] >= id {
                return Err(LinesError::NodeOrder { id: id.0 });
            }
            let node = |error| LinesError::Node { id: id.0, error };
            if id > NodeId::MAX {
                return Err(node(EditError::OutOfRange));
            }
            let canonical = at.validated().map_err(node)?;
            if !canonical.same_bits(at) {
                return Err(node(EditError::InvalidAnchor));
            }
        }
        for (i, &id) in self.curve_ids.iter().enumerate() {
            if i > 0 && self.curve_ids[i - 1] >= id {
                return Err(LinesError::CurveOrder { id: id.0 });
            }
            let curve = |error| LinesError::Curve { id: id.0, error };
            if id > CurveId::MAX {
                return Err(curve(EditError::OutOfRange));
            }
            let nodes = self.curve_at(i).nodes;
            check_curve_shape(nodes).map_err(curve)?;
            self.check_nodes_exist(nodes).map_err(curve)?;
            if self.shares_a_segment(nodes, |j| j < i) {
                return Err(curve(EditError::InvalidCurve));
            }
        }
        Ok(())
    }

    /// `true` if a segment of `nodes` joins the same two nodes, in either direction, as a
    /// segment of a curve whose position `other` accepts. Pairwise, without allocating: it
    /// runs once per edit of a node list, not per frame.
    pub(crate) fn shares_a_segment(&self, nodes: &[NodeId], other: impl Fn(usize) -> bool) -> bool {
        (0..self.curve_count())
            .filter(|&j| other(j))
            .any(|j| segments_meet(nodes, self.curve_at(j).nodes))
    }

    // Edits. Each validates everything before changing anything and returns the inverse, or
    // `None` if it has no effect. The order of the checks is part of the contract (the model
    // test relies on it): payload first, then ids against the document.

    pub(crate) fn add_node(&mut self, id: NodeId, at: Anchor) -> Result<Option<Edit>, EditError> {
        if id > NodeId::MAX {
            return Err(EditError::OutOfRange);
        }
        let at = at.validated()?;
        let Err(index) = self.node_ids.binary_search(&id) else {
            return Err(EditError::IdInUse);
        };
        self.node_ids.insert(index, id);
        self.node_anchors.insert(index, at);
        Ok(Some(Edit::RemoveNode { id }))
    }

    pub(crate) fn remove_node(&mut self, id: NodeId) -> Result<Option<Edit>, EditError> {
        let index = self.node_index(id).ok_or(EditError::UnknownId)?;
        if self.node_in_use(id) {
            return Err(EditError::IdInUse);
        }
        self.node_ids.remove(index);
        let at = self.node_anchors.remove(index);
        Ok(Some(Edit::AddNode { id, at }))
    }

    pub(crate) fn move_node(&mut self, id: NodeId, at: Anchor) -> Result<Option<Edit>, EditError> {
        let at = at.validated()?;
        let index = self.node_index(id).ok_or(EditError::UnknownId)?;
        let old = self.node_anchors[index];
        if old.same_bits(at) {
            return Ok(None);
        }
        self.node_anchors[index] = at;
        Ok(Some(Edit::MoveNode { id, at: old }))
    }

    pub(crate) fn add_curve(
        &mut self,
        id: CurveId,
        kind: CurveKind,
        nodes: &[NodeId],
    ) -> Result<Option<Edit>, EditError> {
        if id > CurveId::MAX {
            return Err(EditError::OutOfRange);
        }
        check_curve_shape(nodes)?;
        let Err(index) = self.curve_ids.binary_search(&id) else {
            return Err(EditError::IdInUse);
        };
        self.check_nodes_exist(nodes)?;
        if self.shares_a_segment(nodes, |_| true) {
            return Err(EditError::InvalidCurve);
        }
        let total = self.total_after(nodes.len(), 0)?;
        let start = self.node_range(index).start;
        self.curve_nodes.splice(start..start, nodes.iter().copied());
        self.curve_ids.insert(index, id);
        self.curve_kinds.insert(index, kind);
        self.curve_ends.insert(index, to_u32(start + nodes.len()));
        self.shift_ends_from(index + 1, nodes.len(), 0);
        debug_assert_eq!(self.curve_nodes.len(), total);
        Ok(Some(Edit::RemoveCurve { id }))
    }

    pub(crate) fn remove_curve(&mut self, id: CurveId) -> Result<Option<Edit>, EditError> {
        let index = self.curve_index(id).ok_or(EditError::UnknownId)?;
        let range = self.node_range(index);
        let removed = range.len();
        let nodes: Vec<NodeId> = self.curve_nodes.drain(range).collect();
        let kind = self.curve_kinds.remove(index);
        self.curve_ids.remove(index);
        self.curve_ends.remove(index);
        self.shift_ends_from(index, 0, removed);
        Ok(Some(Edit::AddCurve { id, kind, nodes }))
    }

    pub(crate) fn set_curve_nodes(
        &mut self,
        id: CurveId,
        nodes: &[NodeId],
    ) -> Result<Option<Edit>, EditError> {
        check_curve_shape(nodes)?;
        let index = self.curve_index(id).ok_or(EditError::UnknownId)?;
        self.check_nodes_exist(nodes)?;
        let range = self.node_range(index);
        if self.curve_nodes[range.clone()] == *nodes {
            return Ok(None);
        }
        if self.shares_a_segment(nodes, |j| j != index) {
            return Err(EditError::InvalidCurve);
        }
        let old_len = range.len();
        self.total_after(nodes.len(), old_len)?;
        let old: Vec<NodeId> = self
            .curve_nodes
            .splice(range.clone(), nodes.iter().copied())
            .collect();
        self.curve_ends[index] = to_u32(range.start + nodes.len());
        self.shift_ends_from(index + 1, nodes.len(), old_len);
        Ok(Some(Edit::SetCurveNodes { id, nodes: old }))
    }

    pub(crate) fn set_curve_kind(
        &mut self,
        id: CurveId,
        kind: CurveKind,
    ) -> Result<Option<Edit>, EditError> {
        let index = self.curve_index(id).ok_or(EditError::UnknownId)?;
        let old = std::mem::replace(&mut self.curve_kinds[index], kind);
        Ok((old != kind).then_some(Edit::SetCurveKind { id, kind: old }))
    }

    /// Range in `curve_nodes` of the node list of curve `index`; for `index == curve_count()`,
    /// the empty range at the end.
    fn node_range(&self, index: usize) -> std::ops::Range<usize> {
        let start = index
            .checked_sub(1)
            .map_or(0, |prev| self.curve_ends[prev] as usize);
        let end = self
            .curve_ends
            .get(index)
            .map_or(self.curve_nodes.len(), |&e| e as usize);
        start..end
    }

    /// Adds `added - removed` to the ends of the curves from position `from` on.
    fn shift_ends_from(&mut self, from: usize, added: usize, removed: usize) {
        if added == removed {
            return;
        }
        for end in &mut self.curve_ends[from..] {
            *end = to_u32(*end as usize + added - removed);
        }
    }

    /// Total length of `curve_nodes` after replacing `removed` entries with `added`.
    ///
    /// # Errors
    /// [`EditError::OutOfRange`] if it would not fit in a `u32` index.
    fn total_after(&self, added: usize, removed: usize) -> Result<usize, EditError> {
        let total = self.curve_nodes.len() - removed + added;
        if u32::try_from(total).is_err() {
            return Err(EditError::OutOfRange);
        }
        Ok(total)
    }

    fn check_nodes_exist(&self, nodes: &[NodeId]) -> Result<(), EditError> {
        if nodes.iter().all(|&n| self.node_index(n).is_some()) {
            Ok(())
        } else {
            Err(EditError::UnknownId)
        }
    }
}

/// `true` if a segment of `a` and a segment of `b` join the same two nodes, in either
/// direction.
pub(crate) fn segments_meet(a: &[NodeId], b: &[NodeId]) -> bool {
    a.windows(2).any(|s| {
        b.windows(2)
            .any(|t| (s[0] == t[0] && s[1] == t[1]) || (s[0] == t[1] && s[1] == t[0]))
    })
}

/// Converts an index already checked by [`Lines::total_after`] or by the layout.
fn to_u32(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(u32::MAX)
}

// JSON (D8): `{"nodes":[{"id":1,"face":7,"u":0.2,"v":0.3}],
// "curves":[{"id":2,"kind":"spline","nodes":[1,3]}]}`. Serialization borrows; deserialization
// goes through `LinesRepr` and rejects anything that breaks an invariant.

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct NodeRepr {
    id: NodeId,
    face: u32,
    u: f32,
    v: f32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CurveRepr<N> {
    id: CurveId,
    kind: CurveKind,
    nodes: N,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LinesRepr {
    nodes: Vec<NodeRepr>,
    curves: Vec<CurveRepr<Vec<NodeId>>>,
}

impl TryFrom<LinesRepr> for Lines {
    type Error = LinesError;

    fn try_from(repr: LinesRepr) -> Result<Self, LinesError> {
        let mut lines = Self {
            node_ids: Vec::with_capacity(repr.nodes.len()),
            node_anchors: Vec::with_capacity(repr.nodes.len()),
            curve_ids: Vec::with_capacity(repr.curves.len()),
            curve_kinds: Vec::with_capacity(repr.curves.len()),
            curve_ends: Vec::with_capacity(repr.curves.len()),
            curve_nodes: Vec::new(),
        };
        for n in repr.nodes {
            let at = Anchor {
                face: n.face,
                u: n.u,
                v: n.v,
            }
            .validated()
            .map_err(|error| LinesError::Node { id: n.id.0, error })?;
            lines.node_ids.push(n.id);
            lines.node_anchors.push(at);
        }
        for c in repr.curves {
            lines.curve_nodes.extend_from_slice(&c.nodes);
            let end = u32::try_from(lines.curve_nodes.len()).map_err(|_| LinesError::Curve {
                id: c.id.0,
                error: EditError::OutOfRange,
            })?;
            lines.curve_ids.push(c.id);
            lines.curve_kinds.push(c.kind);
            lines.curve_ends.push(end);
        }
        lines.check_invariants()?;
        Ok(lines)
    }
}

impl Serialize for Lines {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        struct Nodes<'a>(&'a Lines);
        impl Serialize for Nodes<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let lines = self.0;
                let mut seq = serializer.serialize_seq(Some(lines.node_count()))?;
                for (&id, at) in lines.node_ids.iter().zip(&lines.node_anchors) {
                    seq.serialize_element(&NodeRepr {
                        id,
                        face: at.face,
                        u: at.u,
                        v: at.v,
                    })?;
                }
                seq.end()
            }
        }
        struct Curves<'a>(&'a Lines);
        impl Serialize for Curves<'_> {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                let mut seq = serializer.serialize_seq(Some(self.0.curve_count()))?;
                for c in self.0.curves() {
                    seq.serialize_element(&CurveRepr {
                        id: c.id,
                        kind: c.kind,
                        nodes: c.nodes,
                    })?;
                }
                seq.end()
            }
        }
        let mut s = serializer.serialize_struct("Lines", 2)?;
        s.serialize_field("nodes", &Nodes(self))?;
        s.serialize_field("curves", &Curves(self))?;
        s.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(face: u32, u: f32, v: f32) -> Anchor {
        Anchor { face, u, v }
    }

    fn ids(list: &[u32]) -> Vec<NodeId> {
        list.iter().map(|&i| NodeId(i)).collect()
    }

    /// Nodes 1..=5 and two curves: 10 = [1, 2, 3], 20 = [3, 4, 5, 3] (closed).
    fn sample() -> Lines {
        let mut lines = Lines::default();
        for i in 1..=5 {
            lines.add_node(NodeId(i), at(i, 0.25, 0.5)).unwrap();
        }
        lines
            .add_curve(CurveId(20), CurveKind::Geodesic, &ids(&[3, 4, 5, 3]))
            .unwrap();
        lines
            .add_curve(CurveId(10), CurveKind::Spline, &ids(&[1, 2, 3]))
            .unwrap();
        lines.check_invariants().unwrap();
        lines
    }

    #[test]
    fn anchor_validation() {
        assert_eq!(at(0, 0.0, 0.0).validated(), Ok(at(0, 0.0, 0.0)));
        assert_eq!(at(0, 1.0, 0.0).validated(), Ok(at(0, 1.0, 0.0)));
        assert_eq!(at(0, 0.5, 0.5).validated(), Ok(at(0, 0.5, 0.5)));
        let neg_zero = at(3, -0.0, -0.0).validated().unwrap();
        assert!(neg_zero.same_bits(at(3, 0.0, 0.0)));
        for (a, err) in [
            (at(0, f32::NAN, 0.0), EditError::NotFinite),
            (at(0, 0.0, f32::INFINITY), EditError::NotFinite),
            (at(0, -1e-30, 0.0), EditError::InvalidAnchor),
            (at(0, 0.0, -0.5), EditError::InvalidAnchor),
            (at(0, 0.75, 0.5), EditError::InvalidAnchor),
            (at(0, f32::MAX, f32::MAX), EditError::InvalidAnchor),
        ] {
            assert_eq!(a.validated(), Err(err), "{a:?}");
        }
    }

    #[test]
    fn curve_shapes() {
        let good: [&[u32]; 4] = [&[1, 2], &[1, 2, 3], &[1, 2, 3, 1], &[5, 1, 9, 2]];
        for nodes in good {
            assert_eq!(check_curve_shape(&ids(nodes)), Ok(()), "{nodes:?}");
        }
        let bad: [&[u32]; 7] = [
            &[],
            &[1],
            &[1, 1],
            &[1, 2, 1],
            &[1, 2, 2, 3],
            &[1, 2, 1, 3],
            &[1, 2, 3, 2],
        ];
        for nodes in bad {
            assert_eq!(
                check_curve_shape(&ids(nodes)),
                Err(EditError::InvalidCurve),
                "{nodes:?}"
            );
        }
    }

    #[test]
    fn long_curves_use_the_sorted_check() {
        let long: Vec<NodeId> = (0..200).map(NodeId).collect();
        assert_eq!(check_curve_shape(&long), Ok(()));
        let mut closed = long.clone();
        closed.push(NodeId(0));
        assert_eq!(check_curve_shape(&closed), Ok(()));
        let mut repeated = long;
        repeated[150] = NodeId(3);
        assert_eq!(check_curve_shape(&repeated), Err(EditError::InvalidCurve));
    }

    #[test]
    fn curves_are_sorted_and_packed() {
        let lines = sample();
        assert_eq!(lines.curve_ids(), &[CurveId(10), CurveId(20)]);
        assert_eq!(lines.curve_ends, vec![3, 7]);
        let closed = lines.curve(CurveId(20)).unwrap();
        assert!(closed.is_closed());
        assert_eq!(closed.distinct_nodes(), 3);
        assert_eq!(closed.segment_count(), 3);
        assert_eq!(closed.kind, CurveKind::Geodesic);
        assert!(!lines.curve(CurveId(10)).unwrap().is_closed());
        let using: Vec<CurveId> = lines.curves_using(NodeId(3)).map(|c| c.id).collect();
        assert_eq!(using, vec![CurveId(10), CurveId(20)]);
        assert_eq!(lines.max_node_id(), Some(NodeId(5)));
        assert_eq!(lines.max_curve_id(), Some(CurveId(20)));
    }

    #[test]
    fn set_nodes_shifts_following_curves() {
        let mut lines = sample();
        let before = lines.clone();
        assert_eq!(
            lines.set_curve_nodes(CurveId(10), &ids(&[1, 2, 3])),
            Ok(None)
        );
        assert_eq!(
            lines.set_curve_kind(CurveId(20), CurveKind::Geodesic),
            Ok(None)
        );
        assert_eq!(lines.move_node(NodeId(1), at(1, 0.25, 0.5)), Ok(None));
        assert_eq!(lines, before);
        let inverse = lines
            .set_curve_nodes(CurveId(10), &ids(&[4, 1, 5, 2, 3]))
            .unwrap()
            .unwrap();
        lines.check_invariants().unwrap();
        assert_eq!(lines.curve_ends, vec![5, 9]);
        assert_eq!(
            lines.curve(CurveId(20)).unwrap().nodes,
            ids(&[3, 4, 5, 3]).as_slice()
        );
        lines.set_curve_nodes(CurveId(10), &ids(&[2, 1])).unwrap();
        lines.check_invariants().unwrap();
        assert_eq!(lines.curve_ends, vec![2, 6]);
        let Edit::SetCurveNodes { nodes, .. } = inverse else {
            panic!("{inverse:?}");
        };
        lines.set_curve_nodes(CurveId(10), &nodes).unwrap();
        assert_eq!(lines, before);
    }

    #[test]
    fn remove_and_add_back_restores_layout() {
        for id in [CurveId(10), CurveId(20)] {
            let mut lines = sample();
            let before = lines.clone();
            let Some(Edit::AddCurve { id, kind, nodes }) = lines.remove_curve(id).unwrap() else {
                panic!("not an AddCurve");
            };
            lines.check_invariants().unwrap();
            lines.add_curve(id, kind, &nodes).unwrap();
            assert_eq!(lines, before);
        }
    }

    #[test]
    fn two_segments_between_the_same_nodes_are_refused() {
        let mut lines = sample();
        let before = lines.clone();
        // [1, 2, 3] has 2-3; the closed [3, 4, 5, 3] has 3-5 and 5-3.
        for nodes in [&[3, 2][..], &[2, 3], &[5, 3], &[4, 1, 2]] {
            assert_eq!(
                lines.add_curve(CurveId(30), CurveKind::Spline, &ids(nodes)),
                Err(EditError::InvalidCurve),
                "{nodes:?}"
            );
            assert_eq!(lines, before);
        }
        assert_eq!(
            lines.set_curve_nodes(CurveId(10), &ids(&[1, 2, 4, 3])),
            Err(EditError::InvalidCurve),
            "4-3 is in the closed curve"
        );
        assert_eq!(lines, before);
        // Its own segments do not count, nor does sharing a node.
        assert!(lines.set_curve_nodes(CurveId(10), &ids(&[3, 2, 1])).is_ok());
        assert!(
            lines
                .add_curve(CurveId(30), CurveKind::Spline, &ids(&[1, 3]))
                .is_ok()
        );
        lines.check_invariants().unwrap();
        // Read from a list that bypasses the edits.
        let mut lines = sample();
        lines.curve_nodes[1] = NodeId(4);
        lines.curve_nodes[2] = NodeId(5);
        assert_eq!(
            lines.check_invariants(),
            Err(LinesError::Curve {
                id: 20,
                error: EditError::InvalidCurve
            })
        );
    }

    #[test]
    fn invariant_violations_are_reported() {
        let mut lines = sample();
        lines.node_ids.swap(0, 1);
        assert_eq!(
            lines.check_invariants(),
            Err(LinesError::NodeOrder { id: 1 })
        );
        let mut lines = sample();
        lines.node_anchors[2].u = -0.0;
        assert_eq!(
            lines.check_invariants(),
            Err(LinesError::Node {
                id: 3,
                error: EditError::InvalidAnchor
            })
        );
        let mut lines = sample();
        lines.curve_nodes[0] = NodeId(99);
        assert_eq!(
            lines.check_invariants(),
            Err(LinesError::Curve {
                id: 10,
                error: EditError::UnknownId
            })
        );
        let mut lines = sample();
        lines.curve_ends[0] = 8;
        assert_eq!(lines.check_invariants(), Err(LinesError::Layout));
        let mut lines = sample();
        lines.node_ids.push(NodeId::MAX);
        lines.node_anchors.push(at(0, 0.0, 0.0));
        assert_eq!(lines.check_invariants(), Ok(()));
        lines.node_ids.push(NodeId(u32::MAX));
        lines.node_anchors.push(at(0, 0.0, 0.0));
        assert_eq!(
            lines.check_invariants(),
            Err(LinesError::Node {
                id: u32::MAX,
                error: EditError::OutOfRange
            })
        );
    }

    /// The centres are reserved (M3-T11): no line of the user takes their ids, through an
    /// edit or in a document read.
    #[test]
    fn the_centres_are_never_lines_of_the_user() {
        assert!(CurveId::CENTRE_FRONT.is_centre() && CurveId::CENTRE_BACK.is_centre());
        assert!(!CurveId::MAX.is_centre() && !CurveId(u32::MAX).is_centre());
        assert!(
            CurveId::MAX < CurveId::CENTRE_FRONT && CurveId::CENTRE_FRONT < CurveId::CENTRE_BACK
        );
        const {
            assert!(
                CurveId::CENTRE_BACK.0 < u32::MAX,
                "u32::MAX is a \"none\" of the scene"
            );
        };
        let nodes = ids(&[1, 2]);
        for id in [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK] {
            let mut lines = sample();
            let before = lines.clone();
            assert_eq!(
                lines.add_curve(id, CurveKind::Geodesic, &nodes),
                Err(EditError::OutOfRange)
            );
            assert_eq!(lines, before);
        }
        let mut lines = sample();
        lines
            .add_curve(CurveId::MAX, CurveKind::Geodesic, &ids(&[1, 4]))
            .unwrap();
        assert_eq!(lines.check_invariants(), Ok(()));
        let json = serde_json::to_string(&lines).unwrap();
        let max = CurveId::MAX.0.to_string();
        assert!(serde_json::from_str::<Lines>(&json).is_ok());
        for id in [CurveId::CENTRE_FRONT, CurveId::CENTRE_BACK] {
            let text = json.replace(&max, &id.0.to_string());
            assert!(serde_json::from_str::<Lines>(&text).is_err(), "{text}");
        }
    }
}
